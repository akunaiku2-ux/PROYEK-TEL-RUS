//! Record FFI: mirror tipe data `drive-core` untuk UniFFI (kontrak §2
//! `core-api-spec.md`). `drive-core` TIDAK bergantung uniffi — konversi
//! dilakukan di lapisan ini (arsitektur konsumen windows/ & app-android/).

use std::path::PathBuf;

use drive_core::config::{DriveConfig, MasterKeyProvider};
use drive_core::dto::{
    AccountInfo, AdminQuota, BackupRule, BotHealth, BotInfo, ChannelInfo, ChannelSyncReport,
    DownloadTaskInfo,
    EncryptionStatus, EngineSettings, FileInfo, FolderEntry, LogLine, PartInfo, QrLoginHandle,
    QrPollResult, ScanReport, StorageBreakdown, StreamUrl, SyncStatus, TransferInfo,
};
use drive_core::engine::SelfCheckReport;

use crate::error::DriveFfiException;

/// Penyedia kunci master (mirror `MasterKeyProvider`, kontrak keystore §8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiMasterKeyProvider {
    Internal,
    External,
}

/// Konfigurasi engine (mirror `DriveConfig`; path sebagai String untuk FFI).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiDriveConfig {
    pub data_dir: String,
    pub cache_dir: String,
    pub device_name: String,
    pub app_version: String,
    pub is_portable: bool,
    pub master_key_provider: FfiMasterKeyProvider,
}

impl FfiDriveConfig {
    /// Menuju konfigurasi engine; validasi penuh tetap di `DriveEngine::initialize`.
    pub(crate) fn into_core(self) -> DriveConfig {
        DriveConfig {
            data_dir: PathBuf::from(self.data_dir),
            cache_dir: PathBuf::from(self.cache_dir),
            device_name: self.device_name,
            app_version: self.app_version,
            is_portable: self.is_portable,
            master_key_provider: match self.master_key_provider {
                FfiMasterKeyProvider::Internal => MasterKeyProvider::Internal,
                FfiMasterKeyProvider::External => MasterKeyProvider::External,
            },
        }
    }
}

/// Satu komponen pada laporan `self_check` (kontrak §13).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiComponentStatus {
    pub name: String,
    pub status: String,
    pub detail: String,
}

/// Hasil smoke test (mirror `SelfCheckReport`, kontrak §13).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiSelfCheckReport {
    pub ok: bool,
    pub engine_version: String,
    pub schema_version: u32,
    pub data_dir_writable: bool,
    pub cache_dir_writable: bool,
    pub db_open: bool,
    pub components: Vec<FfiComponentStatus>,
}

impl From<SelfCheckReport> for FfiSelfCheckReport {
    fn from(r: SelfCheckReport) -> Self {
        Self {
            ok: r.ok,
            engine_version: r.engine_version,
            schema_version: r.schema_version,
            data_dir_writable: r.data_dir_writable,
            cache_dir_writable: r.cache_dir_writable,
            db_open: r.db_open,
            components: r
                .components
                .into_iter()
                .map(|c| FfiComponentStatus {
                    name: c.name,
                    status: c.status,
                    detail: c.detail,
                })
                .collect(),
        }
    }
}

macro_rules! mirror_record {
    ($ffi:ident, $core:ty, $( $field:ident : $ty:ty ),+ $(,)?) => {
        #[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
        pub struct $ffi {
            $( pub $field: $ty ),+
        }

        impl From<$core> for $ffi {
            fn from(v: $core) -> Self {
                Self { $( $field: v.$field ),+ }
            }
        }
    };
}

mirror_record!(FfiAccountInfo, AccountInfo,
    account_id: String, phone_masked: String, user_id: i64, is_primary: bool, dc_id: i32);

mirror_record!(FfiBotInfo, BotInfo,
    bot_id: String, username: Option<String>, state: String, admin_count: u32, rate_preset: String,
    rate_interval_ms: u64, rate_burst: u32, cooldown_until_ms: u64);

mirror_record!(FfiAdminQuota, AdminQuota,
    used: u32, limit: u32, warnings: Vec<String>);

mirror_record!(FfiQrLoginHandle, QrLoginHandle,
    handle_id: String, url: String, expires_at: i64);

/// Hasil poll login QR (mirror `QrPollResult`, kontrak §2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiQrPollResult {
    Pending,
    Expired,
    Authorized,
}

impl From<QrPollResult> for FfiQrPollResult {
    fn from(v: QrPollResult) -> Self {
        match v {
            QrPollResult::Pending => Self::Pending,
            QrPollResult::Expired => Self::Expired,
            QrPollResult::Authorized => Self::Authorized,
        }
    }
}

mirror_record!(FfiChannelInfo, ChannelInfo,
    channel_id: String, title: String, is_primary: bool, capacity_bytes: u64, used_bytes: u64,
    part_limit: u32, rollover_enabled: bool, rollover_threshold_pct: u32,
    tg_channel_id: Option<i64>, tg_access_hash: Option<i64>);

mirror_record!(FfiChannelSyncReport, ChannelSyncReport,
    imported: u32, skipped: u32, messages_seen: u32);

mirror_record!(FfiBotHealth, BotHealth,
    bot_id: String, username: Option<String>, ok: bool, state: String, detail: String);

mirror_record!(FfiScanReport, ScanReport,
    channel_id: String, messages_scanned: u32, manifests_found: u32, imported: u32,
    skipped: u32);

mirror_record!(FfiFolderEntry, FolderEntry,
    id: String, parent_id: Option<String>, name: String, mtime_ms: i64);

/// Satu part file — mirror `drive_core::PartInfo` (kontrak §5 detail).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiPartInfo {
    /// Urutan part (0-based).
    pub part_index: i64,
    /// Channel penyimpan (rollover antar part).
    pub channel_id: Option<String>,
    /// Offset plain awal (byte).
    pub plain_offset: i64,
    /// Ukuran plain part (byte).
    pub plain_size_bytes: i64,
}

/// Mirror `FileInfo` — field `parts` dipetakan manual (tipe rekursif).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiFileInfo {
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
    /// Sampah?
    pub is_trashed: bool,
    /// Waktu ubah (ms).
    pub mtime_ms: i64,
    /// BLAKE3 hex.
    pub blake3_hash: Option<String>,
    /// SHA-256 hex (checksum verifikasi).
    pub sha256_hash: Option<String>,
    /// Terenkripsi (TDE1)?
    pub is_encrypted: bool,
    /// Asal sumber.
    pub source_origin: Option<String>,
    /// Daftar part (kosong pada daftar biasa).
    pub parts: Vec<FfiPartInfo>,
}

impl From<PartInfo> for FfiPartInfo {
    fn from(v: PartInfo) -> Self {
        Self {
            part_index: v.part_index,
            channel_id: v.channel_id,
            plain_offset: v.plain_offset,
            plain_size_bytes: v.plain_size_bytes,
        }
    }
}

impl From<FileInfo> for FfiFileInfo {
    fn from(v: FileInfo) -> Self {
        Self {
            id: v.id,
            folder_id: v.folder_id,
            name: v.name,
            size_bytes: v.size_bytes,
            part_count: v.part_count,
            is_trashed: v.is_trashed,
            mtime_ms: v.mtime_ms,
            blake3_hash: v.blake3_hash,
            sha256_hash: v.sha256_hash,
            is_encrypted: v.is_encrypted,
            source_origin: v.source_origin,
            parts: v.parts.into_iter().map(FfiPartInfo::from).collect(),
        }
    }
}

mirror_record!(FfiTransferInfo, TransferInfo,
    transfer_id: String, kind: String, state: String, transferred_bytes: u64, total_bytes: u64,
    file_id: Option<String>, last_error: Option<String>);

mirror_record!(FfiDownloadTaskInfo, DownloadTaskInfo,
    task_id: String, source: String, url: String, state: String, total_bytes: i64,
    sha256: Option<String>);

mirror_record!(FfiSyncStatus, SyncStatus,
    key: String, value: String, updated_ms: i64);

mirror_record!(FfiEncryptionStatus, EncryptionStatus,
    enabled: bool, locked: bool, backup_exists: bool, kdf: String);

mirror_record!(FfiStorageBreakdown, StorageBreakdown,
    db_bytes: u64, cache_bytes: u64, pinned_bytes: u64);

mirror_record!(FfiStreamUrl, StreamUrl,
    url: String, expires_at: i64, token_suffix4: String);

mirror_record!(FfiLogLine, LogLine,
    at_ms: i64, level: String, message: String);

mirror_record!(FfiBackupRule, BackupRule,
    id: String, name: String, source_path: String, schedule: Option<String>, is_enabled: bool);

mirror_record!(FfiEngineSettings, EngineSettings,
    rate_preset: String, cache_quota_bytes: u64, auto_sync: bool, locale: String,
    log_level: String);

/// Validasi kunci master32-byte (Mode B keystore, kontrak §8).
pub(crate) fn key32(bytes: Vec<u8>) -> Result<[u8; 32], DriveFfiException> {
    <[u8; 32]>::try_from(bytes.as_slice()).map_err(|_| DriveFfiException::Drive {
        code: crate::error::FfiErrorCode::InvalidArgument,
        detail: "master key harus32 byte".to_string(),
        retry_after_secs: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_inti_memetakan_path() {
        let ffi = FfiDriveConfig {
            data_dir: "/tmp/data".into(),
            cache_dir: "/tmp/cache".into(),
            device_name: "uji".into(),
            app_version: "0.1.0".into(),
            is_portable: false,
            master_key_provider: FfiMasterKeyProvider::External,
        };
        let core = ffi.into_core();
        assert_eq!(core.data_dir, PathBuf::from("/tmp/data"));
        assert_eq!(core.master_key_provider, MasterKeyProvider::External);
    }

    #[test]
    fn key32_menolak_panjang_salah() {
        assert!(key32(vec![0; 16]).is_err());
        assert!(key32(vec![0; 32]).is_ok());
    }

    #[test]
    fn mirror_dto_identik() {
        let core = AccountInfo {
            account_id: "a".into(),
            phone_masked: "+62***".into(),
            user_id: 7,
            is_primary: true,
            dc_id: 2,
        };
        let ffi = FfiAccountInfo::from(core.clone());
        assert_eq!(ffi.account_id, core.account_id);
        assert_eq!(ffi.user_id, core.user_id);
    }
}
