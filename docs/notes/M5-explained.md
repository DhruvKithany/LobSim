# M5 Explained: WASM Bindings & Fintech Terminal Dashboard

## What Was Built

1. **Zero-Dependency WASM Engine (`crates/wasm`):**
   - Compiled to `wasm32-unknown-unknown` without `wasm-bindgen` or JS glue bloat (`98.4 KB` release `.wasm` binary).
   - Exports 4 C-ABI functions (`sim_init`, `sim_step`, `sim_submit_order`, `sim_get_byte`) writing deterministic JSON state snapshots into a preallocated linear-memory buffer.
   - Measured in Node.js v24.19.0: **310,540 steps/s** (`1,000 steps in 3.22 ms`, deterministic mid-price `10001`, hash `0x6473aaa4ec588e59`).

2. **Web Worker Simulation Loop (`web/src/worker/simWorker.ts`):**
   - Loads `/lobsim_wasm.wasm` inside a dedicated browser Web Worker so simulation stepping never blocks the React render thread.
   - Supports `init`, `step`, `submit` (manual limit/IOC order entry), and `ping` messages.

3. **Traditional Fintech Terminal UI (`web/src/`):**
   - **5 Tabs (`MKT`, `RPT`, `BOOK`, `ENG`, `DOC`):**
     - `MKT` (Live Market): 3-column 1px-hairline layout with strategy/seed controls, manual order ticket, compact 8-row stats table, SVG equity curve + top-12 DOM depth ladder (`canvas`/HTML table), working orders, and execution tape.
     - `RPT` (Precomputed Reports): Static JSON reports (`avellaneda_stoikov_mm_42`, `ofi_momentum_42`, `twap_execution_42`) showing net PnL, Sharpe with 95% stationary-bootstrap CI, max drawdown, trade count, fee×latency sensitivity grid, and walk-forward OOS splits.
     - `BOOK` (DOM Inspector): Full 12-level bid/ask ladder with cumulative depth and order counts.
     - `ENG` (Engine Telemetry): Real measured native + WASM throughput, latency percentiles, and allocator proof summary.
     - `DOC` (System Notes): Simulation-only disclaimer, integer-money ABI, and architecture notes.
   - **Theme & Typography:** Dark (`#0b0d10`) and Light (`#eef1f5`) themes in `tokens.css` persisted in `localStorage`, IBM Plex Sans + IBM Plex Mono (`tabular-nums`, right-aligned numbers), zero gradients/shadows/blur/animations.
   - **Production Build:** `index-*.js` is `87.54 KB` gzip (`297.83 KB` raw), `index-*.css` is `2.99 KB` gzip; Vitest unit tests (`3 passed`) and `tsc --noEmit` pass.
