> Issue induk koordinasi lintas agent (Master Prompt §3.4).
> **JANGAN** menaruh secret, token, nomor telepon, kredensial, atau data sensitif apa pun di issue ini.

## Identitas proyek
- **Repository:** https://github.com/akunaiku2-ux/PROYEK-TEL-RUS
- **Brand (usulan — ADR 0001):** TelRus Drive
- **applicationId (usulan — ADR 0001):** `id.telrus.drive`
- **Library FFI:** `drive_ffi`
- **Tanggal pembaruan terakhir:** 2026-12-25 (**M6 SELESAI — rilis `core-ready-v1.0.0`: kontrak v1.0.0, issue #9 tuntas, handoff final #36**; PR M6 menunggu klik Continue)

## Milestone, tag, toolchain
- **Status milestone aktif:** **M7 SELESAI (inti)** — transport MTProto ke DC (`DcDriver`, restore sesi) + auth telepon/kode/2FA nyata di `drive-core` terverifikasi mock loopback (CI hijau semua job CORE); QR login + live/soak menunggu kredensial user (tercatat #38). **M6 SELESAI — `core-ready-v1.0.0`** — acceptance M6: M0–M5 diterima & merged; tag `core-ready-v1.0.0` pada commit merge terverifikasi CI; release notes `CHANGELOG.md`; laporan akhir `docs/final-report-core-v1.0.0.md` (§26.2); handoff final **#36**; batasan/soak-test jujur (transport DC belum tersambung). Kode M6: DB v3, baca-kembali #9 **tuntas**, 5 method FFI baru (22 total), crate **1.0.0**, kontrak **v1.0.0**. M5 SELESAI — acceptance M5 (MP1431–1446): self-audit `docs/security/security-self-audit.md` (10 ancaman), dependency audit CI hijau (ringbuf dipatch), **fuzz smoke5 target** (TL/range/preview/manifest/torrent, deterministik ≤2 dtk), **benchmark baseline** `docs/perf/benchmark-baseline.md` + `bench-latest.txt` (angka dari CI), **budget test3 suite** (`docs/security/resource-budget.md`), **cancellation review** `docs/security/cancellation-safety-review.md`, **crash recovery test** (drop tanpa shutdown → reopen), **compat matrix** `docs/reference/compatibility-matrix.md`, **nol stub** (grep0), CI hijau `5b12754`. M4 SELESAI — handoff `handoff:ui-to-core` #7/#8/#10/#12 **DITUTUP** (bukti CI `46c47bb`), #9 sebagian + sisa jujur untuk M5; kontrak naik **`core-contract-v0.2.0`** (additive §6.5: field opsi §5.1, `ErrorCode::Crypto` sinkron, `get_file_detail`/`move_file`/`move_folder` + `PartInfo`); blocker windows tetap **#33**; event/error mapping konsisten di3 lapis (core/ffi/dokumen). M3 SELESAI — crate `drive-transfer` (13-state resumable, rollover, zero-scratch), `drive-stream` (HTTP Range + TDE1 seek + token 403/404), `drive-downloader` (HTTP resume+validator + torrent offline-safe), `drive-preview` (gzip/XML/bomb/path guards), facade `drive-core` (EngineHandle7 method), `drive-ffi` UniFFI penuh (14 exported, panic boundary, Weak self_check) — **acceptance M3 (MP1400–1418) =14/14**; **CI Rust + FFI Check + Android hijau di `464438e`** (fmt0diff, clippy -D, test workspace penuh, audit lolos via patch `librqbit-utp` git-rev RUSTSEC-2026-0293). Satu-satunya job merah = `windows` (2 tes baseline AGENT-UI basi — **handoff issue #33**, di luar area CORE). M1–M5 sudah merged (`ebce108`, `fcc3bc9`, `801cbf1`, `ee2e81c`, `9fd7e88`). **PR M6 menunggu klik Continue sebelum merge** (anti-lock); setelah merge: tag `core-ready-v1.0.0` + verifikasi CI commit tag
- **Tag kontrak aktif:** **`core-ready-v1.0.0`** (M6 — commit merge terverifikasi CI; sebelumnya `core-contract-v0.2.0` di `ee2e81c`, `core-contract-v0.1.0` di `af51502`)
- **Rust toolchain dipin:** **1.100.1** (`rust/rust-toolchain.toml`, ADR 0001), edition 2024, resolver 3

## Status CI
| Workflow | Status | Commit / catatan |
|---|---|---|
| CI Rust (fmt, clippy -D warnings, test --workspace, cargo audit) | ✅ **hijau** | `ebce108` di main; **`464438e` branch M3 — workspace penuh lulus + audit RUSTSEC-2026-0293 teratasi (patch utp git-rev, ringbuf>=0.5.2)** |
| CI FFI Check — `android-arm64-16kb` (16 KB + bindgen .kt; kini juga `-p drive-db`) | ✅ **hijau** | `af51502` di main; **`464438e` branch M3 — bindgen .kt drive-ffi penuh; Cleaner/reachabilityFence teratasi `uniffi.toml` (`android_cleaner`+`java_8_compatible`)** |
| CI FFI Check — `windows-core-check` (`-p drive-core` + `-p drive-db`, x86_64-pc-windows-msvc) | ✅ **hijau** | `af51502` di main; **`464438e` branch M3 (windows msvc penuh juga lulus clippy+test)** |
| CI Windows (`windows` — konsumen GUI, milik AGENT-UI) | ⚠️ **2 tes basi** | `464438e` — `start_server` masih expect `database: not_wired` + `mtproto: not_wired` (kontrak self_check kini jujur `ok` + `not_wired`); handoff **issue #33** (label `handoff:core-to-ui`), di luar area CORE |
| Temp Gen Lock (51022491721) | ✅ sukses | `rust/Cargo.lock` blob `7bb29cf1…`; `cargo deny check` **LULUS** — workflow sudah dihapus |
| Temp Fmt Diff (51023795834) | ✅ sukses | diff fmt diterapkan — workflow sudah dihapus |

> Catatan proses: log mentah GitHub Actions tidak dapat diunduh dari sandbox AGENT-CORE; setiap workflow mempublikasikan `*-failure-log` sebagai check-run bila gagal. Workflow temporer (probe, gen-lock, fmt-diff) dihapus sebelum merge M0.

## Crate
- **Tersedia (scaffold M0 — 13):** `tl-codegen`, `mtproto-core`, `mtproto-client`, `drive-crypto`, `drive-db`, `drive-botpool`, `drive-sync`, `drive-transfer`, `drive-stream`, `drive-downloader`, `drive-preview`, `drive-core`, `drive-ffi`
- **Sudah terimplementasi (M0 + M1 + M2):** `drive-core` (lifecycle, bus event kapasitas 256, `self_check` jujur v0.1), `drive-ffi` (`core_version` + UniFFI scaffolding), **`tl-codegen`** (parser TL + CRC32 + generator deterministik), **`mtproto-core`** (handshake DH 2048, record layer IGE, RSA, PQ, KDF, SRP-6a, gzip — vektor resmi), **`mtproto-client`** (engine sans-IO + mock loopback TCP: handshake, bad_server_salt, clock resync, FLOOD_WAIT, DC migration), **M3:** **`drive-transfer`** (upload resumable13-state §13.1, rollover recovery, zero-scratch bounded, resume PartTracker, verifikasi sha256/size/etag), **`drive-stream`** (loopback-only, Range/416/206 presisi lintas frame TDE1, token CSPRNG32-hex+TTL+revoke — ikatan token-path403), **`drive-downloader`** (HTTP segmented resume+validator, torrent/magnet librqbit offline-safe: DHT/listen/LSD mati), **`drive-preview`** (gzip cap256×+deflate-bomb, XML entity guard, path traversal,101 test), facade **`drive-core`** (`DriveEngine`7 method + event broadcast), **`drive-ffi`** UniFFI penuh (async→suspend, fd dup, keystore `supply_master_key`, `EngineEventListener` rust-foreign, `FfiErrorCode`23, panic→`DriveFfiException::Panic`, Weak self_check, throttle175ms; `uniffi.toml` android_cleaner+java_8_compatible). **M2:** **`drive-crypto`** (TDE1 streaming seek O(1), TDKB backup/restore, keyring lifecycle, SHA-256+BLAKE3), **`drive-db`** (SQLCipher `bundled-sqlcipher-vendored-openssl`, migrasi v1+v2 = 23 tabel + FTS5, isolasi per-akun, regresi #81, cache LRU+pin, bitmask 512 KiB), **`drive-botpool`** (13 state, admin cap 50/48-warn, token bucket + skor §12, FLOOD_WAIT failover + jitter), **`drive-sync`** (manifest <1024 tanpa secret, LWW+NTP+tombstone, OwnWrites, snapshot checksum, scanner resume) — sisa crate (transfer/stream/downloader/preview) menyusul M3–M4 dengan target **nol stub** pada v1.0.0.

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
