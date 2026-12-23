//! Matriks uji TDE1 (Master Prompt §19): ukuran wajib `0B, 1B, 1MiB-1,
//! 1MiB, 1MiB+1, 3.5MiB`, seek O(1) acak, tolak tamper/susun-ulang/truncate.

use std::io::{Cursor, Read, Seek, SeekFrom};

use drive_crypto::error::Tde1Error;
use drive_crypto::tde1::{
    ENCODED_FRAME_BYTES, FRAME_PLAIN_BYTES, TDE1_HEADER_BYTES, Tde1Key, Tde1Reader, Tde1Writer,
    ciphertext_start, encoded_file_size,
};

const MIB: usize = 1_048_576;

fn key() -> Tde1Key {
    Tde1Key::from_bytes([0x42; 32])
}

fn salt() -> [u8; 8] {
    [0x11; 8]
}

/// Enkripsi plain → blob mentah (salt deterministik).
fn encrypt(data: &[u8]) -> Vec<u8> {
    let mut writer = Tde1Writer::begin(Vec::new(), key(), salt()).expect("header");
    writer.write_plain(data).expect("tulis plain");
    writer.finish().expect("finish")
}

/// Dekripsi penuh lewat jalur `Read` (happy path).
fn decrypt(blob: &[u8]) -> Vec<u8> {
    let mut reader = Tde1Reader::open(Cursor::new(blob.to_vec()), key()).expect("header valid");
    let mut out = Vec::new();
    reader.read_to_end(&mut out).expect("baca plain");
    out
}

/// Dekripsi dengan error bertipe (jalur penolakan).
fn decrypt_typed(blob: &[u8]) -> Result<Vec<u8>, Tde1Error> {
    let mut reader = Tde1Reader::open(Cursor::new(blob.to_vec()), key())?;
    let mut out = Vec::new();
    loop {
        let mut chunk = [0u8; 64 * 1024];
        let n = reader.read_plain(&mut chunk)?;
        if n == 0 {
            break;
        }
        out.extend_from_slice(&chunk[..n]);
    }
    Ok(out)
}

/// Round-trip seluruh ukuran wajib matriks pengujian §19.
#[test]
fn roundtrip_ukuran_wajib() {
    let sizes = [
        0usize,
        1,
        MIB - 1,
        MIB,
        MIB + 1,
        3 * MIB + MIB / 2, // 3.5 MiB
    ];
    for (i, &size) in sizes.iter().enumerate() {
        let plain: Vec<u8> = (0..size).map(|j| (j % 251) as u8).collect();
        let blob = encrypt(&plain);
        assert_eq!(
            blob.len() as u64,
            encoded_file_size(size as u64),
            "ukuran ter-encode salah untuk plain={size}"
        );
        let back = decrypt(&blob);
        assert_eq!(back, plain, "roundtrip gagal plain={size} (kasus {i})");
    }
}

/// Header 13 byte + layout frame tervalidasi terhadap encoding aktual (§10.2:
/// "rumus ukuran frame dan seek harus divalidasi terhadap encoding aktual").
#[test]
fn header_dan_layout_frame_aktual() {
    let plain = vec![7u8; MIB + 1];
    let blob = encrypt(&plain);
    assert_eq!(&blob[..4], b"TDE1");
    assert_eq!(blob[4], 0x01);
    assert_eq!(&blob[5..13], &salt());

    // Frame pertama penuh: LEN_FIELD = 1_048_592 tanpa bit terakhir.
    let raw0 = u32::from_be_bytes([blob[13], blob[14], blob[15], blob[16]]);
    assert_eq!(raw0, (MIB + 16) as u32);
    // Frame kedua (1 byte): bit31 = is_last, cipher = 1 + 16.
    let off1 = ciphertext_start(1) as usize;
    let raw1 = u32::from_be_bytes([blob[off1], blob[off1 + 1], blob[off1 + 2], blob[off1 + 3]]);
    assert_eq!(raw1, (1 + 16) | (1 << 31));
    // Total file = header + dua frame; panjang benar-benar terukur.
    assert_eq!(
        blob.len(),
        TDE1_HEADER_BYTES + ENCODED_FRAME_BYTES as usize + 4 + 1 + 16
    );
    assert_eq!(blob.len() as u64, encoded_file_size(MIB as u64 + 1));
}

/// File kosong = header + SATU frame nol-byte `is_last` (membedakan dari
/// truncation setelah header).
#[test]
fn file_kosong_frame_nol_byte() {
    let blob = encrypt(b"");
    assert_eq!(blob.len(), TDE1_HEADER_BYTES + 4 + 16);
    let raw = u32::from_be_bytes([blob[13], blob[14], blob[15], blob[16]]);
    assert_eq!(raw, 16 | (1 << 31), "frame kosong terakhir wajib is_last");
    let plain = decrypt(&blob);
    assert!(plain.is_empty());
    // Baca kedua tetap kosong (sudah saw_last).
    let mut reader = Tde1Reader::open(Cursor::new(blob), key()).expect("header");
    let mut buf = [0u8; 4];
    assert_eq!(reader.read_plain(&mut buf).expect("baca"), 0);
}

/// Seek O(1): posisi stream = `13 + idx * 1_048_596` (rumus vs aktual) dan
/// isi yang dibaca persis slice plain pada offset tersebut.
#[test]
fn seek_o1_acak_valid() {
    let plain: Vec<u8> = (0..(3 * MIB + 1234)).map(|j| (j % 253) as u8).collect();
    let blob = encrypt(&plain);
    // Rumus posisi ciphertext (bukti formula — independen dari buffering I/O).
    assert_eq!(ciphertext_start(0), TDE1_HEADER_BYTES as u64);
    assert_eq!(
        ciphertext_start(1),
        TDE1_HEADER_BYTES as u64 + ENCODED_FRAME_BYTES as u64
    );
    assert_eq!(
        ciphertext_start(2),
        TDE1_HEADER_BYTES as u64 + 2 * ENCODED_FRAME_BYTES as u64
    );
    let offsets = [
        0u64,
        1,
        FRAME_PLAIN_BYTES as u64 - 1,
        FRAME_PLAIN_BYTES as u64,
        FRAME_PLAIN_BYTES as u64 + 1,
        2 * FRAME_PLAIN_BYTES as u64 - 1,
        2 * FRAME_PLAIN_BYTES as u64,
        (plain.len() - 1) as u64,
    ];
    for &off in &offsets {
        let mut reader = Tde1Reader::open(Cursor::new(blob.clone()), key()).expect("header");
        let got = reader.seek_plain(off).expect("seek");
        assert_eq!(got, off);
        assert_eq!(reader.plain_position(), off, "posisi plain offset {off}");
        // Validasi isi: baca sisa == plain[off..] — inilah bukti formula seek
        // benar (posisi stream I/O internal = buffering frame, bukan kontrak).
        let mut reader = Tde1Reader::open(Cursor::new(blob.clone()), key()).expect("header");
        reader.seek_plain(off).expect("seek");
        let mut rest = Vec::new();
        reader.read_to_end(&mut rest).expect("baca sisa");
        assert_eq!(rest, &plain[off as usize..], "isi seek salah offset {off}");
    }
}

/// Byte ciphertext dimodifikasi → tag AEAD gagal.
#[test]
fn tamper_ditolak() {
    let plain = vec![9u8; MIB + 10];
    let mut blob = encrypt(&plain);
    let mid = TDE1_HEADER_BYTES + 100;
    blob[mid] ^= 0x5A;
    let err = decrypt_typed(&blob).expect_err("tamper harus ditolak");
    assert_eq!(err, Tde1Error::AuthTagMismatch);
}

/// Dua frame ditukar urutannya → AAD idx tidak cocok → gagal.
#[test]
fn susun_ulang_ditolak() {
    let plain = vec![3u8; MIB + 64];
    let blob = encrypt(&plain);
    let split = TDE1_HEADER_BYTES + ENCODED_FRAME_BYTES as usize;
    let mut swapped = Vec::with_capacity(blob.len());
    swapped.extend_from_slice(&blob[..TDE1_HEADER_BYTES]);
    swapped.extend_from_slice(&blob[split..]);
    swapped.extend_from_slice(&blob[TDE1_HEADER_BYTES..split]);
    let err = decrypt_typed(&swapped).expect_err("reorder harus ditolak");
    assert_eq!(err, Tde1Error::AuthTagMismatch);
}

/// Frame terakhir dibuang → `MissingLastFrame`; dipotong tengah → `TruncatedFrame`.
#[test]
fn truncate_ditolak() {
    let plain = vec![5u8; MIB + 100];
    let blob = encrypt(&plain);
    // Potong seluruh frame terakhir (file berhenti setelah frame penuh).
    let cut_last = &blob[..TDE1_HEADER_BYTES + ENCODED_FRAME_BYTES as usize];
    assert_eq!(
        decrypt_typed(cut_last).expect_err("frame hilang"),
        Tde1Error::MissingLastFrame
    );
    // Potong 10 byte terakhir frame terakhir (tengah cipher).
    let cut_mid = &blob[..blob.len() - 10];
    assert!(matches!(
        decrypt_typed(cut_mid).expect_err("terpotong"),
        Tde1Error::TruncatedFrame { .. }
    ));
}

/// Header/len field rusak → varian error spesifik.
#[test]
fn malformed_ditolak() {
    let plain = vec![1u8; 64];
    let blob = encrypt(&plain);

    let mut bad_magic = blob.clone();
    bad_magic[0] = b'X';
    assert_eq!(
        decrypt_typed(&bad_magic).expect_err("magic"),
        Tde1Error::BadMagic
    );

    let mut bad_ver = blob.clone();
    bad_ver[4] = 0x09;
    assert_eq!(
        decrypt_typed(&bad_ver).expect_err("versi"),
        Tde1Error::UnsupportedVersion {
            got: 0x09,
            supported: 0x01
        }
    );

    // LEN_FIELD < tag (5 byte) — tidak mungkin sah.
    let mut bad_len = blob.clone();
    bad_len[13..17].copy_from_slice(&5u32.to_be_bytes());
    assert_eq!(
        decrypt_typed(&bad_len).expect_err("len kecil"),
        Tde1Error::MalformedFrame { raw: 5 }
    );

    // LEN_FIELD cipher melebihi batas frame (1_048_593 > 1_048_592).
    let mut huge_len = blob.clone();
    let huge = (MIB + 17) as u32;
    huge_len[13..17].copy_from_slice(&huge.to_be_bytes());
    assert_eq!(
        decrypt_typed(&huge_len).expect_err("len besar"),
        Tde1Error::MalformedFrame { raw: huge }
    );
}

/// Salt acak OS dua kali berturut hampir pasti berbeda (unik per file §10.3).
#[test]
fn salt_acak_unik() {
    let a = drive_crypto::tde1::random_file_salt().expect("salt a");
    let b = drive_crypto::tde1::random_file_salt().expect("salt b");
    assert_ne!(a, b);
    // Kunci/salt sama → nonce sama; salt beda → cipher beda.
    let p = b"konten";
    let mut w1 = Tde1Writer::begin(Vec::new(), key(), a).expect("w1");
    w1.write_plain(p).expect("tulis");
    let b1 = w1.finish().expect("selesai");
    let mut w2 = Tde1Writer::begin(Vec::new(), key(), b).expect("w2");
    w2.write_plain(p).expect("tulis");
    let b2 = w2.finish().expect("selesai");
    assert_ne!(b1, b2, "salt berbeda wajib menghasilkan cipher berbeda");
}

/// Tulis melewati batas ukuran file → `FileTooLarge` (tanpa alokasi raksasa:
/// lewati lewat guard `plain_written` bertahap tidak mungkin — uji langsung
/// pada guard konstanta + rumus).
#[test]
fn batas_konstanta_konsisten() {
    assert_eq!(FRAME_PLAIN_BYTES, 1_048_576);
    assert_eq!(ENCODED_FRAME_BYTES, 1_048_596);
    assert_eq!(ciphertext_start(0), 13);
    // encoded_file_size jenuh untuk input ekstrem (tanpa overflow panic).
    let huge = encoded_file_size(u64::MAX);
    assert!(huge >= u64::MAX - 16);
}

/// `SeekFrom::Start` pada I/O bawah tetap bebas — `seek_plain` memakai
/// posisi internal sendiri; uji interop read biasa setelah seek.
#[test]
fn read_setelah_seek_plain() {
    let plain: Vec<u8> = (0..MIB * 2).map(|j| (j % 199) as u8).collect();
    let blob = encrypt(&plain);
    let mut reader = Tde1Reader::open(Cursor::new(blob), key()).expect("header");
    reader.seek_plain(10).expect("seek");
    let mut buf = [0u8; 8];
    let n = reader.read_plain(&mut buf).expect("baca");
    assert_eq!(n, 8);
    assert_eq!(&buf[..], &plain[10..18]);
    assert_eq!(reader.plain_position(), 18);
    // Raw stream bisa dipakai ulang untuk keperluan diagnostik.
    let mut raw = reader.into_inner();
    raw.seek(SeekFrom::Start(0)).expect("rewind");
    let mut magic = [0u8; 4];
    raw.read_exact(&mut magic).expect("magic");
    assert_eq!(&magic, b"TDE1");
}
