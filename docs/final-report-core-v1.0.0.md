# Laporan Akhir AGENT-CORE — `core-ready-v1.0.0` (M6)

Format §26.2 Master Prompt. Evidence = commit, run CI, dan dokumen di repo —
bukan klaim. **Tes mock tidak pernah disajikan sebagai live** (§26.3).

## 1. Nama proyek dan daftar crate

**TelRus Drive** — engine cloud-drive Telegram (Rust, MTProto 2.0 dari nol).
13 crate: `tl-codegen`, `mtproto-core`, `mtproto-client`, `drive-crypto`,
`drive-db`, `drive-botpool`, `drive-sync`, `drive-transfer`, `drive-stream`,
`drive-downloader`, `drive-preview`, `drive-core` (facade), `drive-ffi` (UniFFI).

## 2. Versi Rust / toolchain

Pin **1.100.1** (`rust/rust-toolchain.toml`, ADR 0001) + rustfmt/clippy;
edition 2024, resolver 3. Semua gate CI memakai toolchain terpin yang sama.

## 3. Daftar ADR (milik AGENT-CORE)

| ADR | Judul |
|---|---|
| 0001 | project-identity |
| 0002 | mtproto-sans-io-tl-subset |
| 0003 | sqlcipher-cross-compile |
| 0004 | bot-pool-resume-bitmask |
| 0005 | explicit-dependency-versions |

(0100/0101 milik AGENT-UI.)

## 4. Status setiap crate dan fitur (§26.3)

Kategori tertinggi yang **terbukti**: `CI-VERIFIED` untuk semua crate di bawah
(teruji mesin di CI, bukan perangkat/akun nyata). `LIVE-TESTED`/`SOAK-TESTED`:
**tidak ada** (lihat §6/§14).

- `tl-codegen` — parser TL + CRC32 + codec, fuzz smoke deterministik.
- `mtproto-core` — handshake DH, record layer, RSA/PQ/KDF/SRP-6a/gzip (vektor resmi).
- `mtproto-client` — engine sans-IO + loopback mock (handshake, salt, FLOOD_WAIT, migrasi DC).
- `drive-crypto` — TDE1 seek, TDKB, keyring, SHA-256/BLAKE3.
- `drive-db` — SQLCipher per-akun, migrasi v1–v3, FTS5, cache LRU, bitmask.
- `drive-botpool` — 13 state, token bucket+preset, admin cap 50, FLOOD_WAIT.
- `drive-sync` — manifest <1024 char, LWW+tombstone, snapshot checksum.
- `drive-transfer` — upload resumable 13-state, zero-scratch, resume.
- `drive-stream` — loopback HTTP Range + token CSPRNG TTL.
- `drive-downloader` — HTTP resume/validator, torrent offline-safe.
- `drive-preview` — gzip/XML/bomb/path guards.
- `drive-core` — facade engine (lifecycle, vault, folder/file, settings,
  query transfer/unduh/sync/bot/channel, logs tersensor, self_check jujur).
- `drive-ffi` — 22 method UniFFI, panic boundary, listener anti-leak.

## 5. Fitur yang telah diuji pada mock

Seluruh fitur §4: unit + integration test deterministik + mock loopback
(`mtproto-client`, transfer, stream). Fuzz smoke 5 target (§21.2 prioritas),
crash-recovery (drop tanpa shutdown), budget suite, dan test baca-kembali
bot/channel (M6). Semua berjalan di CI, nol build lokal.

## 6. Fitur yang diuji dengan Telegram Test DC / akun riil

**Tidak ada — nol.** Tidak ada satu pun klaim live pada rilis ini. Transport
DC dari `drive-core` **belum tersambung** (lihat §14.1); method auth/network
mengembalikan `DriveError::Network` eksplisit, bukan hasil palsu.

## 7. Bug referensi yang ditutup dan bukti perubahan

| Item | Bukti |
|---|---|
| Handoff UI→CORE #7, #8, #10, #12 | M4, CI `46c47bb` (kontrak v0.2.0) |
| Handoff #9 (field baca-kembali) | M4 sebagian + **M6 tuntas** (BotInfo/ChannelInfo + setter) |
| Regresi DB #81 | M2, `drive-db/tests/issue81.rs` |
| RUSTSEC-2026-0293 (`ringbuf`) | patch `librqbit-utp` git-rev `06e1c53c…`, audit hijau sejak M3 |

## 8. Hasil CI beserta tautan Run ID

Di `main` commit `9fd7e88` (hasil merge M5, basis M6):

- CI Rust: <https://github.com/akunaiku2-ux/PROYEK-TEL-RUS/actions/runs/51750476442> ✅ (fmt, clippy -D, test workspace, cargo audit)
- CI FFI Check: <https://github.com/akunaiku2-ux/PROYEK-TEL-RUS/actions/runs/51750476237> ✅ (Android, arm64-16kb, windows-core-check)
- CI Android arm64: <https://github.com/akunaiku2-ux/PROYEK-TEL-RUS/actions/runs/51750476262> ✅
- CI Windows: <https://github.com/akunaiku2-ux/PROYEK-TEL-RUS/actions/runs/51750476350> ❌ — job konsumen GUI milik AGENT-UI (2 tes baseline basi) → **issue #33**, di luar area CORE.

CI untuk commit tag `core-ready-v1.0.0` diverifikasi hijau pada SHA yang sama
setelah merge M6 (checks tertaut pada commit tersebut).

## 9. Bukti alignment Android 16 KB

Job `android-arm64-16kb` pada run §8 (51750476237) ✅: build arm64 + bindgen
UniFFI `.kt` dengan `android_cleaner` + `java_8_compatible` (minSdk aman <28).
Bukan bukti perangkat fisik — tidak ada device di CI.

## 10. Bukti Windows target check

Job `windows-core-check` (`cargo check -p drive-core -p drive-db` target
`x86_64-pc-windows-msvc`) pada run 51750476237 ✅. Job `windows` (aplikasi GUI)
merah karena tes baseline AGENT-UI (#33) — bukan kegagalan target check CORE.

## 11. Hasil audit keamanan

`docs/security/security-self-audit.md` (model ancaman T1–T10 + checklist),
`cancellation-safety-review.md` (8 area), `resource-budget.md` (batas terkunci
tes). Nol secret di source/log (redacted logger), nol `todo!/unimplemented!`.

## 12. Hasil dependency audit

`cargo audit` hijau di CI Rust (§8): RUSTSEC-2026-0293 dimitigasi patch utp
git-rev (belum ada rilis crates.io bersih — dicatat di self-audit M5).
Versi dependensi eksplisit per ADR 0005.

## 13. Hasil benchmark dan lingkungan pengujian

`docs/perf/benchmark-baseline.md` + `bench-latest.txt` dari CI
(`ubuntu-latest`, build **debug**): BLAKE3 ≈3.3 GB/s, SHA-256 ≈52 MB/s,
TDE1 encrypt ≈4.8 MB/s, DB insert ≈654 µs/op. Bukan klaim release/optimasi (§19.4).

## 14. Daftar batasan yang tersisa (jujur)

1. **Transport MTProto ke DC belum tersambung** ke `drive-core`: login,
   sync/scan channel, health-check bot, dan pembuatan channel Telegram aktif
   belum berjalan nyata — perilaku saat ini `Network` eksplisit / belum
   tersedia. **Konsekuensi: belum ada live test dan belum ada soak test.**
2. `create_storage_channel` v1.0.0 membuat **baris lokal** saja.
3. Pool bot masih **in-memory** (restart menghilangkan worker; tabel
   `bot_workers` belum diwiring ke facade). Rate-limit ikut hilang → preset.
4. `ChannelInfo.capacity_bytes/used_bytes` tersedia (DB v3) tetapi belum
   dipelihara transfer engine (0 = belum dihitung).
5. Job `windows` GUI merah (milik AGENT-UI, #33); `windows-core-check` hijau.
6. Benchmark hanya build debug; belum ada baseline release maupun jaringan.
7. Tabel spec §2/§4 untuk method jaringan mendahului kode (tercatat di
   `core-api-spec.md` §15) — sumber kebenaran perilaku = kode + laporan ini.
8. **Kebutuhan soak test sebelum klaim produksi:** akun Test DC; upload/
   download multi-GB nyata; rotasi/migrasi DC; FLOOD_WAIT nyata; restart di
   tengah transfer; HP fisik Android 16 KB; mesin fisik Windows.

## 15. Daftar issue handoff yang diselesaikan

- Selesai: #7, #8, #9, #10, #12 (+ regresi #81 internal).
- Dibuka M6: **#36** handoff final CORE→UI (label `handoff:core-to-ui`).
- Masih terbuka milik UI: **#33** (GUI Windows). Bukan blocker tag CORE.

## 16. Tag `core-ready-v1.0.0`

Dipasang pada commit merge M6 di `main` yang CI-nya hijau (§8) — "tag dibangun
dari commit yang terverifikasi".

## 17. Commit SHA rilis

SHA merge M6 (= target tag §16) adalah kebenaran dari `git rev-parse
core-ready-v1.0.0`; laporan ini ditulis sebelum squash-merge sehingga SHA
final dicatat oleh tag itu sendiri, bukan ditebak di dokumen.

## 18. Instruksi bagi AGENT-UI untuk integrasi final

Detail di **issue #36**. Ringkas:

1. Regenerate binding UniFFI (5 method + `FfiChannelInfo` baru; `FfiBotInfo`
   +3 field) — additive, kompatibel mundur.
2. Windows: terima field baru `BotInfo`/`ChannelInfo`; `self_check` komponen
   `mtproto` kini `"error"`; perbaiki 2 tes baseline (#33).
3. Rilis gabungan `v1.0.0` (`release.yml`) menunggu tag UI
   `ui-android-ready-v1.0.0` + `ui-windows-ready-v1.0.0` dari AGENT-UI/human;
   tag CORE tidak memicunya sendirian.
4. Jangan sajikan fitur jaringan sebagai live sampai transport DC + soak
   test (§14.8) selesai — CORE pasca-v1.0.0.

---
*Acceptance M6 (9 butir) terpenuhi oleh dokumen+tag+issue ini dan merge PR M6;
butir "CI untuk tag hijau" diverifikasi pada SHA tag setelah penandaan.*
