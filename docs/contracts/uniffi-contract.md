# uniffi-contract — Kontrak FFI `drive-ffi` untuk `app-android/` (v0.2.0)

- **Kontrak aktif:** `core-contract-v0.2.0` · **Tanggal:** 2026-12-23 · **Pemilik:** AGENT-CORE
- **Konsumen:** `app-android/` (Kotlin, milik `AGENT-UI`).
- **Implementasi:** `rust/crates/drive-ffi` (cdylib `libdrive_ffi.so`, UniFFI **0.33.0**,
  proc-macro, tanpa UDL). Bindings dihasilkan di CI (`ci-ffi-check.yml`) memakai
  `uniffi-bindgen generate --library libdrive_ffi.so --language kotlin`.

## 1. Prinsip

1. `drive-ffi` HANYA pembungkus: menerjemahkan tipe, memetakan error, menangkap panic, dan
   mengelola callback. Tanpa logika bisnis (dependency direction §5.2 Master Prompt).
2. API FFI 1:1 dengan `docs/contracts/core-api-spec.md` — setiap method di sana punya padanan
   FFI dengan nama sama, kecuali ditandai berbeda di sini.
3. Semua objek engine dipegang sebagai handle generik `EngineHandle` (opaque) milik Rust;
   Kotlin wajib memanggil `shutdown()` untuk melepasnya (lihat §6).

## 2. Pemetaan tipe

| Rust (kontrak) | UniFFI/Kotlin | Catatan |
| --- | --- | --- |
| `String` | `String` | UTF-8; engine validasi panjang |
| `u32`/`i32`/`i64`/`u64` | `Int`/`Int`/`Long`/`Long` | `u64` dipetakan ke `Long` (batas: < 2^63) |
| `bool` | `Boolean` | |
| `Option<T>` | `T?` | |
| `Vec<T>` | `List<T>` | salinan, bukan view |
| `PathBuf` | `String` | path UTF-8; engine normalisasi |
| struct DTO (`DriveConfig`, `FileInfo`, …) | `@kotlinx.serialization`-style `data class` dari `#[derive(uniffi::Record)]` | field identik, urutan identik |
| enum data (`MasterKeyProvider`, `TransferKind`, …) | sealed class dari `#[derive(uniffi::Enum)]` | varian identik |
| `DriveError` | exception `DriveFfiException` dari `#[derive(uniffi::Error)]` | lihat §5 |
| `EngineEvent` | sealed class dari `#[derive(uniffi::Enum)]` + `EngineEventListener` | lihat §7 |

## 3. Objek engine & export utama

```rust
#[derive(uniffi::Object)]
pub struct EngineHandle { /* drive_core::DriveEngine */ }

#[uniffi::export]
impl EngineHandle {
    /// Membangun engine. Melempar DriveFfiException bila gagal.
    pub fn initialize(config: DriveConfig) -> Result<Arc<EngineHandle>, DriveFfiException>;
    /// Idempotent; memancarkan EngineEvent::EngineShutdown lalu melepas seluruh resource.
    pub fn shutdown(&self);
    /// Smoke test --self-check.
    pub fn self_check(&self) -> Result<SelfCheckReport, DriveFfiException>;
    // …seluruh method core-api-spec §2–§12 dipertahankan nama & parameternya…
}
```

- FFI async: method async di Rust diekspor sebagai suspend function Kotlin (UniFFI 0.33 async
  runtime); pembatalan = pembatalan coroutine Kotlin → future Rust di-drop → jaminan
  konsistensi `core-api-spec` §0 tetap berlaku.
- `EngineHandle` `Send + Sync`; semua method aman dipanggil dari thread mana pun.

## 4. Kontrak `fd: i32` (`enqueue_upload_fd`)

1. Signature FFI: `fun enqueueUploadFd(fd: Int, name: String, parentId: String?,
   opts: UploadOptions): String` — mengembalikan `transfer_id`.
2. **Kepemilikan FD:** FD **dipinjam** selama seluruh upload berlangsung. Aturan:
   - Kotlin MENUTUP FD setelah `enqueueUploadFd` **mengembalikan** (engine sudah mengduplikasi
     referensi `OwnedFd`/`dup` sebelum return — implementasi wajib `dup()` non-blocking).
   - FD wajib `O_RDONLY`; engine menolak FD yang tidak dapat dibaca (`InvalidArgument`).
   - Engine TIDAK PERNAH menutup FD milik pemanggil.
   - Bila upload dibatalkan/di-resume, stream dibuka ulang dari FD yang masih hidup — bila FD
     sudah ditutup, transfer masuk `Failed(Io)` yang terlihat, bukan panic.
3. Alternatif aman bila pemanggil ragu: salin descriptor via `ParcelFileDescriptor.dup()` di
   Kotlin sebelum memanggil.
4. Anti kebocoran: `Arc<EngineHandle>` pada FD tidak pernah cycle (tanpa callback yang
   menyimpan handle secara tidak langsung — lihat §6).

## 5. Kontrak error FFI

```rust
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum DriveFfiException {
    #[error("{code}: {message}")]
    Drive {
        code: FfiErrorCode,        // enum stabil (lihat events-and-errors.md §Kode i18n)
        detail: String,            // sudah diredaksi — TANPA secret (bukan `message`:
                                   // menabrak Throwable.message di Kotlin)
        retry_after_secs: Option<i64>, // hanya untuk FloodWait/RateLimited
    },
    #[error("panic: {detail}")]
    Panic { detail: String },      // hasil catch_unwind di batas FFI
}
```

- Semua panic di boundary FFI ditangkap (`std::panic::catch_unwind`) dan dikonversi ke
  `Panic` — TIDAK pernah crash proses Kotlin dari sisi Rust.
- `code` + `retry_after_secs` cukup untuk UI membuat pesan i18n tanpa mem-parse string.
- Field memakai `detail` (bukan `message`): generator Kotlin uniffi memberi nama
  `val message` pada exception class dan menabrak `Throwable.message`
  (conflicting declaration) — dinamai `detail` sejak awal implementasi FFI.

## 6. Lifecycle listener & anti-`Arc`-leak (WAJIB)

```rust
#[uniffi::export(callback_interface)]
pub trait EngineEventListener {
    fn on_event(&self, event: EngineEvent);
}
```

1. `EngineHandle.subscribeEvents(listener: EngineEventListener): ULong` — mengembalikan
   `subscription_id`.
2. `unsubscribeEvents(subscription_id: ULong)` — melepas satu listener.
3. Engine menyimpan listener sebagai **`Weak`** (atau struktur setara yang tidak menambah
   `Arc` cycle): engine → listener → engine dilarang.
4. `shutdown()` **wajib** melepas SEMUA listener yang terdaftar; setelah `shutdown`:
   - listener tidak akan dipanggil lagi;
   - `EngineHandle` melepas seluruh resource internal;
   - pemanggil tetap wajib membuang referensi Kotlin-nya.
5. Jaminan uji: tes integration yang memuat 100 listener lalu `shutdown()` harus menurunkan
   refcount ke nol (dicek lewat counter internal pada build test).

## 7. Event FFI

- `EngineEvent` diekspor sebagai `#[derive(uniffi::Enum)]` dengan varian identik terhadap
  `events-and-errors.md` (field FFI-safe: `String`, `i64`, `u64→Long`, `Option`, nested enum).
- Throttling 150–200 ms berlaku di sisi Rust SEBELUM dikirim ke callback (progress only);
  event terminal selalu dikirim.
- Callback dipanggil dari thread runtime engine; `EngineEventListener` implementasi Kotlin
  harus Thread-safe dan non-blocking (pekerjaan berat wajib di-dispatch ke scope UI sendiri).
- Bila callback melempar exception: exception ditangkap engine, listener TIDAK dihapus
  otomatis (agar bug UI tidak mematikan event bus); beri peringatan di log merah.

## 8. Kontrak keystore / master key (Android)

Dua mode, dipilih `DriveConfig.master_key_provider`:

### Mode A — `External` (disarankan)
```rust
#[uniffi::export(callback_interface)]
pub trait MasterKeyProviderCallback {
    /// Dipanggil SEKALI saat initialize. Wajib mengembalikan 32 byte.
    /// Kotlin: ambil dari KeystoreManager (AES-GCM wrap key, biometric/pin gated).
    fn get_db_master_key(&self) -> Result<Vec<u8>, DriveFfiException>;
}
```
- `initialize(config, key_callback: Option<Arc<dyn MasterKeyProviderCallback>>)` —
  `key_callback` wajib ada bila `master_key_provider == External`.
- Key hanya hidup di memori engine selama sesi; di-zeroize saat `shutdown`/`lock`.

### Mode B — pemanggil menyerahkan bytes
```rust
fun initializeWithDbKey(config: DriveConfig, dbMasterKeyBytes: ByteArray): EngineHandle
```
- `dbMasterKeyBytes` **tepat 32 byte**; salah panjang → `InvalidArgument`.
- Kotlin bertanggung jawab menghapus array (`fill(0)`) setelah `initialize` kembali.

### Kontrak file wrapped key
- `generate_or_load_wrapped_db_key(dataDir: String, passphrase: String?): ByteArray` —
  membentuk/membuka file key ter-wrap (AES-256-GCM, salt+nonce CSPRNG, atomic
  temp→fsync→rename). Output 32 byte; file TIDAK pernah berisi key plaintext.

## 9. Batasan & kompatibilitas

1. UniFFI di-pun **0.33.0** di `rust/crates/drive-ffi/Cargo.toml` dan di CI; upgrade = perubahan
   kontrak minor yang diumumkan di Status Board.
2. `libdrive_ffi.so` wajib lulus verifikasi 16 KB (`ci-ffi-check.yml`) — UI tidak menerima
   library yang gagal.
3. Perubahan varian enum/record setelah `core-contract-v0.1.0` = breaking → issue
   `handoff:core-to-ui` + tag baru (sama dengan `core-api-spec.md` §15).
4. Nama symbol native: prefix `uniffi_` bawaan; UI tidak memanggil symbol langsung — hanya
   lewat generated binding.
