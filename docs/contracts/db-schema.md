# Kontrak Skema Database — `drive-db`

> Kontrak implementasi untuk Master Prompt §11 (database lokal) + §19 (matriks uji).
> Skema hidup di [`rust/crates/drive-db/src/schema.rs`](../../rust/crates/drive-db/src/schema.rs)
> (sumber kebenaran tunggal); dokumen ini peta + jaminan, bukan salinan SQL.

## 1. Jumlah tabel: 23 (22 data + 1 indeks FTS)

Naskah §11.2 berjudul "Normalized 19-Table"; **jumlah TIDAK dikunci pada judul** —
daftar final per butir §11.2 yang dipenuhi:

| # | Tabel | Peran (butir §11.2) |
|---|---|---|
| 1 | `accounts` | akun, `is_premium`, `dc_id`, `is_active` |
| 2 | `sessions` | sesi MTProto per owner (`user`/`bot`), auth key terenkripsi |
| 3 | `storage_channels` | channel penyimpan: rollover, `last_pts`, admin estimasi; +title/about/capacity/used/threshold_pct (v3) |
| 4 | `bot_workers` | worker bot: status, cooldown, rate, counter |
| 5 | `channel_bot_bindings` | relasi channel↔bot + hak admin + revoke tertunda |
| 6 | `folders` | hierarki folder (unik `(group, parent, name)`) |
| 7 | `folder_tombstones` | jejak hapus folder (anti-resurrect, §14.3) |
| 8 | `logical_files` | file logis + flag `is_trashed/hidden/favorite/pinned` |
| 9 | `file_parts` | part fisik per channel (CASCADE ikut file) |
| 10 | `transfer_jobs` | pekerjaan unggah/muat turun |
| 11 | `transfer_part_progress` | **bitmask resume 512 KiB** per part (ADR 0004) |
| 12 | `download_tasks` | unduh eksternal (magnet/URL, resume, checksum) |
| 13 | `download_segments` | segmen paralel per tugas unduh |
| 14 | `backup_rules` | aturan backup berkala |
| 15 | `backup_exclusions` | pola pengecualian per aturan |
| 16 | `backup_records` | riwayat eksekusi backup |
| 17 | `cache_entries` | kategori, ukuran, `last_accessed_ms`, `is_pinned` |
| 18 | `proxies` | proxy (secret disimpan ter-seal) |
| 19 | `pending_deletes` | antrian hapus tertunda (retry) |
| 20 | `sync_state` | checkpoint sinkronisasi per `key` |
| 21 | `app_settings` | preferensi aplikasi `key/value` |
| 22 | `schema_migrations` | framework migrasi (bootstrap, §11.3) |
| 23 | `files_fts` | indeks FTS5 nama file + 5 trigger sinkron |

> `schema_migrations` dihitung sebagai tabel data framework (dibuat bootstrap
> SEBELUM migrasi berjalan). 21 tabel + `schema_migrations` pada migrasi v1;
> `files_fts` + trigger pada migrasi v2 → **23 tabel**; migrasi v3 (v1.0.0) menambah 5 kolom baca-kembali di `storage_channels` (tanpa tabel baru).

## 2. Jaminan yang diuji (acceptance §19)

| Jaminan | Bukti (tes) |
|---|---|
| SQLCipher aktif, `PRAGMA key` kriptografis | `tests/sqlcipher.rs` |
| Kunci salah → `WrongKey` generik (probe pembacaan pertama) | `wrong_key_ditolak` |
| **Nol plaintext** di file utama/WAL/journal/shm | `tanpa_plaintext_pada_file_sampingan` |
| Migrasi versi unik, idempoten, checksum drift, aman crash | `tests/migrations.rs` (5 tes) |
| "Dari versi schema sebelumnya" (upgrade bertahap) | `migrasi_dari_versi_sebelumnya` |
| Isolasi 2 akun (kunci & path berbeda) + anti path traversal | `tests/isolation.rs` |
| FTS konsisten: insert/rename/trash/restore/move/delete; hash tak terindeks; query kotor aman | `tests/fts.rs` (7 tes) |
| **Regresi Issue #81**: pindah 3-part → hapus folder lama → part utuh, folder tetap terhapus (tombstone) | `tests/issue81.rs` |
| Transaksi all-or-nothing (move gagal, add_part gagal, delete_folder atomik) | `tests/transactions.rs` |
| Cache: kuota + LRU deterministik + pinned selamat + `CacheQuotaUnreachable` jujur | `tests/cache.rs` |
| Bitmask resume 512 KiB (set/cek/reset, presisi per blok) | `bitmask_resume_part` |

## 3. Migrasi (§11.3)

- Bootstrap `schema_migrations` (`version, name, checksum, applied_at_ms`).
- **Checksum SHA-256 skrip SQL** — edit migrasi teraplikasi → `MigrationChecksum`.
- Satu transaksi per migrasi + **postcondition** skalar wajib `1`.
- Gagal di tengah → rollback penuh, **tidak ada jejak parsial**.
- Precondition: baris versi sudah ada = dilewati (idempoten, aman crash).
- Versi tercatat yang tidak dikenal build (downgrade) → `MigrationFailed` jujur.
- Migrasi hidup **tidak pernah diedit setelah rilis** (immutable) — perubahan =
  migrasi baru bernomor berikutnya.

## 4. Invariant lintas tabel (ditegakkan kode + tes)

- `file_parts.logical_file_id` → `logical_files.id` **ON DELETE CASCADE**
  (hapus file = part ikut; dibuktikan tes).
- `logical_files.folder_id` → `folders.id` **ON DELETE SET NULL**
  (hapus folder tidak menghapus file; file terdorong + `mtime_ms` diperbarui
  dalam transaksi yang sama dengan pembuatan tombstone).
- `transfer_part_progress` → `transfer_jobs` ON DELETE CASCADE.
- `UNIQUE (logical_file_id, part_index)` — nomor part tak terduplikasi.
- Unik folder/tombstone: `CREATE UNIQUE INDEX … IFNULL(parent_id,'')` —
  **ekspresi dilarang di inline UNIQUE/PRIMARY KEY SQLite**; indeks ekspresi
  terpisah adalah satu-satunya cara yang didukung.
- `channel_bot_bindings (channel_id, bot_id)` unik; FK CASCADE dua arah.

## 5. Pola kunci & isolasi (§11.1, ADR 0003)

- File per akun: `<root>/accounts/<account_id>/index.db`.
- `account_id` wajib `[A-Za-z0-9_-]{1,64}` (ditolak sebelum menyentuh FS).
- Direktori data `0700` (Unix) — pertahanan lapis kedua.
- `PRAGMA key = "x'<hex32>'"` (hex → aman injeksi); WAL, `foreign_keys=ON`,
  `busy_timeout=5000`; `close()` = `wal_checkpoint(TRUNCATE)`.
- Semua query berjalan pada koneksi satu akun — tidak ada jalur lintas-akun.

## 6. Evolusi skema

Perubahan skema = **migrasi baru** (`schema::migrations()`, versi berikutnya),
dengan postcondition sendiri; konsumen (`drive-transfer`, `drive-sync`,
`drive-botpool`, FFI) membaca lewat API `drive-db` — tidak ada SQL mentah di
luar crate ini.
