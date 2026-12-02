//! WebAssembly bindings exposing matching engine and simulation to browser Web Workers.

#[must_use]
pub fn wasm_ready() -> bool {
    backtest::backtest_ready()
}
