//! UniFFI binding facade for Android Kotlin integration (full UniFFI export in M6).
//!
//! Keeping FFI glue isolated in this crate ensures `lyrics-core` stays clean and
//! directly usable by Tauri v2 without FFI boilerplate.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use lyrics_types::CONTRACT_SCHEMA_VERSION;

/// Returns the frozen core contract schema version for cross-platform compatibility checks.
pub fn contract_schema_version() -> u32 {
    CONTRACT_SCHEMA_VERSION
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffi_exposes_contract_version() {
        assert_eq!(contract_schema_version(), 1);
    }
}
