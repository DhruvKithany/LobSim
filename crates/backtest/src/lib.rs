//! Event-driven backtester, strategies, accounting, and statistical metrics.

#[must_use]
pub fn backtest_ready() -> bool {
    flow::flow_ready()
}
