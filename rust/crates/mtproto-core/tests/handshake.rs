//! Tes handshake resmi terhadap vektor byte-level `samples-auth_key`
//! (core.telegram.org) — mereproduksi seluruh pertukaran dari fixture.

use num_bigint::BigUint;
use serde::Deserialize;
use sha2::{Digest, Sha256};

use mtproto_core::CoreError;
use mtproto_core::dh;
use mtproto_core::handshake::Handshake;
use mtproto_core::ige;
use mtproto_core::kdf;
use mtproto_core::pq;
use mtproto_core::rsa;
use mtproto_core::rsa::Keyring;

const HANDSHAKE_FIXTURE: &str = include_str!("fixtures/handshake_vectors.json");
/// `server_salt` resmi = new_nonce[0..8] XOR server_nonce[0..8].
const OFFICIAL_SERVER_SALT: &str = "DCA83ADAD47A014C";

#[derive(Deserialize)]
struct HandshakeFixture {
    constants: Constants,
    packets: Packets,
}

#[derive(Deserialize)]
struct Constants {
    nonce: String,
    new_nonce: String,
    b: String,
    dc: i32,
    g: u32,
    server_time: i64,
    dh_prime: String,
    g_a: String,
    auth_key: String,
    client_padding: String,
    pq_value: u64,
    p_value: u64,
    q_value: u64,
    fingerprints: Vec<String>,
    msg_id_req_pq: String,
    msg_id_req_dh: String,
    msg_id_set_client_dh: String,
}

#[derive(Deserialize)]
struct Packets {
    req_pq_multi_sent: String,
    res_pq_received: String,
    req_dh_params_sent: String,
    server_dh_params_ok_received: String,
    set_client_dh_params_sent: String,
    dh_gen_ok_received: String,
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

fn hex8(text: &str) -> [u8; 8] {
    decode_hex(text).try_into().expect("8 byte")
}

fn le_u64(text: &str) -> u64 {
    u64::from_le_bytes(hex8(text))
}

fn must<T>(result: Result<T, CoreError>, what: &str) -> T {
    match result {
        Ok(value) => value,
        Err(err) => panic!("{what}: {err}"),
    }
}

fn load_fixture() -> HandshakeFixture {
    serde_json::from_str(HANDSHAKE_FIXTURE).expect("fixture parse")
}

fn sample_handshake(fixture: &HandshakeFixture) -> Handshake {
    let nonce: [u8; 16] = decode_hex(&fixture.constants.nonce)
        .try_into()
        .expect("nonce 16");
    let new_nonce: [u8; 32] = decode_hex(&fixture.constants.new_nonce)
        .try_into()
        .expect("new_nonce 32");
    let b = decode_hex(&fixture.constants.b);
    let result = Handshake::new(nonce, new_nonce, &b, fixture.constants.dc);
    result.expect("handshake baru")
}

#[test]
fn req_pq_matches_official_sample_byte_exact() {
    let fixture = load_fixture();
    let hs = sample_handshake(&fixture);
    let msg_id = le_u64(&fixture.constants.msg_id_req_pq);
    let packet = must(hs.make_req_pq(msg_id), "req_pq");
    assert_eq!(hex_of(&packet), fixture.packets.req_pq_multi_sent);
}

#[test]
fn official_handshake_reproduces_byte_exact() {
    let fixture = load_fixture();
    let mut hs = sample_handshake(&fixture);
    let keyring = Keyring::production();
    let res_pq = decode_hex(&fixture.packets.res_pq_received);
    must(hs.handle_res_pq(&res_pq, keyring), "res_pq");
    let production_fp = i64::from_le_bytes(hex8("85FD64DE851D9DD0"));
    assert_eq!(hs.selected_fingerprint(), Some(production_fp));
    let random = vec![0x5Au8; 1024];
    let msg_id = le_u64(&fixture.constants.msg_id_req_dh);
    let req_packet = must(hs.make_req_dh_params(msg_id, &random), "req_dh");
    let official_req = decode_hex(&fixture.packets.req_dh_params_sent);
    assert_eq!(
        req_packet.len(),
        official_req.len(),
        "panjang req_DH_params"
    );
    let server_dh = decode_hex(&fixture.packets.server_dh_params_ok_received);
    must(hs.handle_server_dh_params(&server_dh), "server_dh");
    let info = hs.server_dh().expect("info server dh");
    assert_eq!(info.server_time, fixture.constants.server_time);
    assert_eq!(info.g, BigUint::from(fixture.constants.g));
    let official_prime = decode_hex(&fixture.constants.dh_prime);
    assert_eq!(info.dh_prime.to_bytes_be(), official_prime);
    let official_ga = decode_hex(&fixture.constants.g_a);
    assert_eq!(info.g_a.to_bytes_be(), official_ga);
    let padding = decode_hex(&fixture.constants.client_padding);
    let set_id = le_u64(&fixture.constants.msg_id_set_client_dh);
    let set_packet = must(hs.make_set_client_dh_params(set_id, &padding), "set_client");
    assert_eq!(
        hex_of(&set_packet),
        fixture.packets.set_client_dh_params_sent,
        "set_client_DH_params byte-exact"
    );
    let dh_gen = decode_hex(&fixture.packets.dh_gen_ok_received);
    let auth = must(hs.handle_dh_gen(&dh_gen), "dh_gen");
    assert_eq!(hex_of(&auth.key), fixture.constants.auth_key);
    assert_eq!(hex_of(&auth.server_salt), OFFICIAL_SERVER_SALT);
    let expected_id = must(kdf::auth_key_id(&auth.key), "auth_key_id");
    assert_eq!(auth.auth_key_id, expected_id);
}

#[test]
fn factor_pq_matches_official_sample() {
    let fixture = load_fixture();
    let (p, q) = must(
        pq::factor_pq(fixture.constants.pq_value.into()),
        "faktorisasi",
    );
    assert_eq!(p, fixture.constants.p_value);
    assert_eq!(q, fixture.constants.q_value);
    assert!(pq::factor_pq(17).is_err(), "prima harus ditolak");
    assert!(pq::factor_pq(u128::from(u64::MAX) + 1).is_err());
}

#[test]
fn dh_validation_accepts_official_and_rejects_bad() {
    let fixture = load_fixture();
    let prime = BigUint::from_bytes_be(&decode_hex(&fixture.constants.dh_prime));
    dh::validate_dh(&prime, fixture.constants.g).expect("validasi resmi");
    assert!(dh::validate_dh(&prime, 8).is_err(), "g=8 ditolak");
    let small = BigUint::from(23u32);
    assert!(dh::validate_dh(&small, 5).is_err(), "bukan 2048 bit");
    let g_a = BigUint::from_bytes_be(&decode_hex(&fixture.constants.g_a));
    dh::check_public_bounds(&g_a, &prime).expect("batas resmi");
    assert!(dh::check_public_bounds(&BigUint::from(3u32), &prime).is_err());
}

#[test]
fn rsa_keyring_selects_official_key_and_pad_is_stable() {
    let fixture = load_fixture();
    let keyring = Keyring::production();
    assert!(!keyring.is_empty());
    let fingerprints = &fixture.constants.fingerprints;
    let offered: Vec<i64> = fingerprints
        .iter()
        .map(|text| i64::from_le_bytes(hex8(text)))
        .collect();
    let selected = keyring.select(&offered).expect("kunci dipilih");
    let production_fp = i64::from_le_bytes(hex8("85FD64DE851D9DD0"));
    assert_eq!(selected.fingerprint, production_fp);
    let data = vec![0xA9u8; 40];
    let random = vec![0x3Cu8; 512];
    let first = must(rsa::rsa_pad(selected, &data, &random), "rsa_pad");
    let second = must(rsa::rsa_pad(selected, &data, &random), "rsa_pad");
    assert_eq!(first, second, "deterministik terhadap random");
    assert_eq!(first.len(), 256);
    let value = BigUint::from_bytes_be(&first);
    assert!(value < selected.modulus, "cipher < modulus");
}

#[test]
fn rsa_unpad_roundtrip_without_rsa() {
    let temp_key = [0x11u8; 32];
    let mut data_with_padding = vec![0x22u8; 192];
    data_with_padding[0] = 0xA9;
    let reversed: Vec<u8> = data_with_padding.iter().rev().copied().collect();
    let mut hasher = Sha256::new();
    hasher.update(temp_key);
    hasher.update(&data_with_padding);
    let hash = hasher.finalize();
    let mut plain = reversed;
    plain.extend_from_slice(&hash);
    ige::encrypt(&temp_key, &[0u8; 32], &mut plain).expect("ige");
    let mut sha_hasher = Sha256::new();
    sha_hasher.update(&plain);
    let sha_encrypted = sha_hasher.finalize();
    let mut key_aes = Vec::with_capacity(256);
    for i in 0..32 {
        key_aes.push(temp_key[i] ^ sha_encrypted[i]);
    }
    key_aes.extend_from_slice(&plain);
    assert_eq!(key_aes.len(), 256);
    let recovered = must(rsa::rsa_unpad(&key_aes), "unpad");
    assert_eq!(recovered, data_with_padding);
    let mut corrupted = key_aes;
    corrupted[40] ^= 0x01;
    assert!(rsa::rsa_unpad(&corrupted).is_err(), "hash rusak ditolak");
}

#[test]
fn wrong_order_is_rejected() {
    let fixture = load_fixture();
    let hs = sample_handshake(&fixture);
    let result = hs.make_req_dh_params(4, &[0u8; 512]);
    let err = result.expect_err("harus gagal");
    assert!(matches!(err, CoreError::HandshakePhase(_)));
}
