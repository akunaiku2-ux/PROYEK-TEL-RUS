# Inventaris UI

Diperbarui: 2026-12-22. Pemilik: AGENT-UI. Kontrak: `core-ready-v1.0.0`.

Status memakai istilah §28.2. `CI VERIFIED` pada layar berarti status dan logikanya lolos CI; label gateway langsung menyebut operasi engine mana yang benar-benar terhubung. Ini bukan bukti koneksi Telegram atau uji perangkat fisik.
Adapter Android dan Windows di commit kode `bf83ab7` sebelumnya lulus CI Windows, Android, Android arm64 16 KB, Rust, dan `windows-core-check`; perubahan lanjutan setelah commit tersebut memerlukan CI baru. Android kini memetakan metode FFI QR, polling QR, kirim ulang kode, dan pembatalan auth yang tersedia di core. CI hanya membuktikan build/binding dan tes otomatis, bukan Telegram live atau perangkat nyata. Auth tetap eksperimental dan belum diverifikasi live. Jangan masukkan kredensial atau akun nyata. Operasi transfer jaringan tetap tidak tersedia, dan record channel baru hanya disimpan lokal.

## Gerbang penerimaan UI v1.0.0

Status pada 2026-12-22: **BELUM DIVERIFIKASI**. Pengujian perangkat fisik dilewati sesuai instruksi pengguna; status `PHYSICAL DEVICE VERIFIED` tetap tidak diberikan. Tag `core-ready-v1.0.0` tersedia; tag `ui-android-ready-v1.0.0` dan `ui-windows-ready-v1.0.0` belum dibuat. CI hijau membuktikan build/test otomatis saja, bukan kesiapan UI pada perangkat nyata.

| Pemeriksaan | Status | Bukti / tindak lanjut |
|---|---|---|
| CI integrasi adapter pada commit `bf83ab7` | LULUS | CI Rust, FFI Android arm64 16 KB, Android arm64, Windows, dan `windows-core-check` sukses; mencakup generate UniFFI bindings, Rust/Windows tests, Android unit tests/lint, dan paket build. Tidak mencakup auth Telegram live atau uji perangkat. |
| Screenshot Android dan Windows dari CI | BELUM DITINJAU | Artifact dibuat; unduhan untuk inspeksi dari runner ini gagal dengan EOF. Tinjau artifact pada run PR #41 sebelum sign-off visual. |
| Android fisik (arm64, Android 8.0+) | DILEWATI ATAS INSTRUKSI PENGGUNA | Tidak berstatus `PHYSICAL DEVICE VERIFIED`; CI tetap satu-satunya bukti build Android. |
| Windows fisik (Windows 10/11 x64) | DILEWATI ATAS INSTRUKSI PENGGUNA | Tidak berstatus `PHYSICAL DEVICE VERIFIED`; CI tetap satu-satunya bukti build Windows. |
| TalkBack dan Narrator | DILEWATI ATAS INSTRUKSI PENGGUNA | Belum diverifikasi secara manual; jangan membuat klaim kesiapan aksesibilitas. |
| Kesiapan Telegram live | BELUM DIVERIFIKASI | UI mengekspos API setup dan phone/code/2FA, tetapi jalurnya hanya diuji dengan mock, bukan Telegram live/soak. Jangan gunakan akun nyata atau klaim auth/sync siap produksi. |

### Form bukti perangkat (bila pengujian dijalankan kembali)

Instruksi pengguna saat ini melewati pengujian perangkat fisik; daftar ini tidak dijalankan pada pekerjaan sekarang. Bila pengujian diaktifkan kembali, simpan platform/model, versi OS, commit aplikasi, versi APK/ZIP, tester dan tanggal; hasil per alur; hasil TalkBack/Narrator; serta lokasi screenshot/log yang telah disamarkan. Jangan tandai `PHYSICAL DEVICE VERIFIED` tanpa bukti manual. Tag kesiapan UI tetap memerlukan CI, peninjauan artifact, serta keputusan penerimaan rilis yang terdokumentasi.

## Sumber inspirasi

Referensi hanya dipelajari. Tidak ada kode, teks, atau aset yang disalin.

| Referensi | Lisensi | Yang dipelajari | Yang tidak diambil |
|---|---|---|---|
| TeleDrive (Mahmud0808), `10a6ab7` | Apache-2.0 | Cakupan layar dan alur: onboarding, konflik nama, antrean, kunci aplikasi, cadangan kunci | Kode, string, tata letak |
| Orion-Store, `b95912b` | GPL-3.0 | Kesan umum katalog Android native: hierarki permukaan dan ritme jarak | Semua kode, resource, ikon |
| teldrive (tgdrive), `4e7492e` | Tidak ditemukan di root | Konsep pool bot, kesehatan, pemilihan bot | Semua kode; lisensi belum terverifikasi |

## Matriks paritas

"Terhubung" berarti memakai engine asli. Belum ada baris berstatus Ready.

| Fitur | Android | Windows | Kontrak engine | Terhubung |
|---|---|---|---|---|
| 14.1 Onboarding dan API Setup | CI VERIFIED (adapter; no live check) | CI VERIFIED (adapter; no live check) | `set_api_credentials` tersedia, kredensial belum diuji ke Telegram | Sebagian |
| 14.2 Auth Wizard | Adapter Android memetakan phone/code/2FA/QR/resend/cancel; belum CI untuk perubahan ini, no live check | Phone/code/2FA; QR/resend/cancel belum tersedia di gateway Windows | Core/FFI menyediakan operasi auth yang dipetakan Android; Telegram live belum diverifikasi | Sebagian |
| 14.3 Home / Drive Browser | CI VERIFIED (preview) | CI VERIFIED (preview) | Ada, belum diimplementasikan | Belum |
| 14.4 Selection Mode dan File Detail | CI VERIFIED (preview) | CI VERIFIED (preview) | Ada, belum diimplementasikan | Belum |
| 14.5 Unified Transfers dan Downloader | CI VERIFIED (preview) | CI VERIFIED (preview) | Ada, belum diimplementasikan | Belum |
| 14.6 Backup Hub | CI VERIFIED (preview) | CI VERIFIED (preview) | Ada, belum diimplementasikan | Belum |
| 14.7 Media dan Document Previewers | CI VERIFIED (preview) | CI VERIFIED (preview) | Ada, belum diimplementasikan | Belum |
| 14.8 Multi-Account Manager | CI VERIFIED (preview) | CI VERIFIED (preview) | Ada, belum diimplementasikan | Belum |
| 14.9 Multi-Bot Pool Manager | CI VERIFIED (preview) | CI VERIFIED (preview) | Ada, belum diimplementasikan | Belum |
| 14.10 Storage Channels dan Rollover | CI VERIFIED (preview) | CI VERIFIED (preview) | Ada, belum diimplementasikan | Belum |
| 14.11 Encryption Wizard | CI VERIFIED (preview) | CI VERIFIED (preview) | Ada, belum diimplementasikan | Belum |
| 14.12 Trash / Recycle Bin | CI VERIFIED (preview) | CI VERIFIED (preview) | Ada, belum diimplementasikan | Belum |
| 14.13 Offline Files Manager | CI VERIFIED (preview) | CI VERIFIED (preview) | Ada, belum diimplementasikan | Belum |
| 14.14 Storage & Cache Cleaner | CI VERIFIED (preview) | CI VERIFIED (preview) | Ada, belum diimplementasikan | Belum |
| 14.15 Permissions Center | CI VERIFIED (preview) | Tidak berlaku | Tidak perlu | Ya (platform) |
| 14.16 Proxy Manager dan ProxyProbe | CI VERIFIED (preview) | CI VERIFIED (preview) | Ada, belum diimplementasikan | Belum |
| 14.17 Settings, Appearance, Security, Diagnostics | CI VERIFIED (preview) | CI VERIFIED (preview) | Sebagian: `self_check` | Windows: `self_check`, versi |

## Pemetaan kontrak

Alur data sama di kedua platform: layar mengirim `Command` atau `Query`, gateway memanggil engine, reducer mengubah state, layar menggambar ulang.

| Lapisan | Android | Windows |
|---|---|---|
| Antarmuka engine | `core/CoreEngineGateway.kt` | `engine/mod.rs` (`Gateway`) |
| Produksi | `core/UniFFIEngineGateway.kt` | `engine/live.rs` |
| Contoh data, hanya debug | `src/debug/.../PreviewGateway.kt` | `engine/preview.rs`, fitur `preview` |
| Reducer | `core/AppState.kt` | `state/app_state.rs` |
| Teks error | `core/ErrorLocalizer.kt` | `model.rs` dan `strings.psv` |

Setiap `ErrorCode` memiliki kalimat sendiri dalam EN dan ID. `FloodWait` dan `RateLimited` membawa hitung mundur. Bila event terlewat, UI membaca ulang `list_transfers` dan folder.

## Handoff UI → core (riwayat)

Issue handoff berikut sudah ditutup; penutupannya tidak menyiratkan seluruh layar UI telah terhubung atau siap dipakai live:

- [#7](https://github.com/akunaiku2-ux/PROYEK-TEL-RUS/issues/7): ekspor fungsi engine lewat UniFFI (Android).
- [#8](https://github.com/akunaiku2-ux/PROYEK-TEL-RUS/issues/8): kunci database dari DPAPI (Windows).
- [#9](https://github.com/akunaiku2-ux/PROYEK-TEL-RUS/issues/9): nilai yang dapat diubah tetapi tidak dapat dibaca kembali, dan error `Crypto`.
- [#10](https://github.com/akunaiku2-ux/PROYEK-TEL-RUS/issues/10): field opsi unggah, unduhan, torrent, batas kecepatan, dan log.
- [#12](https://github.com/akunaiku2-ux/PROYEK-TEL-RUS/issues/12): implementasi metadata detail dan pemindahan folder pada `drive-core`.

## Batasan umum

- Belum diuji pada perangkat Android fisik, PC Windows pengguna, TalkBack, atau Narrator.
- Status offline Windows dibaca dari `InternetGetConnectedState`. Artinya hanya ada atau tidak ada jaringan, bukan bukti Telegram dapat dijangkau.
- Pada ukuran huruf besar, judul panjang di bilah atas Android mengecil dahulu, lalu dipotong dengan elipsis bila tetap tidak muat.
- Engine tidak menyediakan daftar proses unduhan (`list_download_tasks`) lewat UI terpisah; UI mengharapkan satu daftar gabungan dari gateway.

---

## [14.1] Onboarding dan API Setup

### Tujuan
Memahami produk lalu menyimpan `api_id` dan `api_hash` milik sendiri.

### Platform
- Android: `Route.WELCOME`, `Route.SETUP`, `screens/Onboarding.kt`
- Windows: `Screen::Welcome`, `Screen::Setup`, `ui/onboarding.rs`

### Entry Point
Pembukaan pertama; kemudian dari Tambah akun.

### Komponen
- Penjelasan singkat
- Kolom `api_id` dan `api_hash` dengan tombol tampilkan
- Tautan ke my.telegram.org

### Aksi
- Simpan kredensial
- Buka panduan

### State
- Loading: Tombol simpan nonaktif saat dikirim.
- Empty: Kolom kosong, tanpa nilai contoh.
- Populated: Status tersimpan mengikuti jawaban engine.
- Selection: Tidak berlaku.
- Offline: Banner umum aplikasi. Data terakhir tetap tampil, lalu folder dan transfer dibaca ulang saat jaringan kembali.
- Error: Pesan per kolom tanpa mengulang nilai input; Android dan Windows menampilkan pemberitahuan bila tautan API tidak dapat dibuka.
- Locked: Tidak berlaku.
- FloodWait/Cooldown: Tidak berlaku.

### Validasi
`api_id` bilangan positif; `api_hash` 32 karakter heksadesimal. UI hanya menyatakan format benar, bukan kredensial sah.

### Engine Contract
- API: `set_api_credentials` melalui UniFFI Android dan `drive-core` langsung pada Windows.
- Event: —
- Error: dipetakan lewat `ErrorCode`; `NotImplemented` tampil sebagai belum tersedia.
- Status: method tersedia di core; adapter produksi kini memetakan penyimpanan credential ke DB terenkripsi. Belum diverifikasi dengan login Telegram live.

### Keamanan
`api_hash` dikirim sebagai `Secret` dari UI, disimpan pada DB terenkripsi, tidak dibaca kembali atau ditulis ke log. Gunakan hanya nilai uji; alur login belum diuji dengan Telegram live.

### Aksesibilitas
Setiap kontrol bernama dan minimal 48 dp di Android (diperiksa `ScreensTest`); di Windows kontrol memakai nama AccessKit dan urutan fokus keyboard.

### Test
- Unit dan state: Validasi input (keduanya), redaksi secret, tangkapan layar.
- UI: `ScreensTest` (4 tampilan) dan `ui/tests.rs` (dua bahasa, tema, ukuran terkecil).
- CI pada `bf83ab7` mencakup test/build adapter; validasi kredensial ke Telegram live belum dilakukan.

### Acceptance Criteria
- [x] Layar dan statusnya tergambar dalam EN dan ID.
- [x] Kontrol tanpa fungsi engine nonaktif dan dijelaskan.
- [x] Pemetaan `set_api_credentials` lulus CI build/test adapter Windows dan Android pada `bf83ab7`.
- [ ] Kredensial diverifikasi terhadap Telegram live.
- [ ] Diuji pada perangkat fisik (dilewati atas instruksi pengguna).

### Known Limitations
Penyimpanan credential tidak membuktikan `api_id`/`api_hash` valid; jangan gunakan credential atau akun nyata sebelum live test.

## [14.2] Auth Wizard

### Tujuan
Masuk ke Telegram dengan nomor telepon atau QR.

### Platform
- Android: `Route.SIGN_IN`
- Windows: `Screen::SignIn`

### Entry Point
Setelah API Setup, atau Tambah akun.

### Komponen
- Langkah telepon, kode, kata sandi 2FA dengan peringatan bahwa jalur auth belum diverifikasi terhadap Telegram live.
- Android memetakan QR, kirim ulang, dan pembatalan melalui FFI; Windows gateway live belum menyediakan aksi tersebut dan UI menahannya.

### Aksi
- Simpan API credentials terenkripsi.
- Kirim telepon, kirim kode, dan kirim kata sandi 2FA melalui method core yang tersedia.
- Android: kirim ulang, QR, polling QR, dan batalkan dikirim ke gateway produksi yang memetakan API FFI. Windows: aksi tersebut tetap tidak tersedia dan dinonaktifkan/ditahan oleh gateway.

### State
- Loading: Tombol langkah aktif terkunci.
- Empty: Tidak berlaku.
- Populated: Tidak berlaku.
- Selection: Tidak berlaku.
- Offline: Banner umum aplikasi. Data terakhir tetap tampil, lalu folder dan transfer dibaca ulang saat jaringan kembali.
- Error: Kode atau kata sandi salah: langkah tetap, pesan di kolom.
- Locked: Langkah 2FA hanya muncul bila diminta engine.
- FloodWait/Cooldown: Tombol terkunci sampai waktu dari engine.

### Validasi
Nomor E.164, kode numerik 5–6 digit, dan kata sandi 2FA tidak kosong. Aksi IME `Done` mengirim hanya saat input valid dan method tersedia. Tidak ada timer/klaim kirim ulang karena endpoint resend tidak tersedia.

### Engine Contract
- API: `set_api_credentials`, `start_phone_login`, `submit_login_code`, `submit_2fa_password`.
- Event: `AuthStateChanged` dan `AccountChanged`; event menentukan transisi menunggu kata sandi/authorized.
- Error: dipetakan lewat `ErrorCode`; `AuthPassword` pada submit kode diperlakukan sebagai transisi 2FA, bukan kegagalan; error lain tetap ditampilkan.
- Android FFI adapter memanggil `resend_login_code`, `start_qr_login`, `poll_qr_login`, dan `cancel_auth`; hasil pending/expired/authorized dipetakan ke state UI.
- Windows live gateway belum memetakan resend/QR/poll/cancel, jadi kontrol tersebut tidak boleh dianggap tersedia pada Windows.
- Status: Android adapter mapping masih menunggu CI setelah perubahan ini. Uji otomatis CORE sebelumnya memakai mock; tidak ada live/soak test Telegram pada platform mana pun.

### Keamanan
Peringatan EN/ID melarang memasukkan kredensial/akun nyata selama belum ada live test. Nomor, kode dan kata sandi tidak masuk log; nomor hanya ditampilkan tersamarkan. `api_hash` disimpan terenkripsi dan tidak dibaca kembali. Jangan memasukkan nilai nyata pada build ini.

### Aksesibilitas
Setiap kontrol bernama dan minimal 48 dp di Android (diperiksa `ScreensTest`); di Windows kontrol memakai nama AccessKit dan urutan fokus keyboard. Kesalahan validasi pada kolom autentikasi tersedia sebagai teks pendamping sekaligus properti error semantik untuk pembaca layar. Fokus input berpindah ke kolom kode atau kata sandi ketika langkah tersebut muncul. Pengujian TalkBack/Narrator manual dilewati atas instruksi pengguna.

### Test
- Unit/state: transisi phone/code/2FA, masking nomor, error flood wait, dan event state engine.
- UI Android: `ScreensTest` menguji alur preview, aksi IME, fokus, validasi aksesibilitas, dan QR preview; CI compile menguji binding UniFFI produksi.
- UI Windows: reducer dan gateway menguji pemetaan event serta bahwa hanya method auth yang tersedia yang diiklankan.
- Preview tetap memakai mock; belum ada test auth terhadap akun Telegram nyata.

### Acceptance Criteria
- [x] Layar dan statusnya tergambar dalam EN dan ID.
- [x] Kontrol tanpa fungsi engine nonaktif dan dijelaskan.
- [x] Pemetaan API phone/code/2FA lulus CI build/test adapter Windows dan Android pada `bf83ab7`.
- [ ] Login berhasil dengan Telegram live; tidak diklaim sampai live/soak test selesai.
- [ ] Diuji pada perangkat fisik (dilewati atas instruksi pengguna).

### Known Limitations
Resend, QR, dan cancel belum tersedia. Phone auth hanya diuji oleh CORE terhadap mock; jangan masukkan kredensial atau nomor nyata. Login sukses belum dapat memulai upload, download, atau sync karena adapter transfer belum terhubung.

## [14.3] Home / Drive Browser

### Tujuan
Menemukan dan menata file.

### Platform
- Android: `Route.FILES`, `screens/Files.kt`
- Windows: `Screen::Files`, `ui/files.rs`

### Entry Point
Tab pertama atau item pertama sidebar.

### Komponen
- Pencarian, filter jenis, urutan
- Daftar atau grid, breadcrumb
- Channel tujuan aktif
- Menu tambah

### Aksi
- Unggah file atau folder, folder dan catatan baru
- Unduh dari tautan atau torrent
- Pindai channel

### State
- Loading: Indikator; data lama tetap tampil saat memuat ulang.
- Empty: Folder kosong dan pencarian tanpa hasil dibedakan.
- Populated: Folder selalu di atas pada kedua arah urutan.
- Selection: Lihat 14.4.
- Offline: Android: banner di atas data terakhir. Windows: error muat dengan data terakhir tetap tampil.
- Error: Pesan dan tombol coba lagi, tidak pernah tampil sebagai folder kosong.
- Locked: Drive terkunci menyembunyikan daftar dan menawarkan buka kunci.
- FloodWait/Cooldown: Tidak berlaku.

### Validasi
Nama 1–255 karakter tanpa `/` dan `..`; pencarian maksimal 512 karakter.

### Engine Contract
- API: `list_folder`, `search_files_fts`, `create_folder`, `create_or_update_note`, `enqueue_upload_fd`, `enqueue_upload_path`, `enqueue_folder_upload`
- Event: `FileTreeChanged`
- Error: dipetakan lewat `ErrorCode`; `NotImplemented` tampil sebagai belum tersedia.
- Status kontrak: Tercantum di v0.1.0, belum diimplementasikan engine.

### Keamanan
Dokumen Android dibuka lewat SAF; URI milik aplikasi sendiri ditolak.

### Aksesibilitas
Setiap kontrol bernama dan minimal 48 dp di Android (diperiksa `ScreensTest`); di Windows kontrol memakai nama AccessKit dan urutan fokus keyboard. Label pencarian tetap terlihat saat kolom berisi teks. Dialog nama folder dan catatan memindahkan fokus ke kolom nama saat dibuka.

### Test
- Unit dan state: Urutan, debounce pencarian, jawaban terlambat dibuang, drive terkunci.
- UI: `ScreensTest` (4 tampilan) dan `ui/tests.rs` (dua bahasa, tema, ukuran terkecil).
- Failure path: mode tanpa engine digambar dan diperiksa.

### Acceptance Criteria
- [x] Layar dan statusnya tergambar dalam EN dan ID.
- [x] Kontrol tanpa fungsi engine nonaktif dan dijelaskan.
- [ ] Bekerja dengan engine nyata.
- [ ] Diuji pada perangkat fisik.

### Known Limitations
Kontrak membagi folder menjadi halaman berisi maksimal 200 entri. Saat engine dihubungkan, gateway harus mengambil semua halaman.

## [14.4] Selection Mode dan File Detail

### Tujuan
Bertindak pada satu atau banyak file dan membaca metadatanya.

### Platform
- Android: Bilah mengambang dan `screens/FileSheets.kt`
- Windows: Menu konteks, dialog, panel detail

### Entry Point
Tekan lama atau klik kanan pada file.

### Komponen
- Jumlah terpilih
- Pemilih folder tujuan
- Lembar info

### Aksi
- Pindah, salin, ganti nama, favorit, sematkan offline
- Unduh, bagikan, pemutar eksternal, salin tautan stream
- Pindah ke sampah

### State
- Loading: Tidak berlaku.
- Empty: Tidak berlaku.
- Populated: Tidak berlaku.
- Selection: Jumlah terpilih selalu terlihat; aksi mengikuti jenis file.
- Offline: Banner umum aplikasi. Data terakhir tetap tampil, lalu folder dan transfer dibaca ulang saat jaringan kembali.
- Error: Kegagalan per perintah dilaporkan; daftar tidak diubah lebih dulu.
- Locked: Aksi tidak tersedia.
- FloodWait/Cooldown: Tidak berlaku.

### Validasi
Nama baru divalidasi. Pindah ke sampah meminta konfirmasi. Menu konteks memilih `rename_folder` untuk folder dan `rename_file` untuk berkas.

### Engine Contract
- API: `move_file` (berkas), `move_folder` (folder), `copy_file`, `rename_file`, `rename_folder`, `get_file_detail`, `set_favorite`, `set_offline_pinned`, `enqueue_download_file`, `create_stream_url`, `trash_file`
- Event: `FileTreeChanged`, `StreamTokenCreated`
- Error: dipetakan lewat `ErrorCode`; `NotImplemented` tampil sebagai belum tersedia.
- Status kontrak: Tercantum di v0.1.0, belum diimplementasikan engine.

### Keamanan
Tautan stream hanya loopback, bertoken dan berbatas waktu; UI menjelaskannya sebagai tautan sementara.

### Aksesibilitas
Setiap kontrol bernama dan minimal 48 dp di Android (diperiksa `ScreensTest`); di Windows kontrol memakai nama AccessKit dan urutan fokus keyboard.

### Test
- Unit dan state: Seleksi dan konfirmasi sampah, perutean pindah file/folder ke fungsi kontrak masing-masing, penolakan seleksi campuran, tautan sementara tersalin dari menu Windows, aturan seleksi Explorer, validasi URL pemutar.
- Alur UI: Android memverifikasi pemilihan folder membuka pemilih tujuan dan mengirim `Command.Move(..., folders = true)`, serta menolak seleksi campuran; Windows memverifikasi seleksi folder mengaktifkan alur pindah folder.
- UI: `ScreensTest` (4 tampilan) dan `ui/tests.rs` (dua bahasa, tema, ukuran terkecil).
- Failure path: mode tanpa engine digambar dan diperiksa.

### Acceptance Criteria
- [x] Layar dan statusnya tergambar dalam EN dan ID.
- [x] Kontrol tanpa fungsi engine nonaktif dan dijelaskan.
- [ ] Bekerja dengan engine nyata.
- [ ] Diuji pada perangkat fisik.

### Known Limitations
Kontrak sudah mencantumkan `get_file_detail` dan `move_folder`, tetapi implementasi engine/binding belum tersedia (handoff #12). Info tetap memakai metadata ringkas dari daftar; UI tidak mengklaim ukuran aktual atau daftar part dari API detail. Pindah folder memakai fungsi kontrak `move_folder` yang terpisah dan tetap nonaktif sampai gateway menyediakannya; seleksi campuran file/folder ditolak. Checksum hanya tampil bila engine mengirimnya. Bot pengunggah tidak ada di kontrak. Bagikan ke aplikasi lain hanya ada di Android.

## [14.5] Unified Transfers dan Downloader

### Tujuan
Memantau dan mengendalikan semua transfer.

### Platform
- Android: `Route.TRANSFERS`, `screens/Transfers.kt`
- Windows: `Screen::Transfers`, `ui/transfers.rs`

### Entry Point
Tab kedua, notifikasi, atau tautan magnet dari aplikasi lain.

### Komponen
- Filter sumber: semua, unggahan, unduhan, tautan, torrent
- Progres, ukuran, kecepatan, sisa waktu
- Formulir tautan dan torrent

### Aksi
- Jeda, lanjut, batal, ulangi; jeda dan lanjut semua
- Periksa tautan, baca isi torrent, pilih file
- Atur batas unduhan

### State
- Loading: Data lama tetap tampil.
- Empty: Kosong total dan kosong karena filter dibedakan; hasil filter kosong menyediakan aksi untuk kembali ke semua transfer (Android dan Windows).
- Populated: Status: antre, berjalan, dijeda, selesai, gagal, dibatalkan.
- Selection: Tidak berlaku.
- Offline: Android: banner. Windows: status mengikuti engine saja.
- Error: Alasan ada pada baris transfer.
- Locked: Tidak berlaku.
- FloodWait/Cooldown: Waktu tunggu dari error engine.
- Reconciling: Setelah event terlewat, status menjadi tidak pasti sampai `list_transfers` menjawab.

### Validasi
Hanya http/https publik tanpa kredensial di URL. Magnet wajib memiliki `btih` atau `btmh`. Segmen baru ditawarkan setelah probe menyatakan Range didukung.

### Engine Contract
- API: `list_transfers`, `pause_transfer`, `resume_transfer`, `cancel_transfer`, `retry_transfer`, `pause_all_transfers`, `resume_all_transfers`, `probe_http_url`, `enqueue_http_download`, `inspect_torrent_file`, `inspect_magnet_uri`, `enqueue_torrent_download`, `update_download_speed_limits`
- Event: `Transfer*`, `DownloadTask*`
- Error: dipetakan lewat `ErrorCode`; `NotImplemented` tampil sebagai belum tersedia.
- Status kontrak: Tercantum di v0.1.0, belum diimplementasikan engine.

### Keamanan
Magnet dari luar hanya ditampilkan untuk ditinjau, tidak langsung dimulai.

### Aksesibilitas
Setiap kontrol bernama dan minimal 48 dp di Android (diperiksa `ScreensTest`); di Windows kontrol memakai nama AccessKit dan urutan fokus keyboard.

### Test
- Unit dan state: Filter, jeda/lanjut/batal, pilihan file torrent, event terlambat.
- UI: `ScreensTest` (4 tampilan) dan `ui/tests.rs` (dua bahasa, tema, ukuran terkecil).
- Failure path: mode tanpa engine digambar dan diperiksa.

### Acceptance Criteria
- [x] Layar dan statusnya tergambar dalam EN dan ID.
- [x] Kontrol tanpa fungsi engine nonaktif dan dijelaskan.
- [ ] Bekerja dengan engine nyata.
- [ ] Diuji pada perangkat fisik.

### Known Limitations
Batas unduhan berlaku untuk semua unduhan; batas per unduhan, header kustom, dan kebijakan seeding belum ada di UI. Status menunggu jaringan, menunggu bot, verifikasi dan seeding tidak ada di kontrak.

## [14.6] Backup Hub

### Tujuan
Menyalin folder pilihan secara berkala.

### Platform
- Android: `Route.BACKUP`, `screens/Backup.kt`, `work/Backup.kt`
- Windows: `Screen::Backup`, `ui/backup.rs`, `platform/watcher.rs`

### Entry Point
Tab ketiga atau sidebar.

### Komponen
- Aturan: sumber, tujuan, interval, pengecualian
- Backup terakhir yang berhasil
- Syarat Wi-Fi, pengisian daya, baterai (Android)

### Aksi
- Tambah, ubah, hapus aturan
- Backup sekarang

### State
- Loading: Data lama tetap tampil.
- Empty: Penjelasan dan tombol tambah.
- Populated: Waktu berhasil terakhir, atau belum pernah.
- Selection: Tidak berlaku.
- Offline: Banner umum aplikasi. Data terakhir tetap tampil, lalu folder dan transfer dibaca ulang saat jaringan kembali.
- Error: Sumber yang tidak dapat dibuka dilaporkan.
- Locked: Tidak berlaku.
- FloodWait/Cooldown: Tidak berlaku.

### Validasi
Glob tidak boleh keluar dari folder sumber. Interval dalam jam.

### Engine Contract
- API: `list_backup_rules`, `upsert_backup_rule`, `delete_backup_rule`, `trigger_backup_now`
- Event: `TransferStarted`
- Error: dipetakan lewat `ErrorCode`; `NotImplemented` tampil sebagai belum tersedia.
- Status kontrak: Tercantum di v0.1.0, belum diimplementasikan engine.

### Keamanan
Akses per folder lewat SAF; file sumber tidak pernah dihapus.

### Aksesibilitas
Setiap kontrol bernama dan minimal 48 dp di Android (diperiksa `ScreensTest`); di Windows kontrol memakai nama AccessKit dan urutan fokus keyboard.

### Test
- Unit dan state: Jadwal dan syarat WorkManager, watcher, validasi glob.
- UI: `ScreensTest` (4 tampilan) dan `ui/tests.rs` (dua bahasa, tema, ukuran terkecil).
- Failure path: mode tanpa engine digambar dan diperiksa.

### Acceptance Criteria
- [x] Layar dan statusnya tergambar dalam EN dan ID.
- [x] Kontrol tanpa fungsi engine nonaktif dan dijelaskan.
- [ ] Bekerja dengan engine nyata.
- [ ] Diuji pada perangkat fisik.

### Known Limitations
Isi `BackupRule` belum dirinci di kontrak. Watcher tidak menjanjikan waktu nyata.

## [14.7] Media dan Document Previewers

### Tujuan
Melihat isi tanpa membuka aplikasi lain.

### Platform
- Android: `Route.PREVIEW`, `screens/Preview.kt`, `media/`
- Windows: `Screen::Preview`, `ui/preview.rs`

### Entry Point
Ketuk file.

### Komponen
- Video dan audio (Media3), gambar, PDF, Markdown di Android
- Gambar dan teks di Windows; media lain ke pemutar eksternal

### Aksi
- Putar, geser, perbesar, halaman berikutnya
- Sunting catatan
- Buka di pemutar eksternal

### State
- Loading: Indikator.
- Empty: Tidak berlaku.
- Populated: Isi file.
- Selection: Tidak berlaku.
- Offline: Banner umum aplikasi. Data terakhir tetap tampil, lalu folder dan transfer dibaca ulang saat jaringan kembali.
- Error: Rusak, terlalu besar, atau tidak didukung, masing-masing dengan alasan.
- Locked: Tidak berlaku.
- FloodWait/Cooldown: Tidak berlaku.

### Validasi
Teks 1 MiB, gambar 64 MiB, PDF 256 MiB. Hanya URL stream loopback yang diputar.

### Engine Contract
- API: `create_stream_url`, `read_file_text_preview`, `fetch_decrypted_thumbnail` (Windows), `create_or_update_note`
- Event: `StreamTokenCreated`, `StreamTokenRevoked`
- Error: dipetakan lewat `ErrorCode`; `NotImplemented` tampil sebagai belum tersedia.
- Status kontrak: Tercantum di v0.1.0, belum diimplementasikan engine.

### Keamanan
Tautan Markdown hanya http/https publik; HTML tampil sebagai teks.

### Aksesibilitas
Setiap kontrol bernama dan minimal 48 dp di Android (diperiksa `ScreensTest`); di Windows kontrol memakai nama AccessKit dan urutan fokus keyboard.

### Test
- Unit dan state: Batas pratinjau, keamanan Markdown, URL pemutar.
- UI: `ScreensTest` (4 tampilan) dan `ui/tests.rs` (dua bahasa, tema, ukuran terkecil).
- Failure path: mode tanpa engine digambar dan diperiksa.

### Acceptance Criteria
- [x] Layar dan statusnya tergambar dalam EN dan ID.
- [x] Kontrol tanpa fungsi engine nonaktif dan dijelaskan.
- [ ] Bekerja dengan engine nyata.
- [ ] Diuji pada perangkat fisik.

### Known Limitations
Pemutaran, gestur dan `PdfRenderer` belum diuji pada perangkat fisik.

## [14.8] Multi-Account Manager

### Tujuan
Berpindah dan keluar akun.

### Platform
- Android: `Route.ACCOUNTS`, `screens/Accounts.kt`
- Windows: `Screen::Accounts`, `ui/accounts_bots.rs`

### Entry Point
Ikon akun atau sidebar.

### Komponen
- Akun dengan nomor tersamar
- Penanda akun aktif

### Aksi
- Tambah, pindah, keluar

### State
- Loading: Data lama tetap tampil.
- Empty: Ajakan masuk.
- Populated: Tidak berlaku.
- Selection: Tidak berlaku.
- Offline: Banner umum aplikasi. Data terakhir tetap tampil, lalu folder dan transfer dibaca ulang saat jaringan kembali.
- Error: Pesan dan coba lagi.
- Locked: Tidak berlaku.
- FloodWait/Cooldown: Tidak berlaku.

### Validasi
Keluar meminta konfirmasi. Pindah akun menjelaskan dampak pada transfer.

### Engine Contract
- API: `list_accounts`, `switch_account`, `logout_account`
- Event: `AccountChanged`
- Error: dipetakan lewat `ErrorCode`; `NotImplemented` tampil sebagai belum tersedia.
- Status kontrak: Tercantum di v0.1.0, belum diimplementasikan engine.

### Keamanan
Nomor lengkap tidak pernah ditampilkan.

### Aksesibilitas
Setiap kontrol bernama dan minimal 48 dp di Android (diperiksa `ScreensTest`); di Windows kontrol memakai nama AccessKit dan urutan fokus keyboard.

### Test
- Unit dan state: Pindah akun membuang data akun lama.
- UI: `ScreensTest` (4 tampilan), tombol tambah nonaktif dan menjelaskan alasan tanpa `start_phone`; `ui/tests.rs` (dua bahasa, tema, ukuran terkecil) memastikan aksi tambah tidak berjalan saat fungsi tidak tersedia.
- Failure path: mode tanpa engine digambar dan diperiksa.

### Acceptance Criteria
- [x] Layar dan statusnya tergambar dalam EN dan ID.
- [x] Kontrol tanpa fungsi engine nonaktif dan dijelaskan.
- [ ] Bekerja dengan engine nyata.
- [ ] Diuji pada perangkat fisik.

### Known Limitations
Pembersihan cache saat keluar tidak ditawarkan.

## [14.9] Multi-Bot Pool Manager

### Tujuan
Menjaga bot pengunggah tetap sehat.

### Platform
- Android: `Route.BOTS`, `screens/Bots.kt`
- Windows: `Screen::Bots`, `ui/accounts_bots.rs`

### Entry Point
Menu Lainnya atau sidebar.

### Komponen
- Kuota admin X dari 50
- Kesehatan, waktu tunggu, waktu pemeriksaan
- Preset aktif dari engine

### Aksi
- Tambah, hapus, periksa
- Ubah preset atau laju per bot

### State
- Loading: Data lama tetap tampil.
- Empty: Penjelasan fungsi bot.
- Populated: Tidak berlaku.
- Selection: Tidak berlaku.
- Offline: Banner umum aplikasi. Data terakhir tetap tampil, lalu folder dan transfer dibaca ulang saat jaringan kembali.
- Error: Pesan dan coba lagi.
- Locked: Tidak berlaku.
- FloodWait/Cooldown: Sisa waktu per bot; token yang dicabut tidak tertutup oleh waktu tunggu.

### Validasi
Peringatan mulai 48, penambahan diblokir pada 50. Interval 10–10.000 ms, burst 1–1000.

### Engine Contract
- Core API: `list_bots`, `bot_add`, `bot_remove`, `update_bot_rate_limit`, `get_settings`; UI currently wires only list and rate update.
- Planned product operations (not yet exposed by core): channel-scoped bot add/remove, health checks, admin quota, and rate presets.
- Event: `BotPoolChanged`, `BotPromoted`, `BotDemoted`, `AdminQuotaWarning`
- Error: dipetakan lewat `ErrorCode`; `NotImplemented` tampil sebagai belum tersedia.
- Status kontrak: v1.0.0. Live gateway mengimplementasikan `list_bots` dan `update_bot_rate_limit`; operasi tambah/hapus/periksa, kuota, dan preset tetap belum tersedia di adapter UI.

### Keamanan
Token hanya dikirim, tidak pernah ditampilkan lagi.

### Aksesibilitas
Setiap kontrol bernama dan minimal 48 dp di Android (diperiksa `ScreensTest`); di Windows kontrol memakai nama AccessKit dan urutan fokus keyboard.

### Test
- Unit dan state: Kuota 48/49/50, waktu tunggu, preset dari engine.
- UI: `ScreensTest` (4 tampilan) dan `ui/tests.rs` (dua bahasa, tema, ukuran terkecil).
- Failure path: mode tanpa engine digambar dan diperiksa.

### Acceptance Criteria
- [x] Layar dan statusnya tergambar dalam EN dan ID.
- [x] Kontrol tanpa fungsi engine nonaktif dan dijelaskan.
- [ ] Bekerja dengan engine nyata.
- [ ] Diuji pada perangkat fisik.

### Known Limitations
Bot berasal dari pool in-memory engine; adapter UI hanya membaca daftar dan menyimpan batas laju. Tambah/hapus/health check belum terhubung. Username boleh tidak tersedia; layar menampilkan ID bot tanpa menyamarkannya sebagai username. Status core yang lebih rinci diringkas ke kategori UI; uji Telegram langsung belum dilakukan.

## [14.10] Storage Channels dan Rollover

### Tujuan
Memilih tempat penyimpanan.

### Platform
- Android: `Route.CHANNELS`, `screens/Channels.kt`
- Windows: `Screen::Channels`, `ui/channels_sync.rs`

### Entry Point
Menu Lainnya, sidebar, atau baris channel aktif.

### Komponen
- Channel, penanda utama, pemakaian
- Sinkronisasi terakhir
- Sinkronisasi indeks otomatis

### Aksi
- Buat, jadikan utama, atur pergantian otomatis
- Sinkronkan, pindai dan impor

### State
- Loading: Data lama tetap tampil.
- Empty: Ajakan membuat channel.
- Populated: Hasil pindai: ditemukan, diimpor, dilewati, gagal.
- Selection: Tidak berlaku.
- Offline: Banner umum aplikasi. Data terakhir tetap tampil, lalu folder dan transfer dibaca ulang saat jaringan kembali.
- Error: Pesan dan coba lagi.
- Locked: Tidak berlaku.
- FloodWait/Cooldown: Tidak berlaku.

### Validasi
Judul 1–128 karakter. Ambang 50–95%. Mengganti channel utama meminta konfirmasi.

### Engine Contract
- API: `list_channels`, `create_storage_channel`, `set_primary_channel`, `update_channel_rollover`, `sync_channel_now`, `scan_and_import_channel`, `get_settings`, `update_settings`
- Event: `ChannelChanged`, `RolloverOccurred`, `Sync*`
- Error: dipetakan lewat `ErrorCode`; `NotImplemented` tampil sebagai belum tersedia.
- Status kontrak: v1.0.0. Live gateway mengimplementasikan daftar, pembuatan record lokal, channel utama, dan rollover. Sync/scan Telegram serta pengaturan sync otomatis masih belum tersedia.

### Keamanan
Channel dibuat privat.

### Aksesibilitas
Setiap kontrol bernama dan minimal 48 dp di Android (diperiksa `ScreensTest`); di Windows kontrol memakai nama AccessKit dan urutan fokus keyboard.

### Test
- Unit dan state: Pengaturan engine dibaca ulang setelah diubah.
- UI: `ScreensTest` (4 tampilan) dan `ui/tests.rs` (dua bahasa, tema, ukuran terkecil).
- Failure path: mode tanpa engine digambar dan diperiksa.

### Acceptance Criteria
- [x] Layar dan statusnya tergambar dalam EN dan ID.
- [x] Kontrol tanpa fungsi engine nonaktif dan dijelaskan.
- [ ] Bekerja dengan engine nyata.
- [ ] Diuji pada perangkat fisik.

### Known Limitations
Record channel dibuat lokal dan tidak membuat channel Telegram. Transport sinkronisasi/pemindaian belum terhubung. Core DTO tidak membawa waktu sinkronisasi terakhir, sehingga layar menampilkan "belum disinkronkan".

## [14.11] Encryption Wizard

### Tujuan
Mengaktifkan dan memulihkan enkripsi drive.

### Platform
- Android: `Route.ENCRYPTION`, `screens/Encryption.kt`
- Windows: `Screen::Encryption`, `ui/crypto_wizard.rs`

### Entry Point
Menu Lainnya atau sidebar.

### Komponen
- Status dari engine
- Formulir passphrase dengan petunjuk mutu
- Peringatan kehilangan passphrase

### Aksi
- Aktifkan, kunci, buka
- Cadangkan dan pulihkan kunci
- Ganti passphrase

### State
- Loading: Status belum diklaim.
- Empty: Tidak berlaku.
- Populated: Aktif/nonaktif, terkunci/terbuka, cadangan ada/tidak.
- Selection: Tidak berlaku.
- Offline: Banner umum aplikasi. Data terakhir tetap tampil, lalu folder dan transfer dibaca ulang saat jaringan kembali.
- Error: Passphrase salah atau kunci tidak tersedia dibedakan.
- Locked: Hanya buka kunci dan pulihkan yang tersedia.
- FloodWait/Cooldown: Tidak berlaku.

### Validasi
Passphrase minimal 12 karakter; panjang saja tidak disebut kuat.

### Engine Contract
- API: `get_encryption_status`, `enable_drive_encryption`, `unlock_drive`, `lock_drive`, `create_key_backup`, `restore_key_backup`, `change_passphrase`
- Event: `EncryptionStateChanged`, `KeyBackupCreated`, `KeyBackupRestored`
- Error: dipetakan lewat `ErrorCode`; `NotImplemented` tampil sebagai belum tersedia.
- Status kontrak: Tercantum di v0.1.0, belum diimplementasikan engine.

### Keamanan
Passphrase bertipe `Secret`, tidak disimpan.

### Aksesibilitas
Setiap kontrol bernama dan minimal 48 dp di Android (diperiksa `ScreensTest`); di Windows kontrol memakai nama AccessKit dan urutan fokus keyboard.

### Test
- Unit dan state: Batas passphrase, status dari engine.
- UI: `ScreensTest` (4 tampilan) dan `ui/tests.rs` (dua bahasa, tema, ukuran terkecil).
- Failure path: mode tanpa engine digambar dan diperiksa.

### Acceptance Criteria
- [x] Layar dan statusnya tergambar dalam EN dan ID.
- [x] Kontrol tanpa fungsi engine nonaktif dan dijelaskan.
- [ ] Bekerja dengan engine nyata.
- [ ] Diuji pada perangkat fisik.

### Known Limitations
Kontrak menyebut error `Crypto` yang tidak ada di `DriveError`.

## [14.12] Trash / Recycle Bin

### Tujuan
Memulihkan atau menghapus permanen.

### Platform
- Android: `Route.TRASH`, `screens/Stored.kt`
- Windows: `Screen::Trash`

### Entry Point
Menu Lainnya atau sidebar.

### Komponen
- Daftar file terhapus

### Aksi
- Pulihkan
- Hapus permanen
- Kosongkan

### State
- Loading: Data lama tetap tampil.
- Empty: Penjelasan singkat.
- Populated: Tidak berlaku.
- Selection: Pulihkan atau hapus beberapa sekaligus.
- Offline: Banner umum aplikasi. Data terakhir tetap tampil, lalu folder dan transfer dibaca ulang saat jaringan kembali.
- Error: Pesan dan coba lagi.
- Locked: Tidak berlaku.
- FloodWait/Cooldown: Tidak berlaku.

### Validasi
Penghapusan permanen meminta konfirmasi dan menyebut pesan Telegram ikut dihapus.

### Engine Contract
- API: `list_trash`, `restore_file`, `delete_file_permanently`, `empty_trash`
- Event: `FileTreeChanged`
- Error: dipetakan lewat `ErrorCode`; `NotImplemented` tampil sebagai belum tersedia.
- Status kontrak: Tercantum di v0.1.0, belum diimplementasikan engine.

### Keamanan
Aksi tidak dapat dibatalkan dijelaskan.

### Aksesibilitas
Setiap kontrol bernama dan minimal 48 dp di Android (diperiksa `ScreensTest`); di Windows kontrol memakai nama AccessKit dan urutan fokus keyboard.

### Test
- Unit dan state: Konfirmasi, muat ulang setelah pemulihan.
- UI: `ScreensTest` (4 tampilan) dan `ui/tests.rs` (dua bahasa, tema, ukuran terkecil).
- Failure path: mode tanpa engine digambar dan diperiksa.

### Acceptance Criteria
- [x] Layar dan statusnya tergambar dalam EN dan ID.
- [x] Kontrol tanpa fungsi engine nonaktif dan dijelaskan.
- [ ] Bekerja dengan engine nyata.
- [ ] Diuji pada perangkat fisik.

### Known Limitations
Kedaluwarsa otomatis tidak ada di kontrak, jadi tidak ditampilkan.

## [14.13] Offline Files Manager

### Tujuan
Mengelola salinan lokal.

### Platform
- Android: `Route.OFFLINE`, `screens/Stored.kt`
- Windows: `Screen::Offline`

### Entry Point
Menu Lainnya atau sidebar.

### Komponen
- Daftar tersemat, ukuran, total

### Aksi
- Lepas sematan

### State
- Loading: Data lama tetap tampil.
- Empty: Cara menyematkan file.
- Populated: Tidak berlaku.
- Selection: Tidak berlaku.
- Offline: Banner umum aplikasi. Data terakhir tetap tampil, lalu folder dan transfer dibaca ulang saat jaringan kembali.
- Error: Pesan dan coba lagi.
- Locked: Tidak berlaku.
- FloodWait/Cooldown: Tidak berlaku.

### Validasi
Melepas sematan menjelaskan bahwa salinan lokal dapat dihapus.

### Engine Contract
- API: `list_offline_files`, `set_offline_pinned`
- Event: `FileTreeChanged`
- Error: dipetakan lewat `ErrorCode`; `NotImplemented` tampil sebagai belum tersedia.
- Status kontrak: Tercantum di v0.1.0, belum diimplementasikan engine.

### Keamanan
Tidak ada data rahasia di layar ini.

### Aksesibilitas
Setiap kontrol bernama dan minimal 48 dp di Android (diperiksa `ScreensTest`); di Windows kontrol memakai nama AccessKit dan urutan fokus keyboard.

### Test
- Unit dan state: Pembersihan cache tidak menyentuh sematan.
- UI: `ScreensTest` (4 tampilan) dan `ui/tests.rs` (dua bahasa, tema, ukuran terkecil).
- Failure path: mode tanpa engine digambar dan diperiksa.

### Acceptance Criteria
- [x] Layar dan statusnya tergambar dalam EN dan ID.
- [x] Kontrol tanpa fungsi engine nonaktif dan dijelaskan.
- [ ] Bekerja dengan engine nyata.
- [ ] Diuji pada perangkat fisik.

### Known Limitations
Status sinkronisasi per file tidak ada di kontrak.

## [14.14] Storage & Cache Cleaner

### Tujuan
Mengosongkan ruang tanpa kehilangan data.

### Platform
- Android: `Route.STORAGE`, `screens/Stored.kt`
- Windows: `Screen::Storage`, `ui/cleaner.rs`

### Entry Point
Menu Lainnya atau sidebar.

### Komponen
- Ukuran per kategori dan waktu ukur
- Batas cache

### Aksi
- Bersihkan per kategori atau semua
- Ubah batas cache

### State
- Loading: Data lama tetap tampil.
- Empty: Tidak berlaku.
- Populated: Ukuran dibaca ulang setelah dibersihkan.
- Selection: Tidak berlaku.
- Offline: Banner umum aplikasi. Data terakhir tetap tampil, lalu folder dan transfer dibaca ulang saat jaringan kembali.
- Error: Ukuran lama tetap.
- Locked: Tidak berlaku.
- FloodWait/Cooldown: Tidak berlaku.

### Validasi
Batas cache minimal 64 MiB. Pembersihan meminta konfirmasi.

### Engine Contract
- API: `get_storage_breakdown`, `clear_cache_category`, `clear_all_non_pinned_cache`, `set_cache_quota_bytes`
- Event: `CacheCleared`
- Error: dipetakan lewat `ErrorCode`; `NotImplemented` tampil sebagai belum tersedia.
- Status kontrak: Tercantum di v0.1.0, belum diimplementasikan engine.

### Keamanan
Sesi, kunci, indeks dan file offline tidak disentuh.

### Aksesibilitas
Setiap kontrol bernama dan minimal 48 dp di Android (diperiksa `ScreensTest`); di Windows kontrol memakai nama AccessKit dan urutan fokus keyboard.

### Test
- Unit dan state: Pembersihan per kategori, kegagalan.
- UI: `ScreensTest` (4 tampilan) dan `ui/tests.rs` (dua bahasa, tema, ukuran terkecil).
- Failure path: mode tanpa engine digambar dan diperiksa.

### Acceptance Criteria
- [x] Layar dan statusnya tergambar dalam EN dan ID.
- [x] Kontrol tanpa fungsi engine nonaktif dan dijelaskan.
- [ ] Bekerja dengan engine nyata.
- [ ] Diuji pada perangkat fisik.

### Known Limitations
Tidak ada selain batasan umum.

## [14.15] Permissions Center

### Tujuan
Memahami dan mengubah izin.

### Platform
- Android: `Route.PERMISSIONS`, `screens/System.kt`
- Windows: Tidak berlaku: Windows tidak memakai izin serupa.

### Entry Point
Menu Lainnya.

### Komponen
- Media, folder SAF, notifikasi, baterai, biometrik
- Status, alasan, akibat bila ditolak

### Aksi
- Izinkan
- Buka pengaturan sistem

### State
- Loading: Tidak berlaku.
- Empty: Tidak berlaku.
- Populated: Diizinkan, sebagian, ditolak, atau tidak diperlukan.
- Selection: Tidak berlaku.
- Offline: Tidak berlaku.
- Error: Izin ditolak: jalur pengganti dijelaskan.
- Locked: Tidak berlaku.
- FloodWait/Cooldown: Tidak berlaku.

### Validasi
Status dibaca ulang saat aplikasi kembali aktif.

### Engine Contract
- API: Tidak ada
- Event: —
- Error: —
- Status kontrak: Tidak memerlukan engine.

### Keamanan
Tidak meminta akses semua file.

### Aksesibilitas
Setiap kontrol bernama dan minimal 48 dp di Android (diperiksa `ScreensTest`); di Windows kontrol memakai nama AccessKit dan urutan fokus keyboard.

### Test
- Unit dan state: Ditolak, sebagian, penuh; API 28 dan 36.
- UI: `ScreensTest` (4 tampilan).
- Failure path: mode tanpa engine digambar dan diperiksa.

### Acceptance Criteria
- [x] Layar dan statusnya tergambar dalam EN dan ID.
- [x] Status izin dibaca dari sistem.
- [ ] Diuji pada beberapa OEM.
- [ ] Diuji pada perangkat fisik.

### Known Limitations
Perilaku penghemat baterai tiap OEM belum diuji.

## [14.16] Proxy Manager dan ProxyProbe

### Tujuan
Terhubung lewat proxy.

### Platform
- Android: `Route.PROXY`, `screens/System.kt`
- Windows: `Screen::Proxy`, `ui/settings.rs`

### Entry Point
Menu Lainnya atau sidebar.

### Komponen
- Daftar proxy, penanda aktif, hasil uji dan waktunya

### Aksi
- Tambah, ubah, hapus, aktifkan, uji

### State
- Loading: Data lama tetap tampil.
- Empty: Penjelasan singkat.
- Populated: Tidak berlaku.
- Selection: Tidak berlaku.
- Offline: Banner umum aplikasi. Data terakhir tetap tampil, lalu folder dan transfer dibaca ulang saat jaringan kembali.
- Error: Gagal uji dibedakan dari gagal memuat.
- Locked: Tidak berlaku.
- FloodWait/Cooldown: Tidak berlaku.

### Validasi
Host tanpa skema; port 1–65535; MTProto wajib memiliki secret.

### Engine Contract
- API: `list_proxies`, `upsert_proxy`, `delete_proxy`, `set_active_proxy`, `probe_proxy`
- Event: —
- Error: dipetakan lewat `ErrorCode`; `NotImplemented` tampil sebagai belum tersedia.
- Status kontrak: Tercantum di v0.1.0, belum diimplementasikan engine.

### Keamanan
Kredensial tidak pernah dibaca kembali dari engine.

### Aksesibilitas
Setiap kontrol bernama dan minimal 48 dp di Android (diperiksa `ScreensTest`); di Windows kontrol memakai nama AccessKit dan urutan fokus keyboard.

### Test
- Unit dan state: Port mustahil ditolak.
- UI: `ScreensTest` (4 tampilan) dan `ui/tests.rs` (dua bahasa, tema, ukuran terkecil).
- Failure path: mode tanpa engine digambar dan diperiksa.

### Acceptance Criteria
- [x] Layar dan statusnya tergambar dalam EN dan ID.
- [x] Kontrol tanpa fungsi engine nonaktif dan dijelaskan.
- [ ] Bekerja dengan engine nyata.
- [ ] Diuji pada perangkat fisik.

### Known Limitations
Latensi hanya satu pengukuran, bukan jaminan kecepatan.

## [14.17] Settings, Appearance, Security, Diagnostics

### Tujuan
Menyesuaikan aplikasi dan memeriksa keadaannya.

### Platform
- Android: `Route.SETTINGS`, `Route.DIAGNOSTICS`, `Route.LICENSES`
- Windows: `Screen::Settings`, `Screen::Diagnostics`

### Entry Point
Menu Lainnya atau sidebar.

### Komponen
- Tema, aksen, bahasa, gerakan
- Kunci aplikasi dan blokir tangkapan layar (Android)
- Versi, status engine, log aplikasi dan log engine

### Aksi
- Ekspor dan impor pengaturan terenkripsi
- Pemeriksaan mandiri, salin laporan

### State
- Loading: Tidak berlaku.
- Empty: Tidak berlaku.
- Populated: Nilai yang tampil adalah nilai tersimpan; Android menjelaskan bahwa aksen terkunci selama warna wallpaper aktif.
- Selection: Tidak berlaku.
- Offline: Banner umum aplikasi. Data terakhir tetap tampil, lalu folder dan transfer dibaca ulang saat jaringan kembali.
- Error: File pengaturan rusak: kembali ke bawaan, file lama disisihkan (Windows).
- Locked: Tidak berlaku.
- FloodWait/Cooldown: Tidak berlaku.

### Validasi
Ekspor memerlukan passphrase minimal 12 karakter.

### Engine Contract
- API: `self_check`, `get_redacted_logs`, `export_encrypted_config`, `import_encrypted_config`
- Event: —
- Error: dipetakan lewat `ErrorCode`; `NotImplemented` tampil sebagai belum tersedia.
- Status kontrak: `self_check` tersedia di Rust (Windows); lainnya belum diimplementasikan.

### Keamanan
Log hanya berisi nama fungsi dan kode error.

### Aksesibilitas
Setiap kontrol bernama dan minimal 48 dp di Android (diperiksa `ScreensTest`); di Windows kontrol memakai nama AccessKit dan urutan fokus keyboard.

### Test
- Unit dan state: Setelan bertahan setelah dimulai ulang, redaksi log, kunci aplikasi.
- UI: `ScreensTest` (4 tampilan) dan `ui/tests.rs` (dua bahasa, tema, ukuran terkecil).
- Failure path: mode tanpa engine digambar dan diperiksa.

### Acceptance Criteria
- [x] Layar dan statusnya tergambar dalam EN dan ID.
- [x] Kontrol tanpa fungsi engine nonaktif dan dijelaskan.
- [ ] Bekerja dengan engine nyata.
- [ ] Diuji pada perangkat fisik.

### Known Limitations
Ukuran bagian dan nama bagian acak tidak ada di kontrak, jadi tidak ditampilkan.
