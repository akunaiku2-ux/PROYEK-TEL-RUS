# AGENTS-UI: aturan kerja antarmuka

Pedoman untuk `AGENT-UI`. Sumber otoritas: `docs/prompts/PROMPT-AGENT-UI.md`. Jika berbeda, prompt yang berlaku.

## Batas kepemilikan

- Boleh ditulis: `app-android/**`, `windows/**`, `AGENTS-UI.md`, `NOTICE-UI.md`, `docs/ui-inventory.md`, `docs/design-system.md`, `docs/adr/0100`–`0199`, `ci-android-arm64.yml`, `ci-windows.yml`, `release.yml`.
- Jangan disentuh: `rust/**`, `schemas/**`, `docs/contracts/**`, ADR 0001–0099, `ci-rust.yml`, `ci-ffi-check.yml`.
- Kebutuhan API baru dikirim sebagai issue berlabel `handoff:ui-to-core` memakai Lampiran C.

## Struktur

| Bagian | Android | Windows |
|---|---|---|
| Model dan reducer murni | `core/` | `model.rs`, `state/` |
| Gateway engine | `core/UniFFIEngineGateway.kt` | `engine/live.rs` |
| Data contoh, hanya debug | `src/debug/.../PreviewGateway.kt` | `engine/preview.rs`, fitur `preview` |
| Sistem operasi | `platform/`, `work/`, `media/` | `platform/`, `portable.rs` |
| Tampilan | `ui/` | `ui/`, `theme/` |

Layar tidak pernah memanggil engine langsung. Layar mengirim `Query` atau `Command`; hasilnya kembali lewat reducer.

## Menghubungkan fungsi engine baru

1. Baca signature di `docs/contracts/`. Jangan memakai nama yang hanya ada di issue.
2. Petakan di gateway produksi, lalu tambahkan namanya ke `provided`.
3. Tambah tes untuk jawaban berhasil dan gagal.
4. Perbarui `docs/ui-inventory.md`.

Fungsi yang belum tersedia tetap ditandai belum tersedia. Jangan membuat hasil tiruan di build rilis.

## Teks

- Semua teks ada di `windows/assets/i18n/strings.psv`: `kunci | English | Bahasa Indonesia`.
- Setelah mengubahnya, jalankan `python3 app-android/scripts/gen_strings.py`. Skrip ini juga menyalin berkas NOTICE ke aplikasi Android. CI menolak hasil yang usang.
- Tulis kalimat biasa dengan kata kerja aktif. Pesan error menyebut apa yang terjadi dan langkah berikutnya.

## Build dan pemeriksaan

- Build dan tes hanya berjalan di GitHub Actions.
- Bila satu langkah gagal, akhir log diterbitkan sebagai check `android-failure-log` atau `windows-failure-log`.
- Tinjau artifact `android-screenshots` dan `windows-screenshots` setiap kali tampilan berubah.
- Jangan menghapus tes, lint, atau pemeriksaan agar CI hijau.
- Tes memeriksa hasil yang dilihat pengguna atau perintah yang sampai ke gateway, bukan sekadar pemanggilan fungsi.

## Keamanan

- Nilai rahasia memakai tipe `Secret`, yang tidak menampilkan isinya.
- Log hanya memuat nama fungsi dan kode error.
- Deskriptor SAF dipinjamkan ke engine dan ditutup satu kali oleh Kotlin.
- Kunci yang tidak dapat dibaca dilaporkan, tidak pernah diganti diam-diam.

## Commit dan PR

- Format: `fix(android): [UI] handle flood wait state`. Judul PR diawali `[AGENT-UI]`.
- Pakai status §28.2. `CI VERIFIED` berbeda dari `PHYSICAL DEVICE VERIFIED`.

## Metode yang dipelajari

`obra/superpowers`, `addyosmani/agent-skills`, dan skill desain publik `anthropics/skills`: verifikasi sebelum klaim, perubahan kecil, dan desain yang berangkat dari kebutuhan produk. Tidak ada teks yang disalin.
