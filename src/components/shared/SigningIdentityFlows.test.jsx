import React from "react";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import BatchTokenSender from "../features/batch/BatchTokenSender.jsx";
import { listContractTargets } from "../../native/contractTargets.js";
import ContractInteractPanel from "./ContractInteractPanel.jsx";
import { getOperation, startAccountInspection, waitForOperation, importSessionIdentity, prepareEvmWrite, prepareEvmWriteBatch, revokeSessionIdentity } from "../../native/client.js";

vi.mock("../../hooks/useChainRpc.js", () => ({ useChainRpc: () => ({ chainKey: "eth", chainId: 1, rpc: "https://rpc.example", symbol: "ETH" }) }));
vi.mock("../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "en" }) }));
vi.mock("../../hooks/useAbiDescription.js", () => ({ useAbiDescription: () => ({
  description: { functions: [{ name: "set", signature: "set()", inputs: [], isReadOnly: false }, { name: "get", signature: "get()", inputs: [], isReadOnly: true }], events: [] },
  error: "", loading: false,
}) }));
vi.mock("../../native/client.js", () => ({
  importSessionIdentity: vi.fn(), prepareEvmWrite: vi.fn(), prepareEvmWriteBatch: vi.fn(),
  getOperation: vi.fn(), revokeSessionIdentity: vi.fn(), startAccountInspection: vi.fn(), waitForOperation: vi.fn(),
}));
vi.mock("../../native/contractTargets.js", () => ({ listContractTargets: vi.fn(), saveContractTarget: vi.fn(), deleteContractTarget: vi.fn() }));
vi.mock("../../native/abiDirectory.js", () => ({ readAbiFile: vi.fn(), readDirectoryAbi: vi.fn(), scanAbiDirectory: vi.fn(), readDirectoryDeployment: vi.fn(), startAbiWatch: vi.fn(async () => ({ watch_id: "test-watch" })), stopAbiWatch: vi.fn(async () => {}), listenAbiDirectoryChanges: async () => () => {} }));
vi.mock("../../native/transactionDebug.js", () => ({ startTransactionDebug: vi.fn() }));
vi.mock("./ChainRpcSelector.jsx", () => ({ default: () => null }));
vi.mock("./SensitiveField.jsx", () => ({ default: ({ value, setValue, disabled }) => <input aria-label="Signing draft" value={value} disabled={disabled} onChange={event => setValue(event.target.value)} /> }));
vi.mock("./WriteOperationPanel.jsx", () => ({ default: ({ operation }) => <span>Write #{operation.id}</span> }));
vi.mock("./BatchOperationPanel.jsx", () => ({ default: ({ batch }) => <span>Batch #{batch.operation.id}</span> }));
vi.mock("antd", () => {
  const Input = ({ value, onChange, disabled, "aria-label": label }) => <input aria-label={label} value={value} onChange={onChange} disabled={disabled} />;
  Input.TextArea = Input;
  return {
    Input, Alert: ({ title }) => <div role="alert">{title}</div>,
    Button: ({ children, onClick, loading, disabled, "aria-label": label }) => <button aria-label={label} disabled={loading || disabled} onClick={onClick}>{children}</button>,
    Typography: { Text: ({ children }) => <span>{children}</span>, Paragraph: ({ children }) => <p>{children}</p> },
    Select: ({ value, onChange, disabled, options, "aria-label": label }) => <select aria-label={label} value={value || ""} onChange={event => onChange(event.target.value)} disabled={disabled}>
      <option value="">Choose</option>{options.flatMap(item => item.options || [item]).map(item => <option key={item.value} value={item.value}>{item.value}</option>)}
    </select>,
    Segmented: ({ options, value, onChange, "aria-label": label }) => <select aria-label={label} value={value} onChange={(event) => onChange(event.target.value)}>{options.map((item) => <option value={item.value} key={item.value}>{item.label}</option>)}</select>,
    message: { error: vi.fn(), success: vi.fn() },
  };
});

beforeEach(() => {
  vi.resetAllMocks();
  listContractTargets.mockResolvedValue([]);
  importSessionIdentity.mockResolvedValue({ reference: "shared-native-ref", address: "public-address" });
  revokeSessionIdentity.mockResolvedValue();
});

it("batch transfers forget their Native signer and discard the local batch confirmation", async () => {
  prepareEvmWriteBatch.mockResolvedValue({ operation: { id: 12 } });
  const view = render(<BatchTokenSender />);
  fireEvent.change(screen.getByLabelText("Recipients and amounts"), { target: { value: "recipient,1" } });
  fireEvent.change(screen.getByLabelText("Signing draft"), { target: { value: "synthetic-secret" } });
  await act(async () => fireEvent.click(screen.getByText("Prepare batch")));
  expect(screen.getByText("Batch #12")).toBeInTheDocument();
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "Forget signing identity" })));
  expect(revokeSessionIdentity).toHaveBeenCalledWith("shared-native-ref");
  expect(screen.queryByText("Batch #12")).toBeNull();
  expect(screen.queryByText("public-address")).toBeNull();
  expect(screen.getByRole("status")).toHaveTextContent("Signing identity forgotten");
  view.unmount();
  expect(revokeSessionIdentity).toHaveBeenCalledTimes(1);
});

it("contract writes show the chosen public signer and retain a forget failure for retry", async () => {
  prepareEvmWrite.mockResolvedValue({ id: 18 });
  revokeSessionIdentity.mockRejectedValueOnce(new Error("IPC unavailable"));
  render(<ContractInteractPanel presets={[{ key: "general", name: "General", abi: "test-abi" }]} />);
  fireEvent.change(screen.getByLabelText("Contract Address"), { target: { value: "contract-address" } });
  fireEvent.change(screen.getByLabelText("Function"), { target: { value: "set()" } });
  fireEvent.change(screen.getByLabelText("Signing draft"), { target: { value: "synthetic-secret" } });
  await act(async () => fireEvent.click(screen.getByText("Prepare write plan")));
  expect(screen.getByText("Write #18")).toBeInTheDocument();
  expect(screen.getByText("public-address")).toBeInTheDocument();
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "Forget signing identity" })));
  expect(screen.queryByText("Write #18")).toBeNull();
  expect(screen.getByRole("alert")).toHaveTextContent("Could not forget identity: IPC unavailable");
  expect(screen.getByText("public-address")).toBeInTheDocument();
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "Forget signing identity" })));
  expect(screen.queryByText("public-address")).toBeNull();
  expect(screen.getByRole("status")).toHaveTextContent("Signing identity forgotten");
});

it.each(["batch", "contract"])("%s prepares only once for two clicks in the same React update", async (flow) => {
  const prepare = flow === "batch" ? prepareEvmWriteBatch : prepareEvmWrite;
  let finish;
  prepare.mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
  if (flow === "batch") {
    render(<BatchTokenSender />);
    fireEvent.change(screen.getByLabelText("Recipients and amounts"), { target: { value: "recipient,1" } });
  } else {
    render(<ContractInteractPanel presets={[{ key: "general", name: "General", abi: "test-abi" }]} />);
    fireEvent.change(screen.getByLabelText("Contract Address"), { target: { value: "contract-address" } });
    fireEvent.change(screen.getByLabelText("Function"), { target: { value: "set()" } });
  }
  fireEvent.change(screen.getByLabelText("Signing draft"), { target: { value: "synthetic-secret" } });
  const button = screen.getByText(flow === "batch" ? "Prepare batch" : "Prepare write plan");
  await act(async () => { button.click(); button.click(); });
  expect(importSessionIdentity).toHaveBeenCalledTimes(1);
  expect(prepare).toHaveBeenCalledTimes(1);
  expect(screen.queryByRole("alert")).toBeNull();
  await act(async () => finish(flow === "batch" ? { operation: { id: 12 } } : { id: 18 }));
  expect(screen.getByText(flow === "batch" ? "Batch #12" : "Write #18")).toBeInTheDocument();
  expect(button).not.toBeDisabled();
});

it("restores a contract read from its existing task after hiding", async () => {
  const presets = [{ key: "general", name: "General", abi: "test-abi" }];
  startAccountInspection.mockResolvedValueOnce({ id: 19, state: "running" });
  let finish; waitForOperation.mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
  const view = render(<ContractInteractPanel presets={presets} />);
  fireEvent.change(screen.getByLabelText("Contract Address"), { target: { value: "contract-address" } });
  fireEvent.change(screen.getByLabelText("Function"), { target: { value: "get()" } });
  await act(async () => fireEvent.click(screen.getByText("Call")));
  view.rerender(<ContractInteractPanel active={false} presets={presets} />);
  expect(waitForOperation.mock.calls[0][1].signal.aborted).toBe(true);
  await act(async () => finish({ id: 19, state: "succeeded", result: { kind: "contract_call", value: "obsolete" } }));
  getOperation.mockResolvedValueOnce({ id: 19, state: "succeeded", result: { kind: "contract_call", value: "restored-value" } });
  view.rerender(<ContractInteractPanel active presets={presets} />);
  expect(await screen.findByText("restored-value")).toBeInTheDocument();
  expect(screen.queryByText("obsolete")).toBeNull();
  expect(startAccountInspection).toHaveBeenCalledTimes(1);
  expect(getOperation).toHaveBeenCalledExactlyOnceWith(19);
  expect(prepareEvmWrite).not.toHaveBeenCalled();
});

it("switching to transaction debugging clears signing secrets and unexecuted write confirmations", async () => {
  prepareEvmWrite.mockResolvedValue({ id: 18 });
  render(<ContractInteractPanel presets={[{ key: "general", name: "General", abi: "test-abi" }]} />);
  fireEvent.change(screen.getByLabelText("Contract Address"), { target: { value: "contract-address" } });
  fireEvent.change(screen.getByLabelText("Function"), { target: { value: "set()" } });
  fireEvent.change(screen.getByLabelText("Signing draft"), { target: { value: "unsent-secret" } });
  await act(async () => fireEvent.change(screen.getByLabelText("Contract mode"), { target: { value: "debug" } }));
  expect(screen.queryByLabelText("Signing draft")).toBeNull();
  await act(async () => fireEvent.change(screen.getByLabelText("Contract mode"), { target: { value: "call" } }));
  expect(screen.getByLabelText("Signing draft")).toHaveValue("");
  fireEvent.change(screen.getByLabelText("Signing draft"), { target: { value: "synthetic-secret" } });
  await act(async () => fireEvent.click(screen.getByText("Prepare write plan")));
  expect(screen.getByText("Write #18")).toBeInTheDocument();
  await act(async () => fireEvent.change(screen.getByLabelText("Contract mode"), { target: { value: "debug" } }));
  expect(screen.queryByLabelText("Signing draft")).toBeNull();
  await act(async () => fireEvent.change(screen.getByLabelText("Contract mode"), { target: { value: "call" } }));
  expect(screen.queryByText("Write #18")).toBeNull();
  expect(screen.queryByLabelText("Signing draft")).toBeNull();
  expect(prepareEvmWrite).toHaveBeenCalledTimes(1);
});
