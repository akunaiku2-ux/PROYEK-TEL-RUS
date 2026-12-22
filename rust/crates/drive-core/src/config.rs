//! Konfigurasi engine — sumber kebenaran: `docs/contracts/core-api-spec.md` §1.

use std::path::PathBuf;

use crate::error::DriveError;

/// Sumber kunci database master (kontrak `uniffi-contract.md` §8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MasterKeyProvider {
    /// 32-byte DB master key dipasok platform (Android Keystore / Windows DPAPI)
    /// lewat callback sekali saat `initialize`.
    External,
    /// Key dibangkitkan/di-load engine dari `data_dir` (mode portable).
    Internal,
}

/// Konfigurasi engine (kontrak `core-api-spec.md` §1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriveConfig {
    /// Database, session, metadata (wajib ada & writable).
    pub data_dir: PathBuf,
    /// Preview/thumbnail/download cache (dibatasi kuota).
    pub cache_dir: PathBuf,
    /// 1..=128 karakter; dipakai sebagai `device_model` MTProto.
    pub device_name: String,
    /// 1..=64 karakter; dipakai sebagai `app_version` MTProto.
    pub app_version: String,
    /// true = semua state relatif terhadap `data_dir`.
    pub is_portable: bool,
    /// Sumber kunci database master.
    pub master_key_provider: MasterKeyProvider,
}

impl DriveConfig {
    /// Validasi batas field kontrak §1 — dipanggil `DriveEngine::initialize`.
    pub fn validate(&self) -> Result<(), DriveError> {
        if self.data_dir.as_os_str().is_empty() {
            return Err(DriveError::InvalidArgument {
                field: "data_dir".to_string(),
                reason: "must not be empty".to_string(),
            });
        }
        if self.cache_dir.as_os_str().is_empty() {
            return Err(DriveError::InvalidArgument {
                field: "cache_dir".to_string(),
                reason: "must not be empty".to_string(),
            });
        }
        let device_len = self.device_name.chars().count();
        if !(1..=128).contains(&device_len) {
            return Err(DriveError::InvalidArgument {
                field: "device_name".to_string(),
                reason: "must be 1..=128 characters".to_string(),
            });
        }
        let version_len = self.app_version.chars().count();
        if !(1..=64).contains(&version_len) {
            return Err(DriveError::InvalidArgument {
                field: "app_version".to_string(),
                reason: "must be 1..=64 characters".to_string(),
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_config() -> DriveConfig {
        DriveConfig {
            data_dir: PathBuf::from("/tmp/telrus-test/data"),
            cache_dir: PathBuf::from("/tmp/telrus-test/cache"),
            device_name: "Pixel Test".to_string(),
            app_version: "1.0.0".to_string(),
            is_portable: false,
            master_key_provider: MasterKeyProvider::Internal,
        }
    }

    #[test]
    fn accepts_valid_config() {
        assert!(valid_config().validate().is_ok());
    }

    #[test]
    fn rejects_empty_device_name() {
        let mut cfg = valid_config();
        cfg.device_name = String::new();
        let err = cfg.validate().expect_err("empty device_name must fail");
        assert!(matches!(err, DriveError::InvalidArgument { .. }));
    }

    #[test]
    fn rejects_overlong_device_name() {
        let mut cfg = valid_config();
        cfg.device_name = "x".repeat(129);
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn rejects_empty_dirs() {
        let mut cfg = valid_config();
        cfg.data_dir = PathBuf::new();
        assert!(cfg.validate().is_err());
        cfg = valid_config();
        cfg.cache_dir = PathBuf::new();
        assert!(cfg.validate().is_err());
    }
}
