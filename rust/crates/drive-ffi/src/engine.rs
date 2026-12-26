//! `EngineHandle` — objek engine UniFFI (kontrak `uniffi-contract.md` §3):
//! pembungkus `DriveEngine` + runtime internal + registry listener + pump
//! event. Setiap method dibungkus `catch_unwind` (§5): panic berubah menjadi
//! `DriveFfiException::Panic`, tidak pernah menyebar ke proses Kotlin.

use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use futures::FutureExt;

use drive_core::{DriveEngine, DriveError};

use crate::error::DriveFfiException;
use crate::events::{FfiEngineEvent, ProgressThrottle};
use crate::listener::{EngineEventListener, ListenerRegistry};
use crate::records::{
    FfiAccountInfo, FfiAdminQuota, FfiBackupRule, FfiBotHealth, FfiBotInfo, FfiChannelInfo,
    FfiChannelSyncReport, FfiDownloadTaskInfo,
};
use crate::records::{FfiDriveConfig, FfiEncryptionStatus, FfiEngineSettings, FfiFileInfo};
use crate::records::{FfiFolderEntry, FfiLogLine, FfiSelfCheckReport, FfiStorageBreakdown};
use crate::records::{
    FfiQrLoginHandle, FfiQrPollResult, FfiScanReport, FfiStreamUrl, FfiSyncStatus, FfiTransferInfo,
    key32,
};

/// Peta error engine → exception FFI (sekali, dipakai seluruh wrapper).
fn ffi<T>(r: Result<T, DriveError>) -> Result<T, DriveFfiException> {
    r.map_err(DriveFfiException::from)
}

/// Tangkap panic di batas FFI → `DriveFfiException::Panic` (kontrak §5).
pub(crate) fn ffi_guard<T>(
    f: impl FnOnce() -> Result<T, DriveFfiException>,
) -> Result<T, DriveFfiException> {
    match std::panic::catch_unwind(AssertUnwindSafe(f)) {
        Ok(result) => result,
        Err(payload) => Err(DriveFfiException::Panic {
            detail: panic_message(payload),
        }),
    }
}

fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "panic tanpa pesan".to_string()
    }
}

/// Objek engine untuk Kotlin: `Send + Sync`, aman dipanggil dari thread mana
/// pun (kontrak §3).
#[derive(uniffi::Object)]
pub struct EngineHandle {
    engine: Arc<DriveEngine>,
    /// Runtime internal: pump event + menjalankan future async core.
    runtime: tokio::runtime::Runtime,
    registry: Arc<ListenerRegistry>,
    pump: Mutex<Option<tokio::task::JoinHandle<()>>>,
    /// EngineShutdown hanya dikirim sekali ke listener (idempoten §2).
    shutdown_notified: AtomicBool,
}

impl EngineHandle {
    fn spawn_pump(
        runtime: &tokio::runtime::Runtime,
        engine: Arc<DriveEngine>,
        registry: Arc<ListenerRegistry>,
    ) -> tokio::task::JoinHandle<()> {
        runtime.spawn(async move {
            let mut rx = engine.subscribe_events();
            let mut throttle = ProgressThrottle::default();
            // Kanal ditutup setelah `shutdown()` — pump selesai.
            while let Ok(ev) = rx.recv().await {
                let ffi_ev = FfiEngineEvent::from(ev);
                if throttle.allow(&ffi_ev, std::time::Instant::now()) {
                    registry.dispatch(&ffi_ev);
                }
            }
        })
    }
}

#[uniffi::export]
impl EngineHandle {
    /// Membangun engine (kontrak §3): validasi config, buat direktori, buka
    /// DB, siapkan bus event + pump. `DriveFfiException` bila gagal.
    #[uniffi::constructor]
    pub fn initialize(config: FfiDriveConfig) -> Result<Arc<EngineHandle>, DriveFfiException> {
        ffi_guard(|| {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .thread_name("drive-ffi")
                .enable_all()
                .build()
                .map_err(|e| DriveFfiException::Drive {
                    code: crate::error::FfiErrorCode::Internal,
                    detail: format!("runtime: {e}"),
                    retry_after_secs: None,
                })?;
            let fut = DriveEngine::initialize(config.into_core());
            let engine = runtime.block_on(fut).map_err(DriveFfiException::from)?;
            let registry = Arc::new(ListenerRegistry::default());
            let pump = Self::spawn_pump(&runtime, engine.clone(), registry.clone());
            Ok(Arc::new(Self {
                engine,
                runtime,
                registry,
                pump: Mutex::new(Some(pump)),
                shutdown_notified: AtomicBool::new(false),
            }))
        })
    }

    /// Idempotent: hentikan pump, `EngineShutdown` ke listener (sekali),
    /// tutup engine, lepas SEMUA listener (kontrak §3/§6.4).
    pub fn shutdown(&self) {
        //1. Hentikan pump lebih dulu agar EngineShutdown tidak dobel.
        if let Some(pump) = self.pump.lock().unwrap_or_else(|p| p.into_inner()).take() {
            pump.abort();
        }
        //2. Tutup engine (idempoten — memancarkan ke kanal tanpa pendengar).
        self.runtime.block_on(self.engine.shutdown());
        //3. EngineShutdown ke listener SEBELUM registry dilepas (sekali saja).
        if !self.shutdown_notified.swap(true, Ordering::SeqCst) {
            self.registry.dispatch(&FfiEngineEvent::EngineShutdown);
        }
        //4. Lepas seluruh listener (refcount → nol, kontrak §6.4/§6.5).
        self.registry.clear();
    }

    /// Smoke test offline (kontrak §13).
    pub fn self_check(&self) -> Result<FfiSelfCheckReport, DriveFfiException> {
        ffi_guard(|| {
            let fut = self.engine.self_check();
            let report = self
                .runtime
                .block_on(fut)
                .map_err(DriveFfiException::from)?;
            Ok(report.into())
        })
    }

    /// Mode B keystore (kontrak §8): pasok kunci master32-byte dari pemanggil.
    pub fn supply_master_key(&self, key: Vec<u8>) -> Result<(), DriveFfiException> {
        ffi_guard(|| {
            let key = key32(key)?;
            ffi(self.engine.supply_master_key(key))
        })
    }

    /// Berlangganan bus event (kontrak §6.1) — mengembalikan `subscription_id`.
    pub fn subscribe_events(&self, listener: Arc<dyn EngineEventListener>) -> u64 {
        self.registry.subscribe(listener)
    }

    /// Lepas satu listener (kontrak §6.2).
    pub fn unsubscribe_events(&self, subscription_id: u64) {
        self.registry.unsubscribe(subscription_id);
    }

    /// Diagnostik lifecycle: listener terdaftar (§6.5).
    pub fn registered_listeners(&self) -> u64 {
        self.registry.len() as u64
    }

    /// Diagnostik lifecycle: listener yang refcount-nya masih hidup (§6.5).
    pub fn alive_listeners(&self) -> u64 {
        self.registry.alive() as u64
    }

    // ---------- Settings (kontrak §12) ----------

    pub fn get_settings(&self) -> Result<FfiEngineSettings, DriveFfiException> {
        ffi_guard(|| ffi(self.engine.get_settings()).map(|s| s.into()))
    }

    pub fn set_setting(&self, key: String, value: String) -> Result<(), DriveFfiException> {
        ffi_guard(|| ffi(self.engine.set_setting(&key, &value)))
    }

    // ---------- Akun (kontrak §2) ----------

    pub fn list_accounts(&self) -> Result<Vec<FfiAccountInfo>, DriveFfiException> {
        ffi_guard(|| {
            let v = ffi(self.engine.list_accounts())?;
            Ok(v.into_iter().map(Into::into).collect())
        })
    }

    pub fn switch_account(&self, account_id: String) -> Result<FfiAccountInfo, DriveFfiException> {
        ffi_guard(|| ffi(self.engine.switch_account(account_id)).map(|a| a.into()))
    }

    pub fn set_api_credentials(
        &self,
        api_id: i32,
        api_hash: String,
    ) -> Result<(), DriveFfiException> {
        ffi_guard(|| ffi(self.engine.set_api_credentials(api_id, api_hash)))
    }

    // ---------- Vault (kontrak §9) ----------

    pub fn get_encryption_status(&self) -> Result<FfiEncryptionStatus, DriveFfiException> {
        ffi_guard(|| ffi(self.engine.get_encryption_status()).map(|s| s.into()))
    }

    pub fn unlock_vault(&self, passphrase: String) -> Result<(), DriveFfiException> {
        ffi_guard(|| ffi(self.engine.unlock_vault(&passphrase)))
    }

    pub fn lock_vault(&self) -> Result<(), DriveFfiException> {
        ffi_guard(|| ffi(self.engine.lock_vault()))
    }

    // ---------- Folder & file (kontrak §5) ----------

    pub fn list_folders(&self) -> Result<Vec<FfiFolderEntry>, DriveFfiException> {
        ffi_guard(|| {
            let v = ffi(self.engine.list_folders())?;
            Ok(v.into_iter().map(Into::into).collect())
        })
    }

    pub fn create_folder(
        &self,
        parent_id: Option<String>,
        name: String,
    ) -> Result<String, DriveFfiException> {
        ffi_guard(|| ffi(self.engine.create_folder(parent_id, name)))
    }

    pub fn delete_folder(&self, folder_id: String) -> Result<(), DriveFfiException> {
        ffi_guard(|| ffi(self.engine.delete_folder(folder_id)))
    }

    pub fn list_files(
        &self,
        folder_id: Option<String>,
    ) -> Result<Vec<FfiFileInfo>, DriveFfiException> {
        ffi_guard(|| {
            let v = ffi(self.engine.list_files(folder_id))?;
            Ok(v.into_iter().map(Into::into).collect())
        })
    }

    pub fn import_local_file(
        &self,
        folder_id: Option<String>,
        name: String,
        size_bytes: i64,
    ) -> Result<String, DriveFfiException> {
        ffi_guard(|| ffi(self.engine.import_local_file(folder_id, name, size_bytes)))
    }

    pub fn search_files(&self, query: String) -> Result<Vec<FfiFileInfo>, DriveFfiException> {
        ffi_guard(|| {
            let v = ffi(self.engine.search_files(query))?;
            Ok(v.into_iter().map(Into::into).collect())
        })
    }

    /// Detail file lengkap + daftar part (kontrak §5 — issue #12).
    pub fn get_file_detail(&self, file_id: String) -> Result<FfiFileInfo, DriveFfiException> {
        ffi(self.engine.get_file_detail(file_id)).map(FfiFileInfo::from)
    }

    /// Pindahkan file ke folder lain (kontrak §5 — issue #12).
    pub fn move_file(
        &self,
        file_id: String,
        new_parent: Option<String>,
    ) -> Result<FfiFileInfo, DriveFfiException> {
        ffi(self.engine.move_file(file_id, new_parent)).map(FfiFileInfo::from)
    }

    /// Pindahkan folder — deteksi siklus, seluruh isi ikut (issue #12).
    pub fn move_folder(
        &self,
        folder_id: String,
        new_parent: Option<String>,
    ) -> Result<FfiFolderEntry, DriveFfiException> {
        ffi(self.engine.move_folder(folder_id, new_parent)).map(FfiFolderEntry::from)
    }

    // ---------- Bot pool (kontrak §4) ----------

    pub fn list_bots(&self) -> Result<Vec<FfiBotInfo>, DriveFfiException> {
        ffi_guard(|| {
            let v = ffi(self.engine.list_bots())?;
            Ok(v.into_iter().map(Into::into).collect())
        })
    }

    pub fn get_channel_admin_quota(
        &self,
        channel_id: String,
    ) -> Result<FfiAdminQuota, DriveFfiException> {
        ffi_guard(|| ffi(self.engine.get_channel_admin_quota(channel_id)).map(Into::into))
    }

    pub fn bot_add(&self, bot_id: String, rate_preset: String) -> Result<(), DriveFfiException> {
        ffi_guard(|| ffi(self.engine.bot_add(bot_id, rate_preset)))
    }

    pub fn bot_remove(&self, bot_id: String) -> Result<(), DriveFfiException> {
        ffi_guard(|| ffi(self.engine.bot_remove(bot_id)))
    }

    pub fn update_bot_rate_limit(
        &self,
        bot_id: String,
        interval_ms: u64,
        burst: u32,
    ) -> Result<(), DriveFfiException> {
        ffi_guard(|| {
            ffi(self
                .engine
                .update_bot_rate_limit(bot_id, interval_ms, burst))
        })
    }

    // ---------- Channel (kontrak §3) ----------

    pub fn list_channels(&self) -> Result<Vec<FfiChannelInfo>, DriveFfiException> {
        ffi_guard(|| {
            let v = ffi(self.engine.list_channels())?;
            Ok(v.into_iter().map(Into::into).collect())
        })
    }

    pub fn create_storage_channel(
        &self,
        title: String,
        about: String,
    ) -> Result<FfiChannelInfo, DriveFfiException> {
        ffi_guard(|| ffi(self.engine.create_storage_channel(title, about)).map(Into::into))
    }

    pub fn set_primary_channel(&self, channel_id: String) -> Result<(), DriveFfiException> {
        ffi_guard(|| ffi(self.engine.set_primary_channel(channel_id)))
    }

    pub fn update_channel_rollover(
        &self,
        channel_id: String,
        enabled: bool,
        threshold_pct: u32,
    ) -> Result<(), DriveFfiException> {
        ffi_guard(|| {
            ffi(self
                .engine
                .update_channel_rollover(channel_id, enabled, threshold_pct))
        })
    }

    // ---------- Transfer & unduh: snapshot (kontrak §6/§7) ----------

    pub fn list_transfers(&self) -> Result<Vec<FfiTransferInfo>, DriveFfiException> {
        ffi_guard(|| {
            let v = ffi(self.engine.list_transfers())?;
            Ok(v.into_iter().map(Into::into).collect())
        })
    }

    pub fn list_download_tasks(&self) -> Result<Vec<FfiDownloadTaskInfo>, DriveFfiException> {
        ffi_guard(|| {
            let v = ffi(self.engine.list_download_tasks())?;
            Ok(v.into_iter().map(Into::into).collect())
        })
    }

    // ---------- Sync (kontrak §3) ----------

    pub fn get_sync_status(&self, key: String) -> Result<FfiSyncStatus, DriveFfiException> {
        ffi_guard(|| ffi(self.engine.get_sync_status(key)).map(|s| s.into()))
    }

    // ---------- Backup rules (kontrak §10) ----------

    pub fn list_backup_rules(&self) -> Result<Vec<FfiBackupRule>, DriveFfiException> {
        ffi_guard(|| {
            let v = ffi(self.engine.list_backup_rules())?;
            Ok(v.into_iter().map(Into::into).collect())
        })
    }

    // ---------- Preview & stream (kontrak §8) ----------

    pub fn preview_document(
        &self,
        kind: String,
        bytes: Vec<u8>,
    ) -> Result<String, DriveFfiException> {
        ffi_guard(|| ffi(self.engine.preview_document(&kind, bytes)))
    }

    pub fn open_stream_url(&self, object_id: String) -> Result<FfiStreamUrl, DriveFfiException> {
        ffi_guard(|| ffi(self.engine.open_stream_url(object_id)).map(|s| s.into()))
    }

    // ---------- Cache & storage (kontrak §11) ----------

    pub fn get_storage_breakdown(&self) -> Result<FfiStorageBreakdown, DriveFfiException> {
        ffi_guard(|| ffi(self.engine.get_storage_breakdown()).map(|s| s.into()))
    }

    pub fn clear_cache_category(&self, category: String) -> Result<u64, DriveFfiException> {
        ffi_guard(|| ffi(self.engine.clear_cache_category(&category)))
    }

    pub fn evict_cache_to_quota(&self, quota_bytes: u64) -> Result<Vec<String>, DriveFfiException> {
        ffi_guard(|| ffi(self.engine.evict_cache_to_quota(quota_bytes)))
    }

    // ---------- Log (kontrak §19) ----------

    pub fn get_redacted_logs(&self) -> Result<Vec<FfiLogLine>, DriveFfiException> {
        ffi_guard(|| {
            let v = ffi(self.engine.get_redacted_logs())?;
            Ok(v.into_iter().map(Into::into).collect())
        })
    }

    // ---------- Config backup (kontrak §12) ----------

    pub fn export_config_encrypted(
        &self,
        json: String,
        passphrase: String,
    ) -> Result<Vec<u8>, DriveFfiException> {
        ffi_guard(|| ffi(self.engine.export_config_encrypted(&json, &passphrase)))
    }

    pub fn import_config_encrypted(
        &self,
        data: Vec<u8>,
        passphrase: String,
    ) -> Result<String, DriveFfiException> {
        ffi_guard(|| ffi(self.engine.import_config_encrypted(&data, &passphrase)))
    }

    // ---------- Auth async (kontrak §2) — suspend function Kotlin ----------

    pub async fn start_phone_login(&self, phone: String) -> Result<(), DriveFfiException> {
        let fut = async { ffi(self.engine.start_phone_login(phone).await) };
        match AssertUnwindSafe(fut).catch_unwind().await {
            Ok(result) => result,
            Err(payload) => Err(DriveFfiException::Panic {
                detail: panic_message(payload),
            }),
        }
    }

    pub async fn submit_login_code(&self, code: String) -> Result<(), DriveFfiException> {
        let fut = async { ffi(self.engine.submit_login_code(code).await) };
        match AssertUnwindSafe(fut).catch_unwind().await {
            Ok(result) => result,
            Err(payload) => Err(DriveFfiException::Panic {
                detail: panic_message(payload),
            }),
        }
    }

    pub async fn submit_2fa_password(&self, password: String) -> Result<(), DriveFfiException> {
        let fut = async { ffi(self.engine.submit_2fa_password(password).await) };
        match AssertUnwindSafe(fut).catch_unwind().await {
            Ok(result) => result,
            Err(payload) => Err(DriveFfiException::Panic {
                detail: panic_message(payload),
            }),
        }
    }

    pub async fn start_qr_login(&self) -> Result<FfiQrLoginHandle, DriveFfiException> {
        let fut = async { ffi(self.engine.start_qr_login().await).map(FfiQrLoginHandle::from) };
        match AssertUnwindSafe(fut).catch_unwind().await {
            Ok(result) => result,
            Err(payload) => Err(DriveFfiException::Panic {
                detail: panic_message(payload),
            }),
        }
    }

    pub async fn poll_qr_login(
        &self,
        handle_id: String,
    ) -> Result<FfiQrPollResult, DriveFfiException> {
        let fut =
            async { ffi(self.engine.poll_qr_login(handle_id).await).map(FfiQrPollResult::from) };
        match AssertUnwindSafe(fut).catch_unwind().await {
            Ok(result) => result,
            Err(payload) => Err(DriveFfiException::Panic {
                detail: panic_message(payload),
            }),
        }
    }

    pub async fn create_channel_on_telegram(
        &self,
        title: String,
        about: String,
    ) -> Result<FfiChannelInfo, DriveFfiException> {
        let fut = async {
            ffi(self.engine.create_channel_on_telegram(title, about).await)
                .map(FfiChannelInfo::from)
        };
        match AssertUnwindSafe(fut).catch_unwind().await {
            Ok(result) => result,
            Err(payload) => Err(DriveFfiException::Panic {
                detail: panic_message(payload),
            }),
        }
    }

    pub async fn set_active_channel(
        &self,
        channel_id: String,
    ) -> Result<FfiChannelInfo, DriveFfiException> {
        let fut = async {
            ffi(self.engine.set_active_channel(channel_id).await).map(FfiChannelInfo::from)
        };
        match AssertUnwindSafe(fut).catch_unwind().await {
            Ok(result) => result,
            Err(payload) => Err(DriveFfiException::Panic {
                detail: panic_message(payload),
            }),
        }
    }

    pub async fn send_channel_text(&self, text: String) -> Result<i64, DriveFfiException> {
        let fut = async { ffi(self.engine.send_channel_text(text).await) };
        match AssertUnwindSafe(fut).catch_unwind().await {
            Ok(result) => result,
            Err(payload) => Err(DriveFfiException::Panic {
                detail: panic_message(payload),
            }),
        }
    }

    pub async fn sync_channel_now(&self) -> Result<FfiChannelSyncReport, DriveFfiException> {
        let fut =
            async { ffi(self.engine.sync_channel_now().await).map(FfiChannelSyncReport::from) };
        match AssertUnwindSafe(fut).catch_unwind().await {
            Ok(result) => result,
            Err(payload) => Err(DriveFfiException::Panic {
                detail: panic_message(payload),
            }),
        }
    }

    pub async fn scan_and_import_channel(
        &self,
        channel_id: String,
        dry_run: bool,
    ) -> Result<FfiScanReport, DriveFfiException> {
        let fut = async {
            ffi(self
                .engine
                .scan_and_import_channel(channel_id, dry_run)
                .await)
            .map(FfiScanReport::from)
        };
        match AssertUnwindSafe(fut).catch_unwind().await {
            Ok(result) => result,
            Err(payload) => Err(DriveFfiException::Panic {
                detail: panic_message(payload),
            }),
        }
    }

    pub async fn add_bot_to_channel(
        &self,
        channel_id: String,
        bot_token: String,
    ) -> Result<FfiBotInfo, DriveFfiException> {
        let fut = async {
            ffi(self.engine.add_bot_to_channel(channel_id, bot_token).await).map(FfiBotInfo::from)
        };
        match AssertUnwindSafe(fut).catch_unwind().await {
            Ok(result) => result,
            Err(payload) => Err(DriveFfiException::Panic {
                detail: panic_message(payload),
            }),
        }
    }

    pub async fn remove_bot_from_channel(
        &self,
        channel_id: String,
        bot_id: i64,
    ) -> Result<(), DriveFfiException> {
        let fut = async {
            ffi(self
                .engine
                .remove_bot_from_channel(channel_id, bot_id)
                .await)
        };
        match AssertUnwindSafe(fut).catch_unwind().await {
            Ok(result) => result,
            Err(payload) => Err(DriveFfiException::Panic {
                detail: panic_message(payload),
            }),
        }
    }

    pub async fn check_bots_health(
        &self,
        channel_id: Option<String>,
    ) -> Result<Vec<FfiBotHealth>, DriveFfiException> {
        let fut = async {
            ffi(self.engine.check_bots_health(channel_id).await)
                .map(|v| v.into_iter().map(FfiBotHealth::from).collect())
        };
        match AssertUnwindSafe(fut).catch_unwind().await {
            Ok(result) => result,
            Err(payload) => Err(DriveFfiException::Panic {
                detail: panic_message(payload),
            }),
        }
    }

    pub async fn resend_login_code(&self) -> Result<(), DriveFfiException> {
        let fut = async { ffi(self.engine.resend_login_code().await) };
        match AssertUnwindSafe(fut).catch_unwind().await {
            Ok(result) => result,
            Err(payload) => Err(DriveFfiException::Panic {
                detail: panic_message(payload),
            }),
        }
    }

    pub async fn cancel_auth(&self) -> Result<(), DriveFfiException> {
        let fut = async { ffi(self.engine.cancel_auth().await) };
        match AssertUnwindSafe(fut).catch_unwind().await {
            Ok(result) => result,
            Err(payload) => Err(DriveFfiException::Panic {
                detail: panic_message(payload),
            }),
        }
    }

    pub async fn logout_account(&self, confirm: bool) -> Result<(), DriveFfiException> {
        let fut = async { ffi(self.engine.logout_account(confirm).await) };
        match AssertUnwindSafe(fut).catch_unwind().await {
            Ok(result) => result,
            Err(payload) => Err(DriveFfiException::Panic {
                detail: panic_message(payload),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_menangkap_panic() {
        let r: Result<(), DriveFfiException> = ffi_guard(|| panic!("sengaja"));
        match r {
            Err(DriveFfiException::Panic { detail }) => {
                assert!(detail.contains("sengaja"));
            }
            other => panic!("ekspektasi Panic, dapat {other:?}"),
        }
    }

    #[test]
    fn guard_meneruskan_error_typed() {
        let r: Result<(), DriveFfiException> = ffi_guard(|| {
            Err(DriveFfiException::Drive {
                code: crate::error::FfiErrorCode::InvalidArgument,
                detail: "uji".into(),
                retry_after_secs: None,
            })
        });
        assert!(matches!(r, Err(DriveFfiException::Drive { .. })));
    }
}
