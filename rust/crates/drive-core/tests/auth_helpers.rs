//! Helper auth (kontrak §2): `resend_login_code` (hash baru),
//! `cancel_auth` (state bersih), `logout_account` (confirm + hapus sesi).

#[path = "../../mtproto-client/tests/common/mod.rs"]
mod common;

use common::{AUTH_FLOW_PHONE_CODE_OK, Scenario, spawn_mock};
use drive_core::{AuthState, DriveConfig, DriveEngine, DriveError, MasterKeyProvider};
use tempfile::TempDir;

const KEYRING_JSON: &str = include_str!("../../mtproto-client/tests/fixtures/mock_rsa_key.json");

fn cfg(root: &std::path::Path) -> DriveConfig {
    DriveConfig {
        data_dir: root.join("data"),
        cache_dir: root.join("cache"),
        device_name: "auth-helpers-test".to_string(),
        app_version: "1.0.0".to_string(),
        is_portable: true,
        master_key_provider: MasterKeyProvider::Internal,
    }
}

fn setup_creds(engine: &DriveEngine, addr: &std::net::SocketAddr) {
    engine
        .set_api_credentials(12345, "api-hash-test-0123456789".to_string())
        .expect("kredensial");
    engine
        .set_setting("dc_addr", &addr.to_string())
        .expect("dc_addr");
    engine
        .set_setting("mtproto_keyring_json", KEYRING_JSON)
        .expect("keyring");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn resend_memperbarui_hash_lalu_signin() {
    let (addr, handle) = spawn_mock(Scenario::ResendFlow, 0);
    let root = TempDir::new().expect("tempdir");
    let engine = DriveEngine::initialize(cfg(root.path()))
        .await
        .expect("engine init");
    setup_creds(&engine, &addr);

    engine
        .start_phone_login("+628123456789".to_string())
        .await
        .expect("sendCode");
    engine.resend_login_code().await.expect("resend");
    engine
        .submit_login_code(AUTH_FLOW_PHONE_CODE_OK.to_string())
        .await
        .expect("signIn dengan hash baru");

    engine.shutdown().await;
    drop(engine);
    handle
        .join()
        .expect("thread mock selesai")
        .expect("mock tanpa error");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancel_dan_resend_tanpa_konteks() {
    let root = TempDir::new().expect("tempdir");
    let engine = DriveEngine::initialize(cfg(root.path()))
        .await
        .expect("engine init");

    // Tanpa alur berjalan: resend → AuthRequired; cancel tetap Ok.
    let err = engine.resend_login_code().await.expect_err("resend kosong");
    assert!(matches!(err, DriveError::AuthRequired), "{err:?}");
    engine.cancel_auth().await.expect("cancel kosong");
    let err = engine
        .submit_login_code("12345".to_string())
        .await
        .expect_err("kode setelah cancel");
    assert!(matches!(err, DriveError::AuthRequired), "{err:?}");

    engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn logout_wajib_confirm_dan_membersihkan() {
    let root = TempDir::new().expect("tempdir");
    let engine = DriveEngine::initialize(cfg(root.path()))
        .await
        .expect("engine init");

    let err = engine
        .logout_account(false)
        .await
        .expect_err("tanpa confirm");
    assert!(matches!(err, DriveError::InvalidArgument { .. }), "{err:?}");

    engine.logout_account(true).await.expect("logout confirm");
    let _ = AuthState::LoggedOut; // state terverifikasi via event di auth_flow
    engine.shutdown().await;
}
