//! Cache berkuota (Master Prompt §11.8): kategori, ukuran, last-access,
//! pinning, LRU eviction — pinned tidak pernah dihapus; evict tidak menyentuh
//! metadata permanen (hanya baris `cache_entries`).

use rusqlite::{OptionalExtension, params};

use crate::db::Db;
use crate::error::DbError;

/// Sisipkan/segarkan satu entri cache — `last_accessed` dan `is_pinned` entri
/// lama dipertahankan (tak sengaja unpin saat update ukuran = bug).
pub fn cache_insert(
    db: &mut Db,
    cache_key: &str,
    category: &str,
    ref_path: Option<&str>,
    size_bytes: i64,
    is_pinned: bool,
    at_ms: i64,
) -> Result<(), DbError> {
    db.conn().execute(
        "INSERT INTO cache_entries (cache_key, category, ref_path, size_bytes,
                                   last_accessed_ms, is_pinned)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (cache_key) DO UPDATE SET
             category = excluded.category,
             ref_path = excluded.ref_path,
             size_bytes = excluded.size_bytes",
        params![
            cache_key,
            category,
            ref_path,
            size_bytes,
            at_ms,
            i32::from(is_pinned)
        ],
    )?;
    Ok(())
}

/// Sentuh akses — memperbarui posisi LRU.
pub fn cache_touch(db: &mut Db, cache_key: &str, at_ms: i64) -> Result<(), DbError> {
    db.conn().execute(
        "UPDATE cache_entries SET last_accessed_ms = ?2 WHERE cache_key = ?1",
        params![cache_key, at_ms],
    )?;
    Ok(())
}

/// Pin / unpin entri (pinned selamat dari evict).
pub fn cache_set_pinned(db: &mut Db, cache_key: &str, is_pinned: bool) -> Result<(), DbError> {
    db.conn().execute(
        "UPDATE cache_entries SET is_pinned = ?2 WHERE cache_key = ?1",
        params![cache_key, i32::from(is_pinned)],
    )?;
    Ok(())
}

/// Total ukuran cache (semua kategori).
pub fn cache_total_bytes(db: &mut Db) -> Result<i64, DbError> {
    let total: i64 = db.conn().query_row(
        "SELECT COALESCE(SUM(size_bytes), 0) FROM cache_entries",
        [],
        |r| r.get(0),
    )?;
    Ok(total)
}

/// Daftar key + status pin (observabilitas/tes).
pub fn cache_keys(db: &mut Db) -> Result<Vec<(String, bool)>, DbError> {
    let mut stmt = db
        .conn()
        .prepare("SELECT cache_key, is_pinned FROM cache_entries ORDER BY cache_key")?;
    let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get::<_, i32>(1)? != 0)))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Evict LRU non-pinned sampai total ≤ `quota`. Mengembalikan key yang
/// dihapus (terlama dulu). Bila total masih > quota karena semua sisa pinned →
/// [`DbError::CacheQuotaUnreachable`] (jujur — tanpa mengklaim sukses palsu).
pub fn cache_evict(db: &mut Db, quota: i64) -> Result<Vec<String>, DbError> {
    let mut evicted = Vec::new();
    loop {
        let total = cache_total_bytes(db)?;
        if total <= quota {
            return Ok(evicted);
        }
        let victim: Option<String> = db
            .conn()
            .query_row(
                "SELECT cache_key FROM cache_entries
                 WHERE is_pinned = 0
                 ORDER BY last_accessed_ms ASC, cache_key ASC
                 LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()?;
        let Some(key) = victim else {
            return Err(DbError::CacheQuotaUnreachable);
        };
        db.conn().execute(
            "DELETE FROM cache_entries WHERE cache_key = ?1",
            [key.as_str()],
        )?;
        evicted.push(key);
    }
}

/// Bersihkan satu kategori tanpa menyentuh pinned (API
/// `clear_cache_category` pada kontrak).
pub fn cache_clear_category(db: &mut Db, category: &str) -> Result<u64, DbError> {
    let n = db.conn().execute(
        "DELETE FROM cache_entries WHERE category = ?1 AND is_pinned = 0",
        [category],
    )?;
    Ok(n as u64)
}
