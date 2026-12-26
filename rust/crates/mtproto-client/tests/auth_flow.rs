//! Tes alur auth di tingkat driver terhadap mock `AuthFlow`: sendCode →
//! signIn (kode salah → benar/2FA) → getPassword + checkPassword SRP
//! (password salah → benar), dengan verifikasi M1 kriptografis di mock.
//! Ini MOCK loopback — bukan layanan Telegram nyata (Master Prompt §0.4).

mod common;

use common::{
    AUTH_FLOW_PASSWORD, AUTH_FLOW_PHONE_CODE_HASH, AUTH_FLOW_PHONE_CODE_OK, AUTH_FLOW_USER_ID,
    QR_TOKEN, QR_USER_ID, Scenario, spawn_mock,
};
use mtproto_client::rpc::{
    ImportLoginTokenParsed, PasswordAlgo, SentCodeParsed, account_get_password_body,
    auth_check_password_body, auth_export_login_token_body, auth_import_login_token_body,
    auth_send_code_body, auth_sign_in_body, parse_authorization_body, parse_import_login_token,
    parse_login_token, parse_password, parse_sent_code,
};
use mtproto_client::{ClientError, DcDriver, Entropy, InitParams};
use mtproto_core::rsa::Keyring;
use mtproto_core::srp::client_derivatives;

const KEYRING_JSON: &str = include_str!("fixtures/mock_rsa_key.json");

fn keyring() -> Keyring {
    Keyring::from_json(KEYRING_JSON).expect("keyring mock valid")
}

fn entropy() -> Entropy {
    Entropy {
        nonce: [0x11; 16],
        new_nonce: [0x22; 32],
        dh_secret: [0x33; 32],
        random: (0..4096).map(|i| i as u8).collect(),
        session_id: 0xDEAD_BEEF_CAFE_F00D,
    }
}

fn init_params() -> InitParams {
    InitParams {
        api_id: 12345,
        device_model: "test".to_string(),
        system_version: "test".to_string(),
        app_version: "test".to_string(),
    }
}

fn rpc_err(e: ClientError) -> (i32, String) {
    match e {
        ClientError::Rpc { code, message } => (code, message),
        other => panic!("bukan rpc_error: {other}"),
    }
}

#[tokio::test]
async fn auth_telepon_kode_2fa_terhadap_mock() {
    let (addr, handle) = spawn_mock(Scenario::AuthFlow, 0);
    let driver = DcDriver::connect(addr, 2, keyring(), entropy(), init_params())
        .await
        .expect("handshake ke mock");

    // sendCode → SentCode (sms, hash tetap).
    let resp = driver
        .call(
            auth_send_code_body("+628123456789", 12345, "api-hash-test-0123456789")
                .expect("body sendCode"),
        )
        .await
        .expect("sendCode berhasil");
    let parsed = parse_sent_code(&resp).expect("parse sentCode");
    let SentCodeParsed::Code(data) = parsed else {
        panic!("sentCode tak terduga: {parsed:?}");
    };
    assert_eq!(data.phone_code_hash, AUTH_FLOW_PHONE_CODE_HASH);
    assert_eq!(data.code_type, "sms");
    assert_eq!(data.timeout, Some(60));

    // signIn kode salah → PHONE_CODE_INVALID (400).
    let err = driver
        .call(
            auth_sign_in_body("+628123456789", AUTH_FLOW_PHONE_CODE_HASH, "00000")
                .expect("body signIn"),
        )
        .await
        .expect_err("kode salah harus ditolak");
    assert_eq!(rpc_err(err), (400, "PHONE_CODE_INVALID".to_string()));

    // signIn kode benar → SESSION_PASSWORD_NEEDED (401, 2FA terpasang).
    let err = driver
        .call(
            auth_sign_in_body(
                "+628123456789",
                AUTH_FLOW_PHONE_CODE_HASH,
                AUTH_FLOW_PHONE_CODE_OK,
            )
            .expect("body signIn"),
        )
        .await
        .expect_err("sesi butuh password 2FA");
    assert_eq!(rpc_err(err), (401, "SESSION_PASSWORD_NEEDED".to_string()));

    // Dua putaran SRP: password salah → PASSWORD_HASH_INVALID; benar →
    // Authorization. M1 diverifikasi server mock dari password server.
    for (password, accepted) in [("bukan-password", false), (AUTH_FLOW_PASSWORD, true)] {
        let resp = driver
            .call(account_get_password_body().expect("body getPassword"))
            .await
            .expect("getPassword berhasil");
        let info = parse_password(&resp).expect("parse account.Password");
        assert!(info.has_password);
        assert_eq!(info.srp_id, Some(424_242));
        let current_b = info.current_b.expect("srp_B ada");
        let PasswordAlgo::Sha256Pbkdf2ModPow { salt1, salt2, g, p } = info.algo.expect("algo ada")
        else {
            panic!("algo SRP tak terduga");
        };
        let derivs = client_derivatives(
            password.as_bytes(),
            &salt1,
            &salt2,
            g,
            &p,
            &current_b,
            &[0x44; 32],
        )
        .expect("derivasi SRP klien");
        let call = driver
            .call(auth_check_password_body(424_242, &derivs.g_a, &derivs.m1).expect("body"))
            .await;
        if accepted {
            let resp = call.expect("checkPassword benar diterima");
            let authorized = parse_authorization_body(&resp).expect("parse Authorization");
            assert_eq!(authorized.user_id, AUTH_FLOW_USER_ID);
        } else {
            let err = call.expect_err("password salah harus ditolak");
            assert_eq!(rpc_err(err), (401, "PASSWORD_HASH_INVALID".to_string()));
        }
    }

    drop(driver);
    handle
        .join()
        .expect("thread mock selesai")
        .expect("mock tanpa error");
}

#[tokio::test]
async fn login_qr_terhadap_mock() {
    let (addr, handle) = spawn_mock(Scenario::QrLogin, 0);
    let driver = DcDriver::connect(addr, 2, keyring(), entropy(), init_params())
        .await
        .expect("handshake ke mock");

    let resp = driver
        .call(auth_export_login_token_body(12345, "api-hash-test-0123456789").expect("body"))
        .await
        .expect("exportLoginToken berhasil");
    let data = parse_login_token(&resp).expect("parse loginToken");
    assert_eq!(data.token, QR_TOKEN.to_vec());

    // Poll pertama: masih Pending (loginToken baru).
    let resp = driver
        .call(auth_import_login_token_body(&data.token).expect("body import"))
        .await
        .expect("import pertama");
    match parse_import_login_token(&resp).expect("parse import 1") {
        ImportLoginTokenParsed::Pending(next) => {
            assert_eq!(next.token, QR_TOKEN.to_vec());
        }
        other => panic!("import pertama tak terduga: {other:?}"),
    }

    // Poll kedua: Authorized.
    let resp = driver
        .call(auth_import_login_token_body(&QR_TOKEN).expect("body import"))
        .await
        .expect("import kedua");
    match parse_import_login_token(&resp).expect("parse import 2") {
        ImportLoginTokenParsed::Authorized(user) => {
            assert_eq!(user.user_id, QR_USER_ID);
        }
        other => panic!("import kedua tak terduga: {other:?}"),
    }

    drop(driver);
    handle
        .join()
        .expect("thread mock selesai")
        .expect("mock tanpa error");
}
