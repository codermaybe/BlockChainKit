import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import StorageLayoutPanel, { parseLayoutPath } from "./StorageLayoutPanel.jsx";
import { planStorageLayout } from "../../native/abiDirectory.js";
import { durableDebugRead } from "../../native/debugTools.js";
vi.mock("../../native/abiDirectory.js", () => ({ planStorageLayout: vi.fn() }));
vi.mock("../../native/debugTools.js", () => ({ durableDebugRead: vi.fn() }));
vi.mock("../../state/TaskCenterContext.jsx", () => ({ OperationLink: ({ id }) => <span>Operation #{id}</span> }));
vi.mock("../kit/workspace.jsx", () => ({ Field: ({ children }) => <>{children}</>, Hint: ({ children }) => <p>{children}</p>, Mono: ({ children }) => <span>{children}</span> }));
vi.mock("antd", () => ({ Input: { TextArea: ({ value, onChange, "aria-label": label }) => <textarea aria-label={label} value={value} onChange={onChange} /> }, Button: ({ children, disabled, onClick }) => <button disabled={disabled} onClick={onClick}>{children}</button>, Alert: ({ title }) => <p role="alert">{title}</p> }));
const chain = { rpc: "http://localhost:8545", chainId: "1" }; const address = `0x${"11".repeat(20)}`;
const slot = `0x${"00".repeat(32)}`; const child = `0x${"00".repeat(31)}01`; const word = `0x${"00".repeat(31)}02`;
const selection = { scanId: "scan", relativePath: "Token.json", expectedFileDigest: "digest" };
const leaf = { slot: child, offset: 0, number_of_bytes: "16", type_id: "u", label: "uint128", encoding: "inplace", value: null, reads: [{ slot: child, purpose: "value" }], warnings: [] };
beforeEach(() => vi.resetAllMocks());
it("keeps mapping keys and indices as exact strings and rejects ambiguous shorthand", () => {
  expect(parseLayoutPath("field:balances\nkey:9007199254740993\nindex:2")).toEqual([{ kind: "field", value: "balances" }, { kind: "key", value: "9007199254740993" }, { kind: "index", value: "2" }]);
  expect(() => parseLayoutPath("balances[alice]")).toThrow("one field:name");
});
it("replans dynamic storage from real words at one concrete block via durable reads", async () => {
  planStorageLayout.mockResolvedValueOnce({ ...leaf, slot, reads: [{ slot, purpose: "array_length" }] }).mockResolvedValueOnce(leaf).mockResolvedValueOnce({ ...leaf, value: "2", reads: [] });
  durableDebugRead.mockResolvedValueOnce({ value: { number: "0x123", hash: "hash" }, operation: { id: 1 } }).mockResolvedValueOnce({ value: word, operation: { id: 2 } }).mockResolvedValueOnce({ value: word, operation: { id: 3 } });
  render(<StorageLayoutPanel chain={chain} address={address} selection={selection} />);
  await act(async () => fireEvent.click(screen.getByText("Read / decode via RPC")));
  expect(durableDebugRead).toHaveBeenNthCalledWith(2, chain, "eth_getStorageAt", [address, slot, "0x123"], expect.anything());
  expect(durableDebugRead).toHaveBeenNthCalledWith(3, chain, "eth_getStorageAt", [address, child, "0x123"], expect.anything());
  expect(planStorageLayout.mock.calls[2][0].words).toEqual([{ slot, value: word }, { slot: child, value: word }]);
  expect(screen.getByText(/"read_block": "0x123"/)).toBeVisible();
});
it("creates only an explicit typed watch and never executes a write or implicit RPC", async () => {
  planStorageLayout.mockResolvedValue(leaf); const watch = vi.fn();
  render(<StorageLayoutPanel chain={chain} address={address} selection={selection} onWatch={watch} />);
  await act(async () => fireEvent.click(screen.getByText("Calculate typed slot")));
  expect(durableDebugRead).not.toHaveBeenCalled(); expect(watch).not.toHaveBeenCalled();
  fireEvent.click(screen.getByText("Watch typed variable in state diff"));
  expect(watch).toHaveBeenCalledWith(expect.objectContaining({ address, slot: child, plan: leaf }));
});
