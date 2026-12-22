//! Single-threaded deterministic Limit Order Book matching engine.
//! Zero heap allocations on the hot path after `OrderBook::new`.

use crate::arena::{OrderArena, OrderIdMap, OrderNode, NULL_HANDLE};
use crate::ladder::SideLadder;
use crate::types::{
    BookConfig, Command, Event, NewOrder, OrderId, OrderType, Price, Qty, RejectReason, SeqNo,
    Side, TraderId,
};

#[derive(Debug, Clone)]
pub struct OrderBook {
    pub cfg: BookConfig,
    arena: OrderArena,
    id_map: OrderIdMap,
    bids: SideLadder,
    asks: SideLadder,
    next_seq: u64,
    num_ticks: usize,
}

impl OrderBook {
    #[must_use]
    pub fn new(cfg: BookConfig) -> Self {
        assert!(cfg.tick_size > 0, "tick_size must be positive");
        assert!(cfg.lot_size > 0, "lot_size must be positive");
        assert!(
            cfg.max_price.0 >= cfg.min_price.0,
            "max_price must be >= min_price"
        );
        let span = cfg.max_price.0 - cfg.min_price.0;
        let num_ticks = usize::try_from(span / cfg.tick_size + 1).expect("tick range fits usize");

        Self {
            cfg,
            arena: OrderArena::with_capacity(cfg.max_orders),
            id_map: OrderIdMap::with_capacity(cfg.max_orders),
            bids: SideLadder::new(num_ticks, true),
            asks: SideLadder::new(num_ticks, false),
            next_seq: 1,
            num_ticks,
        }
    }

    #[inline]
    fn next_seq(&mut self) -> SeqNo {
        let s = SeqNo(self.next_seq);
        self.next_seq += 1;
        s
    }

    #[inline]
    fn price_to_idx(&self, price: Price) -> Result<usize, RejectReason> {
        if price.0 < self.cfg.min_price.0 || price.0 > self.cfg.max_price.0 {
            return Err(RejectReason::PriceOutOfRange);
        }
        let offset = price.0 - self.cfg.min_price.0;
        if offset % self.cfg.tick_size != 0 {
            return Err(RejectReason::InvalidTickSize);
        }
        Ok((offset / self.cfg.tick_size) as usize)
    }

    #[inline]
    #[must_use]
    pub fn idx_to_price(&self, idx: usize) -> Price {
        Price(self.cfg.min_price.0 + (idx as i64) * self.cfg.tick_size)
    }

    #[must_use]
    pub fn best_bid(&self) -> Option<(Price, Qty)> {
        self.bids
            .best_idx
            .map(|idx| (self.idx_to_price(idx), Qty(self.bids.levels[idx].total_qty)))
    }

    #[must_use]
    pub fn best_ask(&self) -> Option<(Price, Qty)> {
        self.asks
            .best_idx
            .map(|idx| (self.idx_to_price(idx), Qty(self.asks.levels[idx].total_qty)))
    }

    #[must_use]
    pub fn active_orders(&self) -> usize {
        self.arena.active_count()
    }

    #[must_use]
    pub fn total_levels(&self) -> usize {
        self.num_ticks
    }

    /// Return whether an order with `id` is currently resting in the book.
    #[must_use]
    pub fn contains_order(&self, id: OrderId) -> bool {
        self.id_map.get(id).is_some()
    }

    /// Return resting order metadata `(side, price, original_qty, leaves_qty, trader)` if active.
    #[must_use]
    pub fn active_order_by_id(&self, id: OrderId) -> Option<(Side, Price, Qty, Qty, TraderId)> {
        let handle = self.id_map.get(id)?;
        let n = self.arena.get(handle);
        if n.active {
            Some((n.side, n.price, n.original_qty, n.leaves_qty, n.trader))
        } else {
            None
        }
    }

    /// Return `(occupied_level_count, total_resting_qty)` across an entire side.
    #[must_use]
    pub fn side_totals(&self, side: Side) -> (usize, u64) {
        let ladder = match side {
            Side::Bid => &self.bids,
            Side::Ask => &self.asks,
        };
        let mut levels = 0usize;
        let mut total_qty = 0u64;
        for (w_idx, &word) in ladder.bitmap.iter().enumerate() {
            let mut w = word;
            while w != 0 {
                let bit = w.trailing_zeros() as usize;
                w &= w - 1;
                let idx = (w_idx << 6) | bit;
                levels += 1;
                total_qty = total_qty.saturating_add(ladder.levels[idx].total_qty);
            }
        }
        (levels, total_qty)
    }

    /// Collect top `depth` levels on a side as `(Price, Qty)`.
    pub fn depth_snapshot(&self, side: Side, depth: usize, out: &mut Vec<(Price, Qty)>) {
        out.clear();
        let ladder = match side {
            Side::Bid => &self.bids,
            Side::Ask => &self.asks,
        };
        if side == Side::Bid {
            for (w_idx, &word) in ladder.bitmap.iter().enumerate().rev() {
                let mut w = word;
                while w != 0 {
                    let bit = 63 - w.leading_zeros() as usize;
                    w &= !(1u64 << bit);
                    let idx = (w_idx << 6) | bit;
                    out.push((self.idx_to_price(idx), Qty(ladder.levels[idx].total_qty)));
                    if out.len() >= depth {
                        return;
                    }
                }
            }
        } else {
            for (w_idx, &word) in ladder.bitmap.iter().enumerate() {
                let mut w = word;
                while w != 0 {
                    let bit = w.trailing_zeros() as usize;
                    w &= w - 1;
                    let idx = (w_idx << 6) | bit;
                    out.push((self.idx_to_price(idx), Qty(ladder.levels[idx].total_qty)));
                    if out.len() >= depth {
                        return;
                    }
                }
            }
        }
    }

    /// Execute a command and append resulting events into `events` (clearing nothing, caller controls buffer).
    pub fn process(&mut self, cmd: Command, events: &mut Vec<Event>) {
        match cmd {
            Command::New(order) => self.handle_new(order, events),
            Command::Cancel { id, ts_ns } => self.handle_cancel(id, ts_ns, events),
            Command::Modify {
                id,
                new_price,
                new_qty,
                ts_ns,
            } => {
                self.handle_modify(id, new_price, new_qty, ts_ns, events);
            }
        }
    }

    fn validate_qty(&self, qty: Qty) -> Result<(), RejectReason> {
        if qty.0 == 0 {
            return Err(RejectReason::ZeroQty);
        }
        if !qty.0.is_multiple_of(self.cfg.lot_size) {
            return Err(RejectReason::InvalidLotSize);
        }
        Ok(())
    }

    fn would_cross(&self, side: Side, price_idx: usize) -> bool {
        match side {
            Side::Bid => self.asks.best_idx.is_some_and(|best_a| price_idx >= best_a),
            Side::Ask => self.bids.best_idx.is_some_and(|best_b| price_idx <= best_b),
        }
    }

    fn check_fok_liquidity(&self, order: &NewOrder, limit_idx: usize) -> Result<(), RejectReason> {
        let opp = match order.side {
            Side::Bid => &self.asks,
            Side::Ask => &self.bids,
        };
        let mut needed = order.qty.0;
        let mut idx_opt = opp.best_idx;
        while let Some(idx) = idx_opt {
            let crosses = match order.side {
                Side::Bid => idx <= limit_idx,
                Side::Ask => idx >= limit_idx,
            };
            if !crosses {
                break;
            }
            let mut cur = opp.levels[idx].head;
            while cur != NULL_HANDLE && needed > 0 {
                let node = self.arena.get(cur);
                if self.cfg.stp_cancel_newest && node.trader == order.trader {
                    return Err(RejectReason::SelfTradePrevented);
                }
                needed = needed.saturating_sub(node.leaves_qty.0);
                cur = node.next;
            }
            if needed == 0 {
                return Ok(());
            }
            idx_opt = Self::next_occupied_idx(opp, idx);
        }
        Err(RejectReason::FokInsufficientLiquidity)
    }

    fn next_occupied_idx(ladder: &SideLadder, cur_idx: usize) -> Option<usize> {
        if ladder.is_bid {
            if cur_idx == 0 {
                return None;
            }
            let prev = cur_idx - 1;
            let w_start = prev >> 6;
            let bit_limit = prev & 63;
            let first_mask = if bit_limit == 63 {
                u64::MAX
            } else {
                (1u64 << (bit_limit + 1)) - 1
            };
            let w0 = ladder.bitmap[w_start] & first_mask;
            if w0 != 0 {
                return Some((w_start << 6) | (63 - w0.leading_zeros() as usize));
            }
            for w_idx in (0..w_start).rev() {
                let w = ladder.bitmap[w_idx];
                if w != 0 {
                    return Some((w_idx << 6) | (63 - w.leading_zeros() as usize));
                }
            }
            None
        } else {
            let next = cur_idx + 1;
            if next >= ladder.levels.len() {
                return None;
            }
            let w_start = next >> 6;
            let first_mask = !((1u64 << (next & 63)) - 1);
            let w0 = ladder.bitmap[w_start] & first_mask;
            if w0 != 0 {
                return Some((w_start << 6) | w0.trailing_zeros() as usize);
            }
            for (offset, &w) in ladder.bitmap.iter().enumerate().skip(w_start + 1) {
                if w != 0 {
                    return Some((offset << 6) | w.trailing_zeros() as usize);
                }
            }
            None
        }
    }

    fn handle_new(&mut self, order: NewOrder, events: &mut Vec<Event>) {
        if let Err(reason) = self.validate_qty(order.qty) {
            let seq = self.next_seq();
            events.push(Event::Reject {
                seq,
                id: order.id,
                reason,
                ts_ns: order.ts_ns,
            });
            return;
        }
        if self.id_map.get(order.id).is_some() {
            let seq = self.next_seq();
            events.push(Event::Reject {
                seq,
                id: order.id,
                reason: RejectReason::DuplicateOrderId,
                ts_ns: order.ts_ns,
            });
            return;
        }

        let limit_idx = if order.order_type == OrderType::Market {
            match order.side {
                Side::Bid => self.num_ticks - 1,
                Side::Ask => 0,
            }
        } else {
            match self.price_to_idx(order.price) {
                Ok(idx) => idx,
                Err(reason) => {
                    let seq = self.next_seq();
                    events.push(Event::Reject {
                        seq,
                        id: order.id,
                        reason,
                        ts_ns: order.ts_ns,
                    });
                    return;
                }
            }
        };

        if order.order_type == OrderType::PostOnly && self.would_cross(order.side, limit_idx) {
            let seq = self.next_seq();
            events.push(Event::Reject {
                seq,
                id: order.id,
                reason: RejectReason::PostOnlyWouldCross,
                ts_ns: order.ts_ns,
            });
            return;
        }

        if order.order_type == OrderType::Market {
            let has_liq = match order.side {
                Side::Bid => self.asks.best_idx.is_some(),
                Side::Ask => self.bids.best_idx.is_some(),
            };
            if !has_liq {
                let seq = self.next_seq();
                events.push(Event::Reject {
                    seq,
                    id: order.id,
                    reason: RejectReason::NoLiquidityForMarketOrder,
                    ts_ns: order.ts_ns,
                });
                return;
            }
        }

        if order.order_type == OrderType::Fok {
            if let Err(reason) = self.check_fok_liquidity(&order, limit_idx) {
                let seq = self.next_seq();
                events.push(Event::Reject {
                    seq,
                    id: order.id,
                    reason,
                    ts_ns: order.ts_ns,
                });
                return;
            }
        }

        // Check arena capacity upfront if order can rest
        if matches!(order.order_type, OrderType::Limit | OrderType::PostOnly)
            && self.arena.active_count() >= self.cfg.max_orders
        {
            let seq = self.next_seq();
            events.push(Event::Reject {
                seq,
                id: order.id,
                reason: RejectReason::ArenaFull,
                ts_ns: order.ts_ns,
            });
            return;
        }

        let seq = self.next_seq();
        events.push(Event::Ack {
            seq,
            id: order.id,
            ts_ns: order.ts_ns,
        });

        let (leaves, stp_hit) = if order.order_type == OrderType::PostOnly {
            (order.qty.0, false)
        } else {
            self.match_incoming(&order, limit_idx, events)
        };

        if stp_hit {
            let seq = self.next_seq();
            events.push(Event::Reject {
                seq,
                id: order.id,
                reason: RejectReason::SelfTradePrevented,
                ts_ns: order.ts_ns,
            });
            return;
        }

        if leaves > 0 {
            if matches!(order.order_type, OrderType::Market | OrderType::Ioc) {
                let seq = self.next_seq();
                events.push(Event::CancelAck {
                    seq,
                    id: order.id,
                    cancelled_qty: Qty(leaves),
                    ts_ns: order.ts_ns,
                });
            } else {
                self.rest_order(order, limit_idx, Qty(leaves), events);
            }
        }
    }

    fn match_incoming(
        &mut self,
        order: &NewOrder,
        limit_idx: usize,
        events: &mut Vec<Event>,
    ) -> (u64, bool) {
        let mut leaves = order.qty.0;
        let opp_side = order.side.opposite();

        while leaves > 0 {
            let best_opp = match order.side {
                Side::Bid => self.asks.best_idx,
                Side::Ask => self.bids.best_idx,
            };
            let Some(opp_idx) = best_opp else {
                break;
            };
            let crosses = match order.side {
                Side::Bid => opp_idx <= limit_idx,
                Side::Ask => opp_idx >= limit_idx,
            };
            if !crosses {
                break;
            }

            let trade_price = self.idx_to_price(opp_idx);
            let mut level_changed = false;

            loop {
                if leaves == 0 {
                    break;
                }
                let head = match order.side {
                    Side::Bid => self.asks.levels[opp_idx].head,
                    Side::Ask => self.bids.levels[opp_idx].head,
                };
                if head == NULL_HANDLE {
                    break;
                }

                let (maker_id, maker_trader, maker_leaves) = {
                    let m = self.arena.get(head);
                    (m.id, m.trader, m.leaves_qty.0)
                };

                if self.cfg.stp_cancel_newest && maker_trader == order.trader {
                    if level_changed {
                        let total = match order.side {
                            Side::Bid => self.asks.levels[opp_idx].total_qty,
                            Side::Ask => self.bids.levels[opp_idx].total_qty,
                        };
                        let seq = self.next_seq();
                        events.push(Event::BookDelta {
                            seq,
                            side: opp_side,
                            price: trade_price,
                            total_qty: Qty(total),
                            ts_ns: order.ts_ns,
                        });
                    }
                    return (leaves, true);
                }

                let fill_qty = leaves.min(maker_leaves);
                leaves -= fill_qty;
                let new_maker_leaves = maker_leaves - fill_qty;
                level_changed = true;

                if new_maker_leaves == 0 {
                    match order.side {
                        Side::Bid => {
                            self.asks
                                .unlink(&mut self.arena, opp_idx, head, Qty(maker_leaves));
                        }
                        Side::Ask => {
                            self.bids
                                .unlink(&mut self.arena, opp_idx, head, Qty(maker_leaves));
                        }
                    }
                    self.id_map.remove(maker_id);
                    self.arena.free(head);
                } else {
                    self.arena.get_mut(head).leaves_qty = Qty(new_maker_leaves);
                    match order.side {
                        Side::Bid => self.asks.levels[opp_idx].total_qty -= fill_qty,
                        Side::Ask => self.bids.levels[opp_idx].total_qty -= fill_qty,
                    }
                }

                let s1 = self.next_seq();
                events.push(Event::Trade {
                    seq: s1,
                    maker_id,
                    taker_id: order.id,
                    aggressor_side: order.side,
                    price: trade_price,
                    qty: Qty(fill_qty),
                    ts_ns: order.ts_ns,
                });
                let s2 = self.next_seq();
                events.push(Event::Fill {
                    seq: s2,
                    order_id: maker_id,
                    side: opp_side,
                    price: trade_price,
                    qty: Qty(fill_qty),
                    leaves_qty: Qty(new_maker_leaves),
                    ts_ns: order.ts_ns,
                });
                let s3 = self.next_seq();
                events.push(Event::Fill {
                    seq: s3,
                    order_id: order.id,
                    side: order.side,
                    price: trade_price,
                    qty: Qty(fill_qty),
                    leaves_qty: Qty(leaves),
                    ts_ns: order.ts_ns,
                });
            }

            if level_changed {
                let total = match order.side {
                    Side::Bid => self.asks.levels[opp_idx].total_qty,
                    Side::Ask => self.bids.levels[opp_idx].total_qty,
                };
                let seq = self.next_seq();
                events.push(Event::BookDelta {
                    seq,
                    side: opp_side,
                    price: trade_price,
                    total_qty: Qty(total),
                    ts_ns: order.ts_ns,
                });
            }
        }

        (leaves, false)
    }

    fn rest_order(
        &mut self,
        order: NewOrder,
        level_idx: usize,
        leaves: Qty,
        events: &mut Vec<Event>,
    ) {
        let node = OrderNode {
            id: order.id,
            trader: order.trader,
            side: order.side,
            price: order.price,
            original_qty: order.qty,
            leaves_qty: leaves,
            prev: NULL_HANDLE,
            next: NULL_HANDLE,
            level_idx: level_idx as u32,
            active: true,
        };
        let Some(handle) = self.arena.alloc(node) else {
            let seq = self.next_seq();
            events.push(Event::Reject {
                seq,
                id: order.id,
                reason: RejectReason::ArenaFull,
                ts_ns: order.ts_ns,
            });
            return;
        };
        let inserted = self.id_map.insert(order.id, handle);
        debug_assert!(inserted);

        let total = match order.side {
            Side::Bid => {
                self.bids
                    .push_back(&mut self.arena, level_idx, handle, leaves);
                self.bids.levels[level_idx].total_qty
            }
            Side::Ask => {
                self.asks
                    .push_back(&mut self.arena, level_idx, handle, leaves);
                self.asks.levels[level_idx].total_qty
            }
        };
        let seq = self.next_seq();
        events.push(Event::BookDelta {
            seq,
            side: order.side,
            price: order.price,
            total_qty: Qty(total),
            ts_ns: order.ts_ns,
        });
    }

    fn handle_cancel(&mut self, id: OrderId, ts_ns: u64, events: &mut Vec<Event>) {
        let Some(handle) = self.id_map.remove(id) else {
            let seq = self.next_seq();
            events.push(Event::Reject {
                seq,
                id,
                reason: RejectReason::OrderNotFound,
                ts_ns,
            });
            return;
        };
        let (side, price, level_idx, leaves) = {
            let n = self.arena.get(handle);
            (n.side, n.price, n.level_idx as usize, n.leaves_qty)
        };
        let total = match side {
            Side::Bid => {
                self.bids.unlink(&mut self.arena, level_idx, handle, leaves);
                self.bids.levels[level_idx].total_qty
            }
            Side::Ask => {
                self.asks.unlink(&mut self.arena, level_idx, handle, leaves);
                self.asks.levels[level_idx].total_qty
            }
        };
        self.arena.free(handle);

        let s1 = self.next_seq();
        events.push(Event::CancelAck {
            seq: s1,
            id,
            cancelled_qty: leaves,
            ts_ns,
        });
        let s2 = self.next_seq();
        events.push(Event::BookDelta {
            seq: s2,
            side,
            price,
            total_qty: Qty(total),
            ts_ns,
        });
    }

    fn handle_modify(
        &mut self,
        id: OrderId,
        new_price: Price,
        new_qty: Qty,
        ts_ns: u64,
        events: &mut Vec<Event>,
    ) {
        if let Err(reason) = self.validate_qty(new_qty) {
            let seq = self.next_seq();
            events.push(Event::Reject {
                seq,
                id,
                reason,
                ts_ns,
            });
            return;
        }
        let new_idx = match self.price_to_idx(new_price) {
            Ok(idx) => idx,
            Err(reason) => {
                let seq = self.next_seq();
                events.push(Event::Reject {
                    seq,
                    id,
                    reason,
                    ts_ns,
                });
                return;
            }
        };
        let Some(handle) = self.id_map.get(id) else {
            let seq = self.next_seq();
            events.push(Event::Reject {
                seq,
                id,
                reason: RejectReason::OrderNotFound,
                ts_ns,
            });
            return;
        };

        let (side, old_price, old_idx, old_leaves, trader) = {
            let n = self.arena.get(handle);
            (
                n.side,
                n.price,
                n.level_idx as usize,
                n.leaves_qty,
                n.trader,
            )
        };

        // Reducing qty at the same price keeps FIFO priority.
        if new_price == old_price && new_qty.0 <= old_leaves.0 {
            let diff = old_leaves.0 - new_qty.0;
            self.arena.get_mut(handle).leaves_qty = new_qty;
            let total = match side {
                Side::Bid => {
                    self.bids.levels[old_idx].total_qty -= diff;
                    self.bids.levels[old_idx].total_qty
                }
                Side::Ask => {
                    self.asks.levels[old_idx].total_qty -= diff;
                    self.asks.levels[old_idx].total_qty
                }
            };
            let s1 = self.next_seq();
            events.push(Event::ModifyAck {
                seq: s1,
                id,
                new_price,
                new_qty,
                kept_priority: true,
                ts_ns,
            });
            if diff > 0 {
                let s2 = self.next_seq();
                events.push(Event::BookDelta {
                    seq: s2,
                    side,
                    price: new_price,
                    total_qty: Qty(total),
                    ts_ns,
                });
            }
            return;
        }

        // Changing price or increasing qty loses queue priority (cancel/replace).
        self.id_map.remove(id);
        let old_total = match side {
            Side::Bid => {
                self.bids
                    .unlink(&mut self.arena, old_idx, handle, old_leaves);
                self.bids.levels[old_idx].total_qty
            }
            Side::Ask => {
                self.asks
                    .unlink(&mut self.arena, old_idx, handle, old_leaves);
                self.asks.levels[old_idx].total_qty
            }
        };
        self.arena.free(handle);

        let s_ack = self.next_seq();
        events.push(Event::ModifyAck {
            seq: s_ack,
            id,
            new_price,
            new_qty,
            kept_priority: false,
            ts_ns,
        });
        let s_delta = self.next_seq();
        events.push(Event::BookDelta {
            seq: s_delta,
            side,
            price: old_price,
            total_qty: Qty(old_total),
            ts_ns,
        });

        let replaced = NewOrder {
            id,
            trader,
            side,
            order_type: OrderType::Limit,
            price: new_price,
            qty: new_qty,
            ts_ns,
        };
        let (leaves, stp_hit) = self.match_incoming(&replaced, new_idx, events);
        if stp_hit {
            let seq = self.next_seq();
            events.push(Event::Reject {
                seq,
                id,
                reason: RejectReason::SelfTradePrevented,
                ts_ns,
            });
            return;
        }
        if leaves > 0 {
            self.rest_order(replaced, new_idx, Qty(leaves), events);
        }
    }

    /// Last assigned monotonic sequence number (0 before any event).
    #[must_use]
    pub fn last_seq_no(&self) -> u64 {
        self.next_seq.saturating_sub(1)
    }

    /// Deterministic FNV-1a hash of the resting book state PLUS `next_seq`.
    #[must_use]
    pub fn state_hash(&self) -> u64 {
        self.hash_inner(true)
    }

    /// Deterministic FNV-1a hash of ONLY the resting book (levels + FIFO order),
    /// excluding `next_seq` so zero-mutation rejects leave `book_hash` unchanged.
    #[must_use]
    pub fn book_hash(&self) -> u64 {
        self.hash_inner(false)
    }

    fn hash_inner(&self, include_seq: bool) -> u64 {
        let mut h: u64 = 0xCBF2_9CE4_8422_2325;
        let mut mix = |val: u64| {
            h ^= val;
            h = h.wrapping_mul(0x0100_0000_01B3);
        };
        if include_seq {
            mix(self.next_seq);
        }
        for side in [Side::Bid, Side::Ask] {
            let ladder = if side == Side::Bid {
                &self.bids
            } else {
                &self.asks
            };
            for (idx, lvl) in ladder.levels.iter().enumerate() {
                if lvl.count > 0 {
                    mix(idx as u64);
                    mix(lvl.total_qty);
                    let mut cur = lvl.head;
                    while cur != NULL_HANDLE {
                        let n = self.arena.get(cur);
                        mix(n.id.0);
                        mix(n.leaves_qty.0);
                        cur = n.next;
                    }
                }
            }
        }
        h
    }

    /// Check all structural invariants (for tests and differential verification).
    pub fn assert_invariants(&self) {
        if let (Some((bid_px, _)), Some((ask_px, _))) = (self.best_bid(), self.best_ask()) {
            assert!(
                bid_px < ask_px,
                "crossed book: bid {bid_px:?} >= ask {ask_px:?}"
            );
        }
        let mut total_active = 0usize;
        for (is_bid, ladder) in [(true, &self.bids), (false, &self.asks)] {
            for (idx, lvl) in ladder.levels.iter().enumerate() {
                let bit_set = (ladder.bitmap[idx >> 6] & (1u64 << (idx & 63))) != 0;
                assert_eq!(
                    bit_set,
                    lvl.count > 0,
                    "bitmap mismatch at idx {idx} (is_bid={is_bid})"
                );
                let mut sum = 0u64;
                let mut cnt = 0u32;
                let mut cur = lvl.head;
                while cur != NULL_HANDLE {
                    let n = self.arena.get(cur);
                    assert!(n.active, "inactive node in level");
                    assert!(n.leaves_qty.0 > 0, "zero leaves_qty resting");
                    assert!(n.leaves_qty.0 <= n.original_qty.0, "leaves > original");
                    sum = sum.checked_add(n.leaves_qty.0).expect("qty sum overflow");
                    cnt += 1;
                    cur = n.next;
                }
                assert_eq!(sum, lvl.total_qty, "level total_qty mismatch");
                assert_eq!(cnt, lvl.count, "level count mismatch");
                total_active += cnt as usize;
            }
        }
        assert_eq!(
            total_active,
            self.arena.active_count(),
            "arena leak detected"
        );
    }
}
