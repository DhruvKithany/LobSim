# M3 Explained — Order Flow & Market Data

## Key Design Decisions & Tradeoffs
- **Seeded `SplitMix64` Generator:** Guarantees byte-identical order streams across OS/platforms for a given `seed`.
- **Heavy-Tailed Price Offsets & Lognormal Sizes:** Models realistic fat-tailed order placement around mid-price rather than uniform ticks, and distance/age-weighted cancel hazard.
- **LOBSTER CSV Loader:** Supports standard 6-column LOBSTER message logs (`Time,Type,OrderID,Size,Price,Direction`). Academic sample data is cited with explicit L2/L3 queue-position caveats.

## Measured Comparison (`lobsim-cli flow-compare`)
- **Synthetic (`N=1833`, seed 42):** `mean_spread = 3.96 ticks`, `mean_size = 5.86 lots`, `lag-1 signed flow autocorrelation = -0.042`.
- **Where synthetic fails:** Real equities order flow exhibits strong positive order-splitting autocorrelation (`acf1 ~ +0.2 to +0.5`), intraday U-shaped volume seasonality, and clustered volatility regimes that stationary Poisson arrivals omit.

## 5 Interview Questions & Answers
1. **Why is signed order-flow autocorrelation positive in real markets?**
   - Large institutional parent orders are split into child slices (TWAP/VWAP/POV), creating persistent buy/sell runs.
2. **Why use lognormal rather than uniform order sizes?**
   - Empirical order sizes are right-skewed with a heavy tail of block orders.
3. **What does a LOBSTER dataset lack if only L2 snapshots are available?**
   - True individual order queue positions (`OrderID` FIFO priority) cannot be reconstructed from aggregated L2 depth alone.
4. **Why model cancel hazard as a function of distance from mid and age?**
   - Quotes far from mid or stale in the queue are cancelled more frequently as fair value drifts.
5. **Why forbid wall-clock `SystemTime` in `flow`?**
   - Any wall-clock dependency breaks deterministic replay and makes regression bugs non-reproducible.
