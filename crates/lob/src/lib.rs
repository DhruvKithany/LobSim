#![forbid(unsafe_code)]

//! Deterministic Limit Order Book matching engine.

pub mod arena;
pub mod book;
pub mod codec;
pub mod ladder;
pub mod reference;
pub mod types;

pub use book::OrderBook;
pub use reference::ReferenceBook;
pub use types::{
    BookConfig, Command, Event, NewOrder, OrderId, OrderType, Price, Qty, RejectReason, SeqNo,
    Side, TraderId,
};

pub const fn engine_abi_version() -> u32 {
    1
}
