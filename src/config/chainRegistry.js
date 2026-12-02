import catalog from "./chainlist.snapshot.json";

// Stable keys preserve existing saved preferences; new networks use their EIP-155 ID.
const LEGACY_KEYS = new Map([
  [1, "eth-mainnet"], [11155111, "eth-sepolia"], [56, "bsc-mainnet"],
  [8453, "base-mainnet"], [42161, "arbitrum-mainnet"], [10, "optimism-mainnet"],
]);
const EXPLORER_API_CHAINS = new Set([1, 11155111, 56, 8453, 42161, 10]);

export const EVM_CHAIN_REGISTRY = catalog.chains.map(chain => ({
  ...chain,
  key: LEGACY_KEYS.get(chain.chainId) || `eip155-${chain.chainId}`,
  defaultRpc: chain.rpcCandidates[0].url,
  // A block explorer URL does not imply a compatible or credential-free history API.
  explorerApiBase: EXPLORER_API_CHAINS.has(chain.chainId) ? "https://api.etherscan.io/v2/api" : null,
})).sort((a, b) => a.chainId - b.chainId);
const evmByKey = new Map(EVM_CHAIN_REGISTRY.map(chain => [chain.key, chain]));

export function getPublicRpcCandidates(chainKey) {
  return evmByKey.get(chainKey)?.rpcCandidates || [];
}

export function getPublicRpcCatalogInfo() {
  return {
    sourceUrl: catalog.sourceUrl,
    fetchedAt: catalog.fetchedAt,
    licenseUrl: catalog.licenseUrl,
    licensePath: "/licenses/chainlist-GPL-3.0.txt",
    excludedDecimals: catalog.excludedDecimals,
  };
}

export function normalizeEvmChainKey(chainKey) {
  if (chainKey === "eth-goerli" || !evmByKey.has(chainKey)) return "eth-sepolia";
  return chainKey;
}

export const SOLANA_CLUSTER_REGISTRY = [
  {
    key: "sol-mainnet",
    name: "Solana Mainnet",
    cluster: "mainnet-beta",
    genesisHash: "5eykt4UsFv8P8NJdTREpY1vzqKqZKvdpKuc147dw2N9d",
    symbol: "SOL",
    defaultRpc: "https://api.mainnet-beta.solana.com",
    explorerTx: "https://solscan.io/tx/",
    explorerApiBase: null,
  },
  {
    key: "sol-devnet",
    name: "Solana Devnet",
    cluster: "devnet",
    genesisHash: "EtWTRABZaYq6iMfeYKouRu166VU2xqa1wcaWoxPkrZBG",
    symbol: "SOL",
    defaultRpc: "https://api.devnet.solana.com",
    explorerTx: "https://solscan.io/tx/",
    explorerApiBase: null,
  },
  {
    key: "sol-testnet",
    name: "Solana Testnet",
    cluster: "testnet",
    genesisHash: "4uhcVJyU9pJkvQyS88uRDiswHXSCkY3zQawwpjk2NsNY",
    symbol: "SOL",
    defaultRpc: "https://api.testnet.solana.com",
    explorerTx: "https://solscan.io/tx/",
    explorerApiBase: null,
  },
];

export const EVM_CHAIN_OPTIONS = EVM_CHAIN_REGISTRY.map((chain) => ({
  label: `${chain.name} (chainId: ${chain.chainId})${chain.testnet ? " · Testnet / 测试网" : ""}`,
  value: chain.key,
}));

export const SOLANA_CLUSTER_OPTIONS = SOLANA_CLUSTER_REGISTRY.map((cluster) => ({
  label: `${cluster.name} (${cluster.cluster})`,
  value: cluster.key,
}));

export function getEvmChainByKey(chainKey) {
  if (chainKey === "eth-goerli" || chainKey == null || chainKey === "") return evmByKey.get("eth-sepolia");
  const chain = evmByKey.get(chainKey);
  if (!chain) throw new Error(`Unknown EVM network: ${chainKey}`);
  return chain;
}

export function getEvmChainOptions() {
  return EVM_CHAIN_OPTIONS;
}

export function resolveEvmChainRpc(chainKey, customRpc = "") {
  const trimmed = (customRpc || "").trim();
  if (trimmed) {
    return trimmed;
  }

  const chain = getEvmChainByKey(chainKey);
  return chain.defaultRpc;
}

export function getSolanaClusterByKey(clusterKey) {
  return SOLANA_CLUSTER_REGISTRY.find((cluster) => cluster.key === clusterKey) || SOLANA_CLUSTER_REGISTRY[0];
}

export function getSolanaClusterOptions() {
  return SOLANA_CLUSTER_OPTIONS;
}

export function resolveSolanaRpc(clusterKey, customRpc = "") {
  const trimmed = (customRpc || "").trim();
  if (trimmed) {
    return trimmed;
  }

  const cluster = getSolanaClusterByKey(clusterKey);
  return cluster.defaultRpc;
}
