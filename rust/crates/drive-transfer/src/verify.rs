//! Verifikasi akhir (§13.6): ukuran, jumlah part, indeks, hash, metadata —
//! kegagalan = GAGAL atau repair-required, **TIDAK PERNAH Completed**.

use crate::error::TransferError;
use crate::planner::SlicePlan;

/// Hasil verifikasi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerifyOutcome {
    /// Semua cocok — boleh lanjut `CommittingMetadata`.
    Ok,
    /// Data tampak utuh tapi ada inkonsistensi metadata → perbaikan manual.
    RepairRequired(String),
    /// Ketidakcocokan nyata → transfer gagal.
    Failed(String),
}

/// Fakta hasil unggahan yang diverifikasi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadEvidence {
    /// Ukuran plain asli (rencana).
    pub expected_size: u64,
    /// Ukuran plain hasil baca ulang (verifikasi silang).
    pub actual_size: u64,
    /// Rencana slice.
    pub planned: Vec<SlicePlan>,
    /// Jumlah part yang dilaporkan server (msg_id terisi semua).
    pub uploaded_parts: usize,
    /// Hash plain dihitung ulang dari sumber.
    pub actual_sha256: String,
    /// Hash plain yang diharapkan (dari sumber awal).
    pub expected_sha256: String,
    /// Metadata Telegram per part terisi (document_id/access_hash).
    pub metadata_complete: bool,
}

/// Verifikasi penuh §13.6.
#[must_use]
pub fn verify_upload(e: &UploadEvidence) -> VerifyOutcome {
    // 1. Ukuran.
    if e.expected_size != e.actual_size {
        return VerifyOutcome::Failed(format!(
            "ukuran: rencana {} != baca-ulang {}",
            e.expected_size, e.actual_size
        ));
    }
    // 2. Jumlah part.
    if e.planned.len() != e.uploaded_parts {
        return VerifyOutcome::Failed(format!(
            "jumlah part: rencana {} != terkirim {}",
            e.planned.len(),
            e.uploaded_parts
        ));
    }
    // 3. Indeks berurutan tanpa lubang + offset menutup file.
    let mut expect_offset = 0u64;
    for (i, s) in e.planned.iter().enumerate() {
        if s.part_index as usize != i {
            return VerifyOutcome::Failed(format!(
                "indeks part tak berurutan: posisi {i} != {}",
                s.part_index
            ));
        }
        if s.file_offset != expect_offset {
            return VerifyOutcome::Failed(format!(
                "offset part {i}: {} != {expect_offset}",
                s.file_offset
            ));
        }
        expect_offset += s.len;
    }
    if expect_offset != e.expected_size {
        return VerifyOutcome::Failed(format!(
            "cakupan part {expect_offset} != ukuran {}",
            e.expected_size
        ));
    }
    // 4. Hash.
    if e.actual_sha256 != e.expected_sha256 {
        return VerifyOutcome::Failed(format!(
            "sha256: {} != {}",
            e.actual_sha256, e.expected_sha256
        ));
    }
    // 5. Metadata Telegram — hilang = repair-required (bukan Completed,
    //    bukan gagal total: part sudah di server).
    if !e.metadata_complete {
        return VerifyOutcome::RepairRequired("metadata Telegram part tidak lengkap".into());
    }
    VerifyOutcome::Ok
}

/// Peta outcome ke state mesin: Ok → CommittingMetadata; lain → Failed.
pub fn apply_outcome(
    outcome: &VerifyOutcome,
    machine: &mut crate::state::TransferMachine,
) -> Result<(), TransferError> {
    match outcome {
        VerifyOutcome::Ok => machine.transition(crate::state::TransferState::CommittingMetadata),
        VerifyOutcome::RepairRequired(reason) | VerifyOutcome::Failed(reason) => {
            machine.transition(crate::state::TransferState::Failed)?;
            Err(match outcome {
                VerifyOutcome::RepairRequired(r) => TransferError::RepairRequired(r.clone()),
                _ => TransferError::VerificationFailed(reason.clone()),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planner::AccountProfile;
    use crate::planner::plan_slices;
    use crate::state::{TransferMachine, TransferState};

    fn evidence_ok() -> UploadEvidence {
        let p = AccountProfile::user(false);
        let size = 1024 * 3;
        let planned = plan_slices(size, &p).expect("plan");
        UploadEvidence {
            expected_size: size,
            actual_size: size,
            planned,
            uploaded_parts: 1,
            actual_sha256: "aa".into(),
            expected_sha256: "aa".into(),
            metadata_complete: true,
        }
    }

    /// Semua cocok → Ok → CommittingMetadata.
    #[test]
    fn verifikasi_lolos() {
        let e = evidence_ok();
        assert_eq!(verify_upload(&e), VerifyOutcome::Ok);
        let mut m = TransferMachine::new();
        // Jalur legal §13.1: Queued → Preparing → ReadingSource → Uploading.
        m.transition(TransferState::Preparing).expect("prep");
        m.transition(TransferState::ReadingSource).expect("read");
        m.transition(TransferState::Uploading).expect("up");
        m.transition(TransferState::Verifying).expect("ver");
        apply_outcome(&VerifyOutcome::Ok, &mut m).expect("commit");
        assert_eq!(m.state, TransferState::CommittingMetadata);
    }

    /// Ketidakcocokan apa pun → Failed, TIDAK pernah Completed (§13.6).
    #[test]
    fn verifikasi_gagal_tidak_pernah_completed() {
        let mut e = evidence_ok();
        e.actual_size = 1;
        assert!(matches!(verify_upload(&e), VerifyOutcome::Failed(_)));

        let mut e = evidence_ok();
        e.expected_sha256 = "bb".into();
        assert!(matches!(verify_upload(&e), VerifyOutcome::Failed(_)));

        let mut e = evidence_ok();
        e.uploaded_parts = 0;
        assert!(matches!(verify_upload(&e), VerifyOutcome::Failed(_)));

        let mut e = evidence_ok();
        e.metadata_complete = false;
        assert!(matches!(
            verify_upload(&e),
            VerifyOutcome::RepairRequired(_)
        ));

        // Mesin: gagal → state Failed; lompat Completed tetap tertutup.
        let mut m = TransferMachine::new();
        // Jalur legal §13.1: Queued → Preparing → ReadingSource → Uploading.
        m.transition(TransferState::Preparing).expect("prep");
        m.transition(TransferState::ReadingSource).expect("read");
        m.transition(TransferState::Uploading).expect("up");
        m.transition(TransferState::Verifying).expect("ver");
        let err =
            apply_outcome(&VerifyOutcome::Failed("x".into()), &mut m).expect_err("wajib gagal");
        assert!(matches!(err, TransferError::VerificationFailed(_)));
        assert_eq!(m.state, TransferState::Failed);
        assert!(m.transition(TransferState::Completed).is_err());
    }

    /// Indeks part melompat/lubang → Failed.
    #[test]
    fn indeks_berlubang_ditolak() {
        let mut e = evidence_ok();
        if let Some(s) = e.planned.first_mut() {
            s.part_index = 5;
        }
        assert!(matches!(verify_upload(&e), VerifyOutcome::Failed(_)));
    }
}
