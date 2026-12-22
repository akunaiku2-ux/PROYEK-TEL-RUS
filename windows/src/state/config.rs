//! Interface preferences, stored as TOML. Secrets never go in this file.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::i18n::LanguageChoice;
use crate::portable::write_atomic;
use crate::theme::palette::{Accent, ThemeChoice};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiConfig {
    pub theme: ThemeChoice,
    pub accent: Accent,
    pub language: LanguageChoice,
    pub reduce_motion: bool,
    /// Percent, 80 to 160.
    pub scale: u16,
    pub grid: bool,
    pub close_to_tray: bool,
    pub player: Option<PathBuf>,
    pub onboarding_seen: bool,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::System,
            accent: Accent::Petrol,
            language: LanguageChoice::System,
            reduce_motion: false,
            scale: 100,
            grid: false,
            close_to_tray: false,
            player: None,
            onboarding_seen: false,
        }
    }
}

impl UiConfig {
    /// A missing or damaged file gives the defaults. A damaged file is kept as `.bad`.
    pub fn load(path: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(path) else { return Self::default() };
        match toml::from_str::<Self>(&text) {
            Ok(mut config) => {
                config.scale = config.scale.clamp(80, 160);
                config
            }
            Err(_) => {
                let _ = std::fs::rename(path, path.with_extension("toml.bad"));
                Self::default()
            }
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let text = toml::to_string_pretty(self).map_err(io::Error::other)?;
        write_atomic(path, text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("ui.toml");
        let config = UiConfig { theme: ThemeChoice::Black, scale: 125, player: Some("C:\\vlc.exe".into()), ..Default::default() };
        config.save(&file).expect("save");
        assert_eq!(UiConfig::load(&file), config);
    }

    #[test]
    fn damaged_file_is_set_aside() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("ui.toml");
        std::fs::write(&file, "theme = [").expect("write");
        assert_eq!(UiConfig::load(&file), UiConfig::default());
        assert!(dir.path().join("ui.toml.bad").exists());
    }

    #[test]
    fn scale_is_limited() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("ui.toml");
        std::fs::write(&file, "scale = 900").expect("write");
        assert_eq!(UiConfig::load(&file).scale, 160);
    }
}
