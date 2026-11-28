import { useEffect, useRef, useState } from "react";
import { Alert, Button, Input, Segmented } from "antd";
import { useI18n } from "../../../lib/i18n.jsx";
import { useToolActive } from "../../../state/ToolLifecycleContext.jsx";
import { runScratchpad } from "../../../native/scratchpad.js";
import Base64Decoder from "./Base64Decoder.jsx";
import ToolTabs from "../../shared/ToolTabs.jsx";
import { CopyButton, Field, FormPanel, FormSection, ResultPanel, ToolLayout } from "../../kit/workspace.jsx";

function Base64Encoder() {
  const active = useToolActive(); const { locale } = useI18n(); const zh = locale === "zh";
  const [input,setInput] = useState(""); const [encoding,setEncoding] = useState("utf8");
  const [result,setResult] = useState(null); const [error,setError] = useState(""); const [busy,setBusy] = useState(false);
  const revision=useRef({ value: 0 }); const pending=useRef(false);
  useEffect(() => { const counter = revision.current; pending.current = false; setBusy(false); return () => { counter.value++; }; }, [active]);
  function invalidate(){revision.current.value++;pending.current=false;setBusy(false);setResult(null);setError("");}
  async function encode(){
    if(!active||pending.current)return;pending.current=true;const ticket=++revision.current.value;setBusy(true);setError("");setResult(null);
    try{const value=await runScratchpad({kind:"convert",encoding,input});if(ticket===revision.current.value)setResult(value.fields.find(field=>field.name==="base64")?.value??"");}
    catch(cause){if(ticket===revision.current.value)setError(cause.message);}
    finally{if(ticket===revision.current.value){pending.current=false;setBusy(false);}}
  }
  return <ToolLayout form={<FormPanel footer={<>{error&&<Alert type="error" showIcon title={error}/>}<Button type="primary" loading={busy} onClick={encode}>{zh?"编码":"Encode"}</Button></>}><FormSection>
    <Segmented value={encoding} options={[{value:"utf8",label:"UTF-8"},{value:"hex",label:"0x Hex"}]} onChange={value=>{invalidate();setEncoding(value);}}/>
    <Field label={zh?"待编码内容":"Content to encode"} htmlFor="base64-encode-input"><Input.TextArea id="base64-encode-input" rows={9} value={input} maxLength={131074} onChange={event=>{invalidate();setInput(event.target.value);}} className="!font-mono !text-xs"/></Field>
  </FormSection></FormPanel>} result={<ResultPanel title="Base64" empty={result==null} emptyText={zh?"输入文本或十六进制字节后编码。":"Encode text or hexadecimal bytes."}>{result!=null&&<Field extra={<CopyButton value={result}/>}><Input.TextArea readOnly value={result} rows={9} className="!font-mono !text-xs" aria-label="Base64"/></Field>}</ResultPanel>}/>;
}

export default function Base64Tools() {
  const { locale } = useI18n();
  const zh = locale === "zh";
  return <ToolTabs defaultActiveKey="decode" items={[
    { key: "decode", label: zh ? "解码" : "Decode", children: <Base64Decoder /> },
    { key: "encode", label: zh ? "编码" : "Encode", children: <Base64Encoder /> },
  ]} />;
}
