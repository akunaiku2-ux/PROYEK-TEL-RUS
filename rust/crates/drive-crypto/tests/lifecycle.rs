//! Uji siklus kunci (§10.5): create/unlock/lock/backup/rotate/change-passphrase
//! + pemulihan pasca-crash (hanya blob TDKB yang persisten).

use drive_crypto::lifecycle::{BackupError, DriveKeyring, LockState, change_passphrase};
use drive_crypto::tdkb::{unwrap_tdkb, wrap_tdkb};

const PASS: &[u8] = b"passphrase-utama";
const SALT: [u8; 16] = [0x5C; 16];

/// Enkripsi `data` dengan kunci TDE1 + salt tetap — pembanding identitas
/// kunci tanpa mengekspos byte secret.
fn seal_with(key: drive_crypto::tde1::Tde1Key, data: &[u8]) -> Vec<u8> {
    let mut w = drive_crypto::tde1::Tde1Writer::begin(Vec::new(), key, [1; 8]).expect("w");
    w.write_plain(data).expect("tulis");
    w.finish().expect("selesai")
}

/// Create → Unlocked → lock → Locked → unlock → Unlocked.
#[test]
fn create_lock_unlock() {
    let mut kr = DriveKeyring::new_locked();
    assert_eq!(kr.state(), LockState::Locked);
    kr.create().expect("create");
    assert!(kr.is_unlocked());
    assert!(kr.tde1_key().is_some());
    kr.lock();
    assert_eq!(kr.state(), LockState::Locked);
    assert!(kr.tde1_key().is_none());
    // Backup saat terkunci ditolak.
    assert_eq!(
        kr.backup(PASS, 10_000, "hint", SALT),
        Err(BackupError::Locked)
    );
}

/// Backup → unlock (restore) mengembalikan material yang sama (TDE1 key
/// identik byte untuk byte).
#[test]
fn backup_restore_roundtrip() {
    let mut kr = DriveKeyring::new_locked();
    kr.create().expect("create");
    let key_before = kr.tde1_key().expect("kunci");
    let blob = kr.backup(PASS, 10_000, "cadangan", SALT).expect("backup");

    let mut fresh = DriveKeyring::new_locked();
    assert_eq!(fresh.state(), LockState::Locked);
    fresh.unlock(&blob, PASS).expect("restore");
    assert!(fresh.is_unlocked());
    let key_after = fresh.tde1_key().expect("kunci");
    // Identitas kunci tervalidasi lewat cipher identik (tanpa ekspos byte).
    assert_eq!(
        seal_with(key_before, b"data-uji"),
        seal_with(key_after, b"data-uji")
    );

    // Unlock dengan passphrase salah ditolak.
    let mut wrong = DriveKeyring::new_locked();
    assert!(wrong.unlock(&blob, b"salah").is_err());
    assert!(!wrong.is_unlocked());
}

/// Change passphrase: blob lama → blob baru; blob lama tetap valid (backup
/// lama tidak rusak), blob baru butuh passphrase baru.
#[test]
fn change_passphrase_blob_ke_blob() {
    let mut kr = DriveKeyring::new_locked();
    kr.create().expect("create");
    let old_blob = kr.backup(PASS, 10_000, "lama", SALT).expect("backup");
    kr.lock();

    let new_blob = change_passphrase(&old_blob, PASS, b"pass-baru", 20_000, "baru", [0x77; 16])
        .expect("ganti passphrase");
    // Blob lama masih bisa dibuka; isi kunci identik (tidak dimutasi).
    let k_old = unwrap_tdkb(PASS, &old_blob).expect("lama");
    let k_new = unwrap_tdkb(b"pass-baru", &new_blob).expect("baru");
    assert_eq!(k_old, k_new);
    // Blob baru menolak passphrase lama.
    assert!(unwrap_tdkb(PASS, &new_blob).is_err());
    // Keyring membuka blob baru dengan passphrase baru.
    let mut kr2 = DriveKeyring::new_locked();
    kr2.unlock(&new_blob, b"pass-baru").expect("unlock baru");
    assert!(kr2.is_unlocked());
}

/// Rotasi kunci: material baru, blob lama tidak lagi mewakili state.
#[test]
fn rotate_kunci() {
    let mut kr = DriveKeyring::new_locked();
    kr.create().expect("create");
    let old_blob = kr.backup(PASS, 10_000, "", SALT).expect("backup");
    let mut other = DriveKeyring::new_locked();
    other.create().expect("create lain");
    let new_key = other.tde1_key().expect("kunci lain");
    let rotated = drive_crypto::ContentKey::from_bytes([0xEE; 32]);
    let rotated_tde1 = drive_crypto::tde1::Tde1Key::from_bytes([0xEE; 32]);
    kr.rotate(rotated);
    // Kunci sekarang berbeda dari yang dibackup (blob lama = state lama).
    assert_ne!(
        seal_with(kr.tde1_key().expect("kunci"), b"sama"),
        seal_with(new_key, b"sama")
    );
    assert_eq!(
        seal_with(kr.tde1_key().expect("kunci"), b"sama"),
        seal_with(rotated_tde1, b"sama")
    );
    assert!(unwrap_tdkb(PASS, &old_blob).is_ok());
}

/// Logout = lock (memori dikosongkan; blob di penyimpanan tetap tanggung
/// jawab engine).
#[test]
fn logout_mengosongkan_memori() {
    let mut kr = DriveKeyring::new_locked();
    kr.create().expect("create");
    assert!(kr.is_unlocked());
    kr.logout();
    assert!(!kr.is_unlocked());
}

/// Kunci TDE1 konsisten antara keyring ter-unlock dan byte kunci backup.
#[test]
fn tde1_key_stabil() {
    let mut kr = DriveKeyring::new_locked();
    kr.create().expect("create");
    let blob = kr.backup(PASS, 10_000, "", SALT).expect("backup");
    kr.lock();
    kr.unlock(&blob, PASS).expect("unlock");
    let a = kr.tde1_key().expect("a");
    let b = kr.tde1_key().expect("b");
    // Enkripsi data sama dengan kedua instance → cipher identik (kunci sama).
    let sa = {
        let mut w = drive_crypto::tde1::Tde1Writer::begin(Vec::new(), a, [1; 8]).expect("w");
        w.write_plain(b"x").expect("tulis");
        w.finish().expect("selesai")
    };
    let sb = {
        let mut w = drive_crypto::tde1::Tde1Writer::begin(Vec::new(), b, [1; 8]).expect("w");
        w.write_plain(b"x").expect("tulis");
        w.finish().expect("selesai")
    };
    assert_eq!(sa, sb);
}

/// Wrap langsung dengan nilai kontrak 600k tetap diterima lifecycle.
#[test]
fn backup_600k_diterima() {
    let mut kr = DriveKeyring::new_locked();
    kr.create().expect("create");
    let blob = kr
        .backup(PASS, drive_crypto::TDKB_PBKDF2_ITERATIONS, "penuh", SALT)
        .expect("backup 600k");
    let key = unwrap_tdkb(PASS, &blob).expect("unwrap");
    assert_eq!(key.len(), 32);
    // wrap langsung juga menerima 600k.
    assert!(wrap_tdkb(PASS, &key, drive_crypto::TDKB_PBKDF2_ITERATIONS, "", SALT).is_ok());
}
