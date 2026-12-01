// @vitest-environment node
import { beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { assertNativeProtocol } from "./client.js";
import fixture from "../../fixtures/ipc/abi-directory.json";
import { readAbiFile, readDirectoryAbi, scanAbiDirectory, startAbiWatch, stopAbiWatch, planStorageLayout, resolveContract, matchRuntimeBytecode, decodeStorageLayoutWord } from "./abiDirectory.js";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("./client.js", () => ({ assertNativeProtocol: vi.fn() }));

beforeEach(() => {
  vi.clearAllMocks();
  assertNativeProtocol.mockResolvedValue({ capabilities: ["local-abi-directory"] });
});

it("reads the explicitly selected file from the same version-pinned directory scan", async () => {
  invoke.mockResolvedValueOnce(fixture.scan_response).mockResolvedValueOnce(fixture.document_response);
  const scan = await scanAbiDirectory({ root: fixture.scan_request.root });
  expect(scan).toEqual(fixture.scan_response);
  expect(invoke).toHaveBeenNthCalledWith(1, "scan_abi_directory", { request: fixture.scan_request });
  const entry = scan.entries[0];
  expect(await readDirectoryAbi({ scanId: scan.scan_id, relativePath: entry.relative_path, expectedFileDigest: entry.file_digest })).toEqual(fixture.document_response);
  expect(invoke).toHaveBeenNthCalledWith(2, "read_directory_abi", { request: fixture.read_request });
});

it("keeps single-file reads explicit and does not create a project or target", async () => {
  invoke.mockResolvedValue(fixture.document_response);
  expect(await readAbiFile("/work/Token.json")).toEqual(fixture.document_response);
  expect(invoke).toHaveBeenCalledExactlyOnceWith("read_abi_file", { request: { path: "/work/Token.json" } });
});

it("does not access the filesystem when the Native capability is unavailable", async () => {
  assertNativeProtocol.mockResolvedValue({ capabilities: ["local-contract-library"] });
  await expect(scanAbiDirectory({ root: "/work/contracts" })).rejects.toMatchObject({ code: "unsupported" });
  expect(invoke).not.toHaveBeenCalled();
});

it("preserves stale-file diagnostics without retrying or selecting a different file", async () => {
  invoke.mockRejectedValue({ code: "invalid_request", message: "The file changed; scan the directory again", detail: { kind: "stale" }, sources: [] });
  await expect(readDirectoryAbi({ scanId: fixture.scan_response.scan_id, relativePath: fixture.read_request.relative_path, expectedFileDigest: fixture.read_request.expected_file_digest })).rejects.toMatchObject({ code: "invalid_request", detail: { kind: "stale" } });
  expect(invoke).toHaveBeenCalledTimes(1);
});

it("uses explicit watch ids and passes bounded evidence unchanged", async () => {
  await startAbiWatch("scan"); expect(invoke).toHaveBeenLastCalledWith("start_abi_watch", { request: { scan_id: "scan" } });
  await stopAbiWatch("watch"); expect(invoke).toHaveBeenLastCalledWith("stop_abi_watch", { request: { watch_id: "watch" } });
  const request = { selection: { scan_id: "scan", relative_path: "Token.json", expected_file_digest: "digest" }, path: [{ kind: "field", value: "balances" }, { kind: "key", value: "9007199254740993" }], words: [] };
  await planStorageLayout(request); expect(invoke).toHaveBeenLastCalledWith("plan_storage_layout", { request });
  await resolveContract({ target_address: "address", observations: [], block: "0x1" }); expect(invoke).toHaveBeenLastCalledWith("resolve_contract", { request: { target_address: "address", observations: [], block: "0x1" } });
  await matchRuntimeBytecode({ code: "0x", candidates: [] }); expect(invoke).toHaveBeenLastCalledWith("match_runtime_bytecode", { request: { code: "0x", candidates: [] } });
  await decodeStorageLayoutWord({ label: "uint128", encoding: "inplace", number_of_bytes: "16", offset: 16, word: "word" }); expect(invoke).toHaveBeenLastCalledWith("decode_storage_layout_word", { request: { label: "uint128", encoding: "inplace", number_of_bytes: "16", offset: 16, word: "word" } });
});
