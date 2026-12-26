//! Matriks uji migrasi (§11.3): versi unik, idempoten, deteksi checksum,
//! aman terhadap crash/gagal di tengah, dan "dari versi schema sebelumnya".

use drive_db::Db;
use drive_db::error::DbError;
use drive_db::migrate;
use drive_db::schema::migrations;

const KEY: [u8; 32] = [0x33; 32];
/// Hex kunci mentah untuk koneksi rusqlite mentah (tes framework migrasi).
const HEX_KEY: &str = "3333333333333333333333333333333333333333333333333333333333333333";

/// Buka koneksi mentah dengan kunci SQLCipher (jalur tes — tanpa `Db`).
fn open_raw(path: &std::path::Path) -> rusqlite::Connection {
    let conn = rusqlite::Connection::open(path).expect("conn");
    conn.execute_batch(&format!("PRAGMA key = \"x'{HEX_KEY}'\";"))
        .expect("key");
    conn
}

fn temp_path() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("index.db");
    (dir, path)
}

/// Database baru langsung di versi tertinggi build (v1 + v2 + v3).
#[test]
fn migrasi_fresh_sampai_versi_tertinggi() {
    let (dir, path) = temp_path();
    let db = Db::open(&path, &KEY).expect("buka");
    db.close().expect("tutup");
    // Verifikasi struktur hasil migrasi ada (postcondition v2).
    let mut db = Db::open(&path, &KEY).expect("buka ulang");
    let rows = db.search_fts("kata").expect("fts siap");
    assert!(rows.is_empty());
    db.close().expect("tutup");
    drop(dir);
    assert_eq!(migrations().len(), 5);
    assert_eq!(drive_db::SCHEMA_VERSION, 5);
}

/// Migrasi kedua kalinya = tidak ada yang diterapkan (idempoten §11.3).
#[test]
fn migrasi_idempoten() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("index.db");
    let mut conn = open_raw(&path);
    let first = migrate::apply_latest(&mut conn).expect("apply 1");
    assert_eq!(first, vec![1, 2, 3, 4, 5]);
    let second = migrate::apply_latest(&mut conn).expect("apply 2");
    assert!(second.is_empty(), "idempoten: {second:?}");
    assert_eq!(
        migrate::recorded_versions(&conn).expect("versi"),
        vec![1, 2, 3, 4, 5]
    );
}

/// Checksum baris tercatat yang diedit → `MigrationChecksum` (§11.3:
/// "jangan edit migration yang telah dirilis").
#[test]
fn drift_checksum_terdeteksi() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("index.db");
    let mut conn = open_raw(&path);
    migrate::apply_latest(&mut conn).expect("apply");
    conn.execute(
        "UPDATE schema_migrations SET checksum = 'deadbeef' WHERE version = 1",
        [],
    )
    .expect("edit checksum");
    let err = migrate::apply_latest(&mut conn).expect_err("drift wajib gagal");
    assert!(
        matches!(err, DbError::MigrationChecksum { version: 1 }),
        "{err:?}"
    );
}

/// Migrasi dari versi sebelumnya: berhenti di v1, lalu naik ke v2 tanpa
/// mengulang v1 (precondition: baris versi sudah ada = dilewati).
#[test]
fn migrasi_dari_versi_sebelumnya() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("index.db");
    let mut conn = open_raw(&path);
    let step1 = migrate::apply(&mut conn, 1).expect("v1");
    assert_eq!(step1, vec![1]);
    assert_eq!(migrate::recorded_version(&conn).expect("v"), 1);
    // FTS belum ada di v1.
    let fts: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE name = 'files_fts'",
            [],
            |r| r.get(0),
        )
        .expect("cek");
    assert_eq!(fts, 0);
    let step2 = migrate::apply(&mut conn, 2).expect("v2");
    assert_eq!(step2, vec![2]);
    assert_eq!(
        migrate::recorded_versions(&conn).expect("versi"),
        vec![1, 2]
    );
}

/// Gagal di tengah (precondition terlanggar) → TIDAK ada baris tercatat dan
/// skrip parsial ter-rollback (aman crash §11.3).
#[test]
fn gagal_di_tengah_tidak_meninggalkan_jejak() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("index.db");
    let mut conn = open_raw(&path);
    // Precondition rusak: tabel target sudah ada dengan bentuk asing.
    conn.execute("CREATE TABLE logical_files (id TEXT)", [])
        .expect("pra-buat");
    let err = migrate::apply(&mut conn, 1).expect_err("v1 wajib gagal");
    assert!(
        matches!(err, DbError::MigrationFailed { version: 1, .. }),
        "{err:?}"
    );
    let recorded = migrate::recorded_versions(&conn).expect("versi");
    assert!(recorded.is_empty(), "tak boleh ada jejak: {recorded:?}");
    // Tabel asing tetap ada (rollback penuh, tidak ada DELETE pengguna).
    let n: i64 = conn
        .query_row("SELECT COUNT(*) FROM logical_files", [], |r| r.get(0))
        .expect("tabel");
    assert_eq!(n, 0);
}
