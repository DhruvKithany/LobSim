#![forbid(unsafe_code)]

//! Core deterministic Limit Order Book matching engine.

#[must_use]
pub const fn engine_abi_version() -> u32 {
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abi_version_is_positive() {
        assert_eq!(engine_abi_version(), 1);
    }
}
