export const EVM_CHAIN_REGISTRY = [
  {
    key: "eth-mainnet",
    name: "Ethereum",
    chainId: 1,
    symbol: "ETH",
    defaultRpc: "https://eth.llamarpc.com",
    explorerTx: "https://etherscan.io/tx/",
    explorerApiBase: "https://api.etherscan.io/v2/api",
  },
  {
    key: "eth-sepolia",
    name: "Sepolia",
    chainId: 11155111,
    symbol: "ETH",
    defaultRpc: "https://ethereum-sepolia-rpc.publicnode.com",
    explorerTx: "https://sepolia.etherscan.io/tx/",
    explorerApiBase: "https://api.etherscan.io/v2/api",
  },
  {
    key: "eth-goerli",
    name: "Goerli",
    chainId: 5,
    symbol: "ETH",
    defaultRpc: "https://ethereum-goerli-rpc.publicnode.com",
    explorerTx: "https://goerli.etherscan.io/tx/",
    explorerApiBase: null,
  },
  {
    key: "bsc-mainnet",
    name: "BSC",
    chainId: 56,
    symbol: "BNB",
    defaultRpc: "https://bsc-dataseed.binance.org",
    explorerTx: "https://bscscan.com/tx/",
    explorerApiBase: "https://api.etherscan.io/v2/api",
  },
  {
    key: "base-mainnet",
    name: "Base",
    chainId: 8453,
    symbol: "ETH",
    defaultRpc: "https://base-rpc.publicnode.com",
    explorerTx: "https://basescan.org/tx/",
    explorerApiBase: "https://api.etherscan.io/v2/api",
  },
  {
    key: "arbitrum-mainnet",
    name: "Arbitrum",
    chainId: 42161,
    symbol: "ETH",
    defaultRpc: "https://arbitrum-one-rpc.publicnode.com",
    explorerTx: "https://arbiscan.io/tx/",
    explorerApiBase: "https://api.etherscan.io/v2/api",
  },
  {
    key: "optimism-mainnet",
    name: "Optimism",
    chainId: 10,
    symbol: "ETH",
    defaultRpc: "https://optimism-rpc.publicnode.com",
    explorerTx: "https://optimistic.etherscan.io/tx/",
    explorerApiBase: "https://api.etherscan.io/v2/api",
  },
];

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
  label: `${chain.name} (chainId: ${chain.chainId})`,
  value: chain.key,
}));

export const SOLANA_CLUSTER_OPTIONS = SOLANA_CLUSTER_REGISTRY.map((cluster) => ({
  label: `${cluster.name} (${cluster.cluster})`,
  value: cluster.key,
}));

export function getEvmChainByKey(chainKey) {
  return EVM_CHAIN_REGISTRY.find((chain) => chain.key === chainKey) || EVM_CHAIN_REGISTRY[0];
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
