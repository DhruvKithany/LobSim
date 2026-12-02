# Backtest Report: twap_execution (SIM)
- **Seed:** `42` | **State Hash:** `0x4910aeda0e3fc5fc`
- **Net PnL:** `-155.01` | **Max Drawdown:** `2610.00`
- **Sharpe (annualized):** `-0.078` (95% Stationary Bootstrap CI: `[-1.748, 1.815]`)
- **Sortino:** `-0.108` | **Turnover:** `60` lots | **Fill Rate:** `141.7%`
- **Walk-Forward Sharpes (Train / Val / Test):** `-0.21 / -1.32 / 2.15`

## Multiple-Testing & Statistical Caveats
Running multiple strategy configurations on one synthetic seed inflates apparent Sharpe ratios. Walk-forward splits and stationary-bootstrap CIs mitigate overfitting, and REPLAY mode assumes zero market impact.
