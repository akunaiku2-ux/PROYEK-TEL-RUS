//! Auto-channel rollover (§13.5, deep §13): pindah ke `<prefix>-02` saat
//! `message_count_est >= part_limit_threshold`, dengan **recovery transaksi
//! lintas Telegram↔DB** — dua kegagalan sebagian didefinisikan eksplisit.

use crate::error::TransferError;

/// Keputusan rollover dari estimasi pesan channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RolloverDecision {
    /// Lanjut di channel sekarang.
    Stay,
    /// Pindah ke channel berikutnya (nama baru).
    RollTo {
        /// Nama channel berikutnya (`<prefix>-02`, `-3`, …).
        next_name: String,
        /// Alasan (audit).
        reason: String,
    },
}

/// Evaluasi perlu rollover: `message_count_est >= threshold` (deep §13).
#[must_use]
pub fn evaluate(
    prefix: &str,
    rollover_index: u32,
    message_count_est: u64,
    part_limit_threshold: u64,
) -> RolloverDecision {
    if message_count_est < part_limit_threshold {
        return RolloverDecision::Stay;
    }
    let next_index = rollover_index.saturating_add(1).max(2);
    RolloverDecision::RollTo {
        next_name: format!("{prefix}-{next_index:02}"),
        reason: format!(
            "message_count_est {message_count_est} >= part_limit {part_limit_threshold}"
        ),
    }
}

/// Tahapan rollover lintas sistem (state recovery §13.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RolloverStage {
    /// Belum mulai.
    Idle,
    /// Channel baru sudah DIBUAT di Telegram, metadata lokal BELUM tersimpan.
    ChannelCreatedDbPending,
    /// Metadata lokal tersimpan, channel lama BELUM ditandai read-only
    /// (referensi aman semua).
    DbSavedOldChannelRetain,
    /// Selesai — channel lama aman direferensikan ulang/diarsipkan.
    Done,
}

/// Pemulihan dua kegagalan sebagian §13.5.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecoveryAction {
    /// Lanjutkan penyimpanan metadata lokal (channel sudah ada — jangan
    /// membuat channel KEDUA).
    FinishLocalDb {
        /// Id channel baru yang sudah terlanjur dibuat.
        new_channel_id: String,
    },
    /// Verifikasi ulang keberadaan channel (metadata lokal ada, channel
    /// mungkin gagal dibuat — jangan pakai sebelum terbukti).
    VerifyChannelExists {
        /// Id channel yang dicatat lokal.
        new_channel_id: String,
    },
    /// Semua aman — lanjut upload.
    Resume,
    /// Keadaan tak terputuskan — JANGAN menghapus channel lama (§13.5).
    HaltForManual {
        /// Alasan.
        reason: String,
    },
}

/// Tentukan pemulihan dari stage + hasil operasi terakhir.
#[must_use]
pub fn recovery(
    stage: RolloverStage,
    channel_created_ok: bool,
    db_saved_ok: bool,
) -> RecoveryAction {
    match (stage, channel_created_ok, db_saved_ok) {
        // Channel terbuat, DB gagal → jangan buat channel lagi; simpan lokal.
        (RolloverStage::ChannelCreatedDbPending, true, false) => RecoveryAction::FinishLocalDb {
            new_channel_id: String::new(),
        },
        // DB tersimpan tapi channel tak terbukti → verifikasi dulu.
        (RolloverStage::DbSavedOldChannelRetain, false, true) => {
            RecoveryAction::VerifyChannelExists {
                new_channel_id: String::new(),
            }
        }
        // Keduanya gagal → aman ulangi dari awal.
        (RolloverStage::ChannelCreatedDbPending, false, false) => RecoveryAction::HaltForManual {
            reason: "kedua sisi gagal — ulangi rollover dari awal".into(),
        },
        // Keduanya sukses tapi stage belum Done → lanjut.
        (
            RolloverStage::ChannelCreatedDbPending | RolloverStage::DbSavedOldChannelRetain,
            true,
            true,
        ) => RecoveryAction::Resume,
        (RolloverStage::Idle, _, _) => RecoveryAction::Resume,
        (RolloverStage::Done, _, _) => RecoveryAction::Resume,
        // Kombinasi aneh (mis. db_saved tanpa stage) → jangan menebak.
        _ => RecoveryAction::HaltForManual {
            reason: "kombinasi stage/hasil tidak dikenal".into(),
        },
    }
}

/// Validasi nama channel hasil rollover (aman, tanpa karakter terlarang).
pub fn validate_channel_name(name: &str) -> Result<(), TransferError> {
    if name.is_empty() || name.len() > 128 {
        return Err(TransferError::RolloverInconsistent(
            "nama channel kosong/terlalu panjang".into(),
        ));
    }
    if name.contains('/') || name.contains("..") || name.contains('\n') {
        return Err(TransferError::RolloverInconsistent(format!(
            "nama channel tak sah: {name}"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Threshold: di bawah tetap Stay, tepat/sesudahnya RollTo `-02`, dst.
    #[test]
    fn evaluasi_rollover() {
        assert_eq!(evaluate("drv", 1, 3999, 4000), RolloverDecision::Stay);
        match evaluate("drv", 1, 4000, 4000) {
            RolloverDecision::RollTo { next_name, .. } => {
                assert_eq!(next_name, "drv-02");
            }
            other => panic!("{other:?}"),
        }
        match evaluate("drv", 2, 4000, 4000) {
            RolloverDecision::RollTo { next_name, .. } => {
                assert_eq!(next_name, "drv-03");
            }
            other => panic!("{other:?}"),
        }
        // index 0 aneh → minimal -02.
        match evaluate("drv", 0, 4000, 4000) {
            RolloverDecision::RollTo { next_name, .. } => assert_eq!(next_name, "drv-02"),
            other => panic!("{other:?}"),
        }
    }

    /// Dua kegagalan sebagian punya jalur pemulihan yang aman (§13.5).
    #[test]
    fn recovery_dua_sisi() {
        // Channel ada, DB gagal → FinishLocalDb (jangan dobel channel).
        assert!(matches!(
            recovery(RolloverStage::ChannelCreatedDbPending, true, false),
            RecoveryAction::FinishLocalDb { .. }
        ));
        // DB ada, channel tak terbukti → verifikasi.
        assert!(matches!(
            recovery(RolloverStage::DbSavedOldChannelRetain, false, true),
            RecoveryAction::VerifyChannelExists { .. }
        ));
        // Keduanya sukses → lanjut.
        assert_eq!(
            recovery(RolloverStage::ChannelCreatedDbPending, true, true),
            RecoveryAction::Resume
        );
        // Keduanya gagal → Halt, jangan sentuh channel lama.
        assert!(matches!(
            recovery(RolloverStage::ChannelCreatedDbPending, false, false),
            RecoveryAction::HaltForManual { .. }
        ));
    }

    /// Nama channel valid.
    #[test]
    fn validasi_nama() {
        assert!(validate_channel_name("drv-02").is_ok());
        assert!(validate_channel_name("").is_err());
        assert!(validate_channel_name("a/b").is_err());
        assert!(validate_channel_name("a..b").is_err());
        assert!(validate_channel_name(&"x".repeat(129)).is_err());
    }
}
