//! Persistensi worker bot (`bot_workers`): upsert/list/rate/hapus.

use drive_db::{BotWorkerRow, Db};

const KEY: [u8; 32] = [0x66; 32];

fn buka() -> (tempfile::TempDir, Db) {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("index.db");
    let db = Db::open(&path, &KEY).expect("buka");
    (dir, db)
}

fn row(id: &str) -> BotWorkerRow {
    BotWorkerRow {
        id: id.to_string(),
        status: "pending".to_string(),
        cooldown_until_ms: 0,
        rate_interval_ms: 80,
        rate_burst: 8,
        max_parallel: 4,
        total_uploads: 0,
        total_flood_waits: 0,
        token_sealed: Vec::new(),
        username: None,
    }
}

#[test]
fn upsert_list_rate_hapus() {
    let (_dir, mut db) = buka();
    assert!(db.list_bot_workers().expect("list kosong").is_empty());

    db.upsert_bot_worker(&row("bot-a")).expect("simpan a");
    db.upsert_bot_worker(&row("bot-b")).expect("simpan b");
    let rows = db.list_bot_workers().expect("list");
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].id, "bot-a");
    assert_eq!(rows[1].rate_burst, 8);

    // Timpa + rate.
    let mut a2 = row("bot-a");
    a2.rate_interval_ms = 200;
    a2.total_uploads = 7;
    db.upsert_bot_worker(&a2).expect("timpa a");
    db.update_bot_worker_rate_limit("bot-a", 123, 3)
        .expect("rate a");
    let list = db.list_bot_workers().expect("list2");
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].rate_interval_ms, 123);
    assert_eq!(list[0].rate_burst, 3);
    assert_eq!(list[0].total_uploads, 7);

    // Rate id tak dikenal → NotFound.
    assert!(db.update_bot_worker_rate_limit("hantu", 100, 2).is_err());
    assert!(db.delete_bot_worker("hantu").is_err());

    db.delete_bot_worker("bot-a").expect("hapus a");
    let list = db.list_bot_workers().expect("list3");
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, "bot-b");
}

#[test]
fn ikatan_bot_channel_terhitung() {
    let (_dir, mut db) = buka();
    let ch = db.insert_channel("utama", "").expect("channel");
    db.upsert_bot_worker(&row("bot-a")).expect("bot a");
    db.upsert_bot_worker(&row("bot-b")).expect("bot b");

    assert_eq!(db.count_channel_bot_bindings(&ch.id).expect("count0"), 0);
    db.insert_channel_bot_binding(&ch.id, "bot-a", true)
        .expect("ikat a");
    db.insert_channel_bot_binding(&ch.id, "bot-b", false)
        .expect("ikat b");
    // Idempoten pasangan yang sama.
    db.insert_channel_bot_binding(&ch.id, "bot-a", true)
        .expect("ikat a lagi");
    assert_eq!(db.count_channel_bot_bindings(&ch.id).expect("count"), 2);
    assert_eq!(
        db.count_channel_bot_bindings("channel-hantu")
            .expect("count hantu"),
        0
    );
}
