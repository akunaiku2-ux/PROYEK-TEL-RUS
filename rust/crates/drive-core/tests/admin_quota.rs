//! Kuota admin channel (kontrak §4): used dari ikatan tersimpan,
//! limit 50, peringatan 49/50 & penuh; channel asing → NotFound.

use drive_core::{DriveConfig, DriveEngine, DriveError, MasterKeyProvider};

fn cfg(root: &std::path::Path) -> DriveConfig {
    DriveConfig {
        data_dir: root.join("data"),
        cache_dir: root.join("cache"),
        device_name: "quota-test".to_string(),
        app_version: "1.0.0".to_string(),
        is_portable: true,
        master_key_provider: MasterKeyProvider::Internal,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn kuota_kosong_dan_tak_dikenal() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let e = DriveEngine::initialize(cfg(tmp.path()))
        .await
        .expect("init");

    let err = e
        .get_channel_admin_quota("hantu".to_string())
        .expect_err("channel asing");
    assert!(matches!(err, DriveError::NotFound { .. }), "{err:?}");

    let ch = e
        .create_storage_channel("utama".to_string(), "".to_string())
        .expect("channel");
    let quota = e
        .get_channel_admin_quota(ch.channel_id.clone())
        .expect("quota");
    assert_eq!(quota.used, 0);
    assert_eq!(quota.limit, 50);
    assert!(quota.warnings.is_empty());

    e.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn kuota_membaca_ikatan_tersimpan() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let channel_id;
    {
        let e = DriveEngine::initialize(cfg(tmp.path()))
            .await
            .expect("init");
        let ch = e
            .create_storage_channel("utama".to_string(), "".to_string())
            .expect("channel");
        channel_id = ch.channel_id.clone();
        e.bot_add("bot-1".into(), "balanced".into()).expect("bot");
        e.shutdown().await;
    }
    // Sisipkan ikatan langsung ke DB akun default (kunci master Internal
    // tersimpan di data_dir/master.key).
    let key_bytes = std::fs::read(tmp.path().join("data/master.key")).expect("master key");
    let mut key = [0u8; 32];
    key.copy_from_slice(&key_bytes);
    {
        let mut db = drive_db::Db::open_account(&tmp.path().join("data"), "default", &key)
            .expect("buka db langsung");
        db.insert_channel_bot_binding(&channel_id, "bot-1", true)
            .expect("ikat");
    }
    {
        let e = DriveEngine::initialize(cfg(tmp.path()))
            .await
            .expect("init2");
        let quota = e
            .get_channel_admin_quota(channel_id.clone())
            .expect("quota");
        assert_eq!(quota.used, 1);
        assert_eq!(quota.limit, 50);
        e.shutdown().await;
    }
}
