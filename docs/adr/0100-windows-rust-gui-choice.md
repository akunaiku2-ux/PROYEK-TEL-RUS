# ADR 0100: Framework GUI Windows

- **Status:** Accepted
- **Tanggal:** 2026-12-22
- **Pemilik:** AGENT-UI

## Masalah

Klien Windows harus seluruhnya Rust, portabel, dan dapat dipakai dengan keyboard serta pembaca layar. Dibutuhkan satu framework GUI.

## Batasan

- Tidak ada Kotlin, JVM, JavaScript, HTML, Electron, Tauri, WebView2.
- Slint tidak dipakai tanpa ADR lisensi.
- Dikompilasi dengan Rust 1.100.1 di `windows-latest`.
- Satu exe tanpa runtime tambahan.

## Kandidat

| Kandidat | Versi yang diperiksa | Lisensi |
|---|---|---|
| iced (bawaan menurut prompt) | 0.14.0 | MIT |
| gpui | 0.3.0 | Apache-2.0 |
| egui/eframe | 0.38.1 | MIT atau Apache-2.0 |

## Kriteria dan analisis

"Belum diuji" berarti tidak ada bukti dari proyek ini.

| Kriteria | iced | gpui | egui/eframe |
|---|---|---|---|
| Kompilasi di `windows-latest` | Belum diuji | Belum diuji | Terbukti di CI |
| Lisensi | Sesuai | Sesuai | Sesuai |
| Aksesibilitas | Tidak ada AccessKit di sumber 0.14.0 | Belum diperiksa | AccessKit bawaan, dipakai di tes |
| Keyboard | Fokus antar kontrol lebih terbatas | Belum diuji | Tab, panah, pintasan |
| IME | Ada (`input_method`) | Belum diuji | Ada lewat winit; belum diuji manual |
| DPI tinggi, multi-monitor | Lewat winit | Belum diuji | Lewat winit; belum diuji manual |
| Seret dan lepas file | Ada | Belum diuji | Ada, dipakai |
| Papan klip | Ada | Belum diuji | Ada, dipakai |
| Perilaku jendela | Lewat winit | Implementasi sendiri | Lewat winit |
| Rendering dan cadangan | wgpu, dengan tiny-skia untuk CPU | GPU | wgpu; tanpa renderer CPU sendiri |
| Ukuran biner | Belum diukur | Belum diukur | 17,2 MB; ZIP 6,8 MB |
| Tes UI tanpa jendela | Terpisah | Belum diperiksa | `egui_kittest`, termasuk gambar |
| Integrasi `drive-core` | Pola pesan | Runtime sendiri | Thread pekerja dan antrean pesan |
| Kematangan dan pemeliharaan | Aktif | Mengikuti kebutuhan editor Zed | Aktif |
| Stabilitas API | Berubah antar versi minor | Berubah | Berubah antar versi minor |

## Keputusan

egui/eframe 0.38.1 dengan fitur `accesskit` dan `wgpu`. Versi dikunci di `windows/Cargo.lock`.

Alasan utama: aksesibilitas adalah syarat, dan iced 0.14.0 tidak menyediakannya. `egui_kittest` juga memungkinkan setiap layar digambar dan diperiksa di CI. gpui ditolak karena bukti untuk Windows dan aksesibilitas tidak terkumpul di proyek ini.

## Konsekuensi positif

- Kontrol dapat dicari di tes dengan nama aksesibilitasnya.
- State terpusat di `Store`; menggambar tidak menyimpan salinan data engine.
- Tidak ada bahasa markup atau runtime kedua.

## Konsekuensi negatif

- Tampilan tidak otomatis mengikuti kontrol Windows; semuanya diatur di `theme/palette.rs`.
- Fitur OpenType tidak diterapkan, jadi angka tabular memakai turunan font.
- Tata letak mode langsung mudah bertumpuk pada lebar kecil dan perlu diuji.

## Risiko dan mitigasi

| Risiko | Mitigasi |
|---|---|
| GPU atau driver tidak didukung wgpu | Uji pada PC tanpa GPU dan lewat Remote Desktop sebelum `v1.0.0`; pertimbangkan renderer `glow` bila gagal |
| Perubahan API egui | Versi dikunci; pembaruan melalui PR tersendiri |
| Narrator membaca urutan yang membingungkan | Uji manual sebelum rilis; belum dilakukan |

## Cara verifikasi

CI Windows menjalankan fmt, clippy, tes, penggambaran semua layar dalam dua bahasa pada ukuran terkecil, pemeriksaan pure Rust, serta exe hasil paket (`--version`, `--self-check`, buka dan tutup jendela).

## Referensi

- https://github.com/emilk/egui (tag `0.38.1`)
- https://github.com/iced-rs/iced (tag `0.14.0`)
- https://crates.io/crates/gpui
- https://accesskit.dev
