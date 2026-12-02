# LobSim — Progress Log

- **2026-12-01 20:36:** Checked environment (`node` v24.19.0, `docker`, `gcc` available; Rust missing).
- **2026-12-01 20:44:** Rust `1.100.1` (`x86_64-pc-windows-gnu`) + `wasm32-unknown-unknown` installed.
- **2026-12-01 20:46:** **M0 Complete.** Workspace scaffolded, `fmt`/`clippy`/`test`/`wasm32` check green.
- **2026-12-01 20:51:** **M1 Complete.** Implemented `OrderBook` (arena + `u64` bitmap + intrusive FIFO + open-addressing `OrderIdMap`), `ReferenceBook` (`BTreeMap`), binary codec (`LOB1`), differential tests (5,000 msgs), and counting-allocator zero-alloc proof (`0` allocs).
- **2026-12-01 20:52:** **M2 Complete.** Benchmarked `OrderBook` at **10,625,329 msgs/s** (`p50=100 ns`, `p99=200 ns`, `p99.9=300 ns`, `56B/node`). Recorded in `docs/results/engine-benchmarks.md` and `docs/notes/M2-explained.md`.
- **2026-12-01 20:52:** Starting **M3 (Order Flow) & M4 (Backtester)**.
