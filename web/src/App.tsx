import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { DepthLadder } from './components/DepthLadder';
import { DocView, EngView } from './components/EngDocViews';
import { EquityChart } from './components/EquityChart';
import { LiquidityHeatmap } from './components/LiquidityHeatmap';
import { RptView } from './components/RptView';
import {
  BacktestReportSchema,
  STRATEGIES,
  type BacktestReport,
  type BenchResult,
  type HeatmapColumn,
  type SimSnapshot,
  type WorkerRequest,
  type WorkerResponse,
} from './types/sim';
import { formatNsTime, formatPrice, formatQty, formatSigned } from './utils/format';

type ViewId = 'MKT' | 'RPT' | 'BOOK' | 'ENG' | 'DOC';
type BlotterTab = 'BLOTTER' | 'EVENTS';
type EventScope = 'OWN' | 'ALL';

const NAV_ITEMS: Array<{ id: ViewId; num: string }> = [
  { id: 'MKT', num: '01' },
  { id: 'RPT', num: '02' },
  { id: 'BOOK', num: '03' },
  { id: 'ENG', num: '04' },
  { id: 'DOC', num: '05' },
];

const REPORT_FILES = [
  'reports/avellaneda_stoikov_mm_42.json',
  'reports/ofi_momentum_42.json',
  'reports/twap_execution_42.json',
];

function fmtStepTiming(ms: number, batchSteps: number): string {
  if (batchSteps <= 0) return '—';
  if (ms <= 0) return `<0.1 ms / ${batchSteps}st (timer floor)`;
  const perStepUs = (ms * 1_000) / batchSteps;
  const totalStr = ms < 1 ? `${(ms * 1_000).toFixed(0)} µs` : `${ms.toFixed(2)} ms`;
  const perStr = perStepUs < 1 ? `${(perStepUs * 1_000).toFixed(0)} ns` : `${perStepUs.toFixed(1)} µs`;
  return `${totalStr} / ${batchSteps}st (${perStr}/st)`;
}

function statusChipClass(status: string): string {
  if (status === 'FILLED' || status === 'RESTING' || status === 'PARTIAL') return 'status-chip is-up';
  if (status === 'REJECT' || status === 'RISK_REJECT') return 'status-chip is-down';
  return 'status-chip';
}

function parseStrictIntRange(raw: string, min: bigint, max: bigint, label: string): { ok: true; value: number } | { ok: false; error: string } {
  const s = raw.trim();
  if (!/^\d+$/.test(s)) {
    return { ok: false, error: `${label} must be a whole non-negative integer.` };
  }
  const big = BigInt(s);
  if (big < min || big > max) {
    return {
      ok: false,
      error: `${label} must be between ${min.toString()} and ${max.toString()} (got ${s}).`,
    };
  }
  return { ok: true, value: Number(big) };
}

function fmtBlotterPx(px: number, ordType: string): string {
  if (px <= 0) return ordType === 'MKT' ? 'MKT' : '—';
  return Number.isInteger(px) ? formatPrice(px, 0) : formatPrice(px, 1);
}

export function App() {
  const [theme, setTheme] = useState<'dark' | 'light'>(() => {
    const saved = localStorage.getItem('lobsim_theme');
    if (saved === 'light' || saved === 'dark') return saved;
    return 'dark';
  });
  const [view, setView] = useState<ViewId>('MKT');
  const [snap, setSnap] = useState<SimSnapshot | null>(null);
  const [heatmapCols, setHeatmapCols] = useState<HeatmapColumn[]>([]);
  const [initLatMs, setInitLatMs] = useState<number>(0);
  const [lastStepMs, setLastStepMs] = useState<number>(0);
  const [lastBatchSteps, setLastBatchSteps] = useState<number>(0);
  const [running, setRunning] = useState<boolean>(false);
  const [speed, setSpeed] = useState<number>(10);
  const [stratId, setStratId] = useState<number>(0);
  const [seed, setSeed] = useState<number>(42);
  const [paramA, setParamA] = useState<number>(STRATEGIES[0].paramA.defaultValue);
  const [paramB, setParamB] = useState<number>(STRATEGIES[0].paramB.defaultValue);
  const [seedInput, setSeedInput] = useState<string>('42');
  const [paramAInput, setParamAInput] = useState<string>(String(STRATEGIES[0].paramA.defaultValue));
  const [paramBInput, setParamBInput] = useState<string>(String(STRATEGIES[0].paramB.defaultValue));
  const [paramErr, setParamErr] = useState<{ field: 'seed' | 'a' | 'b'; message: string } | null>(null);

  const [tapePaused, setTapePaused] = useState<boolean>(false);
  const [frozenTrades, setFrozenTrades] = useState<SimSnapshot['trades']>([]);
  const [blotterTab, setBlotterTab] = useState<BlotterTab>('BLOTTER');
  const [eventScope, setEventScope] = useState<EventScope>('OWN');

  const [workerErr, setWorkerErr] = useState<string>('');
  const [ticketErr, setTicketErr] = useState<string>('');
  const [ticketNote, setTicketNote] = useState<string>('');
  const [notice, setNotice] = useState<{ text: string; tone: 'up' | 'down' } | null>(null);
  const [wasmBytes, setWasmBytes] = useState<number | null>(null);

  // BOOK playground order ticket state
  const [ordSide, setOrdSide] = useState<0 | 1>(0);
  const [ordType, setOrdType] = useState<number>(0);
  const [ordPx, setOrdPx] = useState<string>('10000');
  const [ordQty, setOrdQty] = useState<string>('5');

  // RPT precomputed JSON reports
  const [reports, setReports] = useState<BacktestReport[]>([]);
  const [selectedRptIdx, setSelectedRptIdx] = useState<number>(0);
  const [rptError, setRptError] = useState<string>('');

  // ENG live browser benchmark
  const [benchResult, setBenchResult] = useState<BenchResult | null>(null);
  const [benchRunning, setBenchRunning] = useState<boolean>(false);

  // Keyboard overlays
  const [cmdOpen, setCmdOpen] = useState<boolean>(false);
  const [cmdText, setCmdText] = useState<string>('');
  const [helpOpen, setHelpOpen] = useState<boolean>(false);

  const workerRef = useRef<Worker | null>(null);
  const stratMeta = STRATEGIES[stratId] ?? STRATEGIES[0];

  const getWasmUrl = () => new URL('lobsim_wasm.wasm', window.location.href).href;

  const postInit = useCallback(
    (nextSeed: number, nextStratId: number, nextA: number, nextB: number) => {
      setRunning(false);
      setTapePaused(false);
      setFrozenTrades([]);
      workerRef.current?.postMessage({
        type: 'init',
        seed: nextSeed,
        stratId: nextStratId,
        paramA: nextA,
        paramB: nextB,
        wasmUrl: getWasmUrl(),
      } satisfies WorkerRequest);
    },
    [],
  );

  useEffect(() => {
    document.documentElement.setAttribute('data-theme', theme);
    localStorage.setItem('lobsim_theme', theme);
  }, [theme]);

  useEffect(() => {
    const w = new Worker(new URL('./worker/simWorker.ts', import.meta.url), { type: 'module' });
    workerRef.current = w;
    w.onmessage = (e: MessageEvent<WorkerResponse>) => {
      if (e.data.type === 'snapshot') {
        const nextSnap = e.data.data;
        setSnap(nextSnap);
        setWorkerErr('');
        const col: HeatmapColumn = {
          cursor: nextSnap.total_steps,
          mid: nextSnap.two_sided ? nextSnap.mid : null,
          bids: nextSnap.bids,
          asks: nextSnap.asks,
        };
        if (e.data.kind === 'init') {
          setInitLatMs(e.data.opLatencyMs);
          setLastStepMs(0);
          setLastBatchSteps(0);
          setHeatmapCols([col]);
        } else if (e.data.kind === 'step') {
          setLastStepMs(e.data.opLatencyMs);
          setLastBatchSteps(e.data.batchSteps);
          setHeatmapCols((prev) => [...prev.slice(-71), col]);
        } else {
          setHeatmapCols((prev) => (prev.length === 0 ? [col] : [...prev.slice(0, -1), col]));
          if (e.data.kind === 'submit' || e.data.kind === 'cancel' || e.data.kind === 'cancelAllManual') {
            const latest = nextSnap.blotter[0];
            if (latest) {
              const isErr = latest.status === 'REJECT' || latest.status === 'RISK_REJECT';
              setNotice({
                text: `${latest.role} #${latest.id} ${latest.status}: ${latest.detail}`,
                tone: isErr ? 'down' : 'up',
              });
            }
          }
        }
      } else if (e.data.type === 'bench') {
        setBenchResult(e.data.result);
        setBenchRunning(false);
        setNotice({
          text: `Browser WASM bench (${e.data.result.trials}×500k): ${Math.round(e.data.result.medianMsgsPerSec).toLocaleString('en-US')} msgs/s median`,
          tone: 'up',
        });
      } else if (e.data.type === 'error') {
        setWorkerErr(e.data.message);
        setBenchRunning(false);
      }
    };

    const url = getWasmUrl();
    fetch(url, { method: 'HEAD' })
      .then((resp) => {
        const len = Number(resp.headers.get('content-length'));
        if (Number.isFinite(len) && len > 0) setWasmBytes(len);
      })
      .catch(() => {
        // Optional metadata only
      });

    w.postMessage({
      type: 'init',
      seed: 42,
      stratId: 0,
      paramA: STRATEGIES[0].paramA.defaultValue,
      paramB: STRATEGIES[0].paramB.defaultValue,
      wasmUrl: url,
    } satisfies WorkerRequest);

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
    }, 34);
    return () => window.clearInterval(timer);
  }, [running, speed]);

  const runBench = useCallback(() => {
    setBenchRunning(true);
    setView('ENG');
    workerRef.current?.postMessage({
      type: 'bench',
      nOps: 500_000,
      trials: 3,
      wasmUrl: getWasmUrl(),
    } satisfies WorkerRequest);
  }, []);

  const stepOnce = useCallback(() => {
    workerRef.current?.postMessage({ type: 'step', nSteps: speed } satisfies WorkerRequest);
  }, [speed]);

  const sendInit = useCallback(() => {
    setParamErr(null);
    postInit(seed, stratId, paramA, paramB);
  }, [postInit, seed, stratId, paramA, paramB]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const tag = document.activeElement?.tagName;
      const typing = tag === 'INPUT' || tag === 'SELECT' || tag === 'TEXTAREA';
      if ((e.key === '/' || (e.ctrlKey && e.key.toLowerCase() === 'k')) && !cmdOpen) {
        e.preventDefault();
        setCmdOpen(true);
        setCmdText('');
      } else if (e.key === '?' && !typing) {
        setHelpOpen((v) => !v);
      } else if (e.key === 'Escape') {
        setCmdOpen(false);
        setHelpOpen(false);
      } else if (!typing) {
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

  const handleStrategyChange = (nextId: number) => {
    const meta = STRATEGIES[nextId] ?? STRATEGIES[0];
    setStratId(nextId);
    setParamA(meta.paramA.defaultValue);
    setParamB(meta.paramB.defaultValue);
    setParamAInput(String(meta.paramA.defaultValue));
    setParamBInput(String(meta.paramB.defaultValue));
    setParamErr(null);
    postInit(seed, nextId, meta.paramA.defaultValue, meta.paramB.defaultValue);
  };

  const commitSeed = (raw: string) => {
    setSeedInput(raw);
    const parsed = parseStrictIntRange(raw, 1n, 999_999n, 'Seed');
    if (!parsed.ok) {
      setParamErr({ field: 'seed', message: `${parsed.error} Keeping active seed ${seed}.` });
      return;
    }
    setParamErr(null);
    setSeed(parsed.value);
    postInit(parsed.value, stratId, paramA, paramB);
  };

  const commitParamA = (raw: string) => {
    setParamAInput(raw);
    const meta = stratMeta.paramA;
    const num = Number(raw);
    if (raw.trim() === '' || !Number.isFinite(num) || num < meta.min || num > meta.max) {
      setParamErr({
        field: 'a',
        message: `${meta.label} must be ${meta.min}–${meta.max} ${meta.unit}. Keeping active ${paramA}.`,
      });
      return;
    }
    setParamErr(null);
    setParamA(num);
    postInit(seed, stratId, num, paramB);
  };

  const commitParamB = (raw: string) => {
    setParamBInput(raw);
    const meta = stratMeta.paramB;
    const num = Number(raw);
    if (raw.trim() === '' || !Number.isFinite(num) || num < meta.min || num > meta.max) {
      setParamErr({
        field: 'b',
        message: `${meta.label} must be ${meta.min}–${meta.max} ${meta.unit}. Keeping active ${paramB}.`,
      });
      return;
    }
    setParamErr(null);
    setParamB(num);
    postInit(seed, stratId, paramA, num);
  };

  const submitManualOrder = () => {
    setTicketErr('');
    const maxQty = BigInt(snap?.max_manual_qty ?? 10_000);
    const qtyRes = parseStrictIntRange(ordQty, 1n, maxQty, 'Qty');
    if (!qtyRes.ok) {
      setTicketErr(qtyRes.error);
      return;
    }
    let priceVal = 0;
    if (ordType !== 1) {
      const pxRes = parseStrictIntRange(ordPx, 9_000n, 11_000n, 'Price');
      if (!pxRes.ok) {
        setTicketErr(pxRes.error);
        return;
      }
      priceVal = pxRes.value;
    }
    workerRef.current?.postMessage({
      type: 'submit',
      side: ordSide,
      orderType: ordType,
      price: priceVal,
      qty: qtyRes.value,
    } satisfies WorkerRequest);
  };

  const cancelOrder = (orderId: number) => {
    workerRef.current?.postMessage({ type: 'cancel', orderId } satisfies WorkerRequest);
  };

  const cancelAllManual = () => {
    workerRef.current?.postMessage({ type: 'cancelAllManual' } satisfies WorkerRequest);
  };

  const handleSelectPrice = (px: number, side: 0 | 1) => {
    setOrdPx(String(px));
    setOrdSide(side);
    setTicketErr('');
    setTicketNote(`Prefilled ${side === 0 ? 'BUY' : 'SELL'} @ ${formatPrice(px)} from ladder`);
    if (view !== 'BOOK') setView('BOOK');
  };

  const toggleTapePause = () => {
    if (!tapePaused) {
      setFrozenTrades(snap?.trades ?? []);
      setTapePaused(true);
    } else {
      setTapePaused(false);
    }
  };

  const bestBid = snap?.bids[0]?.[0] ?? 0;
  const bestAsk = snap?.asks[0]?.[0] ?? 0;
  const twoSided = Boolean(snap?.two_sided && bestBid > 0 && bestAsk > 0);
  const spread = twoSided ? bestAsk - bestBid : null;
  const maxPos = snap?.max_position ?? 100;
  const posPct = Math.min(100, (Math.abs(snap?.pos ?? 0) / maxPos) * 100);
  const manualOpenCount = useMemo(
    () => (snap?.open_orders ?? []).filter((o) => o.role === 'MANUAL').length,
    [snap],
  );
  const displayedTrades = tapePaused ? frozenTrades : snap?.trades ?? [];
  const maxTradeQty = useMemo(
    () => Math.max(1, ...displayedTrades.map((t) => t.qty)),
    [displayedTrades],
  );
  const visibleEvents = useMemo(
    () =>
      (snap?.events ?? []).filter((ev) => (eventScope === 'ALL' ? true : ev.owner !== 'FLOW')),
    [snap, eventScope],
  );

  const exportCsv = () => {
    if (!snap || snap.trades.length === 0) return;
    const rows = [
      'ts_ns,time,px,qty,aggressor_side',
      ...snap.trades.map((t) => `${t.ts},${formatNsTime(t.ts)},${t.px},${t.qty},${t.side}`),
    ];
    const blob = new Blob([rows.join('\n') + '\n'], { type: 'text/csv;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `lobsim_trades_seed${snap.seed}_st${snap.total_steps}.csv`;
    a.click();
    window.setTimeout(() => URL.revokeObjectURL(url), 1_000);
    setNotice({ text: `Exported ${snap.trades.length} trades to CSV.`, tone: 'up' });
  };

  const runCommand = () => {
    const c = cmdText.trim().toUpperCase();
    if (c === 'MKT' || c === 'RPT' || c === 'BOOK' || c === 'ENG' || c === 'DOC') {
      setView(c);
      setNotice(null);
    } else if (c === 'START') setRunning(true);
    else if (c === 'PAUSE' || c === 'STOP') setRunning(false);
    else if (c === 'STEP') stepOnce();
    else if (c === 'RESET') sendInit();
    else if (c === 'BENCH') runBench();
    else if (c === 'THEME') setTheme((t) => (t === 'dark' ? 'light' : 'dark'));
    setCmdOpen(false);
  };

  const committedMeta = STRATEGIES[snap?.strat_id ?? stratId] ?? STRATEGIES[0];
  const totalRejects =
    (snap?.risk_rejects ?? 0) + (snap?.exchange_rejects ?? 0) + (snap?.stp_rejects ?? 0);

  return (
    <div className="terminal-shell">
      <header className="topbar">
        <span className="wordmark">LobSim</span>
        <span className="tb-sep" />
        <span className="tb-meta" style={{ color: 'var(--text-0)', fontWeight: 600 }}>
          SIM-EQ1
        </span>
        <span className={`badge${workerErr ? ' badge-err' : ''}`}>
          {view === 'RPT' ? 'REPORT' : workerErr ? 'ERR' : 'SIM'}
        </span>
        <span className="tb-meta">
          MID{' '}
          <strong style={{ color: 'var(--text-0)' }}>
            {twoSided && snap?.mid !== null && snap?.mid !== undefined ? snap.mid.toFixed(1) : '—'}
          </strong>
        </span>
        <span className="tb-meta">SPR {spread !== null ? spread : '—'}</span>
        <span className="tb-meta">
          POS{' '}
          <strong className={(snap?.pos ?? 0) >= 0 ? 'up' : 'down'}>
            {formatSigned(snap?.pos ?? 0, 0)}
          </strong>
          /{maxPos}
        </span>
        <span className="tb-meta">STEP {snap?.total_steps ?? 0}</span>
        <span className="tb-meta" title="Resting book hash (levels + FIFO; unchanged on zero-mutation rejects)">
          BOOK HASH {snap?.book_hash ?? '0x0'}
        </span>

        <div className="tb-right">
          <a className="tb-link" href="https://dhruvkithany.github.io/lab/" title="Back to Lab">
            ← LAB
          </a>
          <a
            className="tb-link"
            href="https://github.com/DhruvKithany/LobSim"
            target="_blank"
            rel="noopener noreferrer"
          >
            GITHUB
          </a>
          <span className="tb-sep" />
          <span className="tb-meta">
            <span className={`status-dot${workerErr ? ' is-err' : running ? ' is-live' : ''}`} />
            {workerErr ? 'WASM ERR' : running ? 'RUN' : 'IDLE'}
          </span>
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

      {workerErr && (
        <div className="alert-banner" role="alert">
          <span>
            <strong>WASM ERR:</strong> {workerErr}
          </span>
          <button type="button" className="btn-xs btn-danger" onClick={() => setWorkerErr('')}>
            DISMISS
          </button>
        </div>
      )}

      {!workerErr && notice && (
        <div className={notice.tone === 'down' ? 'alert-banner' : 'notice-banner'} role="status">
          <span>{notice.text}</span>
          <button
            type="button"
            className={`btn-xs${notice.tone === 'down' ? ' btn-danger' : ''}`}
            onClick={() => setNotice(null)}
          >
            ×
          </button>
        </div>
      )}

      <div className="body-row">
        <nav className="rail" aria-label="Primary views">
          {NAV_ITEMS.map(({ id, num }) => (
            <button
              key={id}
              type="button"
              className={`rail-btn${view === id ? ' is-active' : ''}`}
              onClick={() => {
                setView(id);
                setNotice(null);
              }}
              aria-current={view === id ? 'page' : undefined}
            >
              <span className="rail-num">{num}</span>
              <span>{id}</span>
            </button>
          ))}
        </nav>

        <main className="main-area">
          {view === 'MKT' && (
            <>
              <div className="ctrl-strip">
                <div className="ctrl-group">
                  <label className="ctrl-label" htmlFor="ctl-strat">
                    Strategy
                  </label>
                  <select
                    id="ctl-strat"
                    value={stratId}
                    onChange={(e) => handleStrategyChange(Number(e.target.value))}
                    title={stratMeta.summary}
                  >
                    {STRATEGIES.map((s) => (
                      <option key={s.id} value={s.id}>
                        {s.name}
                      </option>
                    ))}
                  </select>
                </div>

                <div className="ctrl-group">
                  <label className="ctrl-label" htmlFor="ctl-seed">
                    Seed
                  </label>
                  <input
                    id="ctl-seed"
                    type="text"
                    inputMode="numeric"
                    className={paramErr?.field === 'seed' ? 'input-err' : undefined}
                    value={seedInput}
                    style={{ width: 66 }}
                    onChange={(e) => commitSeed(e.target.value)}
                  />
                </div>

                <div className="ctrl-group" title={stratMeta.paramA.desc}>
                  <label className="ctrl-label" htmlFor="ctl-pa">
                    {stratMeta.paramA.label}
                  </label>
                  <input
                    id="ctl-pa"
                    type="number"
                    className={paramErr?.field === 'a' ? 'input-err' : undefined}
                    step={stratMeta.paramA.step}
                    value={paramAInput}
                    min={stratMeta.paramA.min}
                    max={stratMeta.paramA.max}
                    style={{ width: 58 }}
                    onChange={(e) => commitParamA(e.target.value)}
                  />
                  <span className="ctrl-unit">{stratMeta.paramA.unit}</span>
                </div>

                <div className="ctrl-group" title={stratMeta.paramB.desc}>
                  <label className="ctrl-label" htmlFor="ctl-pb">
                    {stratMeta.paramB.label}
                  </label>
                  <input
                    id="ctl-pb"
                    type="number"
                    className={paramErr?.field === 'b' ? 'input-err' : undefined}
                    step={stratMeta.paramB.step}
                    value={paramBInput}
                    min={stratMeta.paramB.min}
                    max={stratMeta.paramB.max}
                    style={{ width: 58 }}
                    onChange={(e) => commitParamB(e.target.value)}
                  />
                  <span className="ctrl-unit">{stratMeta.paramB.unit}</span>
                </div>

                <div className="ctrl-group">
                  <label className="ctrl-label" htmlFor="ctl-speed">
                    Batch
                  </label>
                  <select
                    id="ctl-speed"
                    value={speed}
                    onChange={(e) => setSpeed(Number(e.target.value))}
                  >
                    <option value={1}>1 st</option>
                    <option value={10}>10 st</option>
                    <option value={100}>100 st</option>
                  </select>
                </div>

                <div className="ctrl-actions">
                  <button
                    type="button"
                    className={running ? 'btn-active' : ''}
                    onClick={() => setRunning((r) => !r)}
                  >
                    {running ? 'PAUSE' : 'START'}
                  </button>
                  <button type="button" onClick={stepOnce} disabled={running}>
                    STEP {speed}
                  </button>
                  <button type="button" onClick={sendInit}>
                    RESET
                  </button>
                </div>
              </div>

              {paramErr && (
                <div className="inline-err-bar" role="alert">
                  <span>{paramErr.message}</span>
                </div>
              )}

              <div className="mkt-grid">
                <DepthLadder snap={snap} sectionNum="01" onSelectPrice={handleSelectPrice} />

                <div className="center-stack">
                  <section className="panel">
                    <div className="panel-head">
                      <span>
                        <span className="sec-num">02</span>Price-Time Liquidity Heatmap
                      </span>
                      <span className="muted">PRICE ▲ · TIME ▶ · GREEN=BID · RED=ASK</span>
                    </div>
                    <div className="panel-body" style={{ overflow: 'hidden' }}>
                      <LiquidityHeatmap columns={heatmapCols} theme={theme} />
                    </div>
                  </section>

                  <section className="panel">
                    <div className="panel-head">
                      <span>
                        <span className="sec-num">03</span>Equity Curve (Mark-to-Market)
                      </span>
                      <span className={(snap?.equity ?? 0) >= 0 ? 'up' : 'down'}>
                        {formatSigned(snap?.equity ?? 0)}
                      </span>
                    </div>
                    <div className="panel-body" style={{ overflow: 'hidden' }}>
                      <EquityChart
                        values={snap?.equity_curve ?? []}
                        label="Equity"
                        minSpan={25}
                        xStartLabel={`st=${snap?.equity_cursors[0] ?? 0}`}
                        xEndLabel={`st=${snap?.equity_cursors[snap.equity_cursors.length - 1] ?? 0}`}
                      />
                    </div>
                  </section>
                </div>

                <section className="panel">
                  <div className="panel-head">
                    <span>
                      <span className="sec-num">04</span>Time &amp; Sales
                      {tapePaused ? ' · FROZEN' : ''}
                    </span>
                    <div style={{ display: 'flex', gap: 4 }}>
                      <button type="button" className="btn-xs" onClick={toggleTapePause}>
                        {tapePaused ? 'RESUME' : 'PAUSE'}
                      </button>
                      <button
                        type="button"
                        className="btn-xs"
                        onClick={exportCsv}
                        disabled={!snap || snap.trades.length === 0}
                      >
                        CSV
                      </button>
                    </div>
                  </div>
                  <div className="panel-body">
                    {displayedTrades.length === 0 ? (
                      <div className="empty-state-box">
                        <div className="empty-state-title">No trades printed</div>
                        <div className="empty-state-sub">Press START or STEP to match orders</div>
                      </div>
                    ) : (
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
                          {displayedTrades.map((t, idx) => (
                            <tr key={`${t.ts}-${t.px}-${idx}`}>
                              <td className="muted">{formatNsTime(t.ts)}</td>
                              <td className={`num ${t.side === 'B' ? 'up' : 'down'}`}>
                                {formatPrice(t.px)}
                              </td>
                              <td className="num tape-row-wrap">
                                <span
                                  className="tape-bar"
                                  style={{
                                    width: `${Math.min(100, (t.qty / maxTradeQty) * 100).toFixed(0)}%`,
                                    background: t.side === 'B' ? 'var(--up-tint)' : 'var(--down-tint)',
                                  }}
                                />
                                <span style={{ position: 'relative' }}>{formatQty(t.qty)}</span>
                              </td>
                              <td className={t.side === 'B' ? 'up' : 'down'}>{t.side}</td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    )}
                  </div>
                </section>

                <section className="panel pos-strip">
                  <div className="risk-panel">
                    <div className="panel-head">
                      <span>
                        <span className="sec-num">05</span>Position &amp; Risk
                      </span>
                      <span>LIMIT ±{maxPos}</span>
                    </div>
                    <div className="kpi-grid">
                      <div className="kpi-cell">
                        <div className="kpi-lbl">Net Pos</div>
                        <div className={`kpi-val ${(snap?.pos ?? 0) >= 0 ? 'up' : 'down'}`}>
                          {formatSigned(snap?.pos ?? 0, 0)}{' '}
                          <span className="dim" style={{ fontSize: 10 }}>
                            lots
                          </span>
                        </div>
                      </div>
                      <div className="kpi-cell">
                        <div className="kpi-lbl">Net PnL</div>
                        <div className={`kpi-val ${(snap?.equity ?? 0) >= 0 ? 'up' : 'down'}`}>
                          {formatSigned(snap?.equity ?? 0)}
                        </div>
                      </div>
                      <div className="kpi-cell">
                        <div className="kpi-lbl">Fees (Reb +)</div>
                        <div className={`kpi-val ${(snap?.fees ?? 0) <= 0 ? 'up' : 'down'}`}>
                          {formatSigned(-(snap?.fees ?? 0))}
                        </div>
                      </div>
                      <div className="kpi-cell" title={`Risk: ${snap?.risk_rejects ?? 0} · Exchange: ${snap?.exchange_rejects ?? 0} · STP: ${snap?.stp_rejects ?? 0}`}>
                        <div className="kpi-lbl">Rejects (R/E/S)</div>
                        <div className={`kpi-val ${totalRejects > 0 ? 'down' : ''}`} style={{ fontSize: 12 }}>
                          {snap?.risk_rejects ?? 0}/{snap?.exchange_rejects ?? 0}/{snap?.stp_rejects ?? 0}
                        </div>
                      </div>
                    </div>
                    <div className="risk-meter">
                      <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: 10 }}>
                        <span className="down">-{maxPos}</span>
                        <span className="muted">
                          OPEN +{snap?.open_bid_qty ?? 0} / -{snap?.open_ask_qty ?? 0}
                        </span>
                        <span className="up">+{maxPos}</span>
                      </div>
                      <div className="risk-track">
                        <div className="risk-center" />
                        <div
                          className="risk-fill"
                          style={{
                            left: (snap?.pos ?? 0) >= 0 ? '50%' : `${50 - posPct / 2}%`,
                            width: `${posPct / 2}%`,
                            background: (snap?.pos ?? 0) >= 0 ? 'var(--up)' : 'var(--down)',
                          }}
                        />
                      </div>
                    </div>
                  </div>

                  <div style={{ display: 'flex', flexDirection: 'column', minHeight: 0, minWidth: 0 }}>
                    <div className="panel-head">
                      <span>
                        <span className="sec-num">06</span>Order Blotter &amp; Engine Log
                      </span>
                      <div style={{ display: 'flex', gap: 4 }}>
                        <button
                          type="button"
                          className={`btn-xs${blotterTab === 'BLOTTER' ? ' btn-active' : ''}`}
                          onClick={() => setBlotterTab('BLOTTER')}
                        >
                          BLOTTER ({snap?.blotter.length ?? 0})
                        </button>
                        <button
                          type="button"
                          className={`btn-xs${blotterTab === 'EVENTS' ? ' btn-active' : ''}`}
                          onClick={() => setBlotterTab('EVENTS')}
                        >
                          EVENTS ({visibleEvents.length})
                        </button>
                        {blotterTab === 'EVENTS' && (
                          <button
                            type="button"
                            className="btn-xs"
                            onClick={() => setEventScope((s) => (s === 'OWN' ? 'ALL' : 'OWN'))}
                            title="Toggle synthetic background flow events"
                          >
                            {eventScope === 'OWN' ? 'SHOW FLOW' : 'OWN ONLY'}
                          </button>
                        )}
                      </div>
                    </div>
                    <div className="panel-body">
                      {blotterTab === 'BLOTTER' ? (
                        (snap?.blotter ?? []).length === 0 ? (
                          <div className="empty-state-box">
                            <div className="empty-state-title">No strategy or manual orders yet</div>
                            <div className="empty-state-sub">
                              Orders trigger every {snap?.strategy_interval ?? 20} steps or manually in BOOK
                            </div>
                          </div>
                        ) : (
                          <table className="term-table blotter-table">
                            <thead>
                              <tr>
                                <th>Time</th>
                                <th>ID</th>
                                <th>Own</th>
                                <th>Side</th>
                                <th>Typ</th>
                                <th className="num">Px</th>
                                <th className="num">Fill/Qty</th>
                                <th>Status</th>
                                <th>Detail</th>
                              </tr>
                            </thead>
                            <tbody>
                              {(snap?.blotter ?? []).map((b) => (
                                <tr key={b.id}>
                                  <td className="muted">{formatNsTime(b.ts)}</td>
                                  <td>#{b.id}</td>
                                  <td className="muted">{b.role === 'MANUAL' ? 'MAN' : 'STR'}</td>
                                  <td className={b.side === 'BUY' ? 'up' : b.side === 'SELL' ? 'down' : ''}>
                                    {b.side}
                                  </td>
                                  <td>{b.type}</td>
                                  <td className="num">{fmtBlotterPx(b.px, b.type)}</td>
                                  <td className="num">
                                    {b.qty > 0 ? `${formatQty(b.filled_qty)}/${formatQty(b.qty)}` : '—'}
                                  </td>
                                  <td>
                                    <span className={statusChipClass(b.status)}>{b.status}</span>
                                  </td>
                                  <td className="muted detail-cell" title={b.detail}>
                                    {b.detail}
                                  </td>
                                </tr>
                              ))}
                            </tbody>
                          </table>
                        )
                      ) : visibleEvents.length === 0 ? (
                        <div className="empty-state-box">
                          <div className="empty-state-title">No strategy or manual events</div>
                          <div className="empty-state-sub">
                            Background flow STP rejects ({snap?.flow_stp_rejects ?? 0}) hidden — click SHOW FLOW to inspect
                          </div>
                        </div>
                      ) : (
                        <table className="term-table blotter-table">
                          <thead>
                            <tr>
                              <th>Seq</th>
                              <th>Owner</th>
                              <th>Kind</th>
                              <th>Message</th>
                            </tr>
                          </thead>
                          <tbody>
                            {visibleEvents.map((ev, i) => (
                              <tr key={`${ev.seq}-${ev.owner}-${i}`}>
                                <td className="muted">{ev.seq || '—'}</td>
                                <td className="muted">{ev.owner}</td>
                                <td>
                                  <span
                                    className={`status-chip${ev.kind === 'REJECT' || ev.kind === 'RISK' || ev.kind === 'STP' ? ' is-down' : ev.kind === 'ACK' ? ' is-up' : ''}`}
                                  >
                                    {ev.kind}
                                  </span>
                                </td>
                                <td className="muted detail-cell" title={ev.msg}>
                                  {ev.msg}
                                </td>
                              </tr>
                            ))}
                          </tbody>
                        </table>
                      )}
                    </div>
                  </div>
                </section>
              </div>

              <footer className="telemetry-strip">
                <span>
                  CFG: {committedMeta.code} {committedMeta.paramA.shortLabel}={snap?.param_a ?? paramA}{' '}
                  {committedMeta.paramB.shortLabel}={snap?.param_b ?? paramB} SEED={snap?.seed ?? seed} INTV=
                  {snap?.strategy_interval ?? 20}
                </span>
                <span>INIT: {initLatMs.toFixed(1)} ms</span>
                <span>BATCH: {fmtStepTiming(lastStepMs, lastBatchSteps)}</span>
                <span>ORD: {snap?.active_orders ?? 0}</span>
                <span>SEQ: {snap?.last_seq ?? 0}</span>
                <span title="Synthetic open-loop flow cancels targeting already-filled orders">
                  STALE SKIP: {snap?.stale_cancels_skipped ?? 0}
                </span>
                <span title="Background synthetic flow self-trade prevents (TraderId 1–12)">
                  FLOW STP: {snap?.flow_stp_rejects ?? 0}
                </span>
                <span>
                  <button
                    type="button"
                    className="btn-xs"
                    onClick={runBench}
                    disabled={benchRunning}
                  >
                    {benchRunning ? 'BENCH…' : 'RUN BENCH'}
                  </button>
                </span>
              </footer>
            </>
          )}

          {view === 'RPT' && (
            <RptView
              reports={reports}
              selectedIdx={selectedRptIdx}
              onSelect={setSelectedRptIdx}
              rptError={rptError}
              onDismissError={() => setRptError('')}
            />
          )}

          {view === 'BOOK' && (
            <div className="book-grid">
              <section className="panel">
                <div className="panel-head">
                  <span>
                    <span className="sec-num">01</span>Manual Order Ticket
                  </span>
                  <span className="muted">OWNER #888</span>
                </div>
                <div className="ticket-form">
                  <div>
                    <div className="ctrl-label" style={{ marginBottom: 4 }}>
                      Side
                    </div>
                    <div className="side-toggle">
                      <button
                        type="button"
                        className={`side-btn-bid${ordSide === 0 ? ' is-on' : ''}`}
                        onClick={() => {
                          setOrdSide(0);
                          setTicketNote('');
                        }}
                      >
                        BUY (BID)
                      </button>
                      <button
                        type="button"
                        className={`side-btn-ask${ordSide === 1 ? ' is-on' : ''}`}
                        onClick={() => {
                          setOrdSide(1);
                          setTicketNote('');
                        }}
                      >
                        SELL (ASK)
                      </button>
                    </div>
                  </div>

                  <div>
                    <label className="ctrl-label" htmlFor="bk-type">
                      Order Type
                    </label>
                    <select
                      id="bk-type"
                      value={ordType}
                      style={{ width: '100%', marginTop: 4 }}
                      onChange={(e) => {
                        setOrdType(Number(e.target.value));
                        setTicketErr('');
                      }}
                    >
                      <option value={0}>Limit (GTC)</option>
                      <option value={1}>Market</option>
                      <option value={2}>IOC</option>
                      <option value={3}>FOK</option>
                      <option value={4}>PostOnly</option>
                    </select>
                  </div>

                  <div className="ticket-row-2">
                    <div>
                      <label className="ctrl-label" htmlFor="bk-px">
                        Price (Ticks)
                      </label>
                      <input
                        id="bk-px"
                        type="text"
                        inputMode="numeric"
                        disabled={ordType === 1}
                        value={ordType === 1 ? 'MKT' : ordPx}
                        style={{ width: '100%', marginTop: 4 }}
                        onChange={(e) => {
                          setOrdPx(e.target.value);
                          setTicketErr('');
                          setTicketNote('');
                        }}
                      />
                    </div>
                    <div>
                      <label className="ctrl-label" htmlFor="bk-qty">
                        Qty (Lots ≤10,000)
                      </label>
                      <input
                        id="bk-qty"
                        type="text"
                        inputMode="numeric"
                        value={ordQty}
                        style={{ width: '100%', marginTop: 4 }}
                        onChange={(e) => {
                          setOrdQty(e.target.value);
                          setTicketErr('');
                        }}
                      />
                    </div>
                  </div>

                  {ticketErr && (
                    <div className="inline-err-box" role="alert">
                      {ticketErr}
                    </div>
                  )}

                  {!ticketErr && ticketNote && <div className="inline-note-box">{ticketNote}</div>}

                  <button
                    type="button"
                    className={ordSide === 0 ? 'side-btn-bid is-on' : 'side-btn-ask is-on'}
                    style={{ height: 30 }}
                    onClick={submitManualOrder}
                  >
                    SUBMIT {ordSide === 0 ? 'BUY' : 'SELL'} {ordQty}
                    {ordType === 1 ? ' @ MKT' : ` @ ${ordPx}`}
                  </button>

                  <div style={{ display: 'flex', gap: 4 }}>
                    <button
                      type="button"
                      style={{ flex: 1 }}
                      title="Join best bid passively (sets Side=BUY and Price=Best Bid)"
                      onClick={() => {
                        if (bestBid > 0) {
                          setOrdSide(0);
                          setOrdPx(String(bestBid));
                          setTicketErr('');
                          setTicketNote(`Join best bid: Side=BUY, Px=${formatPrice(bestBid)}`);
                        }
                      }}
                      disabled={bestBid <= 0}
                    >
                      BB → BUY ({bestBid || '—'})
                    </button>
                    <button
                      type="button"
                      style={{ flex: 1 }}
                      title="Join best ask passively (sets Side=SELL and Price=Best Ask)"
                      onClick={() => {
                        if (bestAsk > 0) {
                          setOrdSide(1);
                          setOrdPx(String(bestAsk));
                          setTicketErr('');
                          setTicketNote(`Join best ask: Side=SELL, Px=${formatPrice(bestAsk)}`);
                        }
                      }}
                      disabled={bestAsk <= 0}
                    >
                      BA → SELL ({bestAsk || '—'})
                    </button>
                  </div>

                  <div className="ticket-hint">
                    <div>
                      <strong>Risk cap:</strong> ±{maxPos} lots (pos{' '}
                      <span className={(snap?.pos ?? 0) >= 0 ? 'up' : 'down'}>
                        {formatSigned(snap?.pos ?? 0, 0)}
                      </span>
                      , open +{snap?.open_bid_qty ?? 0} / -{snap?.open_ask_qty ?? 0})
                    </div>
                    <div style={{ marginTop: 4 }}>
                      Exact integer validation (1–10,000 lots). Clicking Ask prefills SELL; clicking Bid prefills BUY.
                      Manual orders (#888) match strategy quotes (#777) without STP.
                    </div>
                  </div>
                </div>
              </section>

              <DepthLadder
                snap={snap}
                sectionNum="02"
                title="Live Order Book"
                onSelectPrice={handleSelectPrice}
              />

              <section className="panel">
                <div className="panel-head">
                  <span>
                    <span className="sec-num">03</span>Open Orders ({snap?.open_orders.length ?? 0})
                  </span>
                  <button
                    type="button"
                    className="btn-xs btn-danger"
                    onClick={cancelAllManual}
                    disabled={manualOpenCount === 0}
                  >
                    CANCEL ALL MANUAL ({manualOpenCount})
                  </button>
                </div>
                <div className="panel-body">
                  {(snap?.open_orders ?? []).length === 0 ? (
                    <div className="empty-state-box">
                      <div className="empty-state-title">No resting manual or strategy orders</div>
                      <div className="empty-state-sub">
                        Submit a passive Limit or PostOnly order to rest and cancel it here
                      </div>
                    </div>
                  ) : (
                    <table className="term-table">
                      <thead>
                        <tr>
                          <th>ID</th>
                          <th>Owner</th>
                          <th>Side</th>
                          <th className="num">Px</th>
                          <th className="num">Leaves/Orig</th>
                          <th>Action</th>
                        </tr>
                      </thead>
                      <tbody>
                        {(snap?.open_orders ?? []).map((o) => (
                          <tr key={o.id}>
                            <td>#{o.id}</td>
                            <td>
                              <span className={`status-chip ${o.role === 'MANUAL' ? 'is-up' : ''}`}>
                                {o.role === 'MANUAL' ? 'MANUAL #888' : 'STRAT #777'}
                              </span>
                            </td>
                            <td className={o.side === 'BUY' ? 'up' : 'down'}>{o.side}</td>
                            <td className="num">{formatPrice(o.px)}</td>
                            <td className="num">
                              {formatQty(o.leaves_qty)}/{formatQty(o.orig_qty)}
                            </td>
                            <td>
                              <button
                                type="button"
                                className="btn-xs btn-danger"
                                onClick={() => cancelOrder(o.id)}
                              >
                                CANCEL
                              </button>
                            </td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  )}
                </div>
              </section>

              <section className="panel" style={{ gridColumn: '1 / -1' }}>
                <div className="panel-head">
                  <span>
                    <span className="sec-num">04</span>Manual &amp; Strategy Blotter
                  </span>
                  <span className="muted">
                    SEQ {snap?.last_seq ?? 0} · BOOK HASH {snap?.book_hash ?? '0x0'}
                  </span>
                </div>
                <div className="panel-body">
                  {(snap?.blotter ?? []).length === 0 ? (
                    <div className="empty-state-box">
                      <div className="empty-state-title">Blotter empty</div>
                      <div className="empty-state-sub">Submit an order above to inspect its full lifecycle</div>
                    </div>
                  ) : (
                    <table className="term-table blotter-table">
                      <thead>
                        <tr>
                          <th>Seq</th>
                          <th>Time</th>
                          <th>ID</th>
                          <th>Owner</th>
                          <th>Side</th>
                          <th>Type</th>
                          <th className="num">Px</th>
                          <th className="num">Fill/Qty</th>
                          <th>Status</th>
                          <th>Detail</th>
                        </tr>
                      </thead>
                      <tbody>
                        {(snap?.blotter ?? []).map((b) => (
                          <tr key={b.id}>
                            <td className="muted">{b.seq || '—'}</td>
                            <td className="muted">{formatNsTime(b.ts)}</td>
                            <td>#{b.id}</td>
                            <td className="muted">{b.role === 'MANUAL' ? 'MAN #888' : 'STR #777'}</td>
                            <td className={b.side === 'BUY' ? 'up' : b.side === 'SELL' ? 'down' : ''}>
                              {b.side}
                            </td>
                            <td>{b.type}</td>
                            <td className="num">{fmtBlotterPx(b.px, b.type)}</td>
                            <td className="num">
                              {b.qty > 0 ? `${formatQty(b.filled_qty)}/${formatQty(b.qty)}` : '—'}
                            </td>
                            <td>
                              <span className={statusChipClass(b.status)}>{b.status}</span>
                            </td>
                            <td className="muted detail-cell" title={b.detail}>
                              {b.detail}
                            </td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  )}
                </div>
              </section>
            </div>
          )}

          {view === 'ENG' && (
            <EngView
              benchResult={benchResult}
              benchRunning={benchRunning}
              onRunBench={runBench}
              lastStepMs={lastStepMs}
              lastBatchSteps={lastBatchSteps}
              wasmBytes={wasmBytes}
            />
          )}

          {view === 'DOC' && <DocView />}
        </main>
      </div>

      {cmdOpen && (
        <div className="overlay-box" role="dialog" aria-label="Command bar">
          <div style={{ fontSize: 10, color: 'var(--text-1)', marginBottom: 4 }}>
            COMMAND BAR (Enter to execute, Esc to close)
          </div>
          <input
            autoFocus
            style={{ width: '100%' }}
            placeholder="MKT | RPT | BOOK | ENG | DOC | START | PAUSE | STEP | RESET | BENCH | THEME"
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
          <div style={{ marginBottom: 6, color: 'var(--up)', fontWeight: 600 }}>
            KEYBOARD SHORTCUTS
          </div>
          <div>1–5 : Switch MKT / RPT / BOOK / ENG / DOC</div>
          <div>/ or Ctrl+K : Open command bar</div>
          <div>? : Toggle this overlay</div>
          <div>Esc : Close overlay</div>
        </div>
      )}
    </div>
  );
}
