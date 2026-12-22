//! Vektor SRP-6a resmi (core.telegram.org/api/srp) — dihitung ulang
//! independen dengan Python stdlib dan diverifikasi byte-per-byte.

use num_bigint::BigUint;
use serde::Deserialize;

use mtproto_core::CoreError;
use mtproto_core::srp;

const SRP_FIXTURE: &str = include_str!("fixtures/srp_vectors.json");

#[derive(Deserialize)]
struct SrpFixture {
    password_utf8: String,
    salt1_hex: String,
    salt2_hex: String,
    p_hex: String,
    g: u32,
    a_hex: String,
    b_hex: String,
    expected: Expected,
}

#[derive(Deserialize)]
struct Expected {
    ph1_hex: String,
    ph2_hex: String,
    x_hex: String,
    v_hex: String,
    k_hex: String,
    g_a_hex: String,
    g_b_hex: String,
    u_hex: String,
    #[serde(rename = "S_hex")]
    s_hex: String,
    #[serde(rename = "K_hex")]
    session_key_hex: String,
    #[serde(rename = "M1_hex")]
    m1_hex: String,
    #[serde(rename = "M2_hex")]
    m2_hex: String,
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

fn load_fixture() -> SrpFixture {
    serde_json::from_str(SRP_FIXTURE).expect("fixture parse")
}

#[test]
fn srp_matches_official_vectors() {
    let fixture = load_fixture();
    let salt1 = decode_hex(&fixture.salt1_hex);
    let salt2 = decode_hex(&fixture.salt2_hex);
    let p_bytes = decode_hex(&fixture.p_hex);
    let g_b = decode_hex(&fixture.expected.g_b_hex);
    let a = decode_hex(&fixture.a_hex);
    let result = srp::client_derivatives(
        fixture.password_utf8.as_bytes(),
        &salt1,
        &salt2,
        fixture.g,
        &p_bytes,
        &g_b,
        &a,
    );
    let derived = result.expect("srp");
    assert_eq!(hex_of(&derived.ph1), fixture.expected.ph1_hex);
    assert_eq!(hex_of(&derived.x), fixture.expected.ph2_hex);
    assert_eq!(hex_of(&derived.x), fixture.expected.x_hex);
    assert_eq!(hex_of(&derived.verifier), fixture.expected.v_hex);
    assert_eq!(hex_of(&derived.k), fixture.expected.k_hex);
    assert_eq!(hex_of(&derived.g_a), fixture.expected.g_a_hex);
    assert_eq!(hex_of(&derived.u), fixture.expected.u_hex);
    assert_eq!(hex_of(&derived.s), fixture.expected.s_hex);
    assert_eq!(
        hex_of(&derived.session_key),
        fixture.expected.session_key_hex
    );
    assert_eq!(hex_of(&derived.m1), fixture.expected.m1_hex);
    assert_eq!(fixture.expected.m1_hex, fixture.expected.m2_hex);
}

#[test]
fn srp_server_side_g_b_reconstructs() {
    let fixture = load_fixture();
    let salt1 = decode_hex(&fixture.salt1_hex);
    let salt2 = decode_hex(&fixture.salt2_hex);
    let p_bytes = decode_hex(&fixture.p_hex);
    let g_b = decode_hex(&fixture.expected.g_b_hex);
    let a = decode_hex(&fixture.a_hex);
    let result = srp::client_derivatives(
        fixture.password_utf8.as_bytes(),
        &salt1,
        &salt2,
        fixture.g,
        &p_bytes,
        &g_b,
        &a,
    );
    let derived = result.expect("srp");
    let k_int = BigUint::from_bytes_be(&derived.k);
    let verifier = BigUint::from_bytes_be(&derived.verifier);
    let b = BigUint::from_bytes_be(&decode_hex(&fixture.b_hex));
    let p = BigUint::from_bytes_be(&p_bytes);
    let g = BigUint::from(fixture.g);
    let g_b_server = (k_int * verifier + g.modpow(&b, &p)) % p;
    assert_eq!(hex_of(&g_b_server.to_bytes_be()), fixture.expected.g_b_hex);
}

#[test]
fn srp_rejects_bad_parameters() {
    let fixture = load_fixture();
    let salt1 = decode_hex(&fixture.salt1_hex);
    let salt2 = decode_hex(&fixture.salt2_hex);
    let p_bytes = decode_hex(&fixture.p_hex);
    let g_b = decode_hex(&fixture.expected.g_b_hex);
    let a = decode_hex(&fixture.a_hex);
    let short_p = [0u8; 32];
    let result = srp::client_derivatives(b"pw", &salt1, &salt2, 3, &short_p, &g_b, &a);
    let err = result.expect_err("p pendek harus ditolak");
    assert!(matches!(err, CoreError::Srp(_)));
    let result = srp::client_derivatives(b"pw", &salt1, &salt2, 8, &p_bytes, &g_b, &a);
    let err = result.expect_err("g=8 harus ditolak");
    assert!(matches!(err, CoreError::DhInvalidResidue(_)));
    let result = srp::client_derivatives(b"pw", &salt1, &salt2, 3, &p_bytes, &g_b, &[]);
    let err = result.expect_err("a kosong harus ditolak");
    assert!(matches!(err, CoreError::Srp(_)));
    let zero_g_b = [0u8; 256];
    let result = srp::client_derivatives(b"pw", &salt1, &salt2, 3, &p_bytes, &zero_g_b, &a);
    let err = result.expect_err("g_b nol harus ditolak");
    assert!(matches!(err, CoreError::Srp(_)));
    let result = srp::client_derivatives(b"pw", &salt1, &salt2, 3, &p_bytes, &p_bytes, &a);
    let err = result.expect_err("g_b >= p harus ditolak");
    assert!(matches!(err, CoreError::Srp(_)));
}
