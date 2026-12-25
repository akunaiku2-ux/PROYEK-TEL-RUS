# Model Ancaman Keamanan & Self-Audit Checklist (M5 — AGENT-CORE)

- **Kontrak acuan:** `core-contract-v0.2.0` · **Tanggal:** 2026-12-23 · **Pemilik:** AGENT-CORE
- **Ruang lingkup:** seluruh crate engine (`tl-codegen`, `mtproto-*`, `drive-*`), FFI, dan CI.
- **Standar:** Master Prompt §20 (keamanan & model ancaman), CORE-HC (crypto audited-only,
  tanpa secret hardcoded, tanpa unwrap input runtime).

## 1. Model ancaman (ringkas)

| # | Aset | Ancaman | Kontrol utama | Status |
|---|------|---------|---------------|--------|
| T1 | Kunci DB & vault (master key) | Pencurian dari disk | SQLCipher (SQLCipher v4, kunci ≤ dari provider), `zeroize` pada buffer kunci, provider `External`/`Internal`, WrongKey probe generik (tak membocorkan status kunci) | ✅ teruji (`sqlcipher.rs`, `WrongKey`) |
| T2 | Sesi MTProto (auth key, nonce) | Replay / kompromi sesi | Handshake DH-2048 + RSA, record layer IGE + seqno/offset, KDF sesi, SRP-6a untuk 2FA | ✅ vektor resmi M1 |
| T3 | Token stream HTTP | Penebakan/reattach token | Token CSPRNG 32-hex + TTL + revoke, ikatan token→path (403), loopback-only bind, token tak pernah muncul di body/header/log | ✅ tes `stream.rs` |
| T4 | File preview | Zip-bomb / XXE / path traversal | Guard rasio gzip ≤256× + cap byte, XML entity dilarang, normalisasi path tolak `../`, batas ukuran input | ✅ 101 tes preview |
| T5 | Unduhan | SSRF/header bocor, path keluar | Validasi URL, header disensor di log, tak diteruskan lintas-host saat redirect, path dest divalidasi anti-`../` | ✅ kontrak §5.1 |
| T6 | Batas resource | DoS memori/CPU | Semua queue/buffer/cache/buffer stream ber-batas (lihat `resource-budget.md` §1) | ✅ teruji budget |
| T7 | Panic di batas FFI | Crash proses Android | `catch_unwind` (futures) di tiap export → `DriveFfiException::Panic`; tanpa `unwrap` input runtime | ✅ tes lifecycle |
| T8 | Log/metric | Kebocoran PII/secret | RedactedRingLogger: HP, token, api_hash, auth key, stream token, `Authorization`/`Cookie` disensor | ✅ tes §19 facade |
| T9 | Dependensi | CVE transitive | `cargo audit` di CI; `ringbuf` RUSTSEC-2026-0293 diatasi patch `librqbit-utp` git-rev (ringbuf ≥0.5.2) | ✅ CI audit hijau |
| T10 | Repo/CI | Supply-chain | Versi dep eksplisit (ADR 0005), lockfile terkomit, tanpa secret di repo (scan), workflow hanya milik CORE kecuali ditugaskan UI | ✅ |

## 2. Checklist self-audit (wajib ulang tiap rilis)

- [x] Tanpa `unwrap`/`expect` pada input runtime (jaringan, file, DB, FFI) — pencarian `todo!`/`unimplemented!` = 0.
- [x] Error typed `thiserror` di tiap crate; pemetaan kode error konsisten (core/FFI/dokumen).
- [x] Kripto hanya dari crates teraudit (AES-GCM, SHA-2, BLAKE3, PBKDF2) — implementasi sendiri hanya framing/transport MTProto dengan vektor resmi.
- [x] Secret tak pernah di log, event, atau pesan error (redaksi di lapis logger + kontrak §12).
- [x] Semua resource ber-batas (channel, buffer, cache, retry, koneksi) — lihat `docs/security/resource-budget.md`.
- [x] Panic tidak menyeberang boundary FFI.
- [x] `cargo audit` hijau di CI (temuan `basic-toml`/`chrono` = *unmaintained warning* tanpa fix upstream — dicatat, bukan vulnerability).
- [x] Fuzz target prioritas berjalan di CI (lihat §4).
- [x] Cancellation safety direview (`docs/security/cancellation-safety-review.md`).
- [x] Crash recovery diuji (`drive-core/tests/crash_recovery.rs` + resume/rollover transfer).

## 3. Dependensi berisiko & keputusan

| Dependensi | Risiko | Keputusan |
|-----------|--------|-----------|
| `ringbuf 0.4.8` (via `librqbit-utp`) | RUSTSEC-2026-0293 double-free | **Dipatch**: `[patch.crates-io]` → git rev upstream `06e1c53` (ringbuf ≥0.5.2) di `rust/Cargo.toml` |
| `basic-toml`, `chrono` | RUSTSEC *unmaintained* | Diterima sementara (tanpa fix upstream); dipantau — chrono hanya transitive dev/indirect |
| `openssl` (via SQLCipher vendored) | Build kompleks | `bundled-sqlcipher-vendored-openssl` — sumber terpilih, ADR 0003 (Perl/NASM di CI Windows) |
| `librqbit =9.1.0` (pin eksak) | Torrent parsing | Fitur off: DHT, listen, LSD (tes offline-safe); WebUI/JS tidak dibawa |

## 4. Fuzzing — target prioritas §21.2 vs pelaksanaan

| Target §21.2 | Pelaksanaan M5 |
|--------------|----------------|
| TL parser / TL deserializer | `tl-codegen/tests/fuzz_smoke.rs` (input acak deterministik + kasus struktur) |
| HTTP Range parser | `drive-stream/tests/fuzz_smoke.rs` |
| Gzip decompression / ZIP-XML preview | `drive-preview/tests/fuzz_smoke.rs` |
| Manifest parser | `drive-sync/tests/fuzz_smoke.rs` |
| Encrypted record / framing / obfuscated transport / TDE1 header / content-disposition / torrent metainfo | Tercakup unit+golden test negatif §21.4 (truncated/oversized/wrong-key/dll.) — target fuzz lanjutan pascav1.0 (catatan jujur) |

Harness memakai PRNG xorshift deterministik (seed tercatat) dengan **batas iterasi/waktu**
(≤2 dtk/test) — mereproduksi crash menjadi regression test sesuai §21.2.

## 5. Hasil audit terakhir

- **CI:** `cargo audit` (rustsec) hijau pada `main` setelah merge M5; lihat run Actions terakhir.
- **Self-audit kode:** checklist §2 lolos; temuan M3–M4 (field `detail`, foreign trait,
  `uniffi.toml` cleaner, guard preview, deadlock tes) sudah diperbaiki + diregression-test.
- **Blocker terbuka:** issue #33 (baseline tes `windows` milik AGENT-UI), issue #9 sisa field (M5).
