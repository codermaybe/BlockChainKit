import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import BatchContractReader, { argumentRows } from "./BatchContractReader.jsx";
import { startEvmReadBatch } from "../../../native/client.js";

vi.mock("../../../native/client.js", () => ({ startEvmReadBatch: vi.fn() }));
vi.mock("../../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "en" }) }));
vi.mock("../../../hooks/useChainRpc.js", () => ({ useChainRpc: () => ({ chainKey: "eth", chainId: 1, rpc: "http://local.test" }) }));
vi.mock("../../../hooks/useAbiDescription.js", () => ({ useAbiDescription: abi => ({ description: { functions: abi ? [
  { signature: "read(uint256)", selector: "0x12345678", isReadOnly: true, inputs: [{ name: "id", type: "uint256" }] },
  { signature: "write(uint256)", selector: "0x87654321", isReadOnly: false, inputs: [{ name: "id", type: "uint256" }] },
] : [] }, loading: false, error: "" }) }));
vi.mock("../../shared/ChainRpcSelector.jsx", () => ({ default: () => null }));
vi.mock("../../shared/ContractSourceControl.jsx", () => ({ default: ({ onApply }) => <button onClick={() => onApply({ abi: '["function read(uint256) view returns (uint256)"]' })}>Choose ABI directory</button> }));
vi.mock("../../shared/TextFileImport.jsx", () => ({ default: ({ onImport }) => <button onClick={() => onImport('["9007199254740993"]\n["2"]')}>Import draft</button> }));
vi.mock("../../shared/ReadBatchOperationPanel.jsx", () => ({ default: ({ batch }) => <p>Batch #{batch.operation.id}</p> }));
vi.mock("antd", () => {
  const Input = props => <input {...props} />;
  Input.TextArea = function TextArea(props) { return <textarea {...props} />; };
  return { Input,
    Select: ({ value, options, onChange, disabled, "aria-label": label }) => <select value={value || ""} disabled={disabled} aria-label={label} onChange={event => onChange(event.target.value)}><option value="">Choose</option>{options.map(option => <option key={option.value} value={option.value}>{option.label}</option>)}</select>,
    InputNumber: ({ value, onChange, ...props }) => <input {...props} value={value} onChange={event => onChange(Number(event.target.value))} />,
    Button: ({ children, loading, disabled, onClick }) => <button disabled={disabled || loading} onClick={onClick}>{children}</button>,
    Alert: ({ title }) => <div role="alert">{title}</div>,
  };
});

beforeEach(() => { vi.clearAllMocks(); startEvmReadBatch.mockResolvedValue({ operation: { id: 9 } }); });
async function fill() {
  fireEvent.click(screen.getByRole("button", { name: "Choose ABI directory" }));
  fireEvent.change(screen.getByLabelText("Contract address"), { target: { value: `0x${"11".repeat(20)}` } });
  fireEvent.change(screen.getByLabelText("Read function"), { target: { value: "read(uint256)" } });
  fireEvent.click(screen.getByRole("button", { name: "Import draft" }));
}
it("submits one native batch with exact string arguments and exposes only read functions", async () => {
  render(<BatchContractReader />); await fill();
  expect(screen.queryByRole("option", { name: /write/ })).not.toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Start contract reads" }));
  await screen.findByText("Batch #9");
  expect(startEvmReadBatch).toHaveBeenCalledTimes(1);
  expect(startEvmReadBatch).toHaveBeenCalledWith(expect.objectContaining({ addresses: [], concurrency: 8, asset: expect.objectContaining({ kind: "contract_calls", function: "read(uint256)", rows: [["9007199254740993"], ["2"]] }) }));
});
it("rejects numeric JSON rows before they can silently lose precision", async () => {
  render(<BatchContractReader />); await fill();
  fireEvent.change(screen.getByLabelText("Argument rows"), { target: { value: "[9007199254740993]" } });
  fireEvent.click(screen.getByRole("button", { name: "Start contract reads" }));
  await screen.findByText(/JSON array of strings/);
  expect(startEvmReadBatch).not.toHaveBeenCalled();
});
it("rejects stale start replies after hiding the retained tab", async () => {
  let resolve;
  startEvmReadBatch.mockReturnValue(new Promise(done => { resolve = done; }));
  const view = render(<BatchContractReader />); await fill();
  fireEvent.click(screen.getByRole("button", { name: "Start contract reads" }));
  await waitFor(() => expect(startEvmReadBatch).toHaveBeenCalledTimes(1));
  view.rerender(<BatchContractReader active={false} />);
  await act(async () => resolve({ operation: { id: 10 } }));
  view.rerender(<BatchContractReader />);
  expect(screen.queryByText("Batch #10")).not.toBeInTheDocument();
});


it("accepts plain values and CSV without rounding large integers", () => {
  expect(argumentRows("9007199254740993\n2", false, 1)).toEqual([["9007199254740993"], ["2"]]);
  expect(argumentRows('0xabc,9007199254740993\n"hello,world",2', false, 2)).toEqual([["0xabc", "9007199254740993"], ["hello,world", "2"]]);
  expect(argumentRows('" hello ", 2', false, 2)).toEqual([[" hello ", "2"]]);
  expect(argumentRows('["[1,2]", "(3,true)"]', false, 2)).toEqual([["[1,2]", "(3,true)"]]);
  expect(() => argumentRows("1,2\n3", false, 2)).toThrow("Row 2");
  expect(() => argumentRows('"unterminated,2', false, 2)).toThrow("unclosed CSV quote");
});

it("submits plain single-argument rows from the visible draft", async () => {
  render(<BatchContractReader />); await fill();
  fireEvent.change(screen.getByLabelText("Argument rows"), { target: { value: "9007199254740993\n2" } });
  fireEvent.click(screen.getByRole("button", { name: "Start contract reads" }));
  await screen.findByText("Batch #9");
  expect(startEvmReadBatch).toHaveBeenCalledWith(expect.objectContaining({ asset: expect.objectContaining({ rows: [["9007199254740993"], ["2"]] }) }));
});
