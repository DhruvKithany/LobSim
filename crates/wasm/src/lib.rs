//! WebAssembly engine & simulation bindings (`wasm32-unknown-unknown`).
//! Exposes a zero-dependency C-ABI over WASM linear memory for browser Web Workers.

use std::fmt::Write as _;
use std::sync::Mutex;

use backtest::strategies::{
    MarketContext, MarketMakerStrategy, OfiMomentumStrategy, Strategy, TwapStrategy,
};
use flow::{generate_synthetic_flow, FlowConfig, SeededRng};
use lob::{
    BookConfig, Command, Event, NewOrder, OrderBook, OrderId, OrderType, Price, Qty, Side, TraderId,
};

struct SimInstance {
    book: OrderBook,
    flow: Vec<Command>,
    cursor: usize,
    strat_id: u32,
    mm: MarketMakerStrategy,
    ofi_strat: OfiMomentumStrategy,
    twap: TwapStrategy,
    pos: i64,
    cash: i128,
    fees: f64,
    ofi: i64,
    last_mid: f64,
    next_id: u64,
    equity_curve: Vec<f64>,
    recent_trades: Vec<(u64, i64, u64, char)>,
    recent_events: Vec<String>,
}

impl SimInstance {
    fn new(seed: u64, strat_id: u32, param_a: f64, param_b: f64) -> Self {
        let flow = generate_synthetic_flow(FlowConfig::default(), 10_000, seed);
        let mm = MarketMakerStrategy {
            base_half_spread: param_a.clamp(1.0, 20.0),
            inventory_skew: param_b.clamp(0.0, 2.0),
            ..MarketMakerStrategy::default()
        };
        let ofi_strat = OfiMomentumStrategy {
            threshold: (param_a as i64).clamp(5, 200),
            order_qty: (param_b as u64).clamp(1, 50),
            ..OfiMomentumStrategy::default()
        };
        let twap = TwapStrategy::new(100, (param_a as u64).clamp(1, 20), 20_000_000);
        Self {
            book: OrderBook::new(BookConfig::default()),
            flow,
            cursor: 0,
            strat_id,
            mm,
            ofi_strat,
            twap,
            pos: 0,
            cash: 0,
            fees: 0.0,
            ofi: 0,
            last_mid: 10_000.0,
            next_id: 10_000_000,
            equity_curve: vec![0.0],
            recent_trades: Vec::new(),
            recent_events: Vec::new(),
        }
    }

    fn step(&mut self, n_steps: u32) {
        let mut events = Vec::with_capacity(16);
        let mut rng = SeededRng::new(self.cursor as u64 + 1);
        let _ = rng.next_u64();

        for _ in 0..n_steps {
            if self.cursor >= self.flow.len() {
                self.cursor = 0;
            }
            let cmd = self.flow[self.cursor];
            self.cursor += 1;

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

            events.clear();
            self.book.process(cmd, &mut events);
            self.record_events(&events);

            if let (Some((b, _)), Some((a, _))) = (self.book.best_bid(), self.book.best_ask()) {
                self.last_mid = (b.0 + a.0) as f64 * 0.5;
            }

            if self.cursor.is_multiple_of(15) {
                let ctx = MarketContext {
                    ts_ns: cmd_ts,
                    best_bid: self.book.best_bid(),
                    best_ask: self.book.best_ask(),
                    mid_ticks: self.last_mid,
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
                    let oid = OrderId(self.next_id);
                    self.next_id += 1;
                    events.clear();
                    self.book.process(
                        Command::New(NewOrder {
                            id: oid,
                            trader: TraderId(777),
                            side: so.side,
                            order_type: so.order_type,
                            price: so.price,
                            qty: so.qty,
                            ts_ns: cmd_ts,
                        }),
                        &mut events,
                    );
                    self.record_events(&events);
                }
                let eq = (self.cash as f64) + (self.pos as f64) * self.last_mid - self.fees;
                self.equity_curve.push(eq);
                if self.equity_curve.len() > 240 {
                    self.equity_curve.remove(0);
                }
            }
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
                    if self.recent_trades.len() > 60 {
                        self.recent_trades.remove(0);
                    }
                    let is_maker = maker_id.0 >= 10_000_000;
                    let is_taker = taker_id.0 >= 10_000_000;
                    if is_maker || is_taker {
                        let ss = if is_maker {
                            aggressor_side.opposite()
                        } else {
                            aggressor_side
                        };
                        let q = qty.0 as i64;
                        if ss == Side::Bid {
                            self.pos += q;
                            self.cash -= i128::from(price.0) * i128::from(qty.0);
                        } else {
                            self.pos -= q;
                            self.cash += i128::from(price.0) * i128::from(qty.0);
                        }
                        self.fees += (price.0 as f64) * (qty.0 as f64) * 0.00005;
                    }
                }
                Event::Reject { seq, reason, .. } => {
                    self.recent_events
                        .push(format!("Seq {} REJECT: {reason}", seq.0));
                }
                Event::Ack { seq, id, .. } if id.0 >= 10_000_000 => {
                    self.recent_events
                        .push(format!("Seq {} ACK #{}", seq.0, id.0));
                }
                _ => {}
            }
            if self.recent_events.len() > 30 {
                self.recent_events.remove(0);
            }
        }
    }

    fn snapshot_json(&self) -> String {
        let mut bids = Vec::with_capacity(20);
        let mut asks = Vec::with_capacity(20);
        self.book.depth_snapshot(Side::Bid, 20, &mut bids);
        self.book.depth_snapshot(Side::Ask, 20, &mut asks);

        let eq = (self.cash as f64) + (self.pos as f64) * self.last_mid - self.fees;
        let mut out = String::from("{");
        let _ = write!(
            out,
            "\"cursor\":{},\"active_orders\":{},\"state_hash\":\"0x{:016x}\",\"mid\":{:.2},\"pos\":{},\"equity\":{:.2},\"fees\":{:.2}",
            self.cursor, self.book.active_orders(), self.book.state_hash(), self.last_mid, self.pos, eq, self.fees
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
        out.push_str("],\"events\":[");
        for (i, ev) in self.recent_events.iter().rev().enumerate() {
            let _ = write!(
                out,
                "\"{}\"{}",
                ev.replace('"', "'"),
                if i + 1 < self.recent_events.len() {
                    ","
                } else {
                    ""
                }
            );
        }
        out.push_str("]}");
        out
    }
}

static SIM: Mutex<Option<SimInstance>> = Mutex::new(None);
static OUT_BUF: Mutex<Vec<u8>> = Mutex::new(Vec::new());

#[no_mangle]
pub extern "C" fn sim_init(seed: u64, strat_id: u32, param_a: f64, param_b: f64) -> u32 {
    let inst = SimInstance::new(seed, strat_id, param_a, param_b);
    let json = inst.snapshot_json();
    *SIM.lock().expect("sim lock") = Some(inst);
    let mut buf = OUT_BUF.lock().expect("buf lock");
    *buf = json.into_bytes();
    buf.len() as u32
}

#[no_mangle]
pub extern "C" fn sim_step(n_steps: u32) -> u32 {
    let json = {
        let mut guard = SIM.lock().expect("sim lock");
        let inst = guard.get_or_insert_with(|| SimInstance::new(42, 0, 2.0, 0.25));
        inst.step(n_steps);
        inst.snapshot_json()
    };
    let mut buf = OUT_BUF.lock().expect("buf lock");
    *buf = json.into_bytes();
    buf.len() as u32
}

#[no_mangle]
pub extern "C" fn sim_submit_order(side: u32, order_type: u32, price: i64, qty: u64) -> u32 {
    let json = {
        let mut guard = SIM.lock().expect("sim lock");
        let inst = guard.get_or_insert_with(|| SimInstance::new(42, 0, 2.0, 0.25));
        let oid = OrderId(inst.next_id);
        inst.next_id += 1;
        let s = if side == 0 { Side::Bid } else { Side::Ask };
        let ot = match order_type {
            1 => OrderType::Market,
            2 => OrderType::Ioc,
            3 => OrderType::Fok,
            4 => OrderType::PostOnly,
            _ => OrderType::Limit,
        };
        let mut events = Vec::new();
        inst.book.process(
            Command::New(NewOrder {
                id: oid,
                trader: TraderId(777),
                side: s,
                order_type: ot,
                price: Price(price),
                qty: Qty(qty),
                ts_ns: inst.cursor as u64 * 1_000_000,
            }),
            &mut events,
        );
        inst.record_events(&events);
        inst.snapshot_json()
    };
    let mut buf = OUT_BUF.lock().expect("buf lock");
    *buf = json.into_bytes();
    buf.len() as u32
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
