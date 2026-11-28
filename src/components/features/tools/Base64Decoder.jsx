import { useToolActive } from "../../../state/ToolLifecycleContext.jsx";
import { useEffect, useRef, useState } from "react";
import { Alert, Button, Input } from "antd";
import { useI18n } from "../../../lib/i18n.jsx";
import { decodeBase64 } from "../../../native/base64.js";
import { CopyButton, DataList, Field, FormPanel, FormSection, ResultPanel, TechDetails, ToolLayout } from "../../kit/workspace.jsx";

const TEXT = {
  zh: {
    input: "Base64 输入", decode: "解码", result: "解码结果", empty: "输入 Base64 后解码。",
    text: "UTF-8 文本", binary: "二进制数据", hex: "十六进制字节", bytes: "字节数", type: "结果类型",
    copyText: "复制文本", copyHex: "复制十六进制", rules: "格式与限制",
    help: "使用标准 Base64 字母表（+ 和 /），保留必要的 = 补位。空格、换行与制表符会被忽略。输入最多 96 KiB，解码结果最多 64 KiB。仅在本地计算，不保存历史。",
    invalid_base64: "Base64 格式无效，请检查字符与 = 补位。", input_too_large: "输入超过 96 KiB。", decoded_too_large: "解码结果超过 64 KiB。",
    binaryHint: "这些字节不是有效的 UTF-8 文本，以下按十六进制显示。",
  },
  en: {
    input: "Base64 input", decode: "Decode", result: "Decoded result", empty: "Enter Base64 to decode it.",
    text: "UTF-8 text", binary: "Binary data", hex: "Hex bytes", bytes: "Bytes", type: "Result type",
    copyText: "Copy text", copyHex: "Copy hex", rules: "Format and limits",
    help: "Use the standard Base64 alphabet (+ and /) with required = padding. Spaces, line breaks and tabs are ignored. Up to 96 KiB of input and 64 KiB of decoded bytes. Computed locally without saving history.",
    invalid_base64: "Invalid Base64. Check its characters and = padding.", input_too_large: "Input exceeds 96 KiB.", decoded_too_large: "Decoded data exceeds 64 KiB.",
    binaryHint: "These bytes are not valid UTF-8 text and are shown as hex.",
  },
};

export default function Base64Decoder({ active: requestedActive = true }) {
  const active = useToolActive(requestedActive);
  const { locale } = useI18n();
  const text = TEXT[locale] || TEXT.en;
  const [input, setInput] = useState("");
  const [result, setResult] = useState(null);
  const [error, setError] = useState(null);
  const [pending, setPending] = useState(false);
  const revision = useRef({ value: 0 });
  useEffect(() => {
    const current = revision.current;
    setPending(false);
    return () => { current.value++; };
  }, [active]);

  function edit(value) {
    revision.current.value++;
    setInput(value); setResult(null); setError(null); setPending(false);
  }
  async function decode() {
    if (!active || pending) return;
    const ticket = ++revision.current.value;
    setPending(true); setResult(null); setError(null);
    try {
      const decoded = await decodeBase64(input);
      if (ticket === revision.current.value) setResult(decoded);
    } catch (failure) {
      if (ticket === revision.current.value) setError(failure);
    } finally { if (ticket === revision.current.value) setPending(false); }
  }
  const isText = result?.content.kind === "utf8";
  const hexResult = result && <Field label={text.hex} htmlFor="base64-hex" extra={<CopyButton value={result.hex} label={text.copyHex} />}>
    <Input.TextArea id="base64-hex" readOnly rows={6} value={result.hex} className="!font-mono !text-xs" />
  </Field>;
  return <ToolLayout
    form={<FormPanel footer={<>
      {error && <Alert type="error" showIcon title={text[error.detail?.reason] || error.message} id="base64-error" />}
      <Button type="primary" block loading={pending} onClick={decode}>{text.decode}</Button>
    </>}>
      <FormSection>
        <Field label={text.input} htmlFor="base64-input">
          <Input.TextArea id="base64-input" value={input} rows={9} maxLength={96 * 1024} spellCheck={false} className="!font-mono !text-xs"
            aria-invalid={!!error} aria-describedby={error ? "base64-error" : undefined} placeholder="SGVsbG8=" onChange={(event) => edit(event.target.value)}
            onKeyDown={(event) => { if (event.key === "Enter" && (event.ctrlKey || event.metaKey) && !event.nativeEvent.isComposing) { event.preventDefault(); decode(); } }} />
        </Field>
        <TechDetails summary={text.rules}><p className="m-0 text-xs text-muted-foreground">{text.help}</p></TechDetails>
      </FormSection>
    </FormPanel>}
    result={<ResultPanel title={text.result} empty={!result} emptyText={text.empty}>
      {result && <div className="flex flex-col gap-4">
        <DataList items={[
          { key: "type", label: text.type, children: isText ? text.text : text.binary },
          { key: "bytes", label: text.bytes, children: result.byte_length },
        ]} />
        {isText ? <>
          <Field label={text.text} htmlFor="base64-text" extra={<CopyButton value={result.content.text} label={text.copyText} />}>
            <Input.TextArea id="base64-text" readOnly rows={9} value={result.content.text} className="!font-mono !text-xs" />
          </Field>
          <TechDetails summary={text.hex}>{hexResult}</TechDetails>
        </> : <><p className="m-0 text-xs text-muted-foreground">{text.binaryHint}</p>{hexResult}</>}
      </div>}
    </ResultPanel>}
  />;
}
