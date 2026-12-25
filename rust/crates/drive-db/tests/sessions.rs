//! Persistensi sesi MTProto (M7): simpan/muat/timpa/hapus per DC.

use drive_db::Db;

const KEY: [u8; 32] = [0x55; 32];

fn buka() -> (tempfile::TempDir, Db) {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("index.db");
    let db = Db::open(&path, &KEY).expect("buka");
    (dir, db)
}

#[test]
fn simpan_muat_timpa_hapus() {
    let (_dir, mut db) = buka();
    assert!(db.load_session(2).expect("muat kosong").is_none());

    let mut auth_key = [0u8; 256];
    auth_key[0] = 0xAA;
    db.save_session(2, &auth_key, [9; 8], 42).expect("simpan");
    let row = db.load_session(2).expect("muat").expect("ada");
    assert_eq!(row.dc_id, 2);
    assert_eq!(row.auth_key, auth_key.to_vec());
    assert_eq!(row.server_salt, [9; 8]);
    assert_eq!(row.time_offset_secs, 42);

    // Timpa: salt + offset baru menang; DC lain tetap kosong.
    db.save_session(2, &auth_key, [3; 8], -7).expect("timpa");
    let row = db.load_session(2).expect("muat2").expect("ada2");
    assert_eq!(row.server_salt, [3; 8]);
    assert_eq!(row.time_offset_secs, -7);
    assert!(db.load_session(5).expect("dc lain").is_none());

    db.delete_session(2).expect("hapus");
    assert!(db.load_session(2).expect("muat3").is_none());
}
