import { useToolHandoff } from "../../../../hooks/useToolHandoff.js";
import { useToolActive } from "../../../../state/ToolLifecycleContext.jsx";
import { useOperationRefresh } from "../../../../hooks/useOperationRefresh.js";
import { OperationLink } from "../../../../state/TaskCenterContext.jsx";
import { useEffect, useRef, useMemo, useState } from "react";
import {
  Alert,
  Input,
  Select,
  Table,
} from "antd";
import { formatNativeUnits } from "../../../../native/client.js";
import { fetchTxList } from "../../../../services/explorer/explorerApiService.js";
import { useChainRpc } from "../../../../hooks/useChainRpc.js";
import { useI18n } from "../../../../lib/i18n.jsx";
import ConnectionCredentialControl from "../../../shared/ConnectionCredentialControl.jsx";
import { getEvmChainByKey } from "../../../../config/chainRegistry.js";
import ChainRpcSelector from "../../../shared/ChainRpcSelector.jsx";
import { shortHash } from "../../../../utils/presentation.js";
import { Field, Mono, ResultPanel } from "../../../kit/workspace.jsx";

const LIMIT_OPTIONS = {
  all: { value: Infinity },
  ten: { value: 10 },
  selfdefine: { value: "custom" },
};

const TEXT = {
  zh: {
    limitLabel: "返回条数",
    credentialLabel: "Explorer API 凭据",
    resultTitle: "交易记录",
    limitOptions: {
      all: "最多 500 条",
      ten: "最近十条",
      selfdefine: "自定义",
    },
    columns: {
      hash: "交易哈希",
      time: "时间",
      from: "发送者",
      to: "接收者",
      value: "金额 (ETH)",
    },
    contractCreation: "创建合约",
    unknown: "未知",
    invalidAddress: "请输入有效的以太坊地址",
    missingRpc: "请输入有效的 RPC URL",
    invalidCustomLimit: "请输入有效的自定义条目数量",
    startLog: "开始查询交易记录",
    successLog: "交易记录查询完成",
    failedLog: "交易记录查询失败",
    successMessage: (count) => `查询成功，共 ${count} 条`,
    failedMessage: "查询失败",
    customLimitPlaceholder: "条目数量",
    addressPlaceholder: "请输入以太坊地址 (0x...)",
    searchButton: "查询",
    loading: "查询中...",
    empty: "输入地址并查询后，交易记录显示在这里",
  },
  en: {
    limitLabel: "Rows",
    credentialLabel: "Explorer API credential",
    resultTitle: "Transactions",
    limitOptions: {
      all: "Up to 500",
      ten: "Latest 10",
      selfdefine: "Custom",
    },
    columns: {
      hash: "Tx Hash",
      time: "Time",
      from: "From",
      to: "To",
      value: "Amount (ETH)",
    },
    contractCreation: "Contract Creation",
    unknown: "Unknown",
    invalidAddress: "Enter a valid Ethereum address",
    missingRpc: "Enter a valid RPC URL",
    invalidCustomLimit: "Enter a valid custom item count",
    startLog: "Started transaction history query",
    successLog: "Transaction history query completed",
    failedLog: "Transaction history query failed",
    successMessage: (count) => `Query succeeded, ${count} records found`,
    failedMessage: "Query failed",
    customLimitPlaceholder: "Item count",
    addressPlaceholder: "Enter an Ethereum address (0x...)",
    searchButton: "Search",
    loading: "Searching...",
    empty: "Search an address to list its transactions here",
  },
};

function formatDate(timestamp, unknownText, locale) {
  try {
    const millis = BigInt(timestamp) * 1000n;
    if (millis < 0n || millis > 8640000000000000n) return `${unknownText} (${timestamp} Unix seconds)`;
    const date = new Date(Number(millis));
    return date.toLocaleString(locale === "zh" ? "zh-CN" : "en-US");
  } catch {
    return unknownText;
  }
}

export default function WalletTransactionHistory({ active: requestedActive = true }) {
  const active = useToolActive(requestedActive);
  const { locale } = useI18n();
  const text = TEXT[locale] || TEXT.zh;
  const chain = useChainRpc();
  const explorerApi = getEvmChainByKey(chain.chainKey).explorerApiBase;
  const view = useRef(null);
  const pending = useRef(false);
  const queryLimit = useRef(10);
  const [errorMessage, setErrorMessage] = useState("");
  const [operation, setOperation] = useState(null);
  const [address, setAddress] = useState("");
  const [transactions, setTransactions] = useState([]);
  const [isLoading, setIsLoading] = useState(false);
  const [transactionLimit, setTransactionLimit] = useState("ten");
  const [customLimit, setCustomLimit] = useState("");
  useEffect(() => {
    const controller = new AbortController(); view.current = controller; pending.current = false;
    setIsLoading(false);
    if (!active) controller.abort();
    return () => controller.abort();
  }, [chain.chainKey, chain.rpc, address, active]);
  useEffect(() => { setTransactions([]); setErrorMessage(""); setOperation(null); }, [chain.chainKey, chain.rpc, address]);

  useToolHandoff("account-history", active, payload => setAddress(payload.address));

  useOperationRefresh(operation, active, (next) => {
    setOperation(next);
    if (next.state === "succeeded" && next.result?.kind === "explorer") {
      const value = JSON.parse(next.result.value);
      if (value.kind !== "transactions") throw new Error("Explorer transaction result missing");
      setTransactions(value.rows.slice(0, queryLimit.current).map(tx => ({ ...tx, timestamp: formatDate(tx.time_stamp, text.unknown, locale) })));
      setErrorMessage("");
    } else if (next.error) setErrorMessage(next.error.message);
  }, cause => setErrorMessage(cause.message));

  const columns = useMemo(
    () => {
      const mono = (value) => <Mono copyable title={value}>{shortHash(value, 6, 6)}</Mono>;
      return [
        { title: text.columns.hash, dataIndex: "hash", key: "hash", render: mono },
        { title: text.columns.time, dataIndex: "timestamp", key: "timestamp", render: (value) => <span className="whitespace-nowrap text-xs">{value}</span> },
        { title: text.columns.from, dataIndex: "from", key: "from", render: mono },
        {
          title: text.columns.to,
          dataIndex: "to",
          key: "to",
          render: (value) => value ? mono(value) : <span className="text-xs text-muted-foreground">{text.contractCreation}</span>,
        },
        {
          title: `${locale === "zh" ? "金额" : "Amount"} (${chain.symbol})`,
          dataIndex: "value",
          key: "value",
          align: "right",
          render: (value) => <span className="font-mono text-xs">{formatNativeUnits(value, 18)}</span>,
        },
      ];
    },
    [chain.symbol, locale, text]
  );

  const resolveLimit = () => {
    const customLimitValue = Number(customLimit);
    if (transactionLimit === "ten") return 10;
    if (transactionLimit === "selfdefine") return customLimitValue;
    return 500;
  };

  const validateInputs = () => {
    if (transactionLimit === "selfdefine" && (!Number.isInteger(resolveLimit()) || resolveLimit() <= 0 || resolveLimit() > 500)) {
      setErrorMessage(text.invalidCustomLimit);
      return false;
    }
    return true;
  };

  const fetchTransactions = async () => {
    const signal = view.current.signal;
    if (!active || !explorerApi || pending.current || signal.aborted) return;
    if (!validateInputs()) return;
    pending.current = true; queryLimit.current = resolveLimit(); setIsLoading(true);
    setTransactions([]); setErrorMessage(""); setOperation(null);

    try {
      const data = await fetchTxList({
        chainKey: chain.chainKey, address, onOperation: (next) => { if (!signal.aborted) setOperation(next); }, signal, offset: resolveLimit(),
      });
      const records = data.result.map((tx) => ({ ...tx, timestamp: formatDate(tx.time_stamp, text.unknown, locale) }));

      if (signal.aborted) return;
      if (data.operation) setOperation(data.operation);
      const nextRecords =
        transactionLimit === "ten"
          ? records.slice(0, 10)
          : transactionLimit === "selfdefine"
            ? records.slice(0, resolveLimit())
            : records;

      setTransactions(nextRecords);
    } catch (error) {
      if (signal.aborted) return;
      setErrorMessage(error?.message || "Query failed");
      setTransactions([]);
    } finally {
      if (!signal.aborted) { pending.current = false; setIsLoading(false); }
    }
  };

  return (
    <div className="flex flex-col gap-5">
      <section className="rounded-lg border border-border bg-card">
        <div className="grid gap-4 px-5 py-4 @3xl:grid-cols-[minmax(0,1fr)_minmax(0,1fr)]">
          {/* Explorer reads never touch the RPC endpoint, so only the chain is selectable. */}
          <ChainRpcSelector {...chain} disabled={isLoading} showRpc={false} />
          <Field label={text.limitLabel}>
            <div className="flex gap-2">
              <Select
                className="min-w-0 flex-1"
                value={transactionLimit}
                onChange={(value) => setTransactionLimit(value)}
                options={Object.keys(LIMIT_OPTIONS).map((key) => ({
                  value: key,
                  label: text.limitOptions[key],
                }))}
                disabled={isLoading}
              />
              {transactionLimit === "selfdefine" && (
                <Input
                  className="!w-28"
                  placeholder={text.customLimitPlaceholder}
                  value={customLimit}
                  onChange={(e) => setCustomLimit(e.target.value)}
                  type="number"
                  min={1}
                  max={500}
                  disabled={isLoading}
                />
              )}
            </div>
          </Field>
        </div>
        <div className="border-t border-border px-5 py-4">
          <Field label={text.credentialLabel}>
            {explorerApi ? <ConnectionCredentialControl key="explorer" family="explorer" endpoint={explorerApi} /> : <Alert type="info" title={locale === "zh" ? "此网络未配置 Explorer API；公共 RPC 不等同于交易历史 API。" : "No Explorer API is configured for this network; a public RPC is not a transaction history API."} showIcon />}
          </Field>
        </div>
        <div className="flex flex-col gap-2 border-t border-border bg-muted/40 px-5 py-4">
          <Input.Search
            placeholder={text.addressPlaceholder}
            value={address}
            onChange={(e) => setAddress(e.target.value)}
            enterButton={text.searchButton}
            onSearch={fetchTransactions}
            disabled={isLoading || !explorerApi}
            loading={isLoading}
            className="[&_input]:font-mono"
          />
          {errorMessage && <Alert type="error" title={errorMessage} showIcon />}
        </div>
      </section>

      <ResultPanel
        title={transactions.length ? `${text.resultTitle} · ${transactions.length}` : text.resultTitle}
        extra={operation && <OperationLink id={operation.id} />}
      >
        <Table
          columns={columns}
          dataSource={transactions}
          rowKey="hash"
          size="small"
          loading={isLoading}
          pagination={{ pageSize: 10, hideOnSinglePage: true, size: "small" }}
          locale={{ emptyText: isLoading ? text.loading : text.empty }}
          scroll={{ x: "max-content" }}
        />
      </ResultPanel>
    </div>
  );
}
