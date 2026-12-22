//! Codec wire TL: padding byte/string, Vector terkotak, batas DoS
//! (prompt §7.4 + §19).

use tl_codegen::MAX_TOTAL_BYTES;
use tl_codegen::codec::{BOOL_FALSE, BOOL_TRUE, CodecError, Flags, Reader, VECTOR_CTOR, Writer};

#[test]
fn bytes_padding_golden_vectors() {
    // Panjang 0: prefix 1 byte + 3 byte pad.
    let mut w = Writer::new();
    w.write_bytes(b"").unwrap();
    assert_eq!(w.into_vec(), vec![0, 0, 0, 0]);

    // len 1: [1, data, pad 2] — total 4.
    let mut w = Writer::new();
    w.write_bytes(b"a").unwrap();
    assert_eq!(w.into_vec(), vec![1, b'a', 0, 0]);

    // len 3: [3, data, pad 0].
    let mut w = Writer::new();
    w.write_bytes(b"abc").unwrap();
    assert_eq!(w.into_vec(), vec![3, b'a', b'b', b'c']);

    // len 4: [4, data, pad 3].
    let mut w = Writer::new();
    w.write_bytes(b"abcd").unwrap();
    assert_eq!(w.into_vec(), vec![4, b'a', b'b', b'c', b'd', 0, 0, 0]);
}

#[test]
fn bytes_length_prefix_rules() {
    // len < 254 → prefix 1 byte.
    let mut w = Writer::new();
    w.write_bytes(&vec![7u8; 253]).unwrap();
    let raw = w.into_vec();
    assert_eq!(raw[0], 253);
    assert_eq!(raw.len(), 1 + 253 + 2); // pad 2

    // len 254 → prefix 254 + u24 LE.
    let mut w = Writer::new();
    w.write_bytes(&vec![7u8; 254]).unwrap();
    let raw = w.into_vec();
    assert_eq!(&raw[..4], &[254, 254, 0, 0]);
    assert_eq!(raw.len(), 4 + 254 + 2); // pad 2

    // Prefix 255 tidak valid (TL hanya 0..=253 dan 254).
    let mut r = Reader::new(&[255, 0, 0, 0]).unwrap();
    let err = r.read_bytes().expect_err("255 harus ditolak");
    assert!(matches!(err, CodecError::InvalidLengthPrefix { value: 255 }));
}

#[test]
fn bytes_roundtrip_across_boundaries() {
    for len in [0usize, 1, 3, 4, 5, 253, 254, 255, 1000] {
        let data: Vec<u8> = (0..len).map(|i| (i % 251) as u8).collect();
        let mut w = Writer::new();
        w.write_bytes(&data).unwrap();
        let raw = w.into_vec();
        let mut r = Reader::new(&raw).unwrap();
        assert_eq!(r.read_bytes().unwrap(), data, "len {len}");
        r.finish().unwrap();
    }
}

#[test]
fn string_roundtrip_and_utf8() {
    let mut w = Writer::new();
    w.write_string("héllo, dunia!").unwrap();
    let raw = w.into_vec();
    let mut r = Reader::new(&raw).unwrap();
    assert_eq!(r.read_string().unwrap(), "héllo, dunia!");
    r.finish().unwrap();

    // Bukan UTF-8 valid.
    let mut r = Reader::new(&[1, 0xff, 0, 0]).unwrap();
    let err = r.read_string().expect_err("harus ditolak");
    assert!(matches!(err, CodecError::InvalidUtf8));
}

#[test]
fn vector_boxed_header_and_limits() {
    // Golden: vector#1cb5c415 + count 2 + dua int.
    let mut w = Writer::new();
    w.write_vector_len(2).unwrap();
    w.write_u32(1).unwrap();
    w.write_u32(2).unwrap();
    assert_eq!(
        w.into_vec(),
        vec![
            0x15, 0xc4, 0xb5, 0x1c, 0x02, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x02, 0x00,
            0x00, 0x00,
        ]
    );

    // Count raksasa ditolak SEBELUM membaca elemen apa pun.
    let mut r = Reader::new(&[0x15, 0xc4, 0xb5, 0x1c, 0xff, 0xff, 0xff, 0xff]).unwrap();
    let err = r.read_vector_len().expect_err("harus ditolak");
    assert!(matches!(
        err,
        CodecError::VectorLimit {
            count,
            max: _
        } if count == u32::MAX as usize
    ));

    // Writer menolak count di atas batas.
    let mut w = Writer::new();
    let err = w
        .write_vector_len(tl_codegen::MAX_VECTOR_LEN + 1)
        .expect_err("harus ditolak");
    assert!(matches!(err, CodecError::VectorLimit { .. }));

    // Ctor salah.
    let mut r = Reader::new(&[0, 0, 0, 0, 0, 0, 0, 0]).unwrap();
    let err = r.read_vector_len().expect_err("harus ditolak");
    assert!(matches!(err, CodecError::InvalidVectorCtor { .. }));
}

#[test]
fn vector_items_roundtrip() {
    let mut w = Writer::new();
    w.write_vector_len(3).unwrap();
    for value in [10u32, 20, 30] {
        w.write_u32(value).unwrap();
    }
    let raw = w.into_vec();
    let mut r = Reader::new(&raw).unwrap();
    let items = r
        .read_vector(|reader| reader.read_u32())
        .unwrap();
    assert_eq!(items, vec![10, 20, 30]);
    r.finish().unwrap();
}

#[test]
fn bool_ctor_golden_and_rejection() {
    let mut w = Writer::new();
    w.write_bool(true).unwrap();
    w.write_bool(false).unwrap();
    assert_eq!(
        w.into_vec(),
        vec![0xb5, 0x75, 0x72, 0x99, 0x37, 0x97, 0x79, 0xbc]
    );
    assert_eq!(BOOL_TRUE, 0x9972_75b5);
    assert_eq!(BOOL_FALSE, 0xbc79_9737);
    assert_eq!(VECTOR_CTOR, 0x1cb5_c415);

    let mut r = Reader::new(&[1, 0, 0, 0]).unwrap();
    let err = r.read_bool().expect_err("harus ditolak");
    assert!(matches!(err, CodecError::InvalidBool { value: 1 }));
}

#[test]
fn truncated_reads_are_rejected() {
    let mut r = Reader::new(&[1, 2]).unwrap();
    let err = r.read_u32().expect_err("harus ditolak");
    assert!(matches!(
        err,
        CodecError::Truncated {
            needed: 4,
            remaining: 2
        }
    ));

    let mut r = Reader::new(&[5, b'a', b'b']).unwrap();
    let err = r.read_bytes().expect_err("harus ditolak");
    assert!(matches!(err, CodecError::Truncated { .. }));
}

#[test]
fn trailing_bytes_policy() {
    let mut r = Reader::new(&[1, 0, 0, 0, 9]).unwrap();
    assert_eq!(r.read_u32().unwrap(), 1);
    let err = r.finish().expect_err("harus ditolak");
    assert!(matches!(
        err,
        CodecError::TrailingBytes {
            trailing: 1
        }
    ));

    let mut r = Reader::new(&[1, 0, 0, 0]).unwrap();
    r.read_u32().unwrap();
    r.finish().unwrap();
}

#[test]
fn flags_bit_access_is_bounds_checked() {
    let mut flags = Flags::default();
    flags.set(0, true);
    flags.set(31, true);
    flags.set(32, true); // no-op, tanpa panik
    assert!(flags.get(0));
    assert!(flags.get(31));
    assert!(!flags.get(32));
    assert_eq!(flags.to_bits(), 0x8000_0001);
    assert!(!Flags::from_bits(0).get(99));

    let mut w = Writer::new();
    w.write_flags(flags).unwrap();
    let raw = w.into_vec();
    let mut r = Reader::new(&raw).unwrap();
    assert_eq!(r.read_flags().unwrap(), flags);
    r.finish().unwrap();
}

#[test]
fn numeric_and_float_roundtrip() {
    let mut w = Writer::new();
    w.write_u64(0x0123_4567_89ab_cdef).unwrap();
    w.write_f64(-2.5).unwrap();
    let raw = w.into_vec();
    let mut r = Reader::new(&raw).unwrap();
    assert_eq!(r.read_u64().unwrap(), 0x0123_4567_89ab_cdef);
    assert_eq!(r.read_f64().unwrap(), -2.5);
    r.finish().unwrap();
}

#[test]
fn oversized_input_is_rejected() {
    let data = vec![0u8; MAX_TOTAL_BYTES + 1];
    let err = Reader::new(&data).expect_err("harus ditolak");
    assert!(matches!(err, CodecError::InputLimit { .. }));
}

#[test]
fn writer_respects_total_limit() {
    let mut w = Writer::new();
    w.write_bytes(&vec![0u8; 100]).unwrap();
    assert!(!w.is_empty());
    assert_eq!(w.len(), 104); // 1 + 100 + pad 3

    // Menulis melampaui total byte ditolak.
    let mut w = Writer::new();
    let err = w
        .write_bytes(&vec![0u8; MAX_TOTAL_BYTES])
        .expect_err("harus ditolak");
    assert!(matches!(err, CodecError::LengthLimit { .. }));
}
