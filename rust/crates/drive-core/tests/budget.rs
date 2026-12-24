//! Resource budget (MP §19.2) — semua batas terdokumentasi & terkunci tes.
//! Sumber: `docs/security/resource-budget.md`.

use drive_core::{DriveConfig, DriveEngine, MasterKeyProvider, logger::RING_CAPACITY};

#[test]
fn batas_bus_event_dan_logger() {
    assert_eq!(drive_core::EVENT_CHANNEL_CAPACITY, 256);
    assert_eq!(RING_CAPACITY, 512);
}

#[test]
fn batas_stream_dan_preview() {
    assert_eq!(drive_stream::server::MAX_CONCURRENT_STREAMS, 3);
    assert_eq!(drive_stream::server::MAX_REQUEST_HEAD_BYTES, 8 * 1024);
    assert_eq!(drive_stream::range::MAX_RANGE_HEADER_BYTES, 512);
    assert_eq!(drive_preview::extract::MAX_PREVIEW_CHARS, 8 * 1024);
}

#[tokio::test]
async fn quota_cache_tertekan() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let cfg = DriveConfig {
        data_dir: tmp.path().join("data"),
        cache_dir: tmp.path().join("cache"),
        device_name: "budget".into(),
        app_version: "0.1.0".into(),
        is_portable: true,
        master_key_provider: MasterKeyProvider::Internal,
    };
    let e = DriveEngine::initialize(cfg).await.expect("init");
    // Kuota nol → evict tak pernah gagal aneh (quota-driven, bukan hardcode).
    let evicted = e.evict_cache_to_quota(0).expect("evict");
    let _ = evicted;
    e.shutdown().await;
}
