//! Where application data lives.
//!
//! Order: `portable.mode` or `data/` next to the program wins, otherwise the Windows
//! profile. Exactly one location is active.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::APP_NAME;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataPaths {
    pub root: PathBuf,
    pub cache: PathBuf,
    pub portable: bool,
}

impl DataPaths {
    pub fn config_file(&self) -> PathBuf {
        self.root.join("config").join("ui.toml")
    }

    pub fn logs(&self) -> PathBuf {
        self.root.join("logs")
    }

    pub fn downloads(&self) -> PathBuf {
        self.root.join("downloads")
    }

    pub fn key_file(&self) -> PathBuf {
        self.root.join("config").join("master-key.dpapi")
    }

    /// Creates the folders the interface writes to. The engine creates its own.
    pub fn prepare(&self) -> io::Result<()> {
        for dir in [self.root.join("config"), self.logs(), self.downloads(), self.cache.clone()] {
            std::fs::create_dir_all(dir)?;
        }
        Ok(())
    }
}

pub fn is_portable(exe_dir: &Path) -> bool {
    exe_dir.join("portable.mode").is_file() || exe_dir.join("data").is_dir()
}

/// Resolves the active location from explicit inputs, so it can be tested.
pub fn resolve(exe_dir: &Path, appdata: Option<&Path>, local_appdata: Option<&Path>) -> io::Result<DataPaths> {
    if is_portable(exe_dir) {
        let root = exe_dir.join("data");
        return Ok(DataPaths { cache: root.join("cache"), root, portable: true });
    }
    let missing = |name: &str| io::Error::new(io::ErrorKind::NotFound, format!("{name} is not set"));
    let root = appdata.ok_or_else(|| missing("APPDATA"))?.join(APP_NAME);
    let cache = local_appdata.ok_or_else(|| missing("LOCALAPPDATA"))?.join(APP_NAME).join("cache");
    Ok(DataPaths { root, cache, portable: false })
}

pub fn detect() -> io::Result<DataPaths> {
    let exe = std::env::current_exe()?;
    let dir = exe.parent().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "program folder"))?;
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    resolve(dir, var("APPDATA").as_deref(), var("LOCALAPPDATA").as_deref())
}

/// Writes to a sibling temporary file and renames it, so readers never see half a file.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path.parent().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no parent folder"))?;
    std::fs::create_dir_all(parent)?;
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.tmp", std::process::id()));
    let temp = parent.join(name);
    let result = (|| {
        let mut file = std::fs::File::create(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marker_file_selects_portable_data() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(!is_portable(dir.path()));
        std::fs::write(dir.path().join("portable.mode"), "").expect("marker");
        let paths = resolve(dir.path(), Some(Path::new("C:\\a")), Some(Path::new("C:\\l"))).expect("paths");
        assert!(paths.portable);
        assert_eq!(paths.root, dir.path().join("data"));
        assert_eq!(paths.cache, dir.path().join("data").join("cache"));
    }

    #[test]
    fn data_folder_selects_portable_data() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir(dir.path().join("data")).expect("data");
        assert!(is_portable(dir.path()));
    }

    #[test]
    fn profile_folders_are_used_otherwise() {
        let dir = tempfile::tempdir().expect("tempdir");
        let paths = resolve(dir.path(), Some(Path::new("C:\\a")), Some(Path::new("C:\\l"))).expect("paths");
        assert!(!paths.portable);
        assert_eq!(paths.root, Path::new("C:\\a").join(APP_NAME));
        assert_eq!(paths.cache, Path::new("C:\\l").join(APP_NAME).join("cache"));
    }

    #[test]
    fn missing_profile_is_an_error() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(resolve(dir.path(), None, Some(Path::new("C:\\l"))).is_err());
        assert!(resolve(dir.path(), Some(Path::new("C:\\a")), None).is_err());
    }

    #[test]
    fn atomic_write_replaces_and_leaves_no_temp_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("config").join("ui.toml");
        write_atomic(&file, b"one").expect("first");
        write_atomic(&file, b"two").expect("second");
        assert_eq!(std::fs::read(&file).expect("read"), b"two");
        assert_eq!(std::fs::read_dir(dir.path().join("config")).expect("dir").count(), 1);
    }
}
