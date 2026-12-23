//! Klien HTTP/1.1 clean-room (§16.1): probe HEAD vs GET-Range, status,
//! Content-Length/Content-Range, ETag/Last-Modified, redirect terbatas.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use crate::error::DownloadError;
use crate::retry::{FailureKind, classify_status};

/// Batas redirect (§16.1).
pub const MAX_REDIRECTS: usize = 5;
/// Timeout baca/tulis (ms).
pub const IO_TIMEOUT_MS: u64 = 30_000;
/// Batas ukuran header respons (anti memory bomb).
pub const MAX_RESPONSE_HEAD_BYTES: usize = 64 * 1024;

/// Hasil probe sumber.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeResult {
    /// Ukuran total konten (bila diketahui).
    pub total_bytes: Option<u64>,
    /// Server mendukung Range.
    pub supports_range: bool,
    /// ETag (validator utama).
    pub etag: Option<String>,
    /// Last-Modified (validator cadangan).
    pub last_modified: Option<String>,
    /// Content-Disposition mentah (bila ada).
    pub content_disposition: Option<String>,
    /// Apakah probe memakai HEAD (bila tidak, GET-Range dipakai).
    pub used_head: bool,
}

/// Satu request HTTP mentah ke host:port (tanpa TLS di modul ini — TLS
/// ditangani pemanggil via stream hasil [`connect`] yang sudah di-wrap).
pub struct ResponseHead {
    /// Status code.
    pub status: u16,
    /// Header lowercase → nilai.
    pub headers: Vec<(String, String)>,
    /// Apakah body ada (Content-Length / chunked).
    pub body_kind: BodyKind,
}

/// Jenis body respons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyKind {
    /// Panjang diketahui.
    Length(u64),
    /// Chunked transfer encoding.
    Chunked,
    /// Tanpa body (HEAD/204).
    Empty,
    /// Sampai tutup koneksi.
    UntilClose,
}

impl ResponseHead {
    /// Ambil header (sudah lowercase).
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

/// URL sederhana (http saja di modul ini; https lewat `connect_tls` pemanggil).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpUrl {
    /// Host.
    pub host: String,
    /// Port.
    pub port: u16,
    /// Path + query.
    pub path: String,
    /// Pakai TLS.
    pub tls: bool,
}

/// Parse URL `http(s)://host[:port]/path` tanpa dep url.
pub fn parse_url(raw: &str) -> Result<HttpUrl, DownloadError> {
    let raw = raw.trim();
    let (scheme, rest) = if let Some(r) = raw.strip_prefix("https://") {
        ("https", r)
    } else if let Some(r) = raw.strip_prefix("http://") {
        ("http", r)
    } else {
        return Err(DownloadError::InvalidUrl(format!(
            "skema tak dikenal: {raw}"
        )));
    };
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    if authority.is_empty() {
        return Err(DownloadError::InvalidUrl("host kosong".into()));
    }
    let (host, port) = if let Some(p) = authority.rsplit_once(':') {
        let port: u16 = p
            .1
            .parse()
            .map_err(|_| DownloadError::InvalidUrl(format!("port tak sah: {}", p.1)))?;
        (p.0.to_string(), port)
    } else {
        (
            authority.to_string(),
            if scheme == "https" { 443 } else { 80 },
        )
    };
    if host.contains(' ') || path.contains(' ') {
        return Err(DownloadError::InvalidUrl("karakter spasi di URL".into()));
    }
    Ok(HttpUrl {
        host,
        port,
        path: path.to_string(),
        tls: scheme == "https",
    })
}

/// Tulis request + baca header respons (stream mentah).
pub fn write_request<S: Write + Read>(
    stream: &mut S,
    method: &str,
    path: &str,
    host: &str,
    extra: &str,
) -> Result<ResponseHead, DownloadError> {
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nUser-Agent: telrus-drive/0.1\r\n{extra}\r\n"
    );
    stream.write_all(req.as_bytes())?;
    stream.flush()?;
    read_response_head(stream)
}

/// Baca baris status + header (batas MAX_RESPONSE_HEAD_BYTES).
pub fn read_response_head<S: Read>(stream: &mut S) -> Result<ResponseHead, DownloadError> {
    let mut buf = Vec::new();
    let mut byte = [0u8; 1];
    while buf.len() < MAX_RESPONSE_HEAD_BYTES {
        let n = stream.read(&mut byte)?;
        if n == 0 {
            break;
        }
        buf.push(byte[0]);
        if buf.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    if buf.len() >= MAX_RESPONSE_HEAD_BYTES {
        return Err(DownloadError::Io("header respons terlalu besar".into()));
    }
    let text = String::from_utf8_lossy(&buf);
    let mut lines = text.split("\r\n");
    let status_line = lines.next().unwrap_or("");
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| DownloadError::Io(format!("status line rusak: {status_line}")))?;
    let mut headers = Vec::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
        }
    }
    let head = ResponseHead {
        status,
        headers,
        body_kind: BodyKind::Empty,
    };
    let body_kind = if head.header("content-length").is_some() {
        BodyKind::Length(
            head.header("content-length")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0),
        )
    } else if head
        .header("transfer-encoding")
        .map(|v| v.contains("chunked"))
        == Some(true)
    {
        BodyKind::Chunked
    } else {
        BodyKind::UntilClose
    };
    Ok(ResponseHead {
        status,
        headers: head.headers,
        body_kind,
    })
}

/// Koneksi TCP polos (http).
pub fn connect(host: &str, port: u16) -> Result<TcpStream, DownloadError> {
    let s = TcpStream::connect((host, port))?;
    s.set_read_timeout(Some(Duration::from_millis(IO_TIMEOUT_MS)))?;
    s.set_write_timeout(Some(Duration::from_millis(IO_TIMEOUT_MS)))?;
    Ok(s)
}

/// Probe §16.1: coba HEAD dulu; server menolak HEAD tapi mendukung GET-Range
/// → fallback `GET Range: bytes=0-0` (bukti range via Content-Range).
pub fn probe(url: &HttpUrl) -> Result<ProbeResult, DownloadError> {
    probe_depth(url, 0)
}

fn probe_depth(url: &HttpUrl, depth: usize) -> Result<ProbeResult, DownloadError> {
    if depth > MAX_REDIRECTS {
        return Err(DownloadError::Io("terlalu banyak redirect".into()));
    }
    let mut stream = connect(&url.host, url.port)?;
    let host_hdr = format_host(url);
    // 1) HEAD.
    let head = write_request(&mut stream, "HEAD", &url.path, &host_hdr, "")?;
    if head.status == 405 || head.status == 501 {
        drop(stream);
        return probe_via_get_range(url, depth);
    }
    if let Some(r) = redirect(&head, url)? {
        return probe_depth(&r, depth + 1);
    }
    if classify_status(head.status) == FailureKind::Permanent && head.status != 200 {
        return Err(DownloadError::NotFound(head.status));
    }
    let supports_range = head
        .header("accept-ranges")
        .map(|v| v.contains("bytes"))
        .unwrap_or(false);
    Ok(ProbeResult {
        total_bytes: head.header("content-length").and_then(|v| v.parse().ok()),
        supports_range,
        etag: head.header("etag").map(str::to_string),
        last_modified: head.header("last-modified").map(str::to_string),
        content_disposition: head.header("content-disposition").map(str::to_string),
        used_head: true,
    })
}

/// Fallback: GET dengan Range 0-0 → ukuran dari Content-Range `a-b/total`.
fn probe_via_get_range(url: &HttpUrl, depth: usize) -> Result<ProbeResult, DownloadError> {
    if depth > MAX_REDIRECTS {
        return Err(DownloadError::Io("terlalu banyak redirect".into()));
    }
    let mut stream = connect(&url.host, url.port)?;
    let host_hdr = format_host(url);
    let head = write_request(
        &mut stream,
        "GET",
        &url.path,
        &host_hdr,
        "Range: bytes=0-0\r\n",
    )?;
    if let Some(r) = redirect(&head, url)? {
        return probe_depth(&r, depth + 1);
    }
    if head.status != 200 && head.status != 206 {
        return Err(DownloadError::NotFound(head.status));
    }
    // Buang 1 byte body (bila ada) agar koneksi tidak menggantung.
    let mut sink = [0u8; 4];
    let _ = stream.read(&mut sink);
    let total = head
        .header("content-range")
        .and_then(|v| v.rsplit_once('/').and_then(|(_, t)| t.parse().ok()));
    let supports_range = head.status == 206
        || head
            .header("accept-ranges")
            .map(|v| v.contains("bytes"))
            .unwrap_or(false);
    Ok(ProbeResult {
        total_bytes: total,
        supports_range,
        etag: head.header("etag").map(str::to_string),
        last_modified: head.header("last-modified").map(str::to_string),
        content_disposition: head.header("content-disposition").map(str::to_string),
        used_head: false,
    })
}

/// Ambil rentang [start, end] inklusif via GET Range (206/200).
pub fn fetch_range(
    url: &HttpUrl,
    start: u64,
    end_inclusive: u64,
) -> Result<Vec<u8>, DownloadError> {
    let mut stream = connect(&url.host, url.port)?;
    let host_hdr = format_host(url);
    let head = write_request(
        &mut stream,
        "GET",
        &url.path,
        &host_hdr,
        &format!("Range: bytes={start}-{end_inclusive}\r\n"),
    )?;
    if head.status != 206 && head.status != 200 {
        return Err(DownloadError::NotFound(head.status));
    }
    let want = match head.body_kind {
        BodyKind::Length(n) => n,
        BodyKind::Empty => 0,
        BodyKind::Chunked | BodyKind::UntilClose => end_inclusive - start + 1,
    };
    let mut body = vec![0u8; want as usize];
    let mut got = 0;
    while got < want as usize {
        let n = stream.read(&mut body[got..])?;
        if n == 0 {
            break;
        }
        got += n;
    }
    body.truncate(got);
    if head.status == 206 && body.len() as u64 != want && want > 0 {
        // 206 wajib memberi persis rentang diminta (bila server jujur).
        if body.len() as u64 != want {
            return Err(DownloadError::Io(format!(
                "body 206 pendek: {} != {want}",
                body.len()
            )));
        }
    }
    Ok(body)
}

/// Ikuti redirect maks MAX_REDIRECTS (path absolut relatif sederhana).
fn redirect(head: &ResponseHead, url: &HttpUrl) -> Result<Option<HttpUrl>, DownloadError> {
    if !(300..400).contains(&head.status) {
        return Ok(None);
    }
    let loc = head
        .header("location")
        .ok_or_else(|| DownloadError::Io("redirect tanpa Location".into()))?;
    if loc.starts_with("http://") || loc.starts_with("https://") {
        return Ok(Some(parse_url(loc)?));
    }
    // Relatif absolut-path.
    if loc.starts_with('/') {
        return Ok(Some(HttpUrl {
            path: loc.to_string(),
            ..url.clone()
        }));
    }
    Err(DownloadError::InvalidUrl(format!(
        "Location tak dikenal: {loc}"
    )))
}

fn format_host(url: &HttpUrl) -> String {
    if (url.tls && url.port == 443) || (!url.tls && url.port == 80) {
        url.host.clone()
    } else {
        format!("{}:{}", url.host, url.port)
    }
}

/// Hitung jumlah redirect maks yang diizinkan (dipakai pemanggil loop).
#[must_use]
pub fn max_redirects() -> usize {
    MAX_REDIRECTS
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parse URL dasar.
    #[test]
    fn parse_url_dasar() {
        let u = parse_url("http://example.com/a/b?c=1").expect("ok");
        assert_eq!(u.host, "example.com");
        assert_eq!(u.port, 80);
        assert_eq!(u.path, "/a/b?c=1");
        assert!(!u.tls);
        let u = parse_url("https://h:8443/x").expect("ok");
        assert_eq!(u.port, 8443);
        assert!(u.tls);
        assert!(parse_url("ftp://x").is_err());
        assert!(parse_url("http://").is_err());
        assert!(parse_url("http://has space/").is_err());
    }
}
