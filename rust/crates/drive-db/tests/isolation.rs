//! Isolasi multi-akun (§11.1, §19): database per akun terpisah + penjaga
//! path traversal pada `account_id`.

use drive_db::Db;
use drive_db::db::validate_account_id;
use drive_db::error::DbError;

const KEY_A: [u8; 32] = [0xA1; 32];
const KEY_B: [u8; 32] = [0xB2; 32];

fn temp_root() -> tempfile::TempDir {
    tempfile::tempdir().expect("tempdir")
}

/// Data akun A tidak pernah terlihat dari akun B (DB fisik terpisah + kunci
/// berbeda — semua query terbatas pada satu koneksi per akun).
#[test]
fn isolasi_penuh_antar_akun() {
    let root = temp_root();
    let mut a = Db::open_account(root.path(), "akun-a", &KEY_A).expect("akun a");
    a.insert_file(&drive_db::NewFile {
        name: "rahasia-a.txt",
        folder_id: None,
        size_bytes: 5,
        original_mime: None,
        is_encrypted: false,
        enc_salt_hex: None,
        blake3_hash: None,
        sha256_hash: None,
        source_origin: None,
        manifest_msg_id: None,
        mtime_ms: 1,
    })
    .expect("insert a");
    a.search_fts("rahasia").expect("fts a");
    a.close().expect("tutup a");

    let mut b = Db::open_account(root.path(), "akun-b", &KEY_B).expect("akun b");
    let files = b.list_folder(None).expect("list b");
    assert!(
        files.is_empty(),
        "akun B tidak boleh melihat data A: {files:?}"
    );
    let hits = b.search_fts("rahasia").expect("fts b");
    assert!(hits.is_empty(), "FTS B bersih: {hits:?}");
    b.close().expect("tutup b");

    // Buka A lagi — data A utuh.
    let mut a2 = Db::open_account(root.path(), "akun-a", &KEY_A).expect("akun a ulang");
    let files = a2.list_folder(None).expect("list a");
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].name, "rahasia-a.txt");
    a2.close().expect("tutup");
}

/// `account_id` ilegal (traversal/panjang/karakter) ditolak SEBELUM menyentuh
/// filesystem (§11.1).
#[test]
fn account_id_traversal_ditolak() {
    let too_long = "x".repeat(65);
    let max_len = "x".repeat(64);
    let bad_ids = [
        "..",
        "../etc",
        "a/b",
        "a\\b",
        "",
        too_long.as_str(),
        "spasi id",
        "titik.id",
    ];
    for bad in bad_ids {
        let err = validate_account_id(bad).expect_err("harus ditolak");
        assert!(
            matches!(err, DbError::AccountIdInvalid),
            "{bad:?} → {err:?}"
        );
    }
    for good in ["a", "akun-1", "User_01", max_len.as_str()] {
        validate_account_id(good).expect("harus diterima");
    }
    // open_account langsung juga menolak (jalur produksi).
    let root = temp_root();
    let err = Db::open_account(root.path(), "../evil", &KEY_A).expect_err("traversal");
    assert!(matches!(err, DbError::AccountIdInvalid));
}
