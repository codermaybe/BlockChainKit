import { act, fireEvent, render, screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import ContractDebugResult from "./ContractDebugResult.jsx";

vi.mock("../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "en" }) }));
vi.mock("antd", () => ({
  Checkbox: ({ children, checked, onChange }) => <label><input type="checkbox" checked={checked} onChange={onChange} />{children}</label>,
  Alert: ({ title }) => <div role="alert">{title}</div>,
  Button: ({ children, onClick, disabled, loading }) => <button onClick={onClick} disabled={disabled || loading}>{children}</button>,
  Segmented: ({ options, value, onChange, "aria-label": label }) => <select aria-label={label} value={value} onChange={(event) => onChange(event.target.value)}>{options.map((item) => <option key={item.value} value={item.value}>{item.label}</option>)}</select>,
  Pagination: ({ current, total, pageSize, onChange }) => <nav><button disabled={current <= 1} onClick={() => onChange(current - 1)}>Previous page</button><span>Page {current}</span><button disabled={current * pageSize >= total} onClick={() => onChange(current + 1)}>Next page</button></nav>,
}));
const ADDRESS = `0x${"12".repeat(20)}`;
const OTHER_ADDRESS = `0x${"34".repeat(20)}`;
const HASH = `0x${"ab".repeat(32)}`;
function decoded(signature = "read(uint256)", parameters = []) { return { status: "decoded", raw: "0x12345678", decoded: { selector: "0x12345678", signature, parameters } }; }
function result(overrides = {}) {
  return { inspection: { hash: HASH, state: "mined", transaction: { to: ADDRESS }, receipt: { execution_success: false } },
    focus_address: ADDRESS, abi_digest: "abi-digest", abi_source: { root: "/contracts/out", relative_path: "Token.sol/Token.json", contract_name: "Token" },
    input: decoded(), events: [], error: { status: "not_requested", source: "unavailable" }, ...overrides };
}
function operation(data = result(), id = 10) { return { id, state: "succeeded", result: { transaction_debug: data } }; }
async function mount(data = result(), props = {}) {
  let view;
  await act(async () => { view = render(<ContractDebugResult operation={operation(data)} {...props} />); });
  return view;
}
async function tab(value) { await act(async () => fireEvent.change(screen.getByLabelText("Decoded data"), { target: { value } })); }
async function click(name) { await act(async () => fireEvent.click(screen.getByRole("button", { name }))); }

it("opens failed transactions on Error and only requests tracing after an explicit click", async () => {
  const trace = vi.fn(); await mount(result(), { onRequestTrace: trace });
  expect(screen.getByLabelText("Decoded data")).toHaveValue("error");
  expect(screen.getByText("Transaction failed; revert data has not been obtained.")).toBeInTheDocument();
  expect(screen.getByText("/contracts/out/Token.sol/Token.json")).toBeInTheDocument();
  expect(trace).not.toHaveBeenCalled();
  await click("Get revert data"); expect(trace).toHaveBeenCalledTimes(1);
  await tab("input"); expect(screen.getByText("read(uint256)", { exact: true })).toBeInTheDocument();
});

it.each([true, null, undefined])("does not expose tracing without an explicit failed receipt (%s)", async (execution) => {
  await mount(result({ inspection: { hash: HASH, state: execution === true ? "mined" : "pending", transaction: { to: ADDRESS }, receipt: execution === true ? { execution_success: execution } : null } }), { onRequestTrace: vi.fn() });
  await tab("error");
  expect(screen.queryByRole("button", { name: "Get revert data" })).toBeNull();
  expect(screen.queryByText("Execution failed", { exact: true })).toBeNull();
});

it("remains read-only in the task center and when inactive", async () => {
  const view = await mount(); expect(screen.queryByRole("button", { name: "Get revert data" })).toBeNull();
  await act(async () => view.rerender(<ContractDebugResult operation={operation()} onRequestTrace={vi.fn()} active={false} />));
  expect(screen.getByRole("button", { name: "Get revert data" })).toBeDisabled();
});

it("preserves input and event results when revert tracing is unavailable", async () => {
  await mount(result({ error: { status: "unavailable", source: "unavailable", error: { kind: "unsupported", message: "Node does not support transaction tracing" } }, events: [
    { address: ADDRESS, log_index: "0", topics: [], data: "0x", raw: { data: "0x" }, decode: decoded("Transfer(address,uint256)") },
  ] }));
  expect(screen.getByText("Node does not support transaction tracing")).toBeInTheDocument();
  await tab("input"); expect(screen.getByText("read(uint256)", { exact: true })).toBeInTheDocument();
  await tab("events"); expect(screen.getByText("Transfer(address,uint256)", { exact: true })).toBeInTheDocument();
});

it("isolates malformed and other-emitter logs while retaining decoded logs and hash-only parameters", async () => {
  await mount(result({ events: [
    { address: null, log_index: null, topics: [], data: null, raw: { unexpected: "original-malformed-log" }, decode: { status: "error", raw: "", error: { kind: "invalid_log", message: "Malformed receipt log" } } },
    { address: OTHER_ADDRESS, log_index: "1", topics: ["0xabc"], data: "0x01", raw: { address: OTHER_ADDRESS }, decode: { status: "error", raw: "0x01", error: { kind: "address_mismatch", message: "ABI address differs" } } },
    { address: ADDRESS, log_index: "2", topics: ["0xdef"], data: "0x02", raw: {}, decode: decoded("Tagged(string)", [{ name: "tag", type: "string", value: "0xhash-only", indexed: true, hashed: true }]) },
  ] }));
  await tab("events");
  expect(screen.getByText("Malformed receipt log")).toBeInTheDocument();
  expect(screen.getByText("Log #Unparseable")).toBeInTheDocument();
  expect(screen.getByText("Emitted by another contract; not decoded with the selected ABI.")).toBeInTheDocument();
  expect(screen.getByText("Tagged(string)", { exact: true })).toBeInTheDocument();
  expect(screen.getByText("Hash only; original value cannot be recovered")).toBeInTheDocument();
  expect(screen.getByText("0xhash-only")).toBeInTheDocument();
  expect(screen.queryByText(/original-malformed-log/)).toBeNull();
  const raw = screen.getAllByText("Raw data")[0].closest("details");
  await act(async () => { raw.open = true; fireEvent(raw, new Event("toggle", { bubbles: true })); });
  expect(screen.getByText(/original-malformed-log/)).toBeInTheDocument();
});

it("paginates event rendering and materializes diagnostic evidence only after expansion", async () => {
  const original = result({ events: Array.from({ length: 21 }, (_, index) => ({ address: ADDRESS, log_index: String(index), topics: [], data: "0x", raw: {}, decode: decoded(`Event${index}()`) })) });
  const serialize = vi.fn(() => ({ evidence: "large-evidence-marker" }));
  Object.defineProperty(original, "toJSON", { value: serialize });
  const view = await mount(original); await tab("events");
  expect(screen.getByText("Event0()", { exact: true })).toBeInTheDocument();
  expect(screen.getByText("Event9()", { exact: true })).toBeInTheDocument();
  expect(screen.queryByText("Event10()", { exact: true })).toBeNull();
  expect(serialize).not.toHaveBeenCalled();
  await click("Next page");
  expect(screen.queryByText("Event0()", { exact: true })).toBeNull();
  expect(screen.getByText("Event10()", { exact: true })).toBeInTheDocument();
  const evidence = screen.getByText("Raw diagnostic evidence").closest("details");
  await act(async () => { evidence.open = true; fireEvent(evidence, new Event("toggle", { bubbles: true })); });
  expect(serialize).toHaveBeenCalled();
  expect(screen.getByText(/large-evidence-marker/)).toBeInTheDocument();
  serialize.mockClear();
  await act(async () => view.rerender(<ContractDebugResult operation={operation(original)} active={false} />));
  expect(serialize).not.toHaveBeenCalled();
  expect(screen.queryByText(/large-evidence-marker/)).toBeNull();
});

it("distinguishes pending and missing transactions from operation failures", async () => {
  const view = await mount(result({ inspection: { hash: HASH, state: "not_found", transaction: null, receipt: null } }));
  expect(screen.getByText("The current node did not return this transaction.")).toBeInTheDocument();
  expect(screen.queryByRole("alert")).toBeNull();
  await act(async () => view.rerender(<ContractDebugResult operation={{ id: 10, state: "running" }} />));
  expect(screen.getByText("Reading and decoding the transaction")).toBeInTheDocument();
  await act(async () => view.rerender(<ContractDebugResult operation={{ id: 10, state: "failed", error: { message: "RPC refused" } }} />));
  expect(screen.getByRole("alert")).toHaveTextContent("RPC refused");
});


it("shows successful transaction trees, distinguishes delegate context, and filters failed paths lazily", async () => {
  const frame = (path, signature, options = {}) => ({ path, call_type: "CALL", from: ADDRESS, code_address: ADDRESS, context_address: ADDRESS, value: "9007199254740993", gas: "100000", gas_used: "21000", error: null, failed_path: false, abi_binding_address: ADDRESS, input: decoded(signature), output: decoded(signature), calls: [], ...options });
  const delegated = frame("0.0", "delegate()", { call_type: "DELEGATECALL", code_address: OTHER_ADDRESS, error: "execution reverted", failed_path: true });
  const success = frame("0.1", "otherSuccess()");
  const raw = { marker: "retained-call-tree", calls: ["full-raw-tree"] };
  const trace = vi.fn();
  await mount(result({ inspection: { hash: HASH, state: "mined", transaction: { to: ADDRESS }, receipt: { execution_success: true } }, call_trace: { source: "debug_traceTransaction", frame_count: 3, root: frame("0", "root()", { calls: [delegated, success], failed_path: true }), raw } }), { onRequestTrace: trace });
  await click("Get call tree"); expect(trace).toHaveBeenCalledTimes(1);
  await tab("trace");
  expect(screen.getByRole("button", { name: /otherSuccess/ })).toHaveAttribute("aria-expanded", "false");
  expect(screen.queryByText("retained-call-tree")).toBeNull();
  await act(async () => fireEvent.click(screen.getByLabelText("Failed paths only")));
  expect(screen.queryByRole("button", { name: /otherSuccess/ })).toBeNull();
  await click(/DELEGATECALL.*delegate/);
  expect(screen.getByText(OTHER_ADDRESS, { exact: true })).toBeInTheDocument();
  expect(screen.getAllByText("Execution context")).toHaveLength(2);
  const details = screen.getByText("Raw call tree").closest("details");
  await act(async () => { details.open = true; fireEvent(details, new Event("toggle", { bubbles: true })); });
  expect(screen.getByText(/retained-call-tree/)).toBeInTheDocument();
});


it("offers every selector collision candidate with provenance and binds only after an explicit click", async () => {
  const candidates = ["burn(uint256)", "collate_propagate_storage(bytes16)"].map((signature, index) => ({ signature, selector: "0x42966c68", source: { root: "/project", relative_path: `Candidate${index}.json` }, selection: { scan_id: "scan", relative_path: `Candidate${index}.json`, expected_file_digest: `digest-${index}` } }));
  const bind = vi.fn();
  const root = { path: "0", call_type: "CALL", from: ADDRESS, code_address: OTHER_ADDRESS, context_address: OTHER_ADDRESS, input: { status: "error", raw: "0x42966c68", error: { kind: "unbound_address", message: "Unbound" } }, output: { status: "error", raw: "0x", error: { message: "Unbound" } }, calls: [], candidates, candidate_count: 2 };
  await mount(result({ call_trace: { source: "debug_traceTransaction", frame_count: 1, root, raw: {} } }), { onBindCandidate: bind });
  await tab("trace");
  expect(screen.getByText("/project/Candidate0.json")).toBeInTheDocument();
  expect(screen.getByText("collate_propagate_storage(bytes16)", { exact: true })).toBeInTheDocument();
  expect(bind).not.toHaveBeenCalled();
  await act(async () => fireEvent.click(screen.getAllByRole("button", { name: "Bind this ABI to the code address" })[1]));
  expect(bind).toHaveBeenCalledExactlyOnceWith(OTHER_ADDRESS, candidates[1]);
});

it("pages wide trace branches without hiding failures beyond the current page", async () => {
  const frame = (path, signature, options = {}) => ({ path, call_type: "CALL", from: ADDRESS, code_address: ADDRESS, context_address: ADDRESS, input: decoded(signature), output: decoded(signature), calls: [], failed_path: false, ...options });
  const children = Array.from({ length: 24 }, (_, index) => frame(`0.${index}`, `child${index}()`, { failed_path: index === 23 }));
  const root = frame("0", "root()", { calls: children, failed_path: true });
  await mount(result({ call_trace: { source: "debug_traceTransaction", frame_count: 25, root, raw: { marker: "complete-wide-tree" } } }));
  await tab("trace");
  expect(screen.getByRole("button", { name: /child0\(\)/ })).toBeInTheDocument();
  await click(/child0\(\)/);
  expect(screen.getByRole("button", { name: /child0\(\)/ })).toHaveAttribute("aria-expanded", "true");
  expect(screen.queryByRole("button", { name: /child23\(\)/ })).toBeNull();
  await click("Next page");
  expect(screen.queryByRole("button", { name: /child0\(\)/ })).toBeNull();
  await click("Previous page");
  expect(screen.getByRole("button", { name: /child0\(\)/ })).toHaveAttribute("aria-expanded", "true");
  await click("Next page");
  await click("Next page");
  expect(screen.getByRole("button", { name: /child23\(\)/ })).toBeInTheDocument();
  await act(async () => fireEvent.click(screen.getByLabelText("Failed paths only")));
  expect(screen.getByRole("button", { name: /child23\(\)/ })).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /child20\(\)/ })).toBeNull();
  expect(screen.queryByRole("button", { name: "Next page" })).toBeNull();
  const details = screen.getByText("Raw call tree").closest("details");
  await act(async () => { details.open = true; fireEvent(details, new Event("toggle")); });
  expect(screen.getByText(/complete-wide-tree/)).toBeInTheDocument();
});

it("releases hidden trace facts and expanded evidence without losing branch expansion or raw data", async () => {
  const raw = { toJSON: vi.fn(() => ({ marker: "complete-hidden-tree" })) };
  const child = { path: "0.0", call_type: "CALL", from: ADDRESS, code_address: OTHER_ADDRESS, context_address: ADDRESS, input: decoded("child()"), output: decoded("output()"), calls: [] };
  const root = { ...child, path: "0", input: decoded("root()"), calls: [child] };
  const saved = operation(result({ call_trace: { source: "debug_traceTransaction", frame_count: 2, root, raw } }));
  const view = render(<ContractDebugResult operation={saved} />);
  await tab("trace");
  await click(/CALL.*child\(\)/);
  const details = screen.getByText("Raw call tree").closest("details");
  await act(async () => { details.open = true; fireEvent(details, new Event("toggle")); });
  expect(screen.getByText(/complete-hidden-tree/)).toBeInTheDocument();
  expect(screen.getAllByText("Execution context")).toHaveLength(2);
  const serialized = raw.toJSON.mock.calls.length;
  view.rerender(<ContractDebugResult operation={saved} active={false} />);
  expect(screen.queryByText(/complete-hidden-tree/)).toBeNull();
  expect(screen.queryByText("Execution context")).toBeNull();
  expect(raw.toJSON).toHaveBeenCalledTimes(serialized);
  view.rerender(<ContractDebugResult operation={saved} />);
  expect(screen.getByRole("button", { name: /CALL.*child\(\)/ })).toHaveAttribute("aria-expanded", "true");
  expect(screen.getAllByText("Execution context")).toHaveLength(2);
  expect(screen.getByText(/complete-hidden-tree/)).toBeInTheDocument();
  await click(/CALL.*root\(\)/);
  expect(screen.queryByRole("button", { name: /CALL.*child\(\)/ })).toBeNull();
  await click(/CALL.*root\(\)/);
  expect(screen.getByRole("button", { name: /CALL.*child\(\)/ })).toBeInTheDocument();
});
