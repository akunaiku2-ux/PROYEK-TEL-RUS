//! Tes driver TCP [`DcDriver`] terhadap mock loopback lama: handshake
//! penuh via driver tokio, korelasi RPC `help.getConfig`, pemetaan
//! `FLOOD_WAIT_5` terstruktur, dan `Engine::restore` tanpa server.
//! Ini MOCK — bukan layanan Telegram nyata.

mod common;

use common::{Scenario, spawn_mock};
use mtproto_client::{
    ClientError, DcDriver, Engine, Entropy, InitParams, MigrateKind, StoredSession,
};
use mtproto_core::rsa::Keyring;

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

/// Body `help.getConfig#c4f918b6` (tanpa parameter).
fn help_get_config_body() -> Vec<u8> {
    0xc4f9_186bu32.to_le_bytes().to_vec()
}

#[tokio::test]
async fn handshake_dan_rpc_ke_mock() {
    let (addr, handle) = spawn_mock(Scenario::Plain, 0);
    let driver = DcDriver::connect(addr, 2, keyring(), entropy(), init_params())
        .await
        .expect("connect + handshake");
    let body = driver
        .call(help_get_config_body())
        .await
        .expect("getConfig");
    assert!(!body.is_empty(), "hasil RPC mock tidak kosong");
    let session = driver.session().await.expect("info").expect("sesi ready");
    assert_eq!(session.dc, 2);
    assert_ne!(session.auth_key_id, 0);
    drop(driver);
    let server_id = handle.join().expect("mock selesai").expect("mock ok");
    assert_eq!(server_id, session.auth_key_id);
}

#[tokio::test]
async fn flood_wait_terpetakan_via_driver() {
    let (addr, handle) = spawn_mock(Scenario::FloodWait, 0);
    let driver = DcDriver::connect(addr, 2, keyring(), entropy(), init_params())
        .await
        .expect("connect + handshake");
    let err = driver
        .call(help_get_config_body())
        .await
        .expect_err("FLOOD_WAIT wajib jadi error terstruktur");
    assert!(
        matches!(
            err,
            ClientError::FloodWait {
                seconds: 5,
                premium: false
            }
        ),
        "tak disangka: {err:?}"
    );
    drop(driver);
    let _ = handle.join();
}

#[test]
fn restore_engine_ready_tanpa_server() {
    let stored = StoredSession {
        dc: 2,
        auth_key: [0xAB; 256],
        auth_key_id: 0,
        server_salt: [7; 8],
        session_id: 99,
        time_offset: 5,
    };
    let engine = Engine::restore(
        keyring(),
        2,
        &stored.auth_key,
        stored.server_salt,
        stored.session_id,
        stored.time_offset,
        vec![3u8; 4096],
    )
    .expect("restore");
    assert!(engine.is_ready());
    let snap = engine.stored_session().expect("snapshot");
    assert_eq!(snap.auth_key, stored.auth_key);
    assert_ne!(snap.auth_key_id, 0);
    assert_eq!(snap.session_id, 99);
    assert_eq!(snap.server_salt, [7; 8]);
}

/// `bad_server_salt` di tengah RPC: engine memperbarui salt + kirim ulang
/// secara internal — pemanggil driver melihat sukses biasa.
#[tokio::test]
async fn bad_salt_transparan_via_driver() {
    let (addr, handle) = spawn_mock(Scenario::BadServerSalt, 0);
    let driver = DcDriver::connect(addr, 2, keyring(), entropy(), init_params())
        .await
        .expect("connect + handshake");
    let body = driver
        .call(help_get_config_body())
        .await
        .expect("getConfig setelah resalt");
    assert!(!body.is_empty());
    drop(driver);
    let _ = handle.join();
}

/// Resync jam (`bad_msg_notification` 16): transparan di lapisan driver.
#[tokio::test]
async fn clock_resync_transparan_via_driver() {
    let (addr, handle) = spawn_mock(Scenario::ClockResync, 400);
    let driver = DcDriver::connect(addr, 2, keyring(), entropy(), init_params())
        .await
        .expect("connect + handshake");
    let body = driver
        .call(help_get_config_body())
        .await
        .expect("getConfig setelah resync");
    assert!(!body.is_empty());
    drop(driver);
    let _ = handle.join();
}

/// `FILE_MIGRATE_2` terpetakan menjadi `ClientError::Migrate` terstruktur.
#[tokio::test]
async fn migrate_terpetakan_via_driver() {
    let (addr, handle) = spawn_mock(Scenario::Migrate, 0);
    let driver = DcDriver::connect(addr, 2, keyring(), entropy(), init_params())
        .await
        .expect("connect + handshake");
    let err = driver
        .call(help_get_config_body())
        .await
        .expect_err("FILE_MIGRATE wajib jadi error terstruktur");
    assert!(
        matches!(
            err,
            ClientError::Migrate {
                kind: MigrateKind::File,
                dc: 2
            }
        ),
        "tak disangka: {err:?}"
    );
    drop(driver);
    let _ = handle.join();
}
