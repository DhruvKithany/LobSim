# Engine Benchmarks (M2)

**Hardware & Toolchain:**
- CPU: Intel Core i9-12900H (14C / 20T, x86_64)
- Rust: `rustc 1.100.1 (20ddd0171 2026-11-25)` (`x86_64-pc-windows-gnu`)
- Profile: `--release` (`lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `opt-level = 3`)
- Command: `cargo run --release -p lobsim-cli -- bench`

## Results (N = 95,000 measured ops, 5,000 warmup, mix = 45% passive limit / 40% cancel / 10% aggressive IOC / 5% modify)

| Engine | Throughput (msgs/s) | p50 | p99 | p99.9 | Max | Order Size |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: |
| `OrderBook` (Arena + Bitmap) | **10,625,329** | 100 ns | 200 ns | 300 ns | 6,000 ns | 56 bytes |
| `ReferenceBook` (`BTreeMap`) | 10,177,953 | — | — | — | — | — |

- **Zero Heap Allocations on Hot Path:** Proven via `tests/zero_alloc.rs` (`ALLOC_COUNT == 0` over 5,000 orders/cancels).
- **Why `ReferenceBook` is close at 200-level depth:** On a tight 50-tick spread with 200 resting orders, the `BTreeMap` fits inside L1/L2 cache (~16 KB); `OrderBook`'s advantage is deterministic zero-allocation worst-case tail latency (`p99 = 200 ns`, `p99.9 = 300 ns`) and zero allocator jitter.

## WebAssembly (WASM) Benchmark (M5)

- **Target:** `wasm32-unknown-unknown` (`--release`), `98.4 KB` binary (`lobsim_wasm.wasm`)
- **Runtime:** Node.js v24.19.0
- **Result:** `1,000` simulation steps in `3.22 ms` (**310,540 steps/s**), deterministic mid `10001`, hash `0x6473aaa4ec588e59`
