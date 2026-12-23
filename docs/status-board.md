> Issue induk koordinasi lintas agent (Master Prompt §3.4).
> **JANGAN** menaruh secret, token, nomor telepon, kredensial, atau data sensitif apa pun di issue ini.

## Identitas proyek
- **Repository:** https://github.com/akunaiku2-ux/PROYEK-TEL-RUS
- **Brand (usulan — ADR 0001):** TelRus Drive
- **applicationId (usulan — ADR 0001):** `id.telrus.drive`
- **Library FFI:** `drive_ffi`
- **Tanggal pembaruan terakhir:** 2026-12-23 (M2 kode lengkap di branch sesi, CI hijau, PR M2 menunggu klik Continue)

## Milestone, tag, toolchain
- **Status milestone aktif:** **M2** — keempat crate (`drive-crypto`, `drive-db`, `drive-botpool`, `drive-sync`) implementasi penuh + seluruh acceptance §M2 terpenuhi; **CI Rust + CI FFI Check + CI Android hijau di `2f8ced8`**; **PR M2 `[AGENT-CORE]` menunggu klik Continue sebelum merge** (anti-lock Arena). M1 sudah merged (`ebce108`, PR #19); milestone berikutnya: M3 (transfer/stream)
- **Tag kontrak aktif:** **`core-contract-v0.1.0`** ✅ dibuat pada `af51502` (merge commit CI-green PR #4)
- **Rust toolchain dipin:** **1.100.1** (`rust/rust-toolchain.toml`, ADR 0001), edition 2024, resolver 3

## Status CI
| Workflow | Status | Commit / catatan |
|---|---|---|
| CI Rust (fmt, clippy -D warnings, test --workspace, cargo audit) | ✅ **hijau** | `ebce108` di main; **`2f8ced8` di branch M2 (seluruh crate + tes)** |
| CI FFI Check — `android-arm64-16kb` (16 KB + bindgen .kt; kini juga `-p drive-db`) | ✅ **hijau** | `af51502` di main; **`2f8ced8` branch M2 (SQLCipher bundled lolos ndk)** |
| CI FFI Check — `windows-core-check` (`-p drive-core` + `-p drive-db`, x86_64-pc-windows-msvc) | ✅ **hijau** | `af51502` di main; **`2f8ced8` branch M2 — openssl-src vendored butuh Strawberry Perl + NASM (ADR 0003, langkah CI kini memasangnya)** |
| Temp Gen Lock (51022491721) | ✅ sukses | `rust/Cargo.lock` blob `7bb29cf1…`; `cargo deny check` **LULUS** — workflow sudah dihapus |
| Temp Fmt Diff (51023795834) | ✅ sukses | diff fmt diterapkan — workflow sudah dihapus |

> Catatan proses: log mentah GitHub Actions tidak dapat diunduh dari sandbox AGENT-CORE; setiap workflow mempublikasikan `*-failure-log` sebagai check-run bila gagal. Workflow temporer (probe, gen-lock, fmt-diff) dihapus sebelum merge M0.

## Crate
- **Tersedia (scaffold M0 — 13):** `tl-codegen`, `mtproto-core`, `mtproto-client`, `drive-crypto`, `drive-db`, `drive-botpool`, `drive-sync`, `drive-transfer`, `drive-stream`, `drive-downloader`, `drive-preview`, `drive-core`, `drive-ffi`
- **Sudah terimplementasi (M0 + M1 + M2):** `drive-core` (lifecycle, bus event kapasitas 256, `self_check` jujur v0.1), `drive-ffi` (`core_version` + UniFFI scaffolding), **`tl-codegen`** (parser TL + CRC32 + generator deterministik), **`mtproto-core`** (handshake DH 2048, record layer IGE, RSA, PQ, KDF, SRP-6a, gzip — vektor resmi), **`mtproto-client`** (engine sans-IO + mock loopback TCP: handshake, bad_server_salt, clock resync, FLOOD_WAIT, DC migration), **M2:** **`drive-crypto`** (TDE1 streaming seek O(1), TDKB backup/restore, keyring lifecycle, SHA-256+BLAKE3), **`drive-db`** (SQLCipher `bundled-sqlcipher-vendored-openssl`, migrasi v1+v2 = 23 tabel + FTS5, isolasi per-akun, regresi #81, cache LRU+pin, bitmask 512 KiB), **`drive-botpool`** (13 state, admin cap 50/48-warn, token bucket + skor §12, FLOOD_WAIT failover + jitter), **`drive-sync`** (manifest <1024 tanpa secret, LWW+NTP+tombstone, OwnWrites, snapshot checksum, scanner resume) — sisa crate (transfer/stream/downloader/preview) menyusul M3–M4 dengan target **nol stub** pada v1.0.0.

## Blocker aktif
- Tidak ada.

## Issue handoff terbuka
- Belum ada (dibuka pada M4: `handoff:core-to-ui` / `handoff:ui-to-core`).

## Perubahan kontrak yang sedang diusulkan
- Tidak ada — kontrak v0.1.0 (`docs/contracts/*`) dibekukan bersama PR M0.

## Keputusan yang menunggu persetujuan
- Tidak ada — ADR 0001–0005 sudah ditetapkan oleh AGENT-CORE.

## PR & release/tag relevan
- PR #1 — Step 0 (merged, `0ef2299`)
- PR M0 `[AGENT-CORE]` — merged (`af51502`, PR #4)
- **PR M1 `[AGENT-CORE]` — #19 — MERGED `ebce108`** (acceptance 10/10, 4 workflow hijau)
- **PR M2 `[AGENT-CORE]` — dibuka dari branch sesi, label `agent:core`, CI hijau di `2f8ced8`; merge menunggu klik Continue**
- Tag: `core-contract-v0.1.0` — dibuat setelah PR M0 merge pada commit CI-green
