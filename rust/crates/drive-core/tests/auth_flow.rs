//! Integration test auth `drive-core` terhadap mock `AuthFlow`
//! (loopback): login telepon → kode salah/benar → 2FA SRP salah/benar,
//! memverifikasi state machine + event `AuthStateChanged` + persistensi
//! sesi. Mock dipakai bersama dari `mtproto-client` (test-only, §0.4:
//! bukan layanan Telegram nyata).

#[path = "../../mtproto-client/tests/common/mod.rs"]
mod common;

use std::time::Duration;

use common::{AUTH_FLOW_PASSWORD, Scenario, spawn_mock};
use drive_core::{AuthState, DriveConfig, DriveEngine, DriveError, EngineEvent, MasterKeyProvider};
use tempfile::TempDir;

/// Keyring publik fixture mock (sama dengan mtproto-client tests) —
/// bukan rahasia; mock mendekripsi dengan kunci privat pasangannya.
const KEYRING_JSON: &str =
    include_str!("../../mtproto-client/tests/fixtures/mock_rsa_key.json");

fn cfg(root: &std::path::Path) -> DriveConfig {
    DriveConfig {
        data_dir: root.join("data"),
        cache_dir: root.join("cache"),
        device_name: "auth-flow-test".to_string(),
        app_version: "1.0.0".to_string(),
        is_portable: true,
        master_key_provider: MasterKeyProvider::Internal,
    }
}

/// Tunggu event `AuthStateChanged` berikutnya dengan batas waktu.
async fn next_auth_state(rx: &mut tokio::sync::broadcast::Receiver<EngineEvent>) -> AuthState {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        let Some(remaining) = deadline.checked_duration_since(tokio::time::Instant::now()) else {
            panic!("event auth tidak tiba dalam 20 dtk");
        };
        let event = tokio::time::timeout(remaining, rx.recv())
            .await
            .expect("event auth tiba sebelum timeout")
            .expect("kanal event terbuka");
        if let EngineEvent::AuthStateChanged { state, .. } = event {
            return state;
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn auth_telepon_kode_2fa_end_to_end() {
    let (addr, handle) = spawn_mock(Scenario::AuthFlow, 0);
    let root = TempDir::new().expect("tempdir");
    let engine = DriveEngine::initialize(cfg(root.path()))
        .await
        .expect("engine init");
    let mut events = engine.subscribe_events();

    engine
        .set_api_credentials(12345, "api-hash-test-0123456789".to_string())
        .expect("simpan kredensial");
    engine
        .set_setting("dc_addr", &addr.to_string())
        .expect("override dc_addr ke mock");
    engine
        .set_setting("mtproto_keyring_json", KEYRING_JSON)
        .expect("keyring fixture mock");

    engine
        .start_phone_login("+628123456789".to_string())
        .await
        .expect("sendCode diterima");
    assert_eq!(next_auth_state(&mut events).await, AuthState::AwaitingCode);

    let err = engine
        .submit_login_code("00000".to_string())
        .await
        .expect_err("kode salah ditolak");
    assert!(matches!(err, DriveError::AuthCodeInvalid), "{err:?}");

    let err = engine
        .submit_login_code("12345".to_string())
        .await
        .expect_err("2FA diminta server");
    assert!(matches!(err, DriveError::AuthPasswordRequired), "{err:?}");
    assert_eq!(
        next_auth_state(&mut events).await,
        AuthState::AwaitingPassword
    );

    let err = engine
        .submit_2fa_password("bukan-password".to_string())
        .await
        .expect_err("password salah ditolak");
    assert!(matches!(err, DriveError::AuthPasswordInvalid), "{err:?}");

    engine
        .submit_2fa_password(AUTH_FLOW_PASSWORD.to_string())
        .await
        .expect("password benar diterima");
    assert_eq!(next_auth_state(&mut events).await, AuthState::Authorized);

    engine.shutdown().await;
    drop(engine);
    handle
        .join()
        .expect("thread mock selesai")
        .expect("mock tanpa error");
}
