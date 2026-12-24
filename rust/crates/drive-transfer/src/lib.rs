//! `drive-transfer` — mesin transfer upload/download dengan resume.
//!
//! Tanggung jawab (Master Prompt §13): state machine transfer 13 state tanpa
//! lompat verifikasi, resume **bitmask 512 KiB** per file (ADR 0004) lewat
//! `drive-db`, streaming zero-scratch ring 2–4 MiB (`#[cfg(unix)]` FD),
//! chunk planner 2 GiB bot / 4 GiB premium, auto-rollover channel dengan
//! recovery dua sisi, dan verifikasi eksplisit sebelum `Completed`.

pub mod error;
/// FD streaming & kepemilikan — HANYA platform Unix/Android (SAF content URI,
/// §13.4/§17.7); Windows tidak memiliki `RawFd` dan tidak memakai jalur ini.
#[cfg(unix)]
pub mod fd;
pub mod planner;
pub mod ring;
pub mod rollover;
pub mod state;
pub mod verify;

pub use error::TransferError;
#[cfg(unix)]
pub use fd::FdSource;
pub use planner::{AccountProfile, SlicePlan, plan_chunk_bytes, plan_slices, random_part_name};
pub use ring::{RingConfig, encrypt_stream_to_slices, hash_streaming};
pub use rollover::{RolloverDecision, RolloverStage, evaluate as evaluate_rollover};
pub use state::{TransferMachine, TransferState};
pub use verify::{UploadEvidence, VerifyOutcome, verify_upload};

use drive_db::Db;

/// Granularitas blok resume (bitmask per 512 KiB, ADR 0004).
pub const RESUME_BLOCK_BYTES: u64 = 512 * 1024;

/// Batas ukuran file unggahan via bot (2 GiB, chunk planner §5 Master Prompt).
pub const BOT_MAX_FILE_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// Batas ukuran file unggahan akun premium (4 GiB).
pub const PREMIUM_MAX_FILE_BYTES: u64 = 4 * 1024 * 1024 * 1024;

/// Ukuran part upload Telegram (512 KiB).
pub const TELEGRAM_PART_BYTES: u64 = 512 * 1024;

/// Jumlah part maksimum akun reguler.
pub const MAX_PARTS_REGULAR: u64 = 4000;

/// Jumlah part maksimum akun premium.
pub const MAX_PARTS_PREMIUM: u64 = 8000;

// Invarian konstanta dikunci saat KOMPILASI (const assertion):
// gagal build bila dilanggar — lebih kuat dari unit test runtime, dan
// bebas dari clippy::assertions_on_constants tanpa perlu #[allow].
const _: () = {
    assert!(RESUME_BLOCK_BYTES == 512 * 1024);
    assert!(TELEGRAM_PART_BYTES == RESUME_BLOCK_BYTES);
    assert!(BOT_MAX_FILE_BYTES == 2 * 1024 * 1024 * 1024);
    assert!(PREMIUM_MAX_FILE_BYTES == 4 * 1024 * 1024 * 1024);
    assert!(MAX_PARTS_REGULAR == 4000);
    assert!(MAX_PARTS_PREMIUM == 8000);
};

/// Tandai SATU part sukses (hanya setelah operasi part berhasil §13.2) —
/// blok resume 512 KiB dicatat ke `transfer_part_progress`.
pub fn record_part_success(
    db: &mut Db,
    job_id: &str,
    part_index: i64,
) -> Result<(), TransferError> {
    db.mark_block_done(job_id, part_index, 0)?;
    Ok(())
}

/// Apakah part sudah selesai (dipakai resume untuk melewati part terkirim).
#[must_use]
pub fn is_part_done(db: &mut Db, job_id: &str, part_index: i64) -> bool {
    db.is_block_done(job_id, part_index, 0).unwrap_or(false)
}

/// Reset seluruh progress job (§13.2: `file_id` berubah / session tidak
/// valid → part lama TIDAK boleh dianggap terpakai).
pub fn reset_progress(db: &mut Db, job_id: &str, part_count: i64) -> Result<(), TransferError> {
    for i in 0..part_count {
        db.clear_part_progress(job_id, i)?;
    }
    Ok(())
}
