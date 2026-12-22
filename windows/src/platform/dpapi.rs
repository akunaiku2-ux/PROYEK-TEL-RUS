//! Key storage protected by the Windows account (DPAPI, current user scope).
//!
//! The protected file opens only for the same Windows user, usually only on the same PC.
//! Portable copies therefore need the engine's passphrase mode instead. The engine does not
//! accept an external key from Rust yet, see the handoff list in `docs/ui-inventory.md`.
#![allow(unsafe_code)]

use std::path::Path;

use windows_sys::Win32::Foundation::{GetLastError, LocalFree};
use windows_sys::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData};
use zeroize::Zeroizing;

use crate::portable::write_atomic;

pub const KEY_LEN: usize = 32;
const PURPOSE: &[u8] = b"TelRus Drive master key v1";

#[derive(Debug, PartialEq, Eq)]
pub enum KeyError {
    /// No key file exists yet.
    Missing,
    /// The file is damaged, or belongs to another Windows user or PC.
    NotForThisUser(u32),
    /// The decrypted value does not have the expected size.
    WrongLength,
    Io(String),
}

fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB { cbData: u32::try_from(bytes.len()).unwrap_or(u32::MAX), pbData: bytes.as_ptr().cast_mut() }
}

/// Copies a buffer owned by Windows, wipes the original and frees it.
///
/// # Safety
/// `out` must have been filled by a successful DPAPI call.
unsafe fn take(out: &CRYPT_INTEGER_BLOB) -> Zeroizing<Vec<u8>> {
    // SAFETY: the caller guarantees pbData points to cbData initialized bytes.
    unsafe {
        let view = std::slice::from_raw_parts_mut(out.pbData, out.cbData as usize);
        let copy = Zeroizing::new(view.to_vec());
        zeroize::Zeroize::zeroize(view);
        LocalFree(out.pbData.cast());
        copy
    }
}

pub fn protect(plain: &[u8]) -> Result<Vec<u8>, KeyError> {
    let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    // SAFETY: input blobs borrow live slices that DPAPI only reads. `out` is freed in `take`.
    unsafe {
        let ok = CryptProtectData(&blob(plain), std::ptr::null(), &blob(PURPOSE), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out);
        if ok == 0 {
            return Err(KeyError::NotForThisUser(GetLastError()));
        }
        Ok(take(&out).to_vec())
    }
}

pub fn unprotect(sealed: &[u8]) -> Result<Zeroizing<Vec<u8>>, KeyError> {
    let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    // SAFETY: see `protect`.
    unsafe {
        let ok = CryptUnprotectData(&blob(sealed), std::ptr::null_mut(), &blob(PURPOSE), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out);
        if ok == 0 {
            return Err(KeyError::NotForThisUser(GetLastError()));
        }
        Ok(take(&out))
    }
}

pub fn save_key(path: &Path, key: &[u8; KEY_LEN]) -> Result<(), KeyError> {
    write_atomic(path, &protect(key)?).map_err(|e| KeyError::Io(e.to_string()))
}

pub fn load_key(path: &Path) -> Result<Zeroizing<[u8; KEY_LEN]>, KeyError> {
    let sealed = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(KeyError::Missing),
        Err(e) => return Err(KeyError::Io(e.to_string())),
    };
    let plain = unprotect(&sealed)?;
    let key: [u8; KEY_LEN] = plain.as_slice().try_into().map_err(|_| KeyError::WrongLength)?;
    Ok(Zeroizing::new(key))
}

/// How keys are protected on this installation, for the Settings screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protection {
    None,
    Dpapi,
    Passphrase,
}

pub fn protection(key_file: &Path, portable: bool) -> Protection {
    if portable {
        Protection::Passphrase
    } else if key_file.is_file() {
        Protection::Dpapi
    } else {
        Protection::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_round_trip_is_not_stored_in_plain_text() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("key.dpapi");
        let key = [7_u8; KEY_LEN];
        assert_eq!(load_key(&file), Err(KeyError::Missing));
        save_key(&file, &key).expect("save");
        let stored = std::fs::read(&file).expect("read");
        assert!(!stored.windows(KEY_LEN).any(|w| w == key));
        assert_eq!(*load_key(&file).expect("load"), key);
    }

    #[test]
    fn damaged_data_is_an_error() {
        let mut sealed = protect(&[1; KEY_LEN]).expect("protect");
        let last = sealed.len() - 1;
        sealed[last] ^= 0xFF;
        assert!(matches!(unprotect(&sealed), Err(KeyError::NotForThisUser(_))));
        assert!(matches!(unprotect(b"not dpapi"), Err(KeyError::NotForThisUser(_))));
    }

    #[test]
    fn a_key_of_another_size_is_refused() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("key.dpapi");
        std::fs::write(&file, protect(b"short").expect("protect")).expect("write");
        assert_eq!(load_key(&file), Err(KeyError::WrongLength));
    }

    #[test]
    fn portable_mode_relies_on_a_passphrase() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("key.dpapi");
        assert_eq!(protection(&file, false), Protection::None);
        std::fs::write(&file, "x").expect("write");
        assert_eq!(protection(&file, false), Protection::Dpapi);
        assert_eq!(protection(&file, true), Protection::Passphrase);
    }
}
