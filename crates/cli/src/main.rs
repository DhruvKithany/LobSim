use std::env;
use std::fs;
use std::time::Instant;

use lob::arena::OrderNode;
use lob::codec::{decode_log, encode_log};
use lob::{
    BookConfig, Command, Event, NewOrder, OrderBook, OrderId, OrderType, Price, Qty, ReferenceBook,
    Side, TraderId,
};

fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn generate_workload(n: usize, seed: u64) -> Vec<Command> {
    let mut rng = seed;
    let mut cmds = Vec::with_capacity(n);
    let mut next_id = 1u64;
    let mut live_ids: Vec<u64> = Vec::with_capacity(n / 2);

    // Seed initial book depth (200 resting orders)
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

    // Workload mix: 45% passive limit, 40% cancel, 10% aggressive, 5% modify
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

fn measure_timer_overhead_ns() -> u64 {
    let mut best = u64::MAX;
    for _ in 0..10_000 {
        let t0 = Instant::now();
        let t1 = Instant::now();
        let dt = t1.duration_since(t0).as_nanos() as u64;
        if dt < best {
            best = dt;
        }
    }
    best
}

fn percentile(sorted: &[u64], pct: f64) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    let idx = ((sorted.len() - 1) as f64 * pct).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

fn run_bench() {
    let n = 100_000usize;
    let cmds = generate_workload(n, 0x1234_5678_9ABC_DEF0);
    let cfg = BookConfig {
        min_price: Price(9_500),
        max_price: Price(10_500),
        tick_size: 1,
        lot_size: 1,
        max_orders: 131_072,
        stp_cancel_newest: true,
    };

    let timer_overhead = measure_timer_overhead_ns();

    // 1. Fast OrderBook
    let mut book = OrderBook::new(cfg);
    let mut events: Vec<Event> = Vec::with_capacity(64);
    let mut lats = Vec::with_capacity(n);

    // Warmup 5k
    for &c in &cmds[..5_000] {
        events.clear();
        book.process(c, &mut events);
    }

    let t_start = Instant::now();
    for &c in &cmds[5_000..] {
        events.clear();
        let t0 = Instant::now();
        book.process(c, &mut events);
        let dt = t0.elapsed().as_nanos() as u64;
        lats.push(dt.saturating_sub(timer_overhead));
    }
    let total_ns = t_start.elapsed().as_nanos() as f64;
    let measured_n = (n - 5_000) as f64;
    let fast_mps = measured_n / (total_ns / 1e9);
    lats.sort_unstable();

    // 2. Reference BTreeMap Book
    let mut ref_book = ReferenceBook::new(cfg);
    for &c in &cmds[..5_000] {
        events.clear();
        ref_book.process(c, &mut events);
    }
    let r_start = Instant::now();
    for &c in &cmds[5_000..] {
        events.clear();
        ref_book.process(c, &mut events);
    }
    let r_total_ns = r_start.elapsed().as_nanos() as f64;
    let ref_mps = measured_n / (r_total_ns / 1e9);

    println!(
        "=== LobSim Engine Benchmark (N={}, warmup=5000, mix=45/40/10/5) ===",
        n - 5_000
    );
    println!("Timer overhead (min): {timer_overhead} ns");
    println!(
        "OrderNode size      : {} bytes",
        std::mem::size_of::<OrderNode>()
    );
    println!(
        "OrderBook (Arena+Bitmap): {:>10.0} msgs/s | p50={} ns | p99={} ns | p99.9={} ns | max={} ns | hash=0x{:016x}",
        fast_mps,
        percentile(&lats, 0.50),
        percentile(&lats, 0.99),
        percentile(&lats, 0.999),
        lats.last().copied().unwrap_or(0),
        book.state_hash()
    );
    println!(
        "Reference (BTreeMap)    : {:>10.0} msgs/s | speedup={:.2}x",
        ref_mps,
        fast_mps / ref_mps
    );
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("Usage: lobsim-cli <bench | gen-sample <out.bin> | replay <in.bin>>");
        std::process::exit(1);
    }
    match args[1].as_str() {
        "bench" => run_bench(),
        "gen-sample" => {
            let out = args.get(2).expect("missing output path");
            let cmds = generate_workload(1_000, 42);
            fs::write(out, encode_log(&cmds)).expect("write sample");
            println!("Wrote {} commands to {}", cmds.len(), out);
        }
        "replay" => {
            let inp = args.get(2).expect("missing input path");
            let bytes = fs::read(inp).expect("read input");
            let cmds = decode_log(&bytes).expect("decode log");
            let mut book = OrderBook::new(BookConfig::default());
            let mut events = Vec::new();
            for c in cmds {
                book.process(c, &mut events);
            }
            println!(
                "events={} state_hash=0x{:016x}",
                events.len(),
                book.state_hash()
            );
        }
        "report" => {
            let strat = args.get(2).map_or("mm", String::as_str);
            let seed: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(42);
            let out_dir = args.get(4).map_or("docs/results/reports", String::as_str);
            fs::create_dir_all(out_dir).expect("create out_dir");
            let rep = backtest::run_builtin_report(strat, seed, 4_000);
            let json_path = format!("{out_dir}/{}_{}.json", rep.strategy, seed);
            let md_path = format!("{out_dir}/{}_{}.md", rep.strategy, seed);
            fs::write(&json_path, rep.to_json()).expect("write json");
            fs::write(&md_path, rep.to_markdown()).expect("write md");
            println!(
                "Generated {} & {} (PnL={:.2}, Sharpe={:.3}, CI=[{:.3}, {:.3}])",
                json_path,
                md_path,
                rep.total_pnl,
                rep.sharpe,
                rep.sharpe_ci_low,
                rep.sharpe_ci_high
            );
        }
        "flow-compare" => {
            let syn = flow::generate_synthetic_flow(flow::FlowConfig::default(), 2_000, 42);
            let syn_st = flow::analyze_flow(&syn);
            println!(
                "Synthetic (N={}): mean_spread={:.2} ticks, mean_size={:.2} lots, acf1={:.3}",
                syn_st.total_cmds,
                syn_st.mean_spread_ticks,
                syn_st.mean_size_lots,
                syn_st.signed_flow_autocorr_lag1
            );
        }
        other => {
            eprintln!("Unknown command: {other}");
            std::process::exit(1);
        }
    }
}
