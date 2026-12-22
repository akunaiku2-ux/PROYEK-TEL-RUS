//! English and Indonesian copy, loaded from `assets/i18n/strings.psv`.
//!
//! The Android build generates its string resources from the same file, so wording and
//! keys cannot drift apart.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

const SOURCE: &str = include_str!("../../assets/i18n/strings.psv");

static STRINGS: LazyLock<HashMap<&'static str, [&'static str; 2]>> = LazyLock::new(|| parse(SOURCE).collect());

fn parse(source: &'static str) -> impl Iterator<Item = (&'static str, [&'static str; 2])> {
    source.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).filter_map(|line| {
        let mut parts = line.splitn(3, " | ");
        Some((parts.next()?.trim(), [parts.next()?.trim(), parts.next()?.trim()]))
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LanguageChoice {
    #[default]
    System,
    En,
    Id,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    Id,
}

impl LanguageChoice {
    /// `system` is a Windows locale name such as `id-ID`.
    pub fn resolve(self, system: &str) -> Lang {
        match self {
            Self::En => Lang::En,
            Self::Id => Lang::Id,
            Self::System if system.to_ascii_lowercase().starts_with("id") => Lang::Id,
            Self::System => Lang::En,
        }
    }
}

impl Lang {
    /// Unknown keys come back as the key itself, which a test forbids for keys in use.
    pub fn t(self, key: &'static str) -> &'static str {
        STRINGS.get(key).map_or(key, |pair| pair[self as usize])
    }

    /// Fills `{0}`, `{1}` in one pass, so braces inside an argument stay untouched.
    pub fn tf(self, key: &'static str, args: &[&str]) -> String {
        let mut out = String::new();
        let mut rest = self.t(key);
        while let Some(start) = rest.find('{') {
            out.push_str(&rest[..start]);
            let tail = &rest[start..];
            let arg = tail.get(1..2).and_then(|d| d.parse::<usize>().ok()).and_then(|i| args.get(i));
            match arg {
                Some(arg) if tail.as_bytes().get(2) == Some(&b'}') => {
                    out.push_str(arg);
                    rest = &tail[3..];
                }
                _ => {
                    out.push('{');
                    rest = &tail[1..];
                }
            }
        }
        out.push_str(rest);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn placeholders(text: &str) -> BTreeSet<&str> {
        text.match_indices('{').filter_map(|(i, _)| text.get(i..i + 3)).collect()
    }

    #[test]
    fn every_key_has_both_languages_and_equal_placeholders() {
        let rows = SOURCE.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).count();
        let pairs: Vec<_> = parse(SOURCE).collect();
        assert_eq!(rows, pairs.len(), "a line is missing a column");
        assert_eq!(pairs.len(), STRINGS.len(), "a key is defined twice");
        for (key, [en, id]) in pairs {
            assert!(!en.is_empty() && !id.is_empty(), "{key} is empty");
            assert_eq!(placeholders(en), placeholders(id), "{key} placeholders differ");
        }
    }

    /// Scans the sources for string literals that look like keys passed to `t` or `tf`.
    #[test]
    fn every_key_used_in_code_exists() {
        fn visit(dir: &std::path::Path, missing: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).expect("src").flatten() {
                let path = entry.path();
                if path.is_dir() {
                    visit(&path, missing);
                    continue;
                }
                let text = std::fs::read_to_string(&path).expect("source");
                for marker in [".t(\"", ".tf(\""] {
                    for (at, _) in text.match_indices(marker) {
                        let key: String = text[at + marker.len()..].chars().take_while(|c| *c != '"').collect();
                        let is_key = !key.is_empty() && key.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
                        if is_key && key != "no_such_key" && !STRINGS.contains_key(key.as_str()) {
                            missing.push(format!("{}: {key}", path.display()));
                        }
                    }
                }
            }
        }
        let mut missing = Vec::new();
        visit(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut missing);
        assert!(missing.is_empty(), "{missing:#?}");
    }

    #[test]
    fn arguments_are_filled_once() {
        assert_eq!(Lang::En.tf("transfer_progress", &["{1}", "9 MB"]), "{1} of 9 MB");
        assert_eq!(Lang::Id.tf("transfer_progress", &["1 MB", "9 MB"]), "1 MB dari 9 MB");
    }

    #[test]
    fn language_follows_system_unless_chosen() {
        assert_eq!(LanguageChoice::System.resolve("id-ID"), Lang::Id);
        assert_eq!(LanguageChoice::System.resolve("de-DE"), Lang::En);
        assert_eq!(LanguageChoice::En.resolve("id-ID"), Lang::En);
        assert_eq!(Lang::En.t("no_such_key"), "no_such_key");
    }
}
