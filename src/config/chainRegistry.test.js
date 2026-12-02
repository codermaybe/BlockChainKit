import { describe, expect, it, vi } from 'vitest';
import {
  EVM_CHAIN_REGISTRY,
  SOLANA_CLUSTER_REGISTRY,
  getEvmChainByKey,
  getEvmChainOptions,
  getSolanaClusterByKey,
  getSolanaClusterOptions,
  resolveEvmChainRpc,
  resolveSolanaRpc,
  getPublicRpcCandidates,
  getPublicRpcCatalogInfo,
  normalizeEvmChainKey,
} from './chainRegistry';

describe('chainRegistry', () => {
  it('returns evm chain data by key', () => {
    const chain = getEvmChainByKey('eth-mainnet');
    expect(chain.key).toBe('eth-mainnet');
    expect(chain.explorerApiBase).toBeTruthy();
  });

  it('returns every EVM option in numeric Chain ID order without pinned networks', () => {
    const options = getEvmChainOptions();
    expect(options).toHaveLength(EVM_CHAIN_REGISTRY.length);
    expect(options[0]).toHaveProperty('label');
    expect(options[0]).toHaveProperty('value');
    const ids = options.map(option => getEvmChainByKey(option.value).chainId);
    expect(ids).toEqual([...ids].sort((a, b) => a - b));
    expect(ids.indexOf(10)).toBeLessThan(ids.indexOf(56));
    expect(ids.indexOf(11155111)).toBeGreaterThan(ids.indexOf(42161));
  });

  it('exposes newly imported networks with stable EIP-155 keys and honest API capabilities', () => {
    const polygon = getEvmChainByKey('eip155-137');
    expect(polygon).toMatchObject({ chainId: 137, symbol: 'POL', decimals: 18, explorerApiBase: null });
    expect(getPublicRpcCandidates(polygon.key)[0].url).toBe(polygon.defaultRpc);
    expect(getEvmChainOptions().find(option => option.value === 'eip155-80002').label).toContain('Testnet');
    expect(getPublicRpcCatalogInfo()).toMatchObject({ sourceUrl: 'https://chainlist.org' });
  });

  it('migrates retired saved preferences without silently executing unknown network requests', () => {
    expect(normalizeEvmChainKey('eth-goerli')).toBe('eth-sepolia');
    expect(normalizeEvmChainKey('removed-chain')).toBe('eth-sepolia');
    expect(normalizeEvmChainKey('eip155-137')).toBe('eip155-137');
    expect(() => resolveEvmChainRpc('removed-chain')).toThrow('Unknown EVM network');
    expect(getPublicRpcCandidates('transaction-chain-123')).toEqual([]);
  });

  it('prefers custom evm rpc over default', () => {
    expect(resolveEvmChainRpc('eth-mainnet', 'https://custom.rpc')).toBe('https://custom.rpc');
  });

  it('returns solana cluster data by key', () => {
    const cluster = getSolanaClusterByKey('sol-mainnet');
    expect(cluster.key).toBe('sol-mainnet');
  });

  it('returns solana cluster options', () => {
    const options = getSolanaClusterOptions();
    expect(options).toHaveLength(SOLANA_CLUSTER_REGISTRY.length);
  });

  it('prefers custom solana rpc over default', () => {
    expect(resolveSolanaRpc('sol-mainnet', 'https://custom.sol.rpc')).toBe('https://custom.sol.rpc');
  });
});

it('uses runtime public RPC preferences without exposing build environment overrides', () => {
  vi.stubEnv('VITE_RPC_ETH_MAINNET', 'https://credential-bearing-build.example');
  vi.stubEnv('VITE_RPC_SOLANA_MAINNET', 'https://credential-bearing-solana-build.example');
  expect(resolveEvmChainRpc('eth-mainnet')).toBe(getEvmChainByKey('eth-mainnet').defaultRpc);
  expect(resolveSolanaRpc('sol-mainnet')).toBe(getSolanaClusterByKey('sol-mainnet').defaultRpc);
  vi.unstubAllEnvs();
});
