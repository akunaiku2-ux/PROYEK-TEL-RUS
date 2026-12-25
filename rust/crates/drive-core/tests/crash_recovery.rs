//! Crash recovery (MP M5): drop TANPA shutdown → buka ulang → state utuh.
//! Meniru proses terbunuh di tengah jalan; recovery = transaksi SQLite + file
//! atomik (lihat docs/security/cancellation-safety-review.md).

use drive_core::{DriveConfig, DriveEngine, MasterKeyProvider};

fn cfg(root: &std::path::Path) -> DriveConfig {
    DriveConfig {
        data_dir: root.join("data"),
        cache_dir: root.join("cache"),
        device_name: "crash".to_string(),
        app_version: "0.1.0".to_string(),
        is_portable: true,
        master_key_provider: MasterKeyProvider::Internal,
    }
}

#[tokio::test]
async fn drop_tanpa_shutdown_lalu_buka_ulang() {
    let tmp = tempfile::tempdir().expect("tempdir");

    // Fase 1: engine "crash" — semua handle di-drop tanpa shutdown().
    let fid = {
        let e = DriveEngine::initialize(cfg(tmp.path()))
            .await
            .expect("init");
        let folder = e.create_folder(None, "Kerja".into()).expect("folder");
        let f = e
            .import_local_file(Some(folder), "proposal".into(), 42)
            .expect("file");
        e.set_setting("rate_preset", "fast").expect("set");
        // NO shutdown — simulasikan crash (drop Arc terakhir).
        f
    };

    // Fase 2: engine baru pada data yang sama.
    let e2 = DriveEngine::initialize(cfg(tmp.path()))
        .await
        .expect("reopen");
    let report = e2.self_check().await.expect("self_check");
    assert!(report.ok, "DB pulih penuh: {report:?}");

    // Data fasa-1 selamat (transaksi ter-commit sebelum crash).
    let files = e2.list_files(None).expect("files");
    // folder "Kerja" ada di root — file ada di dalamnya:
    let folders = e2.list_folders().expect("folders");
    assert_eq!(folders.len(), 1, "folder selamat");
    assert!(!fid.is_empty());
    let detail = e2.get_file_detail(fid).expect("detail selamat");
    assert_eq!(detail.name, "proposal");
    assert_eq!(detail.size_bytes, 42);
    let _ = files;

    // Setting ikut selamat (persist di DB).
    let s = e2.get_settings().expect("settings");
    assert_eq!(s.rate_preset, "fast");
    e2.shutdown().await;
}
