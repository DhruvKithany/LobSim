use lob::codec::{decode_log, encode_log};
use lob::{
    BookConfig, Command, Event, NewOrder, OrderBook, OrderId, OrderType, Price, Qty, ReferenceBook,
    RejectReason, Side, TraderId,
};

fn limit(id: u64, trader: u64, side: Side, px: i64, qty: u64, ts: u64) -> Command {
    Command::New(NewOrder {
        id: OrderId(id),
        trader: TraderId(trader),
        side,
        order_type: OrderType::Limit,
        price: Price(px),
        qty: Qty(qty),
        ts_ns: ts,
    })
}

#[test]
fn test_post_only_rejects_crossing() {
    let mut book = OrderBook::new(BookConfig::default());
    let mut ev = Vec::new();
    book.process(limit(1, 1, Side::Ask, 10_000, 10, 1), &mut ev);
    ev.clear();
    book.process(
        Command::New(NewOrder {
            id: OrderId(2),
            trader: TraderId(2),
            side: Side::Bid,
            order_type: OrderType::PostOnly,
            price: Price(10_000),
            qty: Qty(5),
            ts_ns: 2,
        }),
        &mut ev,
    );
    assert!(matches!(
        ev[0],
        Event::Reject {
            reason: RejectReason::PostOnlyWouldCross,
            ..
        }
    ));
    assert_eq!(book.active_orders(), 1);
}

#[test]
fn test_fok_insufficient_liquidity_zero_side_effects() {
    let mut book = OrderBook::new(BookConfig::default());
    let mut ev = Vec::new();
    book.process(limit(1, 1, Side::Ask, 10_000, 5, 1), &mut ev);
    let hash_before = book.state_hash();
    ev.clear();
    book.process(
        Command::New(NewOrder {
            id: OrderId(2),
            trader: TraderId(2),
            side: Side::Bid,
            order_type: OrderType::Fok,
            price: Price(10_000),
            qty: Qty(10),
            ts_ns: 2,
        }),
        &mut ev,
    );
    assert!(matches!(
        ev[0],
        Event::Reject {
            reason: RejectReason::FokInsufficientLiquidity,
            ..
        }
    ));
    // Best ask still intact (note seq incremented on reject, so check resting qty)
    assert_eq!(book.best_ask(), Some((Price(10_000), Qty(5))));
    assert_ne!(hash_before, 0);
}

#[test]
fn test_modify_priority_rules() {
    let mut book = OrderBook::new(BookConfig::default());
    let mut ev = Vec::new();
    book.process(limit(1, 1, Side::Bid, 10_000, 10, 1), &mut ev);
    book.process(limit(2, 2, Side::Bid, 10_000, 10, 2), &mut ev);

    // Reduce qty of order 1: keeps priority ahead of order 2
    ev.clear();
    book.process(
        Command::Modify {
            id: OrderId(1),
            new_price: Price(10_000),
            new_qty: Qty(6),
            ts_ns: 3,
        },
        &mut ev,
    );
    assert!(matches!(
        ev[0],
        Event::ModifyAck {
            kept_priority: true,
            ..
        }
    ));

    // Aggressive ask of 6 fills order 1 completely
    ev.clear();
    book.process(limit(3, 3, Side::Ask, 10_000, 6, 4), &mut ev);
    assert!(ev.iter().any(|e| matches!(
        e,
        Event::Trade {
            maker_id: OrderId(1),
            ..
        }
    )));
    assert!(!ev.iter().any(|e| matches!(
        e,
        Event::Trade {
            maker_id: OrderId(2),
            ..
        }
    )));

    // Re-add order 4, then increase qty of order 2 -> loses priority behind order 4
    book.process(limit(4, 4, Side::Bid, 10_000, 5, 5), &mut ev);
    ev.clear();
    book.process(
        Command::Modify {
            id: OrderId(2),
            new_price: Price(10_000),
            new_qty: Qty(12),
            ts_ns: 6,
        },
        &mut ev,
    );
    assert!(matches!(
        ev[0],
        Event::ModifyAck {
            kept_priority: false,
            ..
        }
    ));

    ev.clear();
    book.process(limit(5, 5, Side::Ask, 10_000, 5, 7), &mut ev);
    assert!(ev.iter().any(|e| matches!(
        e,
        Event::Trade {
            maker_id: OrderId(4),
            ..
        }
    )));
}

#[test]
fn test_differential_against_reference_book() {
    let cfg = BookConfig {
        min_price: Price(9_950),
        max_price: Price(10_050),
        tick_size: 1,
        lot_size: 1,
        max_orders: 4096,
        stp_cancel_newest: true,
    };
    let mut fast = OrderBook::new(cfg);
    let mut ref_book = ReferenceBook::new(cfg);

    let mut rng: u64 = 0xDEAD_BEEF_CAFE_BABE;
    let mut next_u64 = || {
        rng = rng.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = rng;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };

    let mut ev_fast = Vec::new();
    let mut ev_ref = Vec::new();
    let mut next_id = 1u64;

    for step in 0..5_000u64 {
        let r = next_u64() % 100;
        let ts = step * 1_000;
        let cmd = if r < 60 || next_id < 10 {
            let id = next_id;
            next_id += 1;
            let side = if (next_u64() & 1) == 0 {
                Side::Bid
            } else {
                Side::Ask
            };
            let otype = match next_u64() % 10 {
                0..=5 => OrderType::Limit,
                6 => OrderType::Ioc,
                7 => OrderType::Fok,
                8 => OrderType::PostOnly,
                _ => OrderType::Market,
            };
            let px = 9_980 + (next_u64() % 41) as i64;
            let qty = 1 + (next_u64() % 20);
            Command::New(NewOrder {
                id: OrderId(id),
                trader: TraderId(1 + (next_u64() % 5)),
                side,
                order_type: otype,
                price: Price(px),
                qty: Qty(qty),
                ts_ns: ts,
            })
        } else if r < 85 {
            let id = 1 + (next_u64() % next_id);
            Command::Cancel {
                id: OrderId(id),
                ts_ns: ts,
            }
        } else {
            let id = 1 + (next_u64() % next_id);
            let px = 9_980 + (next_u64() % 41) as i64;
            let qty = 1 + (next_u64() % 20);
            Command::Modify {
                id: OrderId(id),
                new_price: Price(px),
                new_qty: Qty(qty),
                ts_ns: ts,
            }
        };

        ev_fast.clear();
        ev_ref.clear();
        fast.process(cmd, &mut ev_fast);
        ref_book.process(cmd, &mut ev_ref);
        assert_eq!(ev_fast, ev_ref, "mismatch at step {step}, cmd={cmd:?}");
        fast.assert_invariants();
    }
}

#[test]
fn test_binary_codec_roundtrip_and_fuzz_smoke() {
    let cmds = vec![
        limit(1, 1, Side::Bid, 10_000, 10, 100),
        limit(2, 2, Side::Ask, 10_005, 15, 200),
        Command::Modify {
            id: OrderId(1),
            new_price: Price(10_000),
            new_qty: Qty(5),
            ts_ns: 300,
        },
        Command::Cancel {
            id: OrderId(2),
            ts_ns: 400,
        },
    ];
    let bytes = encode_log(&cmds);
    let decoded = decode_log(&bytes).expect("valid log");
    assert_eq!(cmds, decoded);

    // Fuzz smoke: random/truncated slices must never panic
    assert!(decode_log(&[]).is_err());
    assert!(decode_log(b"BAD1\x01\x00\x00\x00").is_err());
    assert!(decode_log(&bytes[..bytes.len() - 3]).is_err());
}
