//! Channel lokal (kontrak §3, migrasi v3): CRUD + baca-kembali rollover.

use drive_db::Db;
use drive_db::error::DbError;

const KEY: [u8; 32] = [0x44; 32];

fn buka() -> (tempfile::TempDir, Db) {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("index.db");
    let db = Db::open(&path, &KEY).expect("buka");
    (dir, db)
}

/// Channel pertama otomatis primer; urutan daftar: primer lebih dulu.
#[test]
fn channel_pertama_primer_dan_urutan() {
    let (_dir, mut db) = buka();
    let pertama = db.insert_channel("Simpan", "utama").expect("insert 1");
    assert!(pertama.is_primary);
    assert_eq!(pertama.title, "Simpan");
    assert_eq!(pertama.part_limit, 4000);
    assert_eq!(pertama.rollover_threshold_pct, 80);
    assert!(pertama.rollover_enabled);
    let kedua = db.insert_channel("Cadangan", "").expect("insert 2");
    assert!(!kedua.is_primary);
    let rows = db.list_channels().expect("list");
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].id, pertama.id);
}

/// `set_primary` eksklusif + rollover terbaca kembali; id asing = NotFound.
#[test]
fn set_primary_dan_rollover_baca_kembali() {
    let (_dir, mut db) = buka();
    let a = db.insert_channel("A", "").expect("a");
    let b = db.insert_channel("B", "").expect("b");
    db.set_primary_channel(&b.id).expect("set primary");
    let rows = db.list_channels().expect("list");
    assert_eq!(rows.iter().filter(|r| r.is_primary).count(), 1);
    assert!(rows.iter().find(|r| r.id == b.id).expect("b").is_primary);
    db.update_channel_rollover(&a.id, false, 70)
        .expect("rollover");
    let a2 = db.channel_by_id(&a.id).expect("baca a");
    assert!(!a2.rollover_enabled);
    assert_eq!(a2.rollover_threshold_pct, 70);
    let err = db.set_primary_channel("hantu").expect_err("wajib gagal");
    assert!(matches!(err, DbError::NotFound("channel")), "{err:?}");
    let err = db
        .update_channel_rollover("hantu", true, 80)
        .expect_err("wajib gagal");
    assert!(matches!(err, DbError::NotFound("channel")), "{err:?}");
}
