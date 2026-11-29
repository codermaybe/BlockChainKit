import { invoke } from "@tauri-apps/api/core";
import { assertNativeProtocol } from "./client.js";

// Native owns the bounded scan snapshot, file access and ABI validation.
// The view supplies a file choice and the digest from that exact snapshot.
async function directoryInvoke(command, request) {
  const protocol = await assertNativeProtocol();
  if (!protocol.capabilities?.includes("local-abi-directory")) {
    const error = new Error("This application version does not support ABI directory scanning.");
    error.code = "unsupported";
    throw error;
  }
  try { return await invoke(command, { request }); }
  catch (cause) {
    const error = new Error(cause?.message || "ABI directory request failed.");
    error.code = cause?.code;
    error.detail = cause?.detail;
    error.sources = cause?.sources;
    throw error;
  }
}

export function scanAbiDirectory({ root }) {
  return directoryInvoke("scan_abi_directory", { root });
}

export function readDirectoryAbi({ scanId, relativePath, expectedFileDigest }) {
  return directoryInvoke("read_directory_abi", {
    scan_id: scanId,
    relative_path: relativePath,
    expected_file_digest: expectedFileDigest,
  });
}

export function readAbiFile(path) {
  return directoryInvoke("read_abi_file", { path });
}

export function readDirectoryDeployment({ scanId, relativePath, expectedFileDigest, address, expectedNetwork }) {
  return directoryInvoke("read_directory_deployment", {
    scan_id: scanId, relative_path: relativePath, expected_file_digest: expectedFileDigest,
    address, expected_network: `0x${BigInt(expectedNetwork).toString(16)}`,
  });
}
