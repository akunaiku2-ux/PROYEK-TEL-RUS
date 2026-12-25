//! Guard §17.1: jumlah entry, total expanded, ukuran entry, rasio kompresi,
//! kedalaman, waktu CPU, ukuran gambar, entity expansion, path traversal,
//! kecocokan tipe.

use std::time::{Duration, Instant};

use crate::error::PreviewError;

/// Batas ekstraksi wajar (dapat dioverride lebih ketat per pemanggil).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtractLimits {
    /// Maksimum jumlah entry dalam arsip.
    pub max_entries: usize,
    /// Maksimum total byte ter-expand.
    pub max_total_bytes: u64,
    /// Maksimum ukuran SATU entry.
    pub max_entry_bytes: u64,
    /// Maksimum rasio kompresi (uncompressed/compressed).
    pub max_ratio: u64,
    /// Maksimum kedalaman path entry.
    pub max_depth: usize,
    /// Batas waktu ekstraksi (wall-clock — membatasi CPU loop).
    pub max_duration: Duration,
    /// Maksimum ukuran gambar yang diterima.
    pub max_image_bytes: u64,
    /// Batas kedalaman entity XML.
    pub max_entity_depth: usize,
}

impl Default for ExtractLimits {
    fn default() -> Self {
        Self {
            max_entries: 10_000,
            max_total_bytes: 64 * 1024 * 1024, // 64 MiB preview
            max_entry_bytes: 32 * 1024 * 1024,
            max_ratio: 200,
            max_depth: 16,
            max_duration: Duration::from_secs(5),
            max_image_bytes: 32 * 1024 * 1024,
            max_entity_depth: 8,
        }
    }
}

/// Akun pemakaian selama ekstraksi.
#[derive(Debug, Clone)]
pub struct Budget {
    /// Batas aktif.
    pub limits: ExtractLimits,
    /// Mulai.
    started: Instant,
    /// Total byte ter-expand sejauh ini.
    total: u64,
    /// Jumlah entry sejauh ini.
    entries: usize,
}

impl Budget {
    /// Budget baru.
    #[must_use]
    pub fn new(limits: ExtractLimits) -> Self {
        Self {
            limits,
            started: Instant::now(),
            total: 0,
            entries: 0,
        }
    }

    /// Catat satu entry hasil ekstraksi — semua guard dicek DI SINI.
    pub fn account(
        &mut self,
        name: &str,
        uncompressed: u64,
        compressed: u64,
    ) -> Result<(), PreviewError> {
        self.entries += 1;
        if self.entries > self.limits.max_entries {
            return Err(PreviewError::TooManyEntries(self.limits.max_entries));
        }
        if uncompressed > self.limits.max_entry_bytes {
            return Err(PreviewError::EntryTooLarge {
                name: name.to_string(),
                size: uncompressed,
            });
        }
        // Rasio: compressed kecil + uncompressed besar = bomb.
        if compressed > 0 {
            let ratio = uncompressed / compressed.max(1);
            if ratio > self.limits.max_ratio && uncompressed > 1024 * 1024 {
                return Err(PreviewError::CompressionRatio {
                    name: name.to_string(),
                    ratio,
                });
            }
        }
        self.total = self.total.saturating_add(uncompressed);
        if self.total > self.limits.max_total_bytes {
            return Err(PreviewError::TotalExpandedTooLarge(
                self.limits.max_total_bytes,
            ));
        }
        if self.started.elapsed() > self.limits.max_duration {
            return Err(PreviewError::TimeBudgetExceeded(
                self.limits.max_duration.as_millis() as u64,
            ));
        }
        Ok(())
    }

    /// Total terakumulasi.
    #[must_use]
    pub fn total(&self) -> u64 {
        self.total
    }

    /// Jumlah entry terakumulasi.
    #[must_use]
    pub fn entries_seen(&self) -> usize {
        self.entries
    }
}

/// Validasi path entry ZIP: tanpa `..`, absolut, drive prefix, kontrol,
/// kedalaman ≤ limit.
pub fn validate_entry_path(name: &str, limits: &ExtractLimits) -> Result<(), PreviewError> {
    if name.contains('\0') || name.contains('\\') {
        return Err(PreviewError::UnsafeEntryPath(name.to_string()));
    }
    if name.starts_with('/') || (name.len() >= 2 && name.as_bytes()[1] == b':') {
        return Err(PreviewError::UnsafeEntryPath(name.to_string()));
    }
    let mut depth = 0usize;
    for seg in name.split('/') {
        if seg == ".." || seg == "." {
            return Err(PreviewError::UnsafeEntryPath(name.to_string()));
        }
        if !seg.is_empty() {
            depth += 1;
        }
    }
    if depth > limits.max_depth {
        return Err(PreviewError::UnsafeEntryPath(format!(
            "kedalaman {depth} > {}",
            limits.max_depth
        )));
    }
    Ok(())
}

/// Guard XML (§17.1): tolak DOCTYPE/ENTITY eksternal — mencegah billion
/// laughs & XXE tanpa parser penuh (pemeriksaan mentah yang ketat).
pub fn validate_xml(bytes: &[u8], limits: &ExtractLimits) -> Result<(), PreviewError> {
    // Batasi ukuran XML yang dipindai (preview teks).
    if bytes.len() as u64 > limits.max_total_bytes {
        return Err(PreviewError::TotalExpandedTooLarge(limits.max_total_bytes));
    }
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(64 * 1024)]).to_ascii_lowercase();
    if head.contains("<!doctype") {
        return Err(PreviewError::UnsafeXml("DOCTYPE dilarang".into()));
    }
    if head.contains("<!entity") {
        return Err(PreviewError::UnsafeXml("ENTITY dilarang".into()));
    }
    // `head` sudah lowercase — pola juga wajib lowercase (bug miskin: pola
    // huruf besar tak pernah cocok → guard SYSTEM mati).
    if head.contains("system \"") || head.contains("system '") {
        return Err(PreviewError::UnsafeXml("SYSTEM entity dilarang".into()));
    }
    // Kedalaman tag berlebih (64k+) → indikasi rekursi/abuse.
    let mut depth: i64 = 0;
    let mut max_depth: i64 = 0;
    for chunk in head.split('<').skip(1) {
        if chunk.starts_with('/') {
            depth -= 1;
        } else if !chunk.starts_with('?') && !chunk.starts_with('!') && chunk.contains('>') {
            depth += 1;
            max_depth = max_depth.max(depth);
        }
        if max_depth as usize > limits.max_depth.saturating_mul(4) {
            return Err(PreviewError::UnsafeXml(format!(
                "kedalaman tag {max_depth}"
            )));
        }
    }
    Ok(())
}

/// Cek kecocokan tipe: magic bytes vs label/ekstensi (§17.1).
pub fn validate_type_magic(magic: &[u8], expected: ExpectedType) -> Result<(), PreviewError> {
    let ok = match expected {
        // ZIP: PK\x03\x04 (atau empty/spanned PK\x05\x06)
        ExpectedType::Zip => magic.starts_with(b"PK\x03\x04") || magic.starts_with(b"PK\x05\x06"),
        // PNG
        ExpectedType::Png => magic.starts_with(&[0x89, b'P', b'N', b'G']),
        // JPEG
        ExpectedType::Jpeg => magic.starts_with(&[0xFF, 0xD8, 0xFF]),
        // PDF
        ExpectedType::Pdf => magic.starts_with(b"%PDF-"),
        // Tekstual (XML/MD/HTML) — cukup bukan biner tak dikenal.
        ExpectedType::Text => magic.iter().all(|b| {
            *b == b'\t' || *b == b'\n' || *b == b'\r' || (0x20..0x7F).contains(b) || *b >= 0x80
        }),
    };
    if ok {
        Ok(())
    } else {
        Err(PreviewError::TypeMismatch(format!(
            "magic {:02x?} bukan {:?}",
            &magic[..magic.len().min(8)],
            expected
        )))
    }
}

/// Tipe yang diharapkan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpectedType {
    /// Arsip ZIP (Office/ODF/EPUB).
    Zip,
    /// PNG.
    Png,
    /// JPEG.
    Jpeg,
    /// PDF.
    Pdf,
    /// Teks (XML/MD).
    Text,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Guard rasio/entry/total/waktu.
    #[test]
    fn budget_guard() {
        let limits = ExtractLimits {
            max_entries: 2,
            max_total_bytes: 100,
            max_entry_bytes: 60,
            max_ratio: 10,
            ..ExtractLimits::default()
        };
        let mut b = Budget::new(limits);
        b.account("a", 50, 50).expect("a");
        assert!(matches!(
            b.account("b", 70, 70),
            Err(PreviewError::EntryTooLarge { .. })
        ));
        let mut b = Budget::new(limits);
        b.account("a", 50, 50).expect("a");
        b.account("b", 50, 50).expect("b");
        assert!(matches!(
            b.account("c", 1, 1),
            Err(PreviewError::TooManyEntries(_))
        ));
        // Rasio bomb: 2 MiB / 1 KiB = 2048 > 10.
        let mut b = Budget::new(ExtractLimits::default());
        assert!(matches!(
            b.account("z", 2 * 1024 * 1024, 1024),
            Err(PreviewError::CompressionRatio { .. })
        ));
        // Total — max_entries dinaikkan agar cek TOTAL yang diuji, bukan
        // TooManyEntries (entri ke-3).
        let limits_total = ExtractLimits {
            max_entries: 10,
            ..limits
        };
        let mut b = Budget::new(limits_total);
        b.account("a", 60, 60).expect("a");
        b.account("b", 40, 40).expect("b");
        assert!(matches!(
            b.account("c", 1, 1),
            Err(PreviewError::TotalExpandedTooLarge(_))
        ));
    }

    /// Path traversal ditolak.
    #[test]
    fn path_guard() {
        let l = ExtractLimits::default();
        assert!(validate_entry_path("a/b.txt", &l).is_ok());
        assert!(validate_entry_path("../evil", &l).is_err());
        assert!(validate_entry_path("a/../../b", &l).is_err());
        assert!(validate_entry_path("/abs", &l).is_err());
        assert!(validate_entry_path("C:/x", &l).is_err());
        assert!(validate_entry_path("a\\b", &l).is_err());
        let deep = vec!["x"; 20].join("/");
        assert!(validate_entry_path(&deep, &l).is_err());
    }

    /// XML DOCTYPE/ENTITY ditolak.
    #[test]
    fn xml_guard() {
        let l = ExtractLimits::default();
        assert!(validate_xml(b"<a>ok</a>", &l).is_ok());
        assert!(validate_xml(b"<!DOCTYPE lolz [<!ENTITY lol \"lol\">]><a>&lol;</a>", &l).is_err());
        assert!(validate_xml(b"<?xml version=\"1.0\"?><a>x</a>", &l).is_ok());
        assert!(validate_xml(b"<a xmlns=\"http://x' SYSTEM 'y\">z</a>", &l).is_err());
    }

    /// Magic vs tipe.
    #[test]
    fn type_guard() {
        assert!(validate_type_magic(b"PK\x03\x04rest", ExpectedType::Zip).is_ok());
        assert!(validate_type_magic(b"MZ\x90\x00", ExpectedType::Zip).is_err());
        assert!(validate_type_magic(&[0x89, b'P', b'N', b'G', 0, 0], ExpectedType::Png).is_ok());
        assert!(validate_type_magic(b"%PDF-1.7", ExpectedType::Pdf).is_ok());
        assert!(validate_type_magic(b"plain text\n", ExpectedType::Text).is_ok());
        assert!(validate_type_magic(&[0x00, 0x01, 0x02], ExpectedType::Text).is_err());
    }
}
