//! Kuota cache + LRU + pinning (§11.8, §19): pinned selamat, LRU deterministik,
//! `CacheQuotaUnreachable` jujur, clear per kategori tidak menyentuh pin.

use drive_db::error::DbError;
use drive_db::{Db, cache};

const KEY: [u8; 32] = [0xC7; 32];

fn temp_db() -> (tempfile::TempDir, Db) {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("index.db");
    let db = Db::open(&path, &KEY).expect("buka");
    (dir, db)
}

/// LRU menghapus yang terlama lebih dulu; pinned tidak pernah disentuh.
#[test]
fn evict_lru_dan_pin_selamat() {
    let (_dir, mut db) = temp_db();
    // total 120; pinned d (t=0); unpinned a(1) b(2) c(3).
    cache::cache_insert(&mut db, "d", "thumb", None, 30, true, 0).expect("d");
    cache::cache_insert(&mut db, "a", "thumb", None, 30, false, 1).expect("a");
    cache::cache_insert(&mut db, "b", "video", None, 30, false, 2).expect("b");
    cache::cache_insert(&mut db, "c", "video", None, 30, false, 3).expect("c");

    let evicted = cache::cache_evict(&mut db, 50).expect("evict");
    assert_eq!(
        evicted,
        vec!["a".to_string(), "b".to_string(), "c".to_string()]
    );
    let keys = cache::cache_keys(&mut db).expect("keys");
    assert_eq!(keys, vec![("d".to_string(), true)]);
    assert!(cache::cache_total_bytes(&mut db).expect("total") <= 50);
    db.close().expect("tutup");
}

/// Total hanya berisi pinned melebihi kuota → error jujur, bukan sukses palsu.
#[test]
fn kuota_tak_tercapai_karena_pin() {
    let (_dir, mut db) = temp_db();
    cache::cache_insert(&mut db, "p1", "video", None, 100, true, 1).expect("p1");
    let err = cache::cache_evict(&mut db, 10).expect_err("harus gagal");
    assert!(matches!(err, DbError::CacheQuotaUnreachable), "{err:?}");
    // Pinned tetap ada.
    let keys = cache::cache_keys(&mut db).expect("keys");
    assert_eq!(keys.len(), 1);
    db.close().expect("tutup");
}

/// `cache_touch` memindahkan posisi LRU (yang disentuh jadi terbaru).
#[test]
fn touch_memperbarui_lru() {
    let (_dir, mut db) = temp_db();
    cache::cache_insert(&mut db, "x", "c", None, 30, false, 1).expect("x");
    cache::cache_insert(&mut db, "y", "c", None, 30, false, 2).expect("y");
    cache::cache_touch(&mut db, "x", 9).expect("touch");
    let evicted = cache::cache_evict(&mut db, 30).expect("evict");
    assert_eq!(
        evicted,
        vec!["y".to_string()],
        "y terlama setelah x disentuh"
    );
    db.close().expect("tutup");
}

/// `clear_cache_category` menghapus non-pinned kategori itu saja.
#[test]
fn clear_kategori_hormati_pin() {
    let (_dir, mut db) = temp_db();
    cache::cache_insert(&mut db, "i1", "img", None, 10, false, 1).expect("i1");
    cache::cache_insert(&mut db, "i2", "img", None, 10, true, 2).expect("i2");
    cache::cache_insert(&mut db, "v1", "vid", None, 10, false, 3).expect("v1");
    let n = cache::cache_clear_category(&mut db, "img").expect("clear");
    assert_eq!(n, 1);
    let keys = cache::cache_keys(&mut db).expect("keys");
    let mut names: Vec<String> = keys.into_iter().map(|(k, _)| k).collect();
    names.sort();
    assert_eq!(names, vec!["i2".to_string(), "v1".to_string()]);
    db.close().expect("tutup");
}

/// Update ukuran entri TIDAK men-reset pin maupun lama akses (bug umum).
#[test]
fn upsert_tidak_menghapus_pin() {
    let (_dir, mut db) = temp_db();
    cache::cache_insert(&mut db, "k", "c", None, 10, true, 5).expect("insert");
    cache::cache_insert(&mut db, "k", "c", Some("ref"), 20, false, 99).expect("update");
    let keys = cache::cache_keys(&mut db).expect("keys");
    assert_eq!(keys, vec![("k".to_string(), true)], "pin harus bertahan");
    assert_eq!(cache::cache_total_bytes(&mut db).expect("total"), 20);
    db.close().expect("tutup");
}
