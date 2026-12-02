//! Proves zero heap allocation on the matching engine hot path using a counting global allocator.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use lob::{
    BookConfig, Command, Event, NewOrder, OrderBook, OrderId, OrderType, Price, Qty, Side, TraderId,
};

struct CountingAlloc;

static TRACKING: AtomicBool = AtomicBool::new(false);
static ALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if TRACKING.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

#[test]
fn test_zero_heap_allocations_on_hot_path() {
    let mut book = OrderBook::new(BookConfig::default());
    let mut events: Vec<Event> = Vec::with_capacity(256);

    // Warmup
    for i in 1..=100u64 {
        events.clear();
        book.process(
            Command::New(NewOrder {
                id: OrderId(i),
                trader: TraderId(1),
                side: Side::Bid,
                order_type: OrderType::Limit,
                price: Price(10_000),
                qty: Qty(5),
                ts_ns: i,
            }),
            &mut events,
        );
    }

    ALLOC_COUNT.store(0, Ordering::SeqCst);
    TRACKING.store(true, Ordering::SeqCst);

    for i in 101..=5_000u64 {
        events.clear();
        let side = if i % 2 == 0 { Side::Bid } else { Side::Ask };
        book.process(
            Command::New(NewOrder {
                id: OrderId(i),
                trader: TraderId((i % 7) + 1),
                side,
                order_type: OrderType::Limit,
                price: Price(9_995 + (i % 12) as i64),
                qty: Qty(5),
                ts_ns: i,
            }),
            &mut events,
        );
        if i > 200 && i % 3 == 0 {
            events.clear();
            book.process(
                Command::Cancel {
                    id: OrderId(i - 50),
                    ts_ns: i,
                },
                &mut events,
            );
        }
    }

    TRACKING.store(false, Ordering::SeqCst);
    let allocs = ALLOC_COUNT.load(Ordering::SeqCst);
    assert_eq!(allocs, 0, "hot path performed {allocs} heap allocations!");
}
