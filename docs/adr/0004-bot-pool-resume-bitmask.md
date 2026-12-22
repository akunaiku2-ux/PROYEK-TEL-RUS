# ADR 0004 — Bot Pool, Lifecycle Admin Channel, dan Resume Bitmask 512 KiB

- **Status:** accepted
- **Tanggal:** 2026-12-22
- **Pemilik:** AGENT-CORE

## Masalah

Audit teldrive menemukan kegagalan operasional nyata: ghost admin saat bot dihapus (discussion
#566), batas admin 50 per channel, log spam bot banned/revoked, beban RAM >10 bot, dan tidak
ada batas part (issues #649, #664). Audit TeleDrive menemukan upload non-resumable (T3) dan
part stale saat rename (T2). Engine perlu desain pool + resume yang menutup semuanya sejak M2.

## Constraint

- Master Prompt: admin cap **50** lifecycle; bot `<= 2000 MiB`; failover `FLOOD_WAIT` eksplisit;
  resume **bitmask 512 KiB**; chunk planner `2 GiB` bot / `4 GiB` premium; tes wajib §19
  (chaos 5-bot `FLOOD_WAIT_30`, demote trigger, 49/50 & 50/50, `REVOKED` no-spam).
- Skema DB ternormalisasi `logical_files` → `file_parts` (menutup T2/#81).
- Tanpa wrapper klien Telegram; tanpa server eksternal.

## Alternatif yang dipertimbangkan

1. **Pool bot dengan token bucket + promote/demote eksplisit + bitmask 512 KiB** (dipilih).
2. Satu akun saja tanpa bot — kapasitas dan kecepatan terlalu kecil; menutup hanya sebagian
   temuan audit.
3. Resume per-part (512 MiB) ala TeleDrive — kasar; putus di tengah part kehilangan banyak
   data. Bitmask 512 KiB memperbaiki granularitas 1024×.
4. Resume per-byte dengan log — terlalu banyak baris DB; bitmask cukup dan murah.

## Keputusan

### 4.1 Bot pool (`drive-botpool`)

1. **Identitas worker:** token bot disimpan terenkripsi; seleksi round-robin dengan faktor
   beban (least-busy) per operasi (upload/download), terdokumentasi di kode.
2. **Token bucket per bot:** preset rate-limit (`rate-interval`, `rate-burst`) dapat diubah
   via API `set_rate_limit_preset`/`update_bot_rate_limit`.
3. **FloodWait failover:** `FLOOD_WAIT_X` menandai bot dingin selama X detik dan operasi
   dialihkan ke bot sehat berikutnya; tidak pernah mengulang tanpa batas; error tetap typed
   (menutup G4).
4. **Lifecycle admin (menutup G2):** admin counter per channel dengan ambang **49/50**
   (peringatan) dan **50/50** (tolak promote); saat bot dihapus/di-revoke: **demote otomatis**
   (ghost admin dibersihkan), state senyap di DB, notifikasi terstruktur lewat `EngineEvent`
   (bukan log spam).
5. **Batas:** maksimum bot diatur konstanta terdokumentasi + preset (jawaban atas #649);
   bot dengan file `> 2000 MiB` ditolak/di-relokasi sesuai cap (tes §19).
6. **Konsistensi part:** satu file tidak boleh tercampur bot/DC secara diam-diam —
   `file_parts` mencatat worker yang menulis tiap part (audit G7).

### 4.2 Resume bitmask (`drive-transfer`)

1. Bitmask **512 KiB** per file: tiap bit = satu blok 512 KiB yang sudah terverifikasi
   (hash/ukuran) tersimpan di DB.
2. Chunk planner: bagian ≤ **2 GiB** untuk upload via bot, ≤ **4 GiB** untuk premium;
   jumlah part selalu divalidasi terhadap limit Telegram (512 KiB × 4000/8000) sebelum mulai
   (menutup G7).
3. Rollover channel otomatis saat channel penuh (`update_channel_rollover`), state di DB.
4. Setiap selesai blok: tulis bit + ukuran aktual ke DB dalam transaksi — putus di titik mana
   pun hanya mengulang blok yang belum ter-set (crash-safe, §18.1).

## Alasan

- Menutup seluruh temuan audit terkait bot/parts dengan mekanisme yang dapat diuji deterministik
  (chaos test §19).
- Bitmask 512 KiB: ukuran bitmap wajar (2 GiB file = 4096 bit = 512 byte), resume murah,
  tidak butuh jurnal per-byte.

## Konsekuensi positif

- Tidak ada ghost admin; quota 50 selalu akurat; upload dapat dilanjutkan setelah crash/putus.
- Failover FloodWait eksplisit dan teramati lewat event.

## Konsekuensi negatif

- Lebih banyak state DB (tabel pool/worker/bitmap) yang harus konsisten dengan transfer.
- Promote/demote menambah transisi state yang harus diuji (chaos test wajib).

## Risiko

- Demote saat operasi berjalan → mitigasi: transisi lewat state machine `drive-botpool` dengan
  transaksi DB; part yang tertulis tetap tercatat pemiliknya.
- Bitmap tidak sinkron dengan byte tersimpan (mismatch) → mitigasi: verifikasi ukuran+hash
  sebelum menganggap blok selesai (tes drop+resume).

## Rencana migrasi

- M2: skema `file_parts` + pool bot + bitmask; regresi #81 dan chaos test wajib lulus.
- M3: integrasi planner/rollover dengan transfer nyata.

## Bukti atau referensi

- `docs/core-audit.md` §4.1–4.2 (G2, G6, G7, T2, T3) dengan tautan issue/discussion.
- Master Prompt §12, §13, §19 (tes wajib).

## Hubungan dengan kontrak dan milestone

- Kontrak API: `list_bots`, `add_bot_to_channel`, `get_channel_admin_quota`,
  `update_channel_rollover`, `pause/resume_transfer` (lihat `core-api-spec.md`).
- M2/M3 gate CI.
