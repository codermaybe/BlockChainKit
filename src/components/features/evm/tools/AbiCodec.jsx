import { useToolActive } from "../../../../state/ToolLifecycleContext.jsx";
import { useToolNavigation } from "../../../../state/ToolNavigationContext.jsx";
import { useEffect, useRef, useState } from "react";
import { Alert, Button, Input, Segmented, Select } from "antd";
import { ArrowDown, ArrowUp, Plus, Trash2 } from "lucide-react";

import { ABI_CODEC_EXAMPLES, ABI_CODEC_LIMITS, ABI_CODEC_MODES, composeCodecSignature } from "../../../../config/abiCodec.js";
import { CONTRACT_PRESETS } from "../../../../config/abis.js";
import { useAbiDescription } from "../../../../hooks/useAbiDescription.js";
import { decodeEvmAbi, describeEvmCodecSignature, encodeEvmAbi } from "../../../../native/client.js";
import { useI18n } from "../../../../lib/i18n.jsx";
import { CopyButton, TechDetails, DataList, Field, FormPanel, FormSection, Hint, Mono, ResultPanel, StateTag, ToolLayout } from "../../../kit/workspace.jsx";
import ContractSourceControl from "../../../shared/ContractSourceControl.jsx";

const TEXT = {
  zh: { definitionSource: "定义来源", abiSource: "选择 ABI 函数", advancedSource: "高级：签名 / 参数", function: "函数", chooseFunction: "按函数名、完整签名或 selector 搜索", chooseFirst: "选择 ABI 和函数后填写参数。", noFunctions: "此 ABI 没有函数。", parsing: "正在读取函数参数…", retry: "重新读取函数" },
  en: { definitionSource: "Definition source", abiSource: "Choose an ABI function", advancedSource: "Advanced: signature / parameters", function: "Function", chooseFunction: "Search by name, full signature, or selector", chooseFirst: "Choose an ABI and a function to fill its parameters.", noFunctions: "This ABI contains no functions.", parsing: "Reading function parameters…", retry: "Read function again" },
};

// Compose a draft only from Native's canonical types; Native parses the result.
function functionDefinition(fn) {
  const parameters = values => values.map(param => `${param.type}${param.name ? ` ${param.name}` : ""}`).join(",");
  return `${fn.name}(${parameters(fn.inputs)})${fn.outputs.length ? `(${parameters(fn.outputs)})` : ""}`;
}

export default function AbiCodec({ active: requestedActive = true }) {
  const active = useToolActive(requestedActive);
  const { t, format, locale } = useI18n();
  const text = TEXT[locale] || TEXT.en;
  const { request } = useToolNavigation();
  const appliedHandoff = useRef(null);
  const [view, setView] = useState("encode");
  const [encoder, setEncoder] = useState({ mode: "calldata", source: "signature", signature: "", name: "", rows: [], applied: null });
  const [decoder, setDecoder] = useState({ mode: "calldata", signature: "", data: "" });
  const [definitionSource, setDefinitionSource] = useState("abi");
  const [abiDocument, setAbiDocument] = useState({ abi: "", source: null, label: "" });
  const [selectedFunction, setSelectedFunction] = useState("");
  const [abiDraft, setAbiDraft] = useState(null);
  const [abiIssue, setAbiIssue] = useState(null);
  const [parseAttempt, setParseAttempt] = useState(0);
  const [snapshot, setSnapshot] = useState(null);
  const [failure, setFailure] = useState(null);
  const [pending, setPending] = useState("");
  const revision = useRef(0);
  const nextRow = useRef(0);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = active;
    setPending("");
    return () => { mounted.current = false; revision.current += 1; };
  }, [active]);
  useEffect(() => {
    if (!active || request?.payload?.kind !== "abi-decode" || appliedHandoff.current === request.token) return;
    appliedHandoff.current = request.token;
    revision.current += 1;
    setSnapshot(null); setFailure(null); setPending("");
    setDecoder({ mode: "calldata", signature: "", data: request.payload.data });
    setDefinitionSource("abi"); setSelectedFunction(""); setAbiDraft(null); setAbiIssue(null);
    setView("decode");
  }, [active, request]);

  const mode = view === "encode" ? encoder.mode : decoder.mode;
  const { description, loading: abiLoading, error: abiError } = useAbiDescription(abiDocument.abi, active && definitionSource === "abi");
  const selected = description.functions.find(fn => fn.signature === selectedFunction);
  const definition = selected ? functionDefinition(selected) : "";
  const abiKey = JSON.stringify([abiDocument.abi, selectedFunction, mode]);
  const appliedAbiKey = abiDraft?.key;
  const readyAbi = selected && appliedAbiKey === abiKey ? abiDraft : null;
  const parseError = abiIssue?.key === abiKey ? abiIssue.error : null;
  useEffect(() => {
    if (!active || definitionSource !== "abi" || !definition || appliedAbiKey === abiKey) return;
    let live = true;
    describeEvmCodecSignature(definition, mode).then(schema => {
      if (!live) return;
      const params = mode === "output" ? schema.outputs : schema.inputs;
      setAbiDraft({ key: abiKey, schema, rows: params.map(param => ({ id: ++nextRow.current, name: param.name || "", type: param.type, value: "" })) });
      setAbiIssue(null);
    }, error => { if (live) setAbiIssue({ key: abiKey, error }); });
    return () => { live = false; };
  }, [active, definitionSource, definition, mode, abiKey, appliedAbiKey, parseAttempt]);

  const signature = definitionSource === "abi" ? readyAbi ? definition : "" : view === "decode" ? decoder.signature : encoder.source === "signature" ? encoder.signature : composeCodecSignature(encoder.name, encoder.rows, encoder.mode);
  const hasAppliedSignature = encoder.applied?.signature === encoder.signature && encoder.applied?.mode === encoder.mode;
  const rowsVisible = definitionSource === "abi" ? !!readyAbi : encoder.source === "rows" || hasAppliedSignature;
  const editableRows = definitionSource === "advanced" && encoder.source === "rows";
  const rows = definitionSource === "abi" ? readyAbi?.rows || [] : encoder.rows;
  const makeRow = (param, value = "") => ({ id: ++nextRow.current, name: param.name || "", type: param.type, value });

  function invalidate() {
    revision.current += 1;
    setSnapshot(null);
    setFailure(null);
    setPending("");
  }
  function editEncoder(patch) {
    invalidate();
    setEncoder((current) => ({ ...current, ...patch }));
  }
  function editDecoder(patch) {
    invalidate();
    setDecoder((current) => ({ ...current, ...patch }));
  }
  function updateRow(id, patch) {
    if (definitionSource === "abi") {
      invalidate();
      setAbiDraft(current => ({ ...current, rows: current.rows.map(row => row.id === id ? { ...row, ...patch } : row) }));
    } else editEncoder({ rows: encoder.rows.map((row) => row.id === id ? { ...row, ...patch } : row) });
  }
  function moveRow(index, delta) {
    const rows = [...encoder.rows];
    [rows[index], rows[index + delta]] = [rows[index + delta], rows[index]];
    editEncoder({ rows });
  }
  async function run(kind, action, accept) {
    if (!active || !mounted.current || pending) return;
    const ticket = ++revision.current;
    setSnapshot(null);
    setFailure(null);
    setPending(kind);
    try {
      const result = await action();
      if (mounted.current && revision.current === ticket) accept(result);
    } catch (error) {
      if (mounted.current && revision.current === ticket) setFailure(error);
    } finally {
      if (mounted.current && revision.current === ticket) setPending("");
    }
  }
  function applySignature() {
    return run("signature", () => describeEvmCodecSignature(encoder.signature, encoder.mode), (schema) => {
      const params = encoder.mode === "output" ? schema.outputs : schema.inputs;
      setEncoder((current) => ({ ...current, name: schema.name,
        rows: params.map((param, index) => makeRow(param, current.rows[index]?.type === param.type ? current.rows[index].value : "")),
        applied: { signature: encoder.signature, mode: encoder.mode },
      }));
    });
  }
  function changeSource(source) {
    if (source === "rows") {
      editEncoder({ source, rows: hasAppliedSignature ? encoder.rows : [], name: hasAppliedSignature ? encoder.name : "" });
    } else {
      editEncoder({ source, signature, applied: null });
    }
  }
  function changeMode(value) {
    if (view === "encode") editEncoder({ mode: value, applied: null, rows: [] });
    else editDecoder({ mode: value });
  }
  function sendToDecode() {
    const { schema, data } = snapshot;
    invalidate();
    setDecoder({ mode: schema.mode, signature: schema.signature, data });
    setDefinitionSource("advanced");
    setView("decode");
  }
  function sendToEncode() {
    const { schema, parameters } = snapshot;
    invalidate();
    setEncoder({ mode: schema.mode, source: "signature", signature: schema.signature, name: schema.name,
      rows: parameters.map((param) => makeRow(param, param.input)), applied: { signature: schema.signature, mode: schema.mode } });
    setDefinitionSource("advanced");
    setView("encode");
  }
  const argumentError = failure?.detail?.field === "args" ? failure.detail.parameter_index : null;
  const errorPanel = failure ? <Alert type="error" showIcon title={failure.message} description={failure.detail?.expected_selector ? `${t("codec.expectedSelector")}: ${failure.detail.expected_selector}` : undefined} /> : null;
  const modeOptions = ABI_CODEC_MODES.map((value) => ({ value, label: t(`codec.mode.${value}`) }));
  const generateDisabled = definitionSource === "abi" ? !readyAbi : !signature.trim() || (encoder.source === "signature" && !hasAppliedSignature)
    || (encoder.source === "rows" && encoder.mode === "calldata" && !encoder.name.trim()) || encoder.rows.some((row) => !row.type.trim());

  const form = <FormPanel footer={<>
    {errorPanel}
    <Button type="primary" block loading={pending === view} disabled={!!pending || (view === "encode" ? generateDisabled : !signature.trim() || !decoder.data.trim())}
      onClick={() => view === "encode"
        ? run("encode", () => encodeEvmAbi(signature, encoder.mode, rows.map((row) => row.value)), setSnapshot)
        : run("decode", () => decodeEvmAbi(signature, decoder.mode, decoder.data), setSnapshot)}>
      {t(view === "encode" ? "codec.generate" : "codec.decode")}
    </Button>
  </>}>
    <FormSection title={t("codec.definition")}>
      <Segmented block aria-label={text.definitionSource} value={definitionSource} options={[
        { value: "abi", label: text.abiSource }, { value: "advanced", label: text.advancedSource },
      ]} onChange={source => { invalidate(); setDefinitionSource(source); }} />
      <Field label={t("codec.mode")}>
        <Select aria-label={t("codec.mode")} title={t(`codec.hint.${mode}`)} className="w-full" value={mode} options={modeOptions} onChange={changeMode} />
      </Field>
      <div hidden={definitionSource !== "abi"}>
        <ContractSourceControl active={active && definitionSource === "abi"} presets={CONTRACT_PRESETS} value={abiDocument}
          onApply={document => { invalidate(); setAbiDocument(document); setSelectedFunction(""); setAbiDraft(null); setAbiIssue(null); }} />
      </div>
      {definitionSource === "abi" ? <>
        <Field label={text.function}>
          <Select aria-label={text.function} className="w-full" value={selectedFunction || undefined} placeholder={text.chooseFunction}
            loading={abiLoading} disabled={!active || abiLoading || !description.functions.length}
            showSearch={{ optionFilterProp: "searchText" }}
            options={description.functions.map(fn => ({ value: fn.signature, label: `${fn.signature} · ${fn.selector}`, searchText: `${fn.name} ${fn.signature} ${fn.selector}` }))}
            onChange={value => { invalidate(); setSelectedFunction(value); setAbiDraft(null); setAbiIssue(null); setParseAttempt(attempt => attempt + 1); }} />
        </Field>
        {abiError && <Alert type="error" showIcon title={abiError} />}
        {abiDocument.abi && !abiLoading && !abiError && !description.functions.length && <p className="m-0 text-xs text-muted-foreground">{text.noFunctions}</p>}
        {parseError && <Alert type="error" showIcon title={parseError.message} description={<Button onClick={() => { setAbiIssue(null); setParseAttempt(attempt => attempt + 1); }}>{text.retry}</Button>} />}
      </> : <>
      {view === "encode" && <Segmented block aria-label={t("codec.source")} value={encoder.source} options={[
        { value: "signature", label: t("codec.signatureSource") }, { value: "rows", label: t("codec.rowSource") },
      ]} onChange={changeSource} />}
      {view === "decode" || encoder.source === "signature" ? <>
        <Field label={t("codec.signature")} htmlFor="codec-signature">
          <Input.TextArea id="codec-signature" autoSize={{ minRows: 2, maxRows: 5 }} spellCheck={false} className="!font-mono !text-xs"
            maxLength={ABI_CODEC_LIMITS.signature} value={signature} placeholder={ABI_CODEC_EXAMPLES[mode]}
            aria-invalid={failure?.detail?.field === "signature"}
            onChange={(event) => view === "encode" ? editEncoder({ signature: event.target.value }) : editDecoder({ signature: event.target.value })} />
        </Field>
        {view === "encode" && <Button loading={pending === "signature"} disabled={!signature.trim() || !!pending} onClick={applySignature}>{t("codec.applySignature")}</Button>}
      </> : <>
        <Field label={t("codec.functionName")} htmlFor="codec-name" hint={mode === "calldata" ? t("codec.nameRequired") : t("codec.nameOptional")}>
          <Input id="codec-name" value={encoder.name} maxLength={128} placeholder="f" spellCheck={false} onChange={(event) => editEncoder({ name: event.target.value })} />
        </Field>
        <Field label={t("codec.generatedSignature")}><Mono>{signature}</Mono></Field>
      </>}
      </>}
    </FormSection>
    {view === "encode" ? <FormSection title={t("codec.parameters")} extra={rowsVisible ? <StateTag>{`${rows.length} / ${ABI_CODEC_LIMITS.parameters}`}</StateTag> : null}>
      {!rowsVisible ? <p className="m-0 text-xs text-muted-foreground">{definitionSource === "abi" ? selected && !parseError ? text.parsing : text.chooseFirst : t("codec.applyFirst")}</p> : <>
        {!rows.length && <p className="m-0 text-xs text-muted-foreground">{t("codec.noParameters")}</p>}
        {rows.map((row, index) => <div key={row.id} className={editableRows ? "flex flex-col gap-2 rounded-md border border-border bg-muted/20 p-3" : "flex min-w-0 flex-col gap-1"}>
          {editableRows && <><div className="flex items-center justify-between gap-2">
            <span className="text-xs font-medium text-muted-foreground">{format("codec.parameter", { index: index + 1 })}</span>
            <div className="flex gap-1">
              <Button type="text" size="small" aria-label={format("codec.moveUp", { index: index + 1 })} disabled={index === 0} icon={<ArrowUp className="size-3.5" />} onClick={() => moveRow(index, -1)} />
              <Button type="text" size="small" aria-label={format("codec.moveDown", { index: index + 1 })} disabled={index === encoder.rows.length - 1} icon={<ArrowDown className="size-3.5" />} onClick={() => moveRow(index, 1)} />
              <Button type="text" size="small" danger aria-label={format("codec.remove", { index: index + 1 })} icon={<Trash2 className="size-3.5" />} onClick={() => editEncoder({ rows: encoder.rows.filter((item) => item.id !== row.id) })} />
            </div>
          </div>
          <div className="grid grid-cols-2 gap-2">
            <Field label={t("codec.type")} htmlFor={`codec-type-${row.id}`}>
              <Input id={`codec-type-${row.id}`} aria-label={format("codec.typeAt", { index: index + 1 })} value={row.type} maxLength={1024} placeholder="uint256" spellCheck={false} onChange={(event) => updateRow(row.id, { type: event.target.value })} />
            </Field>
            <Field label={t("codec.parameterName")} htmlFor={`codec-param-name-${row.id}`}>
              <Input id={`codec-param-name-${row.id}`} value={row.name} maxLength={128} placeholder={t("codec.optional")} onChange={(event) => updateRow(row.id, { name: event.target.value })} />
            </Field>
          </div></>}
          <Field label={editableRows ? t("codec.value") : `${row.name || format("codec.parameter", { index: index + 1 })} · ${row.type}`} htmlFor={`codec-value-${row.id}`}>
            <Input.TextArea id={`codec-value-${row.id}`} aria-label={format("codec.valueAt", { index: index + 1 })} aria-invalid={argumentError === index} aria-describedby={argumentError === index ? `codec-error-${row.id}` : undefined}
              value={row.value} maxLength={ABI_CODEC_LIMITS.value} spellCheck={false} className="!font-mono !text-xs" autoSize={{ minRows: 1, maxRows: 6 }} onChange={(event) => updateRow(row.id, { value: event.target.value })} />
          </Field>
          {argumentError === index && <p id={`codec-error-${row.id}`} className="m-0 text-xs text-destructive">{failure.message}</p>}
        </div>)}
        {editableRows && <Button icon={<Plus className="size-3.5" />} disabled={encoder.rows.length >= ABI_CODEC_LIMITS.parameters}
          onClick={() => editEncoder({ rows: [...encoder.rows, makeRow({ type: "uint256" })] })}>{t("codec.addParameter")}</Button>}
        <TechDetails summary={t("codec.formatHelp")}><p className="m-0 text-xs text-muted-foreground">{t("codec.valueHint")}</p></TechDetails>
      </>}
    </FormSection> : <FormSection title={t("codec.rawData")}>
      <Field label={t("codec.hexData")} htmlFor="codec-data">
        <Input.TextArea id="codec-data" aria-invalid={failure?.detail?.field === "data"} rows={8} value={decoder.data} maxLength={ABI_CODEC_LIMITS.data} placeholder="0x…" spellCheck={false} className="!font-mono !text-xs" onChange={(event) => editDecoder({ data: event.target.value })} />
      </Field>
    </FormSection>}
  </FormPanel>;

  const result = <ResultPanel title={t(view === "encode" ? "codec.encodedResult" : "codec.decodedResult")} empty={!snapshot} emptyText={t(view === "encode" ? "codec.encodeEmpty" : "codec.decodeEmpty")}
    extra={snapshot ? <Button size="small" onClick={view === "encode" ? sendToDecode : sendToEncode}>{t(view === "encode" ? "codec.sendToDecode" : "codec.sendToEncode")}</Button> : null}>
    {snapshot && <div className="flex flex-col gap-4">
      <DataList items={[
        { key: "mode", label: t("codec.mode"), children: t(`codec.mode.${snapshot.schema.mode}`) },
        { key: "size", label: t("codec.bytes"), children: (snapshot.data.length - 2) / 2 },
        { key: "signature", label: t("codec.signature"), wide: true, children: <Mono>{snapshot.schema.signature}</Mono> },
        snapshot.schema.mode === "calldata" && { key: "selector", label: "Selector", children: <Mono>{snapshot.schema.selector}</Mono> },
      ]} />
      {view === "encode" ? <Field label={t("codec.hexData")} htmlFor="codec-encoded-data" extra={<CopyButton value={snapshot.data} label={t("action.copy")} />}>
        <Input.TextArea id="codec-encoded-data" readOnly rows={8} value={snapshot.data} className="!font-mono !text-xs" />
      </Field> : <>
        {snapshot.data !== snapshot.canonical_data && <Hint tone="warning">{t("codec.nonCanonical")}</Hint>}
        <div className="flex flex-col gap-3">
          {!snapshot.parameters.length && <p className="m-0 text-xs text-muted-foreground">{t("codec.noParameters")}</p>}
          {snapshot.parameters.map((param, index) => <div key={index} className="min-w-0 rounded-md border border-border bg-muted/20 p-3">
            <div className="mb-2 flex flex-wrap items-center gap-2 text-xs text-muted-foreground"><span>{format("codec.parameter", { index: index + 1 })}{param.name ? ` · ${param.name}` : ""}</span><StateTag>{param.type}</StateTag></div>
            <pre className="m-0 whitespace-pre-wrap break-all font-mono text-xs text-foreground">{typeof param.value === "string" ? JSON.stringify(param.value) : JSON.stringify(param.value, null, 2)}</pre>
          </div>)}
        </div>
        <CopyButton value={JSON.stringify(snapshot.parameters.map(({ name, type, value }) => ({ name, type, value })), null, 2)} label={t("codec.copyJson")} />
      </>}
    </div>}
  </ResultPanel>;

  return <ToolLayout
    toolbar={<Segmented className="self-start" aria-label={t("codec.direction")} value={view} options={[{ value: "encode", label: "Encode" }, { value: "decode", label: "Decode" }]}
      onChange={(value) => { invalidate(); setView(value); }} />}
    form={form} result={result}
  />;
}
