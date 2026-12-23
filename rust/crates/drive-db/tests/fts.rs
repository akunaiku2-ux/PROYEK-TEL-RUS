//! Konsistensi FTS5 (§11.7, §19): insert/update/delete/rename/move/trash/
//! restore + isolasi akun + data tak-terindeks tidak masuk indeks.

use drive_db::{Db, NewFile};

const KEY: [u8; 32] = [0xF7; 32];

fn new_file<'a>(name: &'a str, hash: Option<&'a str>) -> NewFile<'a> {
    NewFile {
        name,
        folder_id: None,
        size_bytes: 3,
        original_mime: Some("text/plain"),
        is_encrypted: false,
        enc_salt_hex: None,
        blake3_hash: hash,
        sha256_hash: None,
        source_origin: None,
        manifest_msg_id: None,
        mtime_ms: 1,
    }
}

fn temp_db() -> (tempfile::TempDir, Db) {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("index.db");
    let db = Db::open(&path, &KEY).expect("buka");
    (dir, db)
}

/// Insert → ketemu; rename → nama lama hilang, baru ketemu.
#[test]
fn insert_dan_rename_sinkron() {
    let (dir, mut db) = temp_db();
    let id = db
        .insert_file(&new_file("laporan-anggaran", None))
        .expect("insert");
    let hits = db.search_fts("laporan").expect("cari");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].0, id);

    db.rename_file(&id, "notulen-rapat").expect("rename");
    let old = db.search_fts("laporan").expect("cari lama");
    assert!(old.is_empty(), "nama lama harus hilang dari FTS: {old:?}");
    let new = db.search_fts("notulen").expect("cari baru");
    assert_eq!(new.len(), 1);
    assert_eq!(new[0].1, "notulen-rapat");
    db.close().expect("tutup");
    drop(dir);
}

/// Trash → hilang dari FTS; restore → muncul lagi.
#[test]
fn trash_dan_restore() {
    let (_dir, mut db) = temp_db();
    let id = db
        .insert_file(&new_file("foto-liburan", None))
        .expect("insert");
    assert_eq!(db.search_fts("liburan").expect("cari").len(), 1);

    db.set_file_trashed(&id, true).expect("trash");
    let gone = db.search_fts("liburan").expect("cari setelah trash");
    assert!(gone.is_empty(), "trashed tidak boleh terindeks: {gone:?}");
    // List normal juga menyembunyikan trashed.
    let listed = db.list_folder(None).expect("list");
    assert!(listed.is_empty());

    db.set_file_trashed(&id, false).expect("restore");
    let back = db.search_fts("liburan").expect("cari setelah restore");
    assert_eq!(back.len(), 1);
    let listed = db.list_folder(None).expect("list");
    assert_eq!(listed.len(), 1);
    db.close().expect("tutup");
}

/// Move antar folder tidak menghilangkan indeks (nama tak berubah).
#[test]
fn move_tetap_terindeks() {
    let (_dir, mut db) = temp_db();
    let folder = db.upsert_folder("g1", None, "folder-x").expect("folder");
    let id = db
        .insert_file(&new_file("dokumen-penting", None))
        .expect("insert");
    db.move_file(&id, Some(&folder)).expect("move");
    let hits = db.search_fts("penting").expect("cari");
    assert_eq!(hits.len(), 1, "setelah pindah folder tetap terindeks");
    let in_folder = db.list_folder(Some(&folder)).expect("list");
    assert_eq!(in_folder.len(), 1);
    db.close().expect("tutup");
}

/// Hapus permanen → indeks ikut hilang (trigger DELETE).
#[test]
fn delete_hapus_dari_fts() {
    let (_dir, mut db) = temp_db();
    let id = db
        .insert_file(&new_file("sementara", None))
        .expect("insert");
    db.delete_file_permanently(&id).expect("hapus");
    let hits = db.search_fts("sementara").expect("cari");
    assert!(hits.is_empty(), "delete harus membersihkan FTS: {hits:?}");
    let parts = db.count_parts(&id).expect("parts");
    assert_eq!(parts, 0);
    db.close().expect("tutup");
}

/// Hanya `name` yang diindeks — hash/tak ada field tersembunyi di FTS.
#[test]
fn hash_tidak_masuk_indeks() {
    let (_dir, mut db) = temp_db();
    let hash = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    db.insert_file(&new_file("berkas-unik", Some(hash)))
        .expect("insert");
    let by_name = db.search_fts("unik").expect("nama");
    assert_eq!(by_name.len(), 1);
    let by_hash = db.search_fts("e3b0c442").expect("hash");
    assert!(
        by_hash.is_empty(),
        "hash tidak boleh terindeks: {by_hash:?}"
    );
    db.close().expect("tutup");
}

/// Query sintaks kotor → hasil kosong, BUKAN error (input bebas aman).
#[test]
fn query_kotor_tidak_error() {
    let (_dir, mut db) = temp_db();
    for q in [
        "\"\"",
        "a OR",
        "NEAR(",
        "; DROP TABLE logical_files--",
        "***",
    ] {
        let hits = db.search_fts(q).expect("query kotor harus aman");
        assert!(hits.is_empty(), "{q:?} → {hits:?}");
    }
    // Tabel masih utuh.
    let listed = db.list_folder(None).expect("list");
    assert!(listed.is_empty());
    db.close().expect("tutup");
}

/// Isolasi FTS lintas akun.
#[test]
fn fts_terisolasi_per_akun() {
    let root = tempfile::tempdir().expect("tempdir");
    let mut a = Db::open_account(root.path(), "akun-a", &KEY).expect("a");
    a.insert_file(&new_file("dokumen-akun-a", None))
        .expect("insert");
    a.close().expect("tutup a");

    let mut b = Db::open_account(root.path(), "akun-b", &[0xB8; 32]).expect("b");
    let hits = b.search_fts("akun").expect("fts b");
    assert!(hits.is_empty(), "FTS B tidak boleh melihat A: {hits:?}");
    b.close().expect("tutup b");
}
