//! Checks for user input. Limits come from `docs/contracts/core-api-spec.md`.
//!
//! The error is the i18n key of the message to show.

use std::net::IpAddr;
use std::path::{Path, PathBuf};

pub type Check<T = ()> = Result<T, &'static str>;

pub const NOTE_MAX: usize = 64 * 1024;
pub const TORRENT_MAX: u64 = 16 * 1024 * 1024;
pub const PASSPHRASE_MIN: usize = 12;

pub fn api_id(text: &str) -> Check<i32> {
    match text.trim().parse::<i32>() {
        _ if text.trim().is_empty() => Err("invalid_required"),
        Ok(id) if id > 0 => Ok(id),
        _ => Err("invalid_api_id"),
    }
}

pub fn api_hash(text: &str) -> Check {
    let text = text.trim();
    if text.is_empty() {
        Err("invalid_required")
    } else if text.len() == 32 && text.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(())
    } else {
        Err("invalid_api_hash")
    }
}

/// Returns the number in E.164 form.
pub fn phone(text: &str) -> Check<String> {
    let compact: String = text.chars().filter(|c| !matches!(c, ' ' | '-' | '(' | ')')).collect();
    if compact.is_empty() {
        return Err("invalid_required");
    }
    let digits = compact.strip_prefix('+').ok_or("invalid_phone")?;
    let valid = (7..=15).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit()) && !digits.starts_with('0');
    if valid { Ok(compact) } else { Err("invalid_phone") }
}

pub fn login_code(text: &str) -> Check {
    let text = text.trim();
    if (5..=6).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit()) { Ok(()) } else { Err("invalid_code") }
}

pub fn item_name(text: &str) -> Check {
    let text = text.trim();
    if text.is_empty() {
        return Err("invalid_required");
    }
    let bad = text.chars().count() > 255 || text.contains(['/', '\\']) || text.contains("..") || text.chars().any(char::is_control);
    if bad { Err("invalid_name") } else { Ok(()) }
}

pub fn channel_title(text: &str) -> Check {
    match text.trim().chars().count() {
        0 => Err("invalid_required"),
        1..=128 => Ok(()),
        _ => Err("invalid_title"),
    }
}

pub fn bot_token(text: &str) -> Check {
    let (id, code) = text.trim().split_once(':').ok_or("invalid_bot_token")?;
    let ok = id.len() >= 5
        && id.bytes().all(|b| b.is_ascii_digit())
        && code.len() >= 30
        && code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if ok { Ok(()) } else { Err("invalid_bot_token") }
}

pub fn passphrase(first: &str, second: &str) -> Check {
    if first.chars().count() < PASSPHRASE_MIN {
        Err("invalid_passphrase_length")
    } else if first != second {
        Err("invalid_passphrase_match")
    } else {
        Ok(())
    }
}

/// 0 weak, 1 fair, 2 good. A rough hint from length and variety, never a guarantee.
pub fn passphrase_strength(text: &str) -> u8 {
    let length = text.chars().count();
    let mut unique: Vec<char> = text.chars().collect();
    unique.sort_unstable();
    unique.dedup();
    match (length, unique.len()) {
        (20.., 10..) => 2,
        (14.., 8..) => 1,
        _ => 0,
    }
}

fn host_of(url: &str) -> Check<&str> {
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")).ok_or("invalid_url_scheme")?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.contains('@') {
        return Err("invalid_url_credentials");
    }
    let host = if let Some(v6) = authority.strip_prefix('[') {
        v6.split_once(']').ok_or("invalid_url_host")?.0
    } else {
        let (host, port) = authority.split_once(':').unwrap_or((authority, "80"));
        if port.parse::<u16>().map_or(true, |p| p == 0) {
            return Err("invalid_url_host");
        }
        host
    };
    let valid = !host.is_empty() && !host.contains("..") && host.chars().all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | ':' | '_'));
    if valid { Ok(host) } else { Err("invalid_url_host") }
}

fn is_this_device(host: &str) -> bool {
    let name = host.trim_end_matches('.').to_ascii_lowercase();
    if name == "localhost" || name.ends_with(".localhost") {
        return true;
    }
    match name.parse::<IpAddr>() {
        Ok(ip) => ip.is_loopback() || ip.is_unspecified(),
        Err(_) => false,
    }
}

/// A public download link. The engine repeats these checks and follows redirects itself.
pub fn download_url(text: &str) -> Check<String> {
    let url = text.trim();
    if url.is_empty() {
        return Err("invalid_required");
    }
    let lower = url.get(..8).unwrap_or(url).to_ascii_lowercase();
    let scheme = if lower.starts_with("https://") {
        8
    } else if lower.starts_with("http://") {
        7
    } else {
        return Err("invalid_url_scheme");
    };
    let normalized = format!("{}{}", url[..scheme].to_ascii_lowercase(), &url[scheme..]);
    if normalized.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("invalid_url_host");
    }
    if is_this_device(host_of(&normalized)?) { Err("invalid_url_loopback") } else { Ok(normalized) }
}

/// Stream links must be exactly the loopback address the engine binds, with a token.
pub fn stream_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("http://127.0.0.1:") else { return false };
    let Some((port, path)) = rest.split_once('/') else { return false };
    port.parse::<u16>().is_ok_and(|p| p != 0) && !path.is_empty() && path.bytes().all(|b| b.is_ascii_graphic() && b != b'"')
}

pub fn magnet(text: &str) -> Check {
    let query = text.trim().strip_prefix("magnet:?").ok_or("invalid_magnet")?;
    let found = query.split('&').filter_map(|p| p.split_once('=')).any(|(key, value)| {
        let topic = key == "xt" || key.starts_with("xt.");
        let v1 = value.strip_prefix("urn:btih:").is_some_and(|h| {
            (h.len() == 40 && h.bytes().all(|b| b.is_ascii_hexdigit()))
                || (h.len() == 32 && h.bytes().all(|b| b.is_ascii_alphabetic() || (b'2'..=b'7').contains(&b)))
        });
        let v2 = value.strip_prefix("urn:btmh:1220").is_some_and(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()));
        topic && (v1 || v2)
    });
    if found { Ok(()) } else { Err("invalid_magnet") }
}

/// Empty means no checksum.
pub fn sha256(text: &str) -> Check<Option<String>> {
    let text = text.trim();
    if text.is_empty() {
        Ok(None)
    } else if text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(Some(text.to_ascii_lowercase()))
    } else {
        Err("invalid_sha256")
    }
}

pub fn host(text: &str) -> Check {
    let text = text.trim();
    if text.is_empty() {
        Err("invalid_required")
    } else if text.len() <= 253 && text.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':')) {
        Ok(())
    } else {
        Err("invalid_host")
    }
}

pub fn port(text: &str) -> Check<u16> {
    text.trim().parse::<u16>().ok().filter(|p| *p != 0).ok_or("invalid_port")
}

/// One pattern per line. Absolute paths and parent references are refused.
pub fn exclusions(text: &str) -> Check<Vec<String>> {
    let patterns: Vec<String> = text.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect();
    for p in &patterns {
        let brackets = p.matches('[').count() == p.matches(']').count() && p.matches('{').count() == p.matches('}').count();
        if !brackets || p.contains("..") || p.starts_with(['/', '\\']) || p.contains(':') {
            return Err("invalid_glob");
        }
    }
    Ok(patterns)
}

/// Something dropped on the window or passed on the command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Incoming {
    Upload(PathBuf),
    Torrent(PathBuf),
    Magnet(String),
}

/// Sorts dropped paths. Rejected ones are returned by name so the user can see which.
pub fn incoming_paths<'a>(paths: impl IntoIterator<Item = &'a Path>) -> (Vec<Incoming>, Vec<String>) {
    let mut accepted = Vec::new();
    let mut rejected = Vec::new();
    for path in paths {
        let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned();
        let Ok(meta) = std::fs::symlink_metadata(path) else {
            rejected.push(name);
            continue;
        };
        let torrent = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("torrent"));
        if !path.is_absolute() || meta.is_symlink() {
            rejected.push(name);
        } else if meta.is_dir() {
            accepted.push(Incoming::Upload(path.to_path_buf()));
        } else if !meta.is_file() || std::fs::File::open(path).is_err() || (torrent && meta.len() > TORRENT_MAX) {
            rejected.push(name);
        } else if torrent {
            accepted.push(Incoming::Torrent(path.to_path_buf()));
        } else {
            accepted.push(Incoming::Upload(path.to_path_buf()));
        }
    }
    (accepted, rejected)
}

/// Arguments from the command line or from a second instance.
pub fn incoming_argument(argument: &str) -> Option<Incoming> {
    if argument.starts_with("magnet:") {
        return magnet(argument).ok().map(|()| Incoming::Magnet(argument.to_string()));
    }
    incoming_paths([Path::new(argument)]).0.into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_credentials() {
        assert_eq!(api_id(" 12345 "), Ok(12345));
        assert_eq!(api_id("-1"), Err("invalid_api_id"));
        assert_eq!(api_id(""), Err("invalid_required"));
        assert_eq!(api_hash(&"a1".repeat(16)), Ok(()));
        assert_eq!(api_hash(&"g".repeat(32)), Err("invalid_api_hash"));
    }

    #[test]
    fn phone_is_normalized() {
        assert_eq!(phone("+62 812-3456-789"), Ok("+628123456789".into()));
        assert_eq!(phone("08123456789"), Err("invalid_phone"));
        assert_eq!(phone("+0812345678"), Err("invalid_phone"));
    }

    #[test]
    fn links_must_be_public_http() {
        assert_eq!(download_url("HTTPS://example.com/a?b=1"), Ok("https://example.com/a?b=1".into()));
        assert_eq!(download_url("ftp://example.com"), Err("invalid_url_scheme"));
        assert_eq!(download_url("https://user:pw@example.com"), Err("invalid_url_credentials"));
        assert_eq!(download_url("http://127.0.0.1:80/x"), Err("invalid_url_loopback"));
        assert_eq!(download_url("http://localhost/x"), Err("invalid_url_loopback"));
        assert_eq!(download_url("http://[::1]/x"), Err("invalid_url_loopback"));
        assert_eq!(download_url("http:///x"), Err("invalid_url_host"));
        assert_eq!(download_url("http://a.b:99999/x"), Err("invalid_url_host"));
    }

    #[test]
    fn stream_links_are_loopback_only() {
        assert!(stream_url("http://127.0.0.1:41234/s/abc?t=00ff"));
        assert!(!stream_url("http://127.0.0.1.evil.test:80/s"));
        assert!(!stream_url("http://0.0.0.0:80/s"));
        assert!(!stream_url("https://127.0.0.1:80/s"));
        assert!(!stream_url("http://127.0.0.1:80/a\" --exec"));
        assert!(!stream_url("http://127.0.0.1:0/a"));
    }

    #[test]
    fn magnet_and_checksum() {
        assert_eq!(magnet(&format!("magnet:?dn=x&xt=urn:btih:{}", "a".repeat(40))), Ok(()));
        assert_eq!(magnet("magnet:?xt=urn:btih:zz"), Err("invalid_magnet"));
        assert_eq!(sha256(""), Ok(None));
        assert_eq!(sha256(&"AB".repeat(32)), Ok(Some("ab".repeat(32))));
        assert_eq!(sha256("ab"), Err("invalid_sha256"));
    }

    #[test]
    fn names_passphrases_and_patterns() {
        assert_eq!(item_name("../x"), Err("invalid_name"));
        assert_eq!(item_name(&"x".repeat(256)), Err("invalid_name"));
        assert_eq!(item_name("Laporan 2026.pdf"), Ok(()));
        assert_eq!(passphrase("short", "short"), Err("invalid_passphrase_length"));
        assert_eq!(passphrase("long enough one", "long enough two"), Err("invalid_passphrase_match"));
        assert_eq!(passphrase_strength("aaaaaaaaaaaaaaaaaaaaaaaa"), 0);
        assert_eq!(passphrase_strength("correct horse battery staple"), 2);
        assert_eq!(exclusions("*.tmp\n\n cache/* "), Ok(vec!["*.tmp".into(), "cache/*".into()]));
        assert_eq!(exclusions("../*"), Err("invalid_glob"));
        assert_eq!(exclusions("[ab"), Err("invalid_glob"));
        assert_eq!(bot_token("123456:abc"), Err("invalid_bot_token"));
        assert_eq!(bot_token(&format!("123456:{}", "A".repeat(35))), Ok(()));
    }

    #[test]
    fn dropped_items_are_sorted_and_checked() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("a.txt");
        let torrent = dir.path().join("b.TORRENT");
        std::fs::write(&file, "x").expect("write");
        std::fs::write(&torrent, "x").expect("write");
        let gone = dir.path().join("gone.bin");
        let (ok, bad) = incoming_paths([file.as_path(), torrent.as_path(), dir.path(), gone.as_path()]);
        assert_eq!(ok, vec![Incoming::Upload(file), Incoming::Torrent(torrent), Incoming::Upload(dir.path().into())]);
        assert_eq!(bad, vec!["gone.bin".to_string()]);
    }

    #[test]
    fn command_line_items() {
        assert!(incoming_argument("magnet:?xt=bad").is_none());
        assert!(incoming_argument("relative.txt").is_none());
        let link = format!("magnet:?xt=urn:btih:{}", "b".repeat(40));
        assert_eq!(incoming_argument(&link), Some(Incoming::Magnet(link.clone())));
    }
}
