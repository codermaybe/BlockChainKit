// Synthetic Native boundary for browser layout tests. No network or signer is used.
(() => {
  if (location.protocol !== "http:") return;
  localStorage.clear();
  localStorage.setItem("chainkit-active-tool", "chain-data");
  localStorage.setItem("chainkit-locale", "zh");
  localStorage.setItem("chainkit-theme", "light");
  localStorage.setItem("bcit_app_settings_v1", JSON.stringify({ preferredEvmChainKey: "eth-mainnet", rpcOverrides: { evm: { "eth-mainnet": "http://127.0.0.1:8545" }, solana: {} } }));
  const account = `0x${"12".repeat(20)}`, delegate = `0x${"34".repeat(20)}`, hash = `0x${"ab".repeat(32)}`;
  let id = 100;
  const records = new Map();
  const record = (request, result) => {
    const next = { id: ++id, state: "succeeded", observed_chain_id: "0x1", plan_snapshot: { endpoint: request.endpoint, expected_network: "0x1" }, result };
    records.set(next.id, next);
    return next;
  };
  window.__browserNativeCalls = [];
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
  window.isTauri = true;
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "main" } }, transformCallback: () => 1,
    invoke: async (command, args = {}) => {
      window.__browserNativeCalls.push(command);
      const request = args.request;
      if (command === "handshake") return window.__browserHandshake;
      if (command === "plugin:app|set_app_theme" || command === "plugin:window|set_theme" || command === "plugin:event|unlisten") return null;
      if (command === "plugin:event|listen") return 1;
      if (command === "list_operations") return [];
      if (command === "get_connection_status") return { revision: 1, has_credential: false, fingerprint: null };
      if (command === "import_session_identity") return { reference: "browser-layout-identity", address: account };
      if (command === "get_operation") return records.get(args.operationId);
      if (command === "normalize_account_query") return { method: request.slot == null ? "eth_getCode" : "eth_getStorageAt", params: request.slot == null ? [request.address, request.block] : [request.address, request.slot, request.block] };
      if (command === "inspect_account_code") return { state: { kind: "other_code", code_size: 8192 }, code_size: 8192 };
      if (command === "start_account_inspection") {
        if (request.method.kind === "delegation") return record(request, { kind: "delegation", delegation: { account, state: { kind: "delegated", delegate }, block: { number: "21000000", hash } } });
        if (request.method.kind === "rpc_read") return record(request, { kind: "rpc_read", value: JSON.stringify(request.method.method === "eth_getStorageAt" ? `0x${"0".repeat(24)}${"34".repeat(20)}` : `0x${"6001600055".repeat(1800)}`) });
      }
      if (command === "prepare_evm_write" && request.intent.kind === "revoke_delegation") {
        const next = { id: ++id, state: "prepared", effect_class: "broadcast", plan_digest: "browser-revocation", plan_snapshot: {
          kind: "evm_write", endpoint: request.endpoint, intent: request.intent, valid_until_ms: Date.now() + 300000,
          transaction: { chain_id: "1", from: account, to: account, value: "0", nonce: "42", gas_limit: "46000", input: "0x", fees: { kind: "eip1559", max_fee_per_gas: "30000000000", max_priority_fee_per_gas: "2000000000" }, revocation: { previous_delegate: delegate, authorization_nonce: "43" } },
        } };
        records.set(next.id, next); return next;
      }
      throw new Error(`Unsupported browser fixture command: ${command}`);
    },
  };
})();
