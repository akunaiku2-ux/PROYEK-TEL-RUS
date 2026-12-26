//! Operasi channel penyimpan (Master Prompt §11.2, kontrak §3) — baris lokal
//! `storage_channels`. Daftar/primary/rollover dikelola penuh di lokal;
//! pembuatan channel Telegram aktif di server menunggu transport DC
//! tersambung (batasan v1.0.0 — lihat `docs/final-report-core-v1.0.0.md`).

use rusqlite::params;

use crate::db::Db;
use crate::error::DbError;
use crate::files::new_id;

/// Baris `storage_channels` untuk daftar — cermin kontrak `ChannelInfo`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelRow {
    /// Id channel.
    pub id: String,
    /// Judul tampilan.
    pub title: String,
    /// Channel utama (primer)?
    pub is_primary: bool,
    /// Kapasitas byte (0 = belum ditetapkan).
    pub capacity_bytes: u64,
    /// Terpakai byte (dipelihara transfer engine; 0 = belum dihitung).
    pub used_bytes: u64,
    /// Batas part (ambang hitungan rollover).
    pub part_limit: u32,
    /// Rollover otomatis aktif?
    pub rollover_enabled: bool,
    /// Ambang rollover persen (50..=95 — divalidasi facade).
    pub rollover_threshold_pct: u32,
    /// Id channel Telegram (`None` = baris lokal belum terhubung server).
    pub tg_channel_id: Option<i64>,
    /// Access hash untuk `inputPeerChannel` (`None` bila tak diketahui).
    pub tg_access_hash: Option<i64>,
}

/// Petakan satu baris SQL ke [`ChannelRow`] (indeks kolom tetap).
fn row_from(r: &rusqlite::Row<'_>) -> rusqlite::Result<ChannelRow> {
    Ok(ChannelRow {
        id: r.get(0)?,
        title: r.get(1)?,
        is_primary: r.get::<_, i32>(2)? != 0,
        capacity_bytes: r.get::<_, i64>(3)?.max(0) as u64,
        used_bytes: r.get::<_, i64>(4)?.max(0) as u64,
        part_limit: r.get::<_, i64>(5)?.max(0) as u32,
        rollover_enabled: r.get::<_, i32>(6)? != 0,
        rollover_threshold_pct: r.get::<_, i64>(7)?.max(0) as u32,
        tg_channel_id: r.get(8)?,
        tg_access_hash: r.get(9)?,
    })
}

/// Kolom SELECT bersama untuk daftar/detail.
const COLS: &str = "id, title, is_primary, capacity_bytes, used_bytes, \
     part_limit_threshold, auto_rollover_enabled, rollover_threshold_pct, \
     tg_channel_id, tg_access_hash";

impl Db {
    /// Semua channel — primer lebih dulu, lalu judul.
    pub fn list_channels(&mut self) -> Result<Vec<ChannelRow>, DbError> {
        let sql =
            format!("SELECT {COLS} FROM storage_channels ORDER BY is_primary DESC, title ASC");
        let mut stmt = self.conn().prepare(&sql)?;
        let rows = stmt.query_map([], row_from)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Satu channel berdasarkan id (`NotFound` bila tak ada).
    pub fn channel_by_id(&mut self, channel_id: &str) -> Result<ChannelRow, DbError> {
        let sql = format!("SELECT {COLS} FROM storage_channels WHERE id = ?1");
        self.conn()
            .query_row(&sql, params![channel_id], row_from)
            .map_err(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => DbError::NotFound("channel"),
                other => DbError::Sqlite(other),
            })
    }

    /// Buat baris channel lokal baru. Bila belum ada primer, channel ini
    /// menjadi primer (invarian: tepat satu primer setelah channel pertama).
    pub fn insert_channel(&mut self, title: &str, about: &str) -> Result<ChannelRow, DbError> {
        let id = new_id();
        let prefix: String = title.chars().take(32).collect();
        self.conn().execute(
            "INSERT INTO storage_channels (id, group_prefix, title, about)
             VALUES (?1, ?2, ?3, ?4)",
            params![id, prefix, title, about],
        )?;
        let primaries: i64 = self.conn().query_row(
            "SELECT COUNT(*) FROM storage_channels WHERE is_primary != 0",
            [],
            |r| r.get(0),
        )?;
        if primaries == 0 {
            self.conn().execute(
                "UPDATE storage_channels SET is_primary = 1 WHERE id = ?1",
                params![id],
            )?;
        }
        self.channel_by_id(&id)
    }

    /// Tetapkan channel primer (transaksi: semua non-primer, lalu satu ini).
    pub fn set_primary_channel(&mut self, channel_id: &str) -> Result<(), DbError> {
        let tx = self.conn_mut().transaction()?;
        let exists: i64 = tx.query_row(
            "SELECT COUNT(*) FROM storage_channels WHERE id = ?1",
            params![channel_id],
            |r| r.get(0),
        )?;
        if exists == 0 {
            return Err(DbError::NotFound("channel"));
        }
        tx.execute("UPDATE storage_channels SET is_primary = 0", [])?;
        tx.execute(
            "UPDATE storage_channels SET is_primary = 1 WHERE id = ?1",
            params![channel_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Simpan referensi Telegram hasil `channels.createChannel` (M7c).
    pub fn update_channel_tg_ref(
        &mut self,
        channel_id: &str,
        tg_channel_id: i64,
        tg_access_hash: Option<i64>,
    ) -> Result<(), DbError> {
        let n = self.conn().execute(
            "UPDATE storage_channels SET tg_channel_id = ?2, tg_access_hash = ?3 \
             WHERE id = ?1",
            params![channel_id, tg_channel_id, tg_access_hash],
        )?;
        if n == 0 {
            return Err(DbError::NotFound("channel"));
        }
        Ok(())
    }

    /// Perbarui `last_pts` channel setelah sinkronisasi riwayat (M7c).
    pub fn update_channel_last_pts(
        &mut self,
        channel_id: &str,
        pts: i64,
    ) -> Result<(), DbError> {
        let n = self.conn().execute(
            "UPDATE storage_channels SET last_pts = ?2 WHERE id = ?1",
            params![channel_id, pts],
        )?;
        if n == 0 {
            return Err(DbError::NotFound("channel"));
        }
        Ok(())
    }

    /// Ubah rollover: aktif/nonaktif + ambang persen (validasi 50..=95
    /// dilakukan facade sebelum panggilan ini).
    pub fn update_channel_rollover(
        &mut self,
        channel_id: &str,
        enabled: bool,
        threshold_pct: u32,
    ) -> Result<(), DbError> {
        let n = self.conn().execute(
            "UPDATE storage_channels
             SET auto_rollover_enabled = ?1, rollover_threshold_pct = ?2
             WHERE id = ?3",
            params![i32::from(enabled), i64::from(threshold_pct), channel_id],
        )?;
        if n == 0 {
            return Err(DbError::NotFound("channel"));
        }
        Ok(())
    }
}
