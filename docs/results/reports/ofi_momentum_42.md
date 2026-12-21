# Backtest Report: ofi_momentum (SIM)
- **Seed:** `42` | **State Hash:** `0x63979256285ea3eb`
- **Net PnL:** `-1125.87` | **Max Drawdown:** `1125.87`
- **Sharpe (annualized):** `-1.414` (95% Stationary Bootstrap CI: `[-3.861, -0.390]`)
- **Sortino:** `-1.876` | **Turnover:** `291` lots | **Fill Rate:** `95.3%`
- **Walk-Forward Sharpes (Train / Val / Test):** `-5.07 / -0.64 / -1.85`

## Multiple-Testing & Statistical Caveats
Running multiple strategy configurations on one synthetic seed inflates apparent Sharpe ratios. Walk-forward splits and stationary-bootstrap CIs mitigate overfitting, and REPLAY mode assumes zero market impact.
