//! Integration test Bot API `drive-core` terhadap mock HTTP loopback
//! (M7e): format token → getMe → getChatMember → seal+persist+ikat →
//! health → demote+lepas; restart memulihkan identitas+token (unseal).

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use drive_core::{DriveConfig, DriveEngine, DriveError, MasterKeyProvider};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const BOT_TOKEN: &str = "123456789:AAEtest-token-value-1234567890abcd";

fn cfg(root: &std::path::Path) -> DriveConfig {
    DriveConfig {
        data_dir: root.join("data"),
        cache_dir: root.join("cache"),
        device_name: "bot-api-test".to_string(),
        app_version: "1.0.0".to_string(),
        is_portable: true,
        master_key_provider: MasterKeyProvider::Internal,
    }
}

/// Mock Bot API HTTP loopback; mengembalikan alamat + penghitung demote.
async fn spawn_bot_api_mock() -> (std::net::SocketAddr, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind mock");
    let addr = listener.local_addr().expect("alamat mock");
    let demotes = Arc::new(AtomicUsize::new(0));
    let counter = demotes.clone();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let c = counter.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 8192];
                let mut received: Vec<u8> = Vec::new();
                loop {
                    match stream.read(&mut buf).await {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            received.extend_from_slice(&buf[..n]);
                            let text = String::from_utf8_lossy(&received);
                            if let Some(hend) = text.find("\r\n\r\n") {
                                let head = &text[..hend];
                                let clen: usize = head
                                    .lines()
                                    .find_map(|l| {
                                        l.to_ascii_lowercase()
                                            .strip_prefix("content-length:")
                                            .and_then(|v| v.trim().parse().ok())
                                    })
                                    .unwrap_or(0);
                                if received.len() >= hend + 4 + clen {
                                    break;
                                }
                            }
                            if received.len() > 65536 {
                                break;
                            }
                        }
                    }
                }
                let req = String::from_utf8_lossy(&received).into_owned();
                let first = req.lines().next().unwrap_or_default().to_string();
                let path = first
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or_default()
                    .split('?')
                    .next()
                    .unwrap_or_default()
                    .to_string();
                let (status, body): (&str, &str) = if path.ends_with("/getMe") {
                    (
                        "200 OK",
                        r#"{"ok":true,"result":{"id":123456789,"is_bot":true,"first_name":"Penyimpan","username":"penyimpan_bot"}}"#,
                    )
                } else if path.ends_with("/getChatMember") {
                    (
                        "200 OK",
                        r#"{"ok":true,"result":{"status":"administrator","user":{"id":123456789}}}"#,
                    )
                } else if path.ends_with("/promoteChatMember") {
                    c.fetch_add(1, Ordering::SeqCst);
                    ("200 OK", r#"{"ok":true,"result":true}"#)
                } else {
                    (
                        "404 Not Found",
                        r#"{"ok":false,"error_code":404,"description":"Not Found"}"#,
                    )
                };
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes()).await;
                let _ = stream.shutdown().await;
            });
        }
    });
    (addr, demotes)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn add_health_remove_bot_roundtrip() {
    let (api_addr, demotes) = spawn_bot_api_mock().await;
    let root = TempDir::new().expect("tempdir");
    let engine = DriveEngine::initialize(cfg(root.path()))
        .await
        .expect("engine init");
    engine
        .set_setting("bot_api_base_url", &format!("http://{api_addr}"))
        .expect("setting bot api");

    // Channel lokal terhubung Telegram (seed langsung di DB).
    let channel_id = {
        let key_bytes = std::fs::read(root.path().join("data/master.key")).expect("master key");
        let mut key = [0u8; 32];
        key.copy_from_slice(&key_bytes);
        let mut db = drive_db::Db::open_account(&root.path().join("data"), "default", &key)
            .expect("buka db");
        let row = db.insert_channel("Arsip Bot", "").expect("insert channel");
        db.update_channel_tg_ref(&row.id, 777001, Some(555000111))
            .expect("tg ref");
        row.id
    };

    // Format token jelek ditolak sebelum jaringan.
    match engine
        .add_bot_to_channel(channel_id.clone(), "token-jelek".to_string())
        .await
    {
        Err(DriveError::InvalidArgument { field, .. }) => assert_eq!(field, "bot_token"),
        other => panic!("tak disangka: {other:?}"),
    }

    // Tambah bot: getMe + admin terverifikasi → terikat, username terisi.
    let info = engine
        .add_bot_to_channel(channel_id.clone(), BOT_TOKEN.to_string())
        .await
        .expect("tambah bot");
    assert_eq!(info.bot_id, "123456789");
    assert_eq!(info.username.as_deref(), Some("penyimpan_bot"));
    assert_eq!(info.admin_count, 1);

    // Kuota admin membaca ikatan yang sama.
    let quota = engine
        .get_channel_admin_quota(channel_id.clone())
        .expect("kuota");
    assert_eq!(quota.used, 1);

    // Token terseal di DB: ada, lebih panjang dari token, tanpa plaintext.
    {
        let key_bytes = std::fs::read(root.path().join("data/master.key")).expect("master key");
        let mut key = [0u8; 32];
        key.copy_from_slice(&key_bytes);
        let mut db = drive_db::Db::open_account(&root.path().join("data"), "default", &key)
            .expect("buka db");
        let rows = db.list_bot_workers().expect("daftar worker");
        assert_eq!(rows.len(), 1);
        let sealed = &rows[0].token_sealed;
        assert!(sealed.len() >= BOT_TOKEN.len() + 28, "seal terlalu pendek");
        assert!(
            !sealed
                .windows(BOT_TOKEN.len())
                .any(|w| w == BOT_TOKEN.as_bytes()),
            "plaintext token bocor ke DB"
        );
        assert_eq!(rows[0].username.as_deref(), Some("penyimpan_bot"));
    }

    // Health: terverifikasi sehat (global + per channel).
    let health = engine.check_bots_health(None).await.expect("health");
    assert_eq!(health.len(), 1);
    assert!(health[0].ok);
    assert_eq!(health[0].state, "active");
    assert_eq!(health[0].username.as_deref(), Some("penyimpan_bot"));
    let health_ch = engine
        .check_bots_health(Some(channel_id.clone()))
        .await
        .expect("health channel");
    assert_eq!(health_ch.len(), 1);

    // Cabut: demote Bot API terpanggil sekali, ikatan lepas.
    engine
        .remove_bot_from_channel(channel_id.clone(), 123456789)
        .await
        .expect("cabut bot");
    assert_eq!(demotes.load(Ordering::SeqCst), 1);
    let quota2 = engine
        .get_channel_admin_quota(channel_id.clone())
        .expect("kuota 2");
    assert_eq!(quota2.used, 0);
    // Cabut kedua → NotFound.
    match engine
        .remove_bot_from_channel(channel_id.clone(), 123456789)
        .await
    {
        Err(DriveError::NotFound { .. }) => {}
        other => panic!("tak disangka: {other:?}"),
    }

    // Restart: identitas + token terpulihkan (unseal), health tetap hijau.
    drop(engine);
    let engine2 = DriveEngine::initialize(cfg(root.path()))
        .await
        .expect("engine init 2");
    engine2
        .set_setting("bot_api_base_url", &format!("http://{api_addr}"))
        .expect("setting bot api 2");
    let bots = engine2.list_bots().expect("list bots");
    assert_eq!(bots.len(), 1);
    assert_eq!(bots[0].username.as_deref(), Some("penyimpan_bot"));
    assert_eq!(bots[0].admin_count, 0);
    let health2 = engine2.check_bots_health(None).await.expect("health 2");
    assert_eq!(health2.len(), 1);
    assert!(health2[0].ok, "health restart: {:?}", health2[0]);
}
