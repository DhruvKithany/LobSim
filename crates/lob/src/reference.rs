//! Deliberately simple BTreeMap<Price, VecDeque<RefOrder>> reference matching engine
//! used for differential testing against the production arena/bitmap `OrderBook`.

use std::collections::{BTreeMap, HashMap, VecDeque};

use crate::types::{
    BookConfig, Command, Event, NewOrder, OrderId, OrderType, Price, Qty, RejectReason, SeqNo,
    Side, TraderId,
};

#[derive(Debug, Clone)]
struct RefOrder {
    id: OrderId,
    trader: TraderId,
    leaves_qty: Qty,
}

#[derive(Debug, Clone)]
pub struct ReferenceBook {
    cfg: BookConfig,
    bids: BTreeMap<Price, VecDeque<RefOrder>>,
    asks: BTreeMap<Price, VecDeque<RefOrder>>,
    loc: HashMap<OrderId, (Side, Price)>,
    next_seq: u64,
}

impl ReferenceBook {
    #[must_use]
    pub fn new(cfg: BookConfig) -> Self {
        Self {
            cfg,
            bids: BTreeMap::new(),
            asks: BTreeMap::new(),
            loc: HashMap::new(),
            next_seq: 1,
        }
    }

    fn next_seq(&mut self) -> SeqNo {
        let s = SeqNo(self.next_seq);
        self.next_seq += 1;
        s
    }

    fn validate_price(&self, price: Price) -> Result<(), RejectReason> {
        if price.0 < self.cfg.min_price.0 || price.0 > self.cfg.max_price.0 {
            return Err(RejectReason::PriceOutOfRange);
        }
        if (price.0 - self.cfg.min_price.0) % self.cfg.tick_size != 0 {
            return Err(RejectReason::InvalidTickSize);
        }
        Ok(())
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

    fn best_bid(&self) -> Option<Price> {
        self.bids.keys().next_back().copied()
    }

    fn best_ask(&self) -> Option<Price> {
        self.asks.keys().next().copied()
    }

    fn level_total(q: &VecDeque<RefOrder>) -> u64 {
        q.iter().map(|o| o.leaves_qty.0).sum()
    }

    pub fn process(&mut self, cmd: Command, events: &mut Vec<Event>) {
        match cmd {
            Command::New(o) => self.handle_new(o, events),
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
        if self.loc.contains_key(&order.id) {
            let seq = self.next_seq();
            events.push(Event::Reject {
                seq,
                id: order.id,
                reason: RejectReason::DuplicateOrderId,
                ts_ns: order.ts_ns,
            });
            return;
        }
        let limit_price = if order.order_type == OrderType::Market {
            match order.side {
                Side::Bid => self.cfg.max_price,
                Side::Ask => self.cfg.min_price,
            }
        } else {
            if let Err(reason) = self.validate_price(order.price) {
                let seq = self.next_seq();
                events.push(Event::Reject {
                    seq,
                    id: order.id,
                    reason,
                    ts_ns: order.ts_ns,
                });
                return;
            }
            order.price
        };

        if order.order_type == OrderType::PostOnly {
            let crosses = match order.side {
                Side::Bid => self.best_ask().is_some_and(|a| limit_price >= a),
                Side::Ask => self.best_bid().is_some_and(|b| limit_price <= b),
            };
            if crosses {
                let seq = self.next_seq();
                events.push(Event::Reject {
                    seq,
                    id: order.id,
                    reason: RejectReason::PostOnlyWouldCross,
                    ts_ns: order.ts_ns,
                });
                return;
            }
        }

        if order.order_type == OrderType::Market {
            let empty = match order.side {
                Side::Bid => self.asks.is_empty(),
                Side::Ask => self.bids.is_empty(),
            };
            if empty {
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
            let mut needed = order.qty.0;
            let mut stp = false;
            if order.side == Side::Bid {
                for (&px, q) in &self.asks {
                    if px > limit_price {
                        break;
                    }
                    for ro in q {
                        if self.cfg.stp_cancel_newest && ro.trader == order.trader {
                            stp = true;
                            break;
                        }
                        needed = needed.saturating_sub(ro.leaves_qty.0);
                        if needed == 0 {
                            break;
                        }
                    }
                    if stp || needed == 0 {
                        break;
                    }
                }
            } else {
                for (&px, q) in self.bids.iter().rev() {
                    if px < limit_price {
                        break;
                    }
                    for ro in q {
                        if self.cfg.stp_cancel_newest && ro.trader == order.trader {
                            stp = true;
                            break;
                        }
                        needed = needed.saturating_sub(ro.leaves_qty.0);
                        if needed == 0 {
                            break;
                        }
                    }
                    if stp || needed == 0 {
                        break;
                    }
                }
            }
            if stp {
                let seq = self.next_seq();
                events.push(Event::Reject {
                    seq,
                    id: order.id,
                    reason: RejectReason::SelfTradePrevented,
                    ts_ns: order.ts_ns,
                });
                return;
            }
            if needed > 0 {
                let seq = self.next_seq();
                events.push(Event::Reject {
                    seq,
                    id: order.id,
                    reason: RejectReason::FokInsufficientLiquidity,
                    ts_ns: order.ts_ns,
                });
                return;
            }
        }

        if matches!(order.order_type, OrderType::Limit | OrderType::PostOnly)
            && self.loc.len() >= self.cfg.max_orders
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
            self.match_incoming(&order, limit_price, events)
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
                self.rest_order(order, Qty(leaves), events);
            }
        }
    }

    fn match_incoming(
        &mut self,
        order: &NewOrder,
        limit_price: Price,
        events: &mut Vec<Event>,
    ) -> (u64, bool) {
        let mut leaves = order.qty.0;
        let opp_side = order.side.opposite();

        while leaves > 0 {
            let opp_px_opt = match order.side {
                Side::Bid => self.best_ask(),
                Side::Ask => self.best_bid(),
            };
            let Some(opp_px) = opp_px_opt else {
                break;
            };
            let crosses = match order.side {
                Side::Bid => opp_px <= limit_price,
                Side::Ask => opp_px >= limit_price,
            };
            if !crosses {
                break;
            }

            let mut level_changed = false;
            loop {
                if leaves == 0 {
                    break;
                }
                let opp_map = match order.side {
                    Side::Bid => &mut self.asks,
                    Side::Ask => &mut self.bids,
                };
                let Some(q) = opp_map.get_mut(&opp_px) else {
                    break;
                };
                let Some(front) = q.front_mut() else {
                    opp_map.remove(&opp_px);
                    break;
                };
                if self.cfg.stp_cancel_newest && front.trader == order.trader {
                    if level_changed {
                        let total = Self::level_total(q);
                        let seq = self.next_seq();
                        events.push(Event::BookDelta {
                            seq,
                            side: opp_side,
                            price: opp_px,
                            total_qty: Qty(total),
                            ts_ns: order.ts_ns,
                        });
                    }
                    return (leaves, true);
                }

                let maker_id = front.id;
                let fill_qty = leaves.min(front.leaves_qty.0);
                leaves -= fill_qty;
                front.leaves_qty.0 -= fill_qty;
                let maker_leaves = front.leaves_qty.0;
                level_changed = true;

                if maker_leaves == 0 {
                    q.pop_front();
                    self.loc.remove(&maker_id);
                    if q.is_empty() {
                        opp_map.remove(&opp_px);
                    }
                }

                let s1 = self.next_seq();
                events.push(Event::Trade {
                    seq: s1,
                    maker_id,
                    taker_id: order.id,
                    aggressor_side: order.side,
                    price: opp_px,
                    qty: Qty(fill_qty),
                    ts_ns: order.ts_ns,
                });
                let s2 = self.next_seq();
                events.push(Event::Fill {
                    seq: s2,
                    order_id: maker_id,
                    side: opp_side,
                    price: opp_px,
                    qty: Qty(fill_qty),
                    leaves_qty: Qty(maker_leaves),
                    ts_ns: order.ts_ns,
                });
                let s3 = self.next_seq();
                events.push(Event::Fill {
                    seq: s3,
                    order_id: order.id,
                    side: order.side,
                    price: opp_px,
                    qty: Qty(fill_qty),
                    leaves_qty: Qty(leaves),
                    ts_ns: order.ts_ns,
                });
            }

            if level_changed {
                let opp_map = match order.side {
                    Side::Bid => &self.asks,
                    Side::Ask => &self.bids,
                };
                let total = opp_map.get(&opp_px).map_or(0, Self::level_total);
                let seq = self.next_seq();
                events.push(Event::BookDelta {
                    seq,
                    side: opp_side,
                    price: opp_px,
                    total_qty: Qty(total),
                    ts_ns: order.ts_ns,
                });
            }
        }
        (leaves, false)
    }

    fn rest_order(&mut self, order: NewOrder, leaves: Qty, events: &mut Vec<Event>) {
        self.loc.insert(order.id, (order.side, order.price));
        let map = match order.side {
            Side::Bid => &mut self.bids,
            Side::Ask => &mut self.asks,
        };
        let q = map.entry(order.price).or_default();
        q.push_back(RefOrder {
            id: order.id,
            trader: order.trader,
            leaves_qty: leaves,
        });
        let total = Self::level_total(q);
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
        let Some((side, price)) = self.loc.remove(&id) else {
            let seq = self.next_seq();
            events.push(Event::Reject {
                seq,
                id,
                reason: RejectReason::OrderNotFound,
                ts_ns,
            });
            return;
        };
        let map = match side {
            Side::Bid => &mut self.bids,
            Side::Ask => &mut self.asks,
        };
        let q = map.get_mut(&price).expect("located level exists");
        let pos = q.iter().position(|o| o.id == id).expect("order in queue");
        let removed = q.remove(pos).expect("valid pos");
        let total = Self::level_total(q);
        if q.is_empty() {
            map.remove(&price);
        }

        let s1 = self.next_seq();
        events.push(Event::CancelAck {
            seq: s1,
            id,
            cancelled_qty: removed.leaves_qty,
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
        if let Err(reason) = self.validate_price(new_price) {
            let seq = self.next_seq();
            events.push(Event::Reject {
                seq,
                id,
                reason,
                ts_ns,
            });
            return;
        }
        let Some(&(side, old_price)) = self.loc.get(&id) else {
            let seq = self.next_seq();
            events.push(Event::Reject {
                seq,
                id,
                reason: RejectReason::OrderNotFound,
                ts_ns,
            });
            return;
        };

        let map = match side {
            Side::Bid => &mut self.bids,
            Side::Ask => &mut self.asks,
        };
        let q = map.get_mut(&old_price).expect("located level exists");
        let pos = q.iter().position(|o| o.id == id).expect("order in queue");
        let old_leaves = q[pos].leaves_qty;
        let trader = q[pos].trader;

        if new_price == old_price && new_qty.0 <= old_leaves.0 {
            let diff = old_leaves.0 - new_qty.0;
            q[pos].leaves_qty = new_qty;
            let total = Self::level_total(q);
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

        q.remove(pos);
        self.loc.remove(&id);
        let old_total = Self::level_total(q);
        if q.is_empty() {
            map.remove(&old_price);
        }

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
        let (leaves, stp_hit) = self.match_incoming(&replaced, new_price, events);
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
            self.rest_order(replaced, Qty(leaves), events);
        }
    }
}
