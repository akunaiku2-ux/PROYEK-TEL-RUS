//! Resource budget transfer (MP §19.2) — batas terkunci tes.

use drive_transfer::ring::MAX_RING_BYTES;
use drive_transfer::{
    BOT_MAX_FILE_BYTES, MAX_PARTS_PREMIUM, MAX_PARTS_REGULAR, PREMIUM_MAX_FILE_BYTES,
};

#[test]
fn batas_transfer_terdokumentasi() {
    assert_eq!(MAX_RING_BYTES, 4 * 1024 * 1024); // zero-scratch bounded
    assert_eq!(BOT_MAX_FILE_BYTES, 2 * 1024 * 1024 * 1024);
    assert_eq!(PREMIUM_MAX_FILE_BYTES, 4 * 1024 * 1024 * 1024);
    assert_eq!(MAX_PARTS_REGULAR, 4000);
    assert_eq!(MAX_PARTS_PREMIUM, 8000);
}
