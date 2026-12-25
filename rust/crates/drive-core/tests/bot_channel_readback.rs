//! Baca-kembali rate-limit bot + CRUD channel (kontrak §3–§4, issue #9,
//! v1.0.0): nilai yang diubah dapat dibaca kembali apa adanya.

use drive_core::{DriveConfig, DriveEngine, MasterKeyProvider};

fn cfg(root: &std::path::Path) -> DriveConfig {
    DriveConfig {
        data_dir: root.join("data"),
        cache_dir: root.join("cache"),
        device_name: "readback".to_string(),
        app_version: "1.0.0".to_string(),
        is_portable: true,
        master_key_provider: MasterKeyProvider::Internal,
    }
}

#[tokio::test]
async fn bot_rate_terbaca_dan_dapat_diubah() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let e = DriveEngine::initialize(cfg(tmp.path()))
        .await
        .expect("init");
    e.bot_add("bot-1".into(), "balanced".into()).expect("add");
    let bots = e.list_bots().expect("list");
    assert_eq!(bots.len(), 1);
    assert_eq!(bots[0].rate_interval_ms, 80);
    assert_eq!(bots[0].rate_burst, 8);
    assert_eq!(bots[0].cooldown_until_ms, 0);

    e.update_bot_rate_limit("bot-1".into(), 120, 5)
        .expect("update");
    let bots = e.list_bots().expect("list2");
    assert_eq!(bots[0].rate_interval_ms, 120);
    assert_eq!(bots[0].rate_burst, 5);

    // Rentang kontrak: interval 10..=10_000, burst 1..=1000.
    assert!(e.update_bot_rate_limit("bot-1".into(), 5, 5).is_err());
    assert!(e.update_bot_rate_limit("bot-1".into(), 100, 0).is_err());
    assert!(e.update_bot_rate_limit("hantu".into(), 100, 5).is_err());
    e.shutdown().await;
}

#[tokio::test]
async fn channel_crud_dan_rollover_baca_kembali() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let e = DriveEngine::initialize(cfg(tmp.path()))
        .await
        .expect("init");
    assert!(e.list_channels().expect("list kosong").is_empty());

    let utama = e
        .create_storage_channel("Simpan".into(), "utama".into())
        .expect("buat 1");
    assert!(utama.is_primary);
    assert_eq!(utama.title, "Simpan");
    assert_eq!(utama.part_limit, 4000);
    assert_eq!(utama.rollover_threshold_pct, 80);
    assert!(utama.rollover_enabled);

    let cadangan = e
        .create_storage_channel("Cadangan".into(), String::new())
        .expect("buat 2");
    assert!(!cadangan.is_primary);

    e.set_primary_channel(cadangan.channel_id.clone())
        .expect("primary");
    let rows = e.list_channels().expect("list");
    assert_eq!(rows.len(), 2);
    assert_eq!(rows.iter().filter(|c| c.is_primary).count(), 1);
    assert!(rows[0].is_primary, "primer lebih dulu");

    e.update_channel_rollover(utama.channel_id.clone(), false, 70)
        .expect("rollover");
    let rows = e.list_channels().expect("list2");
    let u = rows
        .iter()
        .find(|c| c.channel_id == utama.channel_id)
        .expect("utama");
    assert!(!u.rollover_enabled);
    assert_eq!(u.rollover_threshold_pct, 70);

    // Validasi kontrak.
    assert!(
        e.create_storage_channel("  ".into(), String::new())
            .is_err()
    );
    assert!(e.set_primary_channel("hantu".into()).is_err());
    assert!(
        e.update_channel_rollover(utama.channel_id.clone(), true, 10)
            .is_err()
    );
    assert!(e.update_channel_rollover("hantu".into(), true, 80).is_err());
    e.shutdown().await;
}
