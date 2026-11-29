import React from "react";
import {act,fireEvent,render,screen} from "@testing-library/react";
import {beforeEach,expect,it,vi} from "vitest";
import { ToolNavigationContext } from "../../../../state/ToolNavigationContext.jsx";
import GetBalanceByEther from "./GetBalanceByEther.jsx";
import {startAccountInspection,startEvmDiagnostics,waitForOperation} from "../../../../native/client.js";
let chain;
vi.mock("../../../../hooks/useChainRpc.js",()=>({useChainRpc:()=>chain}));
vi.mock("../../../../lib/i18n.jsx",()=>({useI18n:()=>({locale:"zh"})}));
vi.mock("../../../../native/client.js",()=>({startEvmDiagnostics:vi.fn(),startAccountInspection:vi.fn(),waitForOperation:vi.fn()}));
vi.mock("../../../shared/ChainRpcSelector.jsx",()=>({default:()=>null}));
vi.mock("../../../shared/ReadBatchOperationPanel.jsx",()=>({default:({batch})=><span>#{batch.operation.id}</span>}));
vi.mock("antd",()=>({Card:({children})=><div>{children}</div>,Space:({children})=><div>{children}</div>,Alert:({title})=><div>{title}</div>,Button:({children,onClick,loading,disabled})=><button onClick={onClick} disabled={loading||disabled}>{children}</button>,Input:({id,value,onChange})=><input id={id} value={value} onChange={onChange}/>}));
beforeEach(()=>{vi.resetAllMocks();chain={chainKey:"eth",chainId:1,rpc:"https://rpc.example"};});
it("groups balance and nonce in Native, keeps errors visible, and rejects late replies after switching chain",async()=>{
 let finish;startEvmDiagnostics.mockImplementationOnce(()=>new Promise(resolve=>{finish=resolve;}));
 const view=render(<GetBalanceByEther/>);fireEvent.change(screen.getByLabelText("目标地址"),{target:{value:"public-draft"}});fireEvent.click(screen.getByText("查询余额与交易次数"));
 expect(startEvmDiagnostics).toHaveBeenCalledWith({endpoint:chain.rpc,expectedNetwork:1,address:"public-draft"});
 chain={...chain,chainKey:"other",chainId:2};view.rerender(<GetBalanceByEther/>);await act(async()=>finish({operation:{id:7}}));expect(screen.queryByText("#7")).toBeNull();
 startEvmDiagnostics.mockRejectedValueOnce(new Error("invalid address"));await act(async()=>fireEvent.click(screen.getByText("查询余额与交易次数")));expect(screen.getByText("invalid address")).toBeTruthy();
});

it("retains an RPC check while editing or querying accounts, and clears only the old account result",async()=>{
  startAccountInspection.mockResolvedValue({id:11,state:"running"});
  waitForOperation.mockResolvedValue({id:11,state:"succeeded",observed_chain_id:"1"});
  startEvmDiagnostics.mockResolvedValue({operation:{id:12}});
  render(<GetBalanceByEther/>);
  await act(async()=>fireEvent.click(screen.getByText("检测 RPC")));
  const address=screen.getByLabelText("目标地址");
  fireEvent.change(address,{target:{value:"first-account"}});
  expect(screen.getByText(/RPC 检测 #11/)).toHaveTextContent("succeeded");
  await act(async()=>fireEvent.click(screen.getByText("查询余额与交易次数")));
  expect(screen.getByText("#12")).toBeInTheDocument();
  expect(screen.getByText(/RPC 检测 #11/)).toBeInTheDocument();
  fireEvent.change(address,{target:{value:"second-account"}});
  expect(screen.queryByText("#12")).toBeNull();
  expect(screen.getByText(/RPC 检测 #11/)).toBeInTheDocument();
});

it.each(["chain","rpc"])("keeps an in-flight RPC check across address edits but rejects it after changing %s",async(change)=>{
  let finish;
  startAccountInspection.mockResolvedValue({id:21,state:"running"});
  waitForOperation.mockImplementationOnce(()=>new Promise(resolve=>{finish=resolve;}));
  const rendered=render(<GetBalanceByEther/>);
  await act(async()=>fireEvent.click(screen.getByText("检测 RPC")));
  const {signal}=waitForOperation.mock.calls[0][1];
  fireEvent.change(screen.getByLabelText("目标地址"),{target:{value:"new-account"}});
  expect(signal.aborted).toBe(false);
  expect(screen.getByText(/RPC 检测 #21/)).toBeInTheDocument();
  chain=change==="chain"?{...chain,chainKey:"other",chainId:2}:{...chain,rpc:"https://other-rpc.example"};
  rendered.rerender(<GetBalanceByEther/>);
  expect(signal.aborted).toBe(true);
  expect(screen.queryByText(/RPC 检测 #21/)).toBeNull();
  await act(async()=>finish({id:21,state:"succeeded",observed_chain_id:"1"}));
  expect(screen.queryByText(/RPC 检测 #21/)).toBeNull();
  expect(screen.getByText("检测 RPC")).not.toBeDisabled();
});

it("rejects late account results after editing the address",async()=>{
  let finish;
  startEvmDiagnostics.mockImplementationOnce(()=>new Promise(resolve=>{finish=resolve;}));
  render(<GetBalanceByEther/>);
  const address=screen.getByLabelText("目标地址");
  fireEvent.change(address,{target:{value:"first-account"}});
  fireEvent.click(screen.getByText("查询余额与交易次数"));
  fireEvent.change(address,{target:{value:"second-account"}});
  await act(async()=>finish({operation:{id:31}}));
  expect(screen.queryByText("#31")).toBeNull();
});

it("accepts repeated explicit handoffs for the same address and discards hidden late results", async () => {
  let finish;
  startEvmDiagnostics.mockResolvedValueOnce({ operation: { id: 41 } }).mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
  const address = `0x${"ab".repeat(20)}`;
  const tree = (token, active = true) => <ToolNavigationContext.Provider value={{ request: { id: "balance", token, payload: { kind: "account-balance", address, run: true } } }}><GetBalanceByEther active={active} /></ToolNavigationContext.Provider>;
  let view;
  await act(async () => { view = render(tree("first")); });
  expect(screen.getByText("#41")).toBeInTheDocument();
  await act(async () => view.rerender(tree("second")));
  expect(startEvmDiagnostics).toHaveBeenCalledTimes(2);
  expect(startEvmDiagnostics).toHaveBeenLastCalledWith({ endpoint: chain.rpc, expectedNetwork: 1, address });
  view.rerender(tree("second", false));
  await act(async () => finish({ operation: { id: 42 } }));
  expect(screen.queryByText("#42")).toBeNull();
  view.rerender(tree("second"));
  expect(startEvmDiagnostics).toHaveBeenCalledTimes(2);
});
