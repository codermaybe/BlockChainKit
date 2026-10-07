import { operationStateLabel, operationStateTone } from "../../utils/presentation.js";
import { useI18n } from "../../lib/i18n.jsx";
import { StateTag } from "../kit/workspace.jsx";
const NAMES = {
  latest_block:["最新区块","Latest block"], gas_price:["Gas 价格","Gas price"], priority_fee:["优先费建议","Suggested priority fee"],
  block_number:["区块号","Block number"], block_hash:["区块哈希","Block hash"], timestamp:["区块时间","Block timestamp"],gas_limit:["区块 Gas 上限","Block gas limit"],transaction_count:["交易数量 / 次数","Transaction count"],
  gas_price_raw:["Gas 价格原始值","Raw gas price"],priority_fee_raw:["优先费原始值","Raw priority fee"],balance:["余额","Balance"],balance_raw:["余额原始值","Raw balance"],
};
// One card per read: the first value is the headline, the rest (raw values, hashes) are secondary.
export default function DiagnosticRows({ rows }) {
  const { locale }=useI18n(); const zh=locale==="zh";
  const label=(key) => NAMES[key]?.[zh?0:1] || key;
  const unit=(value) => value === "native" ? (zh?"原生币":"native asset") : value === "unix_seconds" ? (zh?"Unix 秒":"Unix seconds") : value;
  return <div className="@container"><div className="grid gap-3 @lg:grid-cols-2 @3xl:grid-cols-3">
    {rows.map((row) => {
      const [headline, ...rest] = row.values;
      return <div key={row.operation_id} className="flex min-w-0 flex-col gap-2 rounded-lg border border-border p-4">
        <div className="flex items-center justify-between gap-2">
          <span className="text-xs font-medium text-muted-foreground">{label(row.key)}</span>
          <StateTag tone={operationStateTone(row.state)}>{operationStateLabel(row.state, locale)}</StateTag>
        </div>
        {headline ? <p className="m-0 break-all font-mono text-lg font-semibold text-foreground">
          <span>{headline.value}</span>{headline.unit ? <span className="ml-1.5 font-sans text-xs font-normal text-muted-foreground">{unit(headline.unit)}</span> : null}
        </p> : !row.error && <p className="m-0 text-lg text-muted-foreground">—</p>}
        {rest.length ? <dl className="m-0 flex flex-col gap-1 border-t border-border pt-2">
          {rest.map((item) => <div key={item.name} className="flex min-w-0 justify-between gap-3 text-xs">
            <dt className="shrink-0 text-muted-foreground">{label(item.name)}</dt>
            <dd className="m-0 min-w-0 break-all text-right font-mono text-foreground/90"><span>{item.value}</span>{item.unit ? ` ${unit(item.unit)}` : ""}</dd>
          </div>)}
        </dl> : null}
        {row.error?.message && <p className="m-0 text-xs text-destructive">{row.error.message}</p>}
        <p className="m-0 mt-auto text-[11px] text-muted-foreground/80">#{row.operation_id}{row.observed_chain_id != null ? ` · ${zh?"已核验网络":"Verified network"} ${row.observed_chain_id}` : ""}</p>
      </div>;
    })}
  </div></div>;
}
