//! Framework migrasi berjenjang (Master Prompt §11.3): versi unik, transaksi
//! per langkah, checksum anti-edit, aman terhadap crash di tengah, precondition
//! (baris sudah tercatat = sudah terap) + postcondition ketat.

use rusqlite::{Connection, OptionalExtension, params};

use crate::error::DbError;
use crate::schema::{Migration, migrations, sha256_hex};

/// Terapkan semua migrasi hingga `target` (termasuk). Mengembalikan versi yang
/// baru diterapkan pada panggilan ini (kosong bila sudah sinkron).
///
/// Setiap migrasi berjalan dalam SATU transaksi: crash di tengah → rollback
/// penuh, `schema_migrations` tidak pernah menyimpan versi tanpa skrip sukses.
pub fn apply(conn: &mut Connection, target: u32) -> Result<Vec<u32>, DbError> {
    conn.execute_batch(crate::schema::BOOTSTRAP)?;
    let known = migrations();
    verify_recorded(conn, &known)?;

    let mut applied = Vec::new();
    for m in known.iter().filter(|m| m.version <= target) {
        let already: Option<i64> = conn
            .query_row(
                "SELECT 1 FROM schema_migrations WHERE version = ?1",
                [m.version],
                |_| Ok(1),
            )
            .optional()?;
        if already.is_some() {
            continue;
        }
        apply_one(conn, m)?;
        applied.push(m.version);
    }
    Ok(applied)
}

/// Terapkan hingga versi tertinggi build ini.
pub fn apply_latest(conn: &mut Connection) -> Result<Vec<u32>, DbError> {
    let target = migrations().iter().map(|m| m.version).max().unwrap_or(0);
    apply(conn, target)
}

/// Versi tertinggi yang tercatat (0 bila belum ada migrasi).
pub fn recorded_version(conn: &Connection) -> Result<u32, DbError> {
    conn.execute_batch(crate::schema::BOOTSTRAP)?;
    let v: Option<i64> = conn
        .query_row("SELECT MAX(version) FROM schema_migrations", [], |r| {
            r.get(0)
        })
        .optional()?
        .flatten();
    Ok(v.unwrap_or(0) as u32)
}

/// Semua versi tercatat terurut.
pub fn recorded_versions(conn: &Connection) -> Result<Vec<u32>, DbError> {
    conn.execute_batch(crate::schema::BOOTSTRAP)?;
    let mut stmt = conn.prepare("SELECT version FROM schema_migrations ORDER BY version")?;
    let rows = stmt.query_map([], |r| r.get::<_, i64>(0))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row? as u32);
    }
    Ok(out)
}

/// Deteksi drift checksum + versi asing (downgrade build) SEBELUM menyentuh data.
fn verify_recorded(conn: &Connection, known: &[Migration]) -> Result<(), DbError> {
    let mut stmt =
        conn.prepare("SELECT version, checksum FROM schema_migrations ORDER BY version")?;
    let rows = stmt.query_map([], |r| {
        Ok((r.get::<_, i64>(0)? as u32, r.get::<_, String>(1)?))
    })?;
    for row in rows {
        let (version, checksum) = row?;
        match known.iter().find(|m| m.version == version) {
            None => {
                return Err(DbError::MigrationFailed {
                    version,
                    reason: "tercatat di DB tetapi tidak dikenal build ini (downgrade?)".into(),
                });
            }
            Some(m) if m.checksum() != checksum => {
                return Err(DbError::MigrationChecksum { version });
            }
            Some(_) => {}
        }
    }
    Ok(())
}

/// Satu migrasi = satu transaksi + postcondition wajib lulus.
fn apply_one(conn: &mut Connection, m: &Migration) -> Result<(), DbError> {
    let tx = conn.transaction()?;
    tx.execute_batch(m.sql)
        .map_err(|e| DbError::MigrationFailed {
            version: m.version,
            reason: e.to_string(),
        })?;
    let post: i64 = tx
        .query_row(m.postcondition, [], |r| r.get(0))
        .map_err(|e| DbError::MigrationFailed {
            version: m.version,
            reason: format!("postcondition: {e}"),
        })?;
    if post != 1 {
        return Err(DbError::MigrationFailed {
            version: m.version,
            reason: "postcondition tidak terpenuhi".into(),
        });
    }
    tx.execute(
        "INSERT INTO schema_migrations (version, name, checksum, applied_at_ms)
         VALUES (?1, ?2, ?3, ?4)",
        params![m.version as i64, m.name, m.checksum(), now_ms()],
    )?;
    tx.commit()?;
    Ok(())
}

/// Waktu epoch milidetik (jam lokal proses — kolom audit).
fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Ekspos checksum agar tes dapat memalsukan baris tercatat.
#[must_use]
pub fn sql_checksum(sql: &str) -> String {
    sha256_hex(sql)
}
