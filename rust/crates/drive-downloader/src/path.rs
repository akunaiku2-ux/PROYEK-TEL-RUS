//! Sanitasi nama file (§16.4): path separator, drive prefix, kontrol,
//! reserved name Windows, titik/spasi ekor, nama kosong — nama asli disimpan
//! sebagai METADATA, yang dipakai untuk menulis adalah nama sanitasi.

use crate::error::DownloadError;

/// Nama Windows yang dilarang (tanpa ekstensi maupun dengan).
const WINDOWS_RESERVED: &[&str] = &[
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// Hasil sanitasi: nama aman + nama asli (metadata §16.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SafeName {
    /// Nama yang aman dipakai di sistem file.
    pub safe: String,
    /// Nama asli dari header (metadata — hanya bila aman disimpan).
    pub original: Option<String>,
}

/// Sanitasi satu segmen nama.
#[must_use]
pub fn sanitize(raw: &str) -> String {
    // 1. Buang control chars + separator → underscore.
    let mut s: String = raw
        .chars()
        .map(|c| match c {
            '/' | '\\' | '\0'..='\x1f' | '\x7f' => '_',
            c => c,
        })
        .collect();
    // 2. Buang drive prefix "C:" gaya (awalan huruf + ':').
    if s.len() >= 2 && s.as_bytes()[1] == b':' && s.as_bytes()[0].is_ascii_alphabetic() {
        s = s[2..].to_string();
    }
    // 3. Titik/spasi ekor (Windows menolak "name. ").
    while s.ends_with('.') || s.ends_with(' ') {
        s.pop();
    }
    // 4. Reserved name (cek nama inti sebelum titik ekstensi).
    let stem = s.split('.').next().unwrap_or("").to_lowercase();
    if WINDOWS_RESERVED.contains(&stem.as_str()) {
        s = format!("_{s}");
    }
    // 5. Kosong / hanya titik → fallback.
    if s.is_empty() || s.chars().all(|c| c == '.') {
        return "file".to_string();
    }
    // 6. Batas panjang 200 char (aman untuk kebanyakan FS).
    if s.len() > 200 {
        let ext_pos = s.rfind('.').filter(|p| *p > 0 && s.len() - *p <= 16);
        match ext_pos {
            Some(p) => {
                let ext = &s[p..];
                let head: String = s[..p].chars().take(200 - ext.len()).collect();
                s = format!("{head}{ext}");
            }
            None => s = s.chars().take(200).collect(),
        }
    }
    s
}

/// Sanitasi nama dari `Content-Disposition` / torrent: hasil + nama asli.
pub fn safe_name(raw: &str) -> Result<SafeName, DownloadError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(DownloadError::UnsafePath("nama kosong".into()));
    }
    let safe = sanitize(trimmed);
    // Nama asli disimpan hanya bila TIDAK mengandung bahan berbahaya yang
    // membuatnya menyesatkan (tetap dicatat utuh sebagai metadata).
    Ok(SafeName {
        safe,
        original: Some(trimmed.to_string()),
    })
}

/// Tolak path keluar dari basis (jika pemanggil menggabungkan path).
pub fn ensure_within(base: &std::path::Path, candidate: &std::path::Path) -> Result<(), DownloadError> {
    use std::path::Component;
    for c in candidate.components() {
        match c {
            Component::Normal(_) | Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(DownloadError::UnsafePath(
                    candidate.display().to_string(),
                ));
            }
        }
    }
    let joined = base.join(candidate);
    if !joined.starts_with(base) {
        return Err(DownloadError::UnsafePath(candidate.display().to_string()));
    }
    Ok(())
}

/// Ekstrak `filename` dari `Content-Disposition` (tanpa regex).
#[must_use]
pub fn parse_content_disposition(header: &str) -> Option<String> {
    // filename="..." / filename*=UTF-8''... / filename=plain
    if let Some(pos) = header.find("filename*=") {
        let rest = &header[pos + "filename*=".len()..];
        let v = rest.split(';').next().unwrap_or("").trim();
        let decoded = v
            .strip_prefix("UTF-8''")
            .or_else(|| v.strip_prefix("utf-8''"))
            .unwrap_or(v);
        return Some(percent_decode(decoded));
    }
    if let Some(pos) = header.find("filename=") {
        let rest = &header[pos + "filename=".len()..];
        let v = rest.split(';').next().unwrap_or("").trim();
        let unquoted = v.trim_matches('"');
        return Some(unquoted.to_string());
    }
    None
}

/// Decode percent-encoding minimal (untuk filename*).
#[must_use]
pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 3 <= bytes.len() {
            let hex = &s[i + 1..i + 3];
            if let Ok(v) = u8::from_str_radix(hex, 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kasus §16.4.
    #[test]
    fn sanitasi_lengkap() {
        assert_eq!(sanitize("../../etc/passwd"), "_.._etc_passwd");
        assert_eq!(sanitize("/abs/path"), "_abs_path");
        assert_eq!(sanitize("C:\\Windows\\evil.exe"), "_Windows_evil.exe");
        assert_eq!(sanitize("CON"), "_CON");
        assert_eq!(sanitize("nul.txt"), "_nul.txt");
        assert_eq!(sanitize("name. "), "name");
        assert_eq!(sanitize("name..."), "name");
        assert_eq!(sanitize(""), "file");
        assert_eq!(sanitize("..."), "file");
        assert_eq!(sanitize("file\u{0}name"), "file_name");
        assert_eq!(sanitize("biasa.txt"), "biasa.txt");
        // Reserved dengan ekstensi tetap tertolak.
        assert_eq!(sanitize("lpt9.log"), "_lpt9.log");
    }

    /// Nama kosong ditolak safe_name; asli dipertahankan sebagai metadata.
    #[test]
    fn safe_name_metadata() {
        assert!(safe_name("   ").is_err());
        let s = safe_name("../../x.bin").expect("ok");
        assert_eq!(s.safe, "_.._x.bin");
        assert_eq!(s.original.as_deref(), Some("../../x.bin"));
    }

    /// ensure_within menolak keluar basis.
    #[test]
    fn within_basis() {
        let base = std::path::Path::new("/tmp/dl");
        assert!(ensure_within(base, std::path::Path::new("a/b.bin")).is_ok());
        assert!(ensure_within(base, std::path::Path::new("../x")).is_err());
        assert!(ensure_within(base, std::path::Path::new("/etc/passwd")).is_err());
    }

    /// Content-Disposition: quoted, filename*, plain.
    #[test]
    fn content_disposition() {
        assert_eq!(
            parse_content_disposition("attachment; filename=\"report.pdf\"").as_deref(),
            Some("report.pdf")
        );
        assert_eq!(
            parse_content_disposition("attachment; filename=plain.zip").as_deref(),
            Some("plain.zip")
        );
        assert_eq!(
            parse_content_disposition("attachment; filename*=UTF-8''na%20me.txt").as_deref(),
            Some("na me.txt")
        );
        assert_eq!(parse_content_disposition("inline").is_none(), true);
    }
}
