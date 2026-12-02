# LobSim — Progress Log

- **2026-12-01 20:36:** Checked environment (`node` v24.19.0, `docker`, `gcc` available; Rust missing).
- **2026-12-01 20:44:** Rust `1.100.1` (`x86_64-pc-windows-gnu`) + `wasm32-unknown-unknown` installed.
- **2026-12-01 20:46:** **M0 Complete.** Workspace scaffolded (`lob`, `flow`, `backtest`, `lobsim-wasm`, `lobsim-cli`, `lobsim-api`), `cargo fmt`, `cargo clippy -D warnings`, `cargo test --workspace`, and `wasm32-unknown-unknown` check all green.
- **2026-12-01 20:47:** Starting **M1: Matching Engine (`crates/lob`)**.
