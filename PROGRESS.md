# LobSim — Progress Log

- **2026-12-01 20:36:** Checked environment (`node` v24.19.0, `docker`, `gcc` available; Rust missing).
- **2026-12-01 20:44:** Rust `1.100.1` (`x86_64-pc-windows-gnu`) + `wasm32-unknown-unknown` installed.
- **2026-12-01 20:46:** **M0 Complete.** Workspace scaffolded, `fmt`/`clippy`/`test`/`wasm32` check green.
- **2026-12-01 20:51:** **M1 Complete.** Implemented `OrderBook` (arena + `u64` bitmap + intrusive FIFO + open-addressing `OrderIdMap`), `ReferenceBook` (`BTreeMap`), binary codec (`LOB1`), differential tests (5,000 msgs), and counting-allocator zero-alloc proof (`0` allocs).
- **2026-12-01 20:52:** **M2 Complete.** Benchmarked `OrderBook` at **10,625,329 msgs/s** (`p50=100 ns`, `p99=200 ns`, `p99.9=300 ns`, `56B/node`).
- **2026-12-01 20:55:** **M3-M4 Complete.** Implemented `flow` (Poisson/Lognormal/Pareto + LOBSTER parser) and `backtest` (SIM/REPLAY, Avellaneda-Stoikov MM, OFI momentum, TWAP, stationary bootstrap CIs, walk-forward, fee×latency sensitivity). Generated real JSON+MD reports in `docs/results/reports/`.
- **2026-12-01 20:55:** Starting **M5 (WASM + Fintech Terminal Web Dashboard)**.
- **2026-12-01 21:01:** **M5 Complete.** Built `crates/wasm` (`98.4 KB`, `310,540 steps/s` in Node v24.19.0) + `web/` React/TS/Vite fintech terminal (`87.54 KB` gzip JS, 3 Vitest tests passing, zero CSS/hex violations).
- **2026-12-01 21:03:** **M6 Complete.** Implemented `crates/api` (`std::net::TcpListener` + worker thread, auth, bounds, rate limit, TCP integration test), `infra/` (`Dockerfile`, `docker-compose.yml`, validate-only `main.tf`), and `docs/deploy.md`.
- **2026-12-01 21:04:** **M7 Complete.** Configured `.github/workflows/ci.yml` with Rust fmt/clippy/test, WASM build, CLI report generation, `web` Vitest + Vite build, `terraform validate`, and GitHub Pages `actions/deploy-pages@v4`.
- **2026-12-01 21:05:** **M8 Complete.** Added `docs/how-i-know-its-correct.md`, `docs/notes/M8-explained.md`, and final `README.md`. All Rust + Web checks green.

## MANUAL STEPS FOR ME
1. Create a public GitHub repository (e.g. `DhruvKithany/LobSim`) and push `main`:
   ```bash
   git remote add origin https://github.com/DhruvKithany/LobSim.git
   git push -u origin main
   ```
2. In GitHub Repository **Settings → Pages**, set **Source** to **GitHub Actions** so `.github/workflows/ci.yml` publishes `web/dist/` automatically on push to `main`.
