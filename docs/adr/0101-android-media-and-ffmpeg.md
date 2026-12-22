# ADR 0101: Pemutar media Android dan FFmpeg

- **Status:** Accepted
- **Tanggal:** 2026-12-22
- **Pemilik:** AGENT-UI

## Masalah

Android perlu memutar video dan audio dari drive tanpa mengunduh seluruh file, tetap `arm64-v8a` saja, dan setiap library native memenuhi alignment 16 KB.

## Batasan

- Sumber media adalah URL loopback bertoken dari engine, atau dokumen pilihan pengguna.
- Tidak ada cleartext selain loopback.
- Lisensi harus jelas dan APK tetap kecil.

## Kandidat

1. Media3 ExoPlayer 1.11.2 dengan dekoder perangkat.
2. Media3 ditambah ekstensi dekoder FFmpeg yang dibangun sendiri.
3. libVLC atau mpv.
4. Hanya pemutar eksternal.

## Kriteria evaluasi

Cakupan format, ukuran, lisensi, alignment 16 KB, beban pemeliharaan, dan kendali atas URL stream.

## Analisis

| Kandidat | Kelebihan | Kekurangan |
|---|---|---|
| Media3 | Apache-2.0, dipelihara Google, tanpa library native tambahan untuk codec | Format mengikuti perangkat |
| Media3 + FFmpeg | Lebih banyak codec audio | Membangun FFmpeg per ABI, kewajiban LGPL/GPL menurut konfigurasi, pemeriksaan alignment, isu paten codec |
| libVLC atau mpv | Cakupan format luas | Library native besar dan lisensi perlu kajian |
| Eksternal saja | Paling sederhana | Tidak memenuhi §14.7 |

## Keputusan

Media3 ExoPlayer tanpa FFmpeg, dengan kontrol Compose buatan sendiri. Format yang tidak didukung perangkat ditawarkan ke pemutar eksternal lewat URL loopback yang berbatas waktu. Gambar memakai dekoder platform, PDF memakai `PdfRenderer`, dan Markdown memakai parser kecil tanpa HTML aktif.

## Konsekuensi positif

- APK uji 3,8 MB dengan empat library native, semuanya sejajar 16 KB.
- Tidak ada kewajiban lisensi FFmpeg.

## Konsekuensi negatif

- Dukungan codec seperti AC-3, DTS atau HEVC berbeda antar perangkat.
- Kontrol pemutar menjadi tanggung jawab proyek ini.

## Risiko dan mitigasi

| Risiko | Mitigasi |
|---|---|
| File umum tidak dapat diputar | Pesan error dan tombol pemutar eksternal; tinjau ulang ADR ini bila sering terjadi |
| Token stream bocor ke aplikasi lain | TTL pendek, hanya `127.0.0.1`, penjelasan sebelum membuka |
| Dokumen besar menghabiskan memori | Batas 1 MiB teks, 64 MiB gambar, 256 MiB PDF |

## Cara verifikasi

Tes memeriksa URL yang diizinkan, batas ukuran dan keamanan Markdown. `check_apk.py` memeriksa ABI dan alignment. Pemutaran nyata belum diuji dan memerlukan perangkat fisik serta fungsi `create_stream_url` dari engine.

## Referensi

- https://developer.android.com/media/media3
- https://developer.android.com/guide/practices/page-sizes
- https://developer.android.com/reference/android/graphics/pdf/PdfRenderer
- https://ffmpeg.org/legal.html
