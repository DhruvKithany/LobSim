import { useMemo } from 'react';
import type { BacktestReport } from '../types/sim';
import { formatNsTime, formatPrice, formatQty, formatSigned } from '../utils/format';
import { EquityChart } from './EquityChart';

interface RptViewProps {
  reports: BacktestReport[];
  selectedIdx: number;
  onSelect: (idx: number) => void;
  rptError: string;
  onDismissError: () => void;
}

function sensitivityNote(strategy: string): string {
  if (strategy === 'ofi_momentum') {
    return 'Taker bps reduces net PnL linearly. Higher wire latency (1→60 ms) slightly improves net PnL on this mean-reverting synthetic seed because delayed IOCs chase fewer transient spikes (note negative +15ev markout).';
  }
  if (strategy === 'twap_execution') {
    return 'Fee deltas scale almost additively (~30 ticks per 0.5 bps on a fixed 60-lot target at ~10,000 px) because every fee cell executes the same 60 lots; latency shifts individual slice fill prices.';
  }
  return 'Higher maker bps hurts linearly across executed volume; higher wire latency (1→60 ms) delays cancel/replace requotes and degrades queue position and markout.';
}

export function RptView({ reports, selectedIdx, onSelect, rptError, onDismissError }: RptViewProps) {
  const activeRpt = reports[selectedIdx] ?? null;

  const matrix = useMemo(() => {
    if (!activeRpt) return null;
    const fees = Array.from(new Set(activeRpt.sensitivity_grid.map((c) => c.fee_bps))).sort(
      (a, b) => a - b,
    );
    const lats = Array.from(new Set(activeRpt.sensitivity_grid.map((c) => c.latency_ns))).sort(
      (a, b) => a - b,
    );
    const map = new Map<string, number>();
    let maxAbs = 1;
    for (const c of activeRpt.sensitivity_grid) {
      map.set(`${c.fee_bps}:${c.latency_ns}`, c.net_pnl);
      if (Math.abs(c.net_pnl) > maxAbs) maxAbs = Math.abs(c.net_pnl);
    }
    return { fees, lats, map, maxAbs };
  }, [activeRpt]);

  const shownFills = activeRpt ? Math.min(60, activeRpt.fills.length) : 0;

  return (
    <div className="rpt-grid">
      <section className="panel no-print">
        <div className="panel-head">
          <span>
            <span className="sec-num">01</span>Precomputed Reports
          </span>
          <span>{reports.length} RUNS</span>
        </div>
        <div className="panel-body">
          {rptError && (
            <div className="alert-banner" role="alert">
              <span>{rptError}</span>
              <button type="button" className="btn-xs btn-danger" onClick={onDismissError}>
                DISMISS
              </button>
            </div>
          )}
          <table className="term-table" aria-label="Backtest strategy reports">
            <thead>
              <tr>
                <th>Strategy</th>
                <th className="num">Net PnL</th>
                <th className="num">Sharpe</th>
              </tr>
            </thead>
            <tbody>
              {reports.map((r, idx) => {
                const selected = idx === selectedIdx;
                return (
                  <tr
                    key={r.strategy}
                    className={selected ? 'is-selected' : undefined}
                    onClick={() => onSelect(idx)}
                    aria-selected={selected}
                  >
                    <td>
                      <button
                        type="button"
                        className="row-link-btn"
                        aria-pressed={selected}
                        onClick={(e) => {
                          e.stopPropagation();
                          onSelect(idx);
                        }}
                      >
                        {r.strategy}
                      </button>
                    </td>
                    <td className={`num ${r.total_pnl >= 0 ? 'up' : 'down'}`}>
                      {formatSigned(r.total_pnl)}
                    </td>
                    <td className={`num ${r.sharpe >= 0 ? 'up' : 'down'}`}>
                      {formatSigned(r.sharpe, 3)}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
          <div className="prose-note">
            <div className="prose-note-head">Methodology</div>
            Generated deterministically by <code>lobsim-cli report</code> (N=4,000 events, seed=42, 15 ms simulated
            wire-latency queue, 20-event strategy interval, ±100 lot risk cap, TWAP target 60 lots). Switch to{' '}
            <strong>LIGHT</strong> theme for print tearsheet styling.
          </div>
        </div>
      </section>

      <section className="panel">
        <div className="panel-head">
          <span>
            <span className="sec-num">02</span>
            {activeRpt ? `Backtest Tearsheet · ${activeRpt.mode}` : 'Select Report'}
          </span>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            {activeRpt && (
              <span className="muted" title="Offline backtest report state hash (distinct from live MKT book hash)">
                SEED {activeRpt.seed} · N=4,000 · REPORT HASH {activeRpt.state_hash}
              </span>
            )}
            <button type="button" className="btn-xs no-print" onClick={() => window.print()}>
              PRINT
            </button>
          </div>
        </div>

        <div className="panel-body" style={{ padding: 14 }}>
          {activeRpt && (
            <>
              <div className="rpt-hero">
                <div>
                  <h1 className="rpt-title">{activeRpt.strategy}</h1>
                  <div className="sans-sub">
                    Simulated Event-Driven Backtest · Fee Axis: {activeRpt.fee_sweep_kind.toUpperCase()} bps ·
                    Latency Model: In-Flight Event Queue
                  </div>
                </div>
                <div style={{ textAlign: 'right', fontVariantNumeric: 'tabular-nums' }}>
                  <div className="kpi-lbl">Net PnL (ticks × lots)</div>
                  <div
                    style={{ fontSize: 20, fontWeight: 600 }}
                    className={activeRpt.total_pnl >= 0 ? 'up' : 'down'}
                  >
                    {formatSigned(activeRpt.total_pnl)}
                  </div>
                </div>
              </div>

              <div className="kpi-row" style={{ border: '1px solid var(--line)', marginBottom: 12 }}>
                <div className="kpi-item">
                  <span className="kpi-lbl">Sharpe (95% Boot CI)</span>
                  <span className="kpi-val">
                    {formatSigned(activeRpt.sharpe, 3)}{' '}
                    <span className="muted" style={{ fontSize: 11, fontWeight: 400 }}>
                      [{formatSigned(activeRpt.sharpe_ci_low, 3)}, {formatSigned(activeRpt.sharpe_ci_high, 3)}]
                    </span>
                  </span>
                </div>
                <div className="kpi-item">
                  <span className="kpi-lbl">Sortino</span>
                  <span className="kpi-val">{formatSigned(activeRpt.sortino, 3)}</span>
                </div>
                <div className="kpi-item">
                  <span className="kpi-lbl">Max DD</span>
                  <span className="kpi-val down">-{formatPrice(activeRpt.max_drawdown, 2)}</span>
                </div>
                <div className="kpi-item">
                  <span className="kpi-lbl">Turnover</span>
                  <span className="kpi-val">{formatQty(activeRpt.turnover)} lots</span>
                </div>
                <div className="kpi-item">
                  <span className="kpi-lbl">Fill Rate</span>
                  <span className="kpi-val">{(activeRpt.fill_rate * 100).toFixed(1)}%</span>
                </div>
                <div className="kpi-item">
                  <span className="kpi-lbl">Risk Rejects</span>
                  <span className="kpi-val">{activeRpt.orders_rejected_risk}</span>
                </div>
                <div className="kpi-item">
                  <span className="kpi-lbl">Markout +15ev</span>
                  <span
                    className={`kpi-val ${activeRpt.adverse_selection_ticks >= 0 ? 'up' : 'down'}`}
                  >
                    {formatSigned(activeRpt.adverse_selection_ticks, 2)} tk
                  </span>
                </div>
                <div className="kpi-item">
                  <span className="kpi-lbl">Final Pos</span>
                  <span className={`kpi-val ${activeRpt.final_position >= 0 ? 'up' : 'down'}`}>
                    {formatSigned(activeRpt.final_position, 0)}
                  </span>
                </div>
              </div>

              <div className="doc-grid-2" style={{ marginBottom: 12 }}>
                <div style={{ border: '1px solid var(--line)' }}>
                  <div className="panel-head">
                    <span>
                      <span className="sec-num">03</span>Equity Curve
                    </span>
                    <span className={activeRpt.total_pnl >= 0 ? 'up' : 'down'}>
                      {formatSigned(activeRpt.total_pnl)}
                    </span>
                  </div>
                  <div style={{ height: 170 }}>
                    <EquityChart values={activeRpt.equity_curve} label="Report equity curve" />
                  </div>
                </div>

                <div style={{ border: '1px solid var(--line)' }}>
                  <div className="panel-head">
                    <span>
                      <span className="sec-num">04</span>Inventory (Limit ±100)
                    </span>
                    <span>FINAL {formatSigned(activeRpt.final_position, 0)}</span>
                  </div>
                  <div style={{ height: 170 }}>
                    <EquityChart
                      values={activeRpt.inventory_curve}
                      label="Inventory curve"
                      fixedMin={-100}
                      fixedMax={100}
                      forceColor="neutral"
                    />
                  </div>
                </div>
              </div>

              <div className="doc-grid-2" style={{ marginBottom: 12 }}>
                <div style={{ border: '1px solid var(--line)' }}>
                  <div className="panel-head">
                    <span>
                      <span className="sec-num">05</span>
                      {activeRpt.fee_sweep_kind === 'maker' ? 'Maker' : 'Taker'} Fee × Latency Sensitivity
                    </span>
                    <span>9 REAL RUNS</span>
                  </div>
                  <div style={{ padding: 8 }}>
                    {matrix && (
                      <table className="sens-matrix">
                        <thead>
                          <tr>
                            <th>{activeRpt.fee_sweep_kind === 'maker' ? 'Maker bps' : 'Taker bps'} \ Lat</th>
                            {matrix.lats.map((lat) => (
                              <th key={lat}>{(lat / 1_000_000).toFixed(0)} ms</th>
                            ))}
                          </tr>
                        </thead>
                        <tbody>
                          {matrix.fees.map((fee, fi) => (
                            <tr key={fee}>
                              <td>{fee >= 0 ? `+${fee.toFixed(1)}` : fee.toFixed(1)} bps</td>
                              {matrix.lats.map((lat, li) => {
                                const val = matrix.map.get(`${fee}:${lat}`) ?? 0;
                                const intensity = Math.min(0.32, 0.06 + 0.26 * (Math.abs(val) / matrix.maxAbs));
                                const bg =
                                  val >= 0
                                    ? `rgba(var(--up-rgb), ${intensity.toFixed(2)})`
                                    : `rgba(var(--down-rgb), ${intensity.toFixed(2)})`;
                                const isBase = fi === 1 && li === 1;
                                return (
                                  <td
                                    key={lat}
                                    style={{ background: bg }}
                                    className={`${val >= 0 ? 'up' : 'down'}${isBase ? ' sens-cell-base' : ''}`}
                                    title={isBase ? 'Baseline configuration (matches headline PnL)' : undefined}
                                  >
                                    {formatSigned(val)}
                                  </td>
                                );
                              })}
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    )}
                    <div className="sans-caption">{sensitivityNote(activeRpt.strategy)}</div>
                  </div>
                </div>

                <div style={{ border: '1px solid var(--line)' }}>
                  <div className="panel-head">
                    <span>
                      <span className="sec-num">06</span>Walk-Forward Splits (Sharpe)
                    </span>
                    <span>TRAIN / VAL / TEST</span>
                  </div>
                  <div style={{ padding: 10 }}>
                    <table className="term-table">
                      <thead>
                        <tr>
                          <th>Split</th>
                          <th className="num">Sharpe</th>
                          <th>Regime Note</th>
                        </tr>
                      </thead>
                      <tbody>
                        {(['Train (0–33%)', 'Validation (33–66%)', 'Test (66–100%)'] as const).map(
                          (lbl, i) => {
                            const sh = activeRpt.walk_forward_sharpes[i];
                            return (
                              <tr key={lbl}>
                                <td>{lbl}</td>
                                <td className={`num ${sh >= 0 ? 'up' : 'down'}`}>
                                  {formatSigned(sh, 3)}
                                </td>
                                <td className="muted">
                                  {sh > 0.5 ? 'Positive drift' : sh < -0.5 ? 'Drawdown / adverse' : 'Flat'}
                                </td>
                              </tr>
                            );
                          },
                        )}
                      </tbody>
                    </table>
                    <div className="sans-caption">
                      Orders submitted: <strong>{activeRpt.orders_submitted}</strong> · Unique orders filled:{' '}
                      <strong>{Math.round(activeRpt.fill_rate * activeRpt.orders_submitted)}</strong> · Fill rate
                      counts unique OrderIds (capped ≤100%). Note: wide 95% bootstrap CIs crossing 0 indicate high
                      single-seed sampling variance.
                    </div>
                  </div>
                </div>
              </div>

              <div style={{ border: '1px solid var(--line)' }}>
                <div className="panel-head">
                  <span>
                    <span className="sec-num">07</span>Recent Fills ({shownFills} of {activeRpt.fills.length} shown)
                  </span>
                </div>
                <div style={{ maxHeight: 220, overflowY: 'auto' }}>
                  <table className="term-table">
                    <thead>
                      <tr>
                        <th>Time</th>
                        <th>Side</th>
                        <th className="num">Px</th>
                        <th className="num">Qty</th>
                        <th className="num">Fee</th>
                        <th>Role</th>
                      </tr>
                    </thead>
                    <tbody>
                      {activeRpt.fills.slice(0, 60).map((f, i) => (
                        <tr key={`${f.ts_ns}-${i}`}>
                          <td>{formatNsTime(f.ts_ns)}</td>
                          <td className={f.side === 'B' ? 'up' : 'down'}>{f.side === 'B' ? 'BUY' : 'SELL'}</td>
                          <td className="num">{formatPrice(f.px)}</td>
                          <td className="num">{formatQty(f.qty)}</td>
                          <td className={`num ${f.fee <= 0 ? 'up' : 'down'}`}>{formatSigned(-f.fee, 4)}</td>
                          <td>
                            <span className={`status-chip ${f.maker ? 'is-up' : ''}`}>
                              {f.maker ? 'MAKER' : 'TAKER'}
                            </span>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </div>
            </>
          )}
        </div>
      </section>
    </div>
  );
}
