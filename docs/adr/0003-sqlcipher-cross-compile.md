# ADR 0003 — Strategi SQLCipher Cross-Compile (Android arm64 16 KB + Windows x64)

- **Status:** accepted
- **Tanggal:** 2026-12-22
- **Pemilik:** AGENT-CORE

## Masalah

`drive-db` wajib memakai SQLCipher AES-256 (menutup temuan audit T4: DB plaintext) dan harus
lolos cross-compile ke `aarch64-linux-android` dengan seluruh segmen `LOAD` 16 KB **dan**
`x86_64-pc-windows-msvc` — keduanya diverifikasi nyata di CI, sejak M2.

## Constraint

- CORE-HC-04: 100% serverless on-device — SQLCipher harus dibundel (bukan butuh system lib).
- `rusqlite` + `libsqlite3-sys` menyediakan fitur `bundled-sqlcipher` /
  `bundled-sqlcipher-vendored-openssl` (terverifikasi di probe: `rusqlite 0.44.0`,
  `libsqlite3-sys 0.41.0`).
- Android 16 KB: semua segmen `LOAD` `Align >= 0x4000` (Master Prompt §22.4) — diverifikasi
  `llvm-readelf`, bukan hanya flag linker.
- Windows: tidak boleh ada dependency Unix-only yang bocor (§22.5).
- Vendor C (OpenSSL) butuh NDK clang yang benar untuk tiap target; waktu build panjang →
  cache CI.

## Alternatif yang dipertimbangkan

1. **`bundled-sqlcipher-vendored-openssl`** (dipilih) — build OpenSSL + SQLCipher dari source
   via `cc` crate; deterministik, tanpa system dependency; biaya: waktu compile lebih lama.
2. `bundled-sqlcipher` + system OpenSSL (vcpkg/apt) — rapuh lintas runner, sulit direproduksi.
3. SQLCipher tanpa OpenSSL (mis. memakai AES bawaan) — build lebih ringan, tetapi jalur kripto
   kurang teruji dan menyimpang dari jalur vendor yang diaudit.
4. Enkripsi tingkat aplikasi di atas SQLite polos — dua lapis kripto, mudah bocor lewat WAL/
   temp file; ditolak (audit T4 menuntut enkripsi basis datanya).

## Keputusan

1. `drive-db` memakai `rusqlite` dengan fitur **`bundled-sqlcipher-vendored-openssl`**
   (versi eksplisit, lihat ADR 0005).
2. `ci-ffi-check.yml` membangun dependensi `drive-db` untuk `aarch64-linux-android` (via
   `cargo ndk`, `RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"`) dan memverifikasi
   `llvm-readelf -l` seluruh segmen `LOAD` ≥ `0x4000`.
3. Job `windows-latest` menjalankan `cargo check --target x86_64-pc-windows-msvc -p drive-core`
   (yang menarik `drive-db`) setiap PR.
4. **Fallback berjenjang bila build vendor gagal** (urut evaluasi, keputusan akhir dicatat di
   ADR baru): (a) perbaiki toolchain/fitur `cc` untuk target bermasalah; (b) coba
   `bundled-sqlcipher` tanpa vendored-openssl (system TLS per platform); (c) evaluasi
   alternifikasi kripto lain yang tetap teraudit — TIDAK menurunkan ke enkripsi aplikasi
   tanpa ADR baru.
5. Kunci database (32 byte) tidak pernah berasal dari kode Rust: dipasok platform
   (`KeystoreManager` Android / DPAPI Windows) sesuai kontrak `uniffi-contract.md`.

## Alasan

- Jalur vendor paling reproducible dan paling mudah diaudit; waktu build ditangani cache CI.
- Verifikasi nyata sejak M2 mencegah kejutan di M6 (aturan: validasi target jangan ditunda).

## Konsekuensi positif

- DB benar-benar terenkripsi (menutup T4); kedua target target-platform terbukti di CI.
- Tidak ada system dependency di mesin pengguna.

## Konsekuensi negatif

- Compile OpenSSL+SQLCipher menambah beberapa menit pada build bersih (ditangani
  `Swatinem/rust-cache`).
- Fallback (b) berpotensi membawa perbedaan perilaku kripto lintas platform bila terpaksa.

## Risiko

- NDK/version tertentu gagal meng-compile OpenSSL → terdeteksi sejak M2 di `ci-ffi-check.yml`.
- Waktu build Android melebihi timeout → mitigasi: cache + hanya build `arm64-v8a`.

## Rencana migrasi

- M2: implementasi + kedua job CI hijau; bila gagal → jalur fallback §Keputusan butir 4 dan
  ADR baru bila strategi berubah.
- M5: uji crash-recovery & wrong-key reject pada DB terenkripsi.

## Bukti atau referensi

- Probe run `51007707501`: `rusqlite 0.44.0` fitur `bundled-sqlcipher*`,
  `libsqlite3-sys 0.41.0`; NDK runner `30.0.16248370`.
- `docs/core-audit.md` §3.2 T4 (Room plaintext).

## Hubungan dengan kontrak dan milestone

- M2 gate: `ci-rust.yml` + `ci-ffi-check.yml` hijau (Master Prompt §21).
- Kontrak DB (skema/migrasi) didokumentasikan di `docs/contracts/` pada M2.
