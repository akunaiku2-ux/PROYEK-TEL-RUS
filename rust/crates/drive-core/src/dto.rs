//! DTO publik kontrak `core-api-spec.md` §1 — serializable untuk FFI/UI.

use serde::{Deserialize, Serialize};

/// Info akun (kontrak §1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountInfo {
    /// Id akun.
    pub account_id: String,
    /// Nomor tersensor (tidak pernah penuh).
    pub phone_masked: String,
    /// User id Telegram.
    pub user_id: i64,
    /// Akun utama?
    pub is_primary: bool,
    /// DC.
    pub dc_id: i32,
}

/// Kuota admin channel (kontrak §4) — satu-satunya sumber kebenaran
/// pernyataan "49/50" (§12): `used` dihitung dari ikatan bot tersimpan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdminQuota {
    /// Jumlah bot terikat channel ini.
    pub used: u32,
    /// Batas admin per channel (50).
    pub limit: u32,
    /// Peringatan mendekati/mencapai batas (kosong bila aman).
    pub warnings: Vec<String>,
}

/// Info channel storage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelInfo {
    /// Id channel.
    pub channel_id: String,
    /// Judul.
    pub title: String,
    /// Primer?
    pub is_primary: bool,
    /// Kapasitas byte.
    pub capacity_bytes: u64,
    /// Terpakai.
    pub used_bytes: u64,
    /// Batas part.
    pub part_limit: u32,
    /// Rollover otomatis aktif? (baca-kembali, issue #9)
    pub rollover_enabled: bool,
    /// Ambang rollover persen, 50..=95. (baca-kembali, issue #9)
    pub rollover_threshold_pct: u32,
    /// Id channel Telegram (`None` = baris lokal belum terhubung server).
    pub tg_channel_id: Option<i64>,
    /// Access hash untuk `inputPeerChannel` (`None` bila tak diketahui).
    pub tg_access_hash: Option<i64>,
}

/// Laporan `sync_channel_now` (M7c): impor caption manifest dari riwayat
/// channel Telegram aktif.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelSyncReport {
    /// Jumlah file baru terimpor.
    pub imported: u32,
    /// Pesan dilewati (bukan manifest valid atau kalah dedupe LWW).
    pub skipped: u32,
    /// Total pesan ter-scan dari riwayat.
    pub messages_seen: u32,
}

/// Laporan `scan_and_import_channel` (kontrak §3, M7d): impor caption
/// manifest dari satu channel tertentu; `dry_run` tanpa tulis DB.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanReport {
    /// Channel yang di-scan (id lokal).
    pub channel_id: String,
    /// Total pesan ter-scan dari riwayat.
    pub messages_scanned: u32,
    /// Manifest valid setelah dedupe LWW per `fid`.
    pub manifests_found: u32,
    /// File baru terimpor (0 pada `dry_run`).
    pub imported: u32,
    /// Pesan dilewati (bukan manifest, kalah LWW, atau sudah ada).
    pub skipped: u32,
}

/// Info bot worker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotInfo {
    /// Id worker.
    pub bot_id: String,
    /// Username (tanpa @).
    pub username: Option<String>,
    /// State stabil.
    pub state: String,
    /// Estimasi admin channel.
    pub admin_count: u32,
    /// Preset rate.
    pub rate_preset: String,
    /// Interval rate-limit efektif (ms) — baca-kembali, issue #9.
    pub rate_interval_ms: u64,
    /// Burst rate-limit efektif — baca-kembali, issue #9.
    pub rate_burst: u32,
    /// Cooldown berakhir (ms absolut; 0 = tidak dingin) — issue #9.
    pub cooldown_until_ms: u64,
}

/// Hasil pemeriksaan satu bot (`check_bots_health`, kontrak §4, M7e).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotHealth {
    /// Id worker.
    pub bot_id: String,
    /// Username terakhir terverifikasi (`getMe`).
    pub username: Option<String>,
    /// Sehat (token valid & terverifikasi)?
    pub ok: bool,
    /// State stabil: `active|revoked|banned|unreachable|no_token`.
    pub state: String,
    /// Rincian kegagalan (kosong bila sehat).
    pub detail: String,
}

/// Handle login QR (kontrak §2): `url` dirender UI sebagai QR;
/// `handle_id` adalah korelasi untuk `poll_qr_login`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QrLoginHandle {
    /// Id korelasi poll (bukan token — aman terekspos ke UI).
    pub handle_id: String,
    /// URL login (`tg://login?token=...`).
    pub url: String,
    /// Kedaluwarsa token (unix detik).
    pub expires_at: i64,
}

/// Hasil satu kali poll login QR (kontrak §2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum QrPollResult {
    /// Belum discan/disetujui — poll lagi.
    Pending,
    /// Token kedaluwarsa — mulai ulang dari `start_qr_login`.
    Expired,
    /// Terautentikasi; sesi tersimpan.
    Authorized,
}

/// Entri folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderEntry {
    /// Id folder.
    pub id: String,
    /// Induk (None = root).
    pub parent_id: Option<String>,
    /// Nama.
    pub name: String,
    /// Waktu ubah (ms).
    pub mtime_ms: i64,
}

/// Satu part file (urut) — untuk `get_file_detail`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartInfo {
    /// Urutan part (0-based).
    pub part_index: i64,
    /// Channel penyimpan (rollover: boleh berbeda antar part).
    pub channel_id: Option<String>,
    /// Offset plain awal (byte).
    pub plain_offset: i64,
    /// Ukuran plain part (byte).
    pub plain_size_bytes: i64,
}

/// Info file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileInfo {
    /// Id file logis.
    pub id: String,
    /// Folder induk.
    pub folder_id: Option<String>,
    /// Nama.
    pub name: String,
    /// Ukuran byte.
    pub size_bytes: i64,
    /// Jumlah part.
    pub part_count: i64,
    /// Trashed?
    pub is_trashed: bool,
    /// Waktu ubah.
    pub mtime_ms: i64,
    /// Hash BLAKE3 hex (bila ada).
    pub blake3_hash: Option<String>,
    /// Hash SHA-256 hex (bila ada) — checksum verifikasi upload.
    pub sha256_hash: Option<String>,
    /// Terenkripsi (TDE1)?
    pub is_encrypted: bool,
    /// Asal sumber (`imported_channel`, dst).
    pub source_origin: Option<String>,
    /// Daftar part (urut) — hanya pada `get_file_detail`; kosong pada daftar.
    pub parts: Vec<PartInfo>,
}

/// Status transfer (kontrak §1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransferInfo {
    /// Id transfer.
    pub transfer_id: String,
    /// Jenis.
    pub kind: String,
    /// State.
    pub state: String,
    /// Terkirim byte.
    pub transferred_bytes: u64,
    /// Total byte.
    pub total_bytes: u64,
    /// File terkait.
    pub file_id: Option<String>,
    /// Error terakhir.
    pub last_error: Option<String>,
}

/// Status tugas unduh.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadTaskInfo {
    /// Id tugas.
    pub task_id: String,
    /// Sumber.
    pub source: String,
    /// URL/sumber.
    pub url: String,
    /// State.
    pub state: String,
    /// Total byte.
    pub total_bytes: i64,
    /// Checksum diharapkan.
    pub sha256: Option<String>,
}

/// Status sinkron per checkpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncStatus {
    /// Checkpoint key.
    pub key: String,
    /// Nilai tersimpan.
    pub value: String,
    /// Diperbarui (ms).
    pub updated_ms: i64,
}

/// Status enkripsi vault.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncryptionStatus {
    /// Vault terbuka?
    pub enabled: bool,
    /// Terkunci?
    pub locked: bool,
    /// Backup TDKB ada?
    pub backup_exists: bool,
    /// KDF.
    pub kdf: String,
}

/// Rincian penyimpanan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageBreakdown {
    /// Ukuran DB (byte).
    pub db_bytes: u64,
    /// Total cache.
    pub cache_bytes: u64,
    /// Cache terpin.
    pub pinned_bytes: u64,
}

/// URL stream loopback.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamUrl {
    /// URL (token di path — TIDAK pernah masuk log).
    pub url: String,
    /// Kedaluwarsa (ms epoch).
    pub expires_at: i64,
    ///4 karakter terakhir token (untuk display aman).
    pub token_suffix4: String,
}

/// Satu baris log tersensor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogLine {
    /// Waktu ms.
    pub at_ms: i64,
    /// Level.
    pub level: String,
    /// Pesan (sudah disensor).
    pub message: String,
}

/// Aturan backup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupRule {
    /// Id aturan.
    pub id: String,
    /// Nama.
    pub name: String,
    /// Sumber.
    pub source_path: String,
    /// Jadwal.
    pub schedule: Option<String>,
    /// Aktif?
    pub is_enabled: bool,
}

/// Pengaturan engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineSettings {
    /// Preset rate bot.
    pub rate_preset: String,
    /// Kuota cache byte.
    pub cache_quota_bytes: u64,
    /// Auto sync?
    pub auto_sync: bool,
    /// Locale.
    pub locale: String,
    /// Level log.
    pub log_level: String,
}
