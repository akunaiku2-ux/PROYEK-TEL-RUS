//! Benchmark baseline M5 — latensi DB (insert + query) pada SQLCipher debug.

use std::time::Instant;

fn open(t: &tempfile::TempDir) -> drive_db::Db {
    drive_db::Db::open_account(t.path(), "bench", &[7u8; 32]).expect("open")
}

#[test]
fn bench_baseline_db() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut db = open(&tmp);

    // Insert100 file (ukuran kecil) — latensi rata-rata.
    let t = Instant::now();
    for i in 0..100 {
        db.insert_file(&drive_db::NewFile {
            name: &format!("f{i}.bin"),
            folder_id: None,
            size_bytes: 1024,
            original_mime: None,
            is_encrypted: false,
            enc_salt_hex: None,
            blake3_hash: None,
            sha256_hash: None,
            source_origin: Some("bench"),
            manifest_msg_id: None,
            mtime_ms: 1_700_000_000_000,
        })
        .expect("insert");
    }
    let ins = t.elapsed().div_f64(100.0);
    println!("BENCH|db_insert|100x|{:?}/op|-", ins);

    // Query daftar + FTS.
    let t = Instant::now();
    let rows = db.list_folder(None).expect("list");
    let list = t.elapsed();
    println!(
        "BENCH|db_list_folder|{} rows|{:?} total|-",
        rows.len(),
        list
    );

    let t = Instant::now();
    let hits = db.search_fts("f1").expect("fts");
    let fts = t.elapsed();
    println!("BENCH|db_fts_search|{} hits|{:?}|-", hits.len(), fts);
}
