# docs/core-audit.md — REA Audit Fase 0 (AGENT-CORE)

Audit Referensi, Eksplorasi, dan Analisis ini memenuhi Fase 0 §4 Master Prompt. Semua repo
referensi di-clone ke `/tmp/refs/` (di luar repo; TIDAK pernah di-commit). Setiap temuan
memiliki **bukti** (tautan/commit/kutipan) dan **tindakan** yang diambil di engine ini.

---

## 1. Metodologi dan ruang lingkup

- Riset agent-skills publik (§4.1) → disintesis ke `AGENTS-CORE.md`.
- Clone kedua repo referensi pada rilis stabil terbaru (§4.2) → temuan di bawah.
- Sumber normatif protokol: dokumen `core.telegram.org` yang diunduh oleh CI probe
  (Actions run [`51007707501`](https://github.com/akunaiku2-ux/PROYEK-TEL-RUS/actions/runs/51007707501),
  artefak blob dijelaskan di `schemas/README.md`).
- Kode referensi TIDAK disalin (clean-room, CORE-HC-09) — atribusi konseptual di
  `NOTICE-CORE.md`.

## 2. Hasil riset agent-skills (§4.1)

| Repo | Commit | Lisensi | Prinsip yang diadopsi ke `AGENTS-CORE.md` |
| --- | --- | --- | --- |
| `obra/superpowers` | `522986d` | Apache-2.0 | TDD ketat (lihat kegagalan dulu), systematic debugging (bukti `path:line`), verification-before-completion ("evidence before claims"), writing-plans/executing-plans, review dua arah |
| `addyosmani/agent-skills` | `6d9652e` | MIT | Security review & performance hygiene sebagai checklist, test-engineer discipline, struktur skill (frontmatter + trigger) |
| `anthropics/skills` | `c82f95b` | MIT | Disiplin spesifikasi/kontrak yang bisa ditindaklanjuti, doc-coauthoring, spesifikasi agent-skills |

Panduan topik wajib (§4.1) yang dipelajari dan diringkas di `AGENTS-CORE.md` §7:

1. **Rust tokio cancellation safety** — future yang dibatalkan di tengah operasi I/O/DB harus
   meninggalkan state atomik (temp-file → fsync → rename; transaksi DB tidak boleh setengah
   jadi). Referensi: buku *Asynchronous Programming in Rust* (tokio), pola `tokio::select!`
   dengan branch pembatal yang tidak menyentuh state bersama, dan panduan resmi tokio
   "Cancellation safety".
2. **UniFFI proc-macro Android 16 KB alignment** — `RUSTFLAGS` `-Wl,-z,max-page-size=16384`,
   verifikasi `llvm-readelf -l` seluruh segmen `LOAD` (`Align >= 0x4000`), jangan hanya percaya
   flag linker; NDK r28+ sudah default 16 KB tetapi tetap diverifikasi nyata (lihat
   `ci-ffi-check.yml`).
3. **SQLCipher cross-compile** — `bundled-sqlcipher-vendored-openssl` diuji nyata ke
   `aarch64-linux-android` dan `x86_64-pc-windows-msvc` sejak M2 (bukan di akhir); fallback
   dievaluasi lewat ADR 0003 bila gagal.
4. **MTProto 2.0 security audit checklist** — dari `core.telegram.org/mtproto/security_guidelines`
   + `auth_key` + `api/srp`: validasi safe-prime `dh_prime`, kondisi residue `g`, batas
   `1 < g_a,g_b < p-1`, `new_nonce_hash`, anti-replay msg_id/seqno, `msg_key` constant-time,
   batas ukuran pesan/depth, `gzip_packed` ≤ 32 MiB, proof-of-work `pq`, RSA_PAD. Checklist
   operasional: `AGENTS-CORE.md` §7.4, implementasi di M1.

## 3. Audit `Mahmud0808/TeleDrive` (rilis stabil v1.8.1)

- **Commit di-audit:** `8b430fe` (tag `v1.8.1`, rilis 2026-12-15); 1387 berkas; **lisensi
  Apache-2.0** (dicatat; tidak ada yang disalin).
- **Bentuk aplikasi:** Kotlin Multiplatform (shared `commonMain`/`jvmCommonMain`, Android,
  desktop), TDLib sebagai klien Telegram, Room SQLite, ~85 file test.

### 3.1 Yang dipelajari (dipahami, tidak disalin)

| Area | Bukti di referensi | Penerapan di engine |
| --- | --- | --- |
| Format streaming terenkripsi per-chunk | `shared/src/jvmCommonMain/.../crypto/StreamCrypto.kt` (220 baris: header magic+versi+salt, frame ber-flag final, AAD per indeks, ukuran stored terhitung) | Spesifikasi TDE1 kami sendiri (M2, ADR 0002) dengan parameter & kode independen |
| Kunci cadangan passphrase | `crypto/KeyBackupCodec.kt` (magic `TDKB`, iterasi PBKDF2 disimpan di header, cek iterasi 10k–10M) + `crypto/PassphraseKdf.kt` (**PBKDF2-HMAC-SHA256 600.000 iterasi**, salt 16 B, key 256-bit) | TDKB kami: PBKDF2-600k sesuai spesifikasi M2 |
| Manifest pada caption pesan | `data/remote/telegram/ManifestCodec.kt` (prefix `td1:`/`tde1:`/`tdk1:`, base64 payload, toleran field tak dikenal) | Desain manifest `drive-sync` (prefix & format milik kami) |
| Folder state & snapshot indeks | `RemoteFolderState.kt` (`teledrive.folders.json`, marker `#teledrive-folders`), `IndexSnapshot.kt` (`teledrive.index.json.gz`, refresh berkala + fingerprint) | Konsep snapshot/pemulihan cepat di `drive-sync` (M2) |
| Pembatasan Telegram | `TelegramLimits.kt`: part 512 KiB, maks 4000 part (8000 premium), caption 1024/2048 | Dipakai sebagai dasar perhitungan limit di `drive-transfer` |
| Pemisahan part file | `core/transfer/FileParts.kt` (512 MiB per part, penamaan `.001`) | Konsep multi-part, tetapi skema DB kami ternormalisasi (lihat §5) |
| Stream server loopback | `core/media/LocalStreamServer.kt` (bind `127.0.0.1:0`, token acak per sesi, HTTP Range 200/206/416) | `drive-stream` (M3): token 32-hex CSPRNG + TTL + kontrak keamanan lebih ketat |
| Verifikasi upload & OwnWrites | `UploadVerifier.kt`, `OwnWrites.kt` (kapasitas 4096, cegah scan menghapus tulisan sendiri) | Pola anti-echo di scanner `drive-sync` |

### 3.2 Kelemahan nyata yang harus ditutup (temuan + bukti + tindakan)

| # | Temuan | Bukti | Tindakan di engine |
| --- | --- | --- | --- |
| T1 | Salin ulang `content://` ke `./files/imports` → dua kali I/O, boros storage | Issue publik [#24](https://github.com/Mahmud0808/TeleDrive/issues/24) "Uploaded files remain in userdata (on Actions build)?" | `enqueue_upload_fd` (`#[cfg(unix)]`) — streaming langsung dari FD tanpa salin; M3 |
| T2 | Rename/move file split >2 GB meninggalkan `part.1`/`part.2` stale; folder kosong "hidup kembali" | Issue publik [#81](https://github.com/Mahmud0808/TeleDrive/issues/81) | Skema ternormalisasi `logical_files` → `file_parts` dengan FK + cascade; regresi test wajib "Issue #81" di `drive-db` (M2) |
| T3 | Upload TDLib tunggal non-resumable → putus di tengah = mulai dari nol | Audit kode `PartUploader`/TDLib | Resume **bitmask 512 KiB** per file (`drive-transfer`, ADR 0004) |
| T4 | Room SQLite **plaintext** — klaim "sealed by default" tidak benar | Issue publik [#211](https://github.com/Mahmud0808/TeleDrive/issues/211) "Room database is plaintext"; `DatabaseModule.kt` tanpa SQLCipher | SQLCipher AES-256 (kunci dari Keystore platform) — `drive-db`, ADR 0003 |
| T5 | Media stream lokal pernah menyajikan file terdekripsi tanpa token | Issue publik [#210](https://github.com/Mahmud0808/TeleDrive/issues/210) | `drive-stream`: token 32-hex CSPRNG + TTL + bind loopback saja (kontrak §15.5) |
| T6 | Satu akun, upload serial, tanpa failover bot | Audit arsitektur (kanal tunggal, `TransferExecutor` serial) | Multi-akun + bot pool dengan failover FloodWait (`drive-botpool`, `drive-sync`) |
| T7 | Cache ganda TDLib (thumb + file) memboroskan storage | Audit `downloadDocument`/thumbnail | Nol cache ganda: satu cache terbatas dengan kuota (`drive-core` §17, `get_storage_breakdown`) |
| T8 | Enkripsi per-drive salah referensi key pertama | Issue publik [#227](https://github.com/Mahmud0808/TeleDrive/issues/227) | Key lifecycle per-chat terdokumentasi di `drive-crypto` + tes silang chat (M2) |

### 3.3 Lisensi
Apache-2.0 — dicat di `NOTICE-CORE.md` §1.1. Tidak ada berkas sumber yang disalin.

## 4. Audit `tgdrive/teldrive` (rilis stabil 2.0.19)

- **Commit di-audit:** `4e7492e` (rilis 2.0.19, 2026-12-13); 605 berkas; **tidak ada berkas
  LICENSE** dan API GitHub tidak melaporkan lisensi → **tidak boleh disalin**; dipakai sebagai
  studi ide saja.
- **Bentuk aplikasi:** backend Go + PostgreSQL eksternal + web UI (`ui/`), klien Telegram
  `gotd` (wrapper pihak ketiga — dilarang di engine kami, CORE-HC-02).

### 4.1 Yang dipelajari (ide operasional)

| Area | Bukti di referensi | Penerapan di engine |
| --- | --- | --- |
| Worker pool bot | `internal/telegramstore/factory.go`, `runner.go` (round-robin/least-busy, retry) | Scheduling pool di `drive-botpool` (M2) |
| Rate limit | `config/defaults.go`: `rate-limit=true`, `rate-interval=50ms`, `rate-burst=10`, `upload-threads=8` | Token bucket per bot dengan preset terkonfigurasi (`set_rate_limit_preset`) |
| Streaming download paralel | `download-read-buffers=32`, `download-read-parallel=4` | Pipeline `drive-downloader` dengan batas buffer eksplisit (bounded resources §19.2) |
| Nama part acak | `randomize-part-names=true` | Opsi penamaan part yang tidak membocor nama asli (M3) |
| Hash BLAKE3 saat upload | `hasher.go` (`blake3.Sum256`, 256 KiB read buffer) | Verifikasi integritas `drive-crypto` (BLAKE3 opsi + SHA-256) |
| Cipher konten | `internal/contentcrypto/cipher.go`: scrypt (16384,8,1) → dataKey+nameKey+nameTweak, blok 64 KiB, nonce counter | Konsep enkripsi nama-file terpisah; implementasi kami TDE1/TDKB sendiri (ADR 0002) |
| Streaming Range + retry | `internal/api/raw.go`, `telegramstore/retry.go` (backoff, flood handling) | `drive-stream` + retry FloodWait bersyarat di `drive-transfer` |

### 4.2 Kelemahan nyata yang harus ditutup (temuan + bukti + tindakan)

| # | Temuan | Bukti | Tindakan di engine |
| --- | --- | --- | --- |
| G1 | Server Go + PostgreSQL eksternal → bukan produk on-device | `README.md` ("requires PostgreSQL"), `config.sample.toml` | 100% serverless on-device: SQLCipher lokal, tanpa proses/server eksternal (CORE-HC-04) |
| G2 | Batas 50 admin channel, **ghost admin** tertinggal saat bot dihapus, log spam bot banned/revoked, beban RAM >10 bot | [Discussion #566 "Bot rotation algorithm"](https://github.com/tgdrive/teldrive/discussions/566) (2026-04-22); `internal/channels/admin.go`, `internal/bots/service.go` | Lifecycle promote/demote otomatis, **admin counter 49/50 & 50/50** diuji, state senyap + notifikasi terstruktur (tes chaos 5-bot, M2) |
| G3 | Persistensi sesi tidak atomik → sesi hilang/korup | Issue [#473](https://github.com/tgdrive/teldrive/issues/473) "Telegram Session File Not Being Saved Persistently" | Penulisan session: temp → fsync → atomic rename, terenkripsi (M1 persistensi session) |
| G4 | Kegagalan diam saat random chunking + enkripsi | Issue [#524](https://github.com/tgdrive/teldrive/issues/524) "Silent upload failure when Random Chunking is enabled" | Semua jalur transfer mengembalikan `Result` typed — tanpa swallowing error (CORE-HC-08); tes regresi |
| G5 | `app-id` publik bocor di sampel konfigurasi | `config.sample.toml`: `app-id = 2496` | Dilarang keras menyimpan `api_id`/`api_hash`/token di git (CORE-HC-05) — CI scan + `deny` fixture dummy |
| G6 | Kapasitas pool bot 32 dan bagaimana keputusan itu diambil tidak transparan | Issue [#649](https://github.com/tgdrive/teldrive/issues/649) "Why is telegram.download-bots capped at 32?" | Batas pool menjadi konstanta terdokumentasi + preset (ADR 0004) |
| G7 | Limit jumlah part per file belum ada | Issue [#664](https://github.com/tgdrive/teldrive/issues/664) "Adding max part that uploaded to telegram" | `drive-transfer` menghitung jumlah part terhadap limit Telegram (512 KiB × 4000/8000) dan menolak/rollover sebelum gagal |
| G8 | DC asing (`FILE_MIGRATE`) tidak dirutekan | Issue [#639](https://github.com/tgdrive/teldrive/issues/639) | Multi-DC router di `mtproto-client` (M1): `FILE_MIGRATE`/`FILE_MIGRATE_X` → pindah DC |
| G9 | Query tanpa index melambat pada drive besar | Issue [#663](https://github.com/tgdrive/teldrive/issues/663) "Missing index on teldrive.files" | Skema `drive-db` wajib membawa index untuk semua kolom filter/pencarian + FTS5 (M2) |
| G10 | Channel storage terhapus menghambat purge/provisioning | Issue [#667](https://github.com/tgdrive/teldrive/issues/667) | State channel di DB dengan transisi eksplisit; operasi degradasi dengan error typed |
| G11 | Rollover/parts tanpa ukuran setelah migrasi → baca pertama menembak Telegram | Issue [#651](https://github.com/tgdrive/teldrive/issues/651) | Ukuran part disimpan di `file_parts` (sumber kebenaran lokal), tidak dihitung ulang dari jaringan |

### 4.3 Lisensi
**Tidak ada** (berkas LICENSE absen; API GitHub `license: null`) → hanya ide yang diekspresikan
ulang; tertuang di `NOTICE-CORE.md` §1.2.

## 5. Peta kelemahan → milestone (ringkasan eksekutif)

| Kelemahan | Milestone penutup | Bukti pengujian |
| --- | --- | --- |
| T1 raw FD streaming | M3 (`enqueue_upload_fd`) | Tes integrasi FD Android (CI FFI) |
| T2 part stale (Issue #81) | M2 (`drive-db` skema + cascade) | "Regression Test Issue #81" wajib lulus |
| T3 resume bitmask 512 KiB | M3 (`drive-transfer`) | Test resume 512 KiB (§19) |
| T4 SQLCipher | M2 (`drive-db`) | Wrong-key reject + CI cross-compile 16 KB/Windows |
| T5 token stream | M3 (`drive-stream`) | Range 200/206/403/404/416 + token invalid/expired |
| T6 multi-akun/bot pool | M2 (`drive-botpool`) | Chaos 5-bot `FLOOD_WAIT_30`, admin cap 49/50 |
| T7 nol cache ganda | M3 (`drive-core`) | Kuota cache + `get_storage_breakdown` |
| T8 key per-drive | M2 (`drive-crypto`) | Tes key lifecycle |
| G1 serverless | seluruh engine | Tidak ada dependensi server/proses eksternal |
| G2 lifecycle bot | M2 | Admin counter + demote trigger |
| G3 sesi atomik | M1 | Temp→fsync→rename test |
| G4 error typed | seluruh | `clippy -D warnings` + tanpa swallowed error |
| G5 tanpa secret | seluruh | `cargo audit` + pemeriksaan diff PR |
| G8 multi-DC | M1 | Mock server tes `FILE_MIGRATE` |
| G9 index | M2 | Explain query + tes kecepatan FTS |

## 6. Keputusan desain yang lahir dari audit (→ ADR)

1. **ADR 0001** — identitas proyek: brand `TelRus Drive`, `applicationId` `id.telrus.drive`,
   pin Rust `1.100.1`.
2. **ADR 0002** — MTProto 100% sans-IO + subset TL layer 225 dari `core.telegram.org` dengan
   provenance (lihat `schemas/README.md`).
3. **ADR 0003** — strategi SQLCipher cross-compile 16 KB + Windows.
4. **ADR 0004** — bot pool, admin cap 50, dan resume bitmask 512 KiB.
5. **ADR 0005** — versi dependensi eksplisit agar workspace `windows/` bebas konflik lockfile.

## 7. Bukti riset & artefak

- Probe CI: run `51007707501` (check `probe`, `probe-report`) — toolchain runner, metadata 59
  crate kandidat (versi/MSRV/lisensi/fitur), unduhan dokumen resmi `core.telegram.org`,
  skema TL. Salinan skema dipersist ke `schemas/` dengan provenance.
- Clone referensi (commit): TeleDrive `8b430fe`, teldrive `4e7492e`, superpowers `522986d`,
  agent-skills `6d9652e`, anthropics/skills `c82f95b`, rqbit `f23bacd` — semuanya di
  `/tmp/refs/`, tidak pernah di-commit.
- Verifikasi CRC32 TL: 2401/2402 definisi di kedua skema resmi cocok dengan aturan normalisasi
  kami; satu pengecualian `msg_container` (notasi `%Message` → `message`) tercatat di
  `schemas/README.md` dan akan diuji sebagai vektor resmi di M1.

## 8. Status dokumen ini

- Kategori status: `IMPLEMENTED` (audit selesai, tindakan terpetakan; pelaksanaan tindakan
  terjadi di M1–M3 dengan status masing-masing di Status Board).
- Pemilik: AGENT-CORE. Perubahan hanya lewat PR berlabel `agent:core`.
