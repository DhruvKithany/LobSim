# How I Know It's Correct

LobSim's correctness claims are backed by automated, reproducible checks rather than manual spot-testing:

1. **Differential Testing (`crates/lob/tests/lob_tests.rs` — `test_differential_against_reference_book`):**
   - Runs 5,000 pseudo-random order commands (limit, IOC, FOK, post-only, cancel, modify) through both the production `OrderBook` (arena + `u64` bitmap + intrusive FIFO) and a naive `ReferenceBook` (`std::collections::BTreeMap` + `VecDeque`).
   - Asserts exact event-by-event equality, best bid/ask equality, and identical 64-bit FNV-1a state hashes after every command.

2. **Zero-Allocation Hot Path Proof (`crates/lob/tests/zero_alloc.rs` — `test_zero_heap_allocations_on_hot_path`):**
   - Installs a custom `#[global_allocator]` (`CountingAlloc`) and executes 5,000 orders and cancellations on a preallocated `OrderBook`.
   - Asserts `ALLOC_COUNT == 0` during the entire matching loop.

3. **Edge-Case & Codec Verification (`crates/lob/tests/lob_tests.rs`):**
   - `test_fok_insufficient_liquidity_zero_side_effects`: verifies Fill-or-Kill rejects atomically without mutating resting levels.
   - `test_post_only_rejects_crossing`: verifies Post-Only orders never take liquidity.
   - `test_modify_priority_rules`: verifies size-down preserves FIFO time priority while price change or size-up loses time priority.
   - `test_binary_codec_roundtrip_and_fuzz_smoke`: verifies `LOB1` binary codec roundtrips cleanly and rejects truncated/corrupted frames safely.

4. **Deterministic Replay & Backtest Reproducibility:**
   - `lobsim-cli replay target/sample_golden.bin` produces `events=2602 state_hash=0x167460a26918a287`.
   - `backtest::tests::deterministic_backtest_same_seed` asserts identical equity curves, Sharpe ratios, and fills across repeated runs with the same seed.
   - `lobsim-api::tests::api_auth_validation_and_async_run_lifecycle` verifies HTTP auth (`401`), input bounds (`400`), async worker execution (`202` -> `200`), and JSON output over live loopback TCP.
