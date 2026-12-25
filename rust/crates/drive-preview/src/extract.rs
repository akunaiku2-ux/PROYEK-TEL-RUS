//! Ekstraksi teks preview dari ZIP Office/ODF/EPUB dengan seluruh guard
//! §17.1 — hasil berupa potongan teks (bukan file ke disk).

use std::io::Read;

use crate::error::PreviewError;
use crate::guards::{
    Budget, ExpectedType, ExtractLimits, validate_entry_path, validate_type_magic, validate_xml,
};

/// Kandidat entry per jenis dokumen (diurutkan prioritas).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocKind {
    /// DOCX → `word/document.xml`.
    Docx,
    /// XLSX → `xl/sharedStrings.xml` lalu `xl/worksheets/sheet1.xml`.
    Xlsx,
    /// PPTX → `ppt/slides/slide*.xml`.
    Pptx,
    /// ODF → `content.xml`.
    Odf,
    /// EPUB → `OEBPS/*.xhtml` / `*.html`.
    Epub,
    /// Markdown mentah (bukan ZIP).
    Markdown,
}

impl DocKind {
    /// Daftar entry kandidat (prioritas urut).
    #[must_use]
    pub fn candidate_entries(self) -> &'static [&'static str] {
        match self {
            Self::Docx => &["word/document.xml"],
            Self::Xlsx => &["xl/sharedStrings.xml", "xl/worksheets/sheet1.xml"],
            Self::Pptx => &[
                "ppt/slides/slide1.xml",
                "ppt/slides/slide2.xml",
                "ppt/slides/slide3.xml",
            ],
            Self::Odf => &["content.xml"],
            Self::Epub => &["content.opf", "OEBPS/content.xhtml"],
            Self::Markdown => &[],
        }
    }
}

/// Hasil preview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewText {
    /// Jenis dokumen.
    pub kind: DocKind,
    /// Teks hasil ekstrak (sudah dibatasi).
    pub text: String,
    /// Jumlah entry yang dipindai.
    pub entries_scanned: usize,
    /// Total byte ter-expand.
    pub total_expanded: u64,
}

/// Batas karakter teks hasil (preview tetap ringan).
pub const MAX_PREVIEW_CHARS: usize = 8 * 1024;

/// Ekstrak preview dari byte dokumen.
pub fn extract_preview(
    bytes: &[u8],
    kind: DocKind,
    limits: ExtractLimits,
) -> Result<PreviewText, PreviewError> {
    if kind == DocKind::Markdown {
        validate_type_magic(bytes, ExpectedType::Text)?;
        let text: String = bytes
            .iter()
            .take(MAX_PREVIEW_CHARS * 4)
            .map(|b| char::from(*b))
            .collect();
        // Potong pada batas karakter.
        let text: String = text.chars().take(MAX_PREVIEW_CHARS).collect();
        return Ok(PreviewText {
            kind,
            text,
            entries_scanned: 0,
            total_expanded: bytes.len() as u64,
        });
    }
    // Seluruh jenis lain = arsip ZIP.
    validate_type_magic(bytes, ExpectedType::Zip)?;
    let cursor = std::io::Cursor::new(bytes);
    let mut archive =
        zip::ZipArchive::new(cursor).map_err(|e| PreviewError::InvalidZip(e.to_string()))?;
    let mut budget = Budget::new(limits);

    // Scan SELURUH entry dulu: guard path + ukuran/total/rasio untuk SEMUA
    // entry (bukan hanya yang dibaca) — bomb terdeteksi sebelum konsumsi.
    let mut all_names: Vec<String> = Vec::new();
    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| PreviewError::InvalidZip(e.to_string()))?;
        let name = entry
            .name()
            .map_err(|e| PreviewError::InvalidZip(e.to_string()))?
            .to_string();
        validate_entry_path(&name, &limits)?;
        budget.account(&name, entry.size(), entry.compressed_size())?;
        all_names.push(name);
    }

    // Kumpulkan kandidat yang ADA (prioritas).
    let mut chosen: Vec<String> = Vec::new();
    for cand in kind.candidate_entries() {
        if all_names.iter().any(|n| n == cand) {
            chosen.push((*cand).to_string());
        }
    }
    // Fallback PPTX: semua slide (prefix scan).
    if chosen.is_empty() && kind == DocKind::Pptx {
        for name in &all_names {
            if name.starts_with("ppt/slides/slide") && name.ends_with(".xml") {
                chosen.push(name.clone());
            }
            if chosen.len() >= 10 {
                break;
            }
        }
    }
    // Fallback EPUB: cari xhtml/html pertama.
    if chosen.is_empty() && kind == DocKind::Epub {
        for name in &all_names {
            if (name.ends_with(".xhtml") || name.ends_with(".html")) && !name.starts_with('.') {
                chosen.push(name.clone());
                break;
            }
        }
    }
    // Fallback umum: entry xml pertama yang valid namanya.
    if chosen.is_empty() {
        for name in &all_names {
            if name.ends_with(".xml") {
                chosen.push(name.clone());
                break;
            }
        }
    }
    if chosen.is_empty() {
        return Err(PreviewError::MissingEntry("kandidat xml".into()));
    }

    // Baca kandidat teratas dengan guard penuh.
    let target = chosen.remove(0);
    validate_entry_path(&target, &limits)?;
    let mut entry = archive
        .by_name(&target)
        .map_err(|e| PreviewError::InvalidZip(e.to_string()))?;
    // Ukuran sudah diakui pada scan penuh di atas — baca dengan cap saja.
    let mut raw = Vec::new();
    // Baca maksimum max_entry_bytes + 1 (deteksi kelebihan).
    let cap = (limits.max_entry_bytes as usize).saturating_add(1);
    entry
        .by_ref()
        .take(cap as u64)
        .read_to_end(&mut raw)
        .map_err(|e| PreviewError::InvalidZip(e.to_string()))?;
    if raw.len() > limits.max_entry_bytes as usize {
        return Err(PreviewError::EntryTooLarge {
            name: target,
            size: raw.len() as u64,
        });
    }

    // XML dari Office/ODF/EPUB → strip tag; Markdown sudah ditangani.
    let text =
        if target.ends_with(".xml") || target.ends_with(".xhtml") || target.ends_with(".html") {
            validate_xml(&raw, &limits)?;
            strip_tags(&raw)
        } else {
            String::from_utf8_lossy(&raw).to_string()
        };
    let text: String = text.chars().take(MAX_PREVIEW_CHARS).collect();

    Ok(PreviewText {
        kind,
        text,
        entries_scanned: budget.entries_seen(),
        total_expanded: budget.total(),
    })
}

/// Buang tag XML → teks (escape dasar, tanpa eksekusi apa pun).
fn strip_tags(bytes: &[u8]) -> String {
    let s = String::from_utf8_lossy(bytes);
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
        if out.chars().count() > MAX_PREVIEW_CHARS * 2 {
            break;
        }
    }
    // Normalisasi spasi berlebih.
    let mut collapsed = String::with_capacity(out.len());
    let mut last_space = false;
    for c in out.chars() {
        if c.is_whitespace() {
            if !last_space {
                collapsed.push(' ');
                last_space = true;
            }
        } else {
            collapsed.push(c);
            last_space = false;
        }
    }
    collapsed
}
