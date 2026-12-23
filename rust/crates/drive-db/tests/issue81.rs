//! Regresi Issue #81 / audit T2 (§19): file logis 3-part dipindah antar
//! folder → folder lama dihapus (tombstone) → folder TETAP terhapus, file
//! berada di folder baru, dan SELURUH part ikut utuh.

use drive_db::{Db, DbError, NewFile, NewPart};

const KEY: [u8; 32] = [0x81; 32];
const GROUP: &str = "grp-utama";

fn part<'a>(file_id: &'a str, index: i64) -> NewPart<'a> {
    NewPart {
        logical_file_id: file_id,
        part_index: index,
        channel_id: None,
        tg_message_id: Some(1000 + index),
        tg_document_id: Some(2000 + index),
        tg_access_hash: Some(3000 + index),
        part_size_bytes: 512 * 1024,
        plain_offset: index * 512 * 1024,
        plain_size_bytes: 512 * 1024,
        stored_name: None,
        // FK aktif: worker asli wajib ada di bot_workers — pakai NULL agar
        // tes fokus pada invariant file/part (bukan manajemen worker).
        uploaded_by_worker_id: None,
    }
}

/// (dir, db, folder_a, folder_b, file_id) — file 3-part di dalam folder A.
fn setup() -> (tempfile::TempDir, Db, String, String, String) {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("index.db");
    let mut db = Db::open(&path, &KEY).expect("buka");
    let folder_a = db
        .upsert_folder(GROUP, None, "Arsip-Lama")
        .expect("folder a");
    let folder_b = db
        .upsert_folder(GROUP, None, "Proyek-Baru")
        .expect("folder b");
    let file_id = db
        .insert_file(&NewFile {
            name: "laporan-besar.pdf",
            folder_id: Some(&folder_a),
            size_bytes: 3 * 512 * 1024,
            original_mime: Some("application/pdf"),
            is_encrypted: false,
            enc_salt_hex: None,
            blake3_hash: None,
            sha256_hash: Some("abc"),
            source_origin: None,
            manifest_msg_id: Some(11),
            mtime_ms: 1,
        })
        .expect("file");
    for i in 0..3 {
        db.add_part(part(&file_id, i)).expect("part");
    }
    (dir, db, folder_a, folder_b, file_id)
}

/// Skenario penuh #81.
#[test]
fn move_lalu_hapus_folder_lama() {
    let (_dir, mut db, folder_a, folder_b, file_id) = setup();

    // Invariant awal: 3 part, part_count sinkron.
    assert_eq!(db.count_parts(&file_id).expect("parts"), 3);

    // 1. Pindahkan file ke folder baru — part tidak disentuh.
    db.move_file(&file_id, Some(&folder_b)).expect("move");
    assert_eq!(db.count_parts(&file_id).expect("parts setelah move"), 3);

    // 2. Hapus folder LAMA (berisi nol file setelah move).
    db.delete_folder(&folder_a, Some("device-1"))
        .expect("hapus folder");

    // 3. Folder lama TETAP terhapus + tombstone tercatat (anti-resurrect).
    let tombstones = db.list_folder_tombstones().expect("tombstone");
    assert_eq!(tombstones.len(), 1);
    assert_eq!(tombstones[0].name, "Arsip-Lama");
    assert!(
        db.has_folder_tombstone(GROUP, None, "Arsip-Lama")
            .expect("cek tombstone"),
        "tombstone wajib ada"
    );

    // 4. File + SELURUH part mengikuti file ke folder baru.
    let in_b = db.list_folder(Some(&folder_b)).expect("list b");
    assert_eq!(in_b.len(), 1);
    assert_eq!(in_b[0].id, file_id);
    assert_eq!(in_b[0].part_count, 3);
    assert_eq!(db.count_parts(&file_id).expect("parts final"), 3);
    let in_a = db.list_folder(Some(&folder_a)).expect("list a");
    assert!(in_a.is_empty());

    // 5. File tidak jatuh ke root.
    let root = db.list_folder(None).expect("root");
    assert!(root.is_empty());

    db.close().expect("tutup");
}

/// Hapus permanen file → part CASCADE ikut hilang (FK §11.6).
#[test]
fn hapus_file_cascade_part() {
    let (_dir, mut db, _a, _b, file_id) = setup();
    assert_eq!(db.count_parts(&file_id).expect("awal"), 3);
    db.delete_file_permanently(&file_id).expect("hapus");
    assert_eq!(db.count_parts(&file_id).expect("akhir"), 0);
    let files = db.list_folder(None).expect("list");
    assert!(files.is_empty());
    db.close().expect("tutup");
}

/// Restore folder dari tombstone bila nama bebas; bila nama sudah dipakai
/// folder lain → `TombstoneConflict` (konflik dilaporkan, §14.3).
#[test]
fn restore_folder_vs_konflik() {
    let (_dir, mut db, folder_a, _b, file_id) = setup();
    db.move_file(&file_id, None).expect("ke root");
    db.delete_folder(&folder_a, None).expect("hapus");
    let ts = db.list_folder_tombstones().expect("ts").remove(0);

    // Nama masih bebas → restore sukses (tombstone habis).
    db.restore_folder(&ts.id).expect("restore");
    assert!(db.list_folder_tombstones().expect("ts habis").is_empty());
    // Folder hasil restore sudah memakai nama → insert duplikat ditolak.
    let dup = db.upsert_folder(GROUP, None, "Arsip-Lama");
    assert!(dup.is_err(), "folder hasil restore harus sudah ada");
    // File tetap utuh di root.
    let root = db.list_folder(None).expect("root");
    assert_eq!(root.len(), 1);
    assert_eq!(root[0].id, file_id);

    // Hapus lagi → tombstone baru; buat nama sama via folder lain → restore
    // kedua kalinya konflik.
    let restored_id = match db.upsert_folder(GROUP, None, "Arsip-Lama-B") {
        Ok(id) => id,
        Err(e) => panic!("{e:?}"),
    };
    db.delete_folder(&restored_id, None).expect("hapus kedua");
    let ts2 = db.list_folder_tombstones().expect("ts2").remove(0);
    db.upsert_folder(GROUP, None, "Arsip-Lama")
        .expect("penuhi nama");
    let err = db.restore_folder(&ts2.id).expect_err("wajib konflik");
    assert!(matches!(err, DbError::TombstoneConflict(_)), "{err:?}");
    db.close().expect("tutup");
}
