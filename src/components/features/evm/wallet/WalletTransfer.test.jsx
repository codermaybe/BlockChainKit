import React from "react";
import {act,fireEvent,render,screen} from "@testing-library/react";
import {beforeEach,expect,it,vi} from "vitest";
import WalletTransfer from "./WalletTransfer.jsx";
import {importSessionIdentity,prepareEvmWrite} from "../../../../native/client.js";
let chain;
vi.mock("../../../../hooks/useChainRpc.js",()=>({useChainRpc:()=>chain}));
vi.mock("../../../../lib/i18n.jsx",()=>({useI18n:()=>({locale:"zh"})}));
vi.mock("../../../../native/client.js",()=>({importSessionIdentity:vi.fn(),prepareEvmWrite:vi.fn()}));
vi.mock("../../../shared/ChainRpcSelector.jsx",()=>({default:()=>null}));
vi.mock("../../../shared/SensitiveField.jsx",()=>({default:({value,setValue,disabled})=><input aria-label="Signing draft" value={value} disabled={disabled} onChange={event=>setValue(event.target.value)}/>}));
vi.mock("../../../shared/WriteOperationPanel.jsx",()=>({default:({operation})=>operation?<span>Plan #{operation.id}</span>:null}));
vi.mock("antd",()=>({Card:({children})=><div>{children}</div>,Space:({children})=><div>{children}</div>,Alert:({title})=><div>{title}</div>,Typography:{Text:({children})=><span>{children}</span>},Button:({children,onClick,loading})=><button disabled={loading} onClick={onClick}>{children}</button>,Input:({value,onChange,disabled,"aria-label":label})=><input aria-label={label} value={value} onChange={onChange} disabled={disabled}/>}));
beforeEach(()=>{vi.clearAllMocks();chain={chainKey:"eth",chainId:1,rpc:"https://rpc.example",symbol:"ETH"};importSessionIdentity.mockResolvedValue({reference:"opaque-native-identity",address:"public-address"});});
it("imports a signing draft once and hides its prepared plan as soon as a new signing draft is entered",async()=>{
 prepareEvmWrite.mockResolvedValueOnce({id:7});render(<WalletTransfer/>);
 fireEvent.change(screen.getByLabelText("Signing draft"),{target:{value:"synthetic-session-secret"}});
 await act(async()=>fireEvent.click(screen.getByText("准备交易计划")));
 expect(importSessionIdentity).toHaveBeenCalledWith("synthetic-session-secret");expect(screen.getByLabelText("Signing draft").value).toBe("");expect(screen.getByText("Plan #7")).toBeTruthy();
 fireEvent.change(screen.getByLabelText("Signing draft"),{target:{value:"replacement-draft"}});expect(screen.queryByText("Plan #7")).toBeNull();
});
it("releases a pending preparation view on RPC changes without authorizing or presenting its late write plan",async()=>{
 let finish;prepareEvmWrite.mockImplementationOnce(()=>new Promise(resolve=>{finish=resolve;}));const view=render(<WalletTransfer/>);
 fireEvent.change(screen.getByLabelText("Signing draft"),{target:{value:"synthetic-session-secret"}});await act(async()=>fireEvent.click(screen.getByText("准备交易计划")));
 const signal=prepareEvmWrite.mock.calls[0][1].signal;chain={...chain,rpc:"https://new.example"};view.rerender(<WalletTransfer/>);expect(signal.aborted).toBe(true);
 await act(async()=>finish({id:7}));expect(screen.queryByText("Plan #7")).toBeNull();expect(screen.getByText("准备交易计划").disabled).toBe(false);
});
