//! `drive-db` — basis data SQLCipher + FTS5 per akun.
//!
//! Tanggung jawab (Master Prompt §11): database per akun, skema ternormalisasi
//! `logical_files` → `file_parts` (menutup audit T2 / issue #81), migrasi berjenjang,
//! SQLCipher AES-256 (kunci dari platform, ADR 0003), batas transaksi tegas,
//! FTS5 pencarian, dan cache berkuota.

/// Versi skema database saat ini (migrasi wajib monotik naik).
pub const SCHEMA_VERSION: u32 = 1;

/// Panjang kunci database master (256 bit) — dipasok platform (ADR 0003).
pub const DB_MASTER_KEY_BYTES: usize = 32;

// Invarian konstanta dikunci saat KOMPILASI (const assertion):
// gagal build bila dilanggar — lebih kuat dari unit test runtime, dan
// bebas dari clippy::assertions_on_constants tanpa perlu #[allow].
const _: () = {
    assert!(SCHEMA_VERSION == 1);
    assert!(SCHEMA_VERSION > 0);
    assert!(DB_MASTER_KEY_BYTES == 32);
};
