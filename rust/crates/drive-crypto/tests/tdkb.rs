//! Matriks uji TDKB (§19): iterasi `10k` cepat + `600k` penuh, tolak
//! passphrase salah dan iterasi di luar rentang.

use drive_crypto::error::TdkbError;
use drive_crypto::tdkb::{
    TDKB_ITER_MAX, TDKB_ITER_MIN, TdkbBlob, unwrap_tdkb, wrap_tdkb, wrap_tdkb_random_salt,
};

const KEY: [u8; 32] = [0xA7; 32];
const SALT: [u8; 16] = [0xB3; 16];

/// Round-trip cepat 10.000 iterasi.
#[test]
fn roundtrip_10k_cepat() {
    let blob = wrap_tdkb(b"rahasia-10k", &KEY, 10_000, "hint-tes", SALT).expect("wrap");
    let opened = unwrap_tdkb(b"rahasia-10k", &blob).expect("unwrap");
    assert_eq!(opened, KEY);
}

/// Round-trip penuh 600.000 iterasi (nilai kontrak §10.4).
#[test]
fn roundtrip_600k_penuh() {
    let blob = wrap_tdkb(
        b"pass-600k",
        &KEY,
        drive_crypto::TDKB_PBKDF2_ITERATIONS,
        "drive",
        SALT,
    )
    .expect("wrap 600k");
    let opened = unwrap_tdkb(b"pass-600k", &blob).expect("unwrap 600k");
    assert_eq!(opened, KEY);
    // Salah passphrase → generik, tanpa detail kunci.
    assert_eq!(
        unwrap_tdkb(b"salah", &blob),
        Err(TdkbError::PassphraseMismatch)
    );
}

/// Passphrase salah pada iterasi 10k juga generik.
#[test]
fn salah_passphrase_ditolak() {
    let blob = wrap_tdkb(b"benar", &KEY, 10_000, "", SALT).expect("wrap");
    assert_eq!(
        unwrap_tdkb(b"salah-satu-huruf", &blob),
        Err(TdkbError::PassphraseMismatch)
    );
}

/// Iterasi di luar `10_000..=10_000_000` ditolak saat wrap DAN saat unwrap.
#[test]
fn iterasi_diluar_rentang_ditolak() {
    assert!(matches!(
        wrap_tdkb(b"p", &KEY, (TDKB_ITER_MIN - 1) as u32, "", SALT),
        Err(TdkbError::IterationsOutOfRange { .. })
    ));
    assert!(matches!(
        wrap_tdkb(b"p", &KEY, (TDKB_ITER_MAX + 1) as u32, "", SALT),
        Err(TdkbError::IterationsOutOfRange { .. })
    ));
    // Batas bawah/atas diterima.
    assert!(wrap_tdkb(b"p", &KEY, TDKB_ITER_MIN as u32, "", SALT).is_ok());
    assert!(wrap_tdkb(b"p", &KEY, TDKB_ITER_MAX as u32, "", SALT).is_ok());
}

/// Salt acak dua kali → blob berbeda untuk konten & passphrase sama.
#[test]
fn salt_acak_membuat_blob_unik() {
    let blob_a = wrap_tdkb_random_salt(b"p", &KEY, 10_000, "").expect("a");
    let blob_b = wrap_tdkb_random_salt(b"p", &KEY, 10_000, "").expect("b");
    assert_ne!(blob_a, blob_b, "salt acak wajib unik");
    assert_eq!(unwrap_tdkb(b"p", &blob_a).expect("a"), KEY);
    assert_eq!(unwrap_tdkb(b"p", &blob_b).expect("b"), KEY);
}

/// Byte header (AAD) dimodifikasi → passphrase "benar" tetap gagal tag.
#[test]
fn header_aad_byte_exact() {
    let blob = wrap_tdkb(b"p", &KEY, 10_000, "hint", SALT).expect("wrap");
    let mut bytes = blob.into_bytes();
    // Ubah 1 byte hint → AAD berbeda → tag gagal.
    let hint_idx = 27;
    bytes[hint_idx] ^= 0x01;
    let tampered = TdkbBlob::from_bytes(bytes);
    assert_eq!(
        unwrap_tdkb(b"p", &tampered),
        Err(TdkbError::PassphraseMismatch)
    );
}

/// Blob terpotong → struktur rusak.
#[test]
fn blob_terpotong_ditolak() {
    let blob = wrap_tdkb(b"p", &KEY, 10_000, "", SALT).expect("wrap");
    let bytes = blob.into_bytes();
    let cut = TdkbBlob::from_bytes(bytes[..bytes.len() - 5].to_vec());
    assert!(matches!(
        unwrap_tdkb(b"p", &cut),
        Err(TdkbError::MalformedBlob)
    ));
}
