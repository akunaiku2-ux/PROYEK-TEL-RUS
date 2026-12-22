//! Batas dekompresi `gzip_packed` (Master Prompt §19).

use flate2::Compression;
use flate2::write::GzEncoder;
use mtproto_core::CoreError;
use mtproto_core::GZIP_MAX_DECOMPRESSED_BYTES;
use mtproto_core::gzip;
use std::io::Write;

fn compress(data: &[u8]) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(data).expect("tulis gzip");
    encoder.finish().expect("selesai gzip")
}

#[test]
fn gzip_roundtrip() {
    let payload = b"TelRus Drive -- payload gzip_packed resmi";
    let compressed = compress(payload);
    let restored = gzip::decompress(&compressed).expect("dekompres");
    assert_eq!(&restored[..], &payload[..]);
    let empty = compress(b"");
    let restored_empty = gzip::decompress(&empty).expect("kosong");
    assert!(restored_empty.is_empty());
}

#[test]
fn gzip_bomb_melebihi_batas_ditolak() {
    let payload = vec![0u8; GZIP_MAX_DECOMPRESSED_BYTES + 1024];
    let compressed = compress(&payload);
    assert!(compressed.len() < payload.len(), "harus terkompresi");
    let result = gzip::decompress(&compressed);
    let err = result.expect_err("harus ditolak");
    assert!(matches!(err, CoreError::Gzip(_)));
}

#[test]
fn gzip_stream_rusak_ditolak() {
    let mut compressed = compress(b"konten valid");
    compressed.truncate(compressed.len() / 2);
    assert!(gzip::decompress(&compressed).is_err());
    assert!(gzip::decompress(b"bukan-gzip").is_err());
    assert!(gzip::decompress(&[]).is_err());
}
