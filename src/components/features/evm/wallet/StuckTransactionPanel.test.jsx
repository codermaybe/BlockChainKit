import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import StuckTransactionPanel from "./StuckTransactionPanel.jsx";
import { ToolNavigationContext } from "../../../../state/ToolNavigationContext.jsx";
import { prepareTransactionRescue, previewTransactionRescue, startTransactionRescue } from "../../../../native/transactionRescue.js";
import { cancelOperation, getOperation, importSessionIdentity, waitForOperation } from "../../../../native/client.js";

vi.mock("../../../../native/transactionRescue.js", () => ({ startTransactionRescue: vi.fn(), previewTransactionRescue: vi.fn(), prepareTransactionRescue: vi.fn() }));
vi.mock("../../../../native/client.js", async importOriginal => ({ ...(await importOriginal()), cancelOperation: vi.fn(), importSessionIdentity: vi.fn(), revokeSessionIdentity: vi.fn(), getOperation: vi.fn(), waitForOperation: vi.fn() }));
vi.mock("../../../../hooks/useChainRpc.js", () => ({ useChainRpc: () => ({ chainKey: "eth-mainnet", rpc: "http://localhost:8545", chainId: "1", symbol: "ETH" }) }));
vi.mock("../../../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "zh", t: value => value }) }));
vi.mock("../../../shared/AddressInput.jsx", () => ({ default: ({ chainId, ...props }) => <input {...props} data-chain-id={chainId} /> }));
vi.mock("../../../shared/ChainRpcSelector.jsx", () => ({ default: () => <div>Network</div> }));
vi.mock("../../../shared/ConnectionCredentialControl.jsx", () => ({ default: () => null }));
vi.mock("../../../shared/WriteOperationPanel.jsx", () => ({ default: ({ operation, onChange }) => <div>Write plan #{operation.id}<span>{operation.state}</span><button onClick={() => onChange({ ...operation, state: "submitted" })}>Report submitted operation</button></div> }));
vi.mock("antd", () => ({
  Alert: ({ title }) => <div role="alert">{title}</div>,
  Button: ({ children, onClick, disabled, loading }) => <button disabled={disabled || loading} onClick={onClick}>{children}</button>,
  Input: Object.assign(props => <input {...props} />, { TextArea: props => <textarea {...props} />, Password: ({ visibilityToggle, ...props }) => <input {...props} type={visibilityToggle ? "text" : "password"} /> }),
  Segmented: ({ options, value, onChange, disabled, ...props }) => <div aria-label={props["aria-label"]}>{options.map(option => <button key={option.value} disabled={disabled} aria-pressed={value === option.value} onClick={() => onChange(option.value)}>{option.label}</button>)}</div>,
  Table: ({ columns, dataSource, locale }) => dataSource.length ? <div>{dataSource.map(row => <div key={row.hash}>{columns.map(column => <div key={column.key || column.dataIndex}>{column.render ? column.render(row[column.dataIndex], row) : row[column.dataIndex]}</div>)}</div>)}</div> : <p>{locale.emptyText}</p>,
}));

const hash = `0x${"ab".repeat(32)}`, account = `0x${"12".repeat(20)}`;
const tx = { chain_id: "1", from: account, to: `0x${"34".repeat(20)}`, nonce: "9007199254740993", gas_limit: "60000", value: "1", input: "0xa9059cbb" + "00".repeat(64), fees: { kind: "eip1559", max_fee_per_gas: "30000000000", max_priority_fee_per_gas: "1000000001" }, envelope: { transaction_type: 2, access_list: [] } };
const source = { id: 21, state: "succeeded", observed_chain_id: "0x1", plan_snapshot: { endpoint: "http://localhost:8545", expected_network: "0x1" }, result: { kind: "transaction_rescue", transaction_rescue: { kind: "source", source: { hash, digest: "source-digest", transaction: tx, suggested_fees: { kind: "eip1559", max_fee_per_gas: "36000000000", max_priority_fee_per_gas: "1200000002" }, latest_nonce: "9007199254740993", pending_nonce: "9007199254740994", block: { number: "20000000", hash }, observed_at_ms: 1 } } } };
const preview = { ...source, id: 22, result: { kind: "transaction_rescue", transaction_rescue: { kind: "preview", preview: { digest: "preview-digest", source_operation_id: 21, source_digest: "source-digest", source_hash: hash, action: "speed_up", transaction: { ...tx, fees: source.result.transaction_rescue.source.suggested_fees }, block: { tag: "latest", number: "20000001", hash }, call: { success: true, result: "0x", error: null }, estimate: { success: true, result: "50000", error: null }, ready: true, observed_at_ms: 2 } } } };
beforeEach(() => {
  vi.resetAllMocks(); startTransactionRescue.mockResolvedValue(source); previewTransactionRescue.mockResolvedValue(preview);
  waitForOperation.mockImplementation(async value => value);
  importSessionIdentity.mockResolvedValue({ reference: "identity", address: account });
  prepareTransactionRescue.mockResolvedValue({ id: 23, state: "prepared", plan_snapshot: { transaction: tx } });
  getOperation.mockResolvedValue(preview);
});
const loadSource = async () => {
  fireEvent.change(screen.getByLabelText("交易哈希"), { target: { value: hash } });
  fireEvent.click(screen.getByRole("button", { name: "查询原交易" }));
  await screen.findByRole("button", { name: "无钥预览 eth_call / estimateGas" });
};

it.each([
  ["contract_creation", "2", "合约部署交易暂不支持加速或取消"],
  ["blob", "3", "Blob 交易（Type 3）暂不支持加速或取消"],
  ["authorization", "4", "7702 授权交易（Type 4）暂不支持加速或取消"],
  ["unknown_envelope", "127", "该交易类型暂不支持加速或取消"],
])("explains unsupported %s and opens the original transaction without authorizing a write", async (reason, type, title) => {
  const failed = { id: 59, state: "failed", observed_chain_id: "9007199254740993", plan_snapshot: {
    endpoint: "https://original.example/__bk_session_credential__", expected_network: "1", method: { transaction_rescue: { query: { kind: "source", hash } } },
  }, error: { code: "unsupported", message: "raw native unsupported message", detail: { kind: "unsupported_rescue_transaction", reason, transaction_type: type } } };
  waitForOperation.mockRejectedValueOnce(Object.assign(new Error("raw native unsupported message (Operation #59)"), { operation: failed }));
  const navigate = vi.fn();
  render(<ToolNavigationContext.Provider value={{ navigate }}><StuckTransactionPanel /></ToolNavigationContext.Provider>);
  fireEvent.change(screen.getByLabelText("交易哈希"), { target: { value: hash } });
  fireEvent.click(screen.getByRole("button", { name: "查询原交易" }));
  expect(await screen.findByRole("alert")).toHaveTextContent(title);
  expect(screen.getAllByRole("alert")).toHaveLength(1);
  expect(screen.getByText(`Type ${type}`)).toBeInTheDocument();
  expect(screen.queryByText(/raw native unsupported message/)).toBeNull();
  expect(screen.queryByRole("button", { name: "准备替换交易计划" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "查看原交易" }));
  expect(navigate).toHaveBeenCalledExactlyOnceWith("chain-data", { kind: "transaction-inspection", hash, endpoint: "https://original.example/{credential}", expectedNetwork: "9007199254740993" });
  expect(previewTransactionRescue).not.toHaveBeenCalled();
  expect(importSessionIdentity).not.toHaveBeenCalled();
  expect(prepareTransactionRescue).not.toHaveBeenCalled();
});

it("imports complete source data and exposes preparation with exact suggested fees", async () => {
  render(<StuckTransactionPanel />);
  await loadSource();
  expect(screen.getByText(tx.input)).toBeInTheDocument();
  expect(screen.getByText("0xa9059cbb")).toBeInTheDocument();
  expect(screen.getByLabelText("Max fee (Gwei)")).toHaveValue("36");
  expect(screen.getByLabelText("Priority fee (Gwei)")).toHaveValue("1.200000002");
  expect(screen.getByLabelText("会话签名私钥")).toHaveValue("");
  expect(importSessionIdentity).not.toHaveBeenCalled();
  expect(prepareTransactionRescue).not.toHaveBeenCalled();
  expect(startTransactionRescue).toHaveBeenCalledWith(expect.objectContaining({ query: { kind: "source", hash } }), expect.objectContaining({ signal: expect.any(AbortSignal) }));
});

it("previews exact fees and gas without a key, then prepares only the frozen preview", async () => {
  render(<StuckTransactionPanel />); await loadSource();
  fireEvent.change(screen.getByLabelText("Max fee (Gwei)"), { target: { value: "9007199.254740993" } });
  fireEvent.change(screen.getByLabelText("Gas limit"), { target: { value: "9007199254740993" } });
  fireEvent.click(screen.getByRole("button", { name: "无钥预览 eth_call / estimateGas" }));
  await screen.findByText("预览通过，可准备签名计划");
  expect(previewTransactionRescue).toHaveBeenCalledWith(expect.objectContaining({ sourceOperation: source, action: "speed_up", feesGwei: { max_fee_per_gas: "9007199.254740993", max_priority_fee_per_gas: "1.200000002" }, gasLimit: "9007199254740993", block: "latest" }), expect.anything());
  expect(importSessionIdentity).not.toHaveBeenCalled();
  fireEvent.change(screen.getByLabelText("会话签名私钥"), { target: { value: "synthetic-key" } });
  fireEvent.click(screen.getByRole("button", { name: "准备替换交易计划" }));
  await screen.findByText("Write plan #23");
  expect(prepareTransactionRescue).toHaveBeenCalledWith(expect.objectContaining({ previewOperation: preview, identityRef: "identity" }), expect.anything());
  expect(screen.queryByDisplayValue("synthetic-key")).toBeNull();
  fireEvent.change(screen.getByLabelText("Priority fee (Gwei)"), { target: { value: "2" } });
  expect(screen.queryByText("Write plan #23")).toBeNull();
  expect(screen.getByRole("button", { name: "准备替换交易计划" })).toBeEnabled();
  expect(cancelOperation).not.toHaveBeenCalled();
});

it("shows call and estimate errors separately without preparing a failed preview", async () => {
  previewTransactionRescue.mockResolvedValue({ ...preview, result: { transaction_rescue: { kind: "preview", preview: { ...preview.result.transaction_rescue.preview, ready: false,
    call: { success: false, error: { message: "execution reverted", detail: { data: "0x08c379a0" } } },
    estimate: { success: false, error: { message: "gas limit too low" } }, validation_error: { message: "fee below current base fee" } } } } });
  render(<StuckTransactionPanel />); await loadSource();
  fireEvent.click(screen.getByRole("button", { name: "无钥预览 eth_call / estimateGas" }));
  await screen.findByText("execution reverted");
  expect(screen.getByText("gas limit too low")).toBeInTheDocument();
  expect(screen.getByText("fee below current base fee")).toBeInTheDocument();
  expect(screen.getByLabelText("会话签名私钥")).toHaveValue("");
  expect(prepareTransactionRescue).not.toHaveBeenCalled();
});

it.each(["hide", "unmount"])("discards a delayed preview after %s", async leave => {
  let resolve;
  previewTransactionRescue.mockReturnValue(new Promise(done => { resolve = done; }));
  const view = render(<StuckTransactionPanel />); await loadSource();
  fireEvent.change(screen.getByLabelText("Gas limit"), { target: { value: "65000" } });
  fireEvent.click(screen.getByRole("button", { name: "无钥预览 eth_call / estimateGas" }));
  const signal = previewTransactionRescue.mock.calls[0][1].signal;
  if (leave === "hide") view.rerender(<StuckTransactionPanel active={false} />); else view.unmount();
  expect(signal.aborted).toBe(true);
  await act(async () => resolve(preview));
  expect(importSessionIdentity).not.toHaveBeenCalled();
  expect(prepareTransactionRescue).not.toHaveBeenCalled();
  expect(cancelOperation).not.toHaveBeenCalled();
  if (leave === "hide") {
    view.rerender(<StuckTransactionPanel />);
    expect(screen.getByLabelText("会话签名私钥")).toHaveValue("");
  }
});

it("clears a hidden secret and keeps preparation available after returning", async () => {
  const view = render(<StuckTransactionPanel />); await loadSource();
  fireEvent.click(screen.getByRole("button", { name: "无钥预览 eth_call / estimateGas" }));
  await screen.findByText("预览通过，可准备签名计划");
  fireEvent.change(screen.getByLabelText("会话签名私钥"), { target: { value: "hidden-secret" } });
  view.rerender(<StuckTransactionPanel active={false} />);
  view.rerender(<StuckTransactionPanel />);
  await waitFor(() => expect(getOperation).toHaveBeenCalledWith(22));
  expect(screen.getByLabelText("会话签名私钥")).toHaveValue("");
  expect(screen.queryByDisplayValue("hidden-secret")).toBeNull();
  expect(screen.getByRole("button", { name: "准备替换交易计划" })).toBeEnabled();
  expect(previewTransactionRescue).toHaveBeenCalledTimes(1);
  expect(prepareTransactionRescue).not.toHaveBeenCalled();
});

it("selects a pool candidate and immediately inspects its source transaction", async () => {
  startTransactionRescue.mockResolvedValueOnce({ ...source, result: { transaction_rescue: { kind: "pool", address: account, latest_nonce: "4", pending_nonce: "5", truncated: false, observed_at_ms: 1, transactions: [{ hash, nonce: "4", queue: "queued", fees: tx.fees }] } } });
  render(<StuckTransactionPanel />);
  fireEvent.click(screen.getByRole("button", { name: "账户交易池" }));
  fireEvent.change(screen.getByLabelText("账户地址"), { target: { value: account } });
  fireEvent.click(screen.getByRole("button", { name: "查询账户交易池" }));
  await screen.findByRole("button", { name: "选择哈希" });
  fireEvent.click(screen.getByRole("button", { name: "选择哈希" }));
  expect(screen.getByLabelText("交易哈希")).toHaveValue(hash);
  await screen.findByRole("button", { name: "准备替换交易计划" });
  expect(startTransactionRescue).toHaveBeenCalledTimes(2);
  expect(startTransactionRescue).toHaveBeenLastCalledWith(expect.objectContaining({ query: { kind: "source", hash } }), expect.anything());
});

it("requires explicit adoption of a handoff connection and never executes the handoff", async () => {
  const draft = { token: "handoff", hash, endpoint: "http://localhost:9545", expectedNetwork: "9007199254740993", action: "cancel" };
  const view = render(<StuckTransactionPanel draft={draft} />);
  expect(screen.getByLabelText("交易哈希")).toHaveValue(hash);
  expect(screen.getByRole("button", { name: "查询原交易" })).toBeDisabled();
  expect(startTransactionRescue).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "采用交易来源连接" }));
  expect(startTransactionRescue).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "查询原交易" }));
  await screen.findByRole("button", { name: "无钥预览 eth_call / estimateGas" });
  expect(startTransactionRescue).toHaveBeenCalledWith(expect.objectContaining({ endpoint: draft.endpoint, expectedNetwork: draft.expectedNetwork }), expect.anything());
  expect(screen.getByRole("button", { name: "0 原生币自转取消" })).toHaveAttribute("aria-pressed", "true");
  fireEvent.change(screen.getByLabelText("交易哈希"), { target: { value: "edited" } });
  view.rerender(<StuckTransactionPanel draft={{ ...draft }} />);
  expect(screen.getByLabelText("交易哈希")).toHaveValue("edited");
});

it("recovers the same lost preview claim but uses a new claim when inspecting the source again", async () => {
  previewTransactionRescue.mockRejectedValue(new Error("IPC reply lost"));
  render(<StuckTransactionPanel />); await loadSource();
  fireEvent.click(screen.getByRole("button", { name: "无钥预览 eth_call / estimateGas" }));
  await screen.findByText("IPC reply lost");
  const lost = previewTransactionRescue.mock.calls[0][0].requestId;
  fireEvent.click(screen.getByRole("button", { name: "无钥预览 eth_call / estimateGas" }));
  await screen.findByText("IPC reply lost");
  expect(previewTransactionRescue.mock.calls[1][0].requestId).toBe(lost);
  fireEvent.click(screen.getByRole("button", { name: "查询原交易" }));
  await waitFor(() => expect(startTransactionRescue).toHaveBeenCalledTimes(2));
  expect(startTransactionRescue.mock.calls[1][0].requestId).not.toBe(lost);
});

it("links a failed preparation separately from read evidence and permits explicit repreparation", async () => {
  const failed = { id: 24, state: "failed", plan_snapshot: { kind: "evm_write_preparation" } };
  prepareTransactionRescue.mockRejectedValueOnce(Object.assign(new Error("source nonce already mined"), { operation: failed }));
  render(<StuckTransactionPanel />); await loadSource();
  fireEvent.click(screen.getByRole("button", { name: "无钥预览 eth_call / estimateGas" }));
  await screen.findByText("预览通过，可准备签名计划");
  fireEvent.change(screen.getByLabelText("会话签名私钥"), { target: { value: "synthetic-key" } });
  fireEvent.click(screen.getByRole("button", { name: "准备替换交易计划" }));
  await screen.findByText("source nonce already mined");
  expect(screen.getByText("准备任务")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "查看任务 #24" })).toBeInTheDocument();
  expect(screen.queryByText("正在读取节点证据")).toBeNull();
  const failedClaim = prepareTransactionRescue.mock.calls[0][0].requestId;
  fireEvent.click(screen.getByRole("button", { name: "准备替换交易计划" }));
  await screen.findByText("Write plan #23");
  expect(prepareTransactionRescue.mock.calls[1][0].requestId).not.toBe(failedClaim);
});

it.each(["hide", "unmount"])("does not prepare after an identity import resolves following %s", async leave => {
  let resolveIdentity;
  importSessionIdentity.mockReturnValue(new Promise(resolve => { resolveIdentity = resolve; }));
  const view = render(<StuckTransactionPanel />); await loadSource();
  fireEvent.click(screen.getByRole("button", { name: "无钥预览 eth_call / estimateGas" }));
  await screen.findByText("预览通过，可准备签名计划");
  fireEvent.change(screen.getByLabelText("会话签名私钥"), { target: { value: "synthetic-key" } });
  fireEvent.click(screen.getByRole("button", { name: "准备替换交易计划" }));
  expect(importSessionIdentity).toHaveBeenCalledTimes(1);
  if (leave === "hide") view.rerender(<StuckTransactionPanel active={false} />); else view.unmount();
  await act(async () => resolveIdentity({ reference: "late-identity", address: account }));
  expect(prepareTransactionRescue).not.toHaveBeenCalled();
  expect(cancelOperation).not.toHaveBeenCalled();
  if (leave === "hide") {
    view.rerender(<StuckTransactionPanel />);
    expect(screen.queryByDisplayValue("synthetic-key")).toBeNull();
    expect(screen.getByRole("button", { name: "准备替换交易计划" })).toBeEnabled();
  }
});

it("retains an already submitted operation while a new draft is edited", async () => {
  render(<StuckTransactionPanel />); await loadSource();
  fireEvent.click(screen.getByRole("button", { name: "无钥预览 eth_call / estimateGas" }));
  await screen.findByText("预览通过，可准备签名计划");
  fireEvent.change(screen.getByLabelText("会话签名私钥"), { target: { value: "synthetic-key" } });
  fireEvent.click(screen.getByRole("button", { name: "准备替换交易计划" }));
  await screen.findByText("Write plan #23");
  fireEvent.click(screen.getByRole("button", { name: "Report submitted operation" }));
  fireEvent.change(screen.getByLabelText("Priority fee (Gwei)"), { target: { value: "3" } });
  expect(screen.getByText("Write plan #23")).toBeInTheDocument();
  expect(screen.getByText("submitted")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "准备替换交易计划" })).toBeEnabled();
  expect(cancelOperation).not.toHaveBeenCalled();
});

it("reuses the frozen preparation claim after an unknown IPC reply", async () => {
  prepareTransactionRescue.mockRejectedValueOnce(new Error("preparation IPC reply lost"));
  render(<StuckTransactionPanel />); await loadSource();
  fireEvent.click(screen.getByRole("button", { name: "无钥预览 eth_call / estimateGas" }));
  await screen.findByText("预览通过，可准备签名计划");
  fireEvent.change(screen.getByLabelText("会话签名私钥"), { target: { value: "synthetic-key" } });
  fireEvent.click(screen.getByRole("button", { name: "准备替换交易计划" }));
  await screen.findByText("preparation IPC reply lost");
  const lost = prepareTransactionRescue.mock.calls[0][0].requestId;
  fireEvent.click(screen.getByRole("button", { name: "准备替换交易计划" }));
  await screen.findByText("Write plan #23");
  expect(prepareTransactionRescue.mock.calls[1][0].requestId).toBe(lost);
  expect(importSessionIdentity).toHaveBeenCalledTimes(1);
});

it("prepares directly and refreshes checks after editing fees without an explicit preview click", async () => {
  render(<StuckTransactionPanel />); await loadSource();
  fireEvent.change(screen.getByLabelText("会话签名私钥"), { target: { value: "synthetic-key" } });
  fireEvent.click(screen.getByRole("button", { name: "准备替换交易计划" }));
  await screen.findByText("Write plan #23");
  expect(previewTransactionRescue).toHaveBeenCalledTimes(1);
  expect(prepareTransactionRescue).toHaveBeenCalledTimes(1);
  fireEvent.change(screen.getByLabelText("Priority fee (Gwei)"), { target: { value: "2" } });
  expect(screen.queryByText("Write plan #23")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "准备替换交易计划" }));
  await screen.findByText("Write plan #23");
  expect(previewTransactionRescue).toHaveBeenCalledTimes(2);
  expect(previewTransactionRescue).toHaveBeenLastCalledWith(expect.objectContaining({ feesGwei: { max_fee_per_gas: "36", max_priority_fee_per_gas: "2" } }), expect.anything());
  expect(prepareTransactionRescue).toHaveBeenCalledTimes(2);
  expect(importSessionIdentity).toHaveBeenCalledTimes(1);
});

it("stops direct preparation when automatic checks fail and retains the key draft", async () => {
  previewTransactionRescue.mockResolvedValue({ ...preview, result: { transaction_rescue: { kind: "preview", preview: { ...preview.result.transaction_rescue.preview, ready: false, validation_error: { message: "fee below current base fee" } } } } });
  render(<StuckTransactionPanel />); await loadSource();
  fireEvent.change(screen.getByLabelText("会话签名私钥"), { target: { value: "synthetic-key" } });
  fireEvent.click(screen.getByRole("button", { name: "准备替换交易计划" }));
  await waitFor(() => expect(screen.getAllByText("fee below current base fee").length).toBeGreaterThan(0));
  expect(importSessionIdentity).not.toHaveBeenCalled();
  expect(prepareTransactionRescue).not.toHaveBeenCalled();
  expect(screen.getByLabelText("会话签名私钥")).toHaveValue("synthetic-key");
});

it("does not import an identity or prepare when automatic preview resolves after hiding", async () => {
  let finish;
  previewTransactionRescue.mockReturnValue(new Promise(resolve => { finish = resolve; }));
  getOperation.mockResolvedValueOnce(source);
  const view = render(<StuckTransactionPanel />); await loadSource();
  fireEvent.change(screen.getByLabelText("会话签名私钥"), { target: { value: "synthetic-key" } });
  fireEvent.click(screen.getByRole("button", { name: "准备替换交易计划" }));
  expect(previewTransactionRescue).toHaveBeenCalledTimes(1);
  const { signal } = previewTransactionRescue.mock.calls[0][1];
  view.rerender(<StuckTransactionPanel active={false} />);
  expect(signal.aborted).toBe(true);
  await act(async () => finish(preview));
  expect(waitForOperation).toHaveBeenCalledTimes(1);
  await act(async () => view.rerender(<StuckTransactionPanel />));
  expect(getOperation).toHaveBeenCalledExactlyOnceWith(source.id);
  expect(screen.queryByRole("button", { name: "查看任务 #22" })).toBeNull();
  expect(screen.getByRole("button", { name: "准备替换交易计划" })).toBeEnabled();
  expect(importSessionIdentity).not.toHaveBeenCalled();
  expect(prepareTransactionRescue).not.toHaveBeenCalled();
  expect(screen.queryByDisplayValue("synthetic-key")).toBeNull();
});

it("keeps a failed automatic preview in read evidence instead of a signing preparation record", async () => {
  const failed = { id: 25, state: "failed", plan_snapshot: { kind: "rpc_read" }, error: { message: "preview RPC unavailable" } };
  waitForOperation.mockImplementation(async operation => {
    if (operation.id === preview.id) throw Object.assign(new Error("preview RPC unavailable"), { operation: failed });
    return operation;
  });
  render(<StuckTransactionPanel />); await loadSource();
  fireEvent.click(screen.getByRole("button", { name: "准备替换交易计划" }));
  await screen.findByRole("button", { name: "查看任务 #25" });
  expect(screen.queryByText("准备任务")).toBeNull();
  expect(importSessionIdentity).not.toHaveBeenCalled();
  expect(prepareTransactionRescue).not.toHaveBeenCalled();
});
