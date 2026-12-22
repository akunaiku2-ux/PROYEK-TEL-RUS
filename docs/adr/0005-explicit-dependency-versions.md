# ADR 0005 — Versi Dependensi Eksplisit agar Workspace `windows/` dan `rust/` Independen

- **Status:** accepted
- **Tanggal:** 2026-12-22
- **Pemilik:** AGENT-CORE

## Masalah

`windows/` (milik `AGENT-UI`) akan menjadi Cargo workspace **terpisah** yang mereferensikan
`drive-core = { path = "../rust/crates/drive-core" }`. Master Prompt CORE-HC-06 mewajibkan
versi dependensi eksplisit di `rust/crates/*` — bukan `workspace = true` — agar kedua
workspace tidak saling mengunci manifest/lockfile. §5.4 juga meminta **verifikasi perilaku
Cargo aktual** dan melarang klaim bahwa konflik lockfile "mustahil".

## Constraint

- CORE-HC-06: explicit version di semua crate `rust/crates/*` yang menjadi dependensi transitif
  `drive-core`; `windows/Cargo.lock` dan `rust/Cargo.lock` independen.
- Master Prompt §5.4: verifikasi dulu perilaku path dependency + workspace discovery; jangan
  mengklaim konflik lockfile mustahil; `Cargo.lock` tetap dikommit untuk reproducibility.
- `edition = "2024"` di semua crate; MSRV mengikuti pin toolchain (ADR 0001).

## Alternatif yang dipertimbangkan

1. **Versi eksplisit per crate, tanpa `[workspace.dependencies]`** (dipilih).
2. `tokio.workspace = true` (inheritance) — manifest lebih ringkas, tetapi mengikat isi
   `rust/Cargo.toml` ke build `windows/` (lihat §Verifikasi).
3. Path dependency tanpa versi sama sekali (hanya `path = ...`) — tidak memenuhi CORE-HC-06
   secara eksplisit untuk dependensi registry.

## Verifikasi perilaku Cargo (§5.4 — fakta, bukan asumsi)

Sumber: The Cargo Book —
[`workspaces`](https://doc.rust-lang.org/cargo/reference/workspaces.html) dan
[`specifying-dependencies`](https://doc.rust-lang.org/cargo/reference/specifying-dependencies.html),
diakses 2026-12-22. Temuan yang relevan:

1. **Lockfile per workspace root.** "All packages share a common `Cargo.lock` file which resides
   in the workspace root." → `rust/Cargo.lock` dan `windows/Cargo.lock` memang dua file
   independen; masing-masing dibuat dari resolusi workspace-nya sendiri.
2. **Workspace discovery berjalan ke atas dari manifest paket.** Cargo mencari `Cargo.toml` ber-`[workspace]`
   dengan menelusuri parent directory (atau `package.workspace`). Artinya `drive-core` yang
   memakai `workspace = true` akan mewarisi dari `rust/Cargo.toml` **bahkan ketika dibangun
   dari workspace `windows/`** — inheritance "berfungsi", tetapi manifest `windows/` secara
   tidak langsung bergantung pada isi `rust/Cargo.toml [workspace.dependencies]`: mengedit
   `rust/Cargo.toml` dapat mengubah versi yang dibangun `windows/` tanpa ada perubahan file
   di `windows/` (lockfile-nya berubah pada build berikutnya). Inilah coupling yang dihindari
   CORE-HC-06.
3. **Virtual workspace wajib menentukan `resolver` secara eksplisit** (tidak ada `edition` untuk
   disimpulkan) → `rust/Cargo.toml` memakai `resolver = "3"` (semantik edition 2024).
4. **Konflik lockfile TIDAK mustahil** — klaim yang dilarang §5.4. Fakta jujurnya:
   - Dua lockfile dibuat terpisah, tetapi **keduanya bisa menyimpang** (mis. `windows/`
     mengunci `tokio 1.55`, `rust/` nanti memakai `tokio 1.56`) → risiko perbedaan perilaku
     lintas platform tetap ada.
   - Pemisahan manifest mengurangi *merge conflict* file, bukan menghilangkan kebutuhan
     verifikasi kompatibilitas.
   - Mitigasi yang benar: pin versi sama di kedua manifest bila memungkinkan, `cargo audit`/
     `cargo deny` di CI, kontrak API yang stabil (ADR lain), dan pemeriksaan diff PR.

## Keputusan

1. Setiap crate `rust/crates/*` menulis dependensi registry secara eksplisit, contoh:
   `thiserror = "2.0.21"`, `tokio = { version = "1.55.0", features = [...] }` — dilarang
   `workspace = true` untuk `[dependencies]`.
2. Path dependency antar-crate workspace ditulis eksplisit:
   `drive-core = { path = "../drive-core", version = "0.1.0" }`.
3. `rust/Cargo.toml` hanya memuat `[workspace] members/exclude/resolver` — tanpa
   `[workspace.dependencies]`, tanpa inherit metadata (setiap crate mendeklarasikan
   `edition`, `rust-version`, `publish = false` sendiri).
4. `rust/Cargo.lock` tetap dikommit (reproducibility) dan dipakai `cargo audit`.
5. `edition = "2024"` di semua crate (tidak ada pengecualian sejauh ini).

## Alasan

- Menghindari coupling manifest antar-workspace (fakta §Verifikasi butir 2) dan konflik merge
  lockfile saat kedua agen bekerja paralel.
- Membuat setiap crate terbaca mandiri saat direview.

## Konsekuensi positif

- `windows/` dan `rust/` boleh berevolusi versi dependensi tanpa menyentuh manifest satu sama
  lain; PR kedua agen tidak pernah konflik di `Cargo.toml`/`Cargo.lock`.

## Konsekuensi negatif

- Versi dependensi yang sama dapat terduplikasi di banyak manifest (biaya pemeliharaan naik
  saat bump versi) — ditangani dengan pencarian/peninjauan menyeluruh saat bump.
- Risiko penyimpangan versi antar-workspace tetap ada (bukan mustahil — lihat §Verifikasi
  butir 4); diatasi lewat CI + review, bukan lewar klaim "bebas konflik total".

## Risiko

- Seseorang menambahkan `workspace = true` kembali → dicegah review PR + catatan ini; bila
  terjadi, coupling manifest kembali muncul (dampak: perubahan `rust/Cargo.toml` mengubah
  build `windows/`).

## Rencana migrasi

- Tidak ada — berlaku sejak M0. Perubahan kebijakan memerlukan ADR baru yang meng-supersede
  ADR ini.

## Bukti atau referensi

- The Cargo Book `workspaces` & `specifying-dependencies` (diakses 2026-12-22) — kutipan pada
  §Verifikasi.
- Master Prompt CORE-HC-06 dan §5.4.
- Probe: MSRV kandidat dependensi (run `51007707501`) memastikan pin `1.100.1` memadai.

## Hubungan dengan kontrak dan milestone

- Berlaku untuk seluruh `rust/**` (M0–M6); diverifikasi saat contract freeze v0.1 dan
  tiap-tiap gate CI.
