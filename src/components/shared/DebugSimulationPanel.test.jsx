import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import DebugSimulationPanel, { parseSlotWatches } from "./DebugSimulationPanel.jsx";
import { prepareDebugSimulation, readDebugSimulation } from "../../native/debugTools.js";
import { decodeStorageLayoutWord } from "../../native/abiDirectory.js";
import { startRpcConsole } from "../../native/rpcConsole.js";
import { waitForOperation } from "../../native/client.js";
vi.mock("../../native/debugTools.js", () => ({ prepareDebugSimulation: vi.fn(), readDebugSimulation: vi.fn() }));
vi.mock("../../native/abiDirectory.js", () => ({ decodeStorageLayoutWord: vi.fn() }));
vi.mock("../../native/rpcConsole.js", () => ({ startRpcConsole: vi.fn() }));
vi.mock("../../native/client.js", () => ({ waitForOperation: vi.fn() }));
vi.mock("../../state/TaskCenterContext.jsx", () => ({ OperationLink: ({ id }) => <span>Operation #{id}</span> }));
vi.mock("../kit/workspace.jsx", () => ({ Field: ({ children }) => <>{children}</>, Hint: ({ children }) => <p>{children}</p>, Mono: ({ children }) => <span>{children}</span>, TechDetails: ({ summary }) => <details><summary>{summary}</summary></details> }));
vi.mock("antd", () => ({
  Input: { TextArea: ({ value, onChange, "aria-label": label }) => <textarea aria-label={label} value={value} onChange={onChange} /> },
  Select: ({ options, value, onChange, "aria-label": label }) => <select aria-label={label} value={value} onChange={event => onChange(event.target.value)}>{options.map(item => <option key={item.value} value={item.value}>{item.label}</option>)}</select>,
  Button: ({ children, onClick, disabled }) => <button disabled={disabled} onClick={onClick}>{children}</button>, Alert: ({ title }) => <p role="alert">{title}</p>,
}));
const address = `0x${"11".repeat(20)}`; const slot = `0x${"00".repeat(32)}`;
const chain = { rpc: "http://localhost:8545", chainId: "1" };
const call = { abi: "[]", function: "f()", args: [], address, from: null, block: "latest", value: "0", state_overrides: "" };
const empty = { source: "debug_traceCall", elapsed_ms: 2, total_changes: 0, changes: [], calls: [], transfers: [], next_offset: null };
beforeEach(() => {
  vi.resetAllMocks(); prepareDebugSimulation.mockResolvedValue({ method: "debug_traceCall", params_json: "[]" });
  startRpcConsole.mockResolvedValue({ id: 7 }); waitForOperation.mockResolvedValue({ id: 7, state: "succeeded" }); readDebugSimulation.mockResolvedValue(empty);
});
it("keeps generic watches exact and validates shapes", () => {
  expect(parseSlotWatches(`${address} ${slot} ERC20 balance`)).toEqual([{ address, slot, label: "ERC20 balance" }]);
  expect(() => parseSlotWatches(`${address} 0x1`)).toThrow("32-byte");
});
it("uses durable RPC and bounded page loads, never automatically falling back", async () => {
  readDebugSimulation.mockResolvedValueOnce({ ...empty, total_changes: 51, next_offset: 50 });
  render(<DebugSimulationPanel chain={chain} call={call} />);
  fireEvent.change(screen.getByLabelText("RPC simulation method"), { target: { value: "state_diff" } });
  await act(async () => fireEvent.click(screen.getByText("Run selected RPC simulation")));
  expect(prepareDebugSimulation).toHaveBeenCalledWith({ mode: "state_diff", call: { ...call, state_overrides: [] } }, expect.anything());
  expect(readDebugSimulation).toHaveBeenLastCalledWith({ operation_id: 7, offset: 0, limit: 50, watches: [] }, expect.anything());
  await act(async () => fireEvent.click(screen.getByText("Load next 50 changes")));
  expect(readDebugSimulation).toHaveBeenLastCalledWith({ operation_id: 7, offset: 50, limit: 50, watches: [] }, expect.anything());
  expect(startRpcConsole).toHaveBeenCalledTimes(1);
});
it("renders unsupported node errors without retries or alternate methods", async () => {
  prepareDebugSimulation.mockRejectedValue(new Error("eth_simulateV1 unsupported"));
  render(<DebugSimulationPanel chain={chain} call={call} />);
  await act(async () => fireEvent.click(screen.getByText("Run selected RPC simulation")));
  expect(screen.getByRole("alert")).toHaveTextContent("unsupported"); expect(startRpcConsole).not.toHaveBeenCalled(); expect(prepareDebugSimulation).toHaveBeenCalledTimes(1);
});
it("decodes both actual changed words using the compiler-selected packed type", async () => {
  const before = `0x${"00".repeat(31)}01`; const after = `0x${"00".repeat(31)}02`;
  readDebugSimulation.mockResolvedValue({ ...empty, total_changes: 1, changes: [{ address, field: "storage", slot, before, after, label: "balance" }] });
  decodeStorageLayoutWord.mockResolvedValueOnce("typed-before").mockResolvedValueOnce("typed-after");
  const plan = { label: "uint128", encoding: "inplace", number_of_bytes: "16", offset: 0 };
  render(<DebugSimulationPanel chain={chain} call={call} typedWatches={[{ address, slot, label: "balance", plan }]} />);
  await act(async () => fireEvent.click(screen.getByText("Run selected RPC simulation")));
  expect(decodeStorageLayoutWord).toHaveBeenNthCalledWith(1, { ...plan, word: before }); expect(decodeStorageLayoutWord).toHaveBeenNthCalledWith(2, { ...plan, word: after });
  expect(screen.getByText("typed-before")).toBeVisible(); expect(screen.getByText("typed-after")).toBeVisible();
});
