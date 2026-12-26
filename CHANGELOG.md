# Changelog — TelRus Drive · AGENT-CORE

Semua perubahan signifikan engine (`rust/` + kontrak `docs/contracts/`).
Format mengikuti semangat Keep a Changelog; versi mengikuti tag kontrak/`.0`.

## [Unreleased] — M7 (transport DC + auth nyata)

### Added
- **Transport MTProto tersambung ke DC** di `mtproto-client`: driver TCP
  tokio `DcDriver` (aktor + tugas pembaca anti-cancel) di atas `Engine`
  sans-IO, framing intermediate LE standar Telegram, handshake DH penuh,
  `invokeWithLayer(initConnection(...))` transparan pada RPC pertama,
  restore sesi tanpa handshake (`Engine::restore`), persistensi sesi.
- **Auth telepon/kode/2FA nyata** di `drive-core`: `start_phone_login`
  (`auth.sendCode`), `submit_login_code` (`auth.signIn`), `submit_2fa_password`
  (SRP `account.getPassword` + `auth.checkPassword`); error RPC terpetakan
  ke kode kontrak (`PHONE_CODE_INVALID` → `AuthCodeInvalid`, dst., flood-wait
  terstruktur); event `AuthStateChanged`; sesi terpersist ke DB SQLCipher
  (repo `drive-db::sessions`) dan di-restore otomatis pada login berikutnya.
- Setting opsional `dc_addr` (Test DC/mock) dan `mtproto_keyring_json`
  (keyring publik; default keyring produksi Telegram).
- **Login QR nyata** (`auth.exportLoginToken`/`importLoginToken`):
  `start_qr_login`/`poll_qr_login` + FFI; state `AwaitingQr`→`Authorized`.
- Helper auth: `resend_login_code`, `cancel_auth`, `logout_account`
  (confirm + hapus sesi) + FFI.
- **Persistensi pool bot** ke tabel `bot_workers` (muat ulang saat init);
  `get_channel_admin_quota` dari ikatan tersimpan (limit 50, FFI).
- **Channel Telegram nyata + sinkronisasi manifest** (M7c):
  `create_channel_on_telegram`, `set_active_channel`, `send_channel_text`,
  `sync_channel_now` (impor caption manifest idempoten + dedupe LWW) + FFI;
  skema DB v4 (`tg_channel_id`/`tg_access_hash`); parser `FragmentSms`
  diperbaiki (baca `length:int`).
- **`scan_and_import_channel`** (kontrak §3): scan per channel eksplisit +
  `dry_run` tanpa tulis DB; DTO `ScanReport` + FFI. Helper impor manifest
  dipakai bersama oleh `sync_channel_now`.
- **Bot API nyata** (M7e): klien Bot API (`getMe`/`getChatMember`/
  `promoteChatMember`, HTTP+HTTPS rustls) di `drive-core::bot_api`;
  `add_bot_to_channel` (validasi token, kuota 50 `Conflict`, verifikasi
  admin, token terseal AES-GCM — tidak pernah dikembalikan),
  `check_bots_health` (per bot; 401→`revoked`, 403→`banned`),
  `remove_bot_from_channel` (demote best-effort + lepas ikatan);
  `list_bots` kini mengisi username + `admin_count` dari binding;
  skema DB v5 (`bot_workers.username`); setting `bot_api_base_url`.
- Mock server AuthFlow + integration test auth (driver & drive-core)
  terhadap mock loopback dengan verifikasi SRP sisi-server independen.

### Fixed
- Driver: korelasi RPC mengikuti `msg_id` baru saat kirim ulang pasca
  `bad_server_salt`/resync jam (`MessageResent`) — sebelumnya respons akhir
  terbuang.
- `tokio` fitur `macros` di `mtproto-client` (build lib Android/Windows).

### Known limitations (jujur)
- Belum ada live/soak test ke DC Telegram nyata (menunggu kredensial +
  nomor Test DC dari user); seluruh verifikasi terhadap mock loopback.
- Bot harus sudah menjadi admin channel di Telegram sebelum
  `add_bot_to_channel` (promote oleh bot itu sendiri tak mungkin);
  demote saat pencabutan bersifat best-effort.
- `sync_channel_now` hanya mengimpor metadata manifest (part fisik
  menyusul jalur transfer); parser riwayat subset teks-polos.
- Migrasi DC otomatis (`*_MIGRATE_*`) terpetakan sebagai error terstruktur,
  belum dialihkan otomatis.

## [1.0.0] — 2026-12-25 · tag `core-ready-v1.0.0` (M6)

### Added

- **Baca-kembali penuh (issue #9 tuntas):** `BotInfo.rate_interval_ms`,
  `rate_burst`, `cooldown_until_ms`; `ChannelInfo.rollover_enabled`,
  `rollover_threshold_pct`.
- Method baru: `update_bot_rate_limit` (validasi 10..=10_000 ms / 1..=1000),
  `list_channels`, `create_storage_channel` (baris lokal),
  `set_primary_channel`, `update_channel_rollover` (ambang 50..=95).
- FFI Android: 5 method di atas + record `FfiChannelInfo` (22 method total).
- Skema DB **v3**: kolom title/about/capacity_bytes/used_bytes/
  rollover_threshold_pct pada `storage_channels`.
- `CHANGELOG.md` ini + laporan akhir `docs/final-report-core-v1.0.0.md`.

### Changed

- Versi seluruh crate Rust **1.0.0**; kontrak `core-api-spec` + `uniffi-contract`
  **v1.0.0**.
- `self_check`: status komponen `mtproto` kini `"error"` jujur (transport DC
  belum tersambung pada v1.0.0) — bukan placeholder.

### Known limitations (jujur, lihat laporan akhir §14)

- Transport MTProto ke DC belum tersambung: auth/sync jaringan mengembalikan
  `DriveError::Network` eksplisit; **belum ada live/soak test**.
- Job `windows` (GUI milik AGENT-UI) masih merah → issue #33.

## [0.2.0] — 2026-12-23 · tag `core-contract-v0.2.0` (M4)

- Field opsi §5.1 (issue #10), `ErrorCode::Crypto` + baca-kembali `FileInfo`
  (issue #9 sebagian), `get_file_detail`/`move_file`/`move_folder`,
  `PartInfo`; handoff #7/#8/#12 selesai.

## [0.1.0] — blok M0–M3 · tag `core-contract-v0.1.0`

- M0 scaffold 13 crate + kontrak freeze; M1 `tl-codegen` + `mtproto-core` +
  `mtproto-client` (mock); M2 `drive-crypto` (TDE1/TDKB) + `drive-db`
  (SQLCipher, migrasi v1+v2); M3 transfer/stream/downloader/preview +
  `drive-ffi` UniFFI penuh.
- M5 (tanpa bump kontrak): self-audit keamanan, fuzz smoke 5 target,
  benchmark baseline, budget test, crash-recovery test, matriks kompatibilitas.

## Keamanan dependensi

- `librqbit-utp` dipatch ke git-rev `06e1c53c…` untuk RUSTSEC-2026-0293
  (`ringbuf` < 0.5.2); `cargo audit` hijau sejak M3.
