# schemas/ — Skema TL Resmi + Provenance

Folder ini dimiliki eksklusif AGENT-CORE (Lampiran A §2.1). Perubahan skema HANYA lewat
review manual — jangan pernah memperbarui otomatis (Master Prompt §7.2).

## 1. Berkas

| Berkas | Sumber (URL resmi) | Diunduh | Layer | sha256 | Ukuran |
| --- | --- | --- | --- | --- | --- |
| `api.tl` | `https://core.telegram.org/schema` | 2026-12-22 oleh CI probe run [`51007707501`](https://github.com/akunaiku2-ux/PROYEK-TEL-RUS/actions/runs/51007707501) | **225** (label "Layer 225" pada halaman) | `13d9c9f4a4ecc7282725b5a558f719cea5af0c3bafcf62531cac3a18bfaca046` | 267.860 byte / 2.975 baris |
| `mtproto.tl` | `https://core.telegram.org/schema/mtproto` | 2026-12-22, run sama | (skema MTProto internal) | `b3ef6a9533b772fdcf2a6d8dd236092f799ad8907ab4ca2615e42bded246da4c` | 3.942 byte / 83 baris |

Konstanta generator: `tl_codegen::TL_LAYER = 225`.

> **Catatan layer:** skema `td/telegram-tdesktop` (`api.tl`, `// LAYER 237`, dari
> `raw.githubusercontent.com/td/telegram-tdesktop`) juga pernah diunduh probe dan berisi
> superset (2.706 vs 2.356 constructor; seluruh id di `api.tl` hadir identik di sana).
> Master Prompt §7.2 menetapkan sumber `core.telegram.org`, sehingga **layer 225 yang
> dipakai**; upgrade ke layer lebih baru = proses manual §4.

## 2. Verifikasi CRC32 (dijalankan 2026-12-22 atas kedua file)

Aturan normalisasi yang divalidasi (akan diuji ulang sebagai fixture `tl-codegen` di M1):

1. `strip()` baris, buang `;` di akhir.
2. Buang `#<hex-id>` **pertama** saja (id constructor).
3. Flag `:flags.N?true` tanpa payload → hilangkan seluruh tokennya.
4. `:bytes`/`?bytes` → `:string`/`?string` (equivalen wire).
5. `{` `}` `<` `>` → spasi tunggal (tanpa collapse spasi lain).
6. `%Name` → `name` (buang `%`, huruf pertama kecil) — contoh: `vector<%Message>` →
   `vector message` (kasus `msg_container#73f1f8dc`).
7. `crc32` (ISO-HDLC/zlib) atas hasilnya harus sama dengan id di skema.

Hasil: **2.401 / 2.402 definisi cocok** dengan aturan di atas; satu-satunya kasus khusus
`msg_container` diselesaikan oleh butir 6 (diverifikasi cocok `73f1f8dc`). Tidak ada
mismatch lain.

## 3. Pemetaan nama (permintaan Master Prompt §7 → nama skema nyata)

| Nama di Master Prompt | Status di skema resmi | Nama yang dipakai |
| --- | --- | --- |
| `channels.editAbout` | **tidak ada** di `api.tl` layer 225 maupun tdesktop 237 | `messages.editChatAbout` |
| `channelAdminRights` | sudah diganti nama | `chatAdminRights` |
| `p_q_inner_data` (bentuk dasar) | tidak ada; hanya `_dc` dan `_temp_dc` | `p_q_inner_data_dc` / `p_q_inner_data_temp_dc` |
| `server_DH_params_fail` | tidak ada di `mtproto.tl` resmi | ditangani sebagai error transport (restart handshake) |
| sisanya (daftar §7) | **ada semua** di `api.tl`/`mtproto.tl` | sama |

## 4. Prosedur upgrade skema (manual, wajib review)

1. Unduh dari `core.telegram.org/schema` (+ `/mtproto`) via CI (bukan dari sandbox).
2. Bandingkan `sha256` + diff baris; catat layer baru (label pada halaman).
3. Jalankan verifikasi CRC (§2) — semua id harus cocok.
4. Cocokkan ulang subset §7 (tambahkan nama baru bila ada), perbarui `TL_LAYER`.
5. Regenerasi fixture `tl-codegen`, jalankan `ci-rust.yml`.
6. Catat perubahan di ADR/Status Board; bila memengaruhi kontrak → keputusan kontrak minor.

## 5. Subset yang dipakai engine (tree-shaking)

Daftar eksak mengikuti Master Prompt §7 (MTProto core, init/system, auth/account,
users/peers/channels/admin, messages/media/files/updates) dengan pemetaan §3. Saat M1,
`tl-codegen` menghasilkan tipe hanya untuk tipe yang terjangkau dari daftar root tersebut;
daftar hasil akhir dicatat di sini sebagai bagian dari review subset.

## 6. Test vector resmi (untuk M1+)

Diunduh probe (run `51007707501`) dari halaman resmi dan dipakai sebagai fixture:

- `core.telegram.org/mtproto/samples-auth_key` — handshake langkah 1–9 lengkap dengan
  `nonce`, `server_nonce`, `pq`, `p`, `q`, `new_nonce`, `b`, `g_b`, `auth_key`,
  `tmp_aes_key/iv`, `encrypted_answer`, `dh_gen_ok.new_nonce_hash1` (bukti CRC & AES-IGE
  & RSA_PAD).
- `core.telegram.org/api/srp` — SRP-6a 2FA (H, PH1, PH2, u, k, M1/M2).
- Vektor AES-256-IGE, Pollard's rho (`0x17ed48941a08f981`), batas string padding
  (`0,1,3,4,252,253,254,255,1000`) — diwajibkan Master Prompt §19.

Salinan byte fixture akan disimpan di `schemas/vectors/` bersamaan dengan implementasi M1
(bukan di M0 — belum ada kode yang memakainya).
