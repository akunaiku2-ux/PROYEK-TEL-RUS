# Kontrak Manifest & Sinkronisasi — `drive-sync`

> Implementasi Master Prompt §14 + deep §14. Sumber kebenaran, format manifest,
> aturan merge, OwnWrites, snapshot, dan scanner — diuji penuh di
> `rust/crates/drive-sync/tests/sync.rs` + unit modul.

## 1. Sumber kebenaran (§14.1)

| State | Sumber kebenaran | Catatan |
|---|---|---|
| File/folder/metadata perangkat ini | **Database lokal** (`drive-db`) | Selalu paling baru untuk operasi lokal |
| File/folder milik perangkat lain | **Manifest Telegram** (caption) | Dibaca saat sync; diverifikasi field |
| Indeks baca-cepat lintas perangkat | **Snapshot** `drive.index.snapshot` | Cache terverifikasi checksum — bukan kebenaran absolut |
| Pemberitahuan perubahan | **Event update** | Notifikasi saja, bukan kebenaran |
| Penghapusan (delete/move) | **Tombstone** | Mencegah objek lama muncul kembali (§14.3) |

Tidak ada asumsi bahwa satu sumber selalu terbaru — setiap operasi membaca
sumber yang sesuai cakupannya (lokal vs remote) dan menggabungkan lewat §2.

## 2. Manifest (§14.2, deep §14)

- **Caption JSON kompak `< 1024` karakter** per entri (batas diuji ketat).
- Kunci pendek stabil: `v` (schema version), `fid`, `p`, `n`, `m`, `s`, `pc`,
  `pi`, `po`, `ps`, `b3`, `tr`, `hd`, `ts`.
- **Tanpa secret** — validasi aktif menolak pola token bot
  `digits:35char`, label `api_hash=`/`passphrase=`/`auth_key=`/`token=` dengan
  nilai panjang.
- Validasi field: versi dikenal (v1), id/nama tak kosong, angka non-negatif,
  `0 <= pi < pc`, `b3` hex-64 bila ada.
- **E2EE**: caption disegel di lapis transport oleh `drive-crypto`
  (TDE1/Keyring) saat diaktifkan — `drive-sync` tidak pernah menaruh secret
  di dalam manifest.

## 3. Merge & konflik (§14.3)

- **Last-Write-Wins** hanya setelah **normalisasi offset NTP**
  (`ntp_offset_ms`/`normalize_ts`); skew maksimum **5 menit**.
- `|Δ| > skew` → menang yang lebih baru (timestamp ternormalisasi).
- `|Δ| ≤ skew` + payload identik → duplikat (bukan konflik).
- `|Δ| ≤ skew` + payload berbeda → **`ReportConflict` — dilaporkan, tidak
  dihapus diam-diam**.
- **Tombstone** (`delete`/`move`): objek dengan `ts <= deleted_at` diblokir
  hidup kembali; `restore` dengan ts lebih baru diizinkan.

## 4. OwnWrites (§14.4)

- Dedup berbasis **identitas operasi stabil** `(device_id, op_id)` — BUKAN
  kemiripan payload; dua perangkat boleh menulis isi sama tanpa dianggap
  duplikat.
- Update perangkat lain **tidak pernah** diskip oleh registry ini — selalu
  jalur merge LWW.

## 5. Snapshot & recovery (§14.5)

- Header: `version`, `entry_count`, `checksum_hex` (SHA-256 payload),
  `created_at_ms`, `device_id`.
- Rusak/checksum beda → `RecoveryAction::RebuildViaScan` — **state lama
  dipertahankan** sampai snapshot pengganti tervalidasi.
- Versi lebih baru dari build → `TooNew` (jangan timpa state).

## 6. Channel scanner (§14.6)

- Pagination (`msg_id > checkpoint … LIMIT n`), **checkpoint serializable**,
  **rate limit jujur** (`retry_after_ms`), **resume** tanpa pengulangan.
- Provenance per field: `Exact` / `Inferred` / `Unknown` — impor
  `ImportedChannel` tidak pernah mengklaim metadata yang tidak diketahui;
  `Unknown` tidak dihitung sebagai "diimpor".
- **Auto-folder generator**: `Templates/{mime}`, `Backups/{device}/{yyyy}/{mm}`,
  `Downloads/HTTP`, `Downloads/Torrents/{name}` — semua segmen disanitasi
  anti `../` (`sanitize_segment`).

## 7. Pemakaian oleh engine

`drive-core` (M3+) memanggil: baca DB lokal → bila sinkron, ambil caption
remote → `ManifestEntry::from_caption` → `merge_entry` (+ tombstone/OwnWrites)
→ tulis hasil valid ke DB → periodik tulis `SnapshotHeader::from_payload`.
Scanner dijalankan untuk impor histori channel.
