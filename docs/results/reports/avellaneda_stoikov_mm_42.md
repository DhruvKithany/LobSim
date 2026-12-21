# Backtest Report: avellaneda_stoikov_mm (SIM)
- **Seed:** `42` | **State Hash:** `0xfdf8769cfeb0ab3e`
- **Net PnL:** `1792.39` | **Max Drawdown:** `2704.01`
- **Sharpe (annualized):** `0.691` (95% Stationary Bootstrap CI: `[-0.929, 2.733]`)
- **Sortino:** `0.991` | **Turnover:** `462` lots | **Fill Rate:** `46.3%`
- **Walk-Forward Sharpes (Train / Val / Test):** `6.31 / -0.92 / 1.61`

## Multiple-Testing & Statistical Caveats
Running multiple strategy configurations on one synthetic seed inflates apparent Sharpe ratios. Walk-forward splits and stationary-bootstrap CIs mitigate overfitting, and REPLAY mode assumes zero market impact.
