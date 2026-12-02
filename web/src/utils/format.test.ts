import { describe, expect, it } from 'vitest';
import { formatNsTime, formatPrice, formatQty, formatSigned } from './format';

describe('format utilities', () => {
  it('formats ticks and lots with tabular separators', () => {
    expect(formatPrice(10000)).toBe('10,000');
    expect(formatQty(1250)).toBe('1,250');
  });

  it('formats signed PnL with explicit leading + or -', () => {
    expect(formatSigned(2497.34)).toBe('+2,497.34');
    expect(formatSigned(-155.01)).toBe('-155.01');
    expect(formatSigned(0)).toBe('0.00');
  });

  it('formats nanosecond timestamps', () => {
    expect(formatNsTime(65_123_000_000)).toBe('01:05.123');
  });
});
