//! Starts a media player with a loopback link that carries a short-lived token.

use std::path::Path;
use std::process::{Command, Stdio};

use crate::state::validate::stream_url;

#[derive(Debug, PartialEq, Eq)]
pub enum PlayerError {
    NotFound,
    NotAProgram,
    BadLink,
    Expired,
    Failed,
}

pub fn check_player(player: &Path) -> Result<(), PlayerError> {
    if !player.is_absolute() || !player.is_file() {
        return Err(PlayerError::NotFound);
    }
    let is_exe = player.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"));
    if is_exe { Ok(()) } else { Err(PlayerError::NotAProgram) }
}

/// The link is one separate argument, so no shell ever parses it. It is never logged.
pub fn open(player: &Path, url: &str, expires_at: i64, now: i64) -> Result<(), PlayerError> {
    check_player(player)?;
    if !stream_url(url) {
        return Err(PlayerError::BadLink);
    }
    if expires_at <= now {
        return Err(PlayerError::Expired);
    }
    Command::new(player).arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(drop).map_err(|_| PlayerError::Failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINK: &str = "http://127.0.0.1:40000/s/1?t=ab";

    #[test]
    fn only_existing_programs_are_started() {
        let dir = tempfile::tempdir().expect("tempdir");
        let script = dir.path().join("player.bat");
        std::fs::write(&script, "").expect("write");
        assert_eq!(open(&dir.path().join("none.exe"), LINK, 10, 0), Err(PlayerError::NotFound));
        assert_eq!(open(&script, LINK, 10, 0), Err(PlayerError::NotAProgram));
    }

    #[test]
    fn links_are_checked_before_starting() {
        let dir = tempfile::tempdir().expect("tempdir");
        let player = dir.path().join("player.exe");
        std::fs::write(&player, "").expect("write");
        assert_eq!(open(&player, "http://example.com/a", 10, 0), Err(PlayerError::BadLink));
        assert_eq!(open(&player, LINK, 10, 10), Err(PlayerError::Expired));
        assert_eq!(open(&player, LINK, 10, 0), Err(PlayerError::Failed), "an empty file is not a program");
    }
}
