//! Pencocok pengecualian glob (§17.1: `globset` exclusion matcher) untuk
//! backup/preview — pola dari pengguna, tanpa eksekusi apa pun.

use globset::{GlobBuilder, GlobSet, GlobSetBuilder};

use crate::error::PreviewError;

/// Kumpulan pola pengecualian.
#[derive(Debug, Clone)]
pub struct ExclusionSet {
    set: GlobSet,
    /// Pola asli (diagnostik).
    patterns: Vec<String>,
}

impl ExclusionSet {
    /// Bangun dari pola; pola rusak → error (jangan diam-diam mengabaikan).
    pub fn new(patterns: &[String]) -> Result<Self, PreviewError> {
        let mut b = GlobSetBuilder::new();
        for p in patterns {
            let glob = GlobBuilder::new(p)
                .literal_separator(false)
                .backslash_escape(true)
                .build()
                .map_err(|e| PreviewError::TypeMismatch(format!("pola `{p}`: {e}")))?;
            b.add(glob);
        }
        Ok(Self {
            set: b
                .build()
                .map_err(|e| PreviewError::TypeMismatch(e.to_string()))?,
            patterns: patterns.to_vec(),
        })
    }

    /// Apakah path dikecualikan?
    #[must_use]
    pub fn is_excluded(&self, path: &str) -> bool {
        self.set.is_match(path)
    }

    /// Daftar pola.
    #[must_use]
    pub fn patterns(&self) -> &[String] {
        &self.patterns
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pola dasar cocok/tidak.
    #[test]
    fn glob_dasar() {
        let ex = ExclusionSet::new(&[
            "*.tmp".to_string(),
            "node_modules/**".to_string(),
            "secret/*.key".to_string(),
        ])
        .expect("bangun");
        assert!(ex.is_excluded("file.tmp"));
        assert!(ex.is_excluded("node_modules/a/b.js"));
        assert!(ex.is_excluded("secret/id_rsa.key"));
        assert!(!ex.is_excluded("dokumen.txt"));
        assert!(!ex.is_excluded("tmp/file.txt"));
    }

    /// Pola rusak ditolak (bukan diabaikan diam-diam).
    #[test]
    fn pola_rusak_ditolak() {
        let err = ExclusionSet::new(&["[unclosed".to_string()]).expect_err("rusak");
        assert!(matches!(err, PreviewError::TypeMismatch(_)));
    }
}
