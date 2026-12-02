# ADR 0002: Matching Engine Data Structures

## Status
Accepted

## Context
A limit order book matching engine executes three hot-path operations: `NewOrder` (match + rest), `Cancel` (arbitrary-order removal by `OrderId`), and `Modify` (in-place qty reduction or cancel/replace). Using `BTreeMap<Price, VecDeque<Order>>` + `HashMap<OrderId, ...>` incurs pointer chasing, per-order heap allocations, and allocator contention.

## Decision
1. **Fixed-Range Price Ladder + `u64` Occupied-Level Bitmap:** Map integer `Price` ticks to array indices `[0..num_ticks)` and track non-empty levels in a `Vec<u64>` bitmap. Best bid/ask lookup uses `leading_zeros` / `trailing_zeros` hardware intrinsics.
2. **Preallocated `Vec<OrderNode>` Arena (`u32` handles) + Intrusive Doubly-Linked Lists:** Each `PriceLevel` stores `{head: u32, tail: u32, total_qty: u64, count: u32}`. Unlinking an order on cancel/fill is $O(1)$ without `Rc`, `RefCell`, `unsafe`, or raw pointers.
3. **Preallocated Open-Addressing `OrderIdMap`:** Linear probing over power-of-two `Vec<u64>` keys (`EMPTY` / `TOMBSTONE`) sized at `2 * max_orders` so it never resizes on the hot path.

## Consequences
- **Zero heap allocations** after `OrderBook::new` (proven by `zero_alloc.rs`).
- `#![forbid(unsafe_code)]` preserved across the entire `lob` crate.
- Tradeoff: requires bounded `[min_price, max_price]` tick range and `max_orders` capacity at construction time.
