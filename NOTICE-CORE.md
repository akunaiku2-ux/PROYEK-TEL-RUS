# NOTICE-CORE — Atribusi Konseptual Engine (AGENT-CORE)

Dokumen ini memenuhi kewajiban atribusi konseptual CORE-HC-09: kode di `rust/**` ditulis
100% independen dan bersih (clean-room) — bukan salinan mentah repo referensi — namun ide dan
pelajaran berikut diakui sebagai inspirasi rancangan. Tidak ada berkas sumber pihak ketiga yang
disalin ke repositori ini.

## 1. Referensi riset (dibaca untuk studi, TIDAK disalin)

### 1.1 `Mahmud0808/TeleDrive` (Apache-2.0)
- Konsep format enkripsi streaming per-chunk untuk file cloud drive pribadi (diterjemahkan ulang
  menjadi spesifikasi TDE1 milik kami di `docs/adr/0002` dan M2, dengan parameter dan kode
  sendiri).
- Konsep manifest JSON pada caption pesan, folder-state terpusat, dan snapshot indeks untuk
  pemulihan cepat (dipelajari; implementasi `drive-sync` kami sendiri).
- Pelajaran keamanan dari issue publiknya (plaintext Room DB, salin FD `content://`, part stale
  saat rename folder) yang menjadi kebutuhan desain kami — lihat `docs/core-audit.md`.

### 1.2 `tgdrive/teldrive` (tidak berlisensi — TIDAK boleh disalin kode/teks)
- Dipakai HANYA sebagai studi ide: worker pool bot, token bucket rate-limit, rollover channel,
  retry/failover FloodWait, streaming Range, dan pelajaran operasional dari issue/discussion
  publiknya (admin cap, ghost admin, sesi non-atomik, kegagalan diam saat chunking acak).
- Tidak ada potongan kode, teks, atau skema miliknya yang masuk ke repositori ini.

### 1.3 Spesifikasi resmi Telegram (dokumen publik)
- `core.telegram.org` (api, mtproto, srp, samples-auth_key, security_guidelines, transports,
  service_messages, files, errors, config) dan skema TL resmi — sumber normatif protokol yang
  kami implementasikan ulang dari nol. Salinan skema + provenance ada di `schemas/`.
- Algoritma yang didefinisikan ulang dari spesifikasi (bukan disalin dari klien mana pun):
  RSA_PAD, AES-256-IGE, message key/seqno, SRP-6a, proof-of-work `pq`.

### 1.4 Agent-skills publik (dipadukan menjadi `AGENTS-CORE.md`)
- `obra/superpowers` (Apache-2.0): TDD, systematic debugging, verification-before-completion.
- `addyosmani/agent-skills` (MIT): security review, performance hygiene, test engineering.
- `anthropics/skills` (MIT): disiplin penulisan kontrak/spesifikasi.

## 2. Dependensi pihak ketiga (dilepaslisensi masing-masing)

Rust crate yang dipakai berasal dari crates.io dengan lisensi permissive yang tercantum di
`rust/deny.toml` (MIT, Apache-2.0, BSD, ISC, MPL-2.0 untuk UniFFI, dst.). Kripto hanya dari
crate teraudit: `aes`/`aes-gcm`, `sha1`/`sha2`, `hmac`, `pbkdf2`, `blake3`, `num-bigint`,
`subtle`, `zeroize`, `rand`/`getrandom`. Torrent memakai `librqbit` (Apache-2.0). Database
memakai `rusqlite` + SQLCipher (bundled). FFI memakai `uniffi` (MPL-2.0).

Daftar lengkap versi terkunci ada di `rust/Cargo.lock`.

## 3. Batasan penggunaan

- Repo referensi `tgdrive/teldrive` tidak memiliki lisensi; konsepe yang dipelajari diekspresikan
  ulang sebagai keputusan desain kami sendiri di ADR. Dilarang menyalin kode/teksnya.
- Repo referensi `Mahmud0808/TeleDrive` berlisensi Apache-2.0; tetap demikian, engine kami
  clean-room dari nol — tidak ada file sumbernya yang disalin.
- Nama, logo, dan aset merek TeleDrive/Teldrive tidak digunakan.
