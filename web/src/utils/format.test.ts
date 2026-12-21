import { describe, expect, it } from 'vitest';
import mmReport from '../../public/reports/avellaneda_stoikov_mm_42.json';
import ofiReport from '../../public/reports/ofi_momentum_42.json';
import twapReport from '../../public/reports/twap_execution_42.json';
import { BacktestReportSchema, STRATEGIES } from '../types/sim';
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

describe('precomputed reports and strategy metadata', () => {
  it('defines labeled params with valid ranges for every strategy', () => {
    expect(STRATEGIES).toHaveLength(3);
    for (const s of STRATEGIES) {
      expect(s.paramA.label.length).toBeGreaterThan(0);
      expect(s.paramA.unit.length).toBeGreaterThan(0);
      expect(s.paramA.defaultValue).toBeGreaterThanOrEqual(s.paramA.min);
      expect(s.paramA.defaultValue).toBeLessThanOrEqual(s.paramA.max);
      expect(s.paramB.label.length).toBeGreaterThan(0);
      expect(s.paramB.unit.length).toBeGreaterThan(0);
      expect(s.paramB.defaultValue).toBeGreaterThanOrEqual(s.paramB.min);
      expect(s.paramB.defaultValue).toBeLessThanOrEqual(s.paramB.max);
    }
  });

  it('ships valid JSON reports with bounded fill rate, risk limit, and real sensitivity variation', () => {
    for (const raw of [mmReport, ofiReport, twapReport]) {
      const report = BacktestReportSchema.parse(raw);
      expect(report.fill_rate).toBeGreaterThanOrEqual(0);
      expect(report.fill_rate).toBeLessThanOrEqual(1);
      expect(report.inventory_curve.every((p) => Math.abs(p) <= 100)).toBe(true);
      expect(report.sensitivity_grid).toHaveLength(9);
      const distinct = new Set(report.sensitivity_grid.map((c) => c.net_pnl.toFixed(2)));
      expect(distinct.size).toBeGreaterThanOrEqual(3);
    }
  });
});
