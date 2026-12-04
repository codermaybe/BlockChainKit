import { act, fireEvent, render, renderHook, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import ContractInteractPanel from "./ContractInteractPanel.jsx";
import { readAbiFile, readDirectoryAbi, readDirectoryDeployment, scanAbiDirectory } from "../../native/abiDirectory.js";
import { describeEvmAbi, getOperation, prepareEvmWrite, startAccountInspection, startRpcInspection, waitForOperation } from "../../native/client.js";
import { prepareContractSimulation, encodeContractCalldata, decodeContractOutput, decodeContractRevert } from "../../native/contractWorkbench.js";
import { startTransactionDebug, startCallDebug } from "../../native/transactionDebug.js";
import { listContractTargets, saveContractTarget } from "../../native/contractTargets.js";
import { chooseAbiDirectory, chooseAbiFile } from "../../native/fileDialog.js";
import { useContractDebug } from "./useContractDebug.js";
import { ToolNavigationContext } from "../../state/ToolNavigationContext.jsx";

const settings = vi.hoisted(() => ({ onChangeChain: vi.fn(), onChangeRpc: vi.fn() }));
vi.mock("../../hooks/useChainRpc.js", () => ({ useChainRpc: () => ({ chainKey: "eth", chainId: 1, rpc: "http://localhost:8545", ...settings }) }));
vi.mock("../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "en" }) }));
vi.mock("../../hooks/useSessionIdentity.js", () => ({ useSessionIdentity: () => ({ forgetting: false, getIdentity: async () => ({ reference: "session" }) }) }));
vi.mock("../../native/client.js", () => ({
  describeEvmAbi: vi.fn(), prepareEvmWrite: vi.fn(), startAccountInspection: vi.fn(), startRpcInspection: vi.fn(), waitForOperation: vi.fn(), getOperation: vi.fn(),
}));
vi.mock("../../native/contractWorkbench.js", () => ({ prepareContractSimulation: vi.fn(), encodeContractCalldata: vi.fn(), decodeContractOutput: vi.fn(), decodeContractRevert: vi.fn() }));
vi.mock("../../native/abiDirectory.js", () => ({ readAbiFile: vi.fn(), readDirectoryAbi: vi.fn(), readDirectoryDeployment: vi.fn(), scanAbiDirectory: vi.fn(), startAbiWatch: vi.fn(async () => ({ watch_id: "test-watch" })), stopAbiWatch: vi.fn(async () => {}), listenAbiDirectoryChanges: async () => () => {} }));
vi.mock("../../native/contractTargets.js", () => ({ listContractTargets: vi.fn(), saveContractTarget: vi.fn(), deleteContractTarget: vi.fn() }));
vi.mock("../../native/fileDialog.js", () => ({ chooseAbiDirectory: vi.fn(), chooseAbiFile: vi.fn() }));
vi.mock("../../native/transactionDebug.js", () => ({ startTransactionDebug: vi.fn(), startCallDebug: vi.fn() }));
vi.mock("./ChainRpcSelector.jsx", () => ({ default: () => null }));
vi.mock("./SessionIdentityControl.jsx", () => ({ default: () => null }));
vi.mock("./WriteOperationPanel.jsx", () => ({ default: ({ operation }) => <span>Write #{operation.id}</span> }));
vi.mock("antd", async () => {
  const { useState } = await import("react");
  const Input = ({ onPressEnter, ...props }) => <input {...props} onKeyDown={(event) => { if (event.key === "Enter") onPressEnter?.(event); }} />;
  Input.TextArea = function TextArea(props) { return <textarea {...props} />; };
  function Select({ options, value, onChange, disabled, showSearch, "aria-label": label }) {
    const [search, setSearch] = useState("");
    const entries = options.flatMap((item) => item.options || [item]);
    const matching = showSearch ? entries.filter((item) => String(item[showSearch.optionFilterProp] || "").toLowerCase().includes(search.toLowerCase())) : entries;
    return <>
      {showSearch && <input aria-label={`${label} search`} value={search} onChange={(event) => setSearch(event.target.value)} />}
      <select aria-label={label} value={value || ""} disabled={disabled} onChange={(event) => onChange(event.target.value)}>
        <option value="">Choose</option>{matching.map((item) => <option key={item.value} value={item.value}>{typeof item.label === "string" ? item.label : item.searchText || item.value}</option>)}
      </select>
    </>;
  }
  return {
    Input, Select,
    Segmented: ({ options, value, onChange, "aria-label": label }) => <select aria-label={label} value={value} onChange={(event) => onChange(event.target.value)}>{options.map((item) => <option value={item.value} key={item.value}>{item.label}</option>)}</select>,
    Pagination: () => null,
    Checkbox: ({ children, checked, onChange }) => <label><input type="checkbox" checked={checked} onChange={onChange} />{children}</label>,
    Alert: ({ title }) => <div role="alert">{title}</div>,
    Button: ({ children, onClick, disabled, loading }) => <button onClick={onClick} disabled={disabled || loading}>{children}</button>,
  };
});

const ABI_V1 = '["function read(uint256 index) view returns (uint256)","function write(uint256 value)"]';
const ABI_V2 = '["function newer() view returns (uint256)","function write(uint256 value)"]';
const ADDRESS = `0x${"12".repeat(20)}`;
const PRESETS = [{ key: "general", name: "General", abi: null }, { key: "known", name: "Known ABI", abi: JSON.parse(ABI_V1) }];
const entries = [
  { relative_path: "out/One.sol/Token.json", contract_name: "Token", source_name: "src/One.sol", abi_digest: "abi-v1", file_digest: "file-1", function_count: 2, event_count: 0 },
  { relative_path: "artifacts/contracts/Two.sol/Token.json", contract_name: "Token", source_name: "contracts/Two.sol", abi_digest: "abi-v1", file_digest: "file-2", function_count: 2, event_count: 0 },
];
const DIRECTORY = { scan_id: "scan-1", root: "/work/contracts", revision: "revision-1", entries, skipped: { invalid: 0 } };
function document(entry = entries[0], abi = ABI_V1) {
  return { abi, abi_digest: entry.abi_digest, source: { root: DIRECTORY.root, relative_path: entry.relative_path, contract_name: entry.contract_name, source_name: entry.source_name, file_digest: entry.file_digest } };
}
function descriptor(abi) {
  return { functions: [
    abi === ABI_V2 ? { name: "newer", signature: "newer()", selector: "0x11111111", inputs: [], isReadOnly: true } : { name: "read", signature: "read(uint256)", selector: "0x22222222", inputs: [{ name: "index", type: "uint256" }], isReadOnly: true },
    { name: "write", signature: "write(uint256)", selector: "0x33333333", inputs: [{ name: "value", type: "uint256" }], isReadOnly: false },
  ], events: [] };
}
function deferred() { let resolve, reject; const promise = new Promise((finish, fail) => { resolve = finish; reject = fail; }); return { promise, resolve, reject }; }
async function select(label, value) { await act(async () => fireEvent.change(screen.getByLabelText(label), { target: { value } })); }
async function type(label, value) { await act(async () => fireEvent.change(screen.getByLabelText(label), { target: { value } })); }
async function click(label) {
  const button = screen.getByRole("button", { name: label, exact: true });
  await waitFor(() => expect(button).not.toBeDisabled());
  await act(async () => fireEvent.click(button));
}
async function mount(active = true) {
  let view;
  await act(async () => { view = render(<ContractInteractPanel presets={PRESETS} active={active} />); });
  return view;
}
async function rerender(view, active = true) {
  await act(async () => view.rerender(<ContractInteractPanel presets={PRESETS} active={active} />));
}
async function alternatives() { await select("ABI source", "manual"); }
async function scan() {
  await select("ABI source", "directory");
  await type("ABI directory", DIRECTORY.root); await click("Scan");
  await screen.findByLabelText("Contract ABI");
}
async function adopt(path = entries[0].relative_path) {
  await scan(); await select("Contract ABI", path);
  await waitFor(() => expect(screen.getByLabelText("Function")).not.toBeDisabled());
}
async function readCurrent() {
  await select("Function", "read(uint256)"); await type("index", "7");
  await click("Call"); await screen.findByText("read-result");
}
async function prepareCurrent() {
  await type("Contract Address", ADDRESS); await select("Function", "write(uint256)"); await type("value", "123");
  await click("Prepare write plan"); await screen.findByText("Write #20");
}

const originalClipboard = Object.getOwnPropertyDescriptor(navigator, "clipboard");
afterEach(() => {
  if (originalClipboard) Object.defineProperty(navigator, "clipboard", originalClipboard);
  else delete navigator.clipboard;
});

beforeEach(() => {
  vi.resetAllMocks();
  listContractTargets.mockResolvedValue([]);
  scanAbiDirectory.mockResolvedValue(DIRECTORY);
  readDirectoryAbi.mockImplementation(async ({ relativePath }) => document(entries.find((entry) => entry.relative_path === relativePath)));
  readAbiFile.mockResolvedValue(document());
  describeEvmAbi.mockImplementation(async (abi) => descriptor(abi));
  startAccountInspection.mockResolvedValue({ id: 10, state: "running" });
  waitForOperation.mockResolvedValue({ id: 10, state: "succeeded", result: { kind: "contract_call", value: "read-result" } });
  prepareEvmWrite.mockResolvedValue({ id: 20, state: "prepared" });
  prepareContractSimulation.mockResolvedValue({ method: "eth_call", params: [{ to: ADDRESS, data: "0x33333333" }, "0x2a"], data: "0x33333333", output_signature: "write(uint256)" });
  encodeContractCalldata.mockResolvedValue({ data: "0x33333333" });
  decodeContractOutput.mockResolvedValue({ parameters: [{ type: "uint256", name: "answer", value: "9007199254740993" }] });
  startRpcInspection.mockResolvedValue({ id: 30, state: "running" });
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: vi.fn().mockResolvedValue() } });
});

it("simulates a write with arbitrary from and historical block without preparing a signed write", async () => {
  waitForOperation.mockResolvedValueOnce({ id: 30, state: "succeeded", result: { kind: "rpc_read", value: '"0x00000000"' } });
  await mount(); await adopt(); await type("Contract Address", ADDRESS);
  await select("Function", "write(uint256)"); await type("value", "123");
  await type("Simulation from (optional)", `0x${"44".repeat(20)}`); await type("Block Tag / Number", "42"); await type("Simulation value", "0.1");
  await click("Dry-run (eth_call)");
  await screen.findByText("9007199254740993");
  expect(prepareContractSimulation).toHaveBeenCalledExactlyOnceWith({ abi: ABI_V1, functionName: "write(uint256)", args: ["123"], address: ADDRESS, from: `0x${"44".repeat(20)}`, block: "42", value: "0.1", stateOverrides: [] });
  expect(startRpcInspection).toHaveBeenCalledExactlyOnceWith({ endpoint: "http://localhost:8545", expectedNetwork: 1, method: "eth_call", params: [{ to: ADDRESS, data: "0x33333333" }, "0x2a"] });
  expect(prepareEvmWrite).not.toHaveBeenCalled(); expect(startAccountInspection).not.toHaveBeenCalled();
  expect(decodeContractOutput).toHaveBeenCalledExactlyOnceWith("write(uint256)", "0x00000000");
});

it("exports calldata with no contract address, signer, or RPC operation", async () => {
  await mount(); await adopt(); await select("Function", "write(uint256)"); await type("value", "123");
  await click("Generate calldata");
  await screen.findByRole("button", { name: "Copy calldata" });
  await click("Copy calldata");
  expect(navigator.clipboard.writeText).toHaveBeenCalledExactlyOnceWith("0x33333333");
  expect(encodeContractCalldata).toHaveBeenCalledExactlyOnceWith({ abi: ABI_V1, functionName: "write(uint256)", args: ["123"] });
  expect(prepareEvmWrite).not.toHaveBeenCalled(); expect(startRpcInspection).not.toHaveBeenCalled();
});

it("uses the same eth_call path for read functions with explicit historical settings", async () => {
  waitForOperation.mockResolvedValueOnce({ id: 30, state: "succeeded", result: { kind: "rpc_read", value: '"0x"' } });
  await mount(); await adopt(); await type("Contract Address", ADDRESS); await select("Function", "read(uint256)"); await type("index", "7");
  await type("Block Tag / Number", "12345"); await click("Call");
  await screen.findByText("9007199254740993");
  expect(prepareContractSimulation).toHaveBeenCalledWith(expect.objectContaining({ functionName: "read(uint256)", block: "12345", from: "" }));
  expect(startAccountInspection).not.toHaveBeenCalled();
});

it("decodes actual RPC revert evidence while keeping the failed simulation status", async () => {
  const error = { code: "rpc_rejected", message: "execution reverted", detail: { data: "0xdeadbeef" } };
  waitForOperation.mockRejectedValueOnce(Object.assign(new Error(error.message), { operation: { id: 30, state: "failed", error } }));
  decodeContractRevert.mockResolvedValueOnce({ status: "decoded", decoded: { signature: "Unauthorized(address)", parameters: [{ type: "address", name: "caller", value: ADDRESS }] } });
  await mount(); await adopt(); await type("Contract Address", ADDRESS); await select("Function", "write(uint256)"); await type("value", "123");
  await click("Dry-run (eth_call)");
  await screen.findByText("Unauthorized(address)");
  expect(screen.getByRole("alert")).toHaveTextContent("execution reverted");
  expect(decodeContractRevert).toHaveBeenCalledExactlyOnceWith(ABI_V1, "0xdeadbeef");
  expect(prepareEvmWrite).not.toHaveBeenCalled();
});

it("ignores a simulation preparation reply after changing the ABI source", async () => {
  const preparation = deferred(); prepareContractSimulation.mockReturnValueOnce(preparation.promise);
  await mount(); await adopt(); await type("Contract Address", ADDRESS); await select("Function", "write(uint256)");
  await click("Dry-run (eth_call)");
  // The source can be invalidated externally even while the form is disabled.
  const originalAbi = ABI_V1;
  await select("Contract mode", "debug");
  await act(async () => preparation.resolve({ method: "eth_call", params: [], data: "0x", output_signature: "write(uint256)" }));
  expect(startRpcInspection).not.toHaveBeenCalled();
  expect(prepareContractSimulation).toHaveBeenCalledWith(expect.objectContaining({ abi: originalAbi }));
});

it("scans one directory without adopting its first ABI or exposing project and saved-target controls", async () => {
  await mount();
  expect(scanAbiDirectory).not.toHaveBeenCalled();
  expect(screen.queryByLabelText("Saved targets")).toBeNull();
  expect(screen.queryByLabelText("Linked projects")).toBeNull();
  expect(screen.queryByRole("button", { name: "Save target" })).toBeNull();
  await scan();
  expect(scanAbiDirectory).toHaveBeenCalledExactlyOnceWith({ root: DIRECTORY.root });
  expect(screen.getByLabelText("Contract ABI")).toHaveValue("");
  expect(readDirectoryAbi).not.toHaveBeenCalled();
  expect(describeEvmAbi).not.toHaveBeenCalled();
  expect(screen.getByLabelText("Function")).toBeDisabled();
});

it("searches artifact paths, adopts only the selected file, and uses its ABI for contract reads", async () => {
  await mount(); await scan();
  await type("Contract ABI search", "artifacts/");
  expect(screen.queryByRole("option", { name: `Token · ${entries[0].relative_path}` })).toBeNull();
  expect(screen.getByRole("option", { name: `Token · ${entries[1].relative_path}` })).toBeInTheDocument();
  await select("Contract ABI", entries[1].relative_path);
  await waitFor(() => expect(screen.getByLabelText("Function")).not.toBeDisabled());
  expect(readDirectoryAbi).toHaveBeenCalledExactlyOnceWith({ scanId: DIRECTORY.scan_id, relativePath: entries[1].relative_path, expectedFileDigest: entries[1].file_digest });
  await type("Contract Address", ADDRESS); await readCurrent();
  expect(startAccountInspection).toHaveBeenLastCalledWith(expect.objectContaining({ abi: ABI_V1, to: ADDRESS, functionName: "read(uint256)", args: ["7"] }));
});

it("keeps pasted and preset ABIs available in the secondary source section", async () => {
  await mount(); await alternatives(); await type("ABI", ABI_V1); await type("Contract Address", ADDRESS);
  await waitFor(() => expect(screen.getByLabelText("Function")).not.toBeDisabled()); await readCurrent();
  await select("Contract Type", "known");
  expect(screen.getByLabelText("Function")).toHaveValue("");
  expect(screen.queryByText("read-result")).toBeNull();
  expect(screen.queryByLabelText("ABI")).toBeNull();
  expect(readDirectoryAbi).not.toHaveBeenCalled();
});

it("refreshes explicitly, immediately clears the old write confirmation, and requires a new file selection", async () => {
  const refresh = deferred();
  await mount(); await adopt(); await prepareCurrent();
  scanAbiDirectory.mockReturnValueOnce(refresh.promise);
  await click("Refresh");
  expect(screen.queryByText("Write #20")).toBeNull();
  expect(screen.queryByLabelText("value")).toBeNull();
  expect(screen.getByLabelText("Function")).toBeDisabled();
  const updated = { ...entries[0], abi_digest: "abi-v2", file_digest: "file-updated" };
  await act(async () => refresh.resolve({ ...DIRECTORY, scan_id: "scan-2", entries: [updated] }));
  expect(readDirectoryAbi).toHaveBeenCalledTimes(1);
  expect(screen.getByLabelText("Contract ABI")).toHaveValue("");
  readDirectoryAbi.mockResolvedValueOnce(document(updated, ABI_V2));
  await select("Contract ABI", updated.relative_path);
  await waitFor(() => expect(screen.getByRole("option", { name: /newer\(\).*0x11111111/ })).toBeInTheDocument());
  expect(readDirectoryAbi).toHaveBeenLastCalledWith({ scanId: "scan-2", relativePath: updated.relative_path, expectedFileDigest: updated.file_digest });
  expect(prepareEvmWrite).toHaveBeenCalledTimes(1);
});

it("keeps calls disabled after a failed directory refresh instead of using the previous ABI", async () => {
  await mount(); await adopt(); await prepareCurrent();
  scanAbiDirectory.mockRejectedValueOnce(new Error("Directory unavailable"));
  await click("Refresh"); await screen.findByText(/Could not scan directory: Directory unavailable/);
  expect(screen.queryByText("Write #20")).toBeNull();
  expect(screen.getByLabelText("Function")).toBeDisabled();
  expect(screen.getByRole("button", { name: "Call", exact: true })).toBeDisabled();
  expect(prepareEvmWrite).toHaveBeenCalledTimes(1);
});

it("invalidates an adopted ABI before reading another file and reports a stale scan without leaving write enabled", async () => {
  await mount(); await adopt(); await prepareCurrent();
  readDirectoryAbi.mockRejectedValueOnce(new Error("Scan expired"));
  await select("Contract ABI", entries[1].relative_path);
  await screen.findByText(/Scan expired.*Scan the directory again/);
  expect(screen.queryByText("Write #20")).toBeNull();
  expect(screen.getByLabelText("Function")).toBeDisabled();
  expect(screen.getByLabelText("Contract ABI")).toHaveValue("");
  expect(screen.getByRole("button", { name: "Call", exact: true })).toBeDisabled();
});

it("rejects a late file reply when its directory draft changes", async () => {
  const pending = deferred(); readDirectoryAbi.mockReturnValueOnce(pending.promise);
  await mount(); await scan(); await select("Contract ABI", entries[0].relative_path);
  await type("ABI directory", "/work/other");
  await act(async () => pending.resolve(document()));
  expect(screen.queryByLabelText("Contract ABI")).toBeNull();
  expect(screen.getByLabelText("Function")).toBeDisabled();
  expect(describeEvmAbi).not.toHaveBeenCalled();
});

it("rejects a hidden directory scan and does not rescan automatically when shown", async () => {
  const pending = deferred(); scanAbiDirectory.mockReturnValueOnce(pending.promise);
  const view = await mount(); await select("ABI source", "directory"); await type("ABI directory", DIRECTORY.root); await click("Scan");
  await rerender(view, false); await act(async () => pending.resolve(DIRECTORY));
  await rerender(view);
  expect(screen.queryByLabelText("Contract ABI")).toBeNull();
  expect(scanAbiDirectory).toHaveBeenCalledTimes(1);
  expect(readDirectoryAbi).not.toHaveBeenCalled();
});

it("imports a single file explicitly and clears it before a failed replacement", async () => {
  await mount(); await alternatives(); await select("ABI source", "file");
  await type("ABI / artifact file path", "/work/Standalone.json"); await click("Import ABI");
  await waitFor(() => expect(screen.getByLabelText("Function")).not.toBeDisabled());
  await prepareCurrent();
  await type("ABI / artifact file path", "/work/missing.json");
  expect(screen.queryByText("Write #20")).toBeNull();
  readAbiFile.mockRejectedValueOnce(new Error("File unreadable"));
  await click("Import ABI"); await screen.findByText(/Could not read ABI: File unreadable/);
  expect(screen.getByLabelText("Function")).toBeDisabled();
  expect(prepareEvmWrite).toHaveBeenCalledTimes(1);
});

it("rejects pending import and ABI-description replies across hiding", async () => {
  const pending = deferred(); readAbiFile.mockReturnValueOnce(pending.promise);
  const view = await mount(); await alternatives(); await select("ABI source", "file");
  await type("ABI / artifact file path", "/work/Standalone.json"); await click("Import ABI");
  await rerender(view, false); await act(async () => pending.resolve(document()));
  expect(describeEvmAbi).not.toHaveBeenCalled();
  await rerender(view); expect(readAbiFile).toHaveBeenCalledTimes(1);
  const description = deferred(); describeEvmAbi.mockReturnValueOnce(description.promise);
  await click("Import ABI"); await waitFor(() => expect(describeEvmAbi).toHaveBeenCalledTimes(1));
  await rerender(view, false); await act(async () => description.resolve(descriptor(ABI_V1)));
  expect(screen.queryByRole("option", { name: /read\(uint256\)/ })).toBeNull();
});

it("searches functions by selector and copies the full selected signature and selector", async () => {
  await mount(); await adopt();
  await type("Function search", "0x33333333");
  expect(screen.queryByRole("option", { name: /read\(uint256\)/ })).toBeNull();
  expect(screen.getByRole("option", { name: /write\(uint256\).*0x33333333/ })).toBeInTheDocument();
  await select("Function", "write(uint256)");
  await click("Copy signature"); await click("Copy selector");
  expect(navigator.clipboard.writeText.mock.calls).toEqual([["write(uint256)"], ["0x33333333"]]);
});

const HASH = `0x${"ab".repeat(32)}`;
function debugOperation(id = 30, overrides = {}) {
  return { id, state: "succeeded", result: { transaction_debug: {
    inspection: { hash: HASH, state: "mined", transaction: { to: `0x${"34".repeat(20)}` }, receipt: { execution_success: false } },
    focus_address: ADDRESS, abi_digest: "abi-v1", abi_source: document().source,
    input: { status: "decoded", raw: "0x22222222", decoded: { signature: "read(uint256)", selector: "0x22222222", parameters: [{ name: "index", type: "uint256", value: "7", indexed: false, hashed: false }] } },
    events: [], error: { status: "not_requested", source: "unavailable" }, ...overrides,
  } } };
}
async function debugReady() {
  await adopt(); await type("Contract Address", ADDRESS); await select("Contract mode", "debug"); await type("Transaction hash", HASH);
}

it("analyzes pasted ABI without a directory and still requires a focused address", async () => {
  startTransactionDebug.mockResolvedValue({ id: 30, state: "running" }); waitForOperation.mockResolvedValue(debugOperation());
  await mount(); await alternatives(); await type("ABI", ABI_V1);
  await select("Contract mode", "debug"); await type("Transaction hash", HASH); await type("Contract Address", ADDRESS);
  await click("Analyze transaction");
  expect(startTransactionDebug).toHaveBeenCalledWith(expect.objectContaining({ abi: ABI_V1, abiSelection: undefined, focusAddress: ADDRESS }));
  expect(scanAbiDirectory).not.toHaveBeenCalled();
  await type("Contract Address", "");
  expect(screen.getByRole("button", { name: "Analyze transaction" })).toBeDisabled();
});

it("analyzes the selected directory ABI and requests revert data only as a separate explicit operation", async () => {
  startTransactionDebug.mockResolvedValueOnce({ id: 30, state: "running" }).mockResolvedValueOnce({ id: 31, state: "running" });
  waitForOperation.mockResolvedValueOnce(debugOperation()).mockResolvedValueOnce(debugOperation(31, { error: { status: "decoded", source: "transaction_trace", decode: { status: "decoded", raw: "0xdeadbeef", decoded: { signature: "Denied()", selector: "0xdeadbeef", parameters: [] } } } }));
  await mount(); await debugReady(); await click("Analyze transaction");
  expect(startTransactionDebug).toHaveBeenCalledExactlyOnceWith({ endpoint: "http://localhost:8545", expectedNetwork: "1", hash: HASH, focusAddress: ADDRESS, abiSelection: { scanId: DIRECTORY.scan_id, relativePath: entries[0].relative_path, expectedFileDigest: entries[0].file_digest }, abi: ABI_V1, trace: false, bindings: [] });
  expect(screen.getByLabelText("Contract Address")).toHaveValue(ADDRESS);
  await select("Decoded data", "error");
  expect(screen.getByText("Transaction failed; revert data has not been obtained.")).toBeInTheDocument();
  await click("Get revert data");
  expect(startTransactionDebug).toHaveBeenCalledTimes(2);
  expect(startTransactionDebug).toHaveBeenLastCalledWith(expect.objectContaining({ trace: true, focusAddress: ADDRESS }));
  expect(screen.getByText("Denied()", { exact: true })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "View task #31" })).toBeInTheDocument();
  expect(startAccountInspection).not.toHaveBeenCalled();
});

it("keeps a previous analysis across call-parameter edits but disables its trace action after changing the hash", async () => {
  startTransactionDebug.mockResolvedValue({ id: 30, state: "running" }); waitForOperation.mockResolvedValueOnce(debugOperation());
  await mount(); await debugReady(); await click("Analyze transaction");
  await select("Contract mode", "call"); await select("Function", "write(uint256)"); await type("value", "999");
  getOperation.mockResolvedValue(debugOperation()); await select("Contract mode", "debug");
  expect(screen.getByText(HASH, { exact: true })).toBeInTheDocument();
  await type("Transaction hash", `0x${"cd".repeat(32)}`); await select("Decoded data", "error");
  expect(screen.getByText("Showing the previous analysis; analyze again to use the current inputs.")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Get revert data" })).toBeNull();
  expect(startTransactionDebug).toHaveBeenCalledTimes(1);
});

it("rejects a late debug start reply after editing the hash", async () => {
  const start = deferred(); startTransactionDebug.mockReturnValueOnce(start.promise);
  await mount(); await debugReady(); await click("Analyze transaction");
  await type("Transaction hash", `0x${"cd".repeat(32)}`);
  await act(async () => start.resolve(debugOperation()));
  expect(screen.queryByRole("button", { name: "View task #30" })).toBeNull();
  expect(waitForOperation).not.toHaveBeenCalled();
});

it("can analyze again after replacing the hash with the same value and rejects the replaced request", async () => {
  const first = deferred();
  startTransactionDebug.mockReturnValueOnce(first.promise).mockResolvedValueOnce({ id: 31, state: "running" });
  waitForOperation.mockResolvedValueOnce(debugOperation(31));
  const { result } = renderHook(() => useContractDebug({
    active: true, chain: { rpc: "http://localhost:8545", chainId: 1 }, address: ADDRESS,
    document: { ...document(), directorySelection: { scanId: DIRECTORY.scan_id, relativePath: entries[0].relative_path, expectedFileDigest: entries[0].file_digest } },
  }));
  await act(async () => result.current.editHash(HASH));
  let firstRun;
  await act(async () => { firstRun = result.current.run(); });
  await act(async () => result.current.editHash(HASH));
  await act(async () => result.current.run());
  expect(startTransactionDebug).toHaveBeenCalledTimes(2);
  expect(result.current.operation.id).toBe(31);
  await act(async () => { first.resolve(debugOperation(30)); await firstRun; });
  expect(result.current.operation.id).toBe(31);
  expect(waitForOperation).toHaveBeenCalledTimes(1);
});

it("can analyze after selecting the same directory ABI again", async () => {
  startTransactionDebug.mockResolvedValue({ id: 30, state: "running" });
  waitForOperation.mockResolvedValue(debugOperation());
  await mount(); await debugReady(); await click("Analyze transaction");
  await select("Contract ABI", entries[0].relative_path);
  expect(readDirectoryAbi).toHaveBeenCalledTimes(2);
  await click("Analyze transaction");
  expect(startTransactionDebug).toHaveBeenCalledTimes(2);
});

it("restores an existing debug task after hiding while requiring ABI reselection after the directory rescan", async () => {
  const completion = deferred(); startTransactionDebug.mockResolvedValueOnce({ id: 30, state: "running" }); waitForOperation.mockReturnValueOnce(completion.promise);
  const view = await mount(); await debugReady(); await click("Analyze transaction");
  const signal = waitForOperation.mock.calls[0][1].signal;
  await rerender(view, false); expect(signal.aborted).toBe(true);
  await act(async () => completion.resolve(debugOperation(30, { input: { status: "error", raw: "0x", error: { message: "Obsolete response" } } })));
  getOperation.mockResolvedValueOnce(debugOperation()); await rerender(view);
  expect(screen.queryByText("Obsolete response")).toBeNull();
  await select("Decoded data", "input");
  expect(screen.getByText("read(uint256)", { exact: true })).toBeInTheDocument();
  expect(screen.getByText("Showing the previous analysis; analyze again to use the current inputs.")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Analyze transaction" })).toBeDisabled();
  await select("Decoded data", "error");
  expect(screen.queryByRole("button", { name: "Get revert data" })).toBeNull();
  expect(getOperation).toHaveBeenCalledExactlyOnceWith(30);
  expect(startTransactionDebug).toHaveBeenCalledTimes(1);
  await select("Contract mode", "call");
  expect(screen.getByLabelText("Function")).toBeDisabled();
  expect(screen.getByRole("button", { name: "Call", exact: true })).toBeDisabled();
  expect(prepareEvmWrite).not.toHaveBeenCalled();
});

it.each(["hide", "unmount"])("does not observe a debug task whose creation reply arrives after %s", async (leave) => {
  const creation = deferred();
  startTransactionDebug.mockReturnValueOnce(creation.promise);
  const view = await mount(); await debugReady(); await click("Analyze transaction");
  if (leave === "hide") await rerender(view, false);
  else view.unmount();
  await act(async () => { creation.resolve({ id: 30, state: "running" }); await creation.promise; });
  expect(waitForOperation).not.toHaveBeenCalled();
  expect(getOperation).not.toHaveBeenCalled();
  if (leave === "hide") {
    await rerender(view);
    expect(screen.queryByRole("button", { name: "View task #30" })).toBeNull();
    expect(screen.getByRole("button", { name: "Analyze transaction" })).toBeDisabled();
  }
  expect(startTransactionDebug).toHaveBeenCalledTimes(1);
  expect(prepareEvmWrite).not.toHaveBeenCalled();
});

it("keeps a new analysis when an older restored task fails late", async () => {
  const original = deferred(), restored = deferred();
  startTransactionDebug.mockResolvedValueOnce({ id: 30, state: "running" }).mockResolvedValueOnce({ id: 31, state: "running" });
  waitForOperation.mockReturnValueOnce(original.promise).mockReturnValueOnce(restored.promise).mockResolvedValueOnce(debugOperation(31));
  const view = await mount(); await debugReady(); await click("Analyze transaction");
  const originalSignal = waitForOperation.mock.calls[0][1].signal;
  await rerender(view, false);
  expect(originalSignal.aborted).toBe(true);
  await act(async () => { original.resolve(debugOperation()); await original.promise; });
  getOperation.mockResolvedValueOnce({ id: 30, state: "running" });
  await rerender(view);
  expect(getOperation).toHaveBeenCalledExactlyOnceWith(30);
  expect(waitForOperation).toHaveBeenCalledTimes(2);
  const restoredSignal = waitForOperation.mock.calls[1][1].signal;
  expect(restoredSignal.aborted).toBe(false);
  expect(screen.getByRole("button", { name: "Analyze transaction" })).toBeDisabled();
  await select("Contract ABI", entries[0].relative_path);
  await type("Transaction hash", `0x${"cd".repeat(32)}`);
  await click("Analyze transaction");
  expect(screen.getByRole("button", { name: "View task #31" })).toBeInTheDocument();
  expect(restoredSignal.aborted).toBe(true);
  await act(async () => restored.reject(Object.assign(new Error("Old task failed"), { operation: { id: 30, state: "failed", error: { message: "Old task failed" } } })));
  expect(screen.getByRole("button", { name: "View task #31" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "View task #30" })).toBeNull();
  expect(screen.queryByText("Old task failed")).toBeNull();
  expect(startTransactionDebug).toHaveBeenCalledTimes(2);
  expect(prepareEvmWrite).not.toHaveBeenCalled();
});

it("does not replace a new analysis with the previous draft's late completion", async () => {
  const completion = deferred();
  startTransactionDebug.mockResolvedValueOnce({ id: 30, state: "running" }).mockResolvedValueOnce({ id: 31, state: "running" });
  waitForOperation.mockReturnValueOnce(completion.promise).mockResolvedValueOnce(debugOperation(31));
  await mount(); await debugReady(); await click("Analyze transaction");
  const signal = waitForOperation.mock.calls[0][1].signal;
  await type("Transaction hash", `0x${"cd".repeat(32)}`);
  expect(signal.aborted).toBe(true);
  await click("Analyze transaction");
  await act(async () => completion.resolve(debugOperation(30, { input: { status: "error", raw: "0x", error: { message: "Obsolete completion" } } })));
  await select("Decoded data", "input");
  expect(screen.getByText("read(uint256)", { exact: true })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "View task #31" })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "View task #30" })).toBeNull();
  expect(screen.queryByText("Obsolete completion")).toBeNull();
  expect(startTransactionDebug).toHaveBeenCalledTimes(2);
});

it("imports a transaction into a local network draft and waits for ABI selection and explicit analysis", async () => {
  const request = { token: "tx-1", payload: { kind: "transaction-debug", hash: HASH, address: ADDRESS, endpoint: "https://bsc.example/__bk_session_credential__", expectedNetwork: "0x38" } };
  startTransactionDebug.mockResolvedValueOnce({ id: 30, state: "running" }); waitForOperation.mockResolvedValueOnce(debugOperation());
  const view = render(<ToolNavigationContext.Provider value={{ request }}><ContractInteractPanel presets={PRESETS} /></ToolNavigationContext.Provider>);
  expect(screen.getByLabelText("Contract mode")).toHaveValue("debug");
  expect(screen.getByLabelText("Transaction hash")).toHaveValue(HASH);
  expect(screen.getByLabelText("Contract Address")).toHaveValue(ADDRESS);
  expect(screen.getByRole("button", { name: "Analyze transaction" })).toBeDisabled();
  expect(startTransactionDebug).not.toHaveBeenCalled(); expect(readDirectoryAbi).not.toHaveBeenCalled();
  await scan(); await select("Contract ABI", entries[0].relative_path); await click("Analyze transaction");
  expect(startTransactionDebug).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ endpoint: "https://bsc.example/{credential}", expectedNetwork: "56", hash: HASH, focusAddress: ADDRESS, trace: false }));
  expect(settings.onChangeChain).not.toHaveBeenCalled(); expect(settings.onChangeRpc).not.toHaveBeenCalled();
  expect(prepareEvmWrite).not.toHaveBeenCalled();
  await type("Transaction hash", `0x${"cd".repeat(32)}`);
  view.rerender(<ToolNavigationContext.Provider value={{ request: { ...request } }}><ContractInteractPanel presets={PRESETS} /></ToolNavigationContext.Provider>);
  expect(screen.getByLabelText("Transaction hash")).toHaveValue(`0x${"cd".repeat(32)}`);
});

it("discards the old ABI, write confirmation, and debug result on each new handoff", async () => {
  const request = { token: "tx-2", payload: { kind: "transaction-debug", hash: HASH, address: `0x${"34".repeat(20)}`, endpoint: "http://localhost:9545", expectedNetwork: "9007199254740993" } };
  const view = render(<ToolNavigationContext.Provider value={{ request: null }}><ContractInteractPanel presets={PRESETS} /></ToolNavigationContext.Provider>);
  await adopt(); await prepareCurrent();
  view.rerender(<ToolNavigationContext.Provider value={{ request }}><ContractInteractPanel presets={PRESETS} /></ToolNavigationContext.Provider>);
  expect(screen.queryByText("Write #20")).toBeNull();
  expect(screen.getByLabelText("Contract Address")).toHaveValue(request.payload.address);
  expect(screen.getByLabelText("Contract ABI")).toHaveValue("");
  expect(screen.getByRole("button", { name: "Analyze transaction" })).toBeDisabled();
  await select("Contract ABI", entries[0].relative_path);
  startTransactionDebug.mockResolvedValueOnce({ id: 30, state: "running" }); waitForOperation.mockResolvedValueOnce(debugOperation());
  await click("Analyze transaction");
  expect(startTransactionDebug).toHaveBeenCalledWith(expect.objectContaining({ expectedNetwork: "9007199254740993", focusAddress: request.payload.address }));
  view.rerender(<ToolNavigationContext.Provider value={{ request: { ...request, token: "tx-3" } }}><ContractInteractPanel presets={PRESETS} /></ToolNavigationContext.Provider>);
  expect(screen.queryByRole("button", { name: "View task #30" })).toBeNull();
  expect(screen.getByLabelText("Contract ABI")).toHaveValue("");
  expect(screen.getByRole("button", { name: "Analyze transaction" })).toBeDisabled();
});

it("does not apply a handoff until visible and rejects a creation transaction without a recipient", async () => {
  const request = { token: "invalid", payload: { kind: "transaction-debug", hash: HASH, address: "", endpoint: "http://localhost:8545", expectedNetwork: "1" } };
  const view = render(<ToolNavigationContext.Provider value={{ request }}><ContractInteractPanel presets={PRESETS} active={false} /></ToolNavigationContext.Provider>);
  expect(screen.getByLabelText("Contract mode")).toHaveValue("call");
  await act(async () => view.rerender(<ToolNavigationContext.Provider value={{ request }}><ContractInteractPanel presets={PRESETS} /></ToolNavigationContext.Provider>));
  expect(screen.getByRole("alert")).toHaveTextContent("invalid network, RPC, recipient, or hash");
  expect(screen.getByLabelText("Transaction hash")).toHaveValue("");
  expect(screen.getByRole("button", { name: "Analyze transaction" })).toBeDisabled();
  expect(startTransactionDebug).not.toHaveBeenCalled(); expect(settings.onChangeChain).not.toHaveBeenCalled();
});

it("rejects an ABI read started before the handoff until the user explicitly selects again", async () => {
  const pendingAbi = deferred(); readDirectoryAbi.mockReturnValueOnce(pendingAbi.promise);
  const view = render(<ToolNavigationContext.Provider value={{ request: null }}><ContractInteractPanel presets={PRESETS} /></ToolNavigationContext.Provider>);
  await scan(); await select("Contract ABI", entries[0].relative_path);
  const request = { token: "new-recipient", payload: { kind: "transaction-debug", hash: HASH, address: ADDRESS, endpoint: "http://localhost:8545", expectedNetwork: "1" } };
  view.rerender(<ToolNavigationContext.Provider value={{ request }}><ContractInteractPanel presets={PRESETS} /></ToolNavigationContext.Provider>);
  await act(async () => pendingAbi.resolve(document()));
  expect(screen.getByLabelText("Contract ABI")).toHaveValue("");
  expect(screen.getByRole("button", { name: "Analyze transaction" })).toBeDisabled();
  await select("Contract ABI", entries[0].relative_path);
  await waitFor(() => expect(screen.getByRole("button", { name: "Analyze transaction" })).not.toBeDisabled());
  expect(startTransactionDebug).not.toHaveBeenCalled();
});


it("keeps state overrides in simulation only and sends unsupported-node errors without fallback", async () => {
  const overrides = [{ address: ADDRESS, balance: "9007199254740993", state_diff: [{ slot: "1", value: "2" }] }];
  const rpcParams = [{ to: ADDRESS, data: "0x33333333" }, "latest", { [ADDRESS]: { balance: "0x20000000000001" } }];
  prepareContractSimulation.mockResolvedValueOnce({ method: "eth_call", params: rpcParams, data: "0x33333333", output_signature: "write(uint256)" });
  waitForOperation.mockRejectedValueOnce(Object.assign(new Error("overrides unsupported"), { operation: { id: 30, state: "failed", error: { message: "overrides unsupported" } } }));
  await mount(); await adopt(); await type("Contract Address", ADDRESS); await select("Function", "write(uint256)"); await type("value", "123");
  await select("Override input mode", "json");
  await type("Override JSON array", JSON.stringify(overrides)); await click("Dry-run (eth_call)");
  await screen.findByText("overrides unsupported");
  expect(prepareContractSimulation).toHaveBeenCalledWith(expect.objectContaining({ stateOverrides: overrides }));
  expect(startRpcInspection).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ params: rpcParams }));
  await click("Prepare write plan"); await screen.findByText("Write #20");
  expect(prepareEvmWrite.mock.calls[0][0]).not.toHaveProperty("stateOverrides");
  expect(prepareEvmWrite.mock.calls[0][0].intent).toEqual({ kind: "contract_call", to: ADDRESS, abi: ABI_V1, function: "write(uint256)", args: ["123"] });
});

it("traces an unsent call using the directory snapshot without preparing a write", async () => {
  const diagnostic = { source: "debug_traceCall", frame_count: 0, root: null, error: { message: "trace disabled" }, raw: null };
  startCallDebug.mockResolvedValueOnce({ id: 40, state: "running" });
  waitForOperation.mockResolvedValueOnce({ id: 40, state: "succeeded", result: { kind: "call_debug", call_debug: { params: [{ data: "0x33333333" }], call_trace: diagnostic } } });
  await mount(); await adopt(); await type("Contract Address", ADDRESS); await select("Function", "write(uint256)"); await type("value", "123");
  await click("Call tree (debug_traceCall)"); await screen.findByText("trace disabled");
  expect(startCallDebug).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ abiSelection: { scanId: DIRECTORY.scan_id, relativePath: entries[0].relative_path, expectedFileDigest: entries[0].file_digest }, address: ADDRESS, functionName: "write(uint256)", stateOverrides: [] }));
  expect(prepareEvmWrite).not.toHaveBeenCalled(); expect(startRpcInspection).not.toHaveBeenCalled();
});

it("reports the ABI binding capacity without claiming or executing an additional candidate binding", async () => {
  const candidateAddress = `0x${"99".repeat(20)}`;
  const candidate = { signature: "write(uint256)", source: document().source,
    selection: { scan_id: DIRECTORY.scan_id, relative_path: entries[0].relative_path, expected_file_digest: entries[0].file_digest } };
  const frame = { path: "0", call_type: "CALL", from: ADDRESS, code_address: candidateAddress, context_address: candidateAddress,
    input: { status: "error", raw: "0x33333333" }, output: { status: "error", raw: "0x" }, calls: [], candidates: [candidate], candidate_count: 1 };
  startCallDebug.mockResolvedValueOnce({ id: 40, state: "running" });
  waitForOperation.mockResolvedValueOnce({ id: 40, state: "succeeded", result: { kind: "call_debug", call_debug: {
    params: [{ data: "0x33333333" }], call_trace: { source: "debug_traceCall", frame_count: 1, root: frame, raw: null },
  } } });
  await mount(); await adopt(); await type("Contract Address", ADDRESS); await select("Function", "write(uint256)");
  await act(async () => fireEvent.click(screen.getByText("Call tree ABI address bindings")));
  for (let index = 1; index <= 16; index++) {
    await click("Add ABI binding");
    await type(`ABI binding address ${index}`, `0x${index.toString(16).padStart(40, "0")}`);
    await select(`ABI binding file ${index}`, entries[0].relative_path);
  }
  await click("Call tree (debug_traceCall)");
  await click("Bind this ABI to the code address");
  expect(screen.getByText("The 16-address ABI binding limit is reached. Remove a binding first.")).toBeInTheDocument();
  expect(screen.queryByText("The candidate ABI is now bound in the draft. Click Analyze transaction / Call tree to rerun.")).toBeNull();
  expect(screen.getByRole("button", { name: "Add ABI binding" })).toBeDisabled();
  expect(screen.getAllByLabelText(/ABI binding address /)).toHaveLength(16);
  expect(startCallDebug).toHaveBeenCalledTimes(1);
});

it("verifies deployment chain and snapshot before filling a draft, with ambiguous ABI candidates left unselected", async () => {
  const deployment = { relative_path: "broadcast/Deploy.s.sol/1/run-latest.json", file_digest: "deploy-file", contract_name: "Token", address: ADDRESS, chain_id: "0x1", abi_paths: entries.map(entry => entry.relative_path) };
  scanAbiDirectory.mockResolvedValueOnce({ ...DIRECTORY, deployments: [deployment] }); readDirectoryDeployment.mockResolvedValueOnce(deployment);
  await mount(); await scan(); await select("Directory deployments", "0");
  expect(readDirectoryDeployment).toHaveBeenCalledExactlyOnceWith({ scanId: DIRECTORY.scan_id, relativePath: deployment.relative_path, expectedFileDigest: "deploy-file", address: ADDRESS, expectedNetwork: 1 });
  expect(screen.getByLabelText("Contract Address")).toHaveValue(ADDRESS);
  expect(readDirectoryAbi).not.toHaveBeenCalled(); expect(prepareEvmWrite).not.toHaveBeenCalled();
});


it("accepts a command-palette hash without starting a read or inheriting a recipient ABI", async () => {
  const request = { token: "palette-hash", payload: { kind: "transaction-debug", hash: HASH } };
  await act(async () => render(<ToolNavigationContext.Provider value={{ request }}><ContractInteractPanel presets={PRESETS} /></ToolNavigationContext.Provider>));
  expect(screen.getByLabelText("Contract mode")).toHaveValue("debug");
  expect(screen.getByLabelText("Transaction hash")).toHaveValue(HASH);
  expect(screen.getByLabelText("Contract Address")).toHaveValue("");
  expect(screen.queryByRole("alert")).toBeNull();
  expect(startTransactionDebug).not.toHaveBeenCalled();
  expect(screen.getByRole("button", { name: "Analyze transaction" })).toBeDisabled();
});


it("chooses native directory and file sources without typing paths", async () => {
  chooseAbiDirectory.mockResolvedValue(DIRECTORY.root); chooseAbiFile.mockResolvedValue("/work/Token.json");
  await mount(); await select("ABI source", "directory"); await click("Choose folder");
  expect(scanAbiDirectory).toHaveBeenCalledExactlyOnceWith({ root: DIRECTORY.root });
  expect(screen.getByLabelText("ABI directory")).toHaveValue(DIRECTORY.root);
  await alternatives(); await select("ABI source", "file"); await click("Choose file");
  expect(readAbiFile).toHaveBeenCalledExactlyOnceWith("/work/Token.json");
  expect(screen.getByLabelText("ABI / artifact file path")).toHaveValue("/work/Token.json");
});

it("traces a preset ABI without selecting a directory", async () => {
  startCallDebug.mockResolvedValue({ id: 40, state: "running" });
  waitForOperation.mockResolvedValue({ id: 40, state: "succeeded", result: { kind: "call_debug", call_debug: { params: [{ data: "0x33333333" }], call_trace: { source: "debug_traceCall", root: null, error: { message: "Trace evidence" } } } } });
  await mount(); await alternatives(); await select("Contract Type", "known");
  await waitFor(() => expect(screen.getByLabelText("Function")).not.toBeDisabled());
  await type("Contract Address", ADDRESS); await select("Function", "write(uint256)"); await type("value", "123");
  await click("Call tree (debug_traceCall)");
  expect(startCallDebug).toHaveBeenCalledWith(expect.objectContaining({ abi: ABI_V1, abiSelection: undefined, address: ADDRESS }));
  expect(scanAbiDirectory).not.toHaveBeenCalled(); expect(prepareEvmWrite).not.toHaveBeenCalled();
});

it("restores saved contract address and ABI and saves the current draft", async () => {
  listContractTargets.mockResolvedValue([{ id: "bookmark-1", address: ADDRESS, name: "Token", abi: document() }]);
  saveContractTarget.mockResolvedValue({ id: "bookmark-1" });
  await mount(); await select("Saved contracts", "bookmark-1");
  expect(screen.getByLabelText("Contract Address")).toHaveValue(ADDRESS);
  await waitFor(() => expect(screen.getByLabelText("Function")).not.toBeDisabled());
  expect(readDirectoryAbi).not.toHaveBeenCalled();
  await click("Save"); await type("Saved contract name", "Treasury token"); await click("Save contract");
  expect(saveContractTarget).toHaveBeenCalledExactlyOnceWith({ chainId: 1, endpoint: "http://localhost:8545", address: ADDRESS, name: "Treasury token", abi: ABI_V1 });
});

it("does not scan a directory chosen after hiding the panel", async () => {
  const picker = deferred(); chooseAbiDirectory.mockReturnValueOnce(picker.promise);
  const view = await mount(); await select("ABI source", "directory"); await click("Choose folder");
  await rerender(view, false); await act(async () => picker.resolve(DIRECTORY.root));
  expect(scanAbiDirectory).not.toHaveBeenCalled();
});

it("keeps a saved contract refresh when the initial list returns late", async () => {
  const initial = deferred(); listContractTargets.mockReturnValueOnce(initial.promise).mockResolvedValue([{ id: "new", address: ADDRESS, name: "Saved now", abi: document() }]);
  saveContractTarget.mockResolvedValue({ id: "new" });
  await mount(); await type("ABI", ABI_V1); await type("Contract Address", ADDRESS);
  await click("Save"); await type("Saved contract name", "Saved now"); await click("Save contract");
  await act(async () => initial.resolve([]));
  expect(screen.getByRole("option", { name: `Saved now · ${ADDRESS}` })).toBeInTheDocument();
});
