// The only module in the Interaction Layer that talks to Tauri. Feature code
// receives typed, operation-oriented functions from here instead of calling
// SDKs or transport commands directly.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

const TERMINAL_STATES = new Set(["succeeded", "failed", "cancelled", "interrupted", "submitted", "indeterminate"]);
let protocolReady;

export async function assertNativeProtocol() {
  if (!protocolReady) {
    protocolReady = invoke("handshake").then((reply) => {
      if (reply.protocol !== 2 || reply.core !== "blockchainkit-native-core") {
        throw new Error("Native Core protocol mismatch. Restart with matching application files.");
      }
      return reply;
    }).catch((error) => { protocolReady = null; throw error; });
  }
  return protocolReady;
}

async function nativeInvoke(command, args) {
  await assertNativeProtocol();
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

export function prepareEvmWrite({ endpoint, identityRef, expectedNetwork, intent, credentialRef = null, requestId = globalThis.crypto.randomUUID() }) {
  const wireIntent = intent.kind === "contract_call" ? { ...intent, abi: typeof intent.abi === "string" ? intent.abi : JSON.stringify(intent.abi) } : intent;
  return nativeInvoke("prepare_evm_write", { request: { request_id: requestId, endpoint, identity_ref: identityRef, credential_ref: credentialRef, expected_network: `0x${BigInt(expectedNetwork).toString(16)}`, intent: wireIntent } });
}

export function executeEvmWrite(operation) {
  return nativeInvoke("execute_evm_write", { request: { operation_id: operation.id, plan_digest: operation.plan_digest, confirmed: true } });
}

export function reconcileEvmWrite(operationId, credentialRef = null) {
  return nativeInvoke("reconcile_evm_write", { operationId, credentialRef });
}

export function startAccountInspection({ endpoint, address, expectedNetwork = null, method = "balance", to, abi, functionName, args = [], credentialRef = null }) {
  const methodPayload = method === "chain_id"
    ? { kind: "chain_id" }
    : method === "contract_call"
      ? { kind: "contract_call", to, abi: typeof abi === "string" ? abi : JSON.stringify(abi), function: functionName, args }
      : { kind: method, address };
  return invoke("start_account_inspection", {
    request: {
      request_id: globalThis.crypto?.randomUUID?.() || `${Date.now()}-${Math.random()}`,
      adapter: { kind: "json_rpc", endpoint, credential_ref: credentialRef },
      method: methodPayload,
      expected_network: expectedNetwork == null || expectedNetwork === "" ? null : `0x${BigInt(expectedNetwork).toString(16)}`,
      source_operation_id: null,
    },
  });
}

export async function inspectAccount({ endpoint, address, expectedNetwork = null }) {
  const [balance, nonce] = await Promise.all([
    startAccountInspection({ endpoint, address, expectedNetwork, method: "balance" }),
    startAccountInspection({ endpoint, address, expectedNetwork, method: "transaction_count" }),
  ]);
  return {
    balance: await waitForOperation(balance),
    nonce: await waitForOperation(nonce),
  };
}

export function getOperation(operationId) {
  return invoke("get_operation", { operationId });
}

export function listOperations({ afterId = null, limit = 100 } = {}) {
  return invoke("list_operations", { afterId, limit });
}

export function rpcRead({ endpoint, method, params = [] }) {
  return invoke("rpc_read", { endpoint, method, params });
}

export function sendEvmTransaction(request) {
  return invoke("send_evm_transaction", request);
}

// Transitional receipt projection until the Rust Write lifecycle owns reconciliation.
// A timeout or lost response never proves that a submitted transaction failed.
export async function waitForTransactionReceipt({ endpoint, txHash, attempts = 60, intervalMs = 1000 }) {
  for (let attempt = 0; attempt < attempts; attempt += 1) {
    let receipt;
    try {
      receipt = await rpcRead({ endpoint, method: "eth_getTransactionReceipt", params: [txHash] });
    } catch {
      return { status: "pending", txHash };
    }
    if (receipt?.status === "0x1") return { status: "succeeded", txHash, receipt };
    if (receipt?.status === "0x0") return { status: "failed", txHash, receipt };
    if (attempt + 1 < attempts) await new Promise((resolve) => setTimeout(resolve, intervalMs));
  }
  return { status: "pending", txHash };
}

export async function rebuildOperationSnapshot({ afterId = null, limit = 100 } = {}) {
  // This is deliberately a query, not a replay of UI events. The durable
  // Rust journal remains authoritative after a reload or event gap.
  return listOperations({ afterId, limit });
}

export async function waitForOperation(operation, { signal } = {}) {
  let current = operation;
  if (!TERMINAL_STATES.has(current.state)) {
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
          if (TERMINAL_STATES.has(current.state)) finish();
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
          // Browser previews and older shells may not expose event IPC yet.
          // The authoritative query path remains usable as a compatibility
          // fallback while the bundled desktop shell is upgraded.
        }
      })();

      // Events are notifications, not the source of truth. This bounded
      // fallback also covers a missed event without returning to hot polling.
      if (!settled) fallbackTimer = setInterval(() => void refresh(), 1000);
    });
  }
  if (current.error) {
    const detail = current.error.sources?.map((source) => source.text).join("; ");
    throw new Error(detail ? `${current.error.message}: ${detail}` : current.error.message);
  }
  return current;
}

export function formatNativeUnits(value, decimals = 18) {
  const raw = BigInt(value || "0");
  const base = 10n ** BigInt(decimals);
  const integer = raw / base;
  const fraction = raw % base;
  const rendered = fraction.toString().padStart(decimals, "0").replace(/0+$/, "");
  return rendered ? `${integer}.${rendered}` : integer.toString();
}
