# LobSim

**Deterministic Limit Order Book Matching Engine, Event-Driven Backtester & WebAssembly Trading Terminal**

> **SIMULATION ONLY:** LobSim is a research and educational market-microstructure simulator. It does **not** connect to any brokerage or exchange, does **not** route real orders, and provides **no** financial or investment advice.

## Architecture

```
+-------------------------------------------------------------------+
|                        Browser (GitHub Pages, $0)                 |
|  React + TypeScript Terminal (web/)                               |
|   ├── MKT / BOOK  <──postMessage──>  Web Worker (simWorker.ts)    |
|   │                                    └── lobsim_wasm.wasm(120KB)|
|   ├── RPT         <──static fetch──  Precomputed CI JSON Reports  |
|   └── ENG / DOC   <──live bench───   Isolated 3×500K WASM bench   |
+-------------------------------------------------------------------+
                                  ▲
                                  │ shared Rust crates (zero deps)
+-------------------------------------------------------------------+
|  crates/lob       Arena + u64-bitmap + intrusive FIFO OrderBook   |
|                   #![forbid(unsafe_code)], integer-money ABI       |
|  crates/flow      Seeded Poisson/Lognormal/Pareto + LOBSTER CSV   |
|  crates/backtest  In-flight latency queue, risk cap, strategies   |
|  crates/wasm      C-ABI wasm32-unknown-unknown bindings           |
|  crates/cli       bench, gen-sample, replay, report, flow-compare |
|  crates/api       Optional local std::net HTTP API + worker       |
+-------------------------------------------------------------------+
```

## Measured Performance (Native Offline CLI)

Hardware: Intel Core i9-12900H | `rustc 1.100.1` (`--release`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`).

| Run / Target | Throughput | p50 | p99 | p99.9 | Max | Footnote |
| :--- | :---: | :---: | :---: | :---: | :---: | :--- |
| Native `OrderBook` (2026-12-20) | **6,896,001 msgs/s** | 100 ns | 200 ns | 300 ns | 9,600 ns | 56 B/node, 0 heap allocs |
| Native `ReferenceBook` (2026-12-20) | 5,942,142 msgs/s | — | — | — | — | `BTreeMap` oracle (1.16x slower) |
| Native `OrderBook` (2026-12-01 M2) | 10,625,329 msgs/s | 100 ns | 200 ns | 300 ns | 6,000 ns | Earlier baseline run |

Browser WASM throughput depends on the client JS engine and sandbox; run the live **3×500K-op WASM benchmark** (25K warmup, median + min/max range) inside the `ENG` view to measure directly in your browser.

## Sample Backtest Results (`seed = 42`, `N = 4,000` events, 15 ms latency queue, 20-event interval, ±100 lot risk cap, TWAP 60 lots)

| Strategy | Net PnL | Sharpe | 95% Stationary Bootstrap CI | Fill Rate | Markout (+15ev) | Final Pos |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: |
| `avellaneda_stoikov_mm` | **+411.68** | **+2.949** | `[+0.908, +5.318]` | 45.3% | +0.71 tk | -3 |
| `ofi_momentum` | -1,125.87 | -1.414 | `[-3.861, -0.390]` | 95.3% | -2.08 tk | +3 |
| `twap_execution` | -197.01 | -0.133 | `[-2.032, +2.426]` | 100.0% | -0.58 tk | +60 |

Each report includes a recomputed 3×3 fee × latency sensitivity matrix (maker bps for PostOnly MM, taker bps for IOC OFI/TWAP, across 1 ms / 15 ms / 60 ms in-flight latency) and a `state_hash` report fingerprint. `avellaneda_stoikov_mm` cancels and replaces resting quotes on each 20-event cycle.

## Determinism, Validation & Live Terminal Notes

- **`book_hash` vs `state_hash`:** `book_hash` hashes resting price levels and FIFO order state without `next_seq`, so zero-mutation rejects (`RISK_REJECT`, `PostOnlyWouldCross`, `FOK` shortfall) leave `book_hash` unchanged. `state_hash` includes `next_seq` for CLI replay golden verification.
- **Exact integer bounds:** Manual browser order quantity is capped at `10,000` lots with strict integer string parsing before `BigInt` conversion so values above `Number.MAX_SAFE_INTEGER` (e.g. `9007199254740993`) or `0` are rejected inline instead of silently rounded.
- **Lifecycle & telemetry:** Blotter rows update in place (`RESTING` → `PARTIAL` / `FILLED` / `CANCELLED`), market orders report execution VWAP (or `MKT` if unfilled), and synthetic `FLOW` self-trade rejections are separated from `STRAT`/`MANUAL` events (`OWN` view by default).

## Quick Start

```bash
# 1. Run all Rust checks and tests
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# 2. Run native matching engine benchmark
cargo run --release -p lobsim-cli -- bench

# 3. Build WASM, regenerate reports & run the web terminal locally
cargo build --release -p lobsim-wasm --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/lobsim_wasm.wasm web/public/lobsim_wasm.wasm
cargo run --release -p lobsim-cli -- report mm 42 web/public/reports
cargo run --release -p lobsim-cli -- report ofi 42 web/public/reports
cargo run --release -p lobsim-cli -- report twap 42 web/public/reports
cd web && npm install && npm run test && npm run dev
```

## Design Decisions & Verification

- **ADRs:** [0001-project-naming.md](docs/adr/0001-project-naming.md), [0002-lob-data-structures.md](docs/adr/0002-lob-data-structures.md)
- **Correctness Proof:** [docs/how-i-know-its-correct.md](docs/how-i-know-its-correct.md)
- **Benchmarks & Reports:** [docs/results/engine-benchmarks.md](docs/results/engine-benchmarks.md)
- **Deployment ($0 Pages + Optional Local API):** [docs/deploy.md](docs/deploy.md)

## Known Limitations & What I'd Do Next

- **Synthetic Flow vs. Full L3 Replay:** Default browser mode uses seeded synthetic order flow; full LOBSTER L3 CSV replay is supported in `crates/flow` and `crates/cli`.
- **Single-Instrument Book:** Current `OrderBook` models one symbol per book instance with a bounded integer tick range (`[min_price, max_price]`).
- **Next Steps:** Add multi-symbol cross-margining in `crates/backtest`, add Playwright/axe-core automated browser E2E checks in CI, and stream binary `LOB1` frames directly into the Web Worker instead of JSON snapshots.
