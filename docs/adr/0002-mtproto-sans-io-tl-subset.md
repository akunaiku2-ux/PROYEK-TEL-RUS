# ADR 0002 — MTProto Sans-IO, Pemilihan Skema TL, dan Subset untuk Engine

- **Status:** accepted
- **Tanggal:** 2026-12-22
- **Pemilik:** AGENT-CORE

## Masalah

Engine harus mengimplementasikan MTProto 2.0 dari nol (CORE-HC-02: tanpa wrapper pihak ketiga)
dengan skema TL yang jelas provenance-nya, sekaligus membatasi luas subset agar parser dan
generator dapat diuji menyeluruh tanpa menyalin klien mana pun.

## Constraint

- Skema harus dari sumber resmi Telegram dengan URL, tanggal, layer, dan checksum tercatat
  (Master Prompt §7.2); tidak boleh diperbarui otomatis tanpa review.
- Test vector handshake harus berasal dari halaman resmi `core.telegram.org`
  (`samples-auth_key`, `api/srp`).
- `tl-codegen` wajib memvalidasi CRC32 constructor dan menolak konstruksi yang tidak didukung.
- Kode ditulis clean-room; ide boleh dipelajari dari referensi, kode tidak disalin.

## Alternatif yang dipertimbangkan

1. **Skema `https://core.telegram.org/schema` (layer 225)** — sumber yang diminta Master Prompt
   §7.2 secara eksplisit; terverifikasi lengkap untuk subset engine (lihat §Bukti).
2. Skema `td/telegram-tdesktop` `api.tl` (layer 237) — lebih baru, tetapi bukan alamat yang
   diminta Master Prompt; dicatat sebagai kandidat upgrade dengan review manual.
3. Skema dari klien pihak ketiga (Telethon/grammers dll.) — dilarang (CORE-HC-02).

## Keputusan

1. **Arsitektur 100% sans-IO di `mtproto-core`:** seluruh state machine (framing, obfuscation,
   handshake `auth_key`, RSA_PAD, AES-256-IGE record layer, anti-replay msg_id/seqno, SRP-6a)
   berupa fungsi murni input/output byte + waktu logis; I/O tokio hidup di `mtproto-client`.
2. **Skema normatif:** salinan `schemas/api.tl` dari `https://core.telegram.org/schema` dan
   `schemas/mtproto.tl` dari `https://core.telegram.org/schema/mtproto`, diunduh oleh CI probe
   (run `51007707501`, 2026-12-22), dengan provenance + sha256 di `schemas/README.md`.
   **`TL_LAYER = 225`** (label "Layer 225" pada halaman schema resmi).
3. **Subset tree-shaking** sesuai daftar Master Prompt §7; subset aktual dicatat di
   `schemas/README.md` dan diuji sebagai fixture generator.
4. **Aturan normalisasi CRC32 TL** (terverifikasi terhadap 2402 definisi resmi): buang `;`,
   buang `#id` pertama, `{...}` → spasi, `<`/`>` → spasi, `%Name` → `name` (hilangkan `%`,
   huruf pertama kecil — kasus `msg_container`), sisanya substitusi karakter tanpa
   collapse spasi. Pengecualian terdokumentasi diuji eksplisit.
5. **Pemetaan nama** (dokumentasi wajib agar tidak ada tebakan):
   - `channels.editAbout` (permintaan §7) → **`messages.editChatAbout`** (nama tersebut tidak
     ada di skema resmi mana pun).
   - `channelAdminRights` (permintaan §7) → **`chatAdminRights`** (nama lama sudah diganti).
   - `p_q_inner_data` (bentuk dasar) → serialisasi memakai **`p_q_inner_data_dc`** /
     `p_q_inner_data_temp_dc` yang tersedia.
   - `server_DH_params_fail` tidak ada di `mtproto.tl` resmi; jalur gagal handshake ditangani
     sebagai error transport (restart handshake), bukan constructor.

## Alasan

- Sans-IO memungkinkan seluruh kripto/protokol diuji dengan vektor resmi dan mock server tanpa
  jaringan nyata, sekaligus menjamin portabilitas Android/Windows.
- Skema resmi docs site memenuhi kewajiban provenance dan terbukti memuat seluruh subset yang
  dibutuhkan (verifikasi otomatis tercatat di §Bukti).
- Pemetaan nama didasarkan pada pencarian langsung di kedua skema, bukan asumsi.

## Konsekuensi positif

- Parser/serializer dapat divalidasi CRC-nya terhadap 2402 definisi resmi.
- Test vector handshake resmi (langkah 1–9 `samples-auth_key`) langsung bisa dijadikan fixture.

## Konsekuensi negatif

- Layer 225 lebih lama dari skema tdesktop (237) — sebagian API baru tidak tersedia; upgrade
  hanya lewat review manual + diff terbaca (§7.2).
- Dua nama permintaan §7 tidak ada di skema; pemetaan harus diikuti konsumen.

## Risiko

- Server masa depan menurunkan dukungan layer lama → mitigasi: jalur upgrade skema terdokumentasi
  di `schemas/README.md` (unduh manual, diff, review, ubah `TL_LAYER`, regenerasi).

## Rencana migrasi

- M1: parser + generator mengikuti aturan §Keputusan; fixture CRC termasuk `msg_container`.
- Kapan pun naik layer: proses manual terdokumentasi; perubahan `TL_LAYER` = perubahan kontrak
  minor yang dicatat di Status Board.

## Bukti atau referensi

- `schemas/README.md` (URL, tanggal, sha256, hasil verifikasi CRC, pemetaan nama).
- `core.telegram.org/mtproto/samples-auth_key`, `core.telegram.org/api/srp` (via probe run
  `51007707501`).
- Hasil pencarian: `channels.editAbout`/`channelAdminRights` absen; `messages.editChatAbout`/
  `chatAdminRights` hadir di `schemas/api.tl`.

## Hubungan dengan kontrak dan milestone

- M1 (`tl-codegen`, `mtproto-core`, `mtproto-client`); test vector §19 Master Prompt.
- `schemas/**` dijaga eksklusif AGENT-CORE (Lampiran A §2.1).
