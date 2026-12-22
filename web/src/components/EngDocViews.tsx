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
          <div
            style={{
              display: 'flex',
              justifyContent: 'space-between',
              alignItems: 'center',
              flexWrap: 'wrap',
              gap: 8,
              marginBottom: 8,
            }}
          >
            <h2 style={{ margin: 0 }}>
              <span className="sec-num">01</span>Live In-Browser WASM Benchmark
            </h2>
            <button type="button" className="btn-active" onClick={onRunBench} disabled={benchRunning}>
              {benchRunning ? 'RUNNING 3 × 500K OPS…' : 'RUN BENCHMARK (3 × 500K)'}
            </button>
          </div>
          <p>
            Runs 3 independent trials of 500,000 measured operations each (25,000 warmup ops excluded per trial; 45%
            passive limit / 40% cancel / 10% aggressive IOC / 5% modify) inside this browser&apos;s Web Worker on an
            isolated <code>OrderBook</code> with zero JSON serialization inside the timed loop. Larger 500k-op trials
            reduce JIT and coarse-timer variance compared with short 95k-op runs.
          </p>

          {benchResult ? (
            <div className="doc-grid-2">
              <div className="stat-card">
                <div className="stat-card-lbl">Median Browser Throughput ({benchResult.trials} trials)</div>
                <div className="stat-card-val up">
                  {Math.round(benchResult.medianMsgsPerSec).toLocaleString('en-US')} msgs/s
                </div>
                <div className="stat-card-sub">
                  Range: {Math.round(benchResult.minMsgsPerSec).toLocaleString('en-US')}–
                  {Math.round(benchResult.maxMsgsPerSec).toLocaleString('en-US')} msgs/s (
                  {formatQty(benchResult.opsPerTrial)} ops/trial)
                </div>
              </div>
              <div className="stat-card">
                <div className="stat-card-lbl">Median Mean Latency</div>
                <div className="stat-card-val">{Math.round(benchResult.meanNsPerOp)} ns/op</div>
                <div className="stat-card-sub">
                  Median trial duration: {benchResult.medianTotalMs.toFixed(1)} ms · Trials:{' '}
                  {benchResult.trialMsgsPerSec.map((v) => `${(v / 1e6).toFixed(2)}M`).join(' / ')}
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
                No browser benchmark measured yet in this session. Click <strong>RUN BENCHMARK (3 × 500K)</strong>{' '}
                above (or type <code>BENCH</code> in the <code>CMD /</code> bar) to measure live throughput on this
                machine. Browsers coarsen <code>performance.now()</code> for side-channel mitigation, so per-order
                nanosecond histograms are only available via the offline native CLI binary.
              </div>
            </div>
          )}
        </section>

        <section className="doc-section">
          <h2>
            <span className="sec-num">02</span>Native Offline Reference Benchmark (CLI Only)
          </h2>
          <p>
            Measured offline via local Rust CLI (<code>rustc 1.100.1</code>, <code>--release</code>,{' '}
            <code>lto=&quot;fat&quot;</code>, <code>codegen-units=1</code>, <code>panic=&quot;abort&quot;</code>) on
            Intel Core i9-12900H — NOT inside the browser. Native throughput varies with CPU boost/thermals across
            runs (both historical runs shown below for transparency).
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
                <td>Earlier Baseline CLI (2026-12-01)</td>
                <td>OrderBook (Arena + Bitmap)</td>
                <td className="num muted">10,625,329</td>
                <td className="num muted">100 ns</td>
                <td className="num muted">200 ns</td>
                <td className="num muted">300 ns</td>
                <td className="num muted">6,000 ns</td>
              </tr>
            </tbody>
          </table>
          <div className="code-block">cargo run --release -p lobsim-cli -- bench   # N=95,000 measured, 5,000 warmup, OrderNode=56 B</div>
        </section>

        <section className="doc-section">
          <h2>
            <span className="sec-num">03</span>Data Structures &amp; Hash Semantics
          </h2>
          <ul>
            <li>
              <strong>Fixed-range price ladder + u64 bitmap:</strong> Integer ticks <code>[9,000..11,000]</code> index
              directly into a dense <code>Vec&lt;PriceLevel&gt;</code>; best bid/ask lookups use hardware{' '}
              <code>leading_zeros</code> / <code>trailing_zeros</code> scans over <code>u64</code> words.
            </li>
            <li>
              <strong>Preallocated order arena (56 bytes/node):</strong> Orders live in a flat{' '}
              <code>Vec&lt;OrderNode&gt;</code> addressed by <code>u32</code> handles with intrusive doubly-linked FIFO
              lists per level — zero <code>Rc</code>, <code>RefCell</code>, raw pointers, or <code>unsafe</code>.
            </li>
            <li>
              <strong>Open-addressing OrderIdMap:</strong> Power-of-two linear-probing table sized at{' '}
              <code>2 × max_orders</code> with tombstones so the hot path never resizes.
            </li>
            <li>
              <strong>Two hashes — <code>book_hash</code> vs <code>state_hash</code>:</strong> The UI displays{' '}
              <code>BOOK HASH</code> (levels + FIFO orders only, excluding <code>next_seq</code>), so zero-mutation
              rejects (<code>FOK</code>, <code>PostOnly</code>, <code>RISK_REJECT</code>) leave <code>BOOK HASH</code>{' '}
              unchanged. CLI replay tests still verify <code>state_hash</code> (includes monotonic <code>seq</code>).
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
                <td>Records fill VWAP as PX; rejects if empty</td>
              </tr>
              <tr>
                <td>IOC</td>
                <td>Fills immediately up to limit price</td>
                <td>Reports PARTIAL if some lots cancelled</td>
              </tr>
              <tr>
                <td>FOK</td>
                <td>Pre-checks crossing liquidity atomically</td>
                <td>Rejects with zero book mutation if short</td>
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
                <td>Strat=<code>#777</code>, Manual=<code>#888</code>, Flow=<code>#1–#12</code></td>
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
              <strong>Differential test:</strong> 5,000 random commands produce identical event streams across{' '}
              <code>OrderBook</code> and naive <code>BTreeMap + VecDeque</code> <code>ReferenceBook</code>.
            </li>
            <li>
              <strong>Zero-alloc proof:</strong> Counting global allocator test (
              <code>crates/lob/tests/zero_alloc.rs</code>) verifies <code>ALLOC_COUNT == 0</code> over 5,000 orders and
              cancellations.
            </li>
            <li>
              <strong>Binary codec &amp; fuzz smoke:</strong> <code>LOB1</code> encoder/decoder rejects truncated and
              corrupted frames safely without panicking.
            </li>
            <li>
              <strong>Backtest invariants:</strong> Same seed guarantees identical hash/PnL/fills, bounded{' '}
              <code>fill_rate ∈ [0, 1]</code>, enforced <code>|pos| ≤ 100</code>, and 9/9 distinct sensitivity cells.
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
                  Zero-dep matching engine (<code>#![forbid(unsafe_code)]</code>), <code>LOB1</code> codec, oracle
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
            <span className="sec-num">02</span>Live Controls, Strategy Parameters &amp; Risk Limits
          </h2>
          <ul>
            <li>
              <strong>Step &amp; strategy interval:</strong> 1 step advances the synthetic flow stream by 1 command.
              Every <strong>20 flow events</strong> (~167 ms at 120 Hz flow) triggers the active strategy&apos;s{' '}
              <code>on_tick</code> hook — aligned 1:1 with <code>BacktestConfig::default()</code>.
            </li>
            <li>
              <strong>Avellaneda-Stoikov MM:</strong> <code>Half-Spread</code> (1–20 ticks, default <code>2</code>) and{' '}
              <code>Inv Skew</code> (0–2 tk/lot, default <code>0.25</code>). Cancel/replaces stale resting strategy
              quotes every requote cycle and clamps <code>PostOnly</code> quotes passively to the inside touch.
            </li>
            <li>
              <strong>OFI Momentum:</strong> <code>OFI Thresh</code> (5–200 lots, default <code>25</code>) and{' '}
              <code>Order Qty</code> (1–50 lots, default <code>5</code>). Sends IOC orders; partial fills report{' '}
              <code>PARTIAL</code> with filled/cancelled counts.
            </li>
            <li>
              <strong>TWAP Execution:</strong> <code>Slice Qty</code> (1–20 lots, default <code>5</code>) and{' '}
              <code>Interval</code> (50–1000 ms, default <code>150</code>). Target position = <strong>60 lots</strong>{' '}
              in both live WASM and backtest reports.
            </li>
            <li>
              <strong>Hard position limit (±100 lots) &amp; safe qty cap (10,000 lots):</strong> Worst-case exposure{' '}
              <code>pos + open_bid + q ≤ +100</code> and <code>pos - open_ask - q ≥ -100</code> is enforced on both
              strategy and manual orders. Manual inputs reject non-integers or quantities above <code>10,000</code>{' '}
              lots (inline form error, never silently rounded by IEEE-754 floats).
            </li>
            <li>
              <strong>Owners &amp; STP:</strong> Background flow uses <code>TraderId 1–12</code>, strategies use{' '}
              <code>#777</code>, and manual orders use <code>#888</code>. Clicking an Ask row on the ladder prefills{' '}
              <code>SELL</code>; clicking a Bid row prefills <code>BUY</code>. The <code>BB → BUY</code> and{' '}
              <code>BA → SELL</code> buttons explicitly set both side and price to join passively without accidentally
              crossing.
            </li>
          </ul>
        </section>

        <section className="doc-section">
          <h2>
            <span className="sec-num">03</span>Synthetic Flow, Fees &amp; Known Limitations
          </h2>
          <ul>
            <li>
              <strong>Fee schedule (aligned live &amp; backtest):</strong> Maker fills earn a{' '}
              <strong>-0.2 bps rebate</strong> (positive in Fees readout); taker fills pay{' '}
              <strong>+0.5 bps fee</strong> (negative in Fees readout). Market orders record weighted average fill
              price (VWAP) in the blotter rather than a placeholder limit price.
            </li>
            <li>
              <strong>Stale flow cancels &amp; wrap-around:</strong> Open-loop flow cancels referencing already-filled
              orders are skipped via O(1) <code>contains_order</code> checks and counted in{' '}
              <code>STALE CXL SKIP</code>. When the 10,000-event flow buffer wraps, order IDs and simulated timestamps
              advance monotonically.
            </li>
            <li>
              <strong>Background flow STP noise:</strong> Random synthetic flow traders (<code>1–12</code>) occasionally
              trigger <code>SelfTradePrevented</code> against themselves. These are counted in telemetry (
              <code>FLOW STP</code>) and hidden from the default <code>OWN</code> Events view (toggle <code>ALL</code>{' '}
              if needed).
            </li>
            <li>
              <strong>One-sided book honesty:</strong> When either side of the book is empty, <code>MID</code> and{' '}
              <code>SPR</code> show <code>—</code> (unavailable) rather than fabricating <code>10,000.0</code> or{' '}
              <code>SPR 0</code>.
            </li>
          </ul>
        </section>

        <section className="doc-section">
          <h2>
            <span className="sec-num">04</span>Backtest Methodology &amp; Statistics
          </h2>
          <ul>
            <li>
              <strong>Latency queue:</strong> Strategy orders wait in an in-flight buffer until simulated market time
              passes <code>submit_ts + latency_ns</code>, shifting orders across real arrivals.
            </li>
            <li>
              <strong>Fill rate &amp; markout:</strong> <code>fill_rate</code> counts unique filled{' '}
              <code>OrderId</code>s divided by submitted orders (capped ≤100%). <code>Markout +15ev</code> is the
              quantity-weighted signed mid move 15 flow events after each fill.
            </li>
            <li>
              <strong>Multiple-testing caveat:</strong> Single-seed synthetic runs produce wide 95% stationary-bootstrap
              CIs; treat positive Sharpes crossing zero skeptically.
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
