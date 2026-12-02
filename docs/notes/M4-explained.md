# M4 Explained — Event-Driven Backtester & Statistical Honesty

## Key Design Decisions & Tradeoffs
- **Two Explicit Modes (`SIM` vs `REPLAY`):** `SIM` routes strategy orders through the live `OrderBook` (moving liquidity); `REPLAY` assumes zero market impact and uses conservative queue/latency assumptions.
- **Monotone Timestamp Assertion:** Every incoming event asserts `cmd_ts >= prev_ts` to prevent accidental lookahead bias.
- **Stationary Bootstrap CI:** Uses Politis-Romano geometric block resampling (`p_restart = 0.10`, expected block length 10) to preserve serial dependence in returns when estimating 95% Sharpe confidence intervals.

## Generated Results (`seed = 42`, `N = 4,000` events)
| Strategy | Net PnL | Sharpe | 95% Bootstrap CI | Walk-Forward Sharpes |
| :--- | :---: | :---: | :---: | :---: |
| `avellaneda_stoikov_mm` | +2497.34 | 1.624 | [0.658, 3.521] | — |
| `ofi_momentum` | -1167.36 | -1.381 | [-3.448, -0.005] | — |
| `twap_execution` | -155.01 | -0.078 | [-1.748, 1.815] | — |

## 5 Interview Questions & Answers
1. **Why does naive i.i.d. bootstrap underestimate Sharpe CI width on trading returns?**
   - Financial/tick returns exhibit autocorrelation and volatility clustering; stationary block bootstrap preserves local dependence.
2. **What is the reservation price in Avellaneda-Stoikov market making?**
   - $r = s - q \gamma \sigma^2 (T - t)$, shifting quotes down when long ($q > 0$) to incentivize inventory reduction.
3. **Why report negative results like `ofi_momentum` (`Sharpe = -1.381`)?**
   - Crossing the spread with IOC orders against a mean-reverting/stationary synthetic mid incurs taker fees + half-spread cost; hiding negative runs is selection bias.
4. **What is multiple-testing / p-hacking risk in backtesting?**
   - Testing $N$ parameter combinations on one dataset inflates $\max(\text{Sharpe})$; walk-forward out-of-sample splits and deflated Sharpe adjustments are required.
5. **Why separate maker (`-0.2 bps`) and taker (`+0.5 bps`) fees?**
   - Passive `PostOnly` quotes earn rebates while aggressive `IOC` orders pay crossing fees, fundamentally changing strategy viability.
