//! Core domain newtypes, order types, reject reasons, and engine events.
//! All money and quantities use integer ticks/lots; floats are forbidden here.

use core::fmt;

/// Signed price in integer ticks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Price(pub i64);

impl Price {
    #[must_use]
    pub const fn ticks(self) -> i64 {
        self.0
    }
}

/// Unsigned quantity in integer lots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Qty(pub u64);

impl Qty {
    pub const ZERO: Self = Self(0);

    #[must_use]
    pub const fn lots(self) -> u64 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct OrderId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct TraderId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct SeqNo(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Bid,
    Ask,
}

impl Side {
    #[must_use]
    pub const fn opposite(self) -> Self {
        match self {
            Self::Bid => Self::Ask,
            Self::Ask => Self::Bid,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OrderType {
    /// Good-Till-Cancelled limit order.
    Limit,
    /// Market order (executes immediately at best available prices, remainder cancelled).
    Market,
    /// Immediate-Or-Cancel limit order.
    Ioc,
    /// Fill-Or-Kill limit order (executes in full or rejects with zero book mutation).
    Fok,
    /// Post-Only limit order (rejects if it would cross the spread).
    PostOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RejectReason {
    ZeroQty,
    InvalidLotSize,
    InvalidTickSize,
    PriceOutOfRange,
    DuplicateOrderId,
    OrderNotFound,
    PostOnlyWouldCross,
    FokInsufficientLiquidity,
    NoLiquidityForMarketOrder,
    SelfTradePrevented,
    ArenaFull,
    QuantityOverflow,
}

impl fmt::Display for RejectReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let msg = match self {
            Self::ZeroQty => "quantity must be > 0",
            Self::InvalidLotSize => "quantity not aligned to lot size",
            Self::InvalidTickSize => "price not aligned to tick size",
            Self::PriceOutOfRange => "price outside configured ladder bounds",
            Self::DuplicateOrderId => "duplicate order id",
            Self::OrderNotFound => "order not found",
            Self::PostOnlyWouldCross => "post-only order would cross spread",
            Self::FokInsufficientLiquidity => "fill-or-kill insufficient liquidity",
            Self::NoLiquidityForMarketOrder => "no resting liquidity for market order",
            Self::SelfTradePrevented => "self-trade prevented (cancel-newest)",
            Self::ArenaFull => "preallocated order arena full",
            Self::QuantityOverflow => "quantity arithmetic overflow",
        };
        f.write_str(msg)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewOrder {
    pub id: OrderId,
    pub trader: TraderId,
    pub side: Side,
    pub order_type: OrderType,
    pub price: Price,
    pub qty: Qty,
    pub ts_ns: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    New(NewOrder),
    Cancel {
        id: OrderId,
        ts_ns: u64,
    },
    Modify {
        id: OrderId,
        new_price: Price,
        new_qty: Qty,
        ts_ns: u64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Ack {
        seq: SeqNo,
        id: OrderId,
        ts_ns: u64,
    },
    Reject {
        seq: SeqNo,
        id: OrderId,
        reason: RejectReason,
        ts_ns: u64,
    },
    Fill {
        seq: SeqNo,
        order_id: OrderId,
        side: Side,
        price: Price,
        qty: Qty,
        leaves_qty: Qty,
        ts_ns: u64,
    },
    Trade {
        seq: SeqNo,
        maker_id: OrderId,
        taker_id: OrderId,
        aggressor_side: Side,
        price: Price,
        qty: Qty,
        ts_ns: u64,
    },
    CancelAck {
        seq: SeqNo,
        id: OrderId,
        cancelled_qty: Qty,
        ts_ns: u64,
    },
    ModifyAck {
        seq: SeqNo,
        id: OrderId,
        new_price: Price,
        new_qty: Qty,
        kept_priority: bool,
        ts_ns: u64,
    },
    BookDelta {
        seq: SeqNo,
        side: Side,
        price: Price,
        total_qty: Qty,
        ts_ns: u64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BookConfig {
    pub min_price: Price,
    pub max_price: Price,
    pub tick_size: i64,
    pub lot_size: u64,
    pub max_orders: usize,
    pub stp_cancel_newest: bool,
}

impl Default for BookConfig {
    fn default() -> Self {
        Self {
            min_price: Price(9_000),
            max_price: Price(11_000),
            tick_size: 1,
            lot_size: 1,
            max_orders: 65_536,
            stp_cancel_newest: true,
        }
    }
}
