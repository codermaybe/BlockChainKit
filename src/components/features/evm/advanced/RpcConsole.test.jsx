import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import RpcConsole from "./RpcConsole.jsx";
import { describeRpcConsole, startRpcConsole } from "../../../../native/rpcConsole.js";
import { cancelOperation, getOperation, waitForOperation } from "../../../../native/client.js";
vi.mock("../../../../native/rpcConsole.js", () => ({ describeRpcConsole: vi.fn(), startRpcConsole: vi.fn(), rpcConsoleCurl: () => "curl" }));
vi.mock("../../../../native/client.js", () => ({ cancelOperation: vi.fn(), getOperation: vi.fn(), waitForOperation: vi.fn() }));
vi.mock("../../../../hooks/useChainRpc.js", () => ({ useChainRpc: () => ({ chainKey: "local", rpc: "http://localhost:8545", chainId: 31337 }) }));
vi.mock("../../../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "zh" }) }));
vi.mock("../../../shared/ChainRpcSelector.jsx", () => ({ default: () => <div>Network</div> }));
vi.mock("../../../shared/ArtifactViewer.jsx", () => ({ default: () => <div>Artifact</div> }));
vi.mock("antd", () => ({
  Alert: ({ title }) => <div role="alert">{title}</div>,
  Button: ({ children, onClick, disabled, loading }) => <button disabled={disabled || loading} onClick={onClick}>{children}</button>,
  Checkbox: ({ checked, disabled, onChange, children }) => <label><input type="checkbox" checked={checked} disabled={disabled} onChange={onChange} />{children}</label>,
  Input: Object.assign(props => <input {...props} />, { TextArea: props => <textarea {...props} /> }),
  Select: ({ options, onChange, disabled, ...props }) => <select aria-label={props["aria-label"]} disabled={disabled} onChange={e => onChange(e.target.value)}><option value="">Template</option>{options.map(o => <option key={o.value} value={o.value}>{o.label}</option>)}</select>,
}));
const description = { method: "eth_blockNumber", params_json: "[]", request_json: "{}", effect_class: "read", requires_confirmation: false };
const operation = { id: 8, state: "succeeded", effect_class: "read", plan_snapshot: { kind: "rpc_console", endpoint: "http://localhost:8545", request: description }, result: { value: JSON.stringify({ elapsed_ms: 4, response_bytes: 44, response_json: '{"result":"0x42"}', decoded_form: false }) } };
beforeEach(() => { vi.resetAllMocks(); describeRpcConsole.mockResolvedValue(description); startRpcConsole.mockResolvedValue(operation); waitForOperation.mockImplementation(async value => value); });

it("executes a read once and displays the exact response and timing", async () => {
  render(<RpcConsole />);
  fireEvent.click(screen.getByRole("button", { name: "执行 RPC 请求" }));
  await screen.findByText('{"result":"0x42"}');
  expect(screen.getByText("4 ms")).toBeInTheDocument();
  expect(startRpcConsole).toHaveBeenCalledTimes(1);
  expect(startRpcConsole).toHaveBeenCalledWith(expect.objectContaining({ expectedNetwork: 31337, confirmed: false }));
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
  expect(startRpcConsole).toHaveBeenCalledWith(expect.objectContaining({ method: "vendor_mutate", confirmed: true }));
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
  expect(describeRpcConsole).toHaveBeenCalledWith({ method: "eth_getBalance", paramsJson: params });
  if (leave === "hide") view.rerender(<RpcConsole active={false} />);
  else view.unmount();
  await act(async () => resolve({ ...description, method: "eth_getBalance", params_json: params }));
  expect(startRpcConsole).not.toHaveBeenCalled();
  expect(waitForOperation).not.toHaveBeenCalled();
  if (leave === "hide") {
    view.rerender(<RpcConsole />);
    expect(screen.queryByText("请求 JSON 与 curl")).toBeNull();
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
