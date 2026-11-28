import React from "react";
import { act,fireEvent,render,screen } from "@testing-library/react";
import { beforeEach,expect,it,vi } from "vitest";
import { cancelOperation,getEvmReadBatch,watchEvmReadBatch } from "../../native/client.js";
import ReadBatchOperationPanel from "./ReadBatchOperationPanel.jsx";
import { downloadCsv } from "../../utils/presentation.js";
vi.mock("../../utils/presentation.js", async original => ({ ...await original(), downloadCsv: vi.fn() }));
vi.mock("../../lib/i18n.jsx",()=>({useI18n:()=>({locale:"zh"})}));
vi.mock("../../native/client.js",()=>({cancelOperation:vi.fn(),getEvmReadBatch:vi.fn(),watchEvmReadBatch:vi.fn()}));
vi.mock("antd",()=>({
  Alert:({title})=><div role="status">{title}</div>,Button:({children,onClick,loading})=><button disabled={loading} onClick={onClick}>{children}</button>,Space:({children})=><div>{children}</div>,Descriptions:()=>null,Typography:{Text:({children})=><span>{children}</span>},
  Table:({dataSource,columns})=><div>{dataSource.map((row)=><div key={row.operation_id}>{columns.map((column,index)=><span key={index}>{column.render ? column.render(row[column.dataIndex],row) : row[column.dataIndex]}</span>)}</div>)}</div>,
}));
const initial={operation:{id:7,state:"running",last_event_seq:2,plan_snapshot:{endpoint:"http://rpc.test",expected_network:"0x1",concurrency:2,asset:{kind:"erc20",token:"token"}}},children:[{id:8,last_event_seq:2},{id:9,last_event_seq:2},{id:10,last_event_seq:2}],symbol:null,decimals:null,rows:[{operation_id:10,address:"recipient",state:"succeeded",raw_value:"1250000",display_value:null}]};
const stop=vi.fn(); let snapshot;
beforeEach(()=>{vi.resetAllMocks();watchEvmReadBatch.mockImplementation(({onSnapshot})=>{snapshot=onSnapshot;return stop;});});
it("preserves raw values without assuming token precision and hydrates later metadata",()=>{
  render(<ReadBatchOperationPanel batch={initial}/>);
  expect(screen.getByText("代币精度尚未取得，仅保留原始数值，不默认使用 18。")).toBeInTheDocument();
  expect(screen.getByText("1250000")).toBeInTheDocument();
  act(()=>snapshot({...initial,decimals:6,symbol:"TOK",operation:{...initial.operation,state:"succeeded",last_event_seq:4},rows:[{...initial.rows[0],display_value:"1.25"}]}));
  expect(screen.getByText("1.25 TOK")).toBeInTheDocument();
  act(()=>snapshot(initial));expect(screen.getByText("1.25 TOK")).toBeInTheDocument();
});
it("stops queued reads and shows native cancellation results without rerunning queries",async()=>{
  getEvmReadBatch.mockResolvedValue({...initial,operation:{...initial.operation,state:"cancelled",last_event_seq:4}});
  const view=render(<ReadBatchOperationPanel batch={initial}/>);
  fireEvent.click(screen.getByRole("button",{name:"停止查询"}));
  await screen.findByText("查询已停止，完成结果已保留");
  expect(cancelOperation).toHaveBeenCalledWith(7);
  view.rerender(<ReadBatchOperationPanel batch={initial} active={false}/>);expect(stop).toHaveBeenCalledTimes(1);
});
it("renders exact diagnostics with explicit per-child failure and rejects old metric snapshots",()=>{
 const diagnostic={...initial,operation:{...initial.operation,plan_snapshot:{...initial.operation.plan_snapshot,asset:{kind:"network_data"}}},rows:[],diagnostics:[{operation_id:10,key:"gas_price",state:"succeeded",observed_chain_id:"0x1",values:[{name:"gas_price",value:"9007199.254740993",unit:"Gwei"}]},{operation_id:11,key:"priority_fee",state:"failed",observed_chain_id:"0x1",values:[],error:{message:"method unsupported"}}]};
 render(<ReadBatchOperationPanel batch={diagnostic}/>);
 expect(screen.getByText(/9007199.254740993/)).toBeInTheDocument();expect(screen.getByText("method unsupported")).toBeInTheDocument();
 act(()=>snapshot({...diagnostic,operation:{...diagnostic.operation,last_event_seq:1},diagnostics:[]}));
 expect(screen.getByText(/9007199.254740993/)).toBeInTheDocument();
});
it("keeps contract rows and failed arguments independent without balance formatting",()=>{
 const contract={...initial,operation:{...initial.operation,plan_snapshot:{...initial.operation.plan_snapshot,asset:{kind:"contract_calls",contract:"0xcontract",function:"read(uint256)"}}},rows:[],contract_rows:[{operation_id:10,row_index:1,args:["9007199254740993"],state:"succeeded",value:"12345678901234567890"},{operation_id:11,row_index:2,args:["2"],state:"failed",error:{message:"row reverted"}}]};
 render(<ReadBatchOperationPanel batch={contract}/>);
 expect(screen.getByText('["9007199254740993"]')).toBeInTheDocument();
 expect(screen.getByText("12345678901234567890")).toBeInTheDocument();
 expect(screen.getByText("row reverted")).toBeInTheDocument();
 expect(screen.queryByText(/代币精度尚未取得/)).not.toBeInTheDocument();
 fireEvent.click(screen.getByRole("button",{name:"导出当前记录 CSV"}));
 expect(downloadCsv).toHaveBeenCalledWith("read-batch-7.csv",[
  ["batch_id","operation_id","row","contract","function","args","state","value","error"],
  [7,10,1,"0xcontract","read(uint256)",'["9007199254740993"]',"succeeded","12345678901234567890",""],
  [7,11,2,"0xcontract","read(uint256)",'["2"]',"failed","","row reverted"],
 ]);
 act(()=>snapshot({...contract,operation:{...contract.operation,last_event_seq:1},contract_rows:[]}));
 expect(screen.getByText("12345678901234567890")).toBeInTheDocument();
});
