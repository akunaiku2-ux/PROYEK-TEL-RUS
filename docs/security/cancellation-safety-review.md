# Review Cancellation Safety (M5 — AGENT-CORE)

- **Acuan:** Master Prompt §9.3 — `select!` ≠ otomatis aman; titik await yang dapat
  dibatalkan tidak boleh meninggalkan state setengah berubah.
- **Tanggal:** 2026-12-23 · **Pemilik:** AGENT-CORE · **Kontrak:** `core-contract-v0.2.0`

## 1. Metode

Meninjau setiap titik `await`/transaksi yang dapat terputus (drop future) pada crate
bertugas I/O: `drive-transfer`, `drive-stream`, `drive-downloader`, `drive-sync`,
`drive-core` (facade), `drive-ffi` (block_on). Invariant yang dijaga:

1. **Transaksi DB** — semua write multi-tabel dalam satu transaksi (`transaction()` …
   `commit()`); drop sebelum commit = rollback SQLite (amannya by construction).
2. **File temp → fsync → rename** — perpindahan file atomik; drop di tengah = file lama utuh.
3. **State mesin transfer** — transisi state divalidasi `can_transition_to`; cancel =
   jalur `Cancelling → Cancelled` eksplisit, bukan drop diam-diam.
4. **Token/queue in-memory** — broadcast/bounded channel; drop receiver aman (tokio).

## 2. Temuan per area

| Area | Titik kritis | Penilaian | Bukti/tes |
|------|--------------|-----------|-----------|
| `drive-db` | `transaction()` pada `add_part`, `move_file`, `move_folder`, migrasi | ✅ Aman — rollback alami bila dibatalkan sebelum `commit()` | `transactions.rs`, `migrations.rs`, `issue81.rs` |
| `drive-transfer` | Mesin state 13 status + PartTracker persist | ✅ Cancel = transisi eksplisit; resume membaca state tersimpan | `resume.rs`, tes state `state.rs` |
| `drive-transfer` zero-scratch | Streaming read→encrypt→upload | ✅ Bounded ring `MAX_RING_BYTES` (4 MiB); tak ada akumulasi seluruh file | `ring.rs`, budget test |
| `drive-stream` | `serve_one` per koneksi | ✅ Koneksi ditutup via `drop` (broken-pipe ditangani, bukan fatal) | `broken_pipe_bukan_fatal` |
| `drive-downloader` | Segmented fetch + validator | ✅ Segmen bertahan di disk sementara; kegagalan = lanjut/resume, bukan state setengah | `downloader.rs` |
| `drive-sync` | Snapshot + OwnWrites | ✅ Snapshot checksum atomik; manifest <1024 tanpa secret | `sync.rs` |
| `drive-core` facade | `initialize`/`shutdown` | ✅ `shutdown` menutup DB via guard; drop tanpa shutdown = handle tetap valid (Mutex guard Drop) | `crash_recovery.rs` |
| `drive-ffi` | `block_on` sinkron di export async | ✅ Future engine dijalankan penuh; panic → `catch_unwind` → `Panic` (state DB tetap konsisten via transaksi) | `lifecycle.rs` |

## 3. Kesimpulan

Tidak ditemukan titik await yang meninggalkan state parsial di luar transaksi/atomik
file. Pola yang dipakai konsisten: **transaksi DB**, **temp-file rename**, **mesin
state tervalidasi**, dan **bounded buffer**. Temuan historis (deadlock pada tes
`broken_pipe` — urutan serve sekuensial) adalah cacat *tes*, bukan engine, dan sudah
diperbaiki (`1f73436`).

## 4. Tindak lanjut

- Pertahankan aturan: setiap write multi-tabel baru WAJIB satu transaksi (ditinjau saat review PR).
- Regression: `crash_recovery.rs` (drop tanpa shutdown → buka ulang) berjalan di CI.
