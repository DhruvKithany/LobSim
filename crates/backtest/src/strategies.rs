//! Built-in trading strategies with validated parameters.

use lob::{OrderType, Price, Qty, Side};

#[derive(Debug, Clone, Copy)]
pub struct MarketContext {
    pub ts_ns: u64,
    pub best_bid: Option<(Price, Qty)>,
    pub best_ask: Option<(Price, Qty)>,
    pub mid_ticks: f64,
    pub position: i64,
    pub order_flow_imbalance: i64,
}

#[derive(Debug, Clone, Copy)]
pub struct StrategyOrder {
    pub side: Side,
    pub order_type: OrderType,
    pub price: Price,
    pub qty: Qty,
}

pub trait Strategy {
    fn name(&self) -> &'static str;
    fn on_tick(&mut self, ctx: &MarketContext) -> Vec<StrategyOrder>;
}

/// 1. Avellaneda-Stoikov style inventory-aware market maker.
#[derive(Debug, Clone)]
pub struct MarketMakerStrategy {
    pub base_half_spread: f64,
    pub inventory_skew: f64,
    pub quote_qty: u64,
    pub max_pos: i64,
}

impl Default for MarketMakerStrategy {
    fn default() -> Self {
        Self {
            base_half_spread: 2.0,
            inventory_skew: 0.25,
            quote_qty: 5,
            max_pos: 50,
        }
    }
}

impl Strategy for MarketMakerStrategy {
    fn name(&self) -> &'static str {
        "avellaneda_stoikov_mm"
    }

    fn on_tick(&mut self, ctx: &MarketContext) -> Vec<StrategyOrder> {
        let mut out = Vec::with_capacity(2);
        let reservation = ctx.mid_ticks - (ctx.position as f64) * self.inventory_skew;
        let raw_bid = (reservation - self.base_half_spread).floor() as i64;
        let raw_ask = (reservation + self.base_half_spread).ceil() as i64;
        // Guard PostOnly quotes passively at the inside touch so heavy inventory skew
        // pulls the accumulating side back without spamming PostOnlyWouldCross rejects.
        let max_bid = ctx.best_ask.map_or(10_999, |(a, _)| a.0 - 1);
        let min_ask = ctx.best_bid.map_or(9_001, |(b, _)| b.0 + 1);
        let bid_px = raw_bid.min(max_bid).clamp(9_001, 10_999);
        let ask_px = raw_ask.max(min_ask).clamp(9_001, 10_999);
        if bid_px < ask_px {
            if ctx.position < self.max_pos {
                out.push(StrategyOrder {
                    side: Side::Bid,
                    order_type: OrderType::PostOnly,
                    price: Price(bid_px),
                    qty: Qty(self.quote_qty),
                });
            }
            if ctx.position > -self.max_pos {
                out.push(StrategyOrder {
                    side: Side::Ask,
                    order_type: OrderType::PostOnly,
                    price: Price(ask_px),
                    qty: Qty(self.quote_qty),
                });
            }
        }
        out
    }
}

/// 2. Order-Flow-Imbalance (OFI) momentum strategy.
#[derive(Debug, Clone)]
pub struct OfiMomentumStrategy {
    pub threshold: i64,
    pub order_qty: u64,
    pub max_pos: i64,
}

impl Default for OfiMomentumStrategy {
    fn default() -> Self {
        Self {
            threshold: 25,
            order_qty: 5,
            max_pos: 40,
        }
    }
}

impl Strategy for OfiMomentumStrategy {
    fn name(&self) -> &'static str {
        "ofi_momentum"
    }

    fn on_tick(&mut self, ctx: &MarketContext) -> Vec<StrategyOrder> {
        let mut out = Vec::new();
        if ctx.order_flow_imbalance > self.threshold && ctx.position < self.max_pos {
            if let Some((ask_px, _)) = ctx.best_ask {
                out.push(StrategyOrder {
                    side: Side::Bid,
                    order_type: OrderType::Ioc,
                    price: Price(ask_px.0 + 1),
                    qty: Qty(self.order_qty),
                });
            }
        } else if ctx.order_flow_imbalance < -self.threshold && ctx.position > -self.max_pos {
            if let Some((bid_px, _)) = ctx.best_bid {
                out.push(StrategyOrder {
                    side: Side::Ask,
                    order_type: OrderType::Ioc,
                    price: Price(bid_px.0 - 1),
                    qty: Qty(self.order_qty),
                });
            }
        }
        out
    }
}

/// 3. TWAP execution benchmark reporting implementation shortfall vs arrival price.
#[derive(Debug, Clone)]
pub struct TwapStrategy {
    pub target_qty: i64,
    pub slice_qty: u64,
    pub interval_ns: u64,
    last_exec_ns: u64,
}

impl TwapStrategy {
    #[must_use]
    pub const fn new(target_qty: i64, slice_qty: u64, interval_ns: u64) -> Self {
        Self {
            target_qty,
            slice_qty,
            interval_ns,
            last_exec_ns: 0,
        }
    }
}

impl Strategy for TwapStrategy {
    fn name(&self) -> &'static str {
        "twap_execution"
    }

    fn on_tick(&mut self, ctx: &MarketContext) -> Vec<StrategyOrder> {
        let mut out = Vec::new();
        if ctx.position >= self.target_qty {
            return out;
        }
        if ctx.ts_ns.saturating_sub(self.last_exec_ns) >= self.interval_ns {
            self.last_exec_ns = ctx.ts_ns;
            let rem = (self.target_qty - ctx.position) as u64;
            let q = rem.min(self.slice_qty);
            if let Some((ask_px, _)) = ctx.best_ask {
                out.push(StrategyOrder {
                    side: Side::Bid,
                    order_type: OrderType::Ioc,
                    price: Price(ask_px.0 + 2),
                    qty: Qty(q),
                });
            }
        }
        out
    }
}
