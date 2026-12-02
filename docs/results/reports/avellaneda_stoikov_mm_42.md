# Backtest Report: avellaneda_stoikov_mm (SIM)
- **Seed:** `42` | **State Hash:** `0x820b875275ec1417`
- **Net PnL:** `2497.34` | **Max Drawdown:** `620.01`
- **Sharpe (annualized):** `1.624` (95% Stationary Bootstrap CI: `[0.658, 3.521]`)
- **Sortino:** `2.385` | **Turnover:** `572` lots | **Fill Rate:** `62.1%`
- **Walk-Forward Sharpes (Train / Val / Test):** `3.30 / 1.81 / 1.67`

## Multiple-Testing & Statistical Caveats
Running multiple strategy configurations on one synthetic seed inflates apparent Sharpe ratios. Walk-forward splits and stationary-bootstrap CIs mitigate overfitting, and REPLAY mode assumes zero market impact.
