# M0 Explained — Workspace Scaffolding & Engineering Guardrails

## Key Design Decisions & Tradeoffs
- **Multi-crate Cargo Workspace:** Splitting `lob` (pure, `#![forbid(unsafe_code)]`, no I/O) from `flow`, `backtest`, `wasm`, `cli`, and `api` enforces strict separation of concerns. Because `lob` has zero I/O or wall-clock dependencies, it compiles identically on native x86_64 and `wasm32-unknown-unknown`.
- **Strict Lints & Release Profile:** `warnings = "deny"` and `clippy::all = "deny"` catch subtle bugs early. Release profile uses `lto = "fat"`, `codegen-units = 1`, and `panic = "abort"` to maximize inlining and minimize WASM/native binary size.
- **Toolchain Pinning (`rust-toolchain.toml`):** Guarantees reproducible compiler behavior across local builds and CI runners.

## Invariants Relied On
- No `unsafe` code in `crates/lob`.
- Zero external runtime dependencies in `crates/lob` core matching logic.

## 5 Interview Questions & Answers
1. **Why separate `crates/lob` from `crates/backtest` and `crates/cli`?**
   - Isolates deterministic matching logic from I/O, RNG, and platform-specific code so the exact same engine compiles to WASM and runs in-browser.
2. **Why `panic = "abort"` in `[profile.release]`?**
   - Removes stack-unwinding tables, shrinking binary/WASM size and eliminating unwinding overhead in hot paths.
3. **Why `lto = "fat"` and `codegen-units = 1`?**
   - Enables cross-crate inlining and whole-program optimization across `lob` -> `backtest` / `wasm` boundaries at the cost of slower release compile times.
4. **Why pin `rust-toolchain.toml`?**
   - Prevents compiler drift from breaking `clippy` lints, MSRV assumptions, or benchmark reproducibility.
5. **What does `cargo deny` check?**
   - Audits dependency licenses, bans wildcard/duplicate versions, and checks advisory databases for known CVEs.
