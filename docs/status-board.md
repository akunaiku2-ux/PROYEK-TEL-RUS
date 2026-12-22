> Issue induk koordinasi lintas agent (Master Prompt §3.4).
> **JANGAN** menaruh secret, token, nomor telepon, kredensial, atau data sensitif apa pun di issue ini.

## Identitas proyek
- **Repository:** https://github.com/akunaiku2-ux/PROYEK-TEL-RUS
- **Brand (usulan — ADR 0001):** TelRus Drive
- **applicationId (usulan — ADR 0001):** `id.telrus.drive`
- **Library FFI:** `drive_ffi`
- **Tanggal pembaruan terakhir:** 2026-12-22 (M0 merged + tag kontrak dibuat)

## Milestone, tag, toolchain
- **Status milestone aktif:** M0 SELESAI (merged) — milestone berikutnya: **M1** (tl-codegen, mtproto-core, mtproto-client)
- **Tag kontrak aktif:** **`core-contract-v0.1.0`** ✅ dibuat pada `af51502` (merge commit CI-green PR #4)
- **Rust toolchain dipin:** **1.100.1** (`rust/rust-toolchain.toml`, ADR 0001), edition 2024, resolver 3

## Status CI
| Workflow | Status | Commit / catatan |
|---|---|---|
| CI Rust (fmt, clippy -D warnings, test, cargo audit) | ✅ **hijau** | `af51502` di main (run 51037490950) |
| CI FFI Check — `android-arm64-16kb` (16 KB + bindgen .kt) | ✅ **hijau** | `af51502` di main (run 51037490904) |
| CI FFI Check — `windows-core-check` (x86_64-pc-windows-msvc) | ✅ **hijau** | `af51502` di main |
| Temp Gen Lock (51022491721) | ✅ sukses | `rust/Cargo.lock` blob `7bb29cf1…`; `cargo deny check` **LULUS** — workflow sudah dihapus |
| Temp Fmt Diff (51023795834) | ✅ sukses | diff fmt diterapkan — workflow sudah dihapus |

> Catatan proses: log mentah GitHub Actions tidak dapat diunduh dari sandbox AGENT-CORE; setiap workflow mempublikasikan `*-failure-log` sebagai check-run bila gagal. Workflow temporer (probe, gen-lock, fmt-diff) dihapus sebelum merge M0.

## Crate
- **Tersedia (scaffold M0 — 13):** `tl-codegen`, `mtproto-core`, `mtproto-client`, `drive-crypto`, `drive-db`, `drive-botpool`, `drive-sync`, `drive-transfer`, `drive-stream`, `drive-downloader`, `drive-preview`, `drive-core`, `drive-ffi`
- **Sudah terimplementasi (sebagian, M0):** `drive-core` (lifecycle, bus event kapasitas 256, `self_check` jujur v0.1), `drive-ffi` (`core_version` + UniFFI scaffolding) — implementasi penuh per crate menyusul M1–M3 dengan target **nol stub** pada v1.0.0.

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
- PR M0 `[AGENT-CORE]` — dibuka dari branch sesi `arena/72999a7f-proyek-tel-rus` (nomor ditautkan di issue #3)
- Tag: `core-contract-v0.1.0` — dibuat setelah PR M0 merge pada commit CI-green
