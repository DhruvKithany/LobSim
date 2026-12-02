//! Deterministic synthetic order-flow generator and LOBSTER-format historical loader.

use lob::{Command, NewOrder, OrderBook, OrderId, OrderType, Price, Qty, Side, TraderId};

/// Deterministic 64-bit PRNG (SplitMix64) for reproducible order flow.
#[derive(Debug, Clone)]
pub struct SeededRng {
    state: u64,
}

impl SeededRng {
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub fn next_f64(&mut self) -> f64 {
        let v = (self.next_u64() >> 11) as f64;
        (v + 0.5) / ((1u64 << 53) as f64)
    }

    pub fn exp_ns(&mut self, rate_per_sec: f64) -> u64 {
        let u = self.next_f64().clamp(1e-12, 1.0 - 1e-12);
        let dt_sec = -u.ln() / rate_per_sec.max(1e-6);
        (dt_sec * 1e9) as u64
    }

    pub fn normal(&mut self) -> f64 {
        let u1 = self.next_f64().clamp(1e-12, 1.0 - 1e-12);
        let u2 = self.next_f64();
        (-2.0 * u1.ln()).sqrt() * (core::f64::consts::TAU * u2).cos()
    }

    pub fn lognormal_lots(&mut self, mu: f64, sigma: f64) -> u64 {
        let val = (mu + sigma * self.normal()).exp().round();
        (val as u64).clamp(1, 500)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct FlowConfig {
    pub limit_rate_hz: f64,
    pub market_rate_hz: f64,
    pub cancel_rate_hz: f64,
    pub lognormal_mu: f64,
    pub lognormal_sigma: f64,
    pub tail_alpha: f64,
    pub initial_mid_ticks: i64,
}

impl Default for FlowConfig {
    fn default() -> Self {
        Self {
            limit_rate_hz: 60.0,
            market_rate_hz: 15.0,
            cancel_rate_hz: 45.0,
            lognormal_mu: 1.6,
            lognormal_sigma: 0.7,
            tail_alpha: 1.8,
            initial_mid_ticks: 10_000,
        }
    }
}

/// Generate a deterministic Poisson/Lognormal/Heavy-tail order-flow stream.
#[must_use]
pub fn generate_synthetic_flow(cfg: FlowConfig, n_events: usize, seed: u64) -> Vec<Command> {
    let mut rng = SeededRng::new(seed);
    let mut cmds = Vec::with_capacity(n_events);
    let mut ts_ns = 1_000_000u64;
    let mut next_id = 1u64;

    // Resting order tracker for realistic distance/age-aware cancellation hazard: (id, price, ts)
    let mut resting: Vec<(u64, i64, u64)> = Vec::new();
    let mut mid = cfg.initial_mid_ticks;

    // Seed initial 20 levels on each side
    for lvl in 1..=10i64 {
        for side in [Side::Bid, Side::Ask] {
            let px = if side == Side::Bid {
                mid - lvl
            } else {
                mid + lvl
            };
            let id = next_id;
            next_id += 1;
            resting.push((id, px, ts_ns));
            cmds.push(Command::New(NewOrder {
                id: OrderId(id),
                trader: TraderId(1 + (id % 8)),
                side,
                order_type: OrderType::Limit,
                price: Price(px),
                qty: Qty(rng.lognormal_lots(cfg.lognormal_mu, cfg.lognormal_sigma)),
                ts_ns,
            }));
        }
    }

    let total_rate = cfg.limit_rate_hz + cfg.market_rate_hz + cfg.cancel_rate_hz;
    for _ in 0..n_events {
        ts_ns += rng.exp_ns(total_rate).max(1);
        let u = rng.next_f64() * total_rate;

        if u < cfg.limit_rate_hz || resting.is_empty() {
            let id = next_id;
            next_id += 1;
            let side = if (rng.next_u64() & 1) == 0 {
                Side::Bid
            } else {
                Side::Ask
            };
            // Heavy-tailed Pareto offset from mid
            let pareto = (1.0 - rng.next_f64()).powf(-1.0 / cfg.tail_alpha) - 1.0;
            let offset = (pareto.round() as i64).clamp(0, 40);
            let px = if side == Side::Bid {
                (mid + 1 - offset).clamp(9_001, 10_999)
            } else {
                (mid - 1 + offset).clamp(9_001, 10_999)
            };
            let qty = rng.lognormal_lots(cfg.lognormal_mu, cfg.lognormal_sigma);
            resting.push((id, px, ts_ns));
            cmds.push(Command::New(NewOrder {
                id: OrderId(id),
                trader: TraderId(1 + (rng.next_u64() % 12)),
                side,
                order_type: OrderType::Limit,
                price: Price(px),
                qty: Qty(qty),
                ts_ns,
            }));
        } else if u < cfg.limit_rate_hz + cfg.market_rate_hz {
            let id = next_id;
            next_id += 1;
            let side = if (rng.next_u64() & 1) == 0 {
                Side::Bid
            } else {
                Side::Ask
            };
            // Gentle random-walk drift in reference mid
            mid = (mid + if side == Side::Bid { 1 } else { -1 }).clamp(9_500, 10_500);
            let qty = rng.lognormal_lots(cfg.lognormal_mu * 0.8, cfg.lognormal_sigma);
            cmds.push(Command::New(NewOrder {
                id: OrderId(id),
                trader: TraderId(1 + (rng.next_u64() % 12)),
                side,
                order_type: OrderType::Ioc,
                price: Price(if side == Side::Bid {
                    mid + 20
                } else {
                    mid - 20
                }),
                qty: Qty(qty),
                ts_ns,
            }));
        } else {
            // Distance- and age-weighted cancel hazard
            let idx = (rng.next_u64() as usize) % resting.len();
            let (id, px, born_ts) = resting[idx];
            let dist = (px - mid).abs() as f64;
            let age_s = (ts_ns - born_ts) as f64 / 1e9;
            let hazard = (0.35 + 0.04 * dist + 0.1 * age_s).clamp(0.1, 0.98);
            if rng.next_f64() < hazard {
                resting.swap_remove(idx);
                cmds.push(Command::Cancel {
                    id: OrderId(id),
                    ts_ns,
                });
            }
        }
    }
    cmds
}

/// Parse LOBSTER-format CSV lines: `Time,Type,OrderID,Size,Price,Direction`.
/// Prices in LOBSTER are integer dollars * 10000; mapped to ticks via `tick_div`.
pub fn parse_lobster_csv(csv: &str, tick_div: i64, min_px: i64, max_px: i64) -> Vec<Command> {
    let mut cmds = Vec::new();
    let div = tick_div.max(1);
    for line in csv.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') || t.starts_with("Time") {
            continue;
        }
        let cols: Vec<&str> = t.split(',').collect();
        if cols.len() < 6 {
            continue;
        }
        let Ok(time_s) = cols[0].trim().parse::<f64>() else {
            continue;
        };
        let Ok(msg_type) = cols[1].trim().parse::<u8>() else {
            continue;
        };
        let Ok(id) = cols[2].trim().parse::<u64>() else {
            continue;
        };
        let Ok(size) = cols[3].trim().parse::<u64>() else {
            continue;
        };
        let Ok(raw_px) = cols[4].trim().parse::<i64>() else {
            continue;
        };
        let Ok(dir) = cols[5].trim().parse::<i8>() else {
            continue;
        };

        let ts_ns = (time_s * 1e9) as u64;
        let side = if dir >= 0 { Side::Bid } else { Side::Ask };
        let px = (raw_px / div).clamp(min_px, max_px);

        match msg_type {
            1 => cmds.push(Command::New(NewOrder {
                id: OrderId(id),
                trader: TraderId(99),
                side,
                order_type: OrderType::Limit,
                price: Price(px),
                qty: Qty(size.max(1)),
                ts_ns,
            })),
            2 | 3 => cmds.push(Command::Cancel {
                id: OrderId(id),
                ts_ns,
            }),
            4 | 5 => cmds.push(Command::New(NewOrder {
                id: OrderId(id.saturating_add(10_000_000)),
                trader: TraderId(98),
                side: side.opposite(),
                order_type: OrderType::Ioc,
                price: Price(px),
                qty: Qty(size.max(1)),
                ts_ns,
            })),
            _ => {}
        }
    }
    cmds
}

#[derive(Debug, Clone, Copy)]
pub struct FlowStats {
    pub total_cmds: usize,
    pub mean_spread_ticks: f64,
    pub mean_size_lots: f64,
    pub signed_flow_autocorr_lag1: f64,
}

/// Compute summary microstructure statistics by replaying `cmds` through `OrderBook`.
#[must_use]
pub fn analyze_flow(cmds: &[Command]) -> FlowStats {
    let mut book = OrderBook::new(lob::BookConfig::default());
    let mut events = Vec::with_capacity(16);
    let mut spread_sum = 0.0;
    let mut spread_cnt = 0usize;
    let mut size_sum = 0.0;
    let mut size_cnt = 0usize;
    let mut signs: Vec<f64> = Vec::new();

    for &c in cmds {
        events.clear();
        book.process(c, &mut events);
        if let Command::New(o) = c {
            size_sum += o.qty.0 as f64;
            size_cnt += 1;
            signs.push(if o.side == Side::Bid { 1.0 } else { -1.0 });
        }
        if let (Some((b, _)), Some((a, _))) = (book.best_bid(), book.best_ask()) {
            spread_sum += (a.0 - b.0) as f64;
            spread_cnt += 1;
        }
    }

    let autocorr = if signs.len() > 2 {
        let n = (signs.len() - 1) as f64;
        let mean = signs.iter().sum::<f64>() / signs.len() as f64;
        let mut num = 0.0;
        let mut den = 0.0;
        for i in 0..signs.len() - 1 {
            num += (signs[i] - mean) * (signs[i + 1] - mean);
            den += (signs[i] - mean).powi(2);
        }
        if den > 1e-12 {
            (num / n) / (den / n)
        } else {
            0.0
        }
    } else {
        0.0
    };

    FlowStats {
        total_cmds: cmds.len(),
        mean_spread_ticks: if spread_cnt > 0 {
            spread_sum / spread_cnt as f64
        } else {
            0.0
        },
        mean_size_lots: if size_cnt > 0 {
            size_sum / size_cnt as f64
        } else {
            0.0
        },
        signed_flow_autocorr_lag1: autocorr,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_flow_generation() {
        let a = generate_synthetic_flow(FlowConfig::default(), 500, 42);
        let b = generate_synthetic_flow(FlowConfig::default(), 500, 42);
        assert_eq!(a, b);
        let st = analyze_flow(&a);
        assert!(st.mean_spread_ticks >= 1.0);
        assert!(st.mean_size_lots > 1.0);
    }

    #[test]
    fn lobster_parser_smoke() {
        let sample = "34200.001,1,101,10,1000000,1\n34200.002,1,102,15,1000500,-1\n34200.003,3,101,10,1000000,1\n";
        let cmds = parse_lobster_csv(sample, 100, 9_000, 11_000);
        assert_eq!(cmds.len(), 3);
    }
}
