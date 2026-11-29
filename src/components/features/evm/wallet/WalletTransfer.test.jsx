import React from "react";
import {act,fireEvent,render,screen} from "@testing-library/react";
import {beforeEach,expect,it,vi} from "vitest";
import { prepareAdvancedTransfer } from "../../../../native/advancedTransfer.js";
import { TransferForm as WalletTransfer } from "./WalletTransfer.jsx";
import {importSessionIdentity,prepareEvmWrite,revokeSessionIdentity} from "../../../../native/client.js";
let chain;
vi.mock("../../../../native/advancedTransfer.js", () => ({ prepareAdvancedTransfer: vi.fn() }));
vi.mock("../../../../hooks/useChainRpc.js",()=>({useChainRpc:()=>chain}));
vi.mock("../../../../lib/i18n.jsx",()=>({useI18n:()=>({locale:"zh"})}));
vi.mock("../../../../native/client.js",()=>({importSessionIdentity:vi.fn(),prepareEvmWrite:vi.fn(),revokeSessionIdentity:vi.fn()}));
vi.mock("../../../shared/ChainRpcSelector.jsx",()=>({default:()=>null}));
vi.mock("../../../shared/SensitiveField.jsx",()=>({default:({value,setValue,disabled})=><input aria-label="Signing draft" value={value} disabled={disabled} onChange={event=>setValue(event.target.value)}/>}));
vi.mock("../../../shared/WriteOperationPanel.jsx",()=>({default:({operation})=>operation?<span>Plan #{operation.id}</span>:null}));
vi.mock("antd",()=>({Card:({children})=><div>{children}</div>,Space:({children})=><div>{children}</div>,Alert:({title})=><div role="alert">{title}</div>,Typography:{Text:({children})=><span>{children}</span>},Button:({children,onClick,loading,disabled,"aria-label":label})=><button aria-label={label} disabled={loading||disabled} onClick={onClick}>{children}</button>,Input:Object.assign(({value,onChange,disabled,"aria-label":label})=><input aria-label={label} value={value} onChange={onChange} disabled={disabled}/>, {TextArea: ({value,onChange,disabled,"aria-label":label})=><textarea aria-label={label} value={value} onChange={onChange} disabled={disabled}/>})}));
beforeEach(()=>{vi.clearAllMocks();chain={chainKey:"eth",chainId:1,rpc:"https://rpc.example",symbol:"ETH"};importSessionIdentity.mockResolvedValue({reference:"opaque-native-identity",address:"public-address"});});
it("imports a signing draft once and hides its prepared plan as soon as a new signing draft is entered",async()=>{
 prepareEvmWrite.mockResolvedValueOnce({id:7});render(<WalletTransfer/>);
 fireEvent.change(screen.getByLabelText("Signing draft"),{target:{value:"synthetic-session-secret"}});
 await act(async()=>fireEvent.click(screen.getByText("准备交易计划")));
 expect(importSessionIdentity).toHaveBeenCalledWith("synthetic-session-secret");expect(screen.queryByLabelText("Signing draft")).toBeNull();expect(screen.getByText("Plan #7")).toBeTruthy();
 fireEvent.click(screen.getByText("更换"));
 fireEvent.change(screen.getByLabelText("Signing draft"),{target:{value:"replacement-draft"}});expect(screen.queryByText("Plan #7")).toBeNull();
});
it("releases a pending preparation view on RPC changes without authorizing or presenting its late write plan",async()=>{
 let finish;prepareEvmWrite.mockImplementationOnce(()=>new Promise(resolve=>{finish=resolve;}));const view=render(<WalletTransfer/>);
 fireEvent.change(screen.getByLabelText("Signing draft"),{target:{value:"synthetic-session-secret"}});await act(async()=>fireEvent.click(screen.getByText("准备交易计划")));
 const signal=prepareEvmWrite.mock.calls[0][1].signal;chain={...chain,rpc:"https://new.example"};view.rerender(<WalletTransfer/>);expect(signal.aborted).toBe(true);
 await act(async()=>finish({id:7}));expect(screen.queryByText("Plan #7")).toBeNull();expect(screen.getByText("准备交易计划").disabled).toBe(false);
});

it("forgets the Native identity explicitly and clears the draft and confirmation before the reply",async()=>{
 let finish; revokeSessionIdentity.mockImplementationOnce(()=>new Promise(resolve=>{finish=resolve;}));
 prepareEvmWrite.mockResolvedValueOnce({id:7});render(<WalletTransfer/>);
 fireEvent.change(screen.getByLabelText("Signing draft"),{target:{value:"synthetic-session-secret"}});
 await act(async()=>fireEvent.click(screen.getByText("准备交易计划")));
 fireEvent.click(screen.getByText("更换"));
 fireEvent.change(screen.getByLabelText("Signing draft"),{target:{value:"replacement-draft"}});
 fireEvent.click(screen.getByRole("button", { name: "忘记签名身份" }));
 expect(revokeSessionIdentity).toHaveBeenCalledWith("opaque-native-identity");
 expect(screen.getByLabelText("Signing draft")).toHaveValue("");
 expect(screen.getByLabelText("Signing draft")).toBeDisabled();
 expect(screen.getByText("准备交易计划")).toBeDisabled();
 expect(screen.queryByText("Plan #7")).toBeNull();
 expect(screen.getByText("public-address")).toBeInTheDocument();
 await act(async()=>finish());
 expect(screen.queryByText("public-address")).toBeNull();
 expect(screen.getByRole("status")).toHaveTextContent("已忘记签名身份");
 await act(async()=>fireEvent.click(screen.getByText("准备交易计划")));
 expect(screen.getByRole("alert")).toHaveTextContent("请导入当前会话的签名私钥");
 expect(prepareEvmWrite).toHaveBeenCalledTimes(1);
});

it("keeps a failed forget visible and preserves the identity for an explicit retry",async()=>{
 revokeSessionIdentity.mockRejectedValueOnce(new Error("Native unavailable")).mockResolvedValueOnce();
 prepareEvmWrite.mockResolvedValueOnce({id:7});render(<WalletTransfer/>);
 fireEvent.change(screen.getByLabelText("Signing draft"),{target:{value:"synthetic-session-secret"}});
 await act(async()=>fireEvent.click(screen.getByText("准备交易计划")));
 await act(async()=>fireEvent.click(screen.getByRole("button", { name: "忘记签名身份" })));
 expect(screen.getByRole("alert")).toHaveTextContent("忘记失败: Native unavailable");
 expect(screen.getByText("public-address")).toBeInTheDocument();
 expect(screen.queryByText("Plan #7")).toBeNull();
 expect(screen.getByRole("button", { name: "忘记签名身份" })).not.toBeDisabled();
 await act(async()=>fireEvent.click(screen.getByRole("button", { name: "忘记签名身份" })));
 expect(screen.queryByRole("alert")).toBeNull();
 expect(screen.getByRole("status")).toHaveTextContent("已忘记签名身份");
});

it("does not restore an old plan after a connection change and explicit forget",async()=>{
 let finish; prepareEvmWrite.mockImplementationOnce(()=>new Promise(resolve=>{finish=resolve;}));
 revokeSessionIdentity.mockResolvedValueOnce();const view=render(<WalletTransfer/>);
 fireEvent.change(screen.getByLabelText("Signing draft"),{target:{value:"synthetic-session-secret"}});
 await act(async()=>fireEvent.click(screen.getByText("准备交易计划")));
 expect(screen.getByRole("button", { name: "忘记签名身份" })).toBeDisabled();
 chain={...chain,rpc:"https://new.example"};view.rerender(<WalletTransfer/>);
 await act(async()=>fireEvent.click(screen.getByRole("button", { name: "忘记签名身份" })));
 await act(async()=>finish({id:7}));
 expect(screen.queryByText("Plan #7")).toBeNull();
 expect(screen.queryByText("public-address")).toBeNull();
 expect(screen.getByRole("status")).toHaveTextContent("已忘记签名身份");
});

it("accepts only one preparation when clicked twice before React updates the button",async()=>{
 let finish; prepareEvmWrite.mockImplementationOnce(()=>new Promise(resolve=>{finish=resolve;}));
 render(<WalletTransfer/>);
 fireEvent.change(screen.getByLabelText("Signing draft"),{target:{value:"synthetic-session-secret"}});
 const button=screen.getByText("准备交易计划");
 await act(async()=>{button.click();button.click();});
 expect(importSessionIdentity).toHaveBeenCalledTimes(1);
 expect(prepareEvmWrite).toHaveBeenCalledTimes(1);
 expect(screen.queryByRole("alert")).toBeNull();
 await act(async()=>finish({id:7}));
 expect(screen.getByText("Plan #7")).toBeInTheDocument();
 expect(button).not.toBeDisabled();
});

it("ignores a stale signing import after the RPC changes without preparing a write",async()=>{
 let finish;importSessionIdentity.mockImplementationOnce(()=>new Promise(resolve=>{finish=resolve;}));
 const view=render(<WalletTransfer/>);
 fireEvent.change(screen.getByLabelText("Signing draft"),{target:{value:"synthetic-session-secret"}});
 await act(async()=>fireEvent.click(screen.getByText("准备交易计划")));
 chain={...chain,rpc:"https://new.example"};view.rerender(<WalletTransfer/>);
 await act(async()=>finish({reference:"late-native-ref",address:"late-address"}));
 expect(prepareEvmWrite).not.toHaveBeenCalled();
 expect(screen.queryByText("late-address")).toBeNull();
 expect(screen.queryByRole("alert")).toBeNull();
 expect(screen.getByText("准备交易计划")).not.toBeDisabled();
});

it("discards the confirmation on change signer even if replacement is cancelled",async()=>{
 prepareEvmWrite.mockResolvedValueOnce({id:7});render(<WalletTransfer/>);
 fireEvent.change(screen.getByLabelText("Signing draft"),{target:{value:"synthetic-session-secret"}});
 await act(async()=>fireEvent.click(screen.getByText("准备交易计划")));
 expect(screen.queryByLabelText("Signing draft")).toBeNull();
 fireEvent.click(screen.getByText("更换"));
 expect(screen.queryByText("Plan #7")).toBeNull();
 fireEvent.click(screen.getByText("取消更换"));
 expect(screen.queryByLabelText("Signing draft")).toBeNull();
 expect(screen.queryByText("Plan #7")).toBeNull();
 expect(revokeSessionIdentity).not.toHaveBeenCalled();
});

it("keeps recipient and amount drafts while clearing a hidden signing draft", () => {
  const view = render(<WalletTransfer />);
  fireEvent.change(screen.getByLabelText("目标地址"), { target: { value: "recipient" } });
  fireEvent.change(screen.getByLabelText("数量"), { target: { value: "1.2" } });
  fireEvent.change(screen.getByLabelText("Signing draft"), { target: { value: "synthetic-secret" } });
  view.rerender(<WalletTransfer active={false} />);
  expect(screen.getByLabelText("Signing draft")).toHaveValue("");
  view.rerender(<WalletTransfer active />);
  expect(screen.getByLabelText("目标地址")).toHaveValue("recipient");
  expect(screen.getByLabelText("数量")).toHaveValue("1.2");
  expect(importSessionIdentity).not.toHaveBeenCalled();
  expect(prepareEvmWrite).not.toHaveBeenCalled();
});
it("ignores a preparation completed while hidden and never prepares again on return", async () => {
  let finish; prepareEvmWrite.mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
  const view = render(<WalletTransfer />);
  fireEvent.change(screen.getByLabelText("Signing draft"), { target: { value: "synthetic-secret" } });
  await act(async () => fireEvent.click(screen.getByText("准备交易计划")));
  const signal = prepareEvmWrite.mock.calls[0][1].signal;
  view.rerender(<WalletTransfer active={false} />);
  expect(signal.aborted).toBe(true);
  await act(async () => finish({ id: 7 }));
  view.rerender(<WalletTransfer active />);
  expect(screen.queryByText("Plan #7")).toBeNull();
  expect(screen.getByText("准备交易计划")).not.toBeDisabled();
  expect(prepareEvmWrite).toHaveBeenCalledTimes(1);
});

it("sends advanced fields as exact strings and invalidates the quote after any override changes", async () => {
  prepareAdvancedTransfer.mockResolvedValueOnce({ id: 8 });
  render(<WalletTransfer />);
  fireEvent.change(screen.getByLabelText("Signing draft"), { target: { value: "synthetic-secret" } });
  fireEvent.change(screen.getByLabelText("Nonce"), { target: { value: "9007199254740993" } });
  fireEvent.change(screen.getByLabelText("Max fee (Gwei)"), { target: { value: "4.000000001" } });
  fireEvent.change(screen.getByLabelText("Data (hex)"), { target: { value: "0xdeadbeef" } });
  await act(async () => fireEvent.click(screen.getByText("准备交易计划")));
  expect(prepareAdvancedTransfer).toHaveBeenCalledWith(expect.objectContaining({ intent: {
    kind: "advanced_transfer", to: "", amount: "", options: {
      nonce: "9007199254740993", max_fee_per_gas_gwei: "4.000000001", data: "0xdeadbeef",
    },
  } }), { signal: expect.any(AbortSignal) });
  expect(prepareEvmWrite).not.toHaveBeenCalled();
  expect(screen.getByText("Plan #8")).toBeInTheDocument();
  fireEvent.change(screen.getByLabelText("Gas limit"), { target: { value: "30000" } });
  expect(screen.queryByText("Plan #8")).toBeNull();
});

it.each(["目标地址", "数量", "Nonce", "Gas limit", "Max fee (Gwei)", "Priority fee (Gwei)", "Legacy Gas price（Gwei，与 1559 互斥）", "Data (hex)"])("does not restore a confirmation after editing and reverting %s", async (field) => {
  prepareEvmWrite.mockResolvedValueOnce({ id: 7 });
  render(<WalletTransfer />);
  fireEvent.change(screen.getByLabelText("Signing draft"), { target: { value: "synthetic-secret" } });
  await act(async () => fireEvent.click(screen.getByText("准备交易计划")));
  expect(screen.getByText("Plan #7")).toBeInTheDocument();
  fireEvent.change(screen.getByLabelText(field), { target: { value: "changed" } });
  fireEvent.change(screen.getByLabelText(field), { target: { value: "" } });
  expect(screen.queryByText("Plan #7")).toBeNull();
  expect(prepareEvmWrite).toHaveBeenCalledTimes(1);
});

it("cannot revive a hidden confirmation by editing and restoring the draft", async () => {
  prepareEvmWrite.mockResolvedValueOnce({ id: 7 });
  const view = render(<WalletTransfer />);
  fireEvent.change(screen.getByLabelText("Signing draft"), { target: { value: "synthetic-secret" } });
  await act(async () => fireEvent.click(screen.getByText("准备交易计划")));
  view.rerender(<WalletTransfer active={false} />);
  view.rerender(<WalletTransfer active />);
  fireEvent.change(screen.getByLabelText("Nonce"), { target: { value: "1" } });
  fireEvent.change(screen.getByLabelText("Nonce"), { target: { value: "" } });
  expect(screen.queryByText("Plan #7")).toBeNull();
  expect(prepareEvmWrite).toHaveBeenCalledTimes(1);
});
