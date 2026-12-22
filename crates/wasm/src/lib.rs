//! WebAssembly engine & simulation bindings (`wasm32-unknown-unknown`).
//! Exposes a zero-dependency C-ABI over WASM linear memory for browser Web Workers.

use std::fmt::Write as _;
use std::sync::Mutex;

use backtest::strategies::{
    MarketContext, MarketMakerStrategy, OfiMomentumStrategy, Strategy, TwapStrategy,
};
use flow::{generate_synthetic_flow, FlowConfig};
use lob::{
    BookConfig, Command, Event, NewOrder, OrderBook, OrderId, OrderType, Price, Qty, RejectReason,
    Side, TraderId,
};

const MAX_POSITION: i64 = 100;
const MAX_MANUAL_QTY: u64 = 10_000;
const STRATEGY_INTERVAL: usize = 20;
const TWAP_TARGET_QTY: i64 = 60;
const STRAT_TRADER: TraderId = TraderId(777);
const MANUAL_TRADER: TraderId = TraderId(888);
const STRAT_ID_BASE: u64 = 10_000_000;
const MANUAL_ID_BASE: u64 = 50_000_000;
const MAKER_FEE_BPS: f64 = -0.2;
const TAKER_FEE_BPS: f64 = 0.5;
const MAKER_FEE_RATE: f64 = MAKER_FEE_BPS / 10_000.0; // -0.2 bps rebate
const TAKER_FEE_RATE: f64 = TAKER_FEE_BPS / 10_000.0; // +0.5 bps fee

#[derive(Clone)]
struct BlotterEntry {
    seq: u64,
    ts_ns: u64,
    id: u64,
    side: &'static str,
    ord_type: &'static str,
    limit_px: i64,
    exec_notional: i128,
    orig_qty: u64,
    filled_qty: u64,
    cancelled_qty: u64,
    role: &'static str,
    status: &'static str,
    detail: String,
}

impl BlotterEntry {
    fn display_px(&self) -> f64 {
        if self.filled_qty > 0 {
            self.exec_notional as f64 / self.filled_qty as f64
        } else if self.ord_type == "MKT" {
            0.0
        } else {
            self.limit_px as f64
        }
    }
}

#[derive(Clone)]
struct EventRow {
    seq: u64,
    owner: &'static str, // "MANUAL" | "STRAT" | "FLOW"
    kind: &'static str,  // "ACK" | "CXL" | "REJECT" | "RISK" | "STP"
    msg: String,
}

fn order_type_label(ot: OrderType) -> &'static str {
    match ot {
        OrderType::Limit => "LMT",
        OrderType::Market => "MKT",
        OrderType::Ioc => "IOC",
        OrderType::Fok => "FOK",
        OrderType::PostOnly => "POST",
    }
}

fn side_label(s: Side) -> &'static str {
    if s == Side::Bid {
        "BUY"
    } else {
        "SELL"
    }
}

fn owner_of_id(id: u64) -> &'static str {
    if id >= MANUAL_ID_BASE {
        "MANUAL"
    } else if id >= STRAT_ID_BASE {
        "STRAT"
    } else {
        "FLOW"
    }
}

fn esc_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push('\''),
            '\\' => out.push('/'),
            '\n' | '\r' | '\t' => out.push(' '),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

struct SimInstance {
    book: OrderBook,
    flow: Vec<Command>,
    cursor: usize,
    total_steps: u64,
    flow_id_offset: u64,
    ts_offset: u64,
    seed: u64,
    strat_id: u32,
    param_a_eff: f64,
    param_b_eff: f64,
    mm: MarketMakerStrategy,
    ofi_strat: OfiMomentumStrategy,
    twap: TwapStrategy,
    pos: i64,
    cash: i128,
    fees: f64,
    ofi: i64,
    last_mark_mid: f64,
    last_ts_ns: u64,
    next_strat_id: u64,
    next_manual_id: u64,
    risk_rejects: u64,
    exchange_rejects: u64,
    stp_rejects: u64,
    flow_stp_rejects: u64,
    flow_other_rejects: u64,
    stale_cancels_skipped: u64,
    tracked_order_ids: Vec<OrderId>,
    equity_curve: Vec<f64>,
    equity_cursors: Vec<u64>,
    recent_trades: Vec<(u64, i64, u64, char)>,
    recent_events: Vec<EventRow>,
    blotter: Vec<BlotterEntry>,
}

impl SimInstance {
    fn new(seed: u64, strat_id: u32, param_a: f64, param_b: f64) -> Self {
        let flow = generate_synthetic_flow(FlowConfig::default(), 10_000, seed);
        let safe_a = if param_a.is_finite() { param_a } else { 2.0 };
        let safe_b = if param_b.is_finite() { param_b } else { 0.25 };

        let (param_a_eff, param_b_eff) = match strat_id {
            1 => (
                safe_a.clamp(5.0, 200.0).round(),
                safe_b.clamp(1.0, 50.0).round(),
            ),
            2 => (
                safe_a.clamp(1.0, 20.0).round(),
                safe_b.clamp(50.0, 1000.0).round(),
            ),
            _ => (safe_a.clamp(1.0, 20.0), safe_b.clamp(0.0, 2.0)),
        };

        let mm = MarketMakerStrategy {
            base_half_spread: if strat_id == 0 { param_a_eff } else { 2.0 },
            inventory_skew: if strat_id == 0 { param_b_eff } else { 0.25 },
            ..MarketMakerStrategy::default()
        };
        let ofi_strat = OfiMomentumStrategy {
            threshold: if strat_id == 1 {
                param_a_eff as i64
            } else {
                25
            },
            order_qty: if strat_id == 1 { param_b_eff as u64 } else { 5 },
            ..OfiMomentumStrategy::default()
        };
        let twap = TwapStrategy::new(
            TWAP_TARGET_QTY,
            if strat_id == 2 { param_a_eff as u64 } else { 5 },
            if strat_id == 2 {
                (param_b_eff as u64) * 1_000_000
            } else {
                150_000_000
            },
        );

        Self {
            book: OrderBook::new(BookConfig::default()),
            flow,
            cursor: 0,
            total_steps: 0,
            flow_id_offset: 0,
            ts_offset: 0,
            seed,
            strat_id,
            param_a_eff,
            param_b_eff,
            mm,
            ofi_strat,
            twap,
            pos: 0,
            cash: 0,
            fees: 0.0,
            ofi: 0,
            last_mark_mid: 10_000.0,
            last_ts_ns: 1_000_000,
            next_strat_id: STRAT_ID_BASE,
            next_manual_id: MANUAL_ID_BASE,
            risk_rejects: 0,
            exchange_rejects: 0,
            stp_rejects: 0,
            flow_stp_rejects: 0,
            flow_other_rejects: 0,
            stale_cancels_skipped: 0,
            tracked_order_ids: Vec::new(),
            equity_curve: vec![0.0],
            equity_cursors: vec![0],
            recent_trades: Vec::new(),
            recent_events: Vec::new(),
            blotter: Vec::new(),
        }
    }

    fn current_two_sided_mid(&self) -> Option<f64> {
        match (self.book.best_bid(), self.book.best_ask()) {
            (Some((b, _)), Some((a, _))) => Some((b.0 + a.0) as f64 * 0.5),
            _ => None,
        }
    }

    fn refresh_mid(&mut self) {
        if let Some(m) = self.current_two_sided_mid() {
            self.last_mark_mid = m;
        }
    }

    fn current_equity(&self) -> f64 {
        (self.cash as f64) + (self.pos as f64) * self.last_mark_mid - self.fees
    }

    fn push_equity_point(&mut self) {
        let eq = self.current_equity();
        if self.equity_cursors.last().copied() == Some(self.total_steps) {
            if let Some(last) = self.equity_curve.last_mut() {
                *last = eq;
            }
            return;
        }
        self.equity_curve.push(eq);
        self.equity_cursors.push(self.total_steps);
        if self.equity_curve.len() > 240 {
            self.equity_curve.remove(0);
            self.equity_cursors.remove(0);
        }
    }

    fn push_event(&mut self, row: EventRow) {
        self.recent_events.push(row);
        if self.recent_events.len() > 80 {
            self.recent_events.remove(0);
        }
    }

    fn push_blotter(&mut self, entry: BlotterEntry) {
        self.blotter.push(entry);
        if self.blotter.len() > 80 {
            self.blotter.remove(0);
        }
    }

    fn update_blotter_fill(&mut self, id: u64, price: Price, qty: Qty, ts_ns: u64) {
        let still_resting = self.book.contains_order(OrderId(id));
        if let Some(entry) = self.blotter.iter_mut().rev().find(|e| e.id == id) {
            entry.filled_qty = entry.filled_qty.saturating_add(qty.0);
            entry.exec_notional += i128::from(price.0) * i128::from(qty.0);
            entry.ts_ns = entry.ts_ns.max(ts_ns);
            if still_resting {
                let leaves = entry.orig_qty.saturating_sub(entry.filled_qty);
                entry.status = "PARTIAL";
                entry.detail = format!(
                    "Filled {}/{}, {} resting",
                    entry.filled_qty, entry.orig_qty, leaves
                );
            } else if entry.filled_qty >= entry.orig_qty {
                entry.status = "FILLED";
                entry.detail = format!("Filled {}/{} lots", entry.filled_qty, entry.orig_qty);
            } else {
                let rem = entry.orig_qty.saturating_sub(entry.filled_qty);
                entry.status = "PARTIAL";
                entry.detail = format!(
                    "Filled {}/{}, {} cancelled",
                    entry.filled_qty, entry.orig_qty, rem
                );
            }
        }
    }

    fn update_blotter_cancel(
        &mut self,
        id: u64,
        cancelled_qty: u64,
        ts_ns: u64,
        reason: Option<&str>,
    ) {
        if let Some(entry) = self.blotter.iter_mut().rev().find(|e| e.id == id) {
            entry.cancelled_qty = entry.cancelled_qty.saturating_add(cancelled_qty);
            entry.ts_ns = entry.ts_ns.max(ts_ns);
            if entry.filled_qty > 0 && entry.filled_qty < entry.orig_qty {
                entry.status = "PARTIAL";
                entry.detail = match reason {
                    Some(r) => format!(
                        "Filled {}/{}, {} cancelled ({r})",
                        entry.filled_qty, entry.orig_qty, entry.cancelled_qty
                    ),
                    None => format!(
                        "Filled {}/{}, {} cancelled",
                        entry.filled_qty, entry.orig_qty, entry.cancelled_qty
                    ),
                };
            } else if entry.filled_qty >= entry.orig_qty {
                entry.status = "FILLED";
                entry.detail = format!("Filled {}/{} lots", entry.filled_qty, entry.orig_qty);
            } else {
                entry.status = "CANCELLED";
                entry.detail = match reason {
                    Some(r) => format!("Cancelled {} lots ({r})", entry.cancelled_qty),
                    None => format!("Cancelled {}/{} lots", entry.cancelled_qty, entry.orig_qty),
                };
            }
        }
    }

    fn prune_and_open_qty(&mut self) -> (i64, i64) {
        let book = &self.book;
        let mut open_bid = 0i64;
        let mut open_ask = 0i64;
        self.tracked_order_ids.retain(|&oid| {
            if let Some((side, _, _, leaves, _)) = book.active_order_by_id(oid) {
                if side == Side::Bid {
                    open_bid += leaves.0 as i64;
                } else {
                    open_ask += leaves.0 as i64;
                }
                true
            } else {
                false
            }
        });
        (open_bid, open_ask)
    }

    fn check_risk(&mut self, side: Side, qty: u64) -> Result<(), String> {
        if qty == 0 {
            return Err("quantity must be > 0".to_string());
        }
        if qty > MAX_MANUAL_QTY {
            return Err(format!("quantity exceeds safe cap ({MAX_MANUAL_QTY} lots)"));
        }
        let (open_bid, open_ask) = self.prune_and_open_qty();
        let q = i64::try_from(qty).unwrap_or(i64::MAX / 2);
        match side {
            Side::Bid => {
                let projected = self.pos.saturating_add(open_bid).saturating_add(q);
                if projected > MAX_POSITION {
                    return Err(format!(
                        "pos {} + open bid {} + {} > +{} limit",
                        self.pos, open_bid, qty, MAX_POSITION
                    ));
                }
            }
            Side::Ask => {
                let projected = self.pos.saturating_sub(open_ask).saturating_sub(q);
                if projected < -MAX_POSITION {
                    return Err(format!(
                        "pos {} - open ask {} - {} < -{} limit",
                        self.pos, open_ask, qty, MAX_POSITION
                    ));
                }
            }
        }
        Ok(())
    }

    fn cancel_stale_strat_quotes(&mut self, ts_ns: u64, events: &mut Vec<Event>) {
        let stale: Vec<OrderId> = self
            .tracked_order_ids
            .iter()
            .copied()
            .filter(|id| {
                id.0 >= STRAT_ID_BASE && id.0 < MANUAL_ID_BASE && self.book.contains_order(*id)
            })
            .collect();
        for oid in stale {
            let meta = self.book.active_order_by_id(oid);
            events.clear();
            self.book
                .process(Command::Cancel { id: oid, ts_ns }, events);
            self.record_events(events);
            if let Some((_, _, _, leaves, _)) = meta {
                self.update_blotter_cancel(oid.0, leaves.0, ts_ns, Some("requote"));
            }
        }
        let _ = self.prune_and_open_qty();
    }

    #[allow(clippy::too_many_arguments)]
    fn submit_tracked_order(
        &mut self,
        is_manual: bool,
        side: Side,
        order_type: OrderType,
        price: Price,
        qty: Qty,
        ts_ns: u64,
        events: &mut Vec<Event>,
    ) {
        let role = if is_manual { "MANUAL" } else { "STRAT" };
        let trader = if is_manual {
            MANUAL_TRADER
        } else {
            STRAT_TRADER
        };
        let oid_val = if is_manual {
            let v = self.next_manual_id;
            self.next_manual_id += 1;
            v
        } else {
            let v = self.next_strat_id;
            self.next_strat_id += 1;
            v
        };
        let oid = OrderId(oid_val);

        if let Err(reason) = self.check_risk(side, qty.0) {
            self.risk_rejects += 1;
            self.push_event(EventRow {
                seq: 0,
                owner: role,
                kind: "RISK",
                msg: format!(
                    "#{} {} {}@{}: {reason}",
                    oid.0,
                    side_label(side),
                    qty.0,
                    price.0
                ),
            });
            self.push_blotter(BlotterEntry {
                seq: 0,
                ts_ns,
                id: oid.0,
                side: side_label(side),
                ord_type: order_type_label(order_type),
                limit_px: if order_type == OrderType::Market {
                    0
                } else {
                    price.0
                },
                exec_notional: 0,
                orig_qty: qty.0,
                filled_qty: 0,
                cancelled_qty: 0,
                role,
                status: "RISK_REJECT",
                detail: reason,
            });
            return;
        }

        events.clear();
        self.book.process(
            Command::New(NewOrder {
                id: oid,
                trader,
                side,
                order_type,
                price,
                qty,
                ts_ns,
            }),
            events,
        );

        let mut filled_qty = 0u64;
        let mut exec_notional = 0i128;
        let mut cancelled_qty = 0u64;
        let mut rejected_reason: Option<RejectReason> = None;
        let mut ack_seq = 0u64;
        for &ev in events.iter() {
            match ev {
                Event::Ack { seq, .. } => ack_seq = seq.0,
                Event::Fill {
                    order_id,
                    price: fpx,
                    qty: fqty,
                    ..
                } if order_id == oid => {
                    filled_qty = filled_qty.saturating_add(fqty.0);
                    exec_notional += i128::from(fpx.0) * i128::from(fqty.0);
                }
                Event::CancelAck {
                    id,
                    cancelled_qty: cq,
                    ..
                } if id == oid => {
                    cancelled_qty = cancelled_qty.saturating_add(cq.0);
                }
                Event::Reject { seq, reason, .. } => {
                    ack_seq = seq.0;
                    rejected_reason = Some(reason);
                }
                _ => {}
            }
        }

        // Push blotter entry before record_events updates any resting maker order that we hit.
        let resting = self.book.contains_order(oid);
        if resting {
            self.tracked_order_ids.push(oid);
        }

        let (status, detail) = if let Some(reason) = rejected_reason {
            if reason == RejectReason::SelfTradePrevented {
                self.stp_rejects += 1;
                (
                    "REJECT",
                    "Self-trade prevented (cancel-newest); rests/cancels same trader".to_string(),
                )
            } else {
                self.exchange_rejects += 1;
                ("REJECT", reason.to_string())
            }
        } else if resting && filled_qty > 0 {
            let leaves = qty.0.saturating_sub(filled_qty);
            (
                "PARTIAL",
                format!("Filled {filled_qty}/{}, {leaves} resting", qty.0),
            )
        } else if resting {
            ("RESTING", format!("Resting on book ({} lots)", qty.0))
        } else if filled_qty >= qty.0 {
            ("FILLED", format!("Filled {filled_qty}/{} lots", qty.0))
        } else if filled_qty > 0 {
            let rem = if cancelled_qty > 0 {
                cancelled_qty
            } else {
                qty.0.saturating_sub(filled_qty)
            };
            (
                "PARTIAL",
                format!("Filled {filled_qty}/{}, {rem} cancelled", qty.0),
            )
        } else {
            let rem = if cancelled_qty > 0 {
                cancelled_qty
            } else {
                qty.0
            };
            ("CANCELLED", format!("No fill; {rem} cancelled"))
        };

        self.push_blotter(BlotterEntry {
            seq: ack_seq,
            ts_ns,
            id: oid.0,
            side: side_label(side),
            ord_type: order_type_label(order_type),
            limit_px: if order_type == OrderType::Market {
                0
            } else {
                price.0
            },
            exec_notional,
            orig_qty: qty.0,
            filled_qty,
            cancelled_qty,
            role,
            status,
            detail,
        });

        self.record_events(events);
        self.refresh_mid();
    }

    fn remap_flow_cmd(&self, cmd: Command) -> Command {
        match cmd {
            Command::New(mut o) => {
                o.id = OrderId(o.id.0 + self.flow_id_offset);
                o.ts_ns = o.ts_ns.saturating_add(self.ts_offset);
                Command::New(o)
            }
            Command::Cancel { id, ts_ns } => Command::Cancel {
                id: OrderId(id.0 + self.flow_id_offset),
                ts_ns: ts_ns.saturating_add(self.ts_offset),
            },
            Command::Modify {
                id,
                new_price,
                new_qty,
                ts_ns,
            } => Command::Modify {
                id: OrderId(id.0 + self.flow_id_offset),
                new_price,
                new_qty,
                ts_ns: ts_ns.saturating_add(self.ts_offset),
            },
        }
    }

    fn step(&mut self, n_steps: u32) {
        let mut events = Vec::with_capacity(16);

        for _ in 0..n_steps {
            if self.cursor >= self.flow.len() {
                self.cursor = 0;
                self.flow_id_offset = self.flow_id_offset.saturating_add(200_000);
                self.ts_offset = self.last_ts_ns.saturating_add(1_000);
            }
            let cmd = self.remap_flow_cmd(self.flow[self.cursor]);
            self.cursor += 1;
            self.total_steps += 1;

            if let Command::Cancel { id, ts_ns } = cmd {
                self.last_ts_ns = self.last_ts_ns.max(ts_ns);
                if !self.book.contains_order(id) {
                    self.stale_cancels_skipped += 1;
                    continue;
                }
            }

            if let Command::New(o) = cmd {
                self.ofi += if o.side == Side::Bid {
                    o.qty.0 as i64
                } else {
                    -(o.qty.0 as i64)
                };
            }
            let cmd_ts = match cmd {
                Command::New(o) => o.ts_ns,
                Command::Cancel { ts_ns, .. } | Command::Modify { ts_ns, .. } => ts_ns,
            };
            self.last_ts_ns = self.last_ts_ns.max(cmd_ts);

            events.clear();
            self.book.process(cmd, &mut events);
            self.record_events(&events);
            self.refresh_mid();

            if self.total_steps.is_multiple_of(STRATEGY_INTERVAL as u64) {
                if self.strat_id == 0 {
                    self.cancel_stale_strat_quotes(cmd_ts, &mut events);
                }
                let ctx = MarketContext {
                    ts_ns: cmd_ts,
                    best_bid: self.book.best_bid(),
                    best_ask: self.book.best_ask(),
                    mid_ticks: self.last_mark_mid,
                    position: self.pos,
                    order_flow_imbalance: self.ofi,
                };
                self.ofi = 0;
                let orders = match self.strat_id {
                    1 => self.ofi_strat.on_tick(&ctx),
                    2 => self.twap.on_tick(&ctx),
                    _ => self.mm.on_tick(&ctx),
                };
                for so in orders {
                    self.submit_tracked_order(
                        false,
                        so.side,
                        so.order_type,
                        so.price,
                        so.qty,
                        cmd_ts,
                        &mut events,
                    );
                }
                self.push_equity_point();
            }
        }
        let _ = self.prune_and_open_qty();
        if n_steps > 0 {
            self.push_equity_point();
        }
    }

    fn cancel_order(&mut self, order_id: u64) {
        let oid = OrderId(order_id);
        let ts_ns = self.last_ts_ns.saturating_add(1_000);
        self.last_ts_ns = ts_ns;
        let meta = self.book.active_order_by_id(oid);
        let mut events = Vec::new();
        self.book
            .process(Command::Cancel { id: oid, ts_ns }, &mut events);
        self.record_events(&events);
        self.refresh_mid();
        let _ = self.prune_and_open_qty();

        if let Some((_, _, _, leaves, _)) = meta {
            self.update_blotter_cancel(order_id, leaves.0, ts_ns, None);
        } else {
            self.exchange_rejects += 1;
            self.push_blotter(BlotterEntry {
                seq: 0,
                ts_ns,
                id: order_id,
                side: "—",
                ord_type: "CXL",
                limit_px: 0,
                exec_notional: 0,
                orig_qty: 0,
                filled_qty: 0,
                cancelled_qty: 0,
                role: "MANUAL",
                status: "REJECT",
                detail: "Order not found (already filled or cancelled)".to_string(),
            });
        }
    }

    fn cancel_all_manual(&mut self) {
        let ids: Vec<u64> = self
            .tracked_order_ids
            .iter()
            .filter(|id| id.0 >= MANUAL_ID_BASE && self.book.contains_order(**id))
            .map(|id| id.0)
            .collect();
        for id in ids {
            self.cancel_order(id);
        }
    }

    fn record_events(&mut self, events: &[Event]) {
        for &ev in events {
            match ev {
                Event::Trade {
                    maker_id,
                    taker_id,
                    aggressor_side,
                    price,
                    qty,
                    ts_ns,
                    ..
                } => {
                    let side_ch = if aggressor_side == Side::Bid {
                        'B'
                    } else {
                        'S'
                    };
                    self.recent_trades.push((ts_ns, price.0, qty.0, side_ch));
                    if self.recent_trades.len() > 80 {
                        self.recent_trades.remove(0);
                    }
                    let is_maker = maker_id.0 >= STRAT_ID_BASE;
                    let is_taker = taker_id.0 >= STRAT_ID_BASE;
                    if is_maker {
                        self.apply_fill(aggressor_side.opposite(), price, qty, true);
                        self.update_blotter_fill(maker_id.0, price, qty, ts_ns);
                    }
                    if is_taker {
                        self.apply_fill(aggressor_side, price, qty, false);
                    }
                }
                Event::Reject {
                    seq, id, reason, ..
                } => {
                    let owner = owner_of_id(id.0);
                    if owner == "FLOW" {
                        if reason == RejectReason::SelfTradePrevented {
                            self.flow_stp_rejects += 1;
                        } else {
                            self.flow_other_rejects += 1;
                        }
                    } else {
                        let kind = if reason == RejectReason::SelfTradePrevented {
                            "STP"
                        } else {
                            "REJECT"
                        };
                        self.push_event(EventRow {
                            seq: seq.0,
                            owner,
                            kind,
                            msg: format!("#{}: {reason}", id.0),
                        });
                    }
                }
                Event::Ack { seq, id, .. } if id.0 >= STRAT_ID_BASE => {
                    self.push_event(EventRow {
                        seq: seq.0,
                        owner: owner_of_id(id.0),
                        kind: "ACK",
                        msg: format!("#{}", id.0),
                    });
                }
                Event::CancelAck {
                    seq,
                    id,
                    cancelled_qty,
                    ..
                } if id.0 >= STRAT_ID_BASE => {
                    self.push_event(EventRow {
                        seq: seq.0,
                        owner: owner_of_id(id.0),
                        kind: "CXL",
                        msg: format!("#{} ({} lots)", id.0, cancelled_qty.0),
                    });
                }
                _ => {}
            }
        }
    }

    fn apply_fill(&mut self, side: Side, price: Price, qty: Qty, is_maker: bool) {
        let q = qty.0 as i64;
        if side == Side::Bid {
            self.pos += q;
            self.cash -= i128::from(price.0) * i128::from(qty.0);
        } else {
            self.pos -= q;
            self.cash += i128::from(price.0) * i128::from(qty.0);
        }
        let rate = if is_maker {
            MAKER_FEE_RATE
        } else {
            TAKER_FEE_RATE
        };
        self.fees += (price.0 as f64) * (qty.0 as f64) * rate;
    }

    fn snapshot_json(&self) -> String {
        let mut bids = Vec::with_capacity(24);
        let mut asks = Vec::with_capacity(24);
        self.book.depth_snapshot(Side::Bid, 24, &mut bids);
        self.book.depth_snapshot(Side::Ask, 24, &mut asks);
        let (bid_levels_total, total_bid_qty) = self.book.side_totals(Side::Bid);
        let (ask_levels_total, total_ask_qty) = self.book.side_totals(Side::Ask);

        let mut open_bid_qty = 0i64;
        let mut open_ask_qty = 0i64;
        let mut open_orders_json = String::from("[");
        let mut open_written = 0usize;

        for &oid in self.tracked_order_ids.iter().rev() {
            if let Some((side, px, orig, leaves, trader)) = self.book.active_order_by_id(oid) {
                if side == Side::Bid {
                    open_bid_qty += leaves.0 as i64;
                } else {
                    open_ask_qty += leaves.0 as i64;
                }
                if open_written < 50 {
                    if open_written > 0 {
                        open_orders_json.push(',');
                    }
                    let role = if trader == MANUAL_TRADER {
                        "MANUAL"
                    } else {
                        "STRAT"
                    };
                    let _ = write!(
                        open_orders_json,
                        "{{\"id\":{},\"side\":\"{}\",\"px\":{},\"orig_qty\":{},\"leaves_qty\":{},\"role\":\"{}\"}}",
                        oid.0,
                        side_label(side),
                        px.0,
                        orig.0,
                        leaves.0,
                        role
                    );
                    open_written += 1;
                }
            }
        }
        open_orders_json.push(']');

        let mid_opt = self.current_two_sided_mid();
        let mid_json = match mid_opt {
            Some(m) => format!("{m:.2}"),
            None => "null".to_string(),
        };
        let eq = self.current_equity();
        let mut out = String::from("{");
        let _ = write!(
            out,
            "\"cursor\":{},\"total_steps\":{},\"last_seq\":{},\"active_orders\":{},\"state_hash\":\"0x{:016x}\",\"book_hash\":\"0x{:016x}\",\"mid\":{},\"two_sided\":{},\"pos\":{},\"max_position\":{},\"max_manual_qty\":{},\"strategy_interval\":{},\"twap_target\":{},\"maker_fee_bps\":{:.2},\"taker_fee_bps\":{:.2},\"open_bid_qty\":{},\"open_ask_qty\":{},\"equity\":{:.2},\"fees\":{:.2},\"risk_rejects\":{},\"exchange_rejects\":{},\"stp_rejects\":{},\"flow_stp_rejects\":{},\"flow_other_rejects\":{},\"stale_cancels_skipped\":{},\"bid_levels_total\":{},\"ask_levels_total\":{},\"total_bid_qty\":{},\"total_ask_qty\":{},\"seed\":{},\"strat_id\":{},\"param_a\":{:.4},\"param_b\":{:.4}",
            self.cursor,
            self.total_steps,
            self.book.last_seq_no(),
            self.book.active_orders(),
            self.book.state_hash(),
            self.book.book_hash(),
            mid_json,
            mid_opt.is_some(),
            self.pos,
            MAX_POSITION,
            MAX_MANUAL_QTY,
            STRATEGY_INTERVAL,
            TWAP_TARGET_QTY,
            MAKER_FEE_BPS,
            TAKER_FEE_BPS,
            open_bid_qty,
            open_ask_qty,
            eq,
            self.fees,
            self.risk_rejects,
            self.exchange_rejects,
            self.stp_rejects,
            self.flow_stp_rejects,
            self.flow_other_rejects,
            self.stale_cancels_skipped,
            bid_levels_total,
            ask_levels_total,
            total_bid_qty,
            total_ask_qty,
            self.seed,
            self.strat_id,
            self.param_a_eff,
            self.param_b_eff
        );
        out.push_str(",\"bids\":[");
        for (i, (p, q)) in bids.iter().enumerate() {
            let _ = write!(
                out,
                "[{},{}]{}",
                p.0,
                q.0,
                if i + 1 < bids.len() { "," } else { "" }
            );
        }
        out.push_str("],\"asks\":[");
        for (i, (p, q)) in asks.iter().enumerate() {
            let _ = write!(
                out,
                "[{},{}]{}",
                p.0,
                q.0,
                if i + 1 < asks.len() { "," } else { "" }
            );
        }
        out.push_str("],\"trades\":[");
        for (i, &(ts, px, qty, s)) in self.recent_trades.iter().rev().enumerate() {
            let _ = write!(
                out,
                "{{\"ts\":{},\"px\":{},\"qty\":{},\"side\":\"{}\"}}{}",
                ts,
                px,
                qty,
                s,
                if i + 1 < self.recent_trades.len() {
                    ","
                } else {
                    ""
                }
            );
        }
        out.push_str("],\"equity_curve\":[");
        for (i, v) in self.equity_curve.iter().enumerate() {
            let _ = write!(
                out,
                "{v:.2}{}",
                if i + 1 < self.equity_curve.len() {
                    ","
                } else {
                    ""
                }
            );
        }
        out.push_str("],\"equity_cursors\":[");
        for (i, c) in self.equity_cursors.iter().enumerate() {
            let _ = write!(
                out,
                "{c}{}",
                if i + 1 < self.equity_cursors.len() {
                    ","
                } else {
                    ""
                }
            );
        }
        out.push_str("],\"events\":[");
        for (i, ev) in self.recent_events.iter().rev().enumerate() {
            let _ = write!(
                out,
                "{{\"seq\":{},\"owner\":\"{}\",\"kind\":\"{}\",\"msg\":\"{}\"}}{}",
                ev.seq,
                ev.owner,
                ev.kind,
                esc_json(&ev.msg),
                if i + 1 < self.recent_events.len() {
                    ","
                } else {
                    ""
                }
            );
        }
        out.push_str("],\"open_orders\":");
        out.push_str(&open_orders_json);
        out.push_str(",\"blotter\":[");
        for (i, b) in self.blotter.iter().rev().enumerate() {
            let _ = write!(
                out,
                "{{\"seq\":{},\"ts\":{},\"id\":{},\"side\":\"{}\",\"type\":\"{}\",\"px\":{:.2},\"qty\":{},\"filled_qty\":{},\"role\":\"{}\",\"status\":\"{}\",\"detail\":\"{}\"}}{}",
                b.seq,
                b.ts_ns,
                b.id,
                b.side,
                b.ord_type,
                b.display_px(),
                b.orig_qty,
                b.filled_qty,
                b.role,
                b.status,
                esc_json(&b.detail),
                if i + 1 < self.blotter.len() { "," } else { "" }
            );
        }
        out.push_str("]}");
        out
    }
}

fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn generate_bench_workload(n: usize, seed: u64) -> Vec<Command> {
    let mut rng = seed;
    let mut cmds = Vec::with_capacity(n);
    let mut next_id = 1u64;
    let mut live_ids: Vec<u64> = Vec::with_capacity(n / 2);

    for i in 0..200u64 {
        let side = if i % 2 == 0 { Side::Bid } else { Side::Ask };
        let px = if side == Side::Bid {
            9_990 - (i % 20) as i64
        } else {
            10_010 + (i % 20) as i64
        };
        let id = next_id;
        next_id += 1;
        live_ids.push(id);
        cmds.push(Command::New(NewOrder {
            id: OrderId(id),
            trader: TraderId(1 + (i % 10)),
            side,
            order_type: OrderType::Limit,
            price: Price(px),
            qty: Qty(10),
            ts_ns: i * 1_000,
        }));
    }

    for step in 200..n as u64 {
        let r = splitmix64(&mut rng) % 100;
        let ts_ns = step * 1_000;
        if r < 45 || live_ids.is_empty() {
            let id = next_id;
            next_id += 1;
            let side = if (splitmix64(&mut rng) & 1) == 0 {
                Side::Bid
            } else {
                Side::Ask
            };
            let px = if side == Side::Bid {
                9_975 + (splitmix64(&mut rng) % 24) as i64
            } else {
                10_002 + (splitmix64(&mut rng) % 24) as i64
            };
            live_ids.push(id);
            cmds.push(Command::New(NewOrder {
                id: OrderId(id),
                trader: TraderId(1 + (splitmix64(&mut rng) % 16)),
                side,
                order_type: OrderType::Limit,
                price: Price(px),
                qty: Qty(1 + (splitmix64(&mut rng) % 15)),
                ts_ns,
            }));
        } else if r < 85 {
            let idx = (splitmix64(&mut rng) as usize) % live_ids.len();
            let id = live_ids.swap_remove(idx);
            cmds.push(Command::Cancel {
                id: OrderId(id),
                ts_ns,
            });
        } else if r < 95 {
            let id = next_id;
            next_id += 1;
            let side = if (splitmix64(&mut rng) & 1) == 0 {
                Side::Bid
            } else {
                Side::Ask
            };
            let px = if side == Side::Bid { 10_030 } else { 9_970 };
            cmds.push(Command::New(NewOrder {
                id: OrderId(id),
                trader: TraderId(1 + (splitmix64(&mut rng) % 16)),
                side,
                order_type: OrderType::Ioc,
                price: Price(px),
                qty: Qty(1 + (splitmix64(&mut rng) % 12)),
                ts_ns,
            }));
        } else {
            let idx = (splitmix64(&mut rng) as usize) % live_ids.len();
            let id = live_ids[idx];
            cmds.push(Command::Modify {
                id: OrderId(id),
                new_price: Price(9_985 + (splitmix64(&mut rng) % 30) as i64),
                new_qty: Qty(1 + (splitmix64(&mut rng) % 10)),
                ts_ns,
            });
        }
    }
    cmds
}

static SIM: Mutex<Option<SimInstance>> = Mutex::new(None);
static BENCH_STATE: Mutex<Option<(OrderBook, Vec<Command>)>> = Mutex::new(None);
static OUT_BUF: Mutex<Vec<u8>> = Mutex::new(Vec::new());

fn store_out(s: String) -> u32 {
    let mut buf = OUT_BUF.lock().expect("buf lock");
    *buf = s.into_bytes();
    buf.len() as u32
}

#[no_mangle]
pub extern "C" fn sim_init(seed: u64, strat_id: u32, param_a: f64, param_b: f64) -> u32 {
    let inst = SimInstance::new(seed, strat_id, param_a, param_b);
    let json = inst.snapshot_json();
    *SIM.lock().expect("sim lock") = Some(inst);
    store_out(json)
}

#[no_mangle]
pub extern "C" fn sim_step(n_steps: u32) -> u32 {
    let json = {
        let mut guard = SIM.lock().expect("sim lock");
        let inst = guard.get_or_insert_with(|| SimInstance::new(42, 0, 2.0, 0.25));
        inst.step(n_steps);
        inst.snapshot_json()
    };
    store_out(json)
}

#[no_mangle]
pub extern "C" fn sim_submit_order(side: u32, order_type: u32, price: i64, qty: u64) -> u32 {
    let json = {
        let mut guard = SIM.lock().expect("sim lock");
        let inst = guard.get_or_insert_with(|| SimInstance::new(42, 0, 2.0, 0.25));
        let s = if side == 0 { Side::Bid } else { Side::Ask };
        let ot = match order_type {
            1 => OrderType::Market,
            2 => OrderType::Ioc,
            3 => OrderType::Fok,
            4 => OrderType::PostOnly,
            _ => OrderType::Limit,
        };
        let ts_ns = inst.last_ts_ns.saturating_add(1_000);
        inst.last_ts_ns = ts_ns;
        let mut events = Vec::with_capacity(16);
        inst.submit_tracked_order(true, s, ot, Price(price), Qty(qty), ts_ns, &mut events);
        inst.snapshot_json()
    };
    store_out(json)
}

#[no_mangle]
pub extern "C" fn sim_cancel_order(order_id: u64) -> u32 {
    let json = {
        let mut guard = SIM.lock().expect("sim lock");
        let inst = guard.get_or_insert_with(|| SimInstance::new(42, 0, 2.0, 0.25));
        inst.cancel_order(order_id);
        inst.snapshot_json()
    };
    store_out(json)
}

#[no_mangle]
pub extern "C" fn sim_cancel_all_manual() -> u32 {
    let json = {
        let mut guard = SIM.lock().expect("sim lock");
        let inst = guard.get_or_insert_with(|| SimInstance::new(42, 0, 2.0, 0.25));
        inst.cancel_all_manual();
        inst.snapshot_json()
    };
    store_out(json)
}

/// Prepare a deterministic 45/40/10/5 benchmark workload with 25,000 warmup ops applied.
/// Returns the number of measured ops ready for `sim_bench_run_slice`.
#[no_mangle]
pub extern "C" fn sim_bench_prepare(n_measured: u32) -> u32 {
    let warmup = 25_000usize;
    let total = warmup + (n_measured as usize).clamp(10_000, 1_000_000);
    let cmds = generate_bench_workload(total, 0x1234_5678_9ABC_DEF0);
    let cfg = BookConfig {
        min_price: Price(9_500),
        max_price: Price(10_500),
        tick_size: 1,
        lot_size: 1,
        max_orders: 131_072,
        stp_cancel_newest: true,
    };
    let mut book = OrderBook::new(cfg);
    let mut events = Vec::with_capacity(64);
    for &c in &cmds[..warmup] {
        events.clear();
        book.process(c, &mut events);
    }
    let measured = cmds[warmup..].to_vec();
    let count = measured.len() as u32;
    *BENCH_STATE.lock().expect("bench lock") = Some((book, measured));
    count
}

#[no_mangle]
pub extern "C" fn sim_bench_run_slice(start: u32, count: u32) -> u64 {
    let mut guard = BENCH_STATE.lock().expect("bench lock");
    let Some((book, cmds)) = guard.as_mut() else {
        return 0;
    };
    let s = (start as usize).min(cmds.len());
    let e = s.saturating_add(count as usize).min(cmds.len());
    let mut events = Vec::with_capacity(64);
    for &c in &cmds[s..e] {
        events.clear();
        book.process(c, &mut events);
    }
    book.state_hash()
}

#[no_mangle]
pub extern "C" fn sim_get_byte(idx: u32) -> u32 {
    let buf = OUT_BUF.lock().expect("buf lock");
    buf.get(idx as usize).copied().map_or(0, u32::from)
}

#[must_use]
pub fn wasm_ready() -> bool {
    backtest::backtest_ready()
}
