//! Pipeline unduh → verifikasi → (enkripsi) → siap unggah (§16.7): state
//! dapat dipulihkan; unggah gagal TIDAK mengunduh ulang bila data lokal
//! valid; enkripsi gagal TIDAK pernah mengunggah plaintext (E2EE).

use crate::error::DownloadError;

/// Tahap pipeline (dapat dipulihkan §16.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PipelineStage {
    /// Antre.
    Queued,
    /// Mengunduh (segmen paralel).
    Downloading,
    /// Memverifikasi checksum.
    Verifying,
    /// Mengenkripsi (opsional E2EE).
    Encrypting,
    /// Mengunggah ke Telegram (via drive-transfer).
    Uploading,
    /// Terindeks & tersinkron.
    Indexed,
    /// Gagal (penyebab tercatat).
    Failed,
    /// Dibatalkan.
    Cancelled,
}

impl PipelineStage {
    /// Nama stabil.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Downloading => "downloading",
            Self::Verifying => "verifying",
            Self::Encrypting => "encrypting",
            Self::Uploading => "uploading",
            Self::Indexed => "indexed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    /// Transisi legal §16.7 (tanpa lompat tahap).
    #[must_use]
    pub fn can_transition_to(self, to: Self) -> bool {
        use PipelineStage as S;
        if self == to {
            return true;
        }
        if matches!(self, S::Indexed | S::Cancelled) {
            return false;
        }
        match self {
            S::Queued => matches!(to, S::Downloading | S::Cancelled | S::Failed),
            S::Downloading => matches!(to, S::Verifying | S::Failed | S::Cancelled | S::Queued),
            S::Verifying => matches!(to, S::Encrypting | S::Uploading | S::Failed),
            S::Encrypting => matches!(to, S::Uploading | S::Failed),
            S::Uploading => matches!(to, S::Indexed | S::Failed | S::Queued),
            S::Failed => matches!(to, S::Queued),
            S::Indexed | S::Cancelled => false,
        }
    }
}

/// Status pipeline per unduhan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PipelineState {
    /// Tahap sekarang.
    pub stage: PipelineStage,
    /// Lokasi data hasil unduh (bila sudah ada — resume).
    pub local_path: Option<String>,
    /// Checksum SHA-256 yang diharapkan.
    pub expected_sha256: Option<String>,
    /// E2EE aktif — enkripsi WAJIB sebelum unggah.
    pub e2ee: bool,
    /// Alasan kegagalan.
    pub error: Option<String>,
}

impl PipelineState {
    /// Pipeline baru.
    #[must_use]
    pub fn new(e2ee: bool) -> Self {
        Self {
            stage: PipelineStage::Queued,
            local_path: None,
            expected_sha256: None,
            e2ee,
            error: None,
        }
    }

    /// Pindah tahap — aturan ketat §16.7.
    pub fn transition(&mut self, to: PipelineStage) -> Result<(), DownloadError> {
        // E2EE aktif: WAJIB lewat Encrypting sebelum Uploading (§16.7).
        if to == PipelineStage::Uploading
            && self.e2ee
            && self.stage != PipelineStage::Encrypting
        {
            return Err(DownloadError::EncryptionFailed);
        }
        if !self.stage.can_transition_to(to) {
            return Err(DownloadError::InvalidSegments(format!(
                "transisi pipeline {} -> {}",
                self.stage.as_str(),
                to.as_str()
            )));
        }
        self.stage = to;
        Ok(())
    }

    /// Data lokal masih valid untuk dilewati (resume upload tanpa unduh ulang).
    #[must_use]
    pub fn can_skip_download(&self, local_verified: bool) -> bool {
        local_verified && self.local_path.is_some()
    }

    /// Guard E2EE: bila e2ee aktif, unggah HANYA setelah Encrypting sukses.
    #[must_use]
    pub fn may_upload(&self) -> bool {
        match self.stage {
            PipelineStage::Uploading => true,
            PipelineStage::Encrypting => !self.e2ee, // tanpa E2EE boleh langsung
            _ => false,
        }
    }

    /// Enkripsi gagal → jangan pernah unggah plaintext (§16.7).
    pub fn encryption_failed(&mut self) -> Result<(), DownloadError> {
        if self.e2ee {
            self.stage = PipelineStage::Failed;
            self.error = Some("enkripsi E2EE gagal — plaintext tidak diunggah".into());
            return Err(DownloadError::EncryptionFailed);
        }
        Ok(())
    }
}

impl PipelineState {
    /// Helper tes: apakah tahap sekarang terminal.
    #[must_use]
    pub fn can_transition_to_any(&self) -> bool {
        !matches!(
            self.stage,
            PipelineStage::Indexed | PipelineStage::Cancelled
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Jalur normal tanpa E2EE.
    #[test]
    fn jalur_normal_tanpa_e2ee() {
        let mut p = PipelineState::new(false);
        p.transition(PipelineStage::Downloading).expect("1");
        p.transition(PipelineStage::Verifying).expect("2");
        // Tanpa E2EE: boleh ke Uploading langsung.
        p.transition(PipelineStage::Uploading).expect("3");
        assert!(p.may_upload());
        p.transition(PipelineStage::Indexed).expect("4");
        assert!(!p.can_transition_to_any());
    }

    /// Jalur E2EE wajib lewat Encrypting; gagal enkripsi → Failed + error.
    #[test]
    fn e2ee_wajib_enkripsi() {
        let mut p = PipelineState::new(true);
        p.transition(PipelineStage::Downloading).expect("1");
        p.transition(PipelineStage::Verifying).expect("2");
        // Lompat ke Uploading DITOLAK (E2EE).
        assert!(p.transition(PipelineStage::Uploading).is_err());
        p.transition(PipelineStage::Encrypting).expect("3");
        let err = p.encryption_failed().expect_err("wajib gagal");
        assert_eq!(err, DownloadError::EncryptionFailed);
        assert_eq!(p.stage, PipelineStage::Failed);
        assert!(!p.may_upload(), "plaintext tak boleh unggah");
    }

    /// Data lokal terverifikasi → skip unduh (upload gagal → retry tanpa
    /// unduh ulang §16.7).
    #[test]
    fn skip_unduh_bila_lokal_valid() {
        let mut p = PipelineState::new(false);
        p.local_path = Some("/tmp/x.part".into());
        assert!(p.can_skip_download(true));
        assert!(!p.can_skip_download(false), "harus terverifikasi");
        p.transition(PipelineStage::Downloading).expect("d");
        p.transition(PipelineStage::Verifying).expect("v");
        p.transition(PipelineStage::Uploading).expect("u");
        // Upload gagal → Queued; data lokal tetap → boleh skip unduh.
        p.transition(PipelineStage::Queued).expect("q");
        assert!(p.can_skip_download(true));
    }

    /// Terminal terkunci.
    #[test]
    fn terminal_terkunci() {
        let mut p = PipelineState::new(false);
        p.transition(PipelineStage::Downloading).expect("d");
        p.transition(PipelineStage::Verifying).expect("v");
        p.transition(PipelineStage::Uploading).expect("u");
        p.transition(PipelineStage::Indexed).expect("i");
        assert!(p.transition(PipelineStage::Queued).is_err());
        assert!(p.transition(PipelineStage::Downloading).is_err());
    }
}
