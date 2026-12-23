//! Matriks uji SQLCipher (§19): wrong-key reject + bukti tidak ada plaintext
//! pada file utama, WAL, atau journal (Master Prompt §11.4).

use drive_db::Db;
use drive_db::error::DbError;

const KEY_A: [u8; 32] = [0xA1; 32];
const KEY_B: [u8; 32] = [0xB2; 32];
const MARKER: &str = "RAHASIA-NOMOR-TELEGRAM-123456789";

fn temp_dir() -> tempfile::TempDir {
    tempfile::tempdir().expect("tempdir")
}

/// Kunci salah pada database ADA → ditolak generik `WrongKey`.
#[test]
fn wrong_key_ditolak() {
    let dir = temp_dir();
    let path = dir.path().join("index.db");
    {
        let mut db = Db::open(&path, &KEY_A).expect("buka kunci A");
        db.upsert_folder("g1", None, "folder-a").expect("folder");
        db.close().expect("tutup");
    }
    let err = Db::open(&path, &KEY_B).expect_err("kunci salah wajib gagal");
    assert!(matches!(err, DbError::WrongKey), "dapat: {err:?}");
}

/// File utama + WAL/journal TIDAK memuat konten sensitif plaintext (§11.4).
#[test]
fn tanpa_plaintext_pada_file_sampingan() {
    let dir = temp_dir();
    let path = dir.path().join("index.db");
    {
        let mut db = Db::open(&path, &KEY_A).expect("buka");
        let fid = db
            .insert_file(&drive_db::NewFile {
                name: MARKER,
                folder_id: None,
                size_bytes: 10,
                original_mime: Some("text/plain"),
                is_encrypted: false,
                enc_salt_hex: None,
                blake3_hash: Some(MARKER),
                sha256_hash: None,
                source_origin: None,
                manifest_msg_id: None,
                mtime_ms: 1,
            })
            .expect("insert");
        assert_eq!(db.count_parts(&fid).expect("parts"), 0);
        db.close().expect("tutup + checkpoint");
    }
    for name in [
        "index.db",
        "index.db-wal",
        "index.db-shm",
        "index.db-journal",
    ] {
        let p = dir.path().join(name);
        if !p.exists() {
            continue;
        }
        let bytes = std::fs::read(&p).expect("baca file db");
        let hay = String::from_utf8_lossy(&bytes);
        assert!(!hay.contains(MARKER), "marker plaintext bocor di {name}");
    }
    // Buka ulang dengan kunci benar → data terlihat (terenkripsi, bukan hilang).
    let mut db = Db::open(&path, &KEY_A).expect("buka ulang");
    let rows = db.list_folder(None).expect("list");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, MARKER);
    db.close().expect("tutup");
}
