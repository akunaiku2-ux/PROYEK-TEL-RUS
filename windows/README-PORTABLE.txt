TelRus Drive - portable build for Windows 10/11 (64-bit)
=========================================================

ENGLISH
Extract the whole folder, then run telrus-drive.exe. No installer and no
administrator rights are needed.

Where data is stored
  1. If a file named "portable.mode" or a folder named "data" is next to the
     program, everything is stored in "data" next to the program.
  2. Otherwise it is stored in %APPDATA%\TelRus Drive, with the cache in
     %LOCALAPPDATA%\TelRus Drive\cache.
  Only one of the two is used at a time.

Moving to another PC
  Close the program first, then copy the whole folder. Keys protected by
  Windows (DPAPI) do not open on another PC or for another Windows user.

Checks
  telrus-drive.exe --version
  telrus-drive.exe --self-check     exit code 0 = passed, 1 = failed
  Compare files with SHA256SUMS.txt.

This build is not signed, so Windows SmartScreen may show a warning.
Functions the storage engine does not provide yet are marked as unavailable.

BAHASA INDONESIA
Ekstrak seluruh folder, lalu jalankan telrus-drive.exe. Tidak perlu instalasi
maupun hak administrator.

Lokasi data
  1. Jika ada file "portable.mode" atau folder "data" di samping program,
     semua data disimpan di folder "data" tersebut.
  2. Jika tidak, data disimpan di %APPDATA%\TelRus Drive dan cache di
     %LOCALAPPDATA%\TelRus Drive\cache.
  Hanya salah satu lokasi yang dipakai.

Pindah ke PC lain
  Tutup program, lalu salin seluruh folder. Kunci yang dilindungi Windows
  (DPAPI) tidak dapat dibuka di PC lain atau oleh pengguna Windows lain.

Pemeriksaan
  telrus-drive.exe --version
  telrus-drive.exe --self-check     kode keluar 0 = lolos, 1 = gagal
  Cocokkan file dengan SHA256SUMS.txt.

Build ini belum ditandatangani, jadi Windows SmartScreen dapat menampilkan
peringatan. Fungsi yang belum disediakan engine ditandai belum tersedia.
