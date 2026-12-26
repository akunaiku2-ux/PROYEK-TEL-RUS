//! Lifecycle engine: `initialize`, `shutdown`, `subscribe_events`, `self_check`.
//! Sumber kebenaran: `docs/contracts/core-api-spec.md` §0 dan §13.

use std::fmt;
use std::path::Path;

use std::sync::atomic::{AtomicBool, Ordering};

use std::sync::{Arc, Mutex};

use tokio::sync::broadcast;

use crate::config::{DriveConfig, MasterKeyProvider};
use crate::error::DriveError;
use crate::events::{AuthState, EngineEvent};
use crate::logger::RedactedRingLogger;

/// Kapasitas kanal event (kontrak §0).
/// Kapasitas bus event (bounded — §19.2).
pub const EVENT_CHANNEL_CAPACITY: usize = 256;

/// Komponen yang diperiksa `self_check` (kontrak §13).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentStatus {
    pub name: String,
    /// `ok` | `error` (status jujur, lihat §26.3 Master Prompt).
    pub status: String,
    pub detail: String,
}

/// Hasil smoke test `self_check` (kontrak §13).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelfCheckReport {
    pub ok: bool,
    pub engine_version: String,
    pub schema_version: u32,
    pub data_dir_writable: bool,
    pub cache_dir_writable: bool,
    pub db_open: bool,
    pub components: Vec<ComponentStatus>,
}

/// Konteks auth berjalan: status + konteks login saat ini (hash kode
/// telepon — bukan kredensial jangka panjang; hanya di memori).
pub(crate) struct AuthRuntime {
    pub state: AuthState,
    pub phone: Option<String>,
    pub phone_code_hash: Option<String>,
    /// Handle poll QR aktif (`None` bila bukan alur QR).
    pub qr_handle_id: Option<String>,
    /// Token QR aktif (rahasia sesaat — tidak pernah di-print).
    pub qr_token: Option<Vec<u8>>,
    /// Kedaluwarsa token QR (unix detik).
    pub qr_expires_at: Option<i64>,
}

/// Debug manual: nilai rahasia sesaat (hash kode, token QR) disensor.
impl fmt::Debug for AuthRuntime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthRuntime")
            .field("state", &self.state)
            .field("phone", &self.phone)
            .field(
                "phone_code_hash",
                &self.phone_code_hash.as_ref().map(|_| "[redacted]"),
            )
            .field("qr_handle_id", &self.qr_handle_id)
            .field("qr_token", &self.qr_token.as_ref().map(|_| "[redacted]"))
            .field("qr_expires_at", &self.qr_expires_at)
            .finish()
    }
}

impl Default for AuthRuntime {
    fn default() -> Self {
        Self {
            state: AuthState::LoggedOut,
            phone: None,
            phone_code_hash: None,
            qr_handle_id: None,
            qr_token: None,
            qr_expires_at: None,
        }
    }
}

/// Engine — di-share sebagai `Arc`; semua method mengambil `&self` (kontrak §0).
pub struct DriveEngine {
    pub(crate) config: DriveConfig,
    shutdown: AtomicBool,
    /// `None` setelah `shutdown()` (kanal ditutup dengan drop sender).
    pub(crate) events: Mutex<Option<broadcast::Sender<EngineEvent>>>,
    /// Database akun aktif (SQLCipher) — `None` bila belum supply master key.
    pub(crate) db: Mutex<Option<drive_db::Db>>,
    /// Keyring vault (TDKB/TDE1) akun aktif.
    pub(crate) keyring: Mutex<Option<drive_crypto::DriveKeyring>>,
    /// Pool bot in-memory (persistensi diwiring M4).
    pub(crate) botpool: Mutex<drive_botpool::BotPool>,
    /// Redacted ring logger (§17.4).
    pub(crate) logger: Mutex<RedactedRingLogger>,
    /// Akun aktif.
    pub(crate) account_id: Mutex<Option<String>>,
    /// Server stream loopback (lazy, §15).
    pub(crate) stream: Mutex<Option<drive_stream::StreamServer>>,
    /// Driver MTProto akun aktif (lazy: dibuat saat auth/restore pertama).
    pub(crate) transport: Mutex<Option<Arc<mtproto_client::DcDriver>>>,
    /// Konteks auth berjalan (M7).
    pub(crate) auth: Mutex<AuthRuntime>,
    /// Konteks channel Telegram aktif (M7c).
    pub(crate) messaging: Mutex<MsgRuntime>,
    /// Kunci seal token bot (turunan master key, M7e). `None` sebelum
    /// master key tersedia (External sebelum `supply_master_key`).
    pub(crate) token_seal_key: Mutex<Option<[u8; 32]>>,
}

/// Debug manual: slot transport tidak pernah dicetak (driver memegang
/// sesi jaringan; cukup nama komponennya di ringkasan).
/// Konteks channel Telegram aktif (M7c): channel lokal terpilih untuk
/// kirim teks & sinkronisasi manifest.
#[derive(Debug, Clone)]
pub(crate) struct MsgRuntime {
    /// Id channel lokal aktif (`None` = belum dipilih).
    pub channel_id: Option<String>,
    /// Perkiraan id pesan berikutnya (dijaga segar oleh respons server).
    pub next_msg_id: i64,
}

impl Default for MsgRuntime {
    fn default() -> Self {
        Self {
            channel_id: None,
            next_msg_id: 1,
        }
    }
}

impl fmt::Debug for DriveEngine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DriveEngine")
            .field("config", &self.config)
            .field("shutdown", &self.shutdown)
            .field("events", &self.events)
            .field("db", &self.db)
            .field("keyring", &self.keyring)
            .field("botpool", &self.botpool)
            .field("logger", &self.logger)
            .field("account_id", &self.account_id)
            .field("stream", &self.stream)
            .field("transport", &"<slot>")
            .field("auth", &self.auth)
            .field("messaging", &self.messaging)
            .field("token_seal_key", &"<slot>")
            .finish()
    }
}

impl DriveEngine {
    /// Membangun engine: validasi konfigurasi, buat direktori, siapkan bus event.
    pub async fn initialize(config: DriveConfig) -> Result<Arc<DriveEngine>, DriveError> {
        config.validate()?;
        create_dir(&config.data_dir, "create data_dir")?;
        create_dir(&config.cache_dir, "create cache_dir")?;
        let (events, _rx) = broadcast::channel(EVENT_CHANNEL_CAPACITY);
        // Kunci master: Internal → file `data_dir/master.key` (CSPRNG, 0600);
        // External → platform memasok lewat `supply_master_key` (DB belum dibuka).
        let mut db = None;
        let mut account_id = None;
        let mut token_seal_key: Option<[u8; 32]> = None;
        if config.master_key_provider == MasterKeyProvider::Internal {
            let key = load_or_create_master_key(&config.data_dir)?;
            token_seal_key = Some(derive_bot_token_key(&key));
            let id = "default".to_string();
            let opened = drive_db::Db::open_account(&config.data_dir, &id, &key).map_err(|e| {
                DriveError::Database {
                    message: e.to_string(),
                }
            })?;
            db = Some(opened);
            account_id = Some(id);
        }
        let engine = Arc::new(DriveEngine {
            config,
            shutdown: AtomicBool::new(false),
            events: Mutex::new(Some(events)),
            db: Mutex::new(db),
            keyring: Mutex::new(None),
            botpool: Mutex::new(drive_botpool::BotPool::new()),
            logger: Mutex::new(RedactedRingLogger::default()),
            account_id: Mutex::new(account_id),
            stream: Mutex::new(None),
            transport: Mutex::new(None),
            auth: Mutex::new(AuthRuntime::default()),
            messaging: Mutex::new(MsgRuntime::default()),
            token_seal_key: Mutex::new(token_seal_key),
        });
        engine.load_bots_into_pool();
        Ok(engine)
    }

    /// Pasok kunci master32-byte (mode `External`, kontrak §1) lalu buka DB
    /// akun `default`. Kunci TIDAK pernah disimpan ulang di sini.
    pub fn supply_master_key(&self, key: [u8; 32]) -> Result<(), DriveError> {
        self.ensure_running()?;
        let id = "default".to_string();
        let opened = drive_db::Db::open_account(&self.config.data_dir, &id, &key).map_err(|e| {
            DriveError::Database {
                message: e.to_string(),
            }
        })?;
        *self.db.lock().unwrap_or_else(|p| p.into_inner()) = Some(opened);
        *self.account_id.lock().unwrap_or_else(|p| p.into_inner()) = Some(id);
        *self
            .token_seal_key
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = Some(derive_bot_token_key(&key));
        self.load_bots_into_pool();
        Ok(())
    }

    /// Muat worker bot tersimpan (tabel `bot_workers`) ke pool in-memory.
    /// Idempoten: worker yang sudah ada dilewati. Kegagalan baca DB
    /// dibiarkan (pool tetap kosong) — `self_check` komponen database
    /// tetap sumber kebenaran status DB. Cooldown absolut tidak
    /// direstorasi (tidak ada API pool untuk itu); status + rate-limit
    /// yang dipulihkan.
    pub(crate) fn load_bots_into_pool(&self) {
        let rows = {
            let mut guard = self.db.lock().unwrap_or_else(|p| p.into_inner());
            match guard.as_mut() {
                Some(db) => match db.list_bot_workers() {
                    Ok(rows) => rows,
                    Err(_) => return,
                },
                None => return,
            }
        };
        if rows.is_empty() {
            return;
        }
        let seal_key = *self
            .token_seal_key
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let mut pool = self.botpool.lock().unwrap_or_else(|p| p.into_inner());
        for row in rows {
            if pool.worker(&row.id).is_some() {
                continue;
            }
            let preset = match row.rate_interval_ms {
                200 => drive_botpool::RatePreset::Gentle,
                40 => drive_botpool::RatePreset::Fast,
                _ => drive_botpool::RatePreset::Balanced,
            };
            if pool.add_worker(&row.id, preset, now_ms).is_err() {
                continue;
            }
            let _ = pool.update_rate_limit(
                &row.id,
                row.rate_interval_ms.max(1) as u64,
                row.rate_burst.max(1) as u32,
            );
            if let Some(state) = worker_state_from_str(&row.status) {
                let _ = pool.set_state(&row.id, state, now_ms);
            }
            let token = seal_key.and_then(|k| unseal_bot_token(&k, &row.token_sealed));
            pool.set_worker_identity(&row.id, row.username.clone(), token);
        }
    }

    /// Berlangganan bus event (kontrak §13): tidak pernah error; setelah `shutdown`
    /// mengembalikan receiver yang sudah tertutup.
    pub fn subscribe_events(&self) -> broadcast::Receiver<EngineEvent> {
        let guard = self.events.lock().unwrap_or_else(|p| p.into_inner());
        match guard.as_ref() {
            Some(sender) => sender.subscribe(),
            None => {
                let (tx, rx) = broadcast::channel(1);
                drop(tx);
                rx
            }
        }
    }

    /// Mematikan engine: idempotent; memancarkan `EngineShutdown` lalu menutup kanal.
    pub async fn shutdown(&self) {
        if self.shutdown.swap(true, Ordering::SeqCst) {
            return;
        }
        // Lepas driver agar aktor TCP berhenti (kanal perintah tertutup).
        *self.transport.lock().unwrap_or_else(|p| p.into_inner()) = None;
        let sender = self.events.lock().unwrap_or_else(|p| p.into_inner()).take();
        if let Some(tx) = sender {
            let _ = tx.send(EngineEvent::EngineShutdown);
        }
    }

    /// Smoke test offline (kontrak §13) — tanpa sentuhan jaringan.
    pub async fn self_check(&self) -> Result<SelfCheckReport, DriveError> {
        self.ensure_running()?;
        let data_dir_writable = dir_writable(&self.config.data_dir);
        let cache_dir_writable = dir_writable(&self.config.cache_dir);
        let mtproto_ready = self
            .with_db(|db| {
                db.get_setting("api_id").map_err(|e| DriveError::Database {
                    message: e.to_string(),
                })
            })
            .ok()
            .flatten()
            .is_some();
        let components = vec![
            ComponentStatus {
                name: "data_dir".to_string(),
                status: status_str(data_dir_writable),
                detail: self.config.data_dir.display().to_string(),
            },
            ComponentStatus {
                name: "cache_dir".to_string(),
                status: status_str(cache_dir_writable),
                detail: self.config.cache_dir.display().to_string(),
            },
            ComponentStatus {
                name: "database".to_string(),
                status: if self.db_open() { "ok" } else { "error" }.to_string(),
                detail: if self.db_open() {
                    format!("SQLCipher v{}", drive_db::SCHEMA_VERSION)
                } else {
                    "belum dibuka (supply_master_key untuk mode External)".to_string()
                },
            },
            ComponentStatus {
                name: "mtproto".to_string(),
                status: if mtproto_ready { "ok" } else { "error" }.to_string(),
                detail: if mtproto_ready {
                    "kredensial API terkonfigurasi; koneksi DC dibuat lazy saat auth pertama (M7)"
                        .to_string()
                } else {
                    "api credentials belum diatur — panggil set_api_credentials".to_string()
                },
            },
            ComponentStatus {
                name: "logger".to_string(),
                status: "ok".to_string(),
                detail: "redacted ring aktif (§17.4)".to_string(),
            },
        ];
        let db_open = self.db_open();
        let ok = data_dir_writable && cache_dir_writable && db_open;
        Ok(SelfCheckReport {
            ok,
            engine_version: env!("CARGO_PKG_VERSION").to_string(),
            schema_version: drive_db::SCHEMA_VERSION,
            data_dir_writable,
            cache_dir_writable,
            db_open,
            components,
        })
    }

    /// Apakah DB akun aktif terbuka?
    pub(crate) fn db_open(&self) -> bool {
        self.db.lock().unwrap_or_else(|p| p.into_inner()).is_some()
    }

    /// Bantu: kunci DB aktif sebagai `&mut Db`.
    pub(crate) fn with_db<T>(
        &self,
        f: impl FnOnce(&mut drive_db::Db) -> Result<T, DriveError>,
    ) -> Result<T, DriveError> {
        self.ensure_running()?;
        let mut guard = self.db.lock().unwrap_or_else(|p| p.into_inner());
        let db = guard.as_mut().ok_or(DriveError::KeyUnavailable {
            alias: "database".to_string(),
        })?;
        f(db)
    }

    pub(crate) fn ensure_running(&self) -> Result<(), DriveError> {
        if self.shutdown.load(Ordering::SeqCst) {
            return Err(DriveError::Shutdown);
        }
        Ok(())
    }
}

/// Muat/buat kunci master32 byte di `data_dir/master.key` (mode Internal).
/// Balikan `WorkerState::as_str` — `None` untuk string tak dikenal
/// (baris lama/rusak dibiarkan `Pending`).
fn worker_state_from_str(s: &str) -> Option<drive_botpool::WorkerState> {
    use drive_botpool::WorkerState as W;
    Some(match s {
        "pending" => W::Pending,
        "registering" => W::Registering,
        "active" => W::Active,
        "cooldown" => W::Cooldown,
        "flood_wait" => W::FloodWait,
        "degraded" => W::Degraded,
        "revoked" => W::Revoked,
        "banned" => W::Banned,
        "not_admin" => W::NotAdmin,
        "demoted" => W::Demoted,
        "offline" => W::Offline,
        "disabled" => W::Disabled,
        "retired" => W::Retired,
        _ => return None,
    })
}

/// Turunkan kunci seal token bot dari master key (SHA-256 domain-separated).
pub(crate) fn derive_bot_token_key(master_key: &[u8; 32]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(b"telrus-bot-token-seal-v1");
    h.update(master_key.as_slice());
    h.finalize().into()
}

/// Seal token bot dengan AES-256-GCM (nonce acak 12 B di depan ciphertext).
pub(crate) fn seal_bot_token(key: &[u8; 32], token: &str) -> Result<Vec<u8>, DriveError> {
    use aes_gcm::aead::{Aead, KeyInit, Payload};
    use aes_gcm::{Aes256Gcm, Nonce};
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|e| DriveError::IntegrityCheckFailed {
        context: format!("kunci seal tak valid: {e}"),
    })?;
    let mut nonce = [0u8; 12];
    getrandom::fill(&mut nonce).map_err(|e| DriveError::Network {
        message: format!("sumber acak tak tersedia: {e}"),
    })?;
    let nonce = Nonce::try_from(nonce.as_slice()).map_err(|e| {
        DriveError::IntegrityCheckFailed {
            context: format!("nonce seal tak valid: {e}"),
        }
    })?;
    let ct = cipher
        .encrypt(
            nonce,
            Payload {
                msg: token.as_bytes(),
                aad: b"telrus-bot-token-v1",
            },
        )
        .map_err(|e| DriveError::IntegrityCheckFailed {
            context: format!("seal token gagal: {e}"),
        })?;
    let mut out = nonce.to_vec();
    out.extend_from_slice(&ct);
    Ok(out)
}

/// Buka seal token bot; `None` bila blob kosong/format/auth gagal.
pub(crate) fn unseal_bot_token(key: &[u8; 32], sealed: &[u8]) -> Option<String> {
    use aes_gcm::aead::{Aead, KeyInit, Payload};
    use aes_gcm::{Aes256Gcm, Nonce};
    if sealed.len() <= 12 {
        return None;
    }
    let cipher = Aes256Gcm::new_from_slice(key).ok()?;
    let nonce = Nonce::try_from(&sealed[..12]).ok()?;
    let pt = cipher
        .decrypt(
            nonce,
            Payload {
                msg: &sealed[12..],
                aad: b"telrus-bot-token-v1",
            },
        )
        .ok()?;
    String::from_utf8(pt).ok()
}

pub(crate) fn load_or_create_master_key(data_dir: &Path) -> Result<[u8; 32], DriveError> {
    let path = data_dir.join("master.key");
    if path.exists() {
        let bytes = std::fs::read(&path).map_err(|e| DriveError::Io {
            operation: "read master.key".to_string(),
            message: e.to_string(),
        })?;
        if bytes.len() != 32 {
            return Err(DriveError::IntegrityCheckFailed {
                context: "master.key bukan 32 byte".to_string(),
            });
        }
        let mut key = [0u8; 32];
        key.copy_from_slice(&bytes);
        return Ok(key);
    }
    let mut key = [0u8; 32];
    getrandom_fill(&mut key)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(&path, key).map_err(|e| DriveError::Io {
            operation: "tulis master.key".to_string(),
            message: e.to_string(),
        })?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).map_err(|e| {
            DriveError::Io {
                operation: "chmod master.key".to_string(),
                message: e.to_string(),
            }
        })?;
    }
    #[cfg(not(unix))]
    std::fs::write(&path, key).map_err(|e| DriveError::Io {
        operation: "tulis master.key".to_string(),
        message: e.to_string(),
    })?;
    Ok(key)
}

/// CSPRNG OS (`getrandom` — cross-platform, audit-only dependency).
fn getrandom_fill(buf: &mut [u8]) -> Result<(), DriveError> {
    getrandom::fill(buf).map_err(|e| DriveError::Io {
        operation: "entropy".to_string(),
        message: e.to_string(),
    })
}

fn create_dir(dir: &Path, operation: &str) -> Result<(), DriveError> {
    std::fs::create_dir_all(dir).map_err(|e| DriveError::Io {
        operation: operation.to_string(),
        message: e.to_string(),
    })
}

fn dir_writable(dir: &Path) -> bool {
    let probe = dir.join(".selfcheck-probe");
    match std::fs::File::create(&probe) {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

fn status_str(ok: bool) -> String {
    if ok {
        "ok".to_string()
    } else {
        "error".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::config::MasterKeyProvider;

    use tokio::sync::broadcast::error::TryRecvError;

    fn test_config(root: &Path) -> DriveConfig {
        DriveConfig {
            data_dir: root.join("data"),
            cache_dir: root.join("cache"),
            device_name: "CI Runner".to_string(),
            app_version: "0.1.0".to_string(),
            is_portable: true,
            master_key_provider: MasterKeyProvider::Internal,
        }
    }

    #[tokio::test]
    async fn initialize_creates_directories() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let engine = DriveEngine::initialize(test_config(tmp.path()))
            .await
            .expect("initialize");
        assert!(tmp.path().join("data").is_dir());
        assert!(tmp.path().join("cache").is_dir());
        let report = engine.self_check().await.expect("self_check");
        assert!(report.data_dir_writable);
        assert!(report.cache_dir_writable);
        assert_eq!(report.engine_version, env!("CARGO_PKG_VERSION"));
        engine.shutdown().await;
    }

    #[tokio::test]
    async fn initialize_rejects_invalid_config() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let mut cfg = test_config(tmp.path());
        cfg.device_name = String::new();
        let err = DriveEngine::initialize(cfg).await.expect_err("must reject");
        assert!(matches!(err, DriveError::InvalidArgument { .. }));
    }

    #[tokio::test]
    async fn shutdown_is_idempotent_and_closes_bus() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let engine = DriveEngine::initialize(test_config(tmp.path()))
            .await
            .expect("initialize");
        let mut rx = engine.subscribe_events();
        engine.shutdown().await;
        engine.shutdown().await;
        match rx.try_recv() {
            Ok(EngineEvent::EngineShutdown) => {}
            other => panic!("expected EngineShutdown, got {other:?}"),
        }
        assert_eq!(
            rx.try_recv().expect_err("channel must close"),
            TryRecvError::Closed
        );
        let err = engine.self_check().await.expect_err("after shutdown");
        assert_eq!(err, DriveError::Shutdown);
        let mut closed = engine.subscribe_events();
        assert_eq!(
            closed.try_recv().expect_err("closed receiver"),
            TryRecvError::Closed
        );
    }
}
