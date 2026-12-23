//! Snapshot indeks (§14.5): versi + checksum + validasi — snapshot rusak →
//! rebuild lewat scan, **state lama tidak dihapus** sebelum pengganti
//! tervalidasi (proses recovery tercatat di `docs/contracts`).

use serde::{Deserialize, Serialize};

use crate::error::SyncError;

/// Versi format snapshot build ini.
pub const SNAPSHOT_FORMAT_VERSION: u32 = 1;

/// Header snapshot `drive.index.snapshot`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotHeader {
    /// Versi format.
    pub version: u32,
    /// Jumlah entri tercatat.
    pub entry_count: u64,
    /// Checksum SHA-256 hex dari payload (di luar header).
    pub checksum_hex: String,
    /// Waktu pembuatan (ms).
    pub created_at_ms: i64,
    /// Perangkat pembuat.
    pub device_id: String,
}

/// Hasil validasi snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SnapshotStatus {
    /// Snapshot sehat — boleh dipakai.
    Valid,
    /// Checksum/version rusak → engine REBUILD via scan, tapi **state lama
    /// dipertahankan** sampai snapshot baru tervalidasi (§14.5).
    Corrupt {
        /// Alasan.
        reason: String,
    },
    /// Versi lebih baru dari build — jangan timpa.
    TooNew {
        /// Versi ditemukan.
        found: u32,
    },
}

/// Hitung checksum payload (SHA-256 hex) — `sha2` eksplisit (HC versi dep).
#[must_use]
pub fn checksum_hex(payload: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(payload);
    let d = h.finalize();
    let mut s = String::with_capacity(64);
    for b in d {
        s.push(char::from_digit(u32::from(b >> 4), 16).unwrap_or('0'));
        s.push(char::from_digit(u32::from(b & 0x0F), 16).unwrap_or('0'));
    }
    s
}

impl SnapshotHeader {
    /// Header dari payload aktual.
    #[must_use]
    pub fn from_payload(
        payload: &[u8],
        entry_count: u64,
        created_at_ms: i64,
        device_id: &str,
    ) -> Self {
        Self {
            version: SNAPSHOT_FORMAT_VERSION,
            entry_count,
            checksum_hex: checksum_hex(payload),
            created_at_ms,
            device_id: device_id.to_string(),
        }
    }

    /// Validasi header + payload terhadap aturan §14.5.
    #[must_use]
    pub fn validate(&self, payload: &[u8]) -> SnapshotStatus {
        if self.version > SNAPSHOT_FORMAT_VERSION {
            return SnapshotStatus::TooNew {
                found: self.version,
            };
        }
        if self.version < SNAPSHOT_FORMAT_VERSION {
            return SnapshotStatus::Corrupt {
                reason: format!("versi lama tak dikenal: {}", self.version),
            };
        }
        let actual = checksum_hex(payload);
        if actual != self.checksum_hex {
            return SnapshotStatus::Corrupt {
                reason: "checksum tidak cocok".into(),
            };
        }
        SnapshotStatus::Valid
    }

    /// Bungkus ke error bila rusak (jalur pemanggil yang ingin `Result`).
    pub fn ensure_valid(&self, payload: &[u8]) -> Result<(), SyncError> {
        match self.validate(payload) {
            SnapshotStatus::Valid => Ok(()),
            SnapshotStatus::Corrupt { .. } => Err(SyncError::SnapshotChecksum {
                version: self.version,
            }),
            SnapshotStatus::TooNew { found } => Err(SyncError::SnapshotVersionTooNew {
                found,
                max: SNAPSHOT_FORMAT_VERSION,
            }),
        }
    }
}

/// Status recovery engine setelah membaca snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecoveryAction {
    /// Snapshot sehat — pakai.
    UseSnapshot,
    /// Snapshot rusak/terlalu baru → bangun ulang lewat scanner/diff;
    /// state lama TETAP disimpan sampai pengganti tervalidasi (§14.5).
    RebuildViaScan {
        /// Alasan rebuild.
        reason: String,
    },
}

/// Keputusan recovery dari hasil validasi.
#[must_use]
pub fn recovery_action(status: SnapshotStatus) -> RecoveryAction {
    match status {
        SnapshotStatus::Valid => RecoveryAction::UseSnapshot,
        SnapshotStatus::Corrupt { reason } => RecoveryAction::RebuildViaScan { reason },
        SnapshotStatus::TooNew { found } => RecoveryAction::RebuildViaScan {
            reason: format!("snapshot versi {found} lebih baru dari build"),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Snapshot sehat → Valid.
    #[test]
    fn snapshot_sehat() {
        let payload = b"isi-indeks-123";
        let h = SnapshotHeader::from_payload(payload, 3, 100, "dev-a");
        assert_eq!(h.validate(payload), SnapshotStatus::Valid);
        assert_eq!(
            recovery_action(h.validate(payload)),
            RecoveryAction::UseSnapshot
        );
    }

    /// Payload berubah → checksum gagal → RebuildViaScan (state lama utuh).
    #[test]
    fn snapshot_rusak_rebuild() {
        let payload = b"isi-indeks-123";
        let h = SnapshotHeader::from_payload(payload, 3, 100, "dev-a");
        let status = h.validate(b"isi-indeks-124");
        assert!(matches!(status, SnapshotStatus::Corrupt { .. }));
        assert!(matches!(
            recovery_action(status),
            RecoveryAction::RebuildViaScan { .. }
        ));
        assert!(h.ensure_valid(b"isi-indeks-124").is_err());
    }

    /// Versi lebih baru → jangan timpa (TooNew → rebuild, bukan overwrite).
    #[test]
    fn versi_lebih_baru_ditolak() {
        let payload = b"x";
        let mut h = SnapshotHeader::from_payload(payload, 1, 0, "d");
        h.version = 99;
        assert_eq!(h.validate(payload), SnapshotStatus::TooNew { found: 99 });
        let err = h.ensure_valid(payload).expect_err("tolak");
        assert!(matches!(
            err,
            SyncError::SnapshotVersionTooNew { found: 99, .. }
        ));
    }
}
