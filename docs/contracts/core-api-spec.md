# core-api-spec — Kontrak API `drive-core` (v1.0.0)

- **Kontrak aktif:** `core-ready-v1.0.0` · **Tanggal:** 2026-12-25 · **Pemilik:**
  AGENT-CORE (perubahan hanya lewat PR `agent:core` + ADR bila breaking).
- **Konsumen:** `windows/` (path dependency langsung ke `drive-core`) dan `drive-ffi`
  (pembungkus UniFFI untuk `app-android/` — lihat `uniffi-contract.md`).
- **Sumber kebenaran:** dokumen ini. Detail implementasi internal TIDAK menjadi kontrak.

## 0. Semantik global (berlaku untuk SELURUH method di bawah)

| Aspek | Aturan |
| --- | --- |
| Model eksekusi | Semua method non-konstruktor berjalan **async** (async fn) di dalam runtime engine. Method yang tercantum "sync" di FFI tetap async di Rust (`drive-ffi` mem-block via mekanisme UniFFI async runtime). |
| Thread-safety | `DriveEngine` adalah `Arc` yang di-share antar-thread; method mengambil `&self`. Tidak ada `&mut self` di API publik. State interior dilindungi lock internal (tidak diekspos). |
| Pembatalan | Method yang melakukan I/O (login, sync, transfer, download, probe, backup) **dapat dibatalkan** dengan drop future-nya; state yang tertulis selalu konsisten (transaksi DB atomic). Method murni query tidak terpengaruh pembatalan. |
| Perilaku setelah `shutdown()` | Setiap method selain `shutdown` dan `subscribe_events` mengembalikan `DriveError::Shutdown`. Event `EngineShutdown` dipancarkan sekali. Listener yang masih terpasang akan menerima `EngineShutdown` lalu channel ditutup. |
| Kepemilikan data | Parameter `String`/`Vec<u8>`/DTO dipindah (owned) ke engine; tidak ada referensi yang disimpan melewati call. Path adalah string UTF-8 absolut/relatif yang dinormalisasi engine terhadap `data_dir`/`cache_dir`. FD Unix dipinjam selama operasi (lihat §4.3). |
| Event | `subscribe_events()` mengembalikan `broadcast::Receiver<EngineEvent>` (kapasitas internal 256). Progress di-throttle 150–250 ms; event terminal (completed/failed/cancelled/security warning) TIDAK pernah digabung/dibuang oleh throttling. Lihat `events-and-errors.md`. |
| Snapshot, bukan stream | Event adalah best-effort. Untuk status setelah restart/reconnect, WAJIB memakai query state (`list_transfers`, `list_download_tasks`, `get_sync_status`, `get_encryption_status`, `get_settings`) — stream event bukan satu-satunya sumber kebenaran. |
| Error | Selalu `Result<T, DriveError>` — tidak pernah panic, tidak pernah swallowed error. Katalog lengkap: `events-and-errors.md`. |
| Idempotensi | Query idempotent. Mutasi dengan efek jaringan (upload/download/sync/backup) aman dipanggil ulang dengan ID yang sama: panggilan kedua menolak dengan `DriveError::Conflict` bila ID sudah dipakai berbeda konteks. |
| Kompatibilitas | Setelah tag `core-ready-v1.0.0`: penambahan field/variant baru = minor; penghapusan/penyebutan ulang = breaking → issue `handoff:core-to-ui` + tag kontrak baru (§6.5 Master Prompt). |
| Secret | Tidak ada method yang mengembalikan auth key, master key, passphrase, token bot mentah, atau handle DB. `get_redacted_logs`/`export_redacted_logs` selalu melewati `RedactedLogger`. |

### 5.1 Tipe opsi & nilai (field — issue #10)

Semua field di bawah adalah kontrak; `None` = tidak diketahui/tanpa batas
(bukan nol). Nilai `headers` TIDAK PERNAH muncul di log (diredaksi §12).

| Tipe | Field | Keterangan |
|---|---|---|
| `HttpDownloadOptions` | `segments: u8` (default 4, maks 16) · `sha256: Option<String>` (hex64, verifikasi akhir) · `headers: Vec<(String, String)>` (disensor di log; tak ikut saat redirect lintas-host) · `upload_after: bool` (unggah hasil setelah unduh) | untuk `enqueue_http_download` |
| `TorrentOptions` | `file_indices: Vec<u32>` (kosong = semua berkas) · `upload_after: bool` · `seed_ratio_limit: Option<f32>` · `seed_time_limit_secs: Option<u64>` · `disable_upload: bool` (mengikuti setting bila `None` tak tersedia) | untuk `enqueue_torrent_download` |
| `UploadOptions` | `mime: Option<String>` · `encrypt: bool` (TDE1 bila vault terbuka) · `part_size_bytes: u32` (default 2 MiB) · `expected_sha256: Option<String>` · `overwrite: bool` | untuk `enqueue_upload_*` |
| `RateLimit` | `bytes_per_sec: u64` (`0` = tanpa batas hanya lewat `None` pada pemiliknya) · `burst_bytes: u64` | untuk `update_download_speed_limits` |
| `LogLine` | `at_ms: i64` · `level: String` (`error`/`warn`/`info`/`debug`) · `message: String` (**tersensor**: HP, token, api_hash, auth key, stream token, header `Authorization`/`Cookie`) | untuk `get_redacted_logs` |
| `PartInfo` | `part_index: i64` · `channel_id: Option<String>` (rollover antar part) · `plain_offset: i64` · `plain_size_bytes: i64` | daftar pada `get_file_detail` |

### 5.2 Field baca-kembali (issue #9)

| Tipe | Field tambahan | Nilai |
|---|---|---|
| `FileInfo` | `sha256_hash: Option<String>` · `is_encrypted: bool` · `source_origin: Option<String>` · `parts: Vec<PartInfo>` | `None` bila belum dihitung |
| `ErrorCode` | `Crypto` | varian `DriveError::Crypto { reason }` — dipakai tabel error enkripsi (§7) |
| `BotInfo` | `rate_interval_ms: u64` · `rate_burst: u32` · `cooldown_until_ms: u64` | nilai efektif bucket (preset awal; diubah `update_bot_rate_limit`); cooldown 0 = tidak dingin |
| `ChannelInfo` | `rollover_enabled: bool` · `rollover_threshold_pct: u32` | baca-kembali `update_channel_rollover` (ambang 50..=95) |


## 1. Tipe data publik

```rust
pub struct DriveConfig {
    pub data_dir: PathBuf,        // DB, session, metadata (wajib ada & writable)
    pub cache_dir: PathBuf,       // preview/thumbnail/download cache (dibatasi kuota)
    pub device_name: String,      // 1..=128 char, dipakai untuk device_model MTProto
    pub app_version: String,      // 1..=64 char, dipakai untuk app_version MTProto
    pub is_portable: bool,        // true = semua state relatif terhadap data_dir
    pub master_key_provider: MasterKeyProvider,
}

pub enum MasterKeyProvider {
    /// 32-byte DB master key dipasok platform (Android Keystore / Windows DPAPI)
    /// lewat callback sekali saat initialize (lihat uniffi-contract.md §Keystore).
    External,
    /// Key 32 byte dibangkitkan/di-load engine dari lokasi di data_dir
    /// (desktop portable); AES-256-GCM ter-wrap dengan passphrase bila ada.
    Internal,
}
```

DTO lain (ringkas; field lengkap mengikuti pemakaian method terkait):

| DTO | Field inti |
| --- | --- |
| `AccountInfo` | `account_id`, `phone_masked` (tidak pernah nomor penuh di UI), `user_id`, `is_primary`, `dc_id` |
| `ChannelInfo` | `channel_id`, `title`, `is_primary`, `capacity_bytes`, `used_bytes`, `part_limit` |
| `BotInfo` | `bot_id`, `username`, `state` (`Healthy/Cold/Revoked/Removing`), `admin_count`, `rate_preset` |
| `FolderEntry` / `FileInfo` | id, nama, path, ukuran, mime, timestamps, favorite/offline/trash flags, `part_count`, preview tersedia |
| `TransferInfo` | `transfer_id`, `kind` (`Upload/Download`), `state` (`Queued/Running/Paused/Completed/Failed/Cancelled`), `transferred_bytes`, `total_bytes`, `bytes_per_sec`, `file_id?`, error terakhir |
| `DownloadTaskInfo` | `task_id`, `source` (`Http/Torrent/Magnet`), `state`, segmen, `sha256?`, kecepatan |
| `SyncStatus` | per-channel: `last_scan_at`, `imported`, `pending`, `state` |
| `EncryptionStatus` | `enabled`, `locked`, `backup_exists`, `kdf` (`TdkbPbkdf2Sha256600k`) |
| `StorageBreakdown` | `db_bytes`, `cache_bytes`, `pinned_bytes`, `free_disk_bytes`, per-kategori |
| `ProxyEntry` | `proxy_id`, `kind` (`Socks5/Http/Mtproxy`), `host`, `port`, `active` (tanpa kredensial di output) |
| `EngineSettings` | `rate_preset`, `cache_quota_bytes`, `auto_sync`, `locale`, `log_level` |
| `BackupRule` / `Exclusion` | aturan evaluasi berkala (sumber, jadwal, target) / glob pengecualian |
| `StreamUrl` | `url` (loopback), `expires_at`, `token_suffix4` (untuk display) |

## 2. Lifecycle & auth/akun

| Method | Signature | Batas / catatan | Error utama | Event | Efek |
| --- | --- | --- | --- | --- | --- |
| `initialize` | `DriveEngine::initialize(config: DriveConfig) -> Result<Arc<DriveEngine>, DriveError>` | sekali per process; membuat `data_dir`/`cache_dir` bila belum ada; membuka/migrasi DB; memuat session | `Io`, `Database`, `MigrationFailed`, `InvalidArgument` | `EngineStarted` | FS + DB |
| `shutdown` | `(&self)` | idempotent; membatalkan task internal, flush DB, menutup runtime internal | tidak pernah error (log internal saja) | `EngineShutdown` | semua |
| `self_check` | `(&self) -> Result<SelfCheckReport, DriveError>` | smoke test: kredibilitas dir, versi schema, koneksi DB, folder writable, ringkasan komponen | `Database`, `Io` | — | baca saja |
| `list_accounts` | `(&self) -> Result<Vec<AccountInfo>, DriveError>` | — | `Database` | — | baca |
| `switch_account` | `(account_id: String) -> Result<AccountInfo, DriveError>` | mematikan sesi akun lama, memuat sesi baru | `NotFound`, `Database` | `AccountChanged` | DB |
| `logout_account` | `(account_id: String) -> Result<(), DriveError>` | menghapus session + kunci akun; minta konfirmasi via param `confirm: bool` | `InvalidArgument`, `Database` | `AuthStateChanged` | DB+FS |
| `set_api_credentials` | `(api_id: i32, api_hash: String) -> Result<(), DriveError>` | **hanya dari env/konfigurasi pengguna**, tidak pernah dari source; `api_hash` tidak pernah dibaca kembali keluar | `InvalidArgument` | — | DB (terenkripsi) |
| `start_phone_login` | `(phone: String) -> Result<SentCodeInfo, DriveError>` | E.164; rate-limit internal; mengirim ke DC | `InvalidArgument`, `Network`, `Rpc`, `FloodWait` | `AuthStateChanged` | jaringan |
| `submit_login_code` | `(code: String) -> Result<LoginResult, DriveError>` | `LoginResult` = `Authorized` \| `Need2fa` \| `NeedQrHint` | `AuthCodeInvalid`, `AuthCodeExpired`, `AuthPasswordRequired` | `AuthStateChanged` | jaringan |
| `resend_login_code` | `() -> Result<SentCodeInfo, DriveError>` | mengikuti `next_type` terakhir | `FloodWait`, `Rpc` | — | jaringan |
| `submit_2fa_password` | `(password: String) -> Result<(), DriveError>` | SRP-6a (§8.4); password tidak pernah di-log/disimpan | `AuthPasswordInvalid`, `Rpc`, `FloodWait` | `AuthStateChanged` | jaringan |
| `start_qr_login` | `() -> Result<QrLoginHandle, DriveError>` | handle berisi url+nonce | `Rpc`, `Network` | `AuthStateChanged` | jaringan |
| `poll_qr_login` | `(handle_id: String) -> Result<QrPollResult, DriveError>` | `Pending/Expired/Authorized`; timeout internal 30 dtk | `NotFound`, `AuthQrExpired` | `AuthStateChanged` | jaringan |
| `cancel_auth` | `() -> Result<(), DriveError>` | membatalkan alur login aktif, menghapus state sementara | — | `AuthStateChanged` | jaringan+DB |

## 3. Channel & sync

| Method | Signature | Batas / catatan | Error utama | Event | Efek |
| --- | --- | --- | --- | --- | --- |
| `list_channels` | `(&self) -> Result<Vec<ChannelInfo>, DriveError>` | — | `Database` | — | baca |
| `create_storage_channel` | `(title: String, about: String) -> Result<ChannelInfo, DriveError>` | 1..=128 char setelah trim; baris lokal — pembuatan nyata di server via `create_channel_on_telegram` (M7c) | `InvalidArgument`, `Database` | `ChannelChanged` | DB |
| `set_primary_channel` | `(channel_id: String) -> Result<(), DriveError>` | satu primary; channel lain jadi rollover | `NotFound`, `Database` | `ChannelChanged` | DB |
| `update_channel_rollover` | `(channel_id: String, enabled: bool, threshold_pct: u8) -> Result<(), DriveError>` | `threshold_pct` 50..=95 | `InvalidArgument`, `NotFound` | `ChannelChanged` | DB |
| `sync_channel_now` | `(channel_id: Option<String>) -> Result<SyncReport, DriveError>` | `None` = semua channel; async, dapat dibatalkan; implementasi M7c: channel aktif, laporan `ChannelSyncReport` | `Rpc`, `Network`, `Cancelled` | `SyncStarted/Progress/Completed/Failed` | jaringan+DB |
| `scan_and_import_channel` | `(channel_id: String, dry_run: bool) -> Result<ScanReport, DriveError>` | import pesan ber-caption manifest; `dry_run` tanpa tulis; M7d: terimplementasi (metadata manifest saja) | `Rpc`, `Database` | `SyncProgress/Completed` | jaringan+DB |
| `get_sync_status` | `(&self) -> Result<Vec<SyncStatus>, DriveError>` | snapshot setelah reconnect | `Database` | — | baca |

## 4. Bot pool

| Method | Signature | Batas / catatan | Error utama | Event | Efek |
| --- | --- | --- | --- | --- | --- |
| `list_bots` | `(&self) -> Result<Vec<BotInfo>, DriveError>` | pool in-memory; rate terbaca dari bucket efektif | — | — | baca |
| `add_bot_to_channel` | `(channel_id: String, bot_token: String) -> Result<BotInfo, DriveError>` | token divalidasi `getMe`, disimpan terenkripsi (AES-GCM), **tidak pernah dikembalikan**; M7e: terimplementasi — keanggotaan admin diverifikasi `getChatMember` (bot harus sudah admin) | `InvalidArgument`, `Rpc`, `Conflict` (cap 50) | `BotPoolChanged` | jaringan+DB |
| `remove_bot_from_channel` | `(channel_id: String, bot_id: i64) -> Result<(), DriveError>` | memicu **demote admin** (ADR 0004) sebelum hapus; M7e: demote Bot API best-effort | `NotFound`, `Rpc` | `BotPoolChanged` | jaringan+DB |
| `check_bots_health` | `(channel_id: Option<String>) -> Result<Vec<BotHealth>, DriveError>` | verifikasi sesi `getMe` + state; M7e: terimplementasi per bot (401→`revoked`, 403→`banned`, tanpa token→`no_token`) | `Network`, `Rpc` | `BotPoolChanged` | jaringan |
| `set_rate_limit_preset` | `(preset: RatePreset) -> Result<(), DriveError>` | `Conservative/Balanced/Aggressive` | `InvalidArgument` | — | DB |
| `update_bot_rate_limit` | `(bot_id: String, interval_ms: u64, burst: u32) -> Result<(), DriveError>` | `interval_ms` 10..=10_000; `burst` 1..=1000 | `InvalidArgument`, `NotFound` | — | pool |
| `get_channel_admin_quota` | `(channel_id: String) -> Result<AdminQuota, DriveError>` | `{used, limit: 50, warnings}` — sumber kebenaran 49/50 | `NotFound` | — | baca |

## 5. File & folder

Semua method kelompok ini: async, query idempotent, mutasi memancarkan
`FileTreeChanged` bila daftar terpengaruh.

| Method | Signature | Batas / catatan | Error utama |
| --- | --- | --- | --- |
| `list_folder` | `(folder_id: Option<String>, page: PageRequest) -> Result<Page<FolderEntry>, DriveError>` | `page.limit` ≤ 200; sort stabil | `InvalidArgument`, `Database` |
| `search_files_fts` | `(query: String, limit: u32) -> Result<Vec<FileInfo>, DriveError>` | FTS5; `query` ≤ 512 char; limit ≤ 100 | `InvalidArgument`, `Database` |
| `get_file_detail` | `(file_id: String) -> Result<FileInfo, DriveError>` | termasuk daftar part & ukuran aktual | `NotFound` |
| `create_folder` | `(parent_id: Option<String>, name: String) -> Result<FolderEntry, DriveError>` | nama 1..=255, tanpa `/`, tanpa `..` | `InvalidArgument`, `Conflict` |
| `rename_folder` | `(folder_id: String, new_name: String) -> Result<FolderEntry, DriveError>` | seluruh part ikut (menutup #81) | `NotFound`, `Conflict` |
| `move_folder` | `(folder_id: String, new_parent: Option<String>) -> Result<FolderEntry, DriveError>` | deteksi siklus; part ikut seluruhnya | `Conflict`, `NotFound` |
| `delete_folder` | `(folder_id: String) -> Result<(), DriveError>` | soft-delete subtree (→ trash) | `NotFound` |
| `rename_file` | `(file_id: String, new_name: String) -> Result<FileInfo, DriveError>` | update caption manifest bila perlu | `NotFound`, `Rpc` |
| `move_file` | `(file_id: String, new_parent: Option<String>) -> Result<FileInfo, DriveError>` | — | `NotFound`, `Conflict` |
| `copy_file` | `(file_id: String, new_parent: Option<String>) -> Result<FileInfo, DriveError>` | salinan lokal metadata; konten menyusul async | `NotFound`, `DiskFull` |
| `trash_file` | `(file_id: String) -> Result<(), DriveError>` | set `trashed_at`; tidak menghapus pesan Telegram | `NotFound` |
| `restore_file` | `(file_id: String) -> Result<FileInfo, DriveError>` | dari trash | `NotFound`, `Conflict` |
| `delete_file_permanently` | `(file_id: String) -> Result<(), DriveError>` | hapus pesan part + baris DB (transaksi) | `NotFound`, `Rpc` |
| `empty_trash` | `() -> Result<u64, DriveError>` | mengembalikan jumlah file | `Rpc` |
| `list_trash` | `(page: PageRequest) -> Result<Page<FileInfo>, DriveError>` | — | `Database` |
| `set_favorite` | `(file_id: String, favorite: bool) -> Result<(), DriveError>` | — | `NotFound` |
| `set_offline_pinned` | `(file_id: String, pinned: bool) -> Result<(), DriveError>` | pinned tidak terkena clear cache | `NotFound`, `DiskFull` |
| `list_offline_files` | `(&self) -> Result<Vec<FileInfo>, DriveError>` | — | `Database` |
| `create_or_update_note` | `(file_id: String, text: String) -> Result<NoteInfo, DriveError>` | text ≤ 64 KiB, disimpan di DB lokal terenkripsi | `InvalidArgument`, `NotFound` |

## 6. Transfer & upload

| Method | Signature | Batas / catatan | Error utama | Event |
| --- | --- | --- | --- | --- |
| `enqueue_upload_path` | `(path: String, parent_id: Option<String>, opts: UploadOptions) -> Result<String, DriveError>` | path divalidasi anti-`../`; mengembalikan `transfer_id` | `Io`, `InvalidArgument`, `DiskFull` | `TransferStarted` |
| `enqueue_upload_fd` | `#[cfg(unix)] (fd: i32, name: String, parent_id: Option<String>, opts: UploadOptions) -> Result<String, DriveError>` | **raw FD streaming tanpa salin** (menutup #24); FD dipinjam, tidak ditutup engine; wajib O_RDONLY | `InvalidArgument`, `Io` | `TransferStarted` |
| `enqueue_folder_upload` | `(path: String, parent_id: Option<String>, opts: UploadOptions) -> Result<String, DriveError>` | walk terbatas `max_entries` (default 100_000) | `Io`, `InvalidArgument` | `TransferStarted` |
| `enqueue_download_file` | `(file_id: String, dest_path: String) -> Result<String, DriveError>` | tujuan dinormalisasi; menimpa hanya bila `overwrite` | `InvalidArgument`, `Io` | `TransferStarted` |
| `list_transfers` | `(filter: TransferFilter) -> Result<Vec<TransferInfo>, DriveError>` | snapshot state pasca-reconnect | `InvalidArgument` | — |
| `pause_transfer` / `resume_transfer` / `cancel_transfer` / `retry_transfer` | `(transfer_id: String) -> Result<TransferInfo, DriveError>` | transisi state machine §13.1; resume memakai bitmask 512 KiB | `NotFound`, `Conflict` | `TransferPaused/Resumed/Cancelled/Started` |
| `pause_all_transfers` / `resume_all_transfers` | `() -> Result<u32, DriveError>` | mengembalikan jumlah yang berubah | — | per transfer |

## 7. Downloader (HTTP + torrent/magnet)

| Method | Signature | Batas / catatan | Error utama | Event |
| --- | --- | --- | --- | --- |
| `probe_http_url` | `(url: String) -> Result<HttpProbe, DriveError>` | HEAD/GET range; timeout 15 dtk; tanpa redirect ke skema lain | `Network`, `InvalidArgument` | — |
| `enqueue_http_download` | `(url: String, dest_path: String, opts: HttpDownloadOptions) -> Result<String, DriveError>` | segmented (multi-koneksi), ETag/If-Range, SHA-256 opsional | `Network`, `InvalidArgument` | `DownloadTask*` |
| `inspect_torrent_file` | `(path: String) -> Result<TorrentMetadata, DriveError>` | parse `.torrent`; **tolak path keluar (`../`)**; batas ukuran metainfo 16 MiB | `Io`, `InvalidArgument` | — |
| `inspect_magnet_uri` | `(uri: String) -> Result<TorrentMetadata, DriveError>` | parse `magnet:?xt=urn:btih:...` | `InvalidArgument` | — |
| `enqueue_torrent_download` | `(source: TorrentSource, dest_path: String, opts: TorrentOptions) -> Result<String, DriveError>` | native `librqbit`, tanpa bin eksternal; `disable-upload` mengikuti setting | `InvalidArgument`, `Network` | `DownloadTask*` |
| `list_download_tasks` | `(&self) -> Result<Vec<DownloadTaskInfo>, DriveError>` | snapshot state | — | — |
| `update_download_speed_limits` | `(global: Option<RateLimit>, per_task: Vec<(String, RateLimit)>) -> Result<(), DriveError>` | bytes/detik; `None` = tanpa batas | `InvalidArgument`, `NotFound` | — |
| `pause_download` / `resume_download` / `cancel_download` | `(task_id: String) -> Result<DownloadTaskInfo, DriveError>` | — | `NotFound`, `Conflict` | `DownloadTask*` |

## 8. Streaming & preview

| Method | Signature | Batas / catatan | Error utama | Event |
| --- | --- | --- | --- | --- |
| `create_stream_url` | `(file_id: String, is_external: bool, ttl_secs: u32) -> Result<StreamUrl, DriveError>` | `ttl_secs` 10..=86400; token 32-hex CSPRNG; bind hanya `127.0.0.1` | `NotFound`, `InvalidArgument` | `StreamTokenCreated` |
| `revoke_stream_token` | `(file_id: String, token_suffix: String) -> Result<(), DriveError>` | mencabut token aktif | `NotFound` | `StreamTokenRevoked` |
| `fetch_decrypted_thumbnail` | `(file_id: String) -> Result<Vec<u8>, DriveError>` | hasil ≤ 1 MiB; terdekripsi TDE1 bila terenkripsi | `NotFound`, `IntegrityCheckFailed` | — |
| `read_file_text_preview` | `(file_id: String, max_bytes: u32) -> Result<TextPreview, DriveError>` | `max_bytes` ≤ 1 MiB; deteksi biner | `NotFound`, `Io` | — |

## 9. Enkripsi (`TDE1`/`TDKB`)

| Method | Signature | Batas / catatan | Error utama | Event |
| --- | --- | --- | --- | --- |
| `get_encryption_status` | `(&self) -> Result<EncryptionStatus, DriveError>` | snapshot | — | — |
| `enable_drive_encryption` | `(passphrase: String) -> Result<(), DriveError>` | passphrase ≥ 12 char; TDKB 600k; menghasilkan key backup | `InvalidArgument`, `Crypto` | `EncryptionStateChanged` |
| `unlock_drive` | `(passphrase: String) -> Result<(), DriveError>` | verifikasi TDKB → unlock key dalam memori (zeroize on drop) | `AuthPasswordInvalid`, `KeyUnavailable` | `EncryptionStateChanged` |
| `lock_drive` | `() -> Result<(), DriveError>` | menghapus key dari memori | — | `EncryptionStateChanged` |
| `create_key_backup` | `(passphrase: String, dest_path: String) -> Result<(), DriveError>` | file `*.keybackup` TDKB | `Io`, `Crypto` | `KeyBackupCreated` |
| `restore_key_backup` | `(path: String, passphrase: String) -> Result<(), DriveError>` | verifikasi magic+iterasi 10k..10M | `InvalidArgument`, `Crypto` | `EncryptionStateChanged` |
| `change_passphrase` | `(old: String, new: String) -> Result<(), DriveError>` | re-wrap seluruh key terpengaruh | `AuthPasswordInvalid`, `Crypto` | `EncryptionStateChanged` |

## 10. Backup rules

| Method | Signature | Catatan | Error utama |
| --- | --- | --- | --- |
| `list_backup_rules` | `() -> Result<Vec<BackupRule>, DriveError>` | — | `Database` |
| `upsert_backup_rule` | `(rule: BackupRule) -> Result<BackupRule, DriveError>` | id kosong = insert | `InvalidArgument` |
| `delete_backup_rule` | `(rule_id: String) -> Result<(), DriveError>` | — | `NotFound` |
| `list_exclusions` | `() -> Result<Vec<Exclusion>, DriveError>` | glob diverifikasi `globset` | `Database` |
| `upsert_exclusion` | `(exclusion: Exclusion) -> Result<(), DriveError>` | tolak glob invalid/traversal | `InvalidArgument` |
| `run_backup_evaluation` | `() -> Result<BackupEvaluationReport, DriveError>` | kalkulasi tanpa eksekusi | — |
| `trigger_backup_now` | `(rule_id: String) -> Result<String, DriveError>` | mengembalikan `transfer_id` | `NotFound`, `Conflict` |

## 11. Cache & storage cleaner

| Method | Signature | Catatan | Error utama | Event |
| --- | --- | --- | --- | --- |
| `get_storage_breakdown` | `() -> Result<StorageBreakdown, DriveError>` | snapshot | `Io` | — |
| `set_cache_quota_bytes` | `(bytes: u64) -> Result<(), DriveError>` | ≥ 64 MiB | `InvalidArgument` | — |
| `clear_cache_category` | `(category: CacheCategory) -> Result<u64, DriveError>` | mengembalikan byte dibebaskan | `InvalidArgument` | `CacheCleared` |
| `clear_all_non_pinned_cache` | `() -> Result<u64, DriveError>` | tidak menyentuh pinned/offline | `Io` | `CacheCleared` |

## 12. Proxy, settings, diagnostics, config backup

| Method | Signature | Catatan | Error utama |
| --- | --- | --- | --- |
| `list_proxies` / `upsert_proxy` / `delete_proxy` / `set_active_proxy` | CRUD `ProxyEntry` | kredensial proxy tidak pernah dibaca keluar | `InvalidArgument`, `NotFound` |
| `probe_proxy` | `(proxy_id: String) -> Result<ProxyProbeResult, DriveError>` | latency + hasil handshake | `Network` |
| `get_settings` / `update_settings` | snapshot / patch parsial | patch tanpa field = tidak diubah | `InvalidArgument` |
| `get_redacted_logs` | `(limit: u32) -> Result<Vec<LogLine>, DriveError>` | **sudah disensor** (HP, token, api_hash, auth key, stream token) | `InvalidArgument` |
| `export_redacted_logs` | `(dest_path: String) -> Result<(), DriveError>` | sama, ke file | `Io` |
| `export_encrypted_config` | `(passphrase: String, dest_path: String) -> Result<(), DriveError>` | konfigurasi+preferensi terenkripsi; tanpa secret sesi | `Io`, `Crypto` |
| `import_encrypted_config` | `(path: String, passphrase: String) -> Result<(), DriveError>` | verifikasi magic/versi | `InvalidArgument`, `Crypto` |

## 13. Event bus & self-check

```rust
/// Berlangganan event engine. Lihat events-and-errors.md untuk daftar varian,
/// aturan throttling, dan aturan kehilangan event.
pub fn subscribe_events(&self) -> broadcast::Receiver<EngineEvent>;

/// Smoke test untuk CLI --self-check (CI Windows) dan diagnosa.
pub struct SelfCheckReport {
    pub ok: bool,
    pub engine_version: String,
    pub schema_version: u32,
    pub data_dir_writable: bool,
    pub cache_dir_writable: bool,
    pub db_open: bool,
    pub components: Vec<ComponentStatus>, // {name, status, detail}
}
```

- `subscribe_events` TIDAK pernah mengembalikan error; tetap berfungsi setelah `shutdown`
  (menerima `EngineShutdown` lalu channel close).
- `self_check` tidak menyentuh jaringan (aman dijalankan offline).

## 14. Contoh alur (ringkas)

```rust
// 1) Boot
let engine = DriveEngine::initialize(config).await?;
// 2) Login
let sent = engine.start_phone_login("+62812…".into()).await?;
let res = engine.submit_login_code("12345".into()).await?;
// 3) Channel + bot
let ch = engine.create_storage_channel("TelRus Vault".into(), "".into()).await?;
engine.set_primary_channel(ch.channel_id.clone()).await?;
engine.add_bot_to_channel(ch.channel_id.clone(), bot_token).await?;
// 4) Upload FD (Android content:// → O_RDONLY)
let tid = engine.enqueue_upload_fd(fd, "laporan.pdf".into(), None, opts).await?;
// 5) Pantau
let mut rx = engine.subscribe_events();
while let Ok(ev) = rx.recv().await { /* render progress; terminal tidak dilewat */ }
// 6) Matikan bersih
engine.shutdown().await;
```

## 15. Perubahan kontrak sejak versi sebelumnya

- `v1.0.0` — M6 (2026-12-25, tag `core-ready-v1.0.0`): baca-kembali **tuntas**
  (issue #9): `BotInfo.rate_interval_ms/rate_burst/cooldown_until_ms`,
  `ChannelInfo.rollover_enabled/rollover_threshold_pct`; method baru
  `update_bot_rate_limit`, `list_channels`, `create_storage_channel` (lokal),
  `set_primary_channel`, `update_channel_rollover`; status komponen
  `self_check`: `ok|error`; versi crate 1.0.0; skema DB v3. **Diketahui:**
  baris tabel §2/§4 untuk method jaringan (auth, health, sync, scan)
  mendahului implementasi — perilaku nyata v1.0.0 = `DriveError::Network`
  eksplisit / belum tersedia sampai transport DC tersambung (lihat laporan akhir).
- `v0.2.0` — M4 (2026-12-23): field opsi (§5.1 issue #10), baca-kembali FileInfo + `ErrorCode::Crypto` (issue #9), `get_file_detail`/`move_file`/`move_folder` (issue #12), `PartInfo`.
- `v0.1.0` — versi pertama (contract freeze, tag `core-contract-v0.1.0`). Belum ada versi
  sebelumnya; setiap penambahan berikutnya dicatat di sini (format: tanggal, jenis perubahan,
  PR/ADR).
