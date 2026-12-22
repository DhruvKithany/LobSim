# Backtest Report: avellaneda_stoikov_mm (SIM)
- **Seed:** `42` | **State Hash:** `0x4981ba76006bfdec`
- **Net PnL:** `411.68` | **Max Drawdown:** `95.30`
- **Sharpe (annualized):** `2.949` (95% Stationary Bootstrap CI: `[0.908, 5.318]`)
- **Sortino:** `4.225` | **Turnover:** `559` lots | **Fill Rate:** `45.3%`
- **Walk-Forward Sharpes (Train / Val / Test):** `3.44 / 2.99 / 2.69`

## Multiple-Testing & Statistical Caveats
Running multiple strategy configurations on one synthetic seed inflates apparent Sharpe ratios. Walk-forward splits and stationary-bootstrap CIs mitigate overfitting, and REPLAY mode assumes zero market impact.
