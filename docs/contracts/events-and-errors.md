# events-and-errors — Katalog Error & Event Engine (v0.2.0)

- **Kontrak aktif:** `core-contract-v0.2.0` · **Tanggal:** 2026-12-23 · **Pemilik:** AGENT-CORE
- **Konsumen:** `windows/` (Rust, `DriveError`/`EngineEvent` asli) dan `app-android/`
  (via `DriveFfiException`/`EngineEvent` di `uniffi-contract.md` §5, §7).
- Varian yang tercantum di sini adalah **kontrak**; penghapusan/penyebutan ulang = breaking.

## 1. `DriveError` (Rust, `thiserror`)

Prinsip (§6.3 Master Prompt): terkategori agar UI bisa memilih pesan i18n; **tanpa secret**,
tanpa payload sensitif; detail diagnostik hanya untuk log (dan lewat redaksi sebelum ke UI).

```rust
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DriveError {
    // ---------- 1. Input validation ----------
    #[error("invalid argument {field}: {reason}")]
    InvalidArgument { field: String, reason: String },
    #[error("invalid state: {reason}")]
    InvalidState { reason: String },

    // ---------- 2. Authentication ----------
    #[error("authentication required")]
    AuthRequired,
    #[error("login code expired")]
    AuthCodeExpired,
    #[error("login code invalid")]
    AuthCodeInvalid,
    #[error("2FA password required")]
    AuthPasswordRequired,
    #[error("2FA password invalid")]
    AuthPasswordInvalid,
    #[error("QR login expired")]
    AuthQrExpired,
    #[error("authorization flow cancelled")]
    AuthCancelled,
    #[error("session expired, please sign in again")]
    SessionExpired,

    // ---------- 3. Authorization ----------
    #[error("not authorized for this resource")]
    NotAuthorized,
    #[error("forbidden: {reason}")]
    Forbidden { reason: String },

    // ---------- 4. Network / transport ----------
    #[error("network error: {message}")]
    Network { message: String },
    #[error("operation timed out")]
    Timeout,
    #[error("connection closed")]
    ConnectionClosed,
    #[error("proxy failed: {reason}")]
    ProxyFailed { reason: String },
    #[error("data centre migration required to DC {dc_id}")]
    DcMigrate { dc_id: i32 },
    #[error("data centre {dc_id} unavailable")]
    DcUnavailable { dc_id: i32 },

    // ---------- 5. Telegram RPC ----------
    #[error("telegram rpc error {code}: {message}")]
    Rpc { code: i32, message: String },
    #[error("file stored on DC {dc_id} (FILE_MIGRATE)")]
    FileMigrate { dc_id: i32 },

    // ---------- 6. Flood wait / rate limit ----------
    #[error("flood wait {seconds}s")]
    FloodWait { seconds: i64 },
    #[error("flood wait on bot {bot_id}: {seconds}s")]
    FloodWaitBot { bot_id: i64, seconds: i64 },
    #[error("rate limited, retry after {retry_after_secs}s")]
    RateLimited { retry_after_secs: i64 },

    // ---------- 7. Storage / database ----------
    #[error("database error: {message}")]
    Database { message: String },
    #[error("database corrupted")]
    DatabaseCorrupted,
    #[error("migration failed from {from} to {to}")]
    MigrationFailed { from: u32, to: u32 },
    #[error("{kind} not found: {id}")]
    NotFound { kind: String, id: String },

    // ---------- 8. Cryptography / integrity ----------
    #[error("crypto error: {reason}")]
    Crypto { reason: String },
    #[error("integrity check failed: {context}")]
    IntegrityCheckFailed { context: String },
    #[error("key unavailable: {alias}")]
    KeyUnavailable { alias: String },
    #[error("unsupported format: {format}")]
    UnsupportedFormat { format: String },

    // ---------- 9. File system ----------
    #[error("i/o error during {operation}: {message}")]
    Io { operation: String, message: String },
    #[error("path blocked (traversal/outside root): {path}")]
    PathTraversalBlocked { path: String },
    #[error("disk full")]
    DiskFull,

    // ---------- 10. Cancellation ----------
    #[error("operation cancelled")]
    Cancelled,
    #[error("engine is shutting down")]
    Shutdown,

    // ---------- 11. Conflict / sync ----------
    #[error("conflict: {reason}")]
    Conflict { reason: String },

    // ---------- 12. Unsupported operation ----------
    #[error("not implemented yet: {feature}")]
    NotImplementedYet { feature: String },   // HANYA kontrak v0.1.x; dilarang di core-ready-v1.0.0
    #[error("unsupported feature: {feature}")]
    UnsupportedFeature { feature: String },

    // ---------- 13. Internal invariant ----------
    #[error("invariant violated: {message}")]
    InvariantViolation { message: String },
    #[error("internal panic caught: {message}")]
    Panic { message: String },
}
```

Aturan tambahan:

- Setiap variant membawa konteks minimum agar UI cukup (`field`, `seconds`, `dc_id`, `code`).
- `message`/`reason`/`detail` SUDAH melalui redaksi sebelum sampai ke UI (lihat §Redaksi).
- `FloodWait.seconds` ≥ 1; UI menampilkan hitung mundur dari `retry_after_secs` yang sama.
- `Panic` hanya dihasilkan di batas FFI/`catch_unwind`; di dalam Rust, panic tidak dipakai
  sebagai kontrol alur.

## 2. Kode i18n stabil (`FfiErrorCode`)

Untuk Kotlin: `DriveFfiException(code, detail, retry_after_secs)` (field `detail`,
bukan `message` — lihat `uniffi-contract.md` §5). Pemetaan 1:1:

| `FfiErrorCode` | Varias `DriveError` | Kunci i18n ID (usulan) |
| --- | --- | --- |
| `invalid_argument` | `InvalidArgument`, `InvalidState` | `error.invalid_argument` |
| `auth_required` | `AuthRequired`, `SessionExpired` | `error.auth_required` |
| `auth_code` | `AuthCodeExpired`, `AuthCodeInvalid` | `error.auth_code` |
| `auth_password` | `AuthPasswordRequired`, `AuthPasswordInvalid` | `error.auth_password` |
| `auth_qr` | `AuthQrExpired`, `AuthCancelled` | `error.auth_qr` |
| `not_authorized` | `NotAuthorized`, `Forbidden` | `error.not_authorized` |
| `network` | `Network`, `Timeout`, `ConnectionClosed` | `error.network` |
| `proxy` | `ProxyFailed` | `error.proxy` |
| `dc_migrate` | `DcMigrate`, `DcUnavailable`, `FileMigrate` | `error.dc_migrate` |
| `rpc` | `Rpc` | `error.rpc` |
| `flood_wait` | `FloodWait`, `FloodWaitBot`, `RateLimited` | `error.flood_wait` |
| `database` | `Database`, `DatabaseCorrupted`, `MigrationFailed` | `error.database` |
| `not_found` | `NotFound` | `error.not_found` |
| `integrity` | `IntegrityCheckFailed`, `UnsupportedFormat` | `error.integrity` |
| `key_unavailable` | `KeyUnavailable` | `error.key_unavailable` |
| `io` | `Io`, `DiskFull` | `error.io` |
| `path_blocked` | `PathTraversalBlocked` | `error.path_blocked` |
| `cancelled` | `Cancelled` | `error.cancelled` |
| `shutdown` | `Shutdown` | `error.shutdown` |
| `conflict` | `Conflict` | `error.conflict` |
| `not_implemented` | `NotImplementedYet` | `error.not_implemented` (v0.1.x saja) |
| `unsupported` | `UnsupportedFeature` | `error.unsupported` |
| `internal` | `InvariantViolation`, `Panic` | `error.internal` |

## 3. `EngineEvent`

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineEvent {
    // ---- Lifecycle ----
    EngineStarted { account_id: String },
    EngineShutdown,
    AuthStateChanged { account_id: String, state: AuthState },
    AccountChanged { account_id: String },
    SettingsChanged,

    // ---- Transfer (upload/download file) ----
    TransferStarted { transfer_id: String, kind: TransferKind, name: String,
                      total_bytes: u64, file_id: Option<String> },
    TransferProgress { transfer_id: String, transferred_bytes: u64,
                       total_bytes: u64, bytes_per_sec: u64 },          // THROTTLED
    TransferPaused { transfer_id: String },
    TransferResumed { transfer_id: String },
    TransferCompleted { transfer_id: String, file_id: String },         // TERMINAL
    TransferFailed { transfer_id: String, code: FfiErrorCode, message: String }, // TERMINAL
    TransferCancelled { transfer_id: String },                          // TERMINAL

    // ---- Downloader ----
    DownloadTaskStarted { task_id: String, name: String, total_bytes: Option<u64> },
    DownloadTaskProgress { task_id: String, downloaded_bytes: u64,
                           total_bytes: Option<u64>, bytes_per_sec: u64 }, // THROTTLED
    DownloadTaskCompleted { task_id: String, dest_path: String },       // TERMINAL
    DownloadTaskFailed { task_id: String, code: FfiErrorCode, message: String }, // TERMINAL
    DownloadTaskCancelled { task_id: String },                          // TERMINAL

    // ---- Sync ----
    SyncStarted { channel_id: String },
    SyncProgress { channel_id: String, scanned: u64, imported: u64 },   // THROTTLED
    SyncCompleted { channel_id: String, imported: u64, removed: u64 },  // TERMINAL
    SyncFailed { channel_id: String, code: FfiErrorCode, message: String }, // TERMINAL

    // ---- Bot pool & channel ----
    ChannelChanged { channel_id: String },
    RolloverOccurred { from_channel_id: String, to_channel_id: String },
    BotPoolChanged { channel_id: String, healthy: u32, total: u32 },
    BotPromoted { channel_id: String, bot_id: i64 },
    BotDemoted { channel_id: String, bot_id: i64 },
    AdminQuotaWarning { channel_id: String, used: u32, limit: u32 },    // TERMINAL-ish

    // ---- Encryption & security ----
    EncryptionStateChanged { enabled: bool, locked: bool },
    KeyBackupCreated,
    KeyBackupRestored,
    SecurityWarning { kind: SecurityWarningKind, detail: String },      // TERMINAL

    // ---- Streaming & cache ----
    StreamTokenCreated { file_id: String, expires_at_unix: i64 },
    StreamTokenRevoked { file_id: String },
    CacheCleared { category: CacheCategory, freed_bytes: u64 },
    FileTreeChanged,                                                    // coalesced
}
```

Enum pendukung:

```rust
pub enum AuthState { LoggedOut, AwaitingCode, AwaitingPassword, AwaitingQr, Authorized }
pub enum TransferKind { UploadPath, UploadFd, UploadFolder, DownloadFile }
pub enum SecurityWarningKind { IntegrityMismatch, UnexpectedAdminChange,
                               KeyBackupMissing, SuspiciousConfig }
pub enum CacheCategory { Thumbnails, Previews, Downloads, Logs }
```

## 4. Aturan event (§6.4)

| Aturan | Nilai |
| --- | --- |
| Throttle progress | 150–250 ms per `transfer_id`/`task_id`/`channel_id` (state terakhir menang) |
| Event terminal | `*Completed`, `*Failed`, `*Cancelled`, `EngineShutdown`, `SecurityWarning`, `AdminQuotaWarning`, `RolloverOccurred` — **tidak pernah digabung/dibuang** oleh throttling |
| `FileTreeChanged` | Coalesced (bisa menyusut jadi satu event per ~200 ms saat operasi massal) |
| Urutan | Per-subject: event untuk ID yang sama terkirim berurutan; lintas ID TIDAK dijamin antreannya |
| Best-effort | Event adalah notifikasi; sumber kebenaran = query state (`list_transfers`, dst.) |
| Kapasitas channel | 256; bila penerima terlambat, **progress** boleh terlempar (penerima akan sinkron via query), terminal TIDAK boleh terlempar — implementasi memakai `send` prioritas/penyimpanan terminal hingga terkirim (maks. 64 antrian terminal) |
| Setelah reconnect | UI wajib memanggil query state, lalu `subscribe_events` lagi — jangan mengandalkan event selama terputus |
| Durabilitas | Tidak ada event yang bertahan restart proses |

## 5. Redaksi (berlaku untuk error & log)

Regex wajib menyensor sebelum keluar ke UI/log/export:

- nomor telepon (`+\d{6,}` → `+62812…` parsial),
- bot token (`\d{8,}:[A-Za-z0-9_-]{30,}`),
- `api_hash` (32 hex), auth key (256 byte hex/base64), stream token (32 hex penuh →
  tampil 4 karakter terakhir saja),
- passphrase/password dalam bentuk apa pun.

`get_redacted_logs`/`export_redacted_logs` menjalankan pipeline yang sama; tidak ada jalan
keluar tanpa redaksi.

## 6. Perubahan kontrak

- `v0.2.0` — M4: varian `DriveError::Crypto { reason }` + kode `Crypto` (sinkron tabel error enkripsi core-api-spec, issue #9).
- `v0.1.0` — versi pertama (freeze `core-contract-v0.1.0`).
- Varian baru boleh ditambahkan (minor, dicatat di sini + diumumkan di Status Board);
  penghapunan/penyebutan ulang field/varian = breaking → `handoff:core-to-ui` + tag baru.
