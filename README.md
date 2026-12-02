# LobSim

Deterministic Limit Order Book matching engine, event-driven backtester, and live WebAssembly trading simulator.

> **SIMULATION ONLY:** This software is strictly an educational and engineering simulation. It connects to no brokerages, places no real orders, and provides no financial advice.

## Architecture

```mermaid
flowchart LR
  Flow["crates/flow (Poisson/Lognormal + Replay)"] --> Engine["crates/lob (Arena + Bitmap Ladder)"]
  Engine --> Backtest["crates/backtest (Strategies + Accounting + Bootstrap CI)"]
  Backtest --> CLI["crates/cli (Replay / Bench / Reports)"]
  Engine --> WASM["crates/wasm (wasm-bindgen)"]
  Backtest --> WASM
  WASM --> Worker["Web Worker"]
  Worker --> Web["web/ (React + TS Terminal UI)"]
```

## Quickstart
```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```
