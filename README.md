# README — PROYEK-TEL-RUS

Engine cloud drive bertenaga Telegram, ditulis 100% dari nol dalam Rust dengan implementasi
MTProto 2.0 level-1 (tanpa TDLib/grammers/wrapper pihak ketiga). Konsumen:

- `windows/` — aplikasi desktop, memakai `drive-core` langsung (milik `AGENT-UI`).
- `app-android/` — aplikasi Android, memakai `drive-ffi` via UniFFI (milik `AGENT-UI`).

## Struktur

```text
docs/prompts/     Master Prompt verbatim (sumber otoritas)
docs/contracts/   Single source of truth API untuk AGENT-UI
docs/adr/         Keputusan arsitektural (0001–0099 core, 0100–0199 UI)
docs/core-audit.md  Hasil audit repo referensi + temuan keamanan
schemas/          Skema .tl resmi + provenance + test vector
rust/             Workspace 13 crate engine (lihat di bawah)
app-android/      milik AGENT-UI (dilarang disentuh AGENT-CORE)
windows/          milik AGENT-UI (dilarang disentuh AGENT-CORE)
```

## Crate engine (`rust/crates/`)

| Crate | Tanggung jawab |
| --- | --- |
| `tl-codegen` | Parser skema `.tl` + generator serializer/deserializer Rust |
| `mtproto-core` | Sans-IO MTProto 2.0: framing, obfuscation, handshake DH, RSA_PAD, AES-256-IGE, SRP-6a |
| `mtproto-client` | Transport tokio, NTP, proxy, multi-DC, RPC mux, auth, FloodWait, updates |
| `drive-crypto` | TDE1 streaming AEAD, TDKB PBKDF2-600k, BLAKE3/SHA-256, zeroize |
| `drive-db` | SQLCipher + FTS5, migrasi, skema ternormalisasi, multi-akun |
| `drive-botpool` | Pool bot, token bucket, failover FloodWait, lifecycle admin cap 50 |
| `drive-transfer` | Chunk planner, resume bitmask 512 KiB, rollover channel |
| `drive-sync` | Manifest JSON, folder tree, tombstone, snapshot, channel scanner |
| `drive-stream` | Server HTTP/1.1 Range loopback (127.0.0.1:0, token 32-hex, seek TDE1) |
| `drive-downloader` | HTTP segmented + BitTorrent/magnet native (`librqbit`), tanpa bin eksternal |
| `drive-preview` | Thumbnail Office/EPUB (ZIP+XML), catatan `.md`, nama file & globset |
| `drive-core` | Facade API publik tunggal (dipakai `drive-ffi` DAN `windows/`) |
| `drive-ffi` | Pembungkus UniFFI khusus Android (cdylib + uniffi-bindgen) |

Peta dependensi, dokumen kontrak, dan status milestone ada di
[`AGENTS.md`](AGENTS.md) dan issue
[`[COORDINATION] Status Board`](https://github.com/akunaiku2-ux/PROYEK-TEL-RUS/issues).

## Build & CI

Seluruh build, test, lint, audit, dan cross-compile berjalan di GitHub Actions — nol kompilasi
lokal (kebijakan remote-only, Master Prompt §22):

- `.github/workflows/ci-rust.yml` — fmt, clippy `-D warnings`, test workspace, `cargo audit`.
- `.github/workflows/ci-ffi-check.yml` — cross-compile `drive-ffi` ke `aarch64-linux-android`
  (verifikasi seluruh segmen `LOAD` 16 KB), generasi binding Kotlin via `uniffi-bindgen`, dan
  `cargo check` `drive-core` untuk `x86_64-pc-windows-msvc`.

Toolchain dipin di `rust/rust-toolchain.toml`.

## Dokumentasi penting

- Aturan kerja engine: [`AGENTS-CORE.md`](AGENTS-CORE.md)
- Kontrak API: [`docs/contracts/core-api-spec.md`](docs/contracts/core-api-spec.md),
  [`docs/contracts/uniffi-contract.md`](docs/contracts/uniffi-contract.md),
  [`docs/contracts/events-and-errors.md`](docs/contracts/events-and-errors.md)
- Audit referensi: [`docs/core-audit.md`](docs/core-audit.md)
- Atribusi konseptual: [`NOTICE-CORE.md`](NOTICE-CORE.md)

## Status

Milestone berjalan dan tag kontrak aktif tercantum di Status Board (lihat `AGENTS.md` butir 5).
