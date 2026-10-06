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
} from './chainRegistry';

describe('chainRegistry', () => {
  it('returns evm chain data by key', () => {
    const chain = getEvmChainByKey('eth-mainnet');
    expect(chain.key).toBe('eth-mainnet');
    expect(chain.explorerApiBase).toBeTruthy();
  });

  it('returns evm chain options', () => {
    const options = getEvmChainOptions();
    expect(options).toHaveLength(EVM_CHAIN_REGISTRY.length);
    expect(options[0]).toHaveProperty('label');
    expect(options[0]).toHaveProperty('value');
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
