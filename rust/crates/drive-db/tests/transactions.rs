//! Transaksi lintas tabel — all-or-nothing (§18.1, §19): operasi gagal TIDAK
//! meninggalkan state parsial (invariant yang menyelamatkan data).

use drive_db::error::DbError;
use drive_db::{Db, NewFile, NewPart};

const KEY: [u8; 32] = [0x71; 32];

fn temp_db() -> (tempfile::TempDir, Db) {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("index.db");
    let db = Db::open(&path, &KEY).expect("buka");
    (dir, db)
}

/// `move_file` ke folder tak ada → NotFound + folder asal TIDAK berubah.
#[test]
fn move_gagal_file_tidak_pindah() {
    let (_dir, mut db) = temp_db();
    let folder = db.upsert_folder("g", None, "asal").expect("folder");
    let id = db
        .insert_file(&NewFile {
            name: "f.txt",
            folder_id: Some(&folder),
            size_bytes: 1,
            original_mime: None,
            is_encrypted: false,
            enc_salt_hex: None,
            blake3_hash: None,
            sha256_hash: None,
            source_origin: None,
            manifest_msg_id: None,
            mtime_ms: 1,
        })
        .expect("file");
    let err = db
        .move_file(&id, Some("folder-tidak-ada"))
        .expect_err("wajib gagal");
    assert!(matches!(err, DbError::NotFound(_)), "{err:?}");
    // Masih di folder asal.
    let in_folder = db.list_folder(Some(&folder)).expect("list");
    assert_eq!(in_folder.len(), 1);
    assert_eq!(in_folder[0].id, id);
    db.close().expect("tutup");
}

/// `add_part` gagal (FK file tak ada) → TIDAK ada baris part parsial +
/// `part_count` tidak berubah.
#[test]
fn add_part_gagal_tanpa_jejak() {
    let (_dir, mut db) = temp_db();
    let err = db
        .add_part(NewPart {
            logical_file_id: "file-hantu",
            part_index: 0,
            channel_id: None,
            tg_message_id: None,
            tg_document_id: None,
            tg_access_hash: None,
            part_size_bytes: 10,
            plain_offset: 0,
            plain_size_bytes: 10,
            stored_name: None,
            uploaded_by_worker_id: None,
        })
        .expect_err("FK wajib gagal");
    assert!(matches!(err, DbError::Sqlite(_)), "{err:?}");
    let parts = db.count_parts("file-hantu").expect("hitung");
    assert_eq!(parts, 0, "tak boleh ada baris parsial");
    db.close().expect("tutup");
}

/// `delete_folder` atomik: tombstone + dorong-file + hapus-folder terjadi
/// bersamaan — membuktikan ketiga langkah dalam SATU transaksi.
#[test]
fn delete_folder_all_or_nothing() {
    let (_dir, mut db) = temp_db();
    let folder = db.upsert_folder("g", None, "isi").expect("folder");
    let id = db
        .insert_file(&NewFile {
            name: "dalam.txt",
            folder_id: Some(&folder),
            size_bytes: 1,
            original_mime: None,
            is_encrypted: false,
            enc_salt_hex: None,
            blake3_hash: None,
            sha256_hash: None,
            source_origin: None,
            manifest_msg_id: None,
            mtime_ms: 1,
        })
        .expect("file");
    db.delete_folder(&folder, None).expect("hapus");

    // Ketiga efek sekaligus: file tak lagi menempel pada folder lama.
    assert!(
        db.list_folder(Some(&folder)).expect("list lama").is_empty(),
        "folder lama harus kosong"
    );
    let root = db.list_folder(None).expect("root");
    assert_eq!(root.len(), 1, "file terdorong ke root");
    assert_eq!(root[0].id, id);
    let ts = db.list_folder_tombstones().expect("ts");
    assert_eq!(ts.len(), 1, "tombstone tercatat");

    // Folder baris sudah tak ada — upsert nama sama = folder BARU (bukan
    // kebangkitan row lama): id berbeda.
    let fresh = db.upsert_folder("g", None, "isi").expect("folder baru");
    assert_ne!(fresh, folder, "harus objek baru, bukan resurrect");
    db.close().expect("tutup");
}

/// Bitmask 512 KiB: set bertahan, cek presisi, reset bersih.
#[test]
fn bitmask_resume_part() {
    let (_dir, mut db) = temp_db();
    db.insert_transfer_job("job1", "upload", "running")
        .expect("job induk");
    assert!(!db.is_block_done("job1", 0, 0).expect("awal"));
    db.mark_block_done("job1", 0, 0).expect("b0");
    db.mark_block_done("job1", 0, 7).expect("b7");
    db.mark_block_done("job1", 0, 8).expect("b8");
    db.mark_block_done("job1", 0, 100).expect("b100");
    assert!(db.is_block_done("job1", 0, 0).expect("b0"));
    assert!(db.is_block_done("job1", 0, 7).expect("b7"));
    assert!(db.is_block_done("job1", 0, 8).expect("b8"));
    assert!(db.is_block_done("job1", 0, 100).expect("b100"));
    assert!(!db.is_block_done("job1", 0, 1).expect("b1"));
    assert!(!db.is_block_done("job1", 0, 99).expect("b99"));
    assert!(!db.is_block_done("job1", 1, 0).expect("part lain"));
    db.clear_part_progress("job1", 0).expect("reset");
    assert!(!db.is_block_done("job1", 0, 0).expect("setelah reset"));
    db.close().expect("tutup");
}
