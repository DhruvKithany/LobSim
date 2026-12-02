//! Synthetic order-flow generator and historical dataset loaders.

#[must_use]
pub fn flow_ready() -> bool {
    lob::engine_abi_version() == 1
}
