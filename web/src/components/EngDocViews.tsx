import type { BenchResult } from '../types/sim';
import { formatQty } from '../utils/format';

interface EngViewProps {
  benchResult: BenchResult | null;
  benchRunning: boolean;
  onRunBench: () => void;
  lastStepMs: number;
  lastBatchSteps: number;
  wasmBytes: number | null;
}

export function EngView({
  benchResult,
  benchRunning,
  onRunBench,
  lastStepMs,
  lastBatchSteps,
  wasmBytes,
}: EngViewProps) {
  return (
    <div className="doc-pane">
      <div className="doc-inner">
        <h1 className="doc-title">Engine Architecture &amp; Benchmarks</h1>
        <div className="doc-sub">
          crates/lob (#![forbid(unsafe_code)]) · Arena + u64 Occupied Bitmap + Intrusive FIFO · Native &amp; WASM
        </div>

        <section className="doc-section">
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 8, marginBottom: 8 }}>
            <h2 style={{ margin: 0 }}>
              <span className="sec-num">01</span>Live In-Browser WASM Benchmark
            </h2>
            <button
              type="button"
              className="btn-active"
              onClick={onRunBench}
              disabled={benchRunning}
            >
              {benchRunning ? 'RUNNING 95,000 OPS…' : 'RUN BENCHMARK (95K OPS)'}
            </button>
          </div>
          <p>
            Runs the exact same deterministic 45% passive limit / 40% cancel / 10% aggressive IOC / 5% modify workload
            as <code>lobsim-cli bench</code> inside this browser&apos;s Web Worker using an isolated{' '}
            <code>OrderBook</code> (5,000 warmup ops excluded, zero JSON serialization inside the timed loop, your live
            simulation state is untouched).
          </p>

          {benchResult ? (
            <div className="doc-grid-2">
              <div className="stat-card">
                <div className="stat-card-lbl">Measured Browser Throughput</div>
                <div className="stat-card-val up">
                  {Math.round(benchResult.msgsPerSec).toLocaleString('en-US')} msgs/s
                </div>
                <div className="stat-card-sub">
                  {formatQty(benchResult.ops)} ops in {benchResult.totalMs.toFixed(1)} ms
                </div>
              </div>
              <div className="stat-card">
                <div className="stat-card-lbl">Mean Core Latency</div>
                <div className="stat-card-val">{Math.round(benchResult.meanNsPerOp)} ns/op</div>
                <div className="stat-card-sub">
                  1,000-op slice p50={benchResult.sliceP50UsPerOp.toFixed(2)} µs/op · p99=
                  {benchResult.sliceP99UsPerOp.toFixed(2)} µs/op
                </div>
              </div>
              <div className="stat-card">
                <div className="stat-card-lbl">Verification Hash</div>
                <div className="stat-card-val" style={{ fontSize: 13 }}>
                  {benchResult.hash}
                </div>
                <div className="stat-card-sub">Measured {benchResult.measuredAt}</div>
              </div>
              <div className="stat-card">
                <div className="stat-card-lbl">Last Live Worker Step</div>
                <div className="stat-card-val" style={{ fontSize: 13 }}>
                  {lastBatchSteps > 0
                    ? lastStepMs <= 0
                      ? `<0.1 ms / ${lastBatchSteps} steps (timer floor)`
                      : `${(lastStepMs * 1000).toFixed(0)} µs / ${lastBatchSteps} steps`
                    : 'Not stepped yet'}
                </div>
                <div className="stat-card-sub">Includes full JSON snapshot &amp; linear-memory copy</div>
              </div>
            </div>
          ) : (
            <div className="stat-card" style={{ marginTop: 8 }}>
              <div className="stat-card-sub">
                No browser benchmark measured yet in this session. Click <strong>RUN BENCHMARK (95K OPS)</strong> above
                (or type <code>BENCH</code> in the <code>CMD /</code> bar) to measure real throughput on this machine.
                Note: browsers coarsen <code>performance.now()</code> to ~5–100 µs for side-channel mitigation, so
                single-order nanosecond histograms are only possible in the native CLI binary.
              </div>
            </div>
          )}
        </section>

        <section className="doc-section">
          <h2>
            <span className="sec-num">02</span>Native Offline Reference Benchmark (CLI Only)
          </h2>
          <p>
            Measured offline on Windows x86_64 (<code>rustc 1.100.1</code>, <code>--release</code>,{' '}
            <code>lto=&quot;fat&quot;</code>, <code>codegen-units=1</code>, <code>panic=&quot;abort&quot;</code>), NOT
            in the browser sandbox. Expect browser WASM core throughput to be lower than native x86_64 due to sandboxed
            bounds checks and JS-worker overhead.
          </p>
          <table className="term-table" style={{ marginTop: 8 }}>
            <thead>
              <tr>
                <th>Environment</th>
                <th>Engine</th>
                <th className="num">Throughput (msgs/s)</th>
                <th className="num">p50</th>
                <th className="num">p99</th>
                <th className="num">p99.9</th>
                <th className="num">Max</th>
              </tr>
            </thead>
            <tbody>
              <tr>
                <td>Native Offline CLI (2026-12-20)</td>
                <td>OrderBook (Arena + Bitmap)</td>
                <td className="num up">6,896,001</td>
                <td className="num">100 ns</td>
                <td className="num">200 ns</td>
                <td className="num">300 ns</td>
                <td className="num">9,600 ns</td>
              </tr>
              <tr>
                <td>Native Offline CLI (2026-12-20)</td>
                <td>ReferenceBook (BTreeMap)</td>
                <td className="num">5,942,142</td>
                <td className="num muted">—</td>
                <td className="num muted">—</td>
                <td className="num muted">—</td>
                <td className="num muted">—</td>
              </tr>
              <tr>
                <td>Prior Reference Run (docs/)</td>
                <td>OrderBook (Arena + Bitmap)</td>
                <td className="num muted">10,625,329</td>
                <td className="num muted">100 ns</td>
                <td className="num muted">200 ns</td>
                <td className="num muted">300 ns</td>
                <td className="num muted">6,000 ns</td>
              </tr>
            </tbody>
          </table>
          <div className="code-block">cargo run --release -p lobsim-cli -- bench   # hash=0x592c4a48b146f694, OrderNode=56 B</div>
        </section>

        <section className="doc-section">
          <h2>
            <span className="sec-num">03</span>Data Structures &amp; Zero-Allocation Design
          </h2>
          <ul>
            <li>
              <strong>Fixed-range price ladder + u64 bitmap:</strong> Integer ticks <code>[9,000..11,000]</code> index
              directly into a dense <code>Vec&lt;PriceLevel&gt;</code>. Best bid/ask lookups use hardware{' '}
              <code>leading_zeros</code> / <code>trailing_zeros</code> scans over <code>u64</code> words instead of
              pointer-chasing tree nodes.
            </li>
            <li>
              <strong>Preallocated order arena (56 bytes/node):</strong> Orders live in a flat{' '}
              <code>Vec&lt;OrderNode&gt;</code> addressed by <code>u32</code> handles with an intrusive doubly-linked
              FIFO list per level — zero <code>Rc</code>, <code>RefCell</code>, raw pointers, or <code>unsafe</code>.
            </li>
            <li>
              <strong>Open-addressing OrderIdMap:</strong> Power-of-two linear-probing table sized at{' '}
              <code>2 × max_orders</code> with tombstone removal, eliminating hash-map resizes on the hot path.
            </li>
            <li>
              <strong>Integer money ABI:</strong> Matching and accounting use integer <code>Price(i64)</code>,{' '}
              <code>Qty(u64)</code>, and <code>i128</code> cash balances; floats appear strictly in analytics/UI
              display.
            </li>
          </ul>
        </section>

        <section className="doc-section">
          <h2>
            <span className="sec-num">04</span>Order Semantics &amp; Modify Priority Rules
          </h2>
          <table className="term-table">
            <thead>
              <tr>
                <th>Operation / Type</th>
                <th>Behavior</th>
                <th>Priority / Reject Rule</th>
              </tr>
            </thead>
            <tbody>
              <tr>
                <td>Limit (GTC)</td>
                <td>Matches crossing liquidity, rests remainder</td>
                <td>FIFO tail at limit level</td>
              </tr>
              <tr>
                <td>Market</td>
                <td>Sweeps opposite book immediately</td>
                <td>Cancels remainder; rejects if book empty</td>
              </tr>
              <tr>
                <td>IOC</td>
                <td>Fills immediately up to limit price</td>
                <td>Cancels unfilled remainder (never rests)</td>
              </tr>
              <tr>
                <td>FOK</td>
                <td>Pre-checks crossing liquidity atomically</td>
                <td>Rejects with zero book mutation if insufficient</td>
              </tr>
              <tr>
                <td>PostOnly</td>
                <td>Maker-only passive limit order</td>
                <td>Rejects (<code>PostOnlyWouldCross</code>) if crossing</td>
              </tr>
              <tr>
                <td>Modify (qty down)</td>
                <td>Same price, reduced quantity</td>
                <td>Preserves FIFO queue priority</td>
              </tr>
              <tr>
                <td>Modify (px / qty up)</td>
                <td>Cancel/replace at new price or size</td>
                <td>Loses queue priority (re-queued at tail)</td>
              </tr>
              <tr>
                <td>STP (cancel-newest)</td>
                <td>Same <code>TraderId</code> would cross itself</td>
                <td>Strategy=<code>777</code>, Manual=<code>888</code> so manual orders match strategies</td>
              </tr>
            </tbody>
          </table>
        </section>

        <section className="doc-section">
          <h2>
            <span className="sec-num">05</span>Correctness &amp; Verification Matrix
          </h2>
          <ul>
            <li>
              <strong>Differential test:</strong> 5,000 random commands (Limit, IOC, FOK, PostOnly, Market, Cancel,
              Modify) produce identical event streams across <code>OrderBook</code> and naive{' '}
              <code>BTreeMap + VecDeque</code> <code>ReferenceBook</code>.
            </li>
            <li>
              <strong>Zero-alloc proof:</strong> Counting global allocator test (
              <code>crates/lob/tests/zero_alloc.rs</code>) verifies <code>ALLOC_COUNT == 0</code> over 5,000 orders and
              cancellations.
            </li>
            <li>
              <strong>Binary codec &amp; fuzz smoke:</strong> <code>LOB1</code> encoder/decoder rejects truncated and
              bad-magic frames without panicking.
            </li>
            <li>
              <strong>Deterministic replay &amp; backtest checks:</strong> Same seed guarantees identical FNV-1a{' '}
              <code>state_hash</code>, PnL, fills, and bounded <code>fill_rate ∈ [0, 1]</code>.
            </li>
          </ul>
        </section>

        <section className="doc-section">
          <h2>
            <span className="sec-num">06</span>Crate Layout &amp; Artifact Footprint
          </h2>
          <table className="term-table">
            <thead>
              <tr>
                <th>Module</th>
                <th>Responsibility</th>
              </tr>
            </thead>
            <tbody>
              <tr>
                <td>crates/lob</td>
                <td>
                  Zero-dep matching engine (<code>#![forbid(unsafe_code)]</code>), binary <code>LOB1</code> codec,
                  differential oracle
                </td>
              </tr>
              <tr>
                <td>crates/flow</td>
                <td>Seeded SplitMix64 Poisson/Lognormal/Pareto synthetic flow + LOBSTER CSV loader</td>
              </tr>
              <tr>
                <td>crates/backtest</td>
                <td>In-flight latency queue, integer accounting, risk cap, bootstrap CI, sensitivity sweep</td>
              </tr>
              <tr>
                <td>crates/wasm</td>
                <td>
                  C-ABI WebAssembly bindings (<code>lobsim_wasm.wasm</code>
                  {wasmBytes ? `, ${(wasmBytes / 1024).toFixed(1)} KB` : ''})
                </td>
              </tr>
              <tr>
                <td>crates/cli</td>
                <td>
                  <code>bench</code>, <code>gen-sample</code>, <code>replay</code>, <code>report</code>,{' '}
                  <code>flow-compare</code>
                </td>
              </tr>
              <tr>
                <td>web/</td>
                <td>React 19 + TypeScript strict + Web Worker terminal (zero runtime backend required)</td>
              </tr>
            </tbody>
          </table>
        </section>
      </div>
    </div>
  );
}

export function DocView() {
  return (
    <div className="doc-pane">
      <div className="doc-inner">
        <h1 className="doc-title">Documentation &amp; Methodology</h1>
        <div className="doc-sub">
          SIMULATION ONLY · No Real Orders · Deterministic Synthetic Microstructure Lab
        </div>

        <section className="doc-section">
          <h2>
            <span className="sec-num">01</span>Simulation Disclaimer
          </h2>
          <p>
            <strong>SIMULATION ONLY.</strong> LobSim connects to no brokerages or exchanges, routes no real orders, and
            provides no financial or investment advice. All prices, fills, equity curves, and Sharpes represent
            synthetic single-instrument simulations running locally in your browser or offline via the Rust CLI.
          </p>
        </section>

        <section className="doc-section">
          <h2>
            <span className="sec-num">02</span>Live Controls, Parameters &amp; Risk Limits
          </h2>
          <ul>
            <li>
              <strong>What a STEP is:</strong> 1 step advances the synthetic order-flow stream by 1 command (New /
              Cancel). Every 15th flow event triggers the active strategy&apos;s <code>on_tick</code> hook. Changing
              strategy, seed, or parameters immediately re-initializes the WASM engine so the next step reflects the new
              config.
            </li>
            <li>
              <strong>Avellaneda-Stoikov MM:</strong> <code>Half-Spread</code> (1–20 ticks) sets bid/ask offset around
              the reservation price; <code>Inv Skew</code> (0–2 tk/lot) shifts the reservation price against net
              inventory. Posts <code>PostOnly</code> quotes.
            </li>
            <li>
              <strong>OFI Momentum:</strong> <code>OFI Thresh</code> (5–200 lots) sets the signed order-flow imbalance
              trigger; <code>Order Qty</code> (1–50 lots) sets IOC order size.
            </li>
            <li>
              <strong>TWAP Execution:</strong> <code>Slice Qty</code> (1–20 lots) sets lots per child IOC slice;{' '}
              <code>Interval</code> (50–1000 ms) sets minimum simulated time between slices toward the 100-lot target
              (~125 ms between strategy ticks at 120 Hz flow).
            </li>
            <li>
              <strong>Hard position limit (±100 lots):</strong> Both live WASM and backtest engines enforce worst-case
              exposure <code>pos + open_bid + q ≤ +100</code> and <code>pos - open_ask - q ≥ -100</code>. Risk-reducing
              orders remain permitted. Breaches are logged as <code>RISK_REJECT</code> in the blotter.
            </li>
            <li>
              <strong>Manual vs Strategy Trader IDs:</strong> Strategy orders use <code>TraderId(777)</code> and manual
              orders submitted in <code>BOOK</code> use <code>TraderId(888)</code> so you can rest, cancel, and cross
              against strategy liquidity without triggering self-trade prevention.
            </li>
          </ul>
        </section>

        <section className="doc-section">
          <h2>
            <span className="sec-num">03</span>Synthetic Flow &amp; Known Limitations
          </h2>
          <p>
            The default flow generator (<code>crates/flow</code>) produces Poisson arrivals (60 Hz limit / 15 Hz
            aggressive IOC / 45 Hz cancel hazard), lognormal order sizes, Pareto tick offsets, and gentle random-walk
            mid drift.
          </p>
          <ul>
            <li>
              <strong>Stale cancel filtering:</strong> Because the pre-generated flow stream is open-loop, cancels
              referencing flow orders already filled by aggressive IOC trades or strategies are skipped via an O(1){' '}
              <code>contains_order</code> check rather than emitting spurious <code>order not found</code> rejects.
            </li>
            <li>
              <strong>Limitations vs live markets:</strong> No intraday volatility clustering, Hawkes self-excitation,
              hidden/iceberg liquidity, auction crosses, multi-venue routing, or cross-asset correlation.
            </li>
            <li>
              <strong>Depth &amp; percentages:</strong> The ladder displays the top 24 occupied price levels per side.
              Level percentages divide by exact visible side quantity (<code>Σqty</code>), never{' '}
              <code>total + 1</code>.
            </li>
          </ul>
        </section>

        <section className="doc-section">
          <h2>
            <span className="sec-num">04</span>Backtest Methodology &amp; Statistics
          </h2>
          <ul>
            <li>
              <strong>Latency queue:</strong> Strategy orders sit in an in-flight buffer until simulated market clock
              advances past <code>submit_ts + latency_ns</code>, so varying latency shifts orders across real market
              arrivals.
            </li>
            <li>
              <strong>Fees:</strong> Maker rebate = <code>-0.2 bps</code>; taker fee = <code>+0.5 bps</code> (aligned
              across backtest and live WASM). Each report&apos;s 3×3 sensitivity matrix sweeps the fee axis relevant to
              that strategy (maker bps for PostOnly MM; taker bps for IOC OFI/TWAP) across <code>[1, 15, 60]</code> ms
              latency.
            </li>
            <li>
              <strong>Fill rate &amp; markout:</strong> <code>fill_rate</code> counts unique filled{' '}
              <code>OrderId</code>s divided by submitted orders (capped ≤100%). <code>Markout +15ev</code> measures
              quantity-weighted signed mid move 15 flow events after each fill (negative = adverse selection).
            </li>
            <li>
              <strong>Multiple testing caveat:</strong> Evaluating multiple strategies/parameters on one seed inflates
              apparent Sharpe; use stationary-bootstrap 95% CIs and walk-forward splits critically.
            </li>
          </ul>
        </section>

        <section className="doc-section">
          <h2>
            <span className="sec-num">05</span>Keyboard Shortcuts &amp; Command Bar
          </h2>
          <table className="term-table">
            <thead>
              <tr>
                <th>Key / Command</th>
                <th>Action</th>
              </tr>
            </thead>
            <tbody>
              <tr>
                <td>1 – 5</td>
                <td>Switch view: MKT / RPT / BOOK / ENG / DOC</td>
              </tr>
              <tr>
                <td>/ or Ctrl+K</td>
                <td>
                  Open command bar (<code>MKT</code>, <code>RPT</code>, <code>BOOK</code>, <code>ENG</code>,{' '}
                  <code>DOC</code>, <code>START</code>, <code>PAUSE</code>, <code>STEP</code>, <code>RESET</code>,{' '}
                  <code>THEME</code>, <code>BENCH</code>)
                </td>
              </tr>
              <tr>
                <td>?</td>
                <td>Toggle shortcuts overlay</td>
              </tr>
              <tr>
                <td>Esc</td>
                <td>Close open overlays</td>
              </tr>
            </tbody>
          </table>
        </section>

        <section className="doc-section">
          <h2>
            <span className="sec-num">06</span>Reproducibility &amp; Links
          </h2>
          <div className="code-block">
{`cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run --release -p lobsim-cli -- bench
cargo run --release -p lobsim-cli -- report mm 42 web/public/reports
cargo build --release -p lobsim-wasm --target wasm32-unknown-unknown`}
          </div>
          <p style={{ marginTop: 10 }}>
            <a className="tb-link" href="https://dhruvkithany.github.io/lab/">
              ← Back to Lab
            </a>{' '}
            ·{' '}
            <a className="tb-link" href="https://dhruvkithany.github.io/lobsim.html">
              Case Study
            </a>{' '}
            ·{' '}
            <a
              className="tb-link"
              href="https://github.com/DhruvKithany/LobSim"
              target="_blank"
              rel="noopener noreferrer"
            >
              GitHub: DhruvKithany/LobSim
            </a>
          </p>
        </section>
      </div>
    </div>
  );
}
