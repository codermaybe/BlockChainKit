// UI preferences may survive restart; connection authentication never does.
export function hasEmbeddedRpcCredential(endpoint) {
  try {
    const parsed = new URL(endpoint);
    if (parsed.username || parsed.password) return true;
    for (const [name, value] of parsed.searchParams) {
      if (/^(apikey|api_key|key|token|access_token|auth|authorization|password|secret|x_api_key)$/i.test(name.replaceAll("-", "_")) && value !== "{credential}") return true;
    }
    return /\/(v2|v3)\/(?!\{credential\}(?:\/|$))[^/]+/i.test(decodeURIComponent(parsed.pathname));
  } catch { return /(?:apikey|api_key|token|password|secret)=.+/i.test(endpoint); }
}

export function nonSecretSettings(settings) {
  settings = settings && typeof settings === "object" ? settings : {};
  const clean = (overrides) => Object.fromEntries(Object.entries(overrides && typeof overrides === "object" && !Array.isArray(overrides) ? overrides : {}).filter(([, value]) => typeof value === "string" && value.length <= 8192 && !hasEmbeddedRpcCredential(value)).map(([key, value]) => [key, value.split("#")[0]]));
  return {
    preferredEvmChainKey: settings.preferredEvmChainKey,
    preferredChainKey: settings.preferredChainKey,
    preferredSolanaClusterKey: settings.preferredSolanaClusterKey,
    rpcOverrides: { evm: clean(settings.rpcOverrides?.evm), solana: clean(settings.rpcOverrides?.solana) },
  };
}
