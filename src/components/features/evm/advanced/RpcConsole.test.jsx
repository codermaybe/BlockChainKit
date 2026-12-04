import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import RpcConsole from "./RpcConsole.jsx";
import { describeDevNodeAction, describeRpcConsole, recentRpcConsole, startDevNodeAction, startRpcConsole } from "../../../../native/rpcConsole.js";
import { cancelOperation, getOperation, waitForOperation } from "../../../../native/client.js";
vi.mock("../../../../native/rpcConsole.js", async importOriginal => ({ ...await importOriginal(), describeRpcConsole: vi.fn(), startRpcConsole: vi.fn(), rpcConsoleCurl: () => "curl", describeDevNodeAction: vi.fn(), startDevNodeAction: vi.fn(), recentRpcConsole: vi.fn(), inspectRpcJson: vi.fn().mockRejectedValue(new Error("fallback")) }));
vi.mock("../../../../native/client.js", () => ({ cancelOperation: vi.fn(), getOperation: vi.fn(), waitForOperation: vi.fn() }));
vi.mock("../../../../hooks/useChainRpc.js", () => ({ useChainRpc: () => ({ chainKey: "local", rpc: "http://localhost:8545", chainId: 31337 }) }));
vi.mock("../../../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "zh" }) }));
vi.mock("../../../shared/ChainRpcSelector.jsx", () => ({ default: () => <div>Network</div> }));
vi.mock("../../../shared/RpcJsonView.jsx", () => ({ default: ({ json }) => <pre>{json}</pre> }));
vi.mock("../../../shared/ArtifactViewer.jsx", () => ({ default: () => <div>Artifact</div> }));
vi.mock("antd", () => ({
  Alert: ({ title }) => <div role="alert">{title}</div>,
  Button: ({ children, onClick, disabled, loading }) => <button disabled={disabled || loading} onClick={onClick}>{children}</button>,
  Checkbox: ({ checked, disabled, onChange, children }) => <label><input type="checkbox" checked={checked} disabled={disabled} onChange={onChange} />{children}</label>,
  Input: Object.assign(props => <input {...props} />, { TextArea: ({ autoSize, ...props }) => <textarea {...props} rows={autoSize?.minRows} /> }),
  Select: ({ options, onChange, disabled, ...props }) => <select aria-label={props["aria-label"]} disabled={disabled} onChange={e => onChange(e.target.value)}><option value="">Template</option>{options.map(o => <option key={o.value} value={o.value}>{o.label}</option>)}</select>,
}));
const description = { method: "eth_blockNumber", params_json: "[]", request_json: "{}", effect_class: "read", requires_confirmation: false };
const operation = { id: 8, state: "succeeded", effect_class: "read", plan_snapshot: { kind: "rpc_console", endpoint: "http://localhost:8545", request: description }, result: { value: JSON.stringify({ elapsed_ms: 4, response_bytes: 44, response_json: '{"result":"0x42"}', decoded_form: false }) } };
beforeEach(() => { vi.resetAllMocks(); recentRpcConsole.mockResolvedValue([]); describeRpcConsole.mockResolvedValue(description); startRpcConsole.mockResolvedValue(operation); waitForOperation.mockImplementation(async value => value); });

it("executes a read once and displays the exact response and timing", async () => {
  await act(async () => render(<RpcConsole />));
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "执行 RPC 请求" })));
  await screen.findByText('{"result":"0x42"}');
  expect(screen.getByText("4 ms")).toBeInTheDocument();
  expect(startRpcConsole).toHaveBeenCalledTimes(1);
  expect(startRpcConsole).toHaveBeenCalledWith(expect.objectContaining({ expectedNetwork: 31337, confirmed: false }), expect.objectContaining({ signal: expect.any(AbortSignal) }));
});

it("unknown methods require review and checkbox; edits invalidate that confirmation", async () => {
  describeRpcConsole.mockResolvedValue({ ...description, method: "vendor_mutate", effect_class: "unknown", requires_confirmation: true });
  render(<RpcConsole />);
  fireEvent.change(screen.getByLabelText("方法名"), { target: { value: "vendor_mutate" } });
  fireEvent.click(screen.getByRole("button", { name: "执行 RPC 请求" }));
  await screen.findByRole("checkbox");
  expect(startRpcConsole).not.toHaveBeenCalled();
  expect(screen.getByRole("button", { name: "确认执行一次" })).toBeDisabled();
  fireEvent.click(screen.getByRole("checkbox"));
  fireEvent.change(screen.getByLabelText("参数（JSON 数组）"), { target: { value: "[1]" } });
  expect(screen.queryByRole("checkbox")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "执行 RPC 请求" }));
  await screen.findByRole("checkbox");
  fireEvent.click(screen.getByRole("checkbox"));
  fireEvent.click(screen.getByRole("button", { name: "确认执行一次" }));
  await waitFor(() => expect(startRpcConsole).toHaveBeenCalledTimes(1));
  expect(startRpcConsole).toHaveBeenCalledWith(expect.objectContaining({ method: "vendor_mutate", confirmed: true }), expect.objectContaining({ signal: expect.any(AbortSignal) }));
});

it("hidden views discard a late review and never execute it", async () => {
  let resolve;
  describeRpcConsole.mockReturnValue(new Promise(done => { resolve = done; }));
  const view = render(<RpcConsole />);
  fireEvent.click(screen.getByRole("button", { name: "执行 RPC 请求" }));
  view.rerender(<RpcConsole active={false} />);
  await act(async () => resolve(description));
  expect(startRpcConsole).not.toHaveBeenCalled();
});

it.each(["hide", "unmount"])("does not execute an edited draft when its review arrives after %s", async (leave) => {
  let resolve;
  describeRpcConsole.mockReturnValue(new Promise(done => { resolve = done; }));
  const view = render(<RpcConsole />);
  fireEvent.change(screen.getByLabelText("方法名"), { target: { value: "eth_getBalance" } });
  const params = '["0x0000000000000000000000000000000000000000", "latest"]';
  fireEvent.change(screen.getByLabelText("参数（JSON 数组）"), { target: { value: params } });
  fireEvent.click(screen.getByRole("button", { name: "执行 RPC 请求" }));
  expect(describeRpcConsole).toHaveBeenCalledWith({ method: "eth_getBalance", paramsJson: params }, expect.objectContaining({ signal: expect.any(AbortSignal) }));
  if (leave === "hide") view.rerender(<RpcConsole active={false} />);
  else view.unmount();
  await act(async () => resolve({ ...description, method: "eth_getBalance", params_json: params }));
  expect(startRpcConsole).not.toHaveBeenCalled();
  expect(waitForOperation).not.toHaveBeenCalled();
  if (leave === "hide") {
    await act(async () => view.rerender(<RpcConsole />));
    expect(screen.getByLabelText("方法名")).toHaveValue("eth_getBalance");
    expect(screen.getByLabelText("参数（JSON 数组）")).toHaveValue(params);
    expect(screen.getByRole("button", { name: "执行 RPC 请求" })).toBeEnabled();
    expect(screen.queryByText("请求 JSON 与 curl")).toBeNull();
    expect(screen.queryByText('{"result":"0x42"}')).toBeNull();
    expect(startRpcConsole).not.toHaveBeenCalled();
  }
});

it.each(["hide", "unmount"])("stops observing after %s without cancelling or restarting an existing operation", async (leave) => {
  const running = { ...operation, state: "running", result: null };
  let resolve;
  startRpcConsole.mockResolvedValue(running);
  waitForOperation.mockReturnValue(new Promise(done => { resolve = done; }));
  getOperation.mockResolvedValue(operation);
  const view = render(<RpcConsole />);
  fireEvent.change(screen.getByLabelText("参数（JSON 数组）"), { target: { value: "[1]" } });
  fireEvent.click(screen.getByRole("button", { name: "执行 RPC 请求" }));
  await screen.findByRole("button", { name: "查看任务 #8" });
  const { signal } = waitForOperation.mock.calls[0][1];
  expect(signal.aborted).toBe(false);
  if (leave === "hide") view.rerender(<RpcConsole active={false} />);
  else view.unmount();
  expect(signal.aborted).toBe(true);
  await act(async () => resolve(operation));
  expect(cancelOperation).not.toHaveBeenCalled();
  expect(startRpcConsole).toHaveBeenCalledTimes(1);
  if (leave === "hide") {
    expect(screen.queryByText('{"result":"0x42"}')).toBeNull();
    expect(screen.getByRole("button", { name: "查看任务 #8" })).toBeInTheDocument();
    view.rerender(<RpcConsole />);
    await screen.findByText('{"result":"0x42"}');
    expect(getOperation).toHaveBeenCalledWith(8);
    expect(startRpcConsole).toHaveBeenCalledTimes(1);
    expect(cancelOperation).not.toHaveBeenCalled();
  }
});

it("displays uncertain node effects without presenting retry or receipt reconciliation", async () => {
  startRpcConsole.mockResolvedValue({ ...operation, state: "indeterminate", effect_class: "node_administration", error: { message: "Timeout" } });
  render(<RpcConsole />);
  fireEvent.click(screen.getByRole("button", { name: "执行 RPC 请求" }));
  await screen.findByText(/请求可能已经改变节点状态/);
  expect(screen.queryByRole("button", { name: /重试|复核回执/ })).toBeNull();
});

it("reuses the request claim when an IPC reply is lost for an unchanged draft", async () => {
  startRpcConsole.mockRejectedValueOnce(new Error("IPC reply lost"));
  render(<RpcConsole />);
  fireEvent.click(screen.getByRole("button", { name: "执行 RPC 请求" }));
  await screen.findByText("IPC reply lost");
  fireEvent.click(screen.getByRole("button", { name: "执行 RPC 请求" }));
  await screen.findByText('{"result":"0x42"}');
  expect(startRpcConsole.mock.calls[1][0].requestId).toBe(startRpcConsole.mock.calls[0][0].requestId);
});

it("formats offline, then preserves the previous response while editing", async () => {
  render(<RpcConsole />);
  fireEvent.click(screen.getByRole("button", { name: "检查 / 格式化" }));
  await screen.findByRole("button", { name: "复制 curl" });
  expect(startRpcConsole).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "执行 RPC 请求" }));
  await screen.findByText('{"result":"0x42"}');
  fireEvent.change(screen.getByLabelText("方法名"), { target: { value: "eth_getCode" } });
  expect(screen.getByText('{"result":"0x42"}')).toBeInTheDocument();
  expect(screen.getByText(/当前草稿已修改/)).toBeInTheDocument();
});

it("executes a typed local action directly and reuses the claim on lost IPC replies", async () => {
  describeDevNodeAction.mockResolvedValue({ ...description, method: "evm_mine", effect_class: "node_administration", requires_confirmation: true });
  startDevNodeAction.mockRejectedValueOnce(new Error("IPC reply lost")).mockResolvedValue(operation);
  render(<RpcConsole />);
  fireEvent.click(screen.getByRole("button", { name: "出 1 个区块" }));
  await screen.findByText("IPC reply lost");
  fireEvent.click(screen.getByRole("button", { name: "出 1 个区块" }));
  await screen.findByText('{"result":"0x42"}');
  expect(startDevNodeAction).toHaveBeenCalledTimes(2);
  expect(startDevNodeAction.mock.calls[0][0]).toMatchObject({ action: { kind: "mine" }, confirmed: true });
  expect(startDevNodeAction.mock.calls[1][0].requestId).toBe(startDevNodeAction.mock.calls[0][0].requestId);
  expect(startRpcConsole).not.toHaveBeenCalled();
});

it("loads recent node effects as drafts without dispatching them", async () => {
  recentRpcConsole.mockResolvedValue([{ ...operation, effect_class: "node_administration", plan_snapshot: { ...operation.plan_snapshot, expected_network: "0x7a69", request: { ...description, method: "evm_snapshot" } } }]);
  render(<RpcConsole />);
  fireEvent.click(await screen.findByRole("button", { name: "载入原请求" }));
  expect(screen.getByLabelText("方法名")).toHaveValue("evm_snapshot");
  expect(startRpcConsole).not.toHaveBeenCalled();
  expect(startDevNodeAction).not.toHaveBeenCalled();
});

it("keeps the same claim when a lost shortcut reply is recovered through the generic review button", async () => {
  describeDevNodeAction.mockResolvedValue({ ...description, method: "evm_mine", effect_class: "node_administration", requires_confirmation: true });
  startDevNodeAction.mockRejectedValueOnce(new Error("IPC reply lost"));
  render(<RpcConsole />);
  fireEvent.click(screen.getByRole("button", { name: "出 1 个区块" }));
  await screen.findByText("IPC reply lost");
  fireEvent.click(screen.getByRole("checkbox"));
  fireEvent.click(screen.getByRole("button", { name: "确认执行一次" }));
  await screen.findByText('{"result":"0x42"}');
  expect(startRpcConsole.mock.calls[0][0].requestId).toBe(startDevNodeAction.mock.calls[0][0].requestId);
});

it("retains unresolved shortcut claims across unrelated draft edits", async () => {
  describeDevNodeAction.mockResolvedValue({ ...description, method: "evm_mine", effect_class: "node_administration", requires_confirmation: true });
  startDevNodeAction.mockRejectedValueOnce(new Error("IPC reply lost")).mockResolvedValue(operation);
  render(<RpcConsole />);
  fireEvent.click(screen.getByRole("button", { name: "出 1 个区块" }));
  await screen.findByText("IPC reply lost");
  fireEvent.change(screen.getByLabelText("方法名"), { target: { value: "eth_getCode" } });
  fireEvent.click(screen.getByRole("button", { name: "出 1 个区块" }));
  await screen.findByText('{"result":"0x42"}');
  expect(startDevNodeAction.mock.calls[1][0].requestId).toBe(startDevNodeAction.mock.calls[0][0].requestId);
});

it.each(["anvil_reset", "hardhat_reset", "evm_revert"])("invalidates cached snapshots after %s", async method => {
  const makeOperation = (id, name, params, result) => ({ ...operation, id, effect_class: "node_administration", plan_snapshot: { ...operation.plan_snapshot, expected_network: "0x7a69", request: { ...description, method: name, params_json: params } }, result: { value: JSON.stringify({ response_json: JSON.stringify({ result }) }) } });
  describeDevNodeAction.mockResolvedValue({ ...description, method: "evm_snapshot", requires_confirmation: true });
  startDevNodeAction.mockResolvedValue(makeOperation(20, "evm_snapshot", "[]", "0x7"));
  render(<RpcConsole />);
  fireEvent.click(screen.getByRole("button", { name: "Snapshot" }));
  expect(await screen.findByRole("button", { name: "Revert 0x7" })).toBeEnabled();
  describeRpcConsole.mockResolvedValue({ ...description, method });
  startRpcConsole.mockResolvedValue(makeOperation(21, method, method === "evm_revert" ? '["0x7"]' : "[]", method === "evm_revert" ? false : true));
  fireEvent.click(screen.getByRole("button", { name: "执行 RPC 请求" }));
  await waitFor(() => expect(screen.getByRole("button", { name: "Revert" })).toBeDisabled());
});

it("scopes snapshot IDs by the actual endpoint and chain", async () => {
  describeDevNodeAction.mockResolvedValue({ ...description, method: "evm_snapshot", requires_confirmation: true });
  startDevNodeAction.mockResolvedValue({ ...operation, id: 20, plan_snapshot: { ...operation.plan_snapshot, expected_network: "0x7a69", request: { ...description, method: "evm_snapshot" } }, result: { value: JSON.stringify({ response_json: '{"result":"0x7"}' }) } });
  render(<RpcConsole />);
  fireEvent.click(screen.getByRole("button", { name: "Snapshot" }));
  expect(await screen.findByRole("button", { name: "Revert 0x7" })).toBeEnabled();
  fireEvent.click(screen.getByText("本地或自定义网络"));
  fireEvent.change(screen.getByLabelText("预期 Chain ID"), { target: { value: "1337" } });
  expect(screen.getByRole("button", { name: "Revert" })).toBeDisabled();
  fireEvent.change(screen.getByLabelText("预期 Chain ID"), { target: { value: "31337" } });
  expect(screen.getByRole("button", { name: "Revert 0x7" })).toBeEnabled();
});
