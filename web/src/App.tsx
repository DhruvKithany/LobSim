import { useEffect, useMemo, useRef, useState } from 'react';
import {
  BacktestReportSchema,
  type BacktestReport,
  type SimSnapshot,
  type WorkerRequest,
  type WorkerResponse,
} from './types/sim';
import { formatNsTime, formatPrice, formatQty, formatSigned } from './utils/format';

type ViewId = 'MKT' | 'RPT' | 'BOOK' | 'ENG' | 'DOC';

const REPORT_FILES = [
  'reports/avellaneda_stoikov_mm_42.json',
  'reports/ofi_momentum_42.json',
  'reports/twap_execution_42.json',
];

function EquityChart({ values, label }: { values: number[]; label: string }) {
  if (values.length < 2) {
    return <div style={{ padding: 8, color: 'var(--text-2)' }}>Awaiting {label} data</div>;
  }
  const w = 600;
  const h = 180;
  const minV = Math.min(...values);
  const maxV = Math.max(...values);
  const span = Math.max(maxV - minV, 1);
  const pts = values
    .map((v, i) => {
      const x = (i / (values.length - 1)) * (w - 48) + 8;
      const y = h - 16 - ((v - minV) / span) * (h - 32);
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(' ');
  const last = values[values.length - 1];
  const color = last >= 0 ? 'var(--up)' : 'var(--down)';

  return (
    <svg className="chart-svg" viewBox={`0 0 ${w} ${h}`} preserveAspectRatio="none" aria-label={label}>
      <line x1="8" y1={h - 16} x2={w - 40} y2={h - 16} stroke="var(--line)" strokeWidth="1" />
      <polyline fill="none" stroke={color} strokeWidth="1.5" points={pts} />
      <text x={w - 36} y={20} fill="var(--text-1)" fontSize="10" fontFamily="var(--font-mono)">
        {formatSigned(maxV, 0)}
      </text>
      <text x={w - 36} y={h - 14} fill="var(--text-1)" fontSize="10" fontFamily="var(--font-mono)">
        {formatSigned(minV, 0)}
      </text>
    </svg>
  );
}

export function App() {
  const [theme, setTheme] = useState<'dark' | 'light'>(() => {
    const saved = localStorage.getItem('lobsim_theme');
    if (saved === 'light' || saved === 'dark') return saved;
    return window.matchMedia('(prefers-color-scheme: light)').matches ? 'light' : 'dark';
  });
  const [view, setView] = useState<ViewId>('MKT');
  const [snap, setSnap] = useState<SimSnapshot | null>(null);
  const [opLatMs, setOpLatMs] = useState<number>(0);
  const [running, setRunning] = useState<boolean>(false);
  const [speed, setSpeed] = useState<number>(10);
  const [stratId, setStratId] = useState<number>(0);
  const [seed, setSeed] = useState<number>(42);
  const [paramA, setParamA] = useState<number>(2.0);
  const [paramB, setParamB] = useState<number>(0.25);
  const [tapePaused, setTapePaused] = useState<boolean>(false);
  const [workerErr, setWorkerErr] = useState<string>('');

  // BOOK playground order ticket state
  const [ordSide, setOrdSide] = useState<0 | 1>(0);
  const [ordType, setOrdType] = useState<number>(0);
  const [ordPx, setOrdPx] = useState<number>(10000);
  const [ordQty, setOrdQty] = useState<number>(5);

  // RPT precomputed JSON reports
  const [reports, setReports] = useState<BacktestReport[]>([]);
  const [selectedRptIdx, setSelectedRptIdx] = useState<number>(0);
  const [rptError, setRptError] = useState<string>('');

  // Keyboard overlays
  const [cmdOpen, setCmdOpen] = useState<boolean>(false);
  const [cmdText, setCmdText] = useState<string>('');
  const [helpOpen, setHelpOpen] = useState<boolean>(false);

  const workerRef = useRef<Worker | null>(null);

  useEffect(() => {
    document.documentElement.setAttribute('data-theme', theme);
    localStorage.setItem('lobsim_theme', theme);
  }, [theme]);

  useEffect(() => {
    const w = new Worker(new URL('./worker/simWorker.ts', import.meta.url), { type: 'module' });
    workerRef.current = w;
    w.onmessage = (e: MessageEvent<WorkerResponse>) => {
      if (e.data.type === 'snapshot') {
        setSnap(e.data.data);
        setOpLatMs(e.data.opLatencyMs);
        setWorkerErr('');
      } else if (e.data.type === 'error') {
        setWorkerErr(e.data.message);
      }
    };
    const wasmUrl = new URL('lobsim_wasm.wasm', window.location.href).href;
    const initMsg: WorkerRequest = { type: 'init', seed, stratId, paramA, paramB, wasmUrl };
    w.postMessage(initMsg);
    return () => w.terminate();
  }, []);

  useEffect(() => {
    Promise.all(
      REPORT_FILES.map(async (url) => {
        const resp = await fetch(`./${url}`);
        if (!resp.ok) throw new Error(`HTTP ${resp.status} loading ${url}`);
        const json: unknown = await resp.json();
        return BacktestReportSchema.parse(json);
      }),
    )
      .then((loaded) => setReports(loaded))
      .catch((err: unknown) => setRptError(err instanceof Error ? err.message : String(err)));
  }, []);

  useEffect(() => {
    if (!running) return;
    const timer = window.setInterval(() => {
      workerRef.current?.postMessage({ type: 'step', nSteps: speed } satisfies WorkerRequest);
    }, 34); // <= 30 fps snapshot cadence
    return () => window.clearInterval(timer);
  }, [running, speed]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.key === '/' || (e.ctrlKey && e.key.toLowerCase() === 'k')) && !cmdOpen) {
        e.preventDefault();
        setCmdOpen(true);
        setCmdText('');
      } else if (e.key === '?' && document.activeElement?.tagName !== 'INPUT') {
        setHelpOpen((v) => !v);
      } else if (e.key === 'Escape') {
        setCmdOpen(false);
        setHelpOpen(false);
      } else if (document.activeElement?.tagName !== 'INPUT') {
        if (e.key === '1') setView('MKT');
        else if (e.key === '2') setView('RPT');
        else if (e.key === '3') setView('BOOK');
        else if (e.key === '4') setView('ENG');
        else if (e.key === '5') setView('DOC');
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [cmdOpen]);

  const sendInit = () => {
    setRunning(false);
    const wasmUrl = new URL('lobsim_wasm.wasm', window.location.href).href;
    workerRef.current?.postMessage({ type: 'init', seed, stratId, paramA, paramB, wasmUrl } satisfies WorkerRequest);
  };

  const stepOnce = () => {
    workerRef.current?.postMessage({ type: 'step', nSteps: speed } satisfies WorkerRequest);
  };

  const submitManualOrder = () => {
    workerRef.current?.postMessage({
      type: 'submit',
      side: ordSide,
      orderType: ordType,
      price: ordPx,
      qty: ordQty,
    } satisfies WorkerRequest);
  };

  const bestBid = snap?.bids[0]?.[0] ?? 0;
  const bestAsk = snap?.asks[0]?.[0] ?? 0;
  const spread = bestBid > 0 && bestAsk > 0 ? bestAsk - bestBid : 0;

  const activeRpt = reports[selectedRptIdx] ?? null;

  const exportCsv = () => {
    if (!snap) return;
    const rows = ['ts,px,qty,side', ...snap.trades.map((t) => `${t.ts},${t.px},${t.qty},${t.side}`)];
    const blob = new Blob([rows.join('\n')], { type: 'text/csv' });
    const a = document.createElement('a');
    a.href = URL.createObjectURL(blob);
    a.download = `lobsim_trades_seed${seed}.csv`;
    a.click();
  };

  const runCommand = () => {
    const c = cmdText.trim().toUpperCase();
    if (c === 'MKT' || c === 'RPT' || c === 'BOOK' || c === 'ENG' || c === 'DOC') setView(c);
    else if (c === 'START') setRunning(true);
    else if (c === 'PAUSE' || c === 'STOP') setRunning(false);
    else if (c === 'RESET') sendInit();
    else if (c === 'THEME') setTheme((t) => (t === 'dark' ? 'light' : 'dark'));
    setCmdOpen(false);
  };

  const maxBidCum = useMemo(() => (snap?.bids ?? []).reduce((a, [, q]) => a + q, 1), [snap]);
  const maxAskCum = useMemo(() => (snap?.asks ?? []).reduce((a, [, q]) => a + q, 1), [snap]);

  return (
    <div className="terminal-shell">
      <header className="topbar">
        <span className="wordmark">LOBSIM</span>
        <span className="tb-sep" />
        <span className="tb-meta">SIM-EQ1</span>
        <span className="badge">{view === 'RPT' ? 'REPLAY/RPT' : 'SIM'}</span>
        <span className="tb-meta">STEP {snap?.cursor ?? 0}</span>
        <span className="tb-meta">HASH {snap?.state_hash ?? '0x0'}</span>
        <div className="tb-right">
          <span className="tb-meta">{workerErr ? `ERR: ${workerErr}` : running ? 'WASM: RUN' : 'WASM: IDLE'}</span>
          <button type="button" onClick={() => setCmdOpen(true)} title="Command bar (/)">
            CMD /
          </button>
          <button type="button" onClick={() => setHelpOpen((v) => !v)} title="Shortcuts (?)">
            ?
          </button>
          <button
            type="button"
            onClick={() => setTheme((t) => (t === 'dark' ? 'light' : 'dark'))}
            aria-label="Toggle theme"
          >
            {theme === 'dark' ? 'LIGHT' : 'DARK'}
          </button>
        </div>
      </header>

      <div className="body-row">
        <nav className="rail" aria-label="Primary views">
          {(['MKT', 'RPT', 'BOOK', 'ENG', 'DOC'] as ViewId[]).map((v) => (
            <button
              key={v}
              type="button"
              className={`rail-btn${view === v ? ' is-active' : ''}`}
              onClick={() => setView(v)}
            >
              {v}
            </button>
          ))}
        </nav>

        <main className="main-area">
          {view === 'MKT' && (
            <>
              <div className="ctrl-strip">
                <span className="ctrl-label">Strategy</span>
                <select value={stratId} onChange={(e) => setStratId(Number(e.target.value))}>
                  <option value={0}>Avellaneda-Stoikov MM</option>
                  <option value={1}>OFI Momentum</option>
                  <option value={2}>TWAP Execution</option>
                </select>
                <span className="ctrl-label">Seed</span>
                <input
                  type="number"
                  value={seed}
                  min={1}
                  max={999999}
                  style={{ width: 72 }}
                  onChange={(e) => setSeed(Number(e.target.value) || 42)}
                />
                <span className="ctrl-label">P1</span>
                <input
                  type="number"
                  step={0.5}
                  value={paramA}
                  min={1}
                  max={100}
                  style={{ width: 60 }}
                  onChange={(e) => setParamA(Number(e.target.value) || 1)}
                />
                <span className="ctrl-label">P2</span>
                <input
                  type="number"
                  step={0.05}
                  value={paramB}
                  min={0}
                  max={50}
                  style={{ width: 60 }}
                  onChange={(e) => setParamB(Number(e.target.value) || 0)}
                />
                <span className="ctrl-label">Speed</span>
                <select value={speed} onChange={(e) => setSpeed(Number(e.target.value))}>
                  <option value={1}>1x</option>
                  <option value={10}>10x</option>
                  <option value={100}>MAX</option>
                </select>
                <button type="button" className={running ? 'btn-active' : ''} onClick={() => setRunning((r) => !r)}>
                  {running ? 'PAUSE' : 'START'}
                </button>
                <button type="button" onClick={stepOnce} disabled={running}>
                  STEP
                </button>
                <button type="button" onClick={sendInit}>
                  RESET
                </button>
              </div>

              <div className="mkt-grid">
                <section className="panel">
                  <div className="panel-head">
                    <span>Order Book Ladder</span>
                    <span>DEPTH {snap?.active_orders ?? 0}</span>
                  </div>
                  <div className="panel-body">
                    <table className="term-table">
                      <thead>
                        <tr>
                          <th className="num">Qty</th>
                          <th className="num">Px</th>
                          <th>Side</th>
                        </tr>
                      </thead>
                      <tbody>
                        {[...(snap?.asks ?? [])].reverse().map(([px, qty]) => (
                          <tr key={`a-${px}`} className="ask-row">
                            <td className="num">{formatQty(qty)}</td>
                            <td className="num down">{formatPrice(px)}</td>
                            <td className="down">
                              S ({((qty / maxAskCum) * 100).toFixed(0)}%)
                            </td>
                          </tr>
                        ))}
                        <tr className="spread-row">
                          <td colSpan={3}>
                            MID {snap?.mid.toFixed(1) ?? '—'} | SPREAD {spread}
                          </td>
                        </tr>
                        {(snap?.bids ?? []).map(([px, qty]) => (
                          <tr key={`b-${px}`} className="bid-row">
                            <td className="num">{formatQty(qty)}</td>
                            <td className="num up">{formatPrice(px)}</td>
                            <td className="up">
                              B ({((qty / maxBidCum) * 100).toFixed(0)}%)
                            </td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                </section>

                <section className="panel">
                  <div className="panel-head">
                    <span>Equity Curve (Simulated Ticks)</span>
                    <span>{formatSigned(snap?.equity ?? 0)}</span>
                  </div>
                  <div className="panel-body" style={{ overflow: 'hidden' }}>
                    <EquityChart values={snap?.equity_curve ?? []} label="Equity curve" />
                  </div>
                </section>

                <section className="panel">
                  <div className="panel-head">
                    <span>Time &amp; Sales</span>
                    <div style={{ display: 'flex', gap: 4 }}>
                      <button type="button" style={{ height: 18 }} onClick={() => setTapePaused((p) => !p)}>
                        {tapePaused ? 'RESUME' : 'PAUSE'}
                      </button>
                      <button type="button" style={{ height: 18 }} onClick={exportCsv}>
                        CSV
                      </button>
                    </div>
                  </div>
                  <div className="panel-body">
                    <table className="term-table">
                      <thead>
                        <tr>
                          <th>Time</th>
                          <th className="num">Px</th>
                          <th className="num">Qty</th>
                          <th>S</th>
                        </tr>
                      </thead>
                      <tbody>
                        {(!tapePaused ? snap?.trades ?? [] : []).map((t, idx) => (
                          <tr key={`${t.ts}-${idx}`}>
                            <td>{formatNsTime(t.ts)}</td>
                            <td className={`num ${t.side === 'B' ? 'up' : 'down'}`}>{formatPrice(t.px)}</td>
                            <td className="num">{formatQty(t.qty)}</td>
                            <td className={t.side === 'B' ? 'up' : 'down'}>{t.side}</td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                </section>

                <section className="panel pos-strip">
                  <div>
                    <div className="panel-head">
                      <span>Position &amp; Risk</span>
                      <span>LIMIT 100</span>
                    </div>
                    <div className="kpi-row">
                      <div className="kpi-item">
                        <span className="kpi-lbl">Pos</span>
                        <span className={(snap?.pos ?? 0) >= 0 ? 'up' : 'down'}>
                          {formatSigned(snap?.pos ?? 0, 0)}
                        </span>
                      </div>
                      <div className="kpi-item">
                        <span className="kpi-lbl">Net PnL</span>
                        <span className={(snap?.equity ?? 0) >= 0 ? 'up' : 'down'}>
                          {formatSigned(snap?.equity ?? 0)}
                        </span>
                      </div>
                      <div className="kpi-item">
                        <span className="kpi-lbl">Fees</span>
                        <span>{formatSigned(-(snap?.fees ?? 0))}</span>
                      </div>
                    </div>
                  </div>
                  <div style={{ borderLeft: '1px solid var(--line)' }}>
                    <div className="panel-head">
                      <span>Engine Events</span>
                    </div>
                    <div className="panel-body" style={{ padding: '4px 8px', fontSize: 11, color: 'var(--text-1)' }}>
                      {(snap?.events ?? []).slice(0, 6).map((ev, i) => (
                        <div key={i}>{ev}</div>
                      ))}
                    </div>
                  </div>
                </section>
              </div>

              <footer className="telemetry-strip">
                <span>BROWSER TIMING (WORKER): {opLatMs.toFixed(2)} ms/batch</span>
                <span>ACTIVE ORDERS: {snap?.active_orders ?? 0}</span>
                <span>SEED: {seed}</span>
                <span>STATE HASH: {snap?.state_hash ?? '0x0'}</span>
              </footer>
            </>
          )}

          {view === 'RPT' && (
            <div className="rpt-grid">
              <section className="panel">
                <div className="panel-head">
                  <span>Precomputed Backtest Reports</span>
                </div>
                <div className="panel-body">
                  {rptError && <div style={{ padding: 8, color: 'var(--down)' }}>{rptError}</div>}
                  <table className="term-table">
                    <thead>
                      <tr>
                        <th>Strategy</th>
                        <th className="num">PnL</th>
                        <th className="num">Sharpe</th>
                      </tr>
                    </thead>
                    <tbody>
                      {reports.map((r, idx) => (
                        <tr
                          key={r.strategy}
                          onClick={() => setSelectedRptIdx(idx)}
                          style={{
                            cursor: 'pointer',
                            background: idx === selectedRptIdx ? 'var(--bg-2)' : undefined,
                          }}
                        >
                          <td>{r.strategy}</td>
                          <td className={`num ${r.total_pnl >= 0 ? 'up' : 'down'}`}>{formatSigned(r.total_pnl)}</td>
                          <td className={`num ${r.sharpe >= 0 ? 'up' : 'down'}`}>{formatSigned(r.sharpe, 3)}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </section>

              <section className="panel">
                <div className="panel-head">
                  <span>{activeRpt ? `${activeRpt.strategy} (${activeRpt.mode})` : 'Select Report'}</span>
                  <span>{activeRpt ? `SEED ${activeRpt.seed}` : ''}</span>
                </div>
                <div className="panel-body" style={{ padding: 12 }}>
                  {activeRpt && (
                    <>
                      <div className="kpi-row">
                        <div className="kpi-item">
                          <span className="kpi-lbl">Sharpe (95% CI)</span>
                          <span>
                            {formatSigned(activeRpt.sharpe, 3)} [{formatSigned(activeRpt.sharpe_ci_low, 3)},{' '}
                            {formatSigned(activeRpt.sharpe_ci_high, 3)}]
                          </span>
                        </div>
                        <div className="kpi-item">
                          <span className="kpi-lbl">Sortino</span>
                          <span>{formatSigned(activeRpt.sortino, 3)}</span>
                        </div>
                        <div className="kpi-item">
                          <span className="kpi-lbl">Max DD</span>
                          <span className="down">-{formatPrice(activeRpt.max_drawdown, 2)}</span>
                        </div>
                        <div className="kpi-item">
                          <span className="kpi-lbl">Turnover</span>
                          <span>{formatQty(activeRpt.turnover)} lots</span>
                        </div>
                      </div>
                      <div style={{ height: 180, marginTop: 8, border: '1px solid var(--line)' }}>
                        <EquityChart values={activeRpt.equity_curve} label="Report equity" />
                      </div>
                      <div style={{ marginTop: 12 }}>
                        <div className="panel-head">
                          <span>Fee x Latency Sensitivity (Net PnL)</span>
                        </div>
                        <table className="term-table">
                          <thead>
                            <tr>
                              <th className="num">Taker Fee (bps)</th>
                              <th className="num">Latency (ns)</th>
                              <th className="num">Net PnL</th>
                            </tr>
                          </thead>
                          <tbody>
                            {activeRpt.sensitivity_grid.map((cell, i) => (
                              <tr key={i}>
                                <td className="num">{cell.fee_bps.toFixed(2)}</td>
                                <td className="num">{formatQty(cell.latency_ns)}</td>
                                <td className={`num ${cell.net_pnl >= 0 ? 'up' : 'down'}`}>
                                  {formatSigned(cell.net_pnl)}
                                </td>
                              </tr>
                            ))}
                          </tbody>
                        </table>
                      </div>
                    </>
                  )}
                </div>
              </section>
            </div>
          )}

          {view === 'BOOK' && (
            <div className="mkt-grid">
              <section className="panel">
                <div className="panel-head">
                  <span>Manual Order Ticket</span>
                </div>
                <div style={{ padding: 12, display: 'flex', flexDirection: 'column', gap: 8 }}>
                  <label className="ctrl-label">Side</label>
                  <select value={ordSide} onChange={(e) => setOrdSide(Number(e.target.value) as 0 | 1)}>
                    <option value={0}>Bid (Buy)</option>
                    <option value={1}>Ask (Sell)</option>
                  </select>
                  <label className="ctrl-label">Order Type</label>
                  <select value={ordType} onChange={(e) => setOrdType(Number(e.target.value))}>
                    <option value={0}>Limit (GTC)</option>
                    <option value={1}>Market</option>
                    <option value={2}>IOC</option>
                    <option value={3}>FOK</option>
                    <option value={4}>PostOnly</option>
                  </select>
                  <label className="ctrl-label">Price (Ticks)</label>
                  <input type="number" value={ordPx} onChange={(e) => setOrdPx(Number(e.target.value))} />
                  <label className="ctrl-label">Qty (Lots)</label>
                  <input type="number" value={ordQty} onChange={(e) => setOrdQty(Number(e.target.value))} />
                  <button type="button" className="btn-active" onClick={submitManualOrder}>
                    SUBMIT ORDER
                  </button>
                </div>
              </section>

              <section className="panel">
                <div className="panel-head">
                  <span>Book Snapshot</span>
                </div>
                <div className="panel-body">
                  <table className="term-table">
                    <thead>
                      <tr>
                        <th className="num">Qty</th>
                        <th className="num">Px</th>
                        <th>Side</th>
                      </tr>
                    </thead>
                    <tbody>
                      {[...(snap?.asks ?? [])].reverse().map(([p, q]) => (
                        <tr key={`ba-${p}`} className="ask-row">
                          <td className="num">{formatQty(q)}</td>
                          <td className="num down">{formatPrice(p)}</td>
                          <td className="down">S</td>
                        </tr>
                      ))}
                      {(snap?.bids ?? []).map(([p, q]) => (
                        <tr key={`bb-${p}`} className="bid-row">
                          <td className="num">{formatQty(q)}</td>
                          <td className="num up">{formatPrice(p)}</td>
                          <td className="up">B</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </section>

              <section className="panel">
                <div className="panel-head">
                  <span>Engine Event Log</span>
                </div>
                <div className="panel-body" style={{ padding: 8, fontSize: 11 }}>
                  {(snap?.events ?? []).map((ev, i) => (
                    <div key={i} style={{ borderBottom: '1px solid var(--line)', padding: '2px 0' }}>
                      {ev}
                    </div>
                  ))}
                </div>
              </section>
            </div>
          )}

          {view === 'ENG' && (
            <div className="doc-pane">
              <h2>Matching Engine Architecture (crates/lob)</h2>
              <p>
                Single-threaded, zero-allocation price-time priority (FIFO) matching engine compiled to both native
                x86_64 and WebAssembly (`wasm32-unknown-unknown`, 98.4 KB).
              </p>
              <h2>Native Benchmarks (Intel Core i9-12900H, rustc 1.100.1)</h2>
              <p>
                Measured via `cargo run --release -p lobsim-cli -- bench` (95,000 ops, 5,000 warmup, 45/40/10/5 mix):
                10,625,329 msgs/s | p50 = 100 ns | p99 = 200 ns | p99.9 = 300 ns | 56 bytes/OrderNode.
              </p>
              <h2>WASM Throughput (Node v24.19.0)</h2>
              <p>310,540 simulation steps/s (including full JSON snapshot serialization across linear memory).</p>
            </div>
          )}

          {view === 'DOC' && (
            <div className="doc-pane">
              <h2>Disclaimers (Simulation Only)</h2>
              <p>
                SIMULATION ONLY. LobSim connects to no brokerages, places no real orders, and provides no financial
                advice. Synthetic order flow uses stationary Poisson arrivals and lognormal sizes and does not capture
                real intraday volatility clustering or institutional order-splitting autocorrelation.
              </p>
              <h2>Keyboard Shortcuts</h2>
              <p>1-5: Switch views (MKT, RPT, BOOK, ENG, DOC) | / or Ctrl+K: Command bar | ?: Shortcuts | Esc: Close</p>
            </div>
          )}
        </main>
      </div>

      {cmdOpen && (
        <div className="overlay-box" role="dialog" aria-label="Command bar">
          <input
            autoFocus
            style={{ width: '100%' }}
            placeholder="MKT | RPT | BOOK | ENG | DOC | START | PAUSE | RESET | THEME"
            value={cmdText}
            onChange={(e) => setCmdText(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter') runCommand();
            }}
          />
        </div>
      )}

      {helpOpen && (
        <div className="overlay-box" role="dialog" aria-label="Keyboard shortcuts">
          <div style={{ marginBottom: 6, color: 'var(--accent)' }}>KEYBOARD SHORTCUTS</div>
          <div>1-5 : Switch MKT / RPT / BOOK / ENG / DOC</div>
          <div>/ or Ctrl+K : Open command bar</div>
          <div>? : Toggle this overlay</div>
          <div>Esc : Close overlay</div>
        </div>
      )}
    </div>
  );
}
