// Start a built app HTTP server and a headless Chrome with remote debugging first.
// BCIT_BROWSER_URL=http://127.0.0.1:9767 BCIT_BROWSER_CDP_URL=http://127.0.0.1:9237 \
//   node scripts/browser/chain-inspector-scroll.mjs
// Uses CDP wheel events; DOM scrollTop writes only reset the viewport before a case.
import assert from "node:assert/strict";
import fs from "node:fs/promises";

const cdp = process.env.BCIT_BROWSER_CDP_URL || "http://127.0.0.1:9237";
const url = process.env.BCIT_BROWSER_URL || "http://127.0.0.1:9767";
const output = process.env.BCIT_BROWSER_REPORT || "/tmp/blockchainkit-chain-scroll.json";
const handshake = await fs.readFile(new URL("../../fixtures/ipc/handshake.json", import.meta.url), "utf8");
const fixture = await fs.readFile(new URL("./fixtures/chain-inspector.js", import.meta.url), "utf8");
const target = await (await fetch(`${cdp}/json/new?about:blank`, { method: "PUT" })).json();
const ws = new WebSocket(target.webSocketDebuggerUrl);
await new Promise(resolve => ws.addEventListener("open", resolve, { once: true }));
let sequence = 0;
const pending = new Map(), errors = [], cases = [];
const send = (method, params = {}) => new Promise((resolve, reject) => {
  const id = ++sequence;
  pending.set(id, { resolve, reject }); ws.send(JSON.stringify({ id, method, params }));
});
ws.addEventListener("message", event => {
  const message = JSON.parse(event.data);
  if (message.id) {
    const callback = pending.get(message.id); pending.delete(message.id);
    message.error ? callback.reject(message.error) : callback.resolve(message.result);
  } else if (message.method === "Runtime.exceptionThrown" || message.method === "Runtime.consoleAPICalled" && message.params.type === "error") errors.push(message.params);
});
const evaluate = async expression => {
  const reply = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true, replMode: true });
  if (reply.exceptionDetails) throw Error(JSON.stringify(reply.exceptionDetails));
  return reply.result.value;
};
const report = { scope: "Synthetic Native IPC, real browser wheel input; no RPC, signing, or broadcast", cases, errors };
try {
  await send("Page.enable"); await send("Runtime.enable");
  await send("Network.enable"); await send("Network.setCacheDisabled", { cacheDisabled: true });
  await send("Page.addScriptToEvaluateOnNewDocument", { source: `window.__browserHandshake=${handshake};\n${fixture}` });
  await send("Emulation.setDeviceMetricsOverride", { width: 1440, height: 600, deviceScaleFactor: 1, mobile: false });
  await send("Page.navigate", { url });
  await evaluate(`window.scrollProbe = {
    sleep: ms => new Promise(resolve => setTimeout(resolve, ms)),
    visible: el => !!el && el.getClientRects().length > 0,
    async wait(find, label) { for(let i=0;i<1000;i++){ if(find())return; await this.sleep(70); } throw Error('Timed out: '+label); },
    async click(text) { const find=()=>[...document.querySelectorAll('button,summary,.ant-segmented-item')].find(el=>this.visible(el)&&el.textContent.replaceAll(' ','').trim()===text.replaceAll(' ','')&&!el.disabled); await this.wait(find,text); find().click(); await this.sleep(120); },
    async fill(selector,value) { const find=()=>[...document.querySelectorAll(selector)].find(this.visible); await this.wait(find,selector); const el=find(); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(el,value);el.dispatchEvent(new Event('input',{bubbles:true}));await this.sleep(100); },
    panes() { return [...document.querySelectorAll('.tool-layout-pane')].filter(this.visible); },
    reset() { document.querySelectorAll('.tool-page,.tool-layout-pane,details div').forEach(el=>el.scrollTop=0); },
    openDetails() { document.querySelectorAll('summary').forEach(el=>{if(this.visible(el)&&!el.parentElement.open)el.click()}); },
    measure(index) { const pane=this.panes()[index]; const page=pane.closest('[data-tool-page]'); const owner=getComputedStyle(pane).overflowY==='auto'?pane:page;const tail=pane.lastElementChild; const r=pane.getBoundingClientRect();return {scrollTop:owner.scrollTop,scrollHeight:owner.scrollHeight,clientHeight:owner.clientHeight,tailBottom:tail.getBoundingClientRect().bottom,ownerTop:Math.max(100,owner.getBoundingClientRect().top),ownerBottom:Math.min(innerHeight,owner.getBoundingClientRect().bottom),x:Math.min(innerWidth-20,r.left+r.width/2),y:Math.min(innerHeight-50,Math.max(140,r.top+120))}; }
  }; await scrollProbe.wait(()=>document.querySelector('.ant-segmented-item'),'chain inspector');`);
  for (const width of [1440, 650]) {
    await send("Emulation.setDeviceMetricsOverride", { width, height: 600, deviceScaleFactor: 1, mobile: false });
    for (const mode of ["delegation", "code", "storage"]) {
      await evaluate(`await scrollProbe.click(${JSON.stringify(mode === "delegation" ? "账户委托 / 7702" : "Code / Storage")});scrollProbe.reset();`);
      if (mode === "delegation") {
        await evaluate(`await scrollProbe.fill('#delegation-account','0x'+'12'.repeat(20));await scrollProbe.click('查询账户委托');await scrollProbe.wait(()=>[...document.querySelectorAll('button')].some(el=>scrollProbe.visible(el)&&el.textContent.includes('准备撤销计划')),'delegation controls');if([...document.querySelectorAll('[aria-label="会话签名私钥"]')].some(scrollProbe.visible))await scrollProbe.fill('[aria-label="会话签名私钥"]','synthetic-layout-draft');await scrollProbe.click('准备撤销计划');await scrollProbe.wait(()=>document.body.textContent.includes('撤销计划与回执'),'revocation plan');scrollProbe.openDetails();`);
      } else {
        await evaluate(`await scrollProbe.fill('#storage-account','0x'+'12'.repeat(20));await scrollProbe.click(${JSON.stringify(mode === "code" ? "Code" : "Storage")});await scrollProbe.click('查询 Code / Storage');await scrollProbe.wait(()=>document.body.textContent.includes(${JSON.stringify(mode === "code" ? "8192 bytes" : "槽位原值")}), 'query result');scrollProbe.openDetails();`);
      }
      for (const pane of [0, 1]) {
        await evaluate("scrollProbe.reset(); await scrollProbe.sleep(80)");
        const before = await evaluate(`scrollProbe.measure(${pane})`);
        let current = before;
        for (let step = 0; step < 18; step++) {
          if (current.tailBottom >= current.ownerTop && current.tailBottom <= current.ownerBottom + 2) break;
          const deltaY = Math.max(80, Math.min(450, current.tailBottom - current.ownerBottom + 16));
          await send("Input.dispatchMouseEvent", { type: "mouseWheel", x: current.x, y: current.y, deltaX: 0, deltaY });
          await new Promise(resolve => setTimeout(resolve, 90));
          current = await evaluate(`scrollProbe.measure(${pane})`);
        }
        const after = await evaluate(`scrollProbe.measure(${pane})`);
        const neededScroll = before.tailBottom > before.ownerBottom + 2;
        const passed = after.tailBottom >= after.ownerTop && after.tailBottom <= after.ownerBottom + 2 && (!neededScroll || after.scrollTop > before.scrollTop);
        cases.push({ width, height: 600, mode, pane: pane === 0 ? "form" : "result", before, after, neededScroll, passed });
      }
    }
  }
  report.nativeCalls = await evaluate("window.__browserNativeCalls");
  assert(!report.nativeCalls.includes("execute_evm_write"), "Layout test must never authorize a write");
  assert.equal(errors.length, 0, "Browser console errors");
  assert(cases.every(item => item.passed), "A wheel scroll failed to reach the pane bottom");
  report.passed = true;
} catch (cause) {
  report.passed = false; report.error = String(cause);
  report.dom = await evaluate("document.body.innerText").catch(() => null);
  const screenshot = await send("Page.captureScreenshot", { format: "png" }).catch(() => null);
  if (screenshot) await fs.writeFile(`${output}.png`, Buffer.from(screenshot.data, "base64"));
  process.exitCode = 1;
} finally {
  await fs.writeFile(output, JSON.stringify(report, null, 2));
  ws.close(); await fetch(`${cdp}/json/close/${target.id}`);
}
console.log(JSON.stringify({ passed: report.passed, cases: cases.map(({ width, mode, pane, passed, after }) => ({ width, mode, pane, passed, scrollTop: after.scrollTop, tailBottom: after.tailBottom })), output, error: report.error }, null, 2));
