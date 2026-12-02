//! Compact binary message-log encoder and decoder.
//!
//! File header (8 bytes):
//!   [0..4] Magic: b"LOB1"
//!   [4..8] Version: u32 LE (= 1)
//!
//! Record format (fixed 44 bytes, little-endian):
//!   [0]     op: 0=New, 1=Cancel, 2=Modify
//!   [1]     side: 0=Bid, 1=Ask
//!   [2]     order_type: 0=Limit, 1=Market, 2=Ioc, 3=Fok, 4=PostOnly
//!   [3]     reserved (0)
//!   [4..12] order_id: u64 LE
//!   [12..20] trader_id: u64 LE
//!   [20..28] price_ticks: i64 LE
//!   [28..36] qty_lots: u64 LE
//!   [36..44] ts_ns: u64 LE

use crate::types::{Command, NewOrder, OrderId, OrderType, Price, Qty, Side, TraderId};

pub const MAGIC: [u8; 4] = *b"LOB1";
pub const VERSION: u32 = 1;
pub const RECORD_SIZE: usize = 44;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodecError {
    TruncatedHeader,
    InvalidMagic,
    UnsupportedVersion(u32),
    TrailingBytes,
    InvalidOp(u8),
    InvalidSide(u8),
    InvalidOrderType(u8),
}

pub fn encode_log(cmds: &[Command]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + cmds.len() * RECORD_SIZE);
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&VERSION.to_le_bytes());
    for &cmd in cmds {
        let mut rec = [0u8; RECORD_SIZE];
        match cmd {
            Command::New(o) => {
                rec[0] = 0;
                rec[1] = match o.side {
                    Side::Bid => 0,
                    Side::Ask => 1,
                };
                rec[2] = match o.order_type {
                    OrderType::Limit => 0,
                    OrderType::Market => 1,
                    OrderType::Ioc => 2,
                    OrderType::Fok => 3,
                    OrderType::PostOnly => 4,
                };
                rec[4..12].copy_from_slice(&o.id.0.to_le_bytes());
                rec[12..20].copy_from_slice(&o.trader.0.to_le_bytes());
                rec[20..28].copy_from_slice(&o.price.0.to_le_bytes());
                rec[28..36].copy_from_slice(&o.qty.0.to_le_bytes());
                rec[36..44].copy_from_slice(&o.ts_ns.to_le_bytes());
            }
            Command::Cancel { id, ts_ns } => {
                rec[0] = 1;
                rec[4..12].copy_from_slice(&id.0.to_le_bytes());
                rec[36..44].copy_from_slice(&ts_ns.to_le_bytes());
            }
            Command::Modify {
                id,
                new_price,
                new_qty,
                ts_ns,
            } => {
                rec[0] = 2;
                rec[4..12].copy_from_slice(&id.0.to_le_bytes());
                rec[20..28].copy_from_slice(&new_price.0.to_le_bytes());
                rec[28..36].copy_from_slice(&new_qty.0.to_le_bytes());
                rec[36..44].copy_from_slice(&ts_ns.to_le_bytes());
            }
        }
        out.extend_from_slice(&rec);
    }
    out
}

pub fn decode_log(bytes: &[u8]) -> Result<Vec<Command>, CodecError> {
    if bytes.len() < 8 {
        return Err(CodecError::TruncatedHeader);
    }
    if bytes[0..4] != MAGIC {
        return Err(CodecError::InvalidMagic);
    }
    let ver = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    if ver != VERSION {
        return Err(CodecError::UnsupportedVersion(ver));
    }
    let payload = &bytes[8..];
    if !payload.len().is_multiple_of(RECORD_SIZE) {
        return Err(CodecError::TrailingBytes);
    }
    let mut cmds = Vec::with_capacity(payload.len() / RECORD_SIZE);
    let (chunks, _) = payload.as_chunks::<RECORD_SIZE>();
    for chunk in chunks {
        let op = chunk[0];
        let id = OrderId(u64::from_le_bytes(
            chunk[4..12].try_into().expect("8 bytes"),
        ));
        let trader = TraderId(u64::from_le_bytes(
            chunk[12..20].try_into().expect("8 bytes"),
        ));
        let price = Price(i64::from_le_bytes(
            chunk[20..28].try_into().expect("8 bytes"),
        ));
        let qty = Qty(u64::from_le_bytes(
            chunk[28..36].try_into().expect("8 bytes"),
        ));
        let ts_ns = u64::from_le_bytes(chunk[36..44].try_into().expect("8 bytes"));
        match op {
            0 => {
                let side = match chunk[1] {
                    0 => Side::Bid,
                    1 => Side::Ask,
                    other => return Err(CodecError::InvalidSide(other)),
                };
                let order_type = match chunk[2] {
                    0 => OrderType::Limit,
                    1 => OrderType::Market,
                    2 => OrderType::Ioc,
                    3 => OrderType::Fok,
                    4 => OrderType::PostOnly,
                    other => return Err(CodecError::InvalidOrderType(other)),
                };
                cmds.push(Command::New(NewOrder {
                    id,
                    trader,
                    side,
                    order_type,
                    price,
                    qty,
                    ts_ns,
                }));
            }
            1 => cmds.push(Command::Cancel { id, ts_ns }),
            2 => cmds.push(Command::Modify {
                id,
                new_price: price,
                new_qty: qty,
                ts_ns,
            }),
            other => return Err(CodecError::InvalidOp(other)),
        }
    }
    Ok(cmds)
}
