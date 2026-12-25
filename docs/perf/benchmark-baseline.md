# Benchmark Baseline (M5 — AGENT-CORE)

- **Acuan:** Master Prompt §19.4 · **Tanggal:** 2026-12-23 · **Pemilik:** AGENT-CORE
- **Lingkungan:** GitHub Actions `ubuntu-latest`, **`cargo test` (build debug)**,
  dataset deterministik (buffer pola), tanpa cache hangat antar ukuran.
  Angka mentah: `docs/perf/bench-latest.txt` (dihasilkan langkah CI `temp-bench`,
  workflow dihapus setelah penangkapan — hasil tersimpan di repo).
- **Sifat:** baseline AWAL untuk perbandingan regresi — **bukan** klaim optimasi
  (§19.4: tidak mengklaim peningkatan dari satu run; lingkungan tercatat).

## 1. Angka baseline (run CI `1e1615f`)

| Metrik | Dataset | Hasil (debug) | Catatan |
|--------|---------|---------------|---------|
| BLAKE3 throughput | 1 MiB / 16 MiB | **3244.5 / 3393.4 MB/s** | asm internal blake3; stabil lintas ukuran |
| SHA-256 throughput | 1 MiB / 16 MiB | **52.0 MB/s** | SHA-2 (RustCrypto) tanpa asm — plafon jujur build debug |
| TDE1 encrypt (frame + AES-GCM) | 4 MiB | **4.8 MB/s** | termasuk overhead per-frame — bandingkan dgn blake3 (pemisahan overhead kripto §19.4) |
| TDE1 `seek_plain` rata-rata | 4 offset deterministik | **155.0 ms/seek** | **debug build** — AES-GCM per-frame sangat lambat di debug; pada release diperkirakan ~100× lebih cepat (tes kebenaran seek ada di `tests/tde1.rs`) |
| DB `insert_file` rata-rata | 100 operasi | **654.3 µs/op** | SQLCipher debug, transaksi per op |
| DB `list_folder` | 100 baris | **422.8 µs total** | query tunggal |
| DB FTS search | 100 nama | **435.2 µs** | FTS5,11 hit |

## 2. Metode (reproduksi)

- `cargo test -p drive-crypto -p drive-db --test bench_baseline -- --nocapture`
- Harness: `rust/crates/drive-crypto/tests/bench_baseline.rs`,
  `rust/crates/drive-db/tests/bench_baseline.rs` — baris berformat `BENCH|nama|ukuran|metrik|catatan`.
- Dataset: buffer terisi pola deterministik (bukan acak) — mencegah artefak kompresi.

## 3. Aturan pemakaian

1. **Bandingkan hanya run sejenis** (debug vs debug, runner sama).
2. Regresi = penurunan >20% pada metrik yang sama tanpa perubahan kode terkait.
3. Optimasi throughput wajib diukur ulang **release** sebelum klaim (§19.4:
   “tidak mengklaim peningkatan berdasarkan satu run”).
4. Metrik jaringan (throughput upload/download nyata) di luar cakupan baseline ini —
   memerlukan fixture jaringan stabil/tidak stabil (catatan jujur: belum ada).
