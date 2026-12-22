//! `drive-core` — facade API publik tunggal engine TelRus Drive.
//!
//! Crate ini dipakai langsung oleh `windows/` (path dependency) DAN oleh `drive-ffi`
//! untuk Android. Kontrak publik: `docs/contracts/core-api-spec.md` (v0.1.0).
//!
//! Status v0.1.x: lifecycle + tipe kontrak sudah terimplementasi; method operasional
//! (auth, sync, transfer, dst.) diimplementasikan pada milestone M1–M3 dan sementara
//! mengembalikan `DriveError::NotImplementedYet` (diizinkan HANYA selama kontrak v0.1.x).

pub mod config;
pub mod engine;
pub mod error;
pub mod events;

pub use config::{DriveConfig, MasterKeyProvider};
pub use engine::{ComponentStatus, DriveEngine, SelfCheckReport};
pub use error::{DriveError, ErrorCode};
pub use events::{AuthState, CacheCategory, EngineEvent, SecurityWarningKind, TransferKind};

/// Versi crate = versi kontrak (`core-contract-v0.1.0`).
pub const CORE_VERSION: &str = env!("CARGO_PKG_VERSION");

// Versi kontrak dikunci saat kompilasi. `==` pada &str memanggil PartialEq yang
// belum const-stable, jadi bandingkan byte-per-byte secara eksplisit.
const _: () = {
    const fn same(a: &[u8], b: &[u8]) -> bool {
        if a.len() != b.len() {
            return false;
        }
        let mut i = 0;
        while i < a.len() {
            if a[i] != b[i] {
                return false;
            }
            i += 1;
        }
        true
    }
    assert!(same(CORE_VERSION.as_bytes(), b"0.1.0"));
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_types_are_reexported() {
        let _provider = MasterKeyProvider::Internal;
        let _state = AuthState::LoggedOut;
        let _kind = TransferKind::UploadPath;
        let _code = ErrorCode::Internal;
    }
}
