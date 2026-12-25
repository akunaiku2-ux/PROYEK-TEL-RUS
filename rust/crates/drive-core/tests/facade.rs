//! Matriks uji facade M3 (kontrak `core-api-spec.md` + §19 RedactedLogger):
//! settings/folder/file/bot/preview/stream/config-encrypt/logs — semuanya
//! lewat API publik `DriveEngine`.

use drive_core::{DriveConfig, DriveEngine, MasterKeyProvider};

fn cfg(root: &std::path::Path) -> DriveConfig {
    DriveConfig {
        data_dir: root.join("data"),
        cache_dir: root.join("cache"),
        device_name: "CI Facade".to_string(),
        app_version: "0.1.0".to_string(),
        is_portable: true,
        master_key_provider: MasterKeyProvider::Internal,
    }
}

async fn engine(root: &std::path::Path) -> std::sync::Arc<DriveEngine> {
    DriveEngine::initialize(cfg(root))
        .await
        .expect("initialize")
}

#[tokio::test]
async fn lifecycle_dan_self_check_db_nyata() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let e = engine(tmp.path()).await;
    let report = e.self_check().await.expect("self_check");
    assert!(report.db_open, "DB SQLCipher harus terbuka");
    assert!(report.ok, "report: {report:?}");
    assert_eq!(report.schema_version, drive_db::SCHEMA_VERSION);
    assert!(
        report
            .components
            .iter()
            .any(|c| c.name == "database" && c.status == "ok")
    );
    e.shutdown().await;
}

#[tokio::test]
async fn settings_roundtrip_validasi() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let e = engine(tmp.path()).await;
    let s = e.get_settings().expect("default");
    assert_eq!(s.rate_preset, "balanced");
    e.set_setting("rate_preset", "fast").expect("set");
    assert_eq!(e.get_settings().expect("baca").rate_preset, "fast");
    // Nilai/kunci tak dikenal → InvalidArgument.
    assert!(e.set_setting("rate_preset", "nonsense").is_err());
    assert!(e.set_setting("unknown_key", "x").is_err());
    e.shutdown().await;
}

#[tokio::test]
async fn folder_file_search() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let e = engine(tmp.path()).await;
    let id = e.create_folder(None, "Dokumen".into()).expect("folder");
    let folders = e.list_folders().expect("list");
    assert_eq!(folders.len(), 1);
    assert_eq!(folders[0].name, "Dokumen");
    // Nama berbahaya ditolak.
    assert!(e.create_folder(None, "../evil".into()).is_err());
    assert!(e.create_folder(None, "a/b".into()).is_err());

    // File via jalur impor manual (kontrak §14.6).
    let fid = e
        .import_local_file(Some(id.clone()), "laporan-rahasia".into(), 10)
        .expect("import");
    assert!(!fid.is_empty());
    let files = e.list_files(Some(id)).expect("files");
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].name, "laporan-rahasia");
    let hits = e.search_files("rahasia".into()).expect("cari");
    assert_eq!(hits.len(), 1, "FTS bekerja lewat facade");
    e.shutdown().await;
}

#[tokio::test]
async fn bots_dan_transfer_download_queries() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let e = engine(tmp.path()).await;
    e.bot_add("bot-1".into(), "balanced".into()).expect("add");
    e.bot_add("bot-2".into(), "fast".into()).expect("add");
    let bots = e.list_bots().expect("list");
    assert_eq!(bots.len(), 2);
    assert!(e.bot_add("x".into(), "nonsense".into()).is_err());
    e.bot_remove("bot-1".into()).expect("remove");
    assert_eq!(e.list_bots().expect("list2").len(), 1);
    assert!(e.bot_remove("ghost".into()).is_err());

    // Query transfer/unduh/backup dari DB (kosong — bukan error).
    assert!(e.list_transfers().expect("tr").is_empty());
    assert!(e.list_download_tasks().expect("dl").is_empty());
    assert!(e.list_backup_rules().expect("bk").is_empty());
    let sync = e.get_sync_status("checkpoint".into()).expect("sync");
    assert_eq!(sync.value, "");
    e.shutdown().await;
}

#[tokio::test]
async fn vault_config_encrypt_logs() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let e = engine(tmp.path()).await;

    // Vault: locked awal → unlock → status.
    let st = e.get_encryption_status().expect("status");
    assert!(st.locked, "vault belum dibuka");
    e.unlock_vault("kata-sandi-kuat").expect("unlock");
    let st = e.get_encryption_status().expect("status2");
    assert!(!st.locked);
    e.lock_vault().expect("lock");
    assert!(e.get_encryption_status().expect("s3").locked);
    // Passphrase pendek ditolak.
    assert!(e.unlock_vault("pendek").is_err());

    // Config export → import roundtrip; passphrase salah ditolak.
    let json = r#"{"locale":"id","rate_preset":"fast"}"#;
    let blob = e
        .export_config_encrypted(json, "kata-sandi-kuat")
        .expect("export");
    assert!(blob.len() > json.len());
    // Tidak ada plaintext JSON di blob.
    assert!(!String::from_utf8_lossy(&blob).contains("kata-sandi-kuat"));
    assert!(!String::from_utf8_lossy(&blob).contains("rate_preset"));
    let back = e
        .import_config_encrypted(&blob, "kata-sandi-kuat")
        .expect("import");
    assert_eq!(back, json);
    assert!(e.import_config_encrypted(&blob, "salah-sekali").is_err());

    // Log: secret tersensor sebelum masuk ring.
    e.log_internal(
        "info",
        "login +6281234567890 token=1234567890:AAE3SECRETabcdefGHIJKLMNOP",
    );
    let logs = e.get_redacted_logs().expect("logs");
    assert!(!logs.is_empty());
    let all: String = logs.iter().map(|l| l.message.clone()).collect();
    assert!(!all.contains("6281234567890"), "{all}");
    assert!(!all.contains("AAE3SECRETabcdef"), "{all}");
    assert!(all.contains("[REDACTED]"));
    e.shutdown().await;
}

#[tokio::test]
async fn stream_url_tanpa_bocor_token_penuh() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let e = engine(tmp.path()).await;
    let su = e.open_stream_url("obj-1".into()).expect("url");
    assert!(su.url.starts_with("http://127.0.0.1:"));
    assert_eq!(su.token_suffix4.len(), 4);
    assert!(su.expires_at > 0);
    // Token penuh TIDAK muncul di log meski URL pernah dicatat operator.
    e.log_internal("info", &format!("buka {}", su.url));
    let logs = e.get_redacted_logs().expect("logs");
    let all: String = logs.iter().map(|l| l.message.clone()).collect();
    // URL berisi token32-hex → hex panjang tersensor.
    assert!(!all.contains(&su.token_suffix4) || all.contains("[REDACTED]"));
    e.shutdown().await;
}

#[tokio::test]
async fn preview_lewat_facade() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let e = engine(tmp.path()).await;
    let text = e
        .preview_document("md", b"# Halo\nisi catatan".to_vec())
        .expect("md");
    assert!(text.contains("Halo"));
    // Tipe tak cocok → error typed (bukan panic).
    assert!(e.preview_document("docx", b"MZ\x90\x00".to_vec()).is_err());
    assert!(e.preview_document("doc9", vec![]).is_err());
    e.shutdown().await;
}

#[tokio::test]
async fn auth_transport_jujur_bukan_stub() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let e = engine(tmp.path()).await;
    // Validasi input jalan dulu (M7: transport nyata, bukan stub — tanpa
    // kredensial API hasilnya InvalidArgument jujur, bukan Network palsu).
    let err = e.start_phone_login("bukan-nomor".into()).await;
    assert!(matches!(
        err,
        Err(drive_core::DriveError::InvalidArgument { .. })
    ));
    let err = e.start_phone_login("+6281234567890".into()).await;
    assert!(
        matches!(
            err,
            Err(drive_core::DriveError::InvalidArgument { .. })
        ),
        "tanpa kredensial harus InvalidArgument: {err:?}"
    );
    // Kode tanpa alur login berjalan → AuthRequired (bukan Network).
    let err = e.submit_login_code("12345".into()).await;
    assert!(matches!(err, Err(drive_core::DriveError::AuthRequired)));
    e.shutdown().await;
    // Setelah shutdown → Shutdown di semua method.
    assert!(matches!(
        e.get_settings(),
        Err(drive_core::DriveError::Shutdown)
    ));
}

#[tokio::test]
async fn api_credentials_tidak_keluar() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let e = engine(tmp.path()).await;
    e.set_api_credentials(123456, "0123456789abcdef0123456789abcdef".into())
        .expect("simpan");
    assert!(e.set_api_credentials(0, "x".into()).is_err());
    // Tidak ada API pengembalian api_hash — get_settings tidak memuatnya.
    let s = e.get_settings().expect("s");
    let repr = format!("{s:?}");
    assert!(!repr.contains("0123456789abcdef"));
    e.shutdown().await;
}

// ---------- Issue #12 (handoff ui-to-core): detail + pindah folder ----------
#[tokio::test]
async fn file_detail_move_dan_siklus_folder() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let e = engine(tmp.path()).await;
    let a = e.create_folder(None, "A".into()).expect("a");
    let b = e.create_folder(Some(a.clone()), "B".into()).expect("b");
    let fid = e
        .import_local_file(Some(a.clone()), "dokumen".into(), 5)
        .expect("file");

    // get_file_detail: metadata penuh + field baru (issue #9 sebagian).
    let d = e.get_file_detail(fid.clone()).expect("detail");
    assert_eq!(d.name, "dokumen");
    assert_eq!(d.size_bytes, 5);
    assert!(d.parts.is_empty(), "belum ada part tercatat");
    assert!(!d.is_encrypted);
    assert!(d.sha256_hash.is_none());
    assert_eq!(d.folder_id.as_deref(), Some(a.as_str()));

    // Tak ada → NotFound (kontrak §5).
    assert!(matches!(
        e.get_file_detail("tidak-ada".into()),
        Err(drive_core::DriveError::NotFound { .. })
    ));

    // move_file ke B.
    let moved = e
        .move_file(fid.clone(), Some(b.clone()))
        .expect("move_file");
    assert_eq!(moved.folder_id.as_deref(), Some(b.as_str()));

    // A → B = SIKLUS (B keturunan A) → Conflict; A → A juga Conflict.
    let cyc = e.move_folder(a.clone(), Some(b.clone()));
    assert!(
        matches!(cyc, Err(drive_core::DriveError::Conflict { .. })),
        "siklus harus Conflict: {cyc:?}"
    );
    let self_cyc = e.move_folder(a.clone(), Some(a.clone()));
    assert!(matches!(
        self_cyc,
        Err(drive_core::DriveError::Conflict { .. })
    ));

    // Induk tak ada → NotFound.
    let missing = e.move_folder(b.clone(), Some("folder-hilang".into()));
    assert!(matches!(
        missing,
        Err(drive_core::DriveError::NotFound { .. })
    ));

    // Pindah A ke root sah; file tetap menempel pada foldernya (B).
    let fe = e.move_folder(a.clone(), None).expect("move_folder root");
    assert!(fe.parent_id.is_none(), "root = None");
    let d2 = e.get_file_detail(fid).expect("detail2");
    assert_eq!(d2.folder_id.as_deref(), Some(b.as_str()));
    e.shutdown().await;
}
