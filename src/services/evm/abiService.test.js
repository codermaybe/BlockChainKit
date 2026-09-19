import { describe, expect, it, vi } from 'vitest';
import { ERC20_MIN_ABI } from '../../config/abis';
import { parseAbi } from './abiService';

describe('abiService', () => {
  it('parses functions and events from ABI', () => {
    const parsed = parseAbi(ERC20_MIN_ABI);

    expect(parsed.functions.some((item) => item.name === 'balanceOf' && item.isReadOnly)).toBe(true);
    expect(parsed.functions.some((item) => item.name === 'transfer' && !item.isReadOnly)).toBe(true);
    expect(parsed.events.some((item) => item.name === 'Transfer')).toBe(true);
  });

  it('rejects invalid ABI input', () => {
    expect(() => parseAbi({})).toThrow('ABI 必须是 JSON 字符串或数组');
  });

});
