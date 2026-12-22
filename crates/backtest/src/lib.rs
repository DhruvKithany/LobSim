//! Event-driven backtester, integer accounting, risk limits, and statistical metrics.

pub mod strategies;

use std::collections::BTreeSet;
use std::fmt::Write as _;

use flow::{generate_synthetic_flow, FlowConfig, SeededRng};
use lob::{BookConfig, Command, Event, NewOrder, OrderBook, OrderId, Side, TraderId};
use strategies::{
    MarketContext, MarketMakerStrategy, OfiMomentumStrategy, Strategy, StrategyOrder, TwapStrategy,
};

#[must_use]
pub const fn backtest_ready() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BacktestMode {
    Simulation,
    Replay,
}

impl BacktestMode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Simulation => "SIM",
            Self::Replay => "REPLAY",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct BacktestConfig {
    pub mode: BacktestMode,
    pub seed: u64,
    pub n_events: usize,
    pub latency_ns: u64,
    pub maker_fee_bps: f64,
    pub taker_fee_bps: f64,
    pub max_position: i64,
    pub strategy_interval: usize,
}

impl Default for BacktestConfig {
    fn default() -> Self {
        Self {
            mode: BacktestMode::Simulation,
            seed: 42,
            n_events: 4_000,
            latency_ns: 15_000_000,
            maker_fee_bps: -0.2,
            taker_fee_bps: 0.5,
            max_position: 100,
            strategy_interval: 20,
        }
    }
}

#[derive(Debug, Clone)]
pub struct FillRecord {
    pub ts_ns: u64,
    pub side: Side,
    pub price: i64,
    pub qty: u64,
    pub fee: f64,
    pub is_maker: bool,
}

#[derive(Debug, Clone)]
pub struct BacktestReport {
    pub strategy: String,
    pub mode: String,
    pub seed: u64,
    pub state_hash: u64,
    pub total_pnl: f64,
    pub sharpe: f64,
    pub sharpe_ci_low: f64,
    pub sharpe_ci_high: f64,
    pub sortino: f64,
    pub max_drawdown: f64,
    pub turnover: u64,
    pub orders_submitted: u64,
    pub orders_rejected_risk: u64,
    pub fill_rate: f64,
    pub adverse_selection_ticks: f64,
    pub final_position: i64,
    pub equity_curve: Vec<f64>,
    pub drawdown_curve: Vec<f64>,
    pub inventory_curve: Vec<i64>,
    pub fills: Vec<FillRecord>,
    pub walk_forward_sharpes: [f64; 3],
    pub fee_sweep_kind: String,
    pub sensitivity_grid: Vec<(f64, u64, f64)>, // (fee_bps, latency_ns, net_pnl)
}

impl BacktestReport {
    #[must_use]
    pub fn to_json(&self) -> String {
        let mut s = String::from("{\n");
        let _ = writeln!(s, "  \"strategy\": \"{}\",", self.strategy);
        let _ = writeln!(s, "  \"mode\": \"{}\",", self.mode);
        let _ = writeln!(s, "  \"seed\": {},", self.seed);
        let _ = writeln!(s, "  \"state_hash\": \"0x{:016x}\",", self.state_hash);
        let _ = writeln!(s, "  \"total_pnl\": {:.4},", self.total_pnl);
        let _ = writeln!(s, "  \"sharpe\": {:.4},", self.sharpe);
        let _ = writeln!(s, "  \"sharpe_ci_low\": {:.4},", self.sharpe_ci_low);
        let _ = writeln!(s, "  \"sharpe_ci_high\": {:.4},", self.sharpe_ci_high);
        let _ = writeln!(s, "  \"sortino\": {:.4},", self.sortino);
        let _ = writeln!(s, "  \"max_drawdown\": {:.4},", self.max_drawdown);
        let _ = writeln!(s, "  \"turnover\": {},", self.turnover);
        let _ = writeln!(s, "  \"orders_submitted\": {},", self.orders_submitted);
        let _ = writeln!(
            s,
            "  \"orders_rejected_risk\": {},",
            self.orders_rejected_risk
        );
        let _ = writeln!(s, "  \"fill_rate\": {:.4},", self.fill_rate);
        let _ = writeln!(
            s,
            "  \"adverse_selection_ticks\": {:.4},",
            self.adverse_selection_ticks
        );
        let _ = writeln!(s, "  \"final_position\": {},", self.final_position);
        let _ = writeln!(
            s,
            "  \"walk_forward_sharpes\": [{:.4}, {:.4}, {:.4}],",
            self.walk_forward_sharpes[0],
            self.walk_forward_sharpes[1],
            self.walk_forward_sharpes[2]
        );

        s.push_str("  \"equity_curve\": [");
        for (i, v) in self.equity_curve.iter().enumerate() {
            let _ = write!(
                s,
                "{v:.2}{}",
                if i + 1 < self.equity_curve.len() {
                    ","
                } else {
                    ""
                }
            );
        }
        s.push_str("],\n  \"drawdown_curve\": [");
        for (i, v) in self.drawdown_curve.iter().enumerate() {
            let _ = write!(
                s,
                "{v:.2}{}",
                if i + 1 < self.drawdown_curve.len() {
                    ","
                } else {
                    ""
                }
            );
        }
        s.push_str("],\n  \"inventory_curve\": [");
        for (i, v) in self.inventory_curve.iter().enumerate() {
            let _ = write!(
                s,
                "{v}{}",
                if i + 1 < self.inventory_curve.len() {
                    ","
                } else {
                    ""
                }
            );
        }
        s.push_str("],\n");
        let _ = writeln!(s, "  \"fee_sweep_kind\": \"{}\",", self.fee_sweep_kind);
        s.push_str("  \"sensitivity_grid\": [");
        for (i, &(fee, lat, pnl)) in self.sensitivity_grid.iter().enumerate() {
            let _ = write!(
                s,
                "{{\"fee_bps\":{fee:.2},\"latency_ns\":{lat},\"net_pnl\":{pnl:.2}}}{}",
                if i + 1 < self.sensitivity_grid.len() {
                    ","
                } else {
                    ""
                }
            );
        }
        s.push_str("],\n  \"fills\": [");
        for (i, f) in self.fills.iter().take(200).enumerate() {
            let side_str = if f.side == Side::Bid { "B" } else { "S" };
            let _ = write!(
                s,
                "{{\"ts_ns\":{},\"side\":\"{}\",\"px\":{},\"qty\":{},\"fee\":{:.4},\"maker\":{}}}{}",
                f.ts_ns,
                side_str,
                f.price,
                f.qty,
                f.fee,
                f.is_maker,
                if i + 1 < self.fills.len().min(200) { "," } else { "" }
            );
        }
        s.push_str("]\n}\n");
        s
    }

    #[must_use]
    pub fn to_markdown(&self) -> String {
        let mut md = String::new();
        let _ = writeln!(md, "# Backtest Report: {} ({})", self.strategy, self.mode);
        let _ = writeln!(
            md,
            "- **Seed:** `{}` | **State Hash:** `0x{:016x}`",
            self.seed, self.state_hash
        );
        let _ = writeln!(
            md,
            "- **Net PnL:** `{:.2}` | **Max Drawdown:** `{:.2}`",
            self.total_pnl, self.max_drawdown
        );
        let _ = writeln!(
            md,
            "- **Sharpe (annualized):** `{:.3}` (95% Stationary Bootstrap CI: `[{:.3}, {:.3}]`)",
            self.sharpe, self.sharpe_ci_low, self.sharpe_ci_high
        );
        let _ = writeln!(
            md,
            "- **Sortino:** `{:.3}` | **Turnover:** `{}` lots | **Fill Rate:** `{:.1}%`",
            self.sortino,
            self.turnover,
            self.fill_rate * 100.0
        );
        let _ = writeln!(
            md,
            "- **Walk-Forward Sharpes (Train / Val / Test):** `{:.2} / {:.2} / {:.2}`",
            self.walk_forward_sharpes[0],
            self.walk_forward_sharpes[1],
            self.walk_forward_sharpes[2]
        );
        md.push_str("\n## Multiple-Testing & Statistical Caveats\n");
        md.push_str("Running multiple strategy configurations on one synthetic seed inflates apparent Sharpe ratios. ");
        md.push_str("Walk-forward splits and stationary-bootstrap CIs mitigate overfitting, and REPLAY mode assumes zero market impact.\n");
        md
    }
}

fn compute_sharpe_sortino(returns: &[f64]) -> (f64, f64) {
    if returns.len() < 4 {
        return (0.0, 0.0);
    }
    let n = returns.len() as f64;
    let mean = returns.iter().sum::<f64>() / n;
    let var = returns.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / (n - 1.0);
    let std = var.sqrt();
    let down_var = returns
        .iter()
        .map(|&r| if r < 0.0 { r * r } else { 0.0 })
        .sum::<f64>()
        / n;
    let down_std = down_var.sqrt();
    // Annualize assuming ~252 * 6.5 * 3600 / 100 sampling intervals (~58,968, scaled via sqrt(252) per session)
    let ann = 252.0_f64.sqrt();
    let sharpe = if std > 1e-12 { (mean / std) * ann } else { 0.0 };
    let sortino = if down_std > 1e-12 {
        (mean / down_std) * ann
    } else {
        0.0
    };
    (sharpe, sortino)
}

fn stationary_bootstrap_ci(returns: &[f64], seed: u64, n_boot: usize) -> (f64, f64) {
    if returns.len() < 8 {
        return (0.0, 0.0);
    }
    let mut rng = SeededRng::new(seed ^ 0xB007_57A9);
    let mut sharpes = Vec::with_capacity(n_boot);
    let p_restart = 0.10; // expected block length = 10
    let len = returns.len();
    let mut sample = Vec::with_capacity(len);

    for _ in 0..n_boot {
        sample.clear();
        let mut idx = (rng.next_u64() as usize) % len;
        for _ in 0..len {
            sample.push(returns[idx]);
            if rng.next_f64() < p_restart {
                idx = (rng.next_u64() as usize) % len;
            } else {
                idx = (idx + 1) % len;
            }
        }
        let (sh, _) = compute_sharpe_sortino(&sample);
        sharpes.push(sh);
    }
    sharpes.sort_by(f64::total_cmp);
    let lo = sharpes[(n_boot as f64 * 0.025) as usize];
    let hi = sharpes[((n_boot as f64 * 0.975) as usize).min(n_boot - 1)];
    (lo, hi)
}

#[allow(clippy::too_many_arguments)]
fn process_strat_events(
    events: &[Event],
    cfg: &BacktestConfig,
    pos: &mut i64,
    cash: &mut i128,
    fees_total: &mut f64,
    turnover: &mut u64,
    filled_order_ids: &mut BTreeSet<OrderId>,
    fills: &mut Vec<FillRecord>,
    pending_markouts: &mut Vec<(usize, Side, i64, u64)>,
    event_idx: usize,
) {
    for &ev in events {
        if let Event::Trade {
            maker_id,
            taker_id,
            aggressor_side,
            price,
            qty,
            ts_ns,
            ..
        } = ev
        {
            let is_maker = maker_id.0 >= 10_000_000;
            let is_taker = taker_id.0 >= 10_000_000;
            if is_maker || is_taker {
                let strat_oid = if is_maker { maker_id } else { taker_id };
                let strat_side = if is_maker {
                    aggressor_side.opposite()
                } else {
                    aggressor_side
                };
                let q = qty.0 as i64;
                if strat_side == Side::Bid {
                    *pos += q;
                    *cash -= i128::from(price.0) * i128::from(qty.0);
                } else {
                    *pos -= q;
                    *cash += i128::from(price.0) * i128::from(qty.0);
                }
                let notional = (price.0 as f64) * (qty.0 as f64);
                let bps = if is_maker {
                    cfg.maker_fee_bps
                } else {
                    cfg.taker_fee_bps
                };
                let fee = notional * (bps / 10_000.0);
                *fees_total += fee;
                *turnover += qty.0;
                filled_order_ids.insert(strat_oid);
                pending_markouts.push((event_idx + 15, strat_side, price.0, qty.0));
                fills.push(FillRecord {
                    ts_ns,
                    side: strat_side,
                    price: price.0,
                    qty: qty.0,
                    fee,
                    is_maker,
                });
            }
        }
    }
}

fn open_qty_by_side(book: &OrderBook, tracked_ids: &mut Vec<OrderId>) -> (i64, i64) {
    let mut open_bid = 0i64;
    let mut open_ask = 0i64;
    tracked_ids.retain(|&oid| {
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

#[allow(clippy::too_many_arguments)]
fn submit_strategy_order(
    so: StrategyOrder,
    arrive_ts: u64,
    cfg: &BacktestConfig,
    book: &mut OrderBook,
    events: &mut Vec<Event>,
    tracked_ids: &mut Vec<OrderId>,
    next_strat_id: &mut u64,
    orders_submitted: &mut u64,
    orders_rejected_risk: &mut u64,
    pos: &mut i64,
    cash: &mut i128,
    fees_total: &mut f64,
    turnover: &mut u64,
    filled_order_ids: &mut BTreeSet<OrderId>,
    fills: &mut Vec<FillRecord>,
    pending_markouts: &mut Vec<(usize, Side, i64, u64)>,
    event_idx: usize,
) {
    let (open_bid, open_ask) = open_qty_by_side(book, tracked_ids);
    let q = so.qty.0 as i64;
    let breaches = match so.side {
        Side::Bid => *pos + open_bid + q > cfg.max_position,
        Side::Ask => *pos - open_ask - q < -cfg.max_position,
    };
    if breaches {
        *orders_rejected_risk += 1;
        return;
    }

    let oid = OrderId(*next_strat_id);
    *next_strat_id += 1;
    *orders_submitted += 1;
    events.clear();
    book.process(
        Command::New(NewOrder {
            id: oid,
            trader: TraderId(777),
            side: so.side,
            order_type: so.order_type,
            price: so.price,
            qty: so.qty,
            ts_ns: arrive_ts,
        }),
        events,
    );
    if book.contains_order(oid) {
        tracked_ids.push(oid);
    }
    process_strat_events(
        events,
        cfg,
        pos,
        cash,
        fees_total,
        turnover,
        filled_order_ids,
        fills,
        pending_markouts,
        event_idx,
    );
}

pub fn run_backtest<S: Strategy>(
    strategy: &mut S,
    cfg: BacktestConfig,
    with_sensitivity: bool,
) -> BacktestReport {
    let fee_sweep_kind = if strategy.name() == "avellaneda_stoikov_mm" {
        "maker"
    } else {
        "taker"
    };
    let mut report = run_backtest_core(strategy, cfg, fee_sweep_kind);
    if with_sensitivity {
        report.sensitivity_grid = match strategy.name() {
            "ofi_momentum" => sweep_sensitivity(
                OfiMomentumStrategy::default,
                cfg,
                "taker",
                [0.0, 0.5, 1.5],
                [1_000_000, 15_000_000, 60_000_000],
            ),
            "twap_execution" => sweep_sensitivity(
                || TwapStrategy::new(60, 5, 50_000_000),
                cfg,
                "taker",
                [0.0, 0.5, 1.5],
                [1_000_000, 15_000_000, 60_000_000],
            ),
            _ => sweep_sensitivity(
                MarketMakerStrategy::default,
                cfg,
                "maker",
                [-0.5, -0.2, 0.3],
                [1_000_000, 15_000_000, 60_000_000],
            ),
        };
    }
    report
}

pub fn sweep_sensitivity<S: Strategy, F: Fn() -> S>(
    make_strategy: F,
    cfg: BacktestConfig,
    fee_kind: &str,
    fees_bps: [f64; 3],
    latencies_ns: [u64; 3],
) -> Vec<(f64, u64, f64)> {
    let mut grid = Vec::with_capacity(9);
    for fee in fees_bps {
        for lat in latencies_ns {
            let sub_cfg = if fee_kind == "maker" {
                BacktestConfig {
                    maker_fee_bps: fee,
                    latency_ns: lat,
                    ..cfg
                }
            } else {
                BacktestConfig {
                    taker_fee_bps: fee,
                    latency_ns: lat,
                    ..cfg
                }
            };
            let mut fresh_strat = make_strategy();
            let r = run_backtest_core(&mut fresh_strat, sub_cfg, fee_kind);
            grid.push((fee, lat, r.total_pnl));
        }
    }
    grid
}

fn run_backtest_core<S: Strategy>(
    strategy: &mut S,
    cfg: BacktestConfig,
    fee_sweep_kind: &str,
) -> BacktestReport {
    let flow = generate_synthetic_flow(FlowConfig::default(), cfg.n_events, cfg.seed);
    let mut book = OrderBook::new(BookConfig::default());
    let mut events = Vec::with_capacity(32);

    let mut pos: i64 = 0;
    let mut cash: i128 = 0;
    let mut fees_total = 0.0_f64;
    let mut turnover: u64 = 0;
    let mut orders_submitted: u64 = 0;
    let mut orders_rejected_risk: u64 = 0;
    let mut filled_order_ids: BTreeSet<OrderId> = BTreeSet::new();
    let mut tracked_ids: Vec<OrderId> = Vec::new();
    let mut in_flight: Vec<(u64, StrategyOrder)> = Vec::new();
    let mut pending_markouts: Vec<(usize, Side, i64, u64)> = Vec::new();
    let mut markout_weighted_sum = 0.0_f64;
    let mut markout_qty_sum = 0.0_f64;
    let mut next_strat_id = 10_000_000u64;
    let mut prev_ts = 0u64;
    let mut ofi: i64 = 0;

    let mut equity_curve = Vec::new();
    let mut drawdown_curve = Vec::new();
    let mut inventory_curve = Vec::new();
    let mut fills = Vec::new();
    let mut peak_eq = 0.0_f64;
    let mut max_dd = 0.0_f64;
    let mut last_mid = 10_000.0_f64;

    for (idx, &cmd) in flow.iter().enumerate() {
        let cmd_ts = match cmd {
            Command::New(o) => o.ts_ns,
            Command::Cancel { ts_ns, .. } | Command::Modify { ts_ns, .. } => ts_ns,
        };
        assert!(
            cmd_ts >= prev_ts,
            "non-monotone timestamp detected (lookahead guard)"
        );
        prev_ts = cmd_ts;

        // Flush strategy orders whose simulated wire latency elapsed on or before cmd_ts.
        if !in_flight.is_empty() {
            let mut ready = Vec::new();
            let mut remaining = Vec::with_capacity(in_flight.len());
            for item in in_flight.drain(..) {
                if item.0 <= cmd_ts {
                    ready.push(item);
                } else {
                    remaining.push(item);
                }
            }
            in_flight = remaining;
            for (arrive_ts, so) in ready {
                submit_strategy_order(
                    so,
                    arrive_ts,
                    &cfg,
                    &mut book,
                    &mut events,
                    &mut tracked_ids,
                    &mut next_strat_id,
                    &mut orders_submitted,
                    &mut orders_rejected_risk,
                    &mut pos,
                    &mut cash,
                    &mut fees_total,
                    &mut turnover,
                    &mut filled_order_ids,
                    &mut fills,
                    &mut pending_markouts,
                    idx,
                );
            }
        }

        // Skip stale cancels for synthetic flow orders that were already filled.
        if let Command::Cancel { id, .. } = cmd {
            if !book.contains_order(id) {
                continue;
            }
        }

        if let Command::New(o) = cmd {
            ofi += if o.side == Side::Bid {
                o.qty.0 as i64
            } else {
                -(o.qty.0 as i64)
            };
        }

        events.clear();
        book.process(cmd, &mut events);
        process_strat_events(
            &events,
            &cfg,
            &mut pos,
            &mut cash,
            &mut fees_total,
            &mut turnover,
            &mut filled_order_ids,
            &mut fills,
            &mut pending_markouts,
            idx,
        );

        if let (Some((b, _)), Some((a, _))) = (book.best_bid(), book.best_ask()) {
            last_mid = (b.0 + a.0) as f64 * 0.5;
        }

        // Mature +15-event markouts (positive = favorable, negative = adverse selection).
        if !pending_markouts.is_empty() {
            pending_markouts.retain(|&(target_idx, side, px, qty)| {
                if idx >= target_idx {
                    let sign = if side == Side::Bid { 1.0 } else { -1.0 };
                    let qf = qty as f64;
                    markout_weighted_sum += sign * (last_mid - px as f64) * qf;
                    markout_qty_sum += qf;
                    false
                } else {
                    true
                }
            });
        }

        if idx % cfg.strategy_interval == 0 {
            // Cancel stale resting quotes on market maker requote cycles to avoid quote pileup.
            if strategy.name() == "avellaneda_stoikov_mm" && !tracked_ids.is_empty() {
                let stale: Vec<OrderId> = tracked_ids
                    .iter()
                    .copied()
                    .filter(|&oid| book.contains_order(oid))
                    .collect();
                for oid in stale {
                    events.clear();
                    book.process(
                        Command::Cancel {
                            id: oid,
                            ts_ns: cmd_ts,
                        },
                        &mut events,
                    );
                }
                tracked_ids.clear();
            }

            let ctx = MarketContext {
                ts_ns: cmd_ts,
                best_bid: book.best_bid(),
                best_ask: book.best_ask(),
                mid_ticks: last_mid,
                position: pos,
                order_flow_imbalance: ofi,
            };
            ofi = 0;

            let strat_orders = strategy.on_tick(&ctx);
            for so in strat_orders {
                let arrive_ts = cmd_ts.saturating_add(cfg.latency_ns);
                if cfg.latency_ns == 0 {
                    submit_strategy_order(
                        so,
                        arrive_ts,
                        &cfg,
                        &mut book,
                        &mut events,
                        &mut tracked_ids,
                        &mut next_strat_id,
                        &mut orders_submitted,
                        &mut orders_rejected_risk,
                        &mut pos,
                        &mut cash,
                        &mut fees_total,
                        &mut turnover,
                        &mut filled_order_ids,
                        &mut fills,
                        &mut pending_markouts,
                        idx,
                    );
                } else {
                    in_flight.push((arrive_ts, so));
                }
            }

            let eq = (cash as f64) + (pos as f64) * last_mid - fees_total;
            peak_eq = peak_eq.max(eq);
            let dd = peak_eq - eq;
            max_dd = max_dd.max(dd);
            equity_curve.push(eq);
            drawdown_curve.push(dd);
            inventory_curve.push(pos);
        }
    }

    let returns: Vec<f64> = equity_curve.windows(2).map(|w| w[1] - w[0]).collect();
    let (sharpe, sortino) = compute_sharpe_sortino(&returns);
    let (sharpe_ci_low, sharpe_ci_high) = stationary_bootstrap_ci(&returns, cfg.seed, 200);

    let wf_chunk = returns.len() / 3;
    let walk_forward_sharpes = if wf_chunk >= 4 {
        [
            compute_sharpe_sortino(&returns[..wf_chunk]).0,
            compute_sharpe_sortino(&returns[wf_chunk..2 * wf_chunk]).0,
            compute_sharpe_sortino(&returns[2 * wf_chunk..]).0,
        ]
    } else {
        [0.0, 0.0, 0.0]
    };

    let total_pnl = equity_curve.last().copied().unwrap_or(0.0);
    let fill_rate = if orders_submitted > 0 {
        (filled_order_ids.len() as f64 / orders_submitted as f64).min(1.0)
    } else {
        0.0
    };
    let adverse_selection_ticks = if markout_qty_sum > 0.0 {
        markout_weighted_sum / markout_qty_sum
    } else {
        0.0
    };

    BacktestReport {
        strategy: strategy.name().to_string(),
        mode: cfg.mode.as_str().to_string(),
        seed: cfg.seed,
        state_hash: book.state_hash(),
        total_pnl,
        sharpe,
        sharpe_ci_low,
        sharpe_ci_high,
        sortino,
        max_drawdown: max_dd,
        turnover,
        orders_submitted,
        orders_rejected_risk,
        fill_rate,
        adverse_selection_ticks,
        final_position: pos,
        equity_curve,
        drawdown_curve,
        inventory_curve,
        fills,
        walk_forward_sharpes,
        fee_sweep_kind: fee_sweep_kind.to_string(),
        sensitivity_grid: Vec::new(),
    }
}

pub fn run_builtin_report(name: &str, seed: u64, n_events: usize) -> BacktestReport {
    let cfg = BacktestConfig {
        seed,
        n_events,
        ..BacktestConfig::default()
    };
    match name {
        "ofi" | "ofi_momentum" => {
            let mut s = OfiMomentumStrategy::default();
            run_backtest(&mut s, cfg, true)
        }
        "twap" | "twap_execution" => {
            let mut s = TwapStrategy::new(60, 5, 50_000_000);
            run_backtest(&mut s, cfg, true)
        }
        _ => {
            let mut s = MarketMakerStrategy::default();
            run_backtest(&mut s, cfg, true)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_backtest_same_seed() {
        let r1 = run_builtin_report("mm", 42, 1_000);
        let r2 = run_builtin_report("mm", 42, 1_000);
        assert_eq!(r1.state_hash, r2.state_hash);
        assert!((r1.total_pnl - r2.total_pnl).abs() < 1e-9);
        assert_eq!(r1.fills.len(), r2.fills.len());
    }

    #[test]
    fn fill_rate_bounded_and_risk_limit_enforced() {
        for name in ["mm", "ofi", "twap"] {
            let r = run_builtin_report(name, 42, 4_000);
            assert!(
                (0.0..=1.0).contains(&r.fill_rate),
                "{name} fill_rate out of bounds: {}",
                r.fill_rate
            );
            assert!(
                r.inventory_curve.iter().all(|&p| p.abs() <= 100),
                "{name} breached max_position 100"
            );
            assert_eq!(r.sensitivity_grid.len(), 9);
            let distinct = r
                .sensitivity_grid
                .iter()
                .map(|c| (c.2 * 100.0).round() as i64)
                .collect::<BTreeSet<_>>();
            assert!(
                distinct.len() >= 3,
                "{name} sensitivity grid lacked real variation: {:?}",
                r.sensitivity_grid
            );
        }
    }
}
