import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { I18nProvider } from "../../lib/i18n.jsx";
import { startDelegationInspection, prepareDelegationRevocation, waitForOperation, startRpcInspection } from "../../native/client.js";
import { normalizeAccountQuery, inspectAccountCode } from "../../native/chainInspector.js";
import DelegationInspectionPanel from "./DelegationInspectionPanel.jsx";
import AccountStoragePanel, { PROXY_SLOTS } from "./AccountStoragePanel.jsx";
import { calculateStorageSlot } from "../../native/scratchpad.js";
import { ToolNavigationContext } from "../../state/ToolNavigationContext.jsx";

const state = vi.hoisted(() => ({ getIdentity: vi.fn(), forgetIdentity: vi.fn(), identity: null }));
vi.mock("../../native/client.js", () => ({ startDelegationInspection: vi.fn(), prepareDelegationRevocation: vi.fn(), waitForOperation: vi.fn(), startRpcInspection: vi.fn(), getOperation: vi.fn() }));
vi.mock("../../native/chainInspector.js", () => ({ normalizeAccountQuery: vi.fn(), inspectAccountCode: vi.fn() }));
vi.mock("../../native/scratchpad.js", () => ({ calculateStorageSlot: vi.fn() }));
vi.mock("../../hooks/useSessionIdentity.js", () => ({ useSessionIdentity: () => ({ ...state, forgetting: false }) }));
vi.mock("./ChainRpcSelector.jsx", () => ({ default: () => null }));
vi.mock("./SessionIdentityControl.jsx", () => ({ default: ({ secret, onForget }) => <><input aria-label="会话签名私钥" value={secret.value} onChange={event => secret.setValue(event.target.value)} /><button onClick={onForget}>忘记</button></> }));
vi.mock("./WriteOperationPanel.jsx", () => ({ default: ({ operation, active }) => <div>撤销计划 #{operation.id} {active ? "active" : "hidden"}</div> }));
vi.mock("antd", () => ({
  Alert: ({ title }) => <div role="alert">{title}</div>,
  Button: ({ children, onClick, loading, disabled }) => <button disabled={loading || disabled} onClick={onClick}>{children}</button>,
  Input: ({ onPressEnter, ...props }) => <input {...props} onKeyDown={event => { if (event.key === "Enter") onPressEnter?.(event); }} />,
  Segmented: ({ options, value, onChange }) => <div>{options.map(option => <button key={option.value} aria-pressed={option.value === value} onClick={() => onChange(option.value)}>{option.label}</button>)}</div>,
  Select: ({ options, onChange, ...props }) => <select {...props} onChange={event => onChange(event.target.value)}>{options.map(option => <option key={option.value} value={option.value}>{option.label}</option>)}</select>,
}));
const ACCOUNT = `0x${"11".repeat(20)}`;
const DELEGATE = `0x${"22".repeat(20)}`;
const chain = { chainKey: "eth", chainId: 1, rpc: "https://rpc.example" };
function record(kind = "delegated") {
  return { id: 41, state: "succeeded", result: { delegation: { account: ACCOUNT, state: { kind, delegate: DELEGATE, code_size: 10 }, block: { number: "0x123", hash: `0x${"ab".repeat(32)}` } } } };
}
function mount(Component, props = {}) { return render(<I18nProvider><Component chain={chain} {...props} /></I18nProvider>); }
function edit(label, value) { fireEvent.change(screen.getByLabelText(label), { target: { value } }); }
function click(name) { fireEvent.click(screen.getByRole("button", { name, exact: true })); }
function deferred() { let resolve; const promise = new Promise(done => { resolve = done; }); return { promise, resolve }; }
async function inspect() { edit("账户地址", ACCOUNT); click("查询账户委托"); await screen.findByText(DELEGATE, { exact: true }); }
beforeEach(() => {
  vi.resetAllMocks(); localStorage.setItem("chainkit-locale", "zh"); state.identity = null;
  startDelegationInspection.mockResolvedValue({ id: 41, state: "running" });
  waitForOperation.mockResolvedValue(record());
  prepareDelegationRevocation.mockResolvedValue({ id: 42 });
  state.getIdentity.mockResolvedValue({ reference: "opaque", address: ACCOUNT });
  startRpcInspection.mockResolvedValue({ id: 51, state: "running" });
  normalizeAccountQuery.mockImplementation(async ({ address, block, slot }) => ({ method: slot == null ? "eth_getCode" : "eth_getStorageAt", params: slot == null ? [address, block] : [address, slot, block] }));
  inspectAccountCode.mockResolvedValue({ state: { kind: "empty" }, code_size: 0 });
});

it("prepares revocation only after observing delegation and verifies the signer account", async () => {
  mount(DelegationInspectionPanel);
  expect(startDelegationInspection).not.toHaveBeenCalled();
  expect(screen.queryByRole("button", { name: "准备撤销计划" })).toBeNull();
  await inspect();
  expect(startDelegationInspection).toHaveBeenCalledExactlyOnceWith({ endpoint: chain.rpc, expectedNetwork: 1, address: ACCOUNT });
  state.getIdentity.mockResolvedValueOnce({ reference: "wrong", address: DELEGATE });
  edit("会话签名私钥", "temporary"); click("准备撤销计划");
  expect(await screen.findByRole("alert")).toHaveTextContent("签名地址必须与被委托账户一致");
  expect(screen.getByLabelText("会话签名私钥")).toHaveValue("");
  expect(prepareDelegationRevocation).not.toHaveBeenCalled();
  click("准备撤销计划");
  await screen.findByText("撤销计划 #42 active");
  expect(prepareDelegationRevocation).toHaveBeenCalledExactlyOnceWith({ endpoint: chain.rpc, expectedNetwork: 1, account: ACCOUNT, expectedDelegate: DELEGATE, identityRef: "opaque" }, { signal: expect.any(AbortSignal) });
});

it.each(["empty", "other_code"])("never offers revocation for %s account code", async kind => {
  waitForOperation.mockResolvedValueOnce(record(kind)); mount(DelegationInspectionPanel);
  edit("账户地址", ACCOUNT); click("查询账户委托"); await screen.findByText("查看任务 #41");
  expect(screen.queryByRole("button", { name: "准备撤销计划" })).toBeNull();
});

it("discards late revocation preparation after editing the inspected account", async () => {
  const pending = deferred(); prepareDelegationRevocation.mockReturnValueOnce(pending.promise);
  mount(DelegationInspectionPanel); await inspect(); click("准备撤销计划");
  await waitFor(() => expect(prepareDelegationRevocation).toHaveBeenCalledTimes(1));
  edit("账户地址", DELEGATE);
  expect(prepareDelegationRevocation.mock.calls[0][1].signal.aborted).toBe(true);
  await act(async () => pending.resolve({ id: 42 }));
  expect(screen.queryByText(/撤销计划 #42/)).toBeNull();
});

it("clears signing drafts and invalidates late reads when the panel is hidden", async () => {
  const pending = deferred(); waitForOperation.mockReturnValueOnce(pending.promise);
  const mounted = mount(DelegationInspectionPanel);
  edit("账户地址", ACCOUNT); click("查询账户委托");
  await waitFor(() => expect(waitForOperation).toHaveBeenCalledTimes(1));
  mounted.rerender(<I18nProvider><DelegationInspectionPanel chain={chain} active={false} /></I18nProvider>);
  expect(waitForOperation.mock.calls[0][1].signal.aborted).toBe(true);
  await act(async () => pending.resolve(record()));
  expect(screen.queryByText(DELEGATE, { exact: true })).toBeNull();
});

it("reads EIP-1967 shortcut slots in one explicit query with the historical block", async () => {
  const word = `0x${"0".repeat(24)}${"22".repeat(20)}`;
  waitForOperation.mockResolvedValueOnce({ id: 51, state: "succeeded", result: { kind: "rpc_read", value: JSON.stringify(word) } });
  mount(AccountStoragePanel); click("Storage"); edit("目标地址", ACCOUNT); edit("区块号 / Block Tag", "9007199254740993"); click("Implementation");
  await screen.findByText(word, { exact: true });
  expect(normalizeAccountQuery).toHaveBeenCalledExactlyOnceWith({ address: ACCOUNT, block: "9007199254740993", slot: PROXY_SLOTS[0].slot });
  expect(startRpcInspection).toHaveBeenCalledExactlyOnceWith({ endpoint: chain.rpc, expectedNetwork: 1, method: "eth_getStorageAt", params: [ACCOUNT, PROXY_SLOTS[0].slot, "9007199254740993"] });
  expect(screen.getByText(DELEGATE, { exact: true })).toBeInTheDocument();
});

it("does not start RPC after a delayed Native normalization reply belongs to an old draft", async () => {
  const pending = deferred(); normalizeAccountQuery.mockReturnValueOnce(pending.promise);
  mount(AccountStoragePanel); edit("目标地址", ACCOUNT); click("查询 Code / Storage"); edit("目标地址", DELEGATE);
  await act(async () => pending.resolve({ method: "eth_getCode", params: [ACCOUNT, "latest"] }));
  expect(startRpcInspection).not.toHaveBeenCalled();
});

it("classifies code in Native and suppresses a result from a changed connection", async () => {
  const pending = deferred(); inspectAccountCode.mockReturnValueOnce(pending.promise);
  waitForOperation.mockResolvedValueOnce({ id: 51, state: "succeeded", result: { kind: "rpc_read", value: '"0x"' } });
  const mounted = mount(AccountStoragePanel); edit("目标地址", ACCOUNT); click("查询 Code / Storage");
  await waitFor(() => expect(inspectAccountCode).toHaveBeenCalledWith("0x"));
  mounted.rerender(<I18nProvider><AccountStoragePanel chain={{ ...chain, rpc: "https://other.example" }} /></I18nProvider>);
  await act(async () => pending.resolve({ state: { kind: "delegated", delegate: DELEGATE }, code_size: 23 }));
  expect(screen.queryByText(DELEGATE, { exact: true })).toBeNull();
});

it("applies a calculated slot separately from an explicit read using the current account and block", async () => {
  const slot = "0x" + "ab".repeat(32);
  calculateStorageSlot.mockResolvedValue({ slot: "1", slot_hex: slot, byte_offset: "0", bit_offset: "0", bit_width: null, steps: [], formula: "mapping" });
  waitForOperation.mockResolvedValue({ id: 51, state: "succeeded", result: { kind: "rpc_read", value: '"0x00"' } });
  mount(AccountStoragePanel); click("Storage"); edit("目标地址", ACCOUNT); edit("区块号 / Block Tag", "12345");
  fireEvent.click(screen.getByText("Storage 槽位计算器")); click("计算槽位");
  await screen.findByRole("button", { name: "填入槽位" }); click("填入槽位");
  expect(screen.getByLabelText("Storage Slot")).toHaveValue(slot); expect(startRpcInspection).not.toHaveBeenCalled();
  click("填入并查询");
  await waitFor(() => expect(startRpcInspection).toHaveBeenCalledTimes(1));
  expect(normalizeAccountQuery).toHaveBeenCalledWith({ address: ACCOUNT, block: "12345", slot });
});

it("accepts code and storage navigation drafts without automatically querying", () => {
  const storage = { token: "storage", payload: { kind: "account-storage", address: ACCOUNT, mode: "storage", slot: "9007199254740993" } };
  const wrap = request => <I18nProvider><ToolNavigationContext.Provider value={{ request }}><AccountStoragePanel chain={chain} /></ToolNavigationContext.Provider></I18nProvider>;
  const view = render(wrap(storage));
  expect(screen.getByLabelText("Storage Slot")).toHaveValue("9007199254740993");
  view.rerender(wrap({ token: "code", payload: { kind: "account-storage", address: DELEGATE, mode: "code" } }));
  expect(screen.getByRole("button", { name: "Code", exact: true })).toHaveAttribute("aria-pressed", "true");
  click("Storage"); expect(screen.getByLabelText("Storage Slot")).toHaveValue("9007199254740993");
  expect(startRpcInspection).not.toHaveBeenCalled();
});
