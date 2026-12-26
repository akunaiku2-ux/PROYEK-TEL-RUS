//! Integration test login QR `drive-core` terhadap mock `QrLogin` /
//! `QrLoginExpired` (loopback): start → poll Pending → Authorized +
//! event; handle asing → NotFound; token kedaluwarsa → Expired.

#[path = "../../mtproto-client/tests/common/mod.rs"]
mod common;

use std::time::Duration;

use common::{Scenario, spawn_mock};
use drive_core::{
    AuthState, DriveConfig, DriveEngine, DriveError, EngineEvent, MasterKeyProvider, QrPollResult,
};
use tempfile::TempDir;

const KEYRING_JSON: &str = include_str!("../../mtproto-client/tests/fixtures/mock_rsa_key.json");

fn cfg(root: &std::path::Path) -> DriveConfig {
    DriveConfig {
        data_dir: root.join("data"),
        cache_dir: root.join("cache"),
        device_name: "qr-test".to_string(),
        app_version: "1.0.0".to_string(),
        is_portable: true,
        master_key_provider: MasterKeyProvider::Internal,
    }
}

async fn setup(
    scenario: Scenario,
) -> (
    TempDir,
    std::sync::Arc<DriveEngine>,
    tokio::sync::broadcast::Receiver<EngineEvent>,
    std::thread::JoinHandle<Result<i64, String>>,
) {
    let (addr, handle) = spawn_mock(scenario, 0);
    let root = TempDir::new().expect("tempdir");
    let engine = DriveEngine::initialize(cfg(root.path()))
        .await
        .expect("engine init");
    let events = engine.subscribe_events();
    engine
        .set_api_credentials(12345, "api-hash-test-0123456789".to_string())
        .expect("kredensial");
    engine
        .set_setting("dc_addr", &addr.to_string())
        .expect("dc_addr");
    engine
        .set_setting("mtproto_keyring_json", KEYRING_JSON)
        .expect("keyring");
    (root, engine, events, handle)
}

async fn next_auth_state(rx: &mut tokio::sync::broadcast::Receiver<EngineEvent>) -> AuthState {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        let Some(remaining) = deadline.checked_duration_since(tokio::time::Instant::now()) else {
            panic!("event auth tidak tiba dalam 20 dtk");
        };
        let event = tokio::time::timeout(remaining, rx.recv())
            .await
            .expect("event tiba")
            .expect("kanal terbuka");
        if let EngineEvent::AuthStateChanged { state, .. } = event {
            return state;
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn qr_pending_lalu_authorized() {
    let (_root, engine, mut events, handle) = setup(Scenario::QrLogin).await;

    let qr = engine.start_qr_login().await.expect("start qr");
    assert!(!qr.handle_id.is_empty());
    assert!(qr.url.starts_with("tg://login?token="), "url: {}", qr.url);
    assert_eq!(next_auth_state(&mut events).await, AuthState::AwaitingQr);

    // Handle asing → NotFound.
    let err = engine
        .poll_qr_login("asing".to_string())
        .await
        .expect_err("handle asing");
    assert!(matches!(err, DriveError::NotFound { .. }), "{err:?}");

    assert_eq!(
        engine
            .poll_qr_login(qr.handle_id.clone())
            .await
            .expect("poll 1"),
        QrPollResult::Pending
    );
    assert_eq!(
        engine
            .poll_qr_login(qr.handle_id.clone())
            .await
            .expect("poll 2"),
        QrPollResult::Authorized
    );
    assert_eq!(next_auth_state(&mut events).await, AuthState::Authorized);

    engine.shutdown().await;
    drop(engine);
    handle
        .join()
        .expect("thread mock selesai")
        .expect("mock tanpa error");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn qr_kedaluwarsa() {
    let (_root, engine, _events, handle) = setup(Scenario::QrLoginExpired).await;

    let qr = engine.start_qr_login().await.expect("start qr");
    assert_eq!(
        engine.poll_qr_login(qr.handle_id).await.expect("poll"),
        QrPollResult::Expired
    );

    engine.shutdown().await;
    drop(engine);
    handle
        .join()
        .expect("thread mock selesai")
        .expect("mock tanpa error");
}
