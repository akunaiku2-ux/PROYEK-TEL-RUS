# Sistem desain

Sumber nilai: `app-android/.../ui/theme/Theme.kt` dan `windows/src/theme/palette.rs`. Kedua berkas memakai nilai warna yang sama. Bila dokumen ini berbeda dari kode, kode yang benar.

## Arah

TelRus Drive adalah alat kerja untuk file. Isi layar adalah nama file, status dan angka, sehingga latar dibuat netral dan warna aksen hanya menandai pilihan aktif serta aksi utama. Kartu dipakai untuk benda yang punya aksi sendiri (transfer, bot, channel); daftar file tetap berupa baris.

## Warna

Teks normal minimal 4,5:1 terhadap latarnya. `palette.rs` (Windows) dan `ThemeContrastTest` (Android) menguji peran teks, warna status, dan aksen statis terhadap permukaan setiap tema; warna wallpaper dinamis Android berasal dari sistem.

| Peran | Terang | Gelap | Hitam |
|---|---|---|---|
| Latar | `#FBFCFC` | `#14191B` | `#000000` |
| Permukaan | `#FFFFFF` | `#1B2224` | `#0D1011` |
| Permukaan terangkat | `#F4F6F7` | `#222A2D` | `#161B1D` |
| Teks | `#172124` | `#E6ECED` | `#ECF1F2` |
| Teks sekunder | `#526165` | `#A3B1B5` | `#A3B1B5` |
| Garis tegas | `#6F7D81` | `#82949A` | `#7C8E94` |
| Berhasil | `#276B3C` | `#86D29B` | `#86D29B` |
| Peringatan | `#855200` | `#F0BE6C` | `#F0BE6C` |
| Error | `#B3261E` | `#FFB4AB` | `#FFB4AB` |

| Aksen | Terang | Gelap dan hitam |
|---|---|---|
| Petrol (bawaan) | `#0E5A63` | `#7CC9D2` |
| Karat | `#9A4420` | `#F0A583` |
| Lumut | `#47632A` | `#B1CC8F` |

Tema hitam memakai latar hitam murni, dengan permukaan yang tetap dapat dibedakan. Android 12 ke atas dapat memakai warna wallpaper. Status selalu disertai ikon dan kata, tidak hanya warna.

## Huruf

Plus Jakarta Sans di kedua platform. Judul 600, label 500, isi 400. Angka yang berubah memakai lebar tetap: `tnum` di Android, dan turunan font dengan angka tabular sebagai bawaan di Windows karena egui tidak menerapkan fitur OpenType. Android menerapkan `tnum` pada kapasitas channel, metadata file/penyimpanan, dan komponen pasangan label-nilai.

## Jarak dan bentuk

Android: 4, 8, 12, 16, 24, 32 dp. Windows memakai modul `space`.

| Radius Android | Pemakaian |
|---|---|
| 6 dp | penanda kecil |
| 8 dp | chip, kolom |
| 12 dp | kartu |
| 16 dp | tombol mengambang |
| 24 dp | lembar dan dialog |

## Ikon

Material Symbols Rounded di Android, Lucide di Windows. Ikon tanpa label selalu memiliki nama untuk pembaca layar. Lisensi ada di `NOTICE-UI.md`.

## Gerakan

Android memakai `MotionScheme.standard()`. Bila Kurangi gerakan aktif, atau durasi animasi sistem nol, semua transisi langsung ke keadaan akhir. Tidak ada animasi hias.

## Keadaan layar

| Keadaan | Tampilan |
|---|---|
| Memuat pertama kali | Indikator |
| Memuat ulang | Data lama tetap tampil |
| Kosong | Penjelasan satu kalimat, dan aksi bila ada |
| Gagal | Sebab dan tombol coba lagi; data lama dipertahankan |
| Fungsi belum ada | "Belum tersedia pada versi ini" dan nama fungsi engine |
| Data contoh | Banner pada setiap layar build pratinjau |

Aksi merusak memakai dialog yang menyebut akibatnya, dan tombolnya memakai kata kerja yang sama dengan judul.

## Tata letak

- Android: navigasi bawah pada layar sempit, rel navigasi pada layar lebar. Target sentuh minimal 48 dp, diperiksa di tes.
- Windows: sidebar tetap, bilah atas, isi, panel detail opsional, bilah status. Pada lebar terkecil, tombol turun ke baris berikutnya.

## Komponen Material 3 Expressive

Dipakai: `MaterialExpressiveTheme`, `MotionScheme`, `HorizontalFloatingToolbar`. Kolom kata sandi dan `rememberModalBottomSheetState` masih memakai API yang sudah ditandai usang di material3 1.5.0; keduanya berfungsi dan perlu diganti sebelum API itu dihapus.
