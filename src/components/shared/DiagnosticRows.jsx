import { operationStateLabel } from "../../utils/presentation.js";
import { Table, Typography } from "antd";
import { useI18n } from "../../lib/i18n.jsx";
const NAMES = {
  latest_block:["最新区块","Latest block"], gas_price:["Gas 价格","Gas price"], priority_fee:["优先费建议","Suggested priority fee"],
  block_number:["区块号","Block number"], block_hash:["区块哈希","Block hash"], timestamp:["区块时间","Block timestamp"],gas_limit:["区块 Gas 上限","Block gas limit"],transaction_count:["交易数量 / 次数","Transaction count"],
  gas_price_raw:["Gas 价格原始值","Raw gas price"],priority_fee_raw:["优先费原始值","Raw priority fee"],balance:["余额","Balance"],balance_raw:["余额原始值","Raw balance"],
};
export default function DiagnosticRows({ rows }) {
  const { locale }=useI18n(); const zh=locale==="zh";
  const label=(key) => NAMES[key]?.[zh?0:1] || key;
  return <Table rowKey="operation_id" size="small" dataSource={rows} pagination={false} scroll={{x:"max-content"}} columns={[
    {title:"ID",dataIndex:"operation_id"},{title:zh?"查询":"Read",dataIndex:"key",render:label},
    {title:zh?"状态":"State",dataIndex:"state",render:(state)=>operationStateLabel(state,locale)},{title:zh?"已核验网络":"Verified network",dataIndex:"observed_chain_id",render:(value)=>value??"—"},
    {title:zh?"结果":"Result",render:(_,row)=><div>{row.values.length ? row.values.map((item)=><div key={item.name}><Typography.Text>{label(item.name)}: {item.value} {item.unit === "native" ? (zh?"原生币":"native asset") : item.unit === "unix_seconds" ? (zh?"Unix 秒":"Unix seconds") : item.unit}</Typography.Text></div>) : "—"}</div>},
    {title:zh?"错误":"Error",render:(_,row)=>row.error?.message || "—"},
  ]} />;
}
