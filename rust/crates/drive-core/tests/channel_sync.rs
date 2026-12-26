//! Integration test channel nyata + sinkronisasi manifest `drive-core`
//! terhadap mock `ChannelCreate` (loopback, M7c): createChannel →
//! set_active (prime) → sendMessage manifest + teks biasa →
//! sync_channel_now mengimpor tepat satu file (idempoten).

#[path = "../../mtproto-client/tests/common/mod.rs"]
mod common;

use common::{Scenario, spawn_mock};
use drive_core::{DriveConfig, DriveEngine, MasterKeyProvider};
use tempfile::TempDir;

const KEYRING_JSON: &str = include_str!("../../mtproto-client/tests/fixtures/mock_rsa_key.json");

fn cfg(root: &std::path::Path) -> DriveConfig {
    DriveConfig {
        data_dir: root.join("data"),
        cache_dir: root.join("cache"),
        device_name: "sync-test".to_string(),
        app_version: "1.0.0".to_string(),
        is_portable: true,
        master_key_provider: MasterKeyProvider::Internal,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn create_send_then_sync_imports_manifest_once() {
    let (addr, handle) = spawn_mock(Scenario::ChannelCreate, 0);
    let root = TempDir::new().expect("tempdir");
    let engine = DriveEngine::initialize(cfg(root.path()))
        .await
        .expect("engine init");
    engine
        .set_api_credentials(12345, "api-hash-test-0123456789".to_string())
        .expect("kredensial");
    engine
        .set_setting("dc_addr", &addr.to_string())
        .expect("dc_addr");
    engine
        .set_setting("mtproto_keyring_json", KEYRING_JSON)
        .expect("keyring");

    // 1) Buat channel nyata — referensi TG tersimpan, channel aktif.
    let info = engine
        .create_channel_on_telegram("Arsip Uji".to_string(), "channel uji".to_string())
        .await
        .expect("create channel");
    assert_eq!(info.tg_channel_id, Some(777001));
    assert_eq!(info.tg_access_hash, Some(555000111));

    // 2) Tetapkan aktif eksplisit (prime counter dari riwayat kosong).
    let info2 = engine
        .set_active_channel(info.channel_id.clone())
        .await
        .expect("set active");
    assert_eq!(info2.tg_channel_id, Some(777001));

    // 3) Kirim caption manifest + satu pesan teks biasa.
    let mut entry = drive_sync::ManifestEntry::new(
        "fid-sync-1",
        "laporan.pdf",
        1_700_000_000_000,
        1_700_000_001_000,
    );
    entry.s = 12345;
    let caption = entry.to_caption().expect("caption manifest");
    let mid = engine
        .send_channel_text(caption)
        .await
        .expect("kirim manifest");
    assert_eq!(mid, 1001);
    let mid2 = engine
        .send_channel_text("pesan biasa bukan manifest".to_string())
        .await
        .expect("kirim teks biasa");
    assert_eq!(mid2, 1002);

    // 4) Scan dry_run: menemukan manifest tanpa menulis apa pun.
    let dry = engine
        .scan_and_import_channel(info.channel_id.clone(), true)
        .await
        .expect("scan dry");
    assert_eq!(dry.manifests_found, 1);
    assert_eq!(dry.imported, 0);
    assert_eq!(dry.messages_scanned, 2);

    // 5) Scan nyata: tepat satu impor; teks biasa dilewati.
    let scanned = engine
        .scan_and_import_channel(info.channel_id.clone(), false)
        .await
        .expect("scan nyata");
    assert_eq!(scanned.imported, 1);
    assert_eq!(scanned.manifests_found, 1);
    assert_eq!(scanned.skipped, 1);
    assert_eq!(scanned.messages_scanned, 2);

    // 6) Sync sesudah scan: idempoten — manifest sudah ada (skipped),
    //    teks biasa juga skipped.
    let report = engine.sync_channel_now().await.expect("sync");
    assert_eq!(report.imported, 0);
    assert_eq!(report.skipped, 2);
    assert_eq!(report.messages_seen, 2);

    // 7) Baris DB terpetakan dari manifest_msg_id.
    let key_bytes = std::fs::read(root.path().join("data/master.key")).expect("master key");
    let mut key = [0u8; 32];
    key.copy_from_slice(&key_bytes);
    {
        let mut db = drive_db::Db::open_account(&root.path().join("data"), "default", &key)
            .expect("buka db langsung");
        let fid = db
            .file_id_by_manifest_msg(1001)
            .expect("lookup manifest_msg_id")
            .expect("file terimpor ada");
        assert!(!fid.is_empty());
    }


    drop(engine);
    let _ = handle.join();
}
