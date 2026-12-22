//! Tes lapisan record, KDF, AES-256-IGE, dan msg_id terhadap vektor resmi
//! (`fixtures/*.json` dari core.telegram.org) plus kasus negatif sintetis.

use std::collections::HashMap;

use serde::Deserialize;

use mtproto_core::CoreError;
use mtproto_core::binary;
use mtproto_core::ige;
use mtproto_core::kdf;
use mtproto_core::kdf::Direction;
use mtproto_core::msg_id;
use mtproto_core::record;

const KDF_FIXTURE: &str = include_str!("fixtures/kdf_vectors.json");
const HANDSHAKE_FIXTURE: &str = include_str!("fixtures/handshake_vectors.json");

#[derive(Deserialize)]
struct KdfFixture {
    auth_key_hex: String,
    inner_hex: String,
    directions: HashMap<String, DirectionExpect>,
}

#[derive(Deserialize)]
struct DirectionExpect {
    msg_key_hex: String,
    aes_key_hex: String,
    aes_iv_hex: String,
}

#[derive(Deserialize)]
struct HandshakeFixture {
    constants: Constants,
}

#[derive(Deserialize)]
struct Constants {
    tmp_aes_key: String,
    tmp_aes_iv: String,
    answer_with_hash: String,
    encrypted_answer: String,
}

fn decode_hex(text: &str) -> Vec<u8> {
    assert!(text.len().is_multiple_of(2), "hex harus genap");
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).expect("hex valid"))
        .collect()
}

fn hex_of(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

fn sample_auth_key() -> Vec<u8> {
    (0..=255u8).collect()
}

fn sample_params(direction: Direction, body: &[u8]) -> record::SealParams<'_> {
    record::SealParams {
        direction,
        server_salt: [1, 2, 3, 4, 5, 6, 7, 8],
        session_id: 0x1122_3344_5566_7788,
        msg_id: 0x6170_466A_0000_0000,
        seq_no: 7,
        body,
        padding: &[0xAA; 64],
    }
}

#[test]
fn kdf_matches_official_vectors() {
    let fixture: KdfFixture = serde_json::from_str(KDF_FIXTURE).expect("fixture parse");
    let auth_key = decode_hex(&fixture.auth_key_hex);
    let inner = decode_hex(&fixture.inner_hex);
    for (name, direction) in [
        ("client_to_server", Direction::ClientToServer),
        ("server_to_client", Direction::ServerToClient),
    ] {
        let expected = fixture.directions.get(name).expect("arah ada");
        let keys = kdf::derive(&auth_key, direction, &inner).expect("derive");
        assert_eq!(
            hex_of(&keys.msg_key),
            expected.msg_key_hex,
            "msg_key {name}"
        );
        assert_eq!(
            hex_of(&keys.aes_key),
            expected.aes_key_hex,
            "aes_key {name}"
        );
        assert_eq!(hex_of(&keys.aes_iv), expected.aes_iv_hex, "aes_iv {name}");
        let other = match direction {
            Direction::ClientToServer => Direction::ServerToClient,
            Direction::ServerToClient => Direction::ClientToServer,
        };
        let other_keys = kdf::derive(&auth_key, other, &inner).expect("derive");
        assert_ne!(keys.msg_key, other_keys.msg_key, "pisah arah {name}");
    }
}

#[test]
fn ige_matches_official_handshake_vector() {
    let fixture: HandshakeFixture = serde_json::from_str(HANDSHAKE_FIXTURE).expect("fixture parse");
    let key = decode_hex(&fixture.constants.tmp_aes_key);
    let iv = decode_hex(&fixture.constants.tmp_aes_iv);
    let plain = decode_hex(&fixture.constants.answer_with_hash);
    let cipher = decode_hex(&fixture.constants.encrypted_answer);
    assert_eq!(plain.len() % 16, 0, "vektor resmi kelipatan blok");
    let mut buf = plain.clone();
    ige::encrypt(&key, &iv, &mut buf).expect("ige encrypt");
    assert_eq!(buf, cipher, "cipher resmi AES-256-IGE");
    ige::decrypt(&key, &iv, &mut buf).expect("ige decrypt");
    assert_eq!(buf, plain, "roundtrip IGE");
}

#[test]
fn record_roundtrip_preserves_fields() {
    let layer = record::RecordLayer::new(&sample_auth_key()).expect("layer");
    let body: &[u8] = b"\x54\x69\x79\xa7\x01\x00\x00\x00";
    let params = sample_params(Direction::ClientToServer, body);
    let packet = layer.seal(&params).expect("seal");
    assert_eq!(packet.len() % 16, 8, "auth_key_id + msg_key = 24 byte");
    let opened = layer
        .open(Direction::ClientToServer, &packet)
        .expect("open");
    assert_eq!(opened.server_salt, params.server_salt);
    assert_eq!(opened.session_id, params.session_id);
    assert_eq!(opened.msg_id, params.msg_id);
    assert_eq!(opened.seq_no, params.seq_no);
    assert_eq!(&opened.body[..], body);
}

#[test]
fn record_rejects_tampered_msg_key() {
    let layer = record::RecordLayer::new(&sample_auth_key()).expect("layer");
    let body: &[u8] = b"\x54\x69\x79\xa7";
    let packet = layer
        .seal(&sample_params(Direction::ClientToServer, body))
        .expect("seal");
    let mut tampered = packet;
    tampered[8] ^= 0x01;
    let err = layer
        .open(Direction::ClientToServer, &tampered)
        .expect_err("harus gagal");
    assert_eq!(err, CoreError::MsgKeyMismatch);
}

#[test]
fn record_rejects_foreign_auth_key() {
    let layer = record::RecordLayer::new(&sample_auth_key()).expect("layer");
    let foreign = record::RecordLayer::new(&[7u8; 256]).expect("layer asing");
    let body: &[u8] = b"\x54\x69\x79\xa7";
    let packet = layer
        .seal(&sample_params(Direction::ClientToServer, body))
        .expect("seal");
    let err = foreign
        .open(Direction::ClientToServer, &packet)
        .expect_err("harus gagal");
    assert_eq!(err, CoreError::AuthKeyIdMismatch);
}

#[test]
fn record_rejects_wrong_direction() {
    let layer = record::RecordLayer::new(&sample_auth_key()).expect("layer");
    let body: &[u8] = b"\x54\x69\x79\xa7";
    let packet = layer
        .seal(&sample_params(Direction::ClientToServer, body))
        .expect("seal");
    let err = layer
        .open(Direction::ServerToClient, &packet)
        .expect_err("harus gagal");
    assert_eq!(err, CoreError::MsgKeyMismatch);
}

#[test]
fn seal_padding_stays_within_spec() {
    let layer = record::RecordLayer::new(&sample_auth_key()).expect("layer");
    for body_len in [0usize, 1, 12, 13, 100, 101, 1000] {
        let body = vec![0x55u8; body_len];
        let params = record::SealParams {
            direction: Direction::ClientToServer,
            server_salt: [0; 8],
            session_id: 1,
            msg_id: 4,
            seq_no: 0,
            body: body.as_slice(),
            padding: &[0xBB; 1024],
        };
        let packet = layer.seal(&params).expect("seal");
        let inner_len = packet.len() - 8 - 16;
        assert_eq!(inner_len % 16, 0, "body {body_len}");
        let pad_len = inner_len - 32 - body_len;
        assert!(
            (record::PADDING_MIN..=record::PADDING_MAX).contains(&pad_len),
            "pad {pad_len} untuk body {body_len}"
        );
        let opened = layer
            .open(Direction::ClientToServer, &packet)
            .expect("open");
        assert_eq!(opened.body.len(), body_len);
    }
}

#[test]
fn unencrypted_roundtrip_and_rejection() {
    let body: &[u8] = b"\x60\x4e\xec\x5c";
    let packet = record::seal_unencrypted(0x1234, body).expect("seal");
    let opened = record::open_unencrypted(&packet).expect("open");
    assert_eq!(opened.msg_id, 0x1234);
    assert_eq!(&opened.body[..], body);
    let mut wrong = packet;
    wrong[0] = 1;
    let err = record::open_unencrypted(&wrong).expect_err("harus gagal");
    assert_eq!(err, CoreError::ExpectedUnencrypted);
}

#[test]
fn byte_reader_writer_roundtrip_and_truncation() {
    let mut writer = binary::ByteWriter::new();
    writer.write_u32(0xDEAD_BEEF);
    writer.write_u64(0x0123_4567_89AB_CDEF);
    writer.write_tl_bytes(b"telrus").expect("tl bytes");
    let data = writer.into_vec();
    let mut reader = binary::ByteReader::new(&data);
    assert_eq!(reader.read_u32().expect("u32"), 0xDEAD_BEEF);
    assert_eq!(reader.read_u64().expect("u64"), 0x0123_4567_89AB_CDEF);
    assert_eq!(reader.read_tl_bytes().expect("bytes"), &b"telrus"[..]);
    reader.finish().expect("habis");
    let mut short = binary::ByteReader::new(&data[..3]);
    let err = short.read_u32().expect_err("harus gagal");
    assert!(matches!(err, CoreError::Truncated { .. }));
}

#[test]
fn msg_id_parity_and_monotonicity() {
    assert!(msg_id::check_parity(8, true).is_ok());
    assert!(msg_id::check_parity(9, false).is_ok());
    assert_eq!(
        msg_id::check_parity(9, true),
        Err(CoreError::InvalidMsgId("parity"))
    );
    assert_eq!(
        msg_id::check_parity(8, false),
        Err(CoreError::InvalidMsgId("parity"))
    );
    let first = msg_id::next_client_msg_id(0, 1_700_000_000);
    assert_eq!(first, 1_700_000_000u64 << 32);
    assert_eq!(first % 4, 0);
    let second = msg_id::next_client_msg_id(first, 1_700_000_000);
    assert!(second > first);
    assert_eq!(second % 4, 0);
    let later = msg_id::next_client_msg_id(second, 1_700_000_010);
    assert!(later > second);
}

#[test]
fn msg_id_replay_window_rejects_duplicates_and_low_values() {
    let mut window = msg_id::MsgIdWindow::new();
    assert!(window.is_empty());
    window.insert(100).expect("pertama");
    window.insert(104).expect("kedua");
    assert_eq!(window.insert(104), Err(CoreError::MsgIdReplayed));
    assert_eq!(window.insert(96), Err(CoreError::MsgIdReplayed));
    window.insert(108).expect("ketiga");
    assert_eq!(window.len(), 3);
    for id in 0..msg_id::REPLAY_WINDOW {
        window.insert(200 + id as u64 * 4).expect("isi");
    }
    assert!(window.len() <= msg_id::REPLAY_WINDOW);
}

#[test]
fn msg_id_time_window() {
    let now = 1_700_000_000i64;
    let ok_id = (now as u64) << 32;
    assert!(msg_id::check_time_window(ok_id, now).is_ok());
    let future = ((now + 60) as u64) << 32;
    assert_eq!(
        msg_id::check_time_window(future, now),
        Err(CoreError::MsgIdTimeWindow)
    );
    let past = ((now - 600) as u64) << 32;
    assert_eq!(
        msg_id::check_time_window(past, now),
        Err(CoreError::MsgIdTimeWindow)
    );
}
