# LobSim

**Deterministic Limit Order Book Matching Engine, Event-Driven Backtester & WebAssembly Trading Terminal**

> **SIMULATION ONLY:** LobSim is a research and educational market-microstructure simulator. It does **not** connect to any brokerage or exchange, does **not** route real orders, and provides **no** financial or investment advice.

## Architecture

```
+-------------------------------------------------------------------+
|                        Browser (GitHub Pages, $0)                 |
|  React + TypeScript Terminal (web/)                               |
|   ├── MKT / BOOK  <──postMessage──>  Web Worker (simWorker.ts)    |
|   │                                    └── lobsim_wasm.wasm (98KB)|
|   └── RPT / ENG   <──static fetch──  Precomputed CI JSON Reports  |
+-------------------------------------------------------------------+
                                  ▲
                                  │ shared Rust crates (zero deps)
+-------------------------------------------------------------------+
|  crates/lob       Arena + u64-bitmap + intrusive FIFO OrderBook   |
|                   #![forbid(unsafe_code)], integer-money ABI       |
|  crates/flow      Seeded Poisson/Lognormal/Pareto + LOBSTER CSV   |
|  crates/backtest  SIM/REPLAY engine, AS-MM, OFI, TWAP, Bootstrap  |
|  crates/wasm      C-ABI wasm32-unknown-unknown bindings           |
|  crates/cli       bench, gen-sample, replay, report, flow-compare |
|  crates/api       Optional local std::net HTTP API + worker       |
+-------------------------------------------------------------------+
```

## Measured Performance

Hardware: Intel Core i9-12900H | `rustc 1.100.1` (`--release`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`).

| Target | Throughput | p50 | p99 | p99.9 | Max | Size / Footnote |
| :--- | :---: | :---: | :---: | :---: | :---: | :--- |
| Native `OrderBook` (Arena + Bitmap) | **10,625,329 msgs/s** | 100 ns | 200 ns | 300 ns | 6,000 ns | 56 B/node, 0 heap allocs |
| Native `ReferenceBook` (`BTreeMap`) | 10,177,953 msgs/s | — | — | — | — | Differential oracle |
| WASM `lobsim_wasm.wasm` (Node v24.19) | **310,540 steps/s** | — | — | — | — | 98.4 KB binary |

## Sample Backtest Results (`seed = 42`, `N = 4,000` events)

| Strategy | Net PnL | Sharpe | 95% Stationary Bootstrap CI |
| :--- | :---: | :---: | :---: |
| `avellaneda_stoikov_mm` | **+2497.34** | **1.624** | `[0.658, 3.521]` |
| `ofi_momentum` | -1167.36 | -1.381 | `[-3.448, -0.005]` |
| `twap_execution` | -155.01 | -0.078 | `[-1.748, 1.815]` |

## Quick Start

```bash
# 1. Run all Rust checks and tests
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# 2. Run native matching engine benchmark
cargo run --release -p lobsim-cli -- bench

# 3. Build WASM & run the web terminal locally
cargo build --release -p lobsim-wasm --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/lobsim_wasm.wasm web/public/lobsim_wasm.wasm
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
