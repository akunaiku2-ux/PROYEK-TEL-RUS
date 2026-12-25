//! Resource budget sync — manifest berbatas & tanpa secret (MP §19.2).

use drive_sync::manifest::MANIFEST_MAX_CHARS;

#[test]
fn manifest_dibatasi_1024() {
    assert_eq!(MANIFEST_MAX_CHARS, 1024);
}
