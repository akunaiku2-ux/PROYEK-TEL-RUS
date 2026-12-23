//! Mesin state transfer (§13.1): 13 state, **tanpa lompat verifikasi/commit** —
//! `Completed` hanya bisa dicapai lewat `Verifying → CommittingMetadata`.

use crate::error::TransferError;

/// State transfer (13 varian — dikunci tes §13.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TransferState {
    /// Antre.
    Queued,
    /// Menyiapkan sumber/planning.
    Preparing,
    /// Membaca sumber.
    ReadingSource,
    /// Mengenkripsi (opsional E2EE).
    Encrypting,
    /// Mengunggah part.
    Uploading,
    /// Memverifikasi hasil.
    Verifying,
    /// Menulis metadata final.
    CommittingMetadata,
    /// Selesai — hanya setelah verifikasi + commit.
    Completed,
    /// Dijeda (resume).
    Paused,
    /// Sedang dibatalkan.
    Cancelling,
    /// Dibatalkan.
    Cancelled,
    /// Mengulang (backoff).
    Retrying,
    /// Gagal (termasuk repair-required).
    Failed,
}

impl TransferState {
    /// Nama stabil persistensi/UI.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Preparing => "preparing",
            Self::ReadingSource => "reading_source",
            Self::Encrypting => "encrypting",
            Self::Uploading => "uploading",
            Self::Verifying => "verifying",
            Self::CommittingMetadata => "committing_metadata",
            Self::Completed => "completed",
            Self::Paused => "paused",
            Self::Cancelling => "cancelling",
            Self::Cancelled => "cancelled",
            Self::Retrying => "retrying",
            Self::Failed => "failed",
        }
    }

    /// Dapat menerima pekerjaan (resume/lanjut).
    #[must_use]
    pub const fn is_active(self) -> bool {
        matches!(
            self,
            Self::Preparing
                | Self::ReadingSource
                | Self::Encrypting
                | Self::Uploading
                | Self::Verifying
                | Self::CommittingMetadata
        )
    }

    /// Terminal — tak ada keluar.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Cancelled)
    }

    /// Aturan transisi §13.1 — tabel EKSPLISIT (bukan longgar).
    #[must_use]
    pub fn can_transition_to(self, to: Self) -> bool {
        use TransferState as S;
        if self == to {
            return true; // idempoten
        }
        if self.is_terminal() {
            return false;
        }
        match self {
            S::Queued => matches!(to, S::Preparing | S::Cancelling),
            S::Preparing => matches!(
                to,
                S::ReadingSource | S::Paused | S::Cancelling | S::Retrying | S::Failed
            ),
            // Encrypting opsional: ReadingSource boleh langsung Uploading.
            S::ReadingSource => matches!(
                to,
                S::Encrypting
                    | S::Uploading
                    | S::Paused
                    | S::Cancelling
                    | S::Retrying
                    | S::Failed
            ),
            S::Encrypting => matches!(
                to,
                S::Uploading | S::Paused | S::Cancelling | S::Retrying | S::Failed
            ),
            // Verifikasi WAJIB setelah upload — tidak ada jalan pintas.
            S::Uploading => matches!(to, S::Verifying | S::Retrying | S::Paused | S::Cancelling | S::Failed),
            // Repair-required = Failed (bukan Completed §13.6).
            S::Verifying => matches!(to, S::CommittingMetadata | S::Retrying | S::Failed),
            S::CommittingMetadata => matches!(to, S::Completed | S::Retrying | S::Failed),
            S::Paused => matches!(to, S::Preparing | S::Cancelling),
            S::Cancelling => matches!(to, S::Cancelled | S::Failed),
            S::Retrying => matches!(to, S::Preparing | S::Uploading | S::Failed | S::Cancelling),
            S::Failed => matches!(to, S::Retrying | S::Queued | S::Cancelling),
            S::Completed | S::Cancelled => false,
        }
    }
}

/// Mesin state kecil yang memvalidasi setiap transisi (idempoten).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransferMachine {
    /// State sekarang.
    pub state: TransferState,
}

impl TransferMachine {
    /// Mulai dari `Queued`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: TransferState::Queued,
        }
    }

    /// Terapkan transisi — tolak yang melanggar aturan §13.1.
    pub fn transition(&mut self, to: TransferState) -> Result<(), TransferError> {
        if !self.state.can_transition_to(to) {
            return Err(TransferError::InvalidTransition {
                from: self.state.as_str().to_string(),
                to: to.as_str().to_string(),
            });
        }
        self.state = to;
        Ok(())
    }

    /// Apakah jalur ke `Completed` wajib melewati verifikasi+commit? (tes)
    #[must_use]
    pub fn requires_verify_then_commit() -> bool {
        // Dilukis eksplisit oleh tabel: Uploading hanya ke Verifying;
        // Completed hanya dari CommittingMetadata.
        TransferState::Uploading.can_transition_to(TransferState::Completed) == false
            && TransferState::Uploading.can_transition_to(TransferState::Verifying)
            && TransferState::Verifying.can_transition_to(TransferState::CommittingMetadata)
            && TransferState::CommittingMetadata.can_transition_to(TransferState::Completed)
    }
}

impl Default for TransferMachine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 13 state.
    #[test]
    fn jumlah_state_13() {
        let all = [
            TransferState::Queued,
            TransferState::Preparing,
            TransferState::ReadingSource,
            TransferState::Encrypting,
            TransferState::Uploading,
            TransferState::Verifying,
            TransferState::CommittingMetadata,
            TransferState::Completed,
            TransferState::Paused,
            TransferState::Cancelling,
            TransferState::Cancelled,
            TransferState::Retrying,
            TransferState::Failed,
        ];
        let set: std::collections::HashSet<_> = all.iter().copied().collect();
        assert_eq!(set.len(), 13);
    }

    /// Jalur wajib: upload → verifikasi → commit → completed; tanpa jalan pintas.
    #[test]
    fn completed_hanya_lewat_verifikasi_dan_commit() {
        assert!(TransferMachine::requires_verify_then_commit());
        let mut m = TransferMachine::new();
        for s in [
            TransferState::Preparing,
            TransferState::ReadingSource,
            TransferState::Uploading,
        ] {
            m.transition(s).expect("jalur normal");
        }
        // Lompat ke Completed DITOLAK.
        let err = m
            .transition(TransferState::Completed)
            .expect_err("tanpa verifikasi");
        assert!(matches!(err, TransferError::InvalidTransition { .. }));
        m.transition(TransferState::Verifying).expect("verifikasi");
        m.transition(TransferState::CommittingMetadata).expect("commit");
        m.transition(TransferState::Completed).expect("selesai");
        // Terminal terkunci.
        assert!(m.transition(TransferState::Uploading).is_err());
    }

    /// Idempoten + encrypting opsional (bypass ke Uploading).
    #[test]
    fn idempoten_dan_encrypt_opsional() {
        let mut m = TransferMachine::new();
        m.transition(TransferState::Preparing).expect("a");
        m.transition(TransferState::Preparing).expect("idempoten");
        m.transition(TransferState::ReadingSource).expect("b");
        // Tanpa E2EE: langsung Uploading.
        m.transition(TransferState::Uploading).expect("c");
        m.transition(TransferState::Paused).expect("pause");
        // Resume: Paused → Preparing.
        m.transition(TransferState::Preparing).expect("resume");
    }
}
