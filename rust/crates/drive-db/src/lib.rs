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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_starts_at_version_one() {
        assert_eq!(SCHEMA_VERSION, 1);
        assert!(SCHEMA_VERSION > 0);
    }

    #[test]
    fn master_key_length_is_32_bytes() {
        assert_eq!(DB_MASTER_KEY_BYTES, 32);
    }
}
