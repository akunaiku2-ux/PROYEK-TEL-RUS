//! Siklus kunci drive (Master Prompt §10.5) — state machine tanpa penyimpanan.
//!
//! Pemilik penyimpanan blob TDKB adalah lapisan engine (`drive-db`/`drive-core`);
//! crate ini hanya mengelola material kunci + transisi:
//!
//! | Aksi | Transisi |
//! |---|---|
//! | `create` | `Locked` → `Unlocked` (kunci konten baru, CSPRNG) |
//! | `unlock(blob, pass)` | `Locked` → `Unlocked` (PBKDF2 + GCM) |
//! | `lock` / `logout` | `Unlocked` → `Locked` (zeroize best-effort) |
//! | `backup(pass)` | dari `Unlocked` → blob TDKB (disimpan platform) |
//! | `restore` = `unlock` | sama dengan unlock |
//! | `change_passphrase` | murni blob→blob — boleh saat `Locked` |
//! | `rotate(key)` | ganti kunci konten saat `Unlocked` |
//! | hapus akun | caller: drop keyring + hapus blob dari disk |
//! | pemulihan crash | state = `Locked`; satu-satunya kebenaran = blob TDKB |
//!
//! **Zeroize best-effort:** `Drop` menghapus material dari memori milik kita;
//! ini TIDAK menjamin penghapusan salinan yang pernah dibuat compiler,
//! allocator, OS, swap, atau crash dump (§10.5 — jujur, tanpa klaim berlebih).

use zeroize::Zeroize;

use crate::error::{Tde1Error, TdkbError, TdkbResult};
use crate::tde1::Tde1Key;
use crate::tdkb::{TdkbBlob, unwrap_tdkb, wrap_tdkb};

/// Kunci konten drive 32 byte — zeroize saat drop, `Debug` merah.
#[derive(Clone)]
pub struct ContentKey([u8; 32]);

impl ContentKey {
    /// Bungkus byte kunci (dari KDF/platform).
    #[must_use]
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// Hasilkan kunci baru dari CSPRNG OS.
    pub fn generate() -> Result<Self, Tde1Error> {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).map_err(|e| Tde1Error::Entropy(e.to_string()))?;
        Ok(Self(bytes))
    }

    /// Byte kunci — hanya untuk konstruksi `Tde1Key`/TDKB internal.
    pub(crate) fn expose(&self) -> &[u8; 32] {
        &self.0
    }
}

impl Drop for ContentKey {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl std::fmt::Debug for ContentKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ContentKey(<redacted>)")
    }
}

/// Status kunci drive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockState {
    /// Terkunci — tidak ada kunci konten di memori.
    Locked,
    /// Terbuka — kunci konten siap dipakai TDE1.
    Unlocked,
}

/// Keyring drive dalam memori (satu akun).
#[derive(Debug, Default)]
pub struct DriveKeyring {
    key: Option<ContentKey>,
}

impl DriveKeyring {
    /// Keyring baru dalam keadaan terkunci (state awal pasca-install/crash).
    #[must_use]
    pub fn new_locked() -> Self {
        Self { key: None }
    }

    /// Status saat ini.
    #[must_use]
    pub fn state(&self) -> LockState {
        if self.key.is_some() {
            LockState::Unlocked
        } else {
            LockState::Locked
        }
    }

    /// Benarkah sedang terbuka.
    #[must_use]
    pub fn is_unlocked(&self) -> bool {
        self.key.is_some()
    }

    /// Buat kunci konten baru (CSPRNG) → `Unlocked`.
    pub fn create(&mut self) -> Result<(), Tde1Error> {
        self.key = Some(ContentKey::generate()?);
        Ok(())
    }

    /// Muat kunci dari blob TDKB + passphrase → `Unlocked` (juga = *restore*).
    pub fn unlock(&mut self, blob: &TdkbBlob, passphrase: &[u8]) -> Result<(), TdkbError> {
        let mut bytes = unwrap_tdkb(passphrase, blob)?;
        let key = ContentKey::from_bytes(bytes);
        bytes.zeroize();
        self.key = Some(key);
        Ok(())
    }

    /// Kunci ulang — zeroize best-effort material di memori.
    pub fn lock(&mut self) {
        if let Some(mut old) = self.key.take() {
            old.0.zeroize();
        }
    }

    /// Alias keamanan untuk [`lock`](Self::lock): logout mengosongkan memori
    /// sama saja; blob TDKB tetap menjadi tanggung jawab penyimpanan akun.
    pub fn logout(&mut self) {
        self.lock();
    }

    /// Rotasi kunci konten (ganti material; re-encrypt file = tanggung jawab
    /// engine di atas — kontrak dicatat di dokumentasi lifecycle).
    pub fn rotate(&mut self, new_key: ContentKey) {
        self.key = Some(new_key);
    }

    /// Bungkus kunci konten saat ini menjadi blob TDKB (*backup*).
    /// Wajib `Unlocked`.
    pub fn backup(
        &self,
        passphrase: &[u8],
        iterations: u32,
        hint: &str,
        salt: [u8; 16],
    ) -> Result<TdkbBlob, BackupError> {
        let key = self.key.as_ref().ok_or(BackupError::Locked)?;
        let blob = wrap_tdkb(passphrase, key.expose(), iterations, hint, salt)
            .map_err(BackupError::Tdkb)?;
        Ok(blob)
    }

    /// Kunci TDE1 dari kunci konten (untuk `Tde1Writer/Reader`); `None` bila
    /// terkunci.
    #[must_use]
    pub fn tde1_key(&self) -> Option<Tde1Key> {
        self.key.as_ref().map(|k| Tde1Key::from_bytes(*k.expose()))
    }
}

/// Error bila operasi butuh keadaan `Unlocked`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BackupError {
    /// Keyring terkunci — tidak ada kunci untuk dibackup.
    #[error("keyring terkunci — buka dulu sebelum backup")]
    Locked,
    /// Error TDKB di bawahnya (iterasi/hint/passphrase).
    #[error("tdkb: {0}")]
    Tdkb(#[from] TdkbError),
}

/// Ubah passphrase blob (murni blob→blob; aman saat `Locked` — jalur
/// pemulihan pasca-crash tanpa membuka keyring).
pub fn change_passphrase(
    blob: &TdkbBlob,
    old_passphrase: &[u8],
    new_passphrase: &[u8],
    new_iterations: u32,
    new_hint: &str,
    new_salt: [u8; 16],
) -> TdkbResult<TdkbBlob> {
    let key = ContentKey::from_bytes(unwrap_tdkb(old_passphrase, blob)?);
    wrap_tdkb(
        new_passphrase,
        key.expose(),
        new_iterations,
        new_hint,
        new_salt,
    )
}
