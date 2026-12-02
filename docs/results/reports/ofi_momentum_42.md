# Backtest Report: ofi_momentum (SIM)
- **Seed:** `42` | **State Hash:** `0xc86b16f9be3af926`
- **Net PnL:** `-1167.36` | **Max Drawdown:** `1167.37`
- **Sharpe (annualized):** `-1.381` (95% Stationary Bootstrap CI: `[-3.448, -0.005]`)
- **Sortino:** `-1.781` | **Turnover:** `323` lots | **Fill Rate:** `143.7%`
- **Walk-Forward Sharpes (Train / Val / Test):** `-5.51 / -0.67 / -3.32`

## Multiple-Testing & Statistical Caveats
Running multiple strategy configurations on one synthetic seed inflates apparent Sharpe ratios. Walk-forward splits and stationary-bootstrap CIs mitigate overfitting, and REPLAY mode assumes zero market impact.
