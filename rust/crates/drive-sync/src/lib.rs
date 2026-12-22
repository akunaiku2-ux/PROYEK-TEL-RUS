//! `drive-sync` — manifest, folder tree, snapshot, dan channel scanner.
//!
//! Tanggung jawab (Master Prompt §14): manifest JSON pada caption pesan, folder tree
//! dengan tombstone, resolusi konflik + anti-echo `OwnWrites` (audit T6), snapshot
//! indeks untuk pemulihan cepat, dan scanner channel yang tidak menghapus tulisan sendiri.

/// Versi skema manifest file (kontrak; perubahan = keputusan kontrak).
pub const MANIFEST_VERSION: u32 = 1;

/// Versi skema state folder remote.
pub const FOLDER_STATE_VERSION: u32 = 1;

/// Jumlah entri minimum sebelum snapshot indeks dibuat ulang.
pub const SNAPSHOT_MIN_ENTRIES: u64 = 100;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_versions_are_v1() {
        assert_eq!(MANIFEST_VERSION, 1);
        assert_eq!(FOLDER_STATE_VERSION, 1);
    }

    #[test]
    fn snapshot_threshold_is_positive() {
        assert!(SNAPSHOT_MIN_ENTRIES > 0);
    }
}
