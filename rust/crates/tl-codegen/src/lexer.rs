//! Analisis leksikal skema TL: token + posisi baris/kolom.
//!
//! Berkas `.tl` adalah baris-per-definisi; komentar `--`/`//` dilewati,
//! penanda bagian `---types---`/`---functions---` menjadi token tersendiri.

use std::fmt;

/// Posisi dalam skema (baris mulai 1, kolom byte mulai 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    /// Nomor baris (mulai 1).
    pub line: usize,
    /// Nomor kolom byte (mulai 1).
    pub column: usize,
}

impl fmt::Display for Span {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.line, self.column)
    }
}

/// Jenis token skema TL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    /// Nama (huruf/angka/underscore; titik dipisah menjadi [`TokenKind::Symbol`]).
    Ident(String),
    /// Angka desimal (mis. indeks flag).
    Number(u64),
    /// Identifier heksadesimal setelah `#` (id constructor).
    HexId(String),
    /// Tanda baca tunggal (`{}<>:#?!%[];=.`).
    Symbol(char),
    /// Penanda bagian `---nama---`.
    Section(String),
    /// Akhir input.
    Eof,
}

/// Token dengan posisi dan teks sumbernya.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    /// Jenis token.
    pub kind: TokenKind,
    /// Posisi token dalam sumber.
    pub span: Span,
    /// Teks sumber persis (untuk pesan error).
    pub text: String,
}

/// Kesalahan leksikal dengan lokasi sumber.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{file}:{line}:{column}: {reason} (token `{text}`)")]
pub struct LexError {
    /// Berkas sumber.
    pub file: String,
    /// Baris tempat kesalahan.
    pub line: usize,
    /// Kolom tempat kesalahan.
    pub column: usize,
    /// Alasan penolakan.
    pub reason: String,
    /// Token atau karakter bermasalah.
    pub text: String,
}

/// Tokenisasi seluruh sumber; komentar dan spasi dilewati.
pub fn tokenize(file: &str, source: &str) -> Result<Vec<Token>, LexError> {
    let bytes = source.as_bytes();
    let mut tokens = Vec::new();
    let mut line = 1usize;
    let mut col = 1usize;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\n' {
            line += 1;
            col = 1;
            i += 1;
            continue;
        }
        if b == b'\r' || b == b' ' || b == b'\t' {
            i += 1;
            col += 1;
            continue;
        }
        // Penanda `---bagian---` dicek SEBELUM komentar `--`, karena keduanya
        // dibuka oleh tanda hubung yang sama.
        if let Some((name, len)) = section_at(bytes, i) {
            let span = Span { line, column: col };
            tokens.push(Token {
                kind: TokenKind::Section(name),
                span,
                text: source_line_slice(source, i, len),
            });
            i += len;
            col += len;
            continue;
        }
        if (b == b'-' && bytes.get(i + 1) == Some(&b'-'))
            || (b == b'/' && bytes.get(i + 1) == Some(&b'/'))
        {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
                col += 1;
            }
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            let span = Span { line, column: col };
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
                col += 1;
            }
            let text = String::from_utf8_lossy(&bytes[start..i]).into_owned();
            tokens.push(Token {
                kind: TokenKind::Ident(text.clone()),
                span,
                text,
            });
            continue;
        }
        if b.is_ascii_digit() {
            let start = i;
            let span = Span { line, column: col };
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
                col += 1;
            }
            let text = String::from_utf8_lossy(&bytes[start..i]).into_owned();
            let value = text.parse::<u64>().map_err(|_| LexError {
                file: file.to_string(),
                line,
                column: span.column,
                reason: "angka melebihi kapasitas".to_string(),
                text: text.clone(),
            })?;
            tokens.push(Token {
                kind: TokenKind::Number(value),
                span,
                text,
            });
            continue;
        }
        if b == b'#' {
            let start = i;
            let span = Span { line, column: col };
            let mut j = i + 1;
            while j < bytes.len() && bytes[j].is_ascii_hexdigit() {
                j += 1;
            }
            if j > i + 1 {
                let text = String::from_utf8_lossy(&bytes[i + 1..j]).into_owned();
                i = j;
                col += j - start;
                tokens.push(Token {
                    kind: TokenKind::HexId(text),
                    span,
                    text: source_line_slice(source, start, j - start),
                });
                continue;
            }
            i += 1;
            col += 1;
            tokens.push(Token {
                kind: TokenKind::Symbol('#'),
                span,
                text: "#".to_string(),
            });
            continue;
        }
        if b"{}<>:?%![];=.*".contains(&b) {
            let span = Span { line, column: col };
            tokens.push(Token {
                kind: TokenKind::Symbol(b as char),
                span,
                text: (b as char).to_string(),
            });
            i += 1;
            col += 1;
            continue;
        }
        return Err(LexError {
            file: file.to_string(),
            line,
            column: col,
            reason: "karakter tidak didukung".to_string(),
            text: String::from_utf8_lossy(&bytes[i..i + 1]).into_owned(),
        });
    }
    tokens.push(Token {
        kind: TokenKind::Eof,
        span: Span { line, column: col },
        text: String::new(),
    });
    Ok(tokens)
}

/// Deteksi penanda `---nama---` pada posisi `i`; mengembalikan (nama, panjang).
fn section_at(bytes: &[u8], i: usize) -> Option<(String, usize)> {
    if !bytes[i..].starts_with(b"---") {
        return None;
    }
    let mut j = i + 3;
    let name_start = j;
    while j < bytes.len() && bytes[j].is_ascii_alphanumeric() {
        j += 1;
    }
    if j == name_start || !bytes[j..].starts_with(b"---") {
        return None;
    }
    let name = String::from_utf8_lossy(&bytes[name_start..j]).into_owned();
    Some((name, (j + 3) - i))
}

fn source_line_slice(source: &str, start: usize, len: usize) -> String {
    let end = (start + len).min(source.len());
    String::from_utf8_lossy(&source.as_bytes()[start.min(end)..end]).into_owned()
}
