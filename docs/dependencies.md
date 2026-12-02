# Dependencies Justification

Every external dependency in the workspace is justified in one line below.

## Core (`crates/lob`)
- Zero runtime dependencies (`#![forbid(unsafe_code)]`, pure `std`).
- `proptest` (dev, M1): Property-based differential testing against the `BTreeMap` reference book.

## Benchmarks (`crates/lob` / `crates/cli`, M2)
- `criterion` (dev/bench): Statistical micro-benchmarking of matching operations.
- `hdrhistogram` (M2): High-dynamic-range latency histogram (p50/p99/p99.9/max).

## Order Flow & Backtester (`crates/flow`, `crates/backtest`, M3–M4)
- `rand` + `rand_chacha`: Deterministic seeded ChaCha20 PRNG for reproducible order flow and bootstrap CIs.
- `serde` + `serde_json` + `toml`: Serialization for backtest reports, telemetry, and flow configs.

## WASM (`crates/wasm`, M5)
- `wasm-bindgen`: Rust-to-JS/WASM FFI bindings for running the engine in a browser Web Worker.
