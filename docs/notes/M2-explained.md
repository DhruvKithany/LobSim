# M2 Explained — Benchmarking, Tail Latency & Optimization

## Key Design Decisions & Tradeoffs
- **Warmup & Timer Overhead Subtraction:** `lobsim-cli bench` warms caches for 5,000 messages and measures minimum `Instant::now()` overhead before recording per-op latency.
- **Compact `OrderNode` (56 bytes):** Fits cleanly under 1 cache line (64 bytes), minimizing L1d cache misses during intrusive linked-list traversal.
- **Zero-Allocation Hot Path:** Preallocating the `OrderArena`, `OrderIdMap`, and `SideLadder` eliminates `malloc`/`free` tail spikes (`p99 = 200 ns`, `p99.9 = 300 ns`).

## Invariants Relied On
- Fixed workload seed (`0x1234_5678_9ABC_DEF0`) produces identical `state_hash = 0x592c4a48b146f694` across every run.

## 5 Interview Questions & Answers
1. **Why does `p99` and `p99.9` matter more than mean latency in a matching engine?**
   - Mean latency hides allocator pauses, hash table resizes, and cache evictions; tail latency (`p99.9`) determines worst-case queue-position slip during bursts.
2. **Why subtract `Instant::now()` timer overhead?**
   - On sub-microsecond operations (~100 ns), `Instant::now()` itself can take 15–30 ns; subtracting the measured minimum overhead prevents distorting `p50`.
3. **Why did `OrderNode` pack to 56 bytes?**
   - Grouping `u64` fields (`id`, `trader`, `price`, `original_qty`, `leaves_qty`) before `u32` handles (`prev`, `next`, `level_idx`) and 1-byte `side`/`active` avoids internal struct padding.
4. **Why does `BTreeMap` perform competitively at small depth (200 orders)?**
   - A 200-order `BTreeMap` fits entirely in L1/L2 CPU cache; the arena + bitmap advantage grows as book depth/order count scales and allocator fragmentation increases.
5. **What is the memory cost per resting order in `OrderBook`?**
   - `56` bytes in `OrderArena` + `4` bytes free-list slot + `~24` bytes in `2x` `OrderIdMap` (`u64` key + `u32` val) ≈ **84 bytes/order** preallocated.
