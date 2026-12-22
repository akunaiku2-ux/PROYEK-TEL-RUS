//! `drive-ffi` — pembungkus UniFFI khusus Android (`app-android/`).
//!
//! Kontrak: `docs/contracts/uniffi-contract.md`. Crate ini HANYA lapisan interop:
//! menerjemahkan tipe, memetakan error, menangkap panic di batas FFI, dan mengelola
//! callback listener. Logika bisnis tetap di `drive-core`.
//!
//! Status v0.1.x: scaffolding + versi; method engine diekspor bertahap pada M1–M3.

/// Versi crate FFI — mengikuti versi kontrak (`core-contract-v0.1.0`).
pub fn core_version() -> String {
    drive_core::CORE_VERSION.to_string()
}

uniffi::setup_scaffolding!();

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffi_version_matches_contract_version() {
        assert_eq!(core_version(), drive_core::CORE_VERSION);
    }
}
