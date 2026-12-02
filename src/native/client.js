// The src/native boundary is the only Interaction Layer code that talks to
// Tauri. Features use explicit use-case functions instead of SDKs or transport
// commands directly.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { isNativeRuntimeAvailable, nativeRuntimeRequiredMessage } from "./runtime.js";

const SETTLED_VIEW_STATES = new Set(["succeeded", "failed", "cancelled", "interrupted", "submitted", "indeterminate"]);
let protocolReady;

export async function assertNativeProtocol() {
  if (!isNativeRuntimeAvailable()) {
    const error = new Error(nativeRuntimeRequiredMessage());
    error.code = "native_runtime_unavailable";
    throw error;
  }
  if (!protocolReady) {
    protocolReady = invoke("handshake").then((reply) => {
      if (reply.protocol !== 16 || reply.core !== "blockchainkit-native-core") {
        throw new Error("Native Core protocol mismatch. Restart with matching application files.");
      }
      return reply;
    }).catch((error) => { protocolReady = null; throw error; });
  }
  return protocolReady;
}

async function nativeInvoke(command, args, signal) {
  await assertNativeProtocol();
  if (signal?.aborted) throw new DOMException("View is inactive", "AbortError");
  try { return await invoke(command, args); } catch (cause) {
    const error = new Error(cause?.message || (typeof cause === "string" ? cause : "Native Core request failed"));
    error.code = cause?.code;
    error.detail = cause?.detail;
    error.sources = cause?.sources;
    throw error;
  }
}

export function importConnectionCredential(credential) {
  return nativeInvoke("import_connection_credential", { credential });
}

export function importSessionIdentity(secret) {
  return nativeInvoke("import_session_identity", { secret });
}

export function revokeSessionIdentity(reference) {
  return nativeInvoke("revoke_session_identity", { reference });
}

export async function prepareEvmWrite({ endpoint, identityRef, expectedNetwork, intent, credentialRef = null, requestId = globalThis.crypto.randomUUID() }, { signal } = {}) {
  const wireIntent = intent.kind === "contract_call" ? { ...intent, abi: typeof intent.abi === "string" ? intent.abi : JSON.stringify(intent.abi) } : intent;
  const preparation = await nativeInvoke("prepare_evm_write", { request: { request_id: requestId, endpoint, identity_ref: identityRef, credential_ref: credentialRef, expected_network: `0x${BigInt(expectedNetwork).toString(16)}`, intent: wireIntent } });
  return resolvePreparedWrite(preparation, false, signal);
}

export function executeEvmWrite(operation) {
  return nativeInvoke("execute_evm_write", { request: { operation_id: operation.id, plan_digest: operation.plan_digest, confirmed: true } });
}

export function reconcileEvmWrite(operationId, credentialRef = null) {
  return nativeInvoke("reconcile_evm_write", { operationId, credentialRef });
}

export function startAccountInspection({ endpoint, address, expectedNetwork = null, method = "balance", to, abi, functionName, args = [], credentialRef = null, requestId = globalThis.crypto.randomUUID() }) {
  const methodPayload = method === "chain_id"
    ? { kind: "chain_id" }
    : method === "contract_call"
      ? { kind: "contract_call", to, abi: typeof abi === "string" ? abi : JSON.stringify(abi), function: functionName, args }
      : { kind: method, address };
  return nativeInvoke("start_account_inspection", {
    request: {
      request_id: requestId,
      adapter: { kind: "json_rpc", endpoint, credential_ref: credentialRef },
      method: methodPayload,
      expected_network: expectedNetwork == null || expectedNetwork === "" ? null : `0x${BigInt(expectedNetwork).toString(16)}`,
      source_operation_id: null,
    },
  });
}


export function getOperation(operationId) {
  return nativeInvoke("get_operation", { operationId });
}

export function listOperations({ afterId = null, limit = 100 } = {}) {
  return nativeInvoke("list_operations", { afterId, limit });
}

export function getTracePage(operationId, { afterSeq = null, limit = 50 } = {}) {
  return nativeInvoke("get_trace_page", { operationId, afterSeq, limit });
}

// Offsets and limits are source bytes. Native preserves UTF-8 boundaries or
// explicitly returns hex for binary data; callers use next_offset verbatim.
export async function getArtifactPage(operationId, artifactId, { offset = 0, limit = 16384 } = {}) {
  const reply = await assertNativeProtocol();
  if (!reply.capabilities?.includes("managed-artifact-read")) {
    const error = new Error("Native Core does not support artifact inspection. Restart with matching application files.");
    error.code = "unsupported";
    throw error;
  }
  return nativeInvoke("get_artifact_page", { request: { operation_id: operationId, artifact_id: artifactId, offset, limit } });
}

export function cancelOperation(operationId) {
  return nativeInvoke("cancel_operation", { operationId });
}

export async function prepareEvmWriteBatch({ endpoint, identityRef, expectedNetwork, intents, credentialRef = null, requestId = globalThis.crypto.randomUUID() }, { signal } = {}) {
  const preparation = await nativeInvoke("prepare_evm_write_batch", { request: { request_id: requestId, endpoint, identity_ref: identityRef, credential_ref: credentialRef, expected_network: `0x${BigInt(expectedNetwork).toString(16)}`, intents } });
  return resolvePreparedWrite(preparation, true, signal);
}
export function executeEvmWriteBatch(operation) {
  return nativeInvoke("execute_evm_write_batch", { request: { operation_id: operation.id, plan_digest: operation.plan_digest, confirmed: true } });
}
export function getEvmWriteBatch(operationId) {
  return nativeInvoke("get_evm_write_batch", { operationId });
}
export function reconcileEvmWriteBatch(operationId, credentialRef = null) {
  return nativeInvoke("reconcile_evm_write_batch", { operationId, credentialRef });
}
export function watchEvmWriteBatch({ operationId, ...options }) {
  return watchSnapshot({ ...options, query: () => getEvmWriteBatch(operationId) });
}

export function startEvmReadBatch({ endpoint, expectedNetwork, addresses, asset = { kind: "native" }, concurrency = 8, credentialRef = null, requestId = globalThis.crypto.randomUUID() }) {
  return nativeInvoke("start_evm_read_batch", { request: { request_id: requestId, endpoint, credential_ref: credentialRef, expected_network: `0x${BigInt(expectedNetwork).toString(16)}`, addresses, asset, concurrency } });
}
export function getEvmReadBatch(operationId) {
  return nativeInvoke("get_evm_read_batch", { operationId });
}
export function watchEvmReadBatch({ operationId, ...options }) {
  return watchSnapshot({ ...options, query: () => getEvmReadBatch(operationId) });
}

// Each view owns one bounded page. Events only invalidate its durable query;
// coalesce bursts, but repeat a query if an event arrived during hydration.
// The periodic query repairs event loss without replaying any execution.
export function watchOperationPage({ afterId = null, limit = 50, onSnapshot, onError, intervalMs = 5000 }) {
  return watchSnapshot({ query: () => rebuildOperationSnapshot({ afterId, limit }), onSnapshot, onError, intervalMs });
}

function watchSnapshot({ query, onSnapshot, onError, intervalMs = 5000 }) {
  let closed = false;
  let refreshing = false;
  let dirty = false;
  let timer;
  const stops = [];
  const refresh = async () => {
    if (closed) return;
    dirty = true;
    if (refreshing) return;
    refreshing = true;
    try {
      while (dirty && !closed) {
        dirty = false;
        try {
          const records = await query();
          if (!closed) onSnapshot(records);
        } catch (error) { if (!closed) onError(error); }
      }
    } finally { refreshing = false; }
  };
  void (async () => {
    try {
      await assertNativeProtocol();
      if (closed) return;
      for (const name of ["engine://operation", "engine://resync"]) {
        const stop = await listen(name, () => void refresh());
        if (closed) { stop(); return; }
        stops.push(stop);
      }
    } catch { /* Snapshot queries also support recovery when event IPC is unavailable. */ }
    if (closed) return;
    void refresh();
    timer = setInterval(() => void refresh(), intervalMs);
  })();
  return () => {
    if (closed) return;
    closed = true;
    if (timer) clearInterval(timer);
    stops.forEach((stop) => stop());
  };
}

export function startRpcInspection({ endpoint, method, params = [], expectedNetwork = null, credentialRef = null, requestId = globalThis.crypto.randomUUID() }) {
  return nativeInvoke("start_account_inspection", { request: {
    request_id: requestId,
    adapter: { kind: "json_rpc", endpoint, credential_ref: credentialRef },
    method: { kind: "rpc_read", method, params },
    expected_network: expectedNetwork == null || expectedNetwork === "" ? null : `0x${BigInt(expectedNetwork).toString(16)}`,
    source_operation_id: null,
  } });
}

export function startTransactionInspection({ endpoint, expectedNetwork, hash, credentialRef = null, requestId = globalThis.crypto.randomUUID() }, { signal } = {}) {
  return nativeInvoke("start_account_inspection", { request: {
    request_id: requestId,
    adapter: { kind: "json_rpc", endpoint, credential_ref: credentialRef },
    method: { kind: "transaction_inspection", hash },
    expected_network: expectedNetwork == null || expectedNetwork === "" ? null : `0x${BigInt(expectedNetwork).toString(16)}`,
    source_operation_id: null,
  } }, signal);
}
export function startPendingTransactions({ endpoint, expectedNetwork, pollIntervalMs = 3000, maxDurationMs = 60000, maxHashes = 200, credentialRef = null, requestId = globalThis.crypto.randomUUID() }) {
  return nativeInvoke("start_pending_transactions", { request: { request_id: requestId, endpoint, credential_ref: credentialRef, expected_network: `0x${BigInt(expectedNetwork).toString(16)}`, poll_interval_ms: pollIntervalMs, max_duration_ms: maxDurationMs, max_hashes: maxHashes } });
}
export function getPendingTransactions(operationId) {
  return nativeInvoke("get_pending_transactions", { operationId });
}
export function resumePendingTransactions(operation, credentialRef = null) {
  return nativeInvoke("resume_pending_transactions", { request: { operation_id: operation.id, plan_digest: operation.plan_digest, credential_ref: credentialRef } });
}
export function watchPendingTransactions({ operationId, ...options }) {
  return watchSnapshot({ ...options, query: () => getPendingTransactions(operationId) });
}

export async function rpcRead(request, { signal } = {}) {
  const operation = await startRpcInspection(request);
  const completed = await waitForOperation(operation, { signal });
  if (completed.state !== "succeeded" || completed.result?.kind !== "rpc_read") {
    throw new Error("Native Core returned no completed RPC read result");
  }
  return JSON.parse(completed.result.value, (_, value) => {
    // EVM quantities are hex strings. Refuse non-standard numeric values
    // that JS would round; the exact JSON remains in the Native record.
    if (typeof value === "number" && (!Number.isFinite(value) || (Number.isInteger(value) && !Number.isSafeInteger(value)))) {
      throw new Error("RPC result exceeds JavaScript numeric precision; inspect the exact Native task record");
    }
    return value;
  });
}

export async function rebuildOperationSnapshot({ afterId = null, limit = 100 } = {}) {
  // This is deliberately a query, not a replay of UI events. The durable
  // Rust journal remains authoritative after a reload or event gap.
  return listOperations({ afterId, limit });
}

export async function waitForOperation(operation, { signal } = {}) {
  let current = operation;
  if (!SETTLED_VIEW_STATES.has(current.state)) {
    await new Promise((resolve, reject) => {
      let settled = false;
      let unlistenOperation = () => {};
      let unlistenResync = () => {};
      let fallbackTimer = null;
      const finish = (error) => {
        if (settled) return;
        settled = true;
        unlistenOperation();
        unlistenResync();
        signal?.removeEventListener("abort", abort);
        if (fallbackTimer) clearInterval(fallbackTimer);
        error ? reject(error) : resolve();
      };
      const abort = () => finish(new DOMException("Operation view closed", "AbortError"));
      if (signal?.aborted) { abort(); return; }
      signal?.addEventListener("abort", abort, { once: true });
      let refreshing = false;
      const refresh = async () => {
        if (settled || refreshing) return;
        refreshing = true;
        try {
          const next = await getOperation(operation.id);
          if (!next) throw new Error("Native Core returned no Operation record");
          current = next;
          if (SETTLED_VIEW_STATES.has(current.state)) finish();
        } catch (error) {
          finish(error);
        } finally { refreshing = false; }
      };

      void (async () => {
        try {
        // Install listeners before the first authoritative query. This closes
        // the race where the engine commits between start and hydration.
        unlistenOperation = await listen("engine://operation", (event) => {
          if (event.payload?.operation_id === operation.id) void refresh();
        });
        if (settled) { unlistenOperation(); return; }
        unlistenResync = await listen("engine://resync", () => void refresh());
        if (settled) { unlistenResync(); return; }
        await refresh();
        } catch {
          // Snapshot queries repair an unavailable event bridge. This does
          // not restart, retry, or authorize any Native operation.
        }
      })();

      // Events are notifications, not the source of truth. This bounded
      // fallback also covers a missed event without returning to hot polling.
      if (!settled) fallbackTimer = setInterval(() => void refresh(), 1000);
    });
  }
  if (current.error) {
    const detail = current.error.sources?.map((source) => source.text).join("; ");
    const error = new Error(detail ? `${current.error.message}: ${detail}` : current.error.message);
    error.code = current.error.code;
    error.detail = current.error.detail;
    error.sources = current.error.sources;
    error.operationId = current.id;
    error.operation = current;
    error.message = `${error.message} (Operation #${current.id})`;
    throw error;
  }
  if (["failed", "cancelled", "interrupted"].includes(current.state)) {
    const error = new Error(`Operation ${current.state}`);
    error.code = `operation_${current.state}`;
    error.operationId = current.id;
    error.operation = current;
    throw error;
  }
  return current;
}

export function formatNativeUnits(value, decimals = 18) {
  if (value == null || value === "") return "—";
  const raw = BigInt(value);
  const base = 10n ** BigInt(decimals);
  const integer = raw / base;
  const fraction = raw % base;
  const rendered = fraction.toString().padStart(decimals, "0").replace(/0+$/, "");
  return rendered ? `${integer}.${rendered}` : integer.toString();
}

export function startEvmObservation({ endpoint, expectedNetwork, address, abi, events, fromBlock = null, pollIntervalMs = 3000, maxPolls = 100, blockSpan = 64, maxEvents = 200, credentialRef = null, requestId = globalThis.crypto.randomUUID() }) {
  return nativeInvoke("start_evm_observation", { request: { request_id:requestId, endpoint, credential_ref:credentialRef, expected_network:`0x${BigInt(expectedNetwork).toString(16)}`, address, abi:typeof abi === "string" ? abi : JSON.stringify(abi), events, from_block:fromBlock === "" ? null : fromBlock, poll_interval_ms:pollIntervalMs, max_polls:maxPolls, block_span:blockSpan, max_events:maxEvents } });
}
export function getEvmObservation(operationId) {
  return nativeInvoke("get_evm_observation", { operationId });
}
export function resumeEvmObservation(operation, credentialRef = null) {
  return nativeInvoke("resume_evm_observation", { request: { operation_id:operation.id, plan_digest:operation.plan_digest, credential_ref:credentialRef } });
}
export function watchEvmObservation({ operationId, ...options }) {
  return watchSnapshot({ ...options, query: () => getEvmObservation(operationId) });
}

async function resolvePreparedWrite(preparation, batch, signal) {
  if (signal?.aborted) throw new DOMException("Preparation view closed", "AbortError");
  // Previously prepared durable records can still be inspected after upgrade.
  if (preparation?.plan_snapshot?.kind !== "evm_write_preparation") {
    if (preparation?.effect_class !== "broadcast") throw new Error("Native Core returned no write preparation record");
    return batch ? getEvmWriteBatch(preparation.id) : preparation;
  }
  const completed = await waitForOperation(preparation, { signal });
  if (completed.result?.kind !== "write_preparation") throw new Error("Native Core returned no prepared write reference");
  const reference = JSON.parse(completed.result.value);
  const snapshot = batch ? await getEvmWriteBatch(reference.operation_id) : await getOperation(reference.operation_id);
  const write = batch ? snapshot?.operation : snapshot;
  if (!write || write.source_operation_id !== completed.id || write.plan_digest !== reference.plan_digest) throw new Error("Native prepared write link mismatch");
  return snapshot;
}

export function getConnectionStatus(profile) {
  return nativeInvoke("get_connection_status", { profile });
}
export function bindConnectionCredential(profile, credential) {
  return nativeInvoke("bind_connection_credential", { request: { profile, credential } });
}
export function forgetConnectionCredential(profile) {
  return nativeInvoke("forget_connection_credential", { profile });
}
export function startExplorerRead({ endpoint, chainId, address, query, requestId = globalThis.crypto.randomUUID() }) {
  return nativeInvoke("start_explorer_read", { request: { request_id: requestId, endpoint, chain_id: String(chainId), address, query } });
}

export function startSolanaReadBatch({ endpoint, expectedGenesisHash, addresses, asset = { kind: "sol" }, concurrency = 8, requestId = globalThis.crypto.randomUUID() }) {
  return nativeInvoke("start_solana_read_batch", { request: { request_id: requestId, endpoint, expected_genesis_hash: expectedGenesisHash, addresses, asset, concurrency } });
}
export function getSolanaReadBatch(operationId) {
  return nativeInvoke("get_solana_read_batch", { operationId });
}
export function watchSolanaReadBatch({ operationId, ...options }) {
  return watchSnapshot({ ...options, query: () => getSolanaReadBatch(operationId) });
}

export function describeEvmAbi(abi) {
  return nativeInvoke("describe_evm_abi", { request: { abi: typeof abi === "string" ? abi : JSON.stringify(abi) } });
}

async function codecInvoke(command, request) {
  const reply = await assertNativeProtocol();
  if (!reply.capabilities?.includes("evm-abi-codec")) {
    const error = new Error("Native Core does not support the ABI codec. Restart with matching application files.");
    error.code = "unsupported";
    throw error;
  }
  return nativeInvoke(command, { request });
}

export function describeEvmCodecSignature(signature, mode) {
  return codecInvoke("describe_evm_codec_signature", { signature, mode });
}

export function encodeEvmAbi(signature, mode, args) {
  return codecInvoke("encode_evm_abi", { signature, mode, args });
}

export function decodeEvmAbi(signature, mode, data) {
  return codecInvoke("decode_evm_abi", { signature, mode, data });
}
export function convertEvmUnits(value, unit) {
  return nativeInvoke("convert_evm_units", { request: { value, unit } });
}

export function startEvmDiagnostics({ endpoint, expectedNetwork, address, requestId = globalThis.crypto.randomUUID() }) {
  return startEvmReadBatch({ endpoint, expectedNetwork, requestId, addresses: address == null ? [] : [address], asset: {kind: address == null ? "network_data" : "account_inspection"}, concurrency: 1 });
}

// Account delegation uses the same durable read/write lifecycles as other tools.
// Preparation returns a reviewable plan; signing remains behind executeEvmWrite.
export function startDelegationInspection(request) {
  return startAccountInspection({ ...request, method: "delegation" });
}

export function prepareDelegationRevocation({ account, expectedDelegate, ...request }, options) {
  return prepareEvmWrite({ ...request, intent: { kind: "revoke_delegation", account, expected_delegate: expectedDelegate } }, options);
}
