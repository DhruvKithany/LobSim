# Engine Benchmarks

**Hardware & Toolchain:**
- CPU: Intel Core i9-12900H (14C / 20T, x86_64)
- Rust: `rustc 1.100.1 (20ddd0171 2026-11-25)` (`x86_64-pc-windows-gnu`)
- Profile: `--release` (`lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `opt-level = 3`)
- Command: `cargo run --release -p lobsim-cli -- bench`

## Native Offline Results (N = 95,000 measured ops, 5,000 warmup, mix = 45% passive limit / 40% cancel / 10% aggressive IOC / 5% modify)

| Run | Engine | Throughput (msgs/s) | p50 | p99 | p99.9 | Max | Order Size |
| :--- | :--- | :---: | :---: | :---: | :---: | :---: | :---: |
| 2026-12-20 re-run (local CLI) | `OrderBook` (Arena + Bitmap) | **6,896,001** | 100 ns | 200 ns | 300 ns | 9,600 ns | 56 bytes |
| 2026-12-20 re-run (local CLI) | `ReferenceBook` (`BTreeMap`) | 5,942,142 | — | — | — | — | — |
| 2026-12-01 baseline (M2) | `OrderBook` (Arena + Bitmap) | 10,625,329 | 100 ns | 200 ns | 300 ns | 6,000 ns | 56 bytes |

- **Hash check:** `0x592c4a48b146f694` (deterministic across runs).
- **Zero Heap Allocations on Hot Path:** Proven via `crates/lob/tests/zero_alloc.rs` (`ALLOC_COUNT == 0` over 5,000 orders/cancels).
- **Native vs Browser WASM:** The numbers above are **native offline x86_64 CLI** measurements. Use the **RUN BENCHMARK (3×500K)** button inside the `ENG` view to measure live WASM throughput inside your own browser's Web Worker sandbox (25,000 warmup + 3 trials × 500,000 measured ops on the same 45/40/10/5 workload using an isolated `OrderBook`, reporting median and min–max range).

## WebAssembly Binary Footprint

- **Target:** `wasm32-unknown-unknown` (`--release`), `122,514 bytes` (`119.6 KB`, `web/public/lobsim_wasm.wasm`) — includes live simulator, `book_hash` + `state_hash` exports, manual order cancel/blotter lifecycle tracking, risk/quantity caps, `OWN`/`FLOW` event separation, and isolated 3×500K benchmark exports.
