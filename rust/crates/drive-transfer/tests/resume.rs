//! Matriks uji §19 `drive-transfer` / `drive-sync`: **512 KiB bitmask resume**,
//! auto-channel rollover, pipeline zero-scratch, state machine tanpa lompat
//! verifikasi, dan reset progress saat session berganti.

use drive_db::Db;
use drive_transfer::{
    AccountProfile, RolloverStage, TransferState, UploadEvidence, VerifyOutcome, evaluate_rollover,
    is_part_done, plan_slices, record_part_success, reset_progress, verify_upload,
};

const KEY: [u8; 32] = [0x77; 32];

fn temp_db() -> (tempfile::TempDir, Db) {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("index.db");
    let db = Db::open(&path, &KEY).expect("buka");
    (dir, db)
}

/// Resume: part sukses dicatat HANYA setelah berhasil; part lama dilewati;
/// reset saat `file_id` berubah menghapus seluruh jejak (§13.2).
#[test]
fn bitmask_resume_512k_dan_reset_session() {
    let (_dir, mut db) = temp_db();
    db.insert_transfer_job("job-a", "upload", "running")
        .expect("job");
    let profile = AccountProfile::user(false);
    let plan = plan_slices(4 * 512 * 1024, &profile).expect("plan");
    assert_eq!(plan.len(), 4, "4 part × 512 KiB");

    // Simulasi: part 0 & 1 sukses → tercatat.
    record_part_success(&mut db, "job-a", 0).expect("p0");
    record_part_success(&mut db, "job-a", 1).expect("p1");
    assert!(is_part_done(&mut db, "job-a", 0));
    assert!(is_part_done(&mut db, "job-a", 1));
    assert!(!is_part_done(&mut db, "job-a", 2), "part 2 belum");
    assert!(!is_part_done(&mut db, "job-a", 3));

    // file_id/session BERUBAH → reset penuh (part lama tak boleh dipakai).
    reset_progress(&mut db, "job-a", 4).expect("reset");
    for i in 0..4 {
        assert!(!is_part_done(&mut db, "job-a", i), "setelah reset part {i}");
    }

    // Upload ulang sukses kembali tercatat.
    record_part_success(&mut db, "job-a", 0).expect("p0 lagi");
    assert!(is_part_done(&mut db, "job-a", 0));
}

/// Auto-rollover: threshold tercapai → `-02`, dst (deep §13).
#[test]
fn auto_rollover_channel() {
    assert!(matches!(
        evaluate_rollover("telrus", 1, 3999, 4000),
        drive_transfer::RolloverDecision::Stay
    ));
    match evaluate_rollover("telrus", 1, 4000, 4000) {
        drive_transfer::RolloverDecision::RollTo { next_name, .. } => {
            assert_eq!(next_name, "telrus-02");
        }
        other => panic!("{other:?}"),
    }
    match evaluate_rollover("telrus", 2, 4001, 4000) {
        drive_transfer::RolloverDecision::RollTo { next_name, .. } => {
            assert_eq!(next_name, "telrus-03");
        }
        other => panic!("{other:?}"),
    }
    // Recovery dua sisi tidak pernah menghapus channel lama.
    let rec =
        drive_transfer::rollover::recovery(RolloverStage::ChannelCreatedDbPending, true, false);
    assert!(matches!(
        rec,
        drive_transfer::rollover::RecoveryAction::FinishLocalDb { .. }
    ));
}

/// Jalur penuh: plan → upload (simulasi) → verify OK → commit; verifikasi
/// gagal TIDAK pernah Completed (§13.1 + §13.6).
#[test]
fn alur_lengkap_verifikasi_wajib() {
    let (_dir, mut db) = temp_db();
    db.insert_transfer_job("job-b", "upload", "running")
        .expect("job");
    let profile = AccountProfile::user(false);
    let size = 2 * 512 * 1024;
    let planned = plan_slices(size, &profile).expect("plan");
    for s in &planned {
        record_part_success(&mut db, "job-b", i64::from(s.part_index)).expect("rec");
    }
    let sha = {
        use sha2::{Digest, Sha256};
        let mut h = Sha256::new();
        h.update(vec![0xABu8; size as usize]);
        h.finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    };
    let evidence = UploadEvidence {
        expected_size: size,
        actual_size: size,
        uploaded_parts: planned.len(),
        planned,
        actual_sha256: sha.clone(),
        expected_sha256: sha,
        metadata_complete: true,
    };
    assert_eq!(verify_upload(&evidence), VerifyOutcome::Ok);

    // Metadata hilang → repair-required, bukan Completed.
    let mut bad = evidence.clone();
    bad.metadata_complete = false;
    assert!(matches!(
        verify_upload(&bad),
        VerifyOutcome::RepairRequired(_)
    ));
    let mut bad = evidence;
    bad.actual_size += 1;
    assert!(matches!(verify_upload(&bad), VerifyOutcome::Failed(_)));

    // Mesin: hanya jalur verifikasi→commit→completed.
    let mut m = drive_transfer::TransferMachine::new();
    m.transition(TransferState::Preparing).expect("1");
    m.transition(TransferState::ReadingSource).expect("2");
    m.transition(TransferState::Uploading).expect("3");
    assert!(
        m.transition(TransferState::Completed).is_err(),
        "tanpa verifikasi"
    );
    m.transition(TransferState::Verifying).expect("4");
    m.transition(TransferState::CommittingMetadata).expect("5");
    m.transition(TransferState::Completed).expect("6");
}

/// Pipeline zero-scratch: 5 MiB → slice 512 KiB konsisten + hash cocok.
#[test]
fn zero_scratch_pipeline() {
    let plain = vec![0x5Au8; 5 * 1024 * 1024 + 7];
    let key = drive_crypto::tde1::Tde1Key::from_bytes([4; 32]);
    let slices = drive_transfer::encrypt_stream_to_slices(
        std::io::Cursor::new(&plain),
        key.clone(),
        [5; 8],
        512 * 1024,
    )
    .expect("encrypt");
    let joined: Vec<u8> = slices.iter().flatten().copied().collect();
    let mut reader =
        drive_crypto::tde1::Tde1Reader::open(std::io::Cursor::new(joined), key).expect("reader");
    let mut back = Vec::new();
    std::io::Read::read_to_end(&mut reader, &mut back).expect("decode");
    assert_eq!(back, plain);

    let (sha, b3, n) =
        drive_transfer::hash_streaming(&mut std::io::Cursor::new(&plain)).expect("hash");
    assert_eq!(n as usize, plain.len());
    assert_eq!(sha.len(), 64);
    assert_eq!(b3.len(), 64);
}
