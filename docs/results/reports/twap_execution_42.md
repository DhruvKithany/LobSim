# Backtest Report: twap_execution (SIM)
- **Seed:** `42` | **State Hash:** `0x1bcdf50d1a3640b9`
- **Net PnL:** `-197.01` | **Max Drawdown:** `2610.00`
- **Sharpe (annualized):** `-0.133` (95% Stationary Bootstrap CI: `[-2.032, 2.426]`)
- **Sortino:** `-0.170` | **Turnover:** `60` lots | **Fill Rate:** `100.0%`
- **Walk-Forward Sharpes (Train / Val / Test):** `-0.20 / -2.00 / 2.66`

## Multiple-Testing & Statistical Caveats
Running multiple strategy configurations on one synthetic seed inflates apparent Sharpe ratios. Walk-forward splits and stationary-bootstrap CIs mitigate overfitting, and REPLAY mode assumes zero market impact.
