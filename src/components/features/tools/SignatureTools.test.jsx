import React from "react";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import SignatureTools from "./SignatureTools.jsx";
import { inspectSignatureMessage, recoverMessageSigner, prepareMessageSignature, executeMessageSignature } from "../../../native/signatures.js";
import { importSessionIdentity, revokeSessionIdentity, getOperation, cancelOperation } from "../../../native/client.js";
vi.mock("../../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "en" }) }));
vi.mock("../../../native/signatures.js", () => ({ inspectSignatureMessage:vi.fn(),recoverMessageSigner:vi.fn(),prepareMessageSignature:vi.fn(),executeMessageSignature:vi.fn() }));
vi.mock("../../../native/client.js", () => ({ importSessionIdentity:vi.fn(),revokeSessionIdentity:vi.fn(),getOperation:vi.fn(),cancelOperation:vi.fn() }));
vi.mock("../../../state/TaskCenterContext.jsx", () => ({ OperationLink: ({id}) => <button>Operation #{id}</button> }));
vi.mock("../../shared/SensitiveField.jsx", () => ({ default: ({value,setValue,disabled}) => <input aria-label="Secret" value={value} disabled={disabled} onChange={e=>setValue(e.target.value)} /> }));
vi.mock("../../kit/workspace.jsx", () => ({
  ToolLayout: ({form,result})=><>{form}{result}</>, FormPanel:({children,footer})=><>{children}{footer}</>, FormSection:({children})=><>{children}</>,
  StateTag:({children})=><span>{children}</span>, StatusBanner:({title,meta,actions})=><div>{title}{meta}{actions}</div>,
  Field:({children})=><>{children}</>, Hint:({children})=><div>{children}</div>, Mono:({children})=><span>{children}</span>,
  ResultPanel:({children})=><>{children}</>, DataList:({items})=><div>{items.filter(Boolean).map(item=><div key={item.key}>{item.label}{item.children}</div>)}</div>,
  TechDetails:({children})=><>{typeof children==='function'?children():children}</>,
}));
vi.mock("antd",()=>{
  const Input=({value,onChange,disabled,"aria-label":label})=><input aria-label={label} value={value} onChange={onChange} disabled={disabled}/>;
  Input.TextArea=function TextArea({value,onChange,disabled,"aria-label":label}) {return <textarea aria-label={label} value={value} onChange={onChange} disabled={disabled}/>;};
  return {Input,Alert:({title})=><div role="alert">{title}</div>,Button:({children,onClick,disabled,loading,"aria-label":label})=><button aria-label={label} onClick={onClick} disabled={disabled||loading}>{children}</button>,
    Segmented:({value,options,onChange,disabled,"aria-label":label})=><select aria-label={label} value={value} disabled={disabled} onChange={e=>onChange(e.target.value)}>{options.map(option=><option key={option.value} value={option.value}>{option.label}</option>)}</select>};
});
const preview={intent:{kind:"personal",encoding:"utf8",message:"Hello"},signing_digest:"reviewed-digest",message_hash:"message-hash",message_bytes:5,warnings:[]};
const record={id:7,state:"prepared",plan_digest:"plan-digest",plan_snapshot:{kind:"evm_message_signature",sender:"0xsender",preview}};
const signed={...record,state:"succeeded",result:{value:JSON.stringify({preview,recovered_address:"0xsender",canonical_signature:"signed-value",compact_signature:"compact-value",matches_expected:true})}};
beforeEach(()=>{vi.resetAllMocks();importSessionIdentity.mockResolvedValue({reference:"session",address:"0xsender"});prepareMessageSignature.mockResolvedValue(record);executeMessageSignature.mockResolvedValue(signed);getOperation.mockResolvedValue(record);});
async function prepare(){fireEvent.change(screen.getByLabelText("Signature action"),{target:{value:"sign"}});fireEvent.change(screen.getByLabelText("Secret"),{target:{value:"synthetic-key"}});fireEvent.change(screen.getByLabelText("Message"),{target:{value:"Hello"}});await act(async()=>fireEvent.click(screen.getByText("Prepare signature plan")));}
it("requires complete preview and a second explicit click before signing",async()=>{render(<SignatureTools/>);await prepare();expect(executeMessageSignature).not.toHaveBeenCalled();expect(screen.getByText("reviewed-digest")).toBeVisible();expect(screen.getByLabelText("Complete message")).toHaveTextContent("Hello");await act(async()=>fireEvent.click(screen.getByText("Confirm signature")));expect(executeMessageSignature).toHaveBeenCalledTimes(1);expect(await screen.findByText("signed-value")).toBeVisible();});
it("editing and restoring a message never revives a previous confirmation",async()=>{render(<SignatureTools/>);await prepare();fireEvent.change(screen.getByLabelText("Message"),{target:{value:"changed"}});fireEvent.change(screen.getByLabelText("Message"),{target:{value:"Hello"}});expect(screen.queryByText("Confirm signature")).toBeNull();expect(executeMessageSignature).not.toHaveBeenCalled();});
it("hiding expires confirmation and reopening only reads the existing record",async()=>{const view=render(<SignatureTools/>);await prepare();view.rerender(<SignatureTools active={false}/>);view.rerender(<SignatureTools/>);await act(async()=>{});expect(screen.queryByText("Confirm signature")).toBeNull();expect(getOperation).toHaveBeenCalledWith(7);expect(executeMessageSignature).not.toHaveBeenCalled();});
it("switching away from signing clears an unimported secret",()=>{render(<SignatureTools/>);fireEvent.change(screen.getByLabelText("Signature action"),{target:{value:"sign"}});fireEvent.change(screen.getByLabelText("Secret"),{target:{value:"unimported-secret"}});fireEvent.change(screen.getByLabelText("Signature action"),{target:{value:"recover"}});fireEvent.change(screen.getByLabelText("Signature action"),{target:{value:"sign"}});expect(screen.getByLabelText("Secret")).toHaveValue("");});
it("recovering needs no identity and passes original typed JSON text",async()=>{recoverMessageSigner.mockResolvedValue({preview,recovered_address:"address",canonical_signature:"rsv",compact_signature:"compact"});render(<SignatureTools/>);fireEvent.change(screen.getByLabelText("Signature standard"),{target:{value:"typed_data"}});const json='{"message":{"value":"9007199254740993"}}';fireEvent.change(screen.getByLabelText("Complete typed data JSON"),{target:{value:json}});await act(async()=>fireEvent.click(screen.getByText("Recover signer")));expect(recoverMessageSigner).toHaveBeenCalledWith(expect.objectContaining({intent:{kind:"typed_data",json}}),expect.anything());expect(importSessionIdentity).not.toHaveBeenCalled();});
it("a lost execute response can only query the durable result",async()=>{executeMessageSignature.mockRejectedValue(new Error("reply lost"));render(<SignatureTools/>);await prepare();await act(async()=>fireEvent.click(screen.getByText("Confirm signature")));expect(screen.queryByText("Confirm signature")).toBeNull();getOperation.mockResolvedValue(signed);await act(async()=>fireEvent.click(screen.getByText("Check operation result")));expect(executeMessageSignature).toHaveBeenCalledTimes(1);expect(screen.getByText("signed-value")).toBeVisible();});
it("late preparation after hiding is discarded and never signs",async()=>{let finish;prepareMessageSignature.mockImplementation(()=>new Promise(resolve=>{finish=resolve;}));const view=render(<SignatureTools/>);await prepare();view.rerender(<SignatureTools active={false}/>);await act(async()=>finish(record));expect(screen.queryByText("Confirm signature")).toBeNull();expect(executeMessageSignature).not.toHaveBeenCalled();expect(revokeSessionIdentity).not.toHaveBeenCalled();});
it("changing identity permanently discards the old confirmation",async()=>{render(<SignatureTools/>);await prepare();fireEvent.click(screen.getByText("Change"));fireEvent.click(screen.getByText("Cancel change"));expect(screen.queryByText("Confirm signature")).toBeNull();});
it("cancels prepared plans without executing them",async()=>{render(<SignatureTools/>);await prepare();getOperation.mockResolvedValue({...record,state:"cancelled"});await act(async()=>fireEvent.click(screen.getByText("Cancel signature plan")));expect(cancelOperation).toHaveBeenCalledWith(7);expect(executeMessageSignature).not.toHaveBeenCalled();expect(screen.queryByText("Confirm signature")).toBeNull();});
it("inspecting a message never imports or uses a signing key",async()=>{inspectSignatureMessage.mockResolvedValue(preview);render(<SignatureTools/>);await act(async()=>fireEvent.click(screen.getByText("Inspect digest")));expect(screen.getByText("reviewed-digest")).toBeVisible();expect(importSessionIdentity).not.toHaveBeenCalled();expect(executeMessageSignature).not.toHaveBeenCalled();});

it("shows localized operation status and limits signing warnings to confirmation", async () => {
  recoverMessageSigner.mockResolvedValue({ preview, recovered_address: "0xsender", canonical_signature: "rsv", compact_signature: "compact" });
  render(<SignatureTools />);
  await act(async () => fireEvent.click(screen.getByText("Recover signer")));
  expect(screen.getByText("EOA signer recovery")).toBeVisible();
  expect(screen.queryByText(/This signature can authorize/)).toBeNull();
  expect(screen.queryByText(/A signature can authorize/)).toBeNull();
  await prepare();
  expect(screen.getByText("Prepared")).toBeVisible();
  expect(screen.queryByText("prepared")).toBeNull();
  expect(screen.getByText(/A signature can authorize/)).toBeVisible();
});

it("prepares offline authorization through session review and never signs on scheme selection", async () => {
  render(<SignatureTools />);
  fireEvent.change(screen.getByLabelText("Signature standard"), { target: { value: "authorization" } });
  fireEvent.change(screen.getByLabelText("Signature action"), { target: { value: "sign" } });
  fireEvent.change(screen.getByLabelText("Authorization chain ID"), { target: { value: "0" } });
  fireEvent.change(screen.getByLabelText("Delegate address"), { target: { value: "0x1111111111111111111111111111111111111111" } });
  fireEvent.change(screen.getByLabelText("Authority nonce"), { target: { value: "9007199254740993" } });
  fireEvent.change(screen.getByLabelText("Secret"), { target: { value: "synthetic-key" } });
  expect(prepareMessageSignature).not.toHaveBeenCalled();
  await act(async () => fireEvent.click(screen.getByText("Prepare signature plan")));
  expect(prepareMessageSignature).toHaveBeenCalledWith(expect.objectContaining({ identityRef: "session", intent: { kind: "authorization", chain_id: "0", address: "0x1111111111111111111111111111111111111111", nonce: "9007199254740993" } }), expect.anything());
  expect(executeMessageSignature).not.toHaveBeenCalled();
  expect(screen.getByText(/Chain ID 0 permits replay/)).toBeVisible();
});
