# ADR 0001 — Identitas Proyek: Brand, applicationId, Nama Crate, dan Pin Toolchain

- **Status:** accepted
- **Tanggal:** 2026-12-22
- **Pemilik:** AGENT-CORE

## Masalah

Engine membutuhkan identitas yang konsisten sejak M0 agar `AGENT-UI` dapat menentukan
`applicationId`, namespace Kotlin, nama library native, dan penamaan crate tanpa menunggu M3.
Pin toolchain juga harus diputuskan agar semua CI reproducible.

## Constraint

- Master Prompt tidak menentukan nama brand; keputusan ada di ADR (Fase 0 §4.3 meminta usulan
  dicatat di Status Board).
- `applicationId` dipakai `AGENT-UI` untuk Android; wajib stabil setelah rilis pertama.
- Nama library FFI (`cdylib`) harus valid sebagai identitas UniFFI dan nama file `.so`/`.dll`.
- Pin toolchain harus tersedia di GitHub Actions `ubuntu-latest` dan `windows-latest`, serta
  mendukung `edition = "2024"`.
- Nol konflik dengan ruang `app-android/**` dan `windows/**` yang dimiliki `AGENT-UI`.

## Alternatif yang dipertimbangkan

1. Brand "TeleRus Drive" / `com.telrus.drive` — terlalu dekat dengan merek pihak ketiga.
2. Brand "TelDrive" — bentrok konseptual dengan TeleDrive referensi; risiko salah paham atribusi.
3. Brand netral "TelRus Drive" dengan applicationId `id.telrus.drive` — dipilih.

## Keputusan

| Item | Nilai |
| --- | --- |
| Brand / nama aplikasi | **TelRus Drive** |
| `applicationId` Android (usulan) | **`id.telrus.drive`** |
| Namespace Kotlin | `id.telrus.drive.core` (usulan `AGENT-UI`) |
| Nama library FFI | `drive_ffi` → `libdrive_ffi.so` / `drive_ffi.dll` |
| Prefix crate | `drive-*` untuk lapisan drive, `mtproto-*`/`tl-*` untuk protokol |
| Pin toolchain | **Rust `1.100.1`** (stable; `rustfmt` + `clippy`), di `rust/rust-toolchain.toml` |
| Edition semua crate | `2024` |
| Versi awal kontrak | `0.1.0`, tag `core-contract-v0.1.0` |

## Alasan

- "TelRus" mencerminkan kombinasi Telegram + Rust dan nama repositori (`PROYEK-TEL-RUS`),
  tanpa meniru nama produk referensi.
- `id.telrus.drive` menggunakan TLD negara `id` (lokasi pengguna) dan kata `telrus` yang unik
  sebagai namespace — risiko bentrok rendah.
- Rust `1.100.1` adalah stable yang tersedia di runner GitHub saat peninjauan (probe run
  `51007707501`), mendukung edition 2024 dan seluruh kandidat dependensi (MSRV tercatat di
  probe).

## Konsekuensi positif

- `AGENT-UI` dapat langsung menyamakan `applicationId` dan namespace tanpa menunggu M3.
- Toolchain terpin reproduktif di ketiga alur CI (rust, FFI Android, FFI Windows).

## Konsekuensi negatif

- Brand bersifat usulan; dapat diganti oleh pemilik repo SEBELUM rilis v1.0.0 — perubahan
  setelahnya memerlukan ADR baru dan koordinasi `AGENT-UI`.

## Risiko

- Perubahan `applicationId` setelah aplikasi terbit di play store = reset data pengguna.
  Mitigasi: bekukan setelah M6.

## Rencana migrasi

- M0: catat di Status Board sebagai usulan + tag kontrak pertama.
- Sebelum M6: konfirmasi pemilik repo; jika berubah, ADR 0001 di-supersede oleh ADR baru.

## Bukti atau referensi

- Probe CI run `51007707501` (daftar toolchain runner).
- Master Prompt Lampiran A §4.3 (usulan brand/applicationId ke Status Board).

## Hubungan dengan kontrak dan milestone

- M0 (contract freeze v0.1): nama `drive_ffi` menentukan keluaran `ci-ffi-check.yml`.
- Kontrak `docs/contracts/uniffi-contract.md` memakai nama library ini.
