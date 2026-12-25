# Resource Budget — Batas & Pengujian (M5 — AGENT-CORE)

- **Acuan:** Master Prompt §19.2 (bounded resources) · **Kontrak:** `core-contract-v0.2.0`
- **Tanggal:** 2026-12-23 · **Teruji di:** `drive-core/tests/budget.rs` (CI `ci-rust.yml`)

## 1. Tabel batas (konstanta kode → tes)

| Sumber | Konstanta | Nilai | Uji |
|--------|-----------|-------|-----|
| Bus event engine | `EVENT_CHANNEL_CAPACITY` (`drive-core/engine.rs`) | **256** | budget.rs |
| Logger ring | `RING_CAPACITY` (`drive-core/logger.rs`) | **512** baris | budget.rs |
| Stream: koneksi paralel | `MAX_CONCURRENT_STREAMS` | **3** | budget.rs + `metode_ditolak`/503 |
| Stream: head request | `MAX_REQUEST_HEAD_BYTES` | **8 KiB** | budget.rs |
| Stream: header Range | `MAX_RANGE_HEADER_BYTES` | **512 B** | `range.rs` tes |
| Preview: karakter | `MAX_PREVIEW_CHARS` | **8 KiB** | budget.rs |
| Preview: rasio gzip | guard `zip_bomb_rasio_ditolak` | **≤256×** | preview.rs (9 tes) |
| Transfer: ring buffer | `MAX_RING_BYTES` | **4 MiB** (zero-scratch) | budget.rs |
| Transfer: chunk planner | `MAX_CHUNK_BYTES` | 1900 MiB (batas Telegram) | planner tes |
| Transfer: part maks | `MAX_PARTS_REGULAR`/`PREMIUM` | 4000/8000 | budget.rs |
| Transfer: ukuran file | `BOT_MAX_FILE_BYTES` / `PREMIUM_MAX_FILE_BYTES` | 2/4 GiB | budget.rs |
| Sync: manifest | `MANIFEST_MAX_CHARS` | **1024** (tanpa secret) | budget.rs + sync.rs |
| DB: cache default kuota | facade `evict_cache_to_quota` | diuji quota-driven | facade.rs |
| FFI: throttle event | §7 kontrak | **175 ms** antar event | lifecycle.rs |
| DB: id akun | `[A-Za-z0-9_-]`, 1..=64 | guard traversal | drive-db tes |

## 2. Prinsip yang dijaga

1. **Tidak ada buffer tanpa batas** — semua channel/queue memakai kapasitas eksplisit.
2. **Streaming, bukan slurp** — unduhan/unggahan/preview memakai reader terbatas; tak
   ada membaca seluruh file besar ke RAM (`MAX_RING_BYTES` membuktikan).
3. **Backpressure** — bounded ring pada transfer; broadcast event (kapasitas256,
   receiver lambat kehilangan event lama secara terkendali — event terminal memakai
   mekanisme throttling khusus §4 kontrak).
4. **Batas dijaga di kode + dicek di CI** — mengubah konstanta tanpa mengubah tes =
   gagal review.

## 3. Pengukuran (baseline)

Lihat `docs/perf/benchmark-baseline.md` untuk angka throughput/latensi baseline
(dataset & lingkungan tercatat, sesuai §19.4 — bukan klaim satu-run sebagai optimasi).
