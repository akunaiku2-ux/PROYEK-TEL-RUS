//! Persistensi worker bot (tabel `bot_workers`, migrasi v1) — kontrak §4.
//! Pool in-memory `drive-botpool` adalah salinan kerja runtime; tabel ini
//! sumber kebenaran persisten agar daftar bot + rate-limit terbaca ulang
//! setelah restart. Kolom `token_sealed` diisi blob kosong pada jalur
//! `bot_add` saat ini (token bot belum dikelola facade — lihat `bot_workers`
//! di skema; jalur token menyusul tanpa mengubah baris yang ada).

use rusqlite::params;

use crate::db::Db;
use crate::error::DbError;

/// Baris `bot_workers` untuk baca-kembali pool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BotWorkerRow {
    /// Id worker (kunci utama).
    pub id: String,
    /// Nama status stabil (`pending|active|cooldown|...` — `WorkerState::as_str`).
    pub status: String,
    /// Cooldown absolut (ms epoch; 0 = tidak dingin).
    pub cooldown_until_ms: i64,
    /// Interval isi ulang bucket (ms).
    pub rate_interval_ms: i64,
    /// Kapasitas burst bucket.
    pub rate_burst: i64,
    /// Batas paralel in-flight.
    pub max_parallel: i64,
    /// Total unggahan sepanjang umur worker.
    pub total_uploads: i64,
    /// Total FLOOD_WAIT yang diterima.
    pub total_flood_waits: i64,
}

/// Petakan satu baris SQL ke [`BotWorkerRow`] (indeks kolom tetap).
fn row_from(r: &rusqlite::Row<'_>) -> rusqlite::Result<BotWorkerRow> {
    Ok(BotWorkerRow {
        id: r.get(0)?,
        status: r.get(1)?,
        cooldown_until_ms: r.get(2)?,
        rate_interval_ms: r.get(3)?,
        rate_burst: r.get(4)?,
        max_parallel: r.get(5)?,
        total_uploads: r.get(6)?,
        total_flood_waits: r.get(7)?,
    })
}

/// Kolom SELECT bersama untuk daftar bot.
const COLS: &str = "id, status, cooldown_until_ms, rate_interval_ms, rate_burst, \
     max_parallel, total_uploads, total_flood_waits";

impl Db {
    /// Semua worker bot — urut id (stabil untuk baca-kembali).
    pub fn list_bot_workers(&mut self) -> Result<Vec<BotWorkerRow>, DbError> {
        let sql = format!("SELECT {COLS} FROM bot_workers ORDER BY id ASC");
        let mut stmt = self.conn().prepare(&sql)?;
        let rows = stmt.query_map([], row_from)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Simpan (atau timpa) satu worker. `token_sealed` hanya ditulis pada
    /// baris baru (blob kosong) — tidak pernah ditimpa di sini.
    pub fn upsert_bot_worker(&mut self, row: &BotWorkerRow) -> Result<(), DbError> {
        self.conn().execute(
            "INSERT INTO bot_workers
                 (id, token_sealed, status, cooldown_until_ms, rate_interval_ms,
                  rate_burst, max_parallel, total_uploads, total_flood_waits)
             VALUES (?1, x'', ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET
                 status = excluded.status,
                 cooldown_until_ms = excluded.cooldown_until_ms,
                 rate_interval_ms = excluded.rate_interval_ms,
                 rate_burst = excluded.rate_burst,
                 max_parallel = excluded.max_parallel,
                 total_uploads = excluded.total_uploads,
                 total_flood_waits = excluded.total_flood_waits",
            params![
                row.id,
                row.status,
                row.cooldown_until_ms,
                row.rate_interval_ms,
                row.rate_burst,
                row.max_parallel,
                row.total_uploads,
                row.total_flood_waits
            ],
        )?;
        Ok(())
    }

    /// Jumlah ikatan bot pada satu channel (dasar `AdminQuota.used`).
    pub fn count_channel_bot_bindings(&mut self, channel_id: &str) -> Result<i64, DbError> {
        let n: i64 = self.conn().query_row(
            "SELECT COUNT(*) FROM channel_bot_bindings WHERE channel_id = ?1",
            params![channel_id],
            |r| r.get(0),
        )?;
        Ok(n)
    }

    /// Catat ikatan bot↔channel (untuk `AdminQuota` + demote tunda).
    /// Id ikatan = `channel:bot` (idempoten terhadap UNIQUE pasangan).
    pub fn insert_channel_bot_binding(
        &mut self,
        channel_id: &str,
        bot_id: &str,
        is_admin_promoted: bool,
    ) -> Result<(), DbError> {
        let id = format!("{channel_id}:{bot_id}");
        self.conn().execute(
            "INSERT INTO channel_bot_bindings
                 (id, channel_id, bot_id, is_admin_promoted)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(channel_id, bot_id) DO UPDATE SET
                 is_admin_promoted = excluded.is_admin_promoted",
            params![id, channel_id, bot_id, is_admin_promoted as i32],
        )?;
        Ok(())
    }

    /// Hapus worker dari persistensi (`NotFound` bila tidak ada baris).
    pub fn delete_bot_worker(&mut self, id: &str) -> Result<(), DbError> {
        let n = self
            .conn()
            .execute("DELETE FROM bot_workers WHERE id = ?1", params![id])?;
        if n == 0 {
            return Err(DbError::NotFound("bot_worker"));
        }
        Ok(())
    }

    /// Perbarui rate-limit tersimpan (`NotFound` bila tidak ada baris).
    pub fn update_bot_worker_rate_limit(
        &mut self,
        id: &str,
        rate_interval_ms: i64,
        rate_burst: i64,
    ) -> Result<(), DbError> {
        let n = self.conn().execute(
            "UPDATE bot_workers SET rate_interval_ms = ?2, rate_burst = ?3 WHERE id = ?1",
            params![id, rate_interval_ms, rate_burst],
        )?;
        if n == 0 {
            return Err(DbError::NotFound("bot_worker"));
        }
        Ok(())
    }
}
