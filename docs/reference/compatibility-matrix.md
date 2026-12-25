# Compatibility Matrix (M5 — AGENT-CORE)

- **Kontrak:** `core-ready-v1.0.0` · **Tanggal:** 2026-12-25 · **Pemilik:** AGENT-CORE
- Dipakai oleh AGENT-UI (`app-android/`, `windows/`) sebagai acuan integrasi.

## 1. Platform & toolchain

| Platform | Target | Toolchain | Status CI |
|----------|--------|-----------|-----------|
| Linux (CI utama) | `x86_64-unknown-linux-gnu` | Rust **1.100.1** (MSRV workspace), edition 2024 | ✅ `ci-rust.yml` (fmt, clippy `-D warnings`, test workspace, audit) |
| Android | `aarch64-linux-android` (arm64-v8a), **alignment 16 KB** | NDK terbaru GitHub (`ANDROID_NDK_LATEST_HOME`), `cargo-ndk 4.1.2` | ✅ `ci-ffi-check.yml` + `ci-android-arm64.yml` (bindgen Kotlin) |
| Android (kompilasi penuh app) | minSdk **26** | UniFFI 0.33 → Kotlin; `uniffi.toml`: `android_cleaner=true`, `java_8_compatible=true` (hindari API 28/33) | ✅ job `android` milik AGENT-UI |
| Windows | `x86_64-pc-windows-msvc` | Strawberry Perl + NASM untuk OpenSSL vendored (ADR 0003) | ✅ `windows-core-check` (drive-core + drive-db) |

## 2. Versi kontrak & binding

| Artefak | Versi | Catatan |
|---------|-------|---------|
| Tag kontrak | `core-contract-v0.1.0` → `core-contract-v0.2.0` → **`core-ready-v1.0.0`** | v0.2.0 = M4 additive (field opsi §5.1, `ErrorCode::Crypto`, `get_file_detail`/`move_*`, `PartInfo`); v1.0.0 = M6 (baca-kembali #9 tuntas, crate 1.0.0, DB v3) |
| `drive-ffi` surface | 14 fungsi export + `DriveFfiException` (`detail`,24 kode `FfiErrorCode`) | Regenerasi `.kt` oleh CI bindgen — UI consume artefak CI |
| Kotlin binding | dihasilkan `uniffi-bindgen` (library mode) dari `libdrive_ffi` | UI JANGAN commit binding manual; pakai artefak workflow |
| Event catalog | `events-and-errors.md` §3–§Kode i18n | Field event = mirror persis record FFI |

## 3. Dependensi kunci (pin eksak / ketat)

| Crate | Versi | Alasan |
|-------|-------|--------|
| `uniffi` | `0.33.0` | FFI generator; `rust, foreign` trait (callback_interface deprecated) |
| `rusqlite` | `=0.44.0` + `bundled-sqlcipher-vendored-openssl` | SQLCipher v4 bundled (bebas system OpenSSL) |
| `tokio` | `1.55.0` | RT + sync |
| `aes-gcm` / `sha2` | `=0.11.1` / `=0.11.3` | Kripto teraudit (HC) |
| `librqbit` | `=9.1.0` (+ patch `librqbit-utp` git-rev) | Torrent native; ringbuf ≥0.5.2 (RUSTSEC-2026-0293) |

## 4. Kompatibilitas konsumen

| Konsumen | Terhadap | Kompatibel sejak | Pemeriksaan |
|----------|----------|------------------|-------------|
| `app-android/` (AGENT-UI) | UniFFI contract v1.0.0 | M6 (field+method baru additive) | Job `android` + `android-arm64-16kb` hijau; handoff #7/#12 ditutup |
| `windows/` (AGENT-UI) | `core-api-spec` v1.0.0 + drive-core API | M6 | `windows-core-check` hijau; 2 tes baseline basi → **issue #33** |
| CI kedua konsumen | anotasi `::error::` (windows), bindgen (android) | — | workflow masing-masing pemilik |

## 5. Batas dukungan (jujur)

- iOS/WASM/tier-3 lain: **di luar** cakupan v1.0.0.
- `enqueue_*` transfer via facade: ditandatangani di kontrak, implementasi menyusul (M5+);
  konsumen jangan bergantung sebelum tesnya hijau.
- MSRV: dinaikkan hanya minor + dicatat di sini & changelog kontrak.
