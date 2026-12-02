# M1 Explained — Limit Order Book Matching Engine

## Key Design Decisions & Tradeoffs
- **Integer Newtypes (`Price(i64)`, `Qty(u64)`, `OrderId(u64)`, `SeqNo(u64)`):** Eliminates floating-point rounding drift in price comparisons and accounting.
- **Intrusive Linked List via `u32` Arena Indices:** Gives $O(1)$ arbitrary cancel without `unsafe` or `Rc<RefCell<T>>`, and keeps `OrderNode` compact (64 bytes).
- **Modify Priority Semantics:** Reducing `qty` at the same `price` modifies `leaves_qty` in-place (preserving FIFO queue priority); changing `price` or increasing `qty` cancels and replaces at the tail of the new level.
- **Self-Trade Prevention (`cancel-newest`):** Prevents wash trades by rejecting the incoming order if it would match a resting order from the same `TraderId`.

## Invariants Relied On
1. Book is never crossed (`best_bid < best_ask` whenever both sides are non-empty).
2. `bitmap` bit `i` is set iff `levels[i].count > 0`.
3. Every `levels[i].total_qty` equals the exact sum of `leaves_qty` along its FIFO linked list.
4. `arena.active_count()` equals the sum of `levels[i].count` across both sides (zero leaks).
5. All resting orders have `0 < leaves_qty <= original_qty`.

## 5 Interview Questions & Answers
1. **Why use `u32` arena indices instead of `Box<Order>` or `Rc<RefCell<Order>>`?**
   - `u32` handles are 4 bytes (half the size of a 64-bit pointer), keep all orders contiguous in a single `Vec` for cache locality, avoid refcount/borrow-check overhead, and allow $O(1)$ intrusive doubly-linked list removal without `unsafe`.
2. **How do you find the best bid and best ask in a bitmap?**
   - Bids scan the `u64` bitmap from the highest word down using `63 - word.leading_zeros()`; asks scan from the lowest word up using `word.trailing_zeros()`.
3. **Why does reducing quantity keep FIFO priority while increasing quantity loses it?**
   - Reducing size cannot disadvantage orders behind you in the queue; increasing size would let a trader jump ahead of existing resting liquidity with newly added size.
4. **How do you prove zero heap allocations on the hot path?**
   - Wrap `std::alloc::System` in a custom `#[global_allocator]` with an atomic counter, enable tracking after warmup, run 5,000+ orders/cancels, and assert `ALLOC_COUNT == 0`.
5. **What is differential testing and why use it on a matching engine?**
   - Running identical random command streams through both the optimized arena/bitmap engine and a simple `BTreeMap<Price, VecDeque<Order>>` reference model, asserting byte-identical `Event` streams after every message.
