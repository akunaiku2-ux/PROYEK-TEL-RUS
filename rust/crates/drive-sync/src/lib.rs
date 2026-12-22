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

// Invarian konstanta dikunci saat KOMPILASI (const assertion):
// gagal build bila dilanggar — lebih kuat dari unit test runtime, dan
// bebas dari clippy::assertions_on_constants tanpa perlu #[allow].
const _: () = {
    assert!(MANIFEST_VERSION == 1);
    assert!(FOLDER_STATE_VERSION == 1);
    assert!(SNAPSHOT_MIN_ENTRIES > 0);
};
