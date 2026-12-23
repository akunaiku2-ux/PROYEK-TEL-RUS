//! Server HTTP/1.1 loopback (§15.1, §15.4): HANYA `127.0.0.1:0`, maks 3
//! koneksi stream, token 403 tanpa membocorkan token, BrokenPipe = putus
//! klien (bukan fatal).

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::error::StreamError;
use crate::range::{RangeResult, content_range, parse_range};
use crate::source::ByteSource;
use crate::token::{DEFAULT_TTL, TokenRegistry};

/// Batas koneksi stream konkuren (§15.4).
pub const MAX_CONCURRENT_STREAMS: usize = 3;
/// Batas panjang baris request (anti abuse §15.4).
pub const MAX_REQUEST_HEAD_BYTES: usize = 8 * 1024;

struct Shared {
    tokens: TokenRegistry,
    sources: HashMap<String, Box<dyn ByteSource + Send>>,
    active: usize,
}

/// Server stream loopback.
pub struct StreamServer {
    listener: TcpListener,
    shared: Arc<Mutex<Shared>>,
}

/// Debug aman: hanya alamat — TIDAK pernah menampilkan token (§15.5).
impl std::fmt::Debug for StreamServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StreamServer")
            .field("addr", &self.local_addr())
            .finish_non_exhaustive()
    }
}

impl StreamServer {
    /// Bind `127.0.0.1:0` (port ephemeral) — `0.0.0.0` DITOLAK §15.1.
    pub fn bind() -> Result<Self, StreamError> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let addr = listener.local_addr()?;
        if !is_loopback(addr) {
            return Err(StreamError::NotLoopback(addr.to_string()));
        }
        Ok(Self {
            listener,
            shared: Arc::new(Mutex::new(Shared {
                tokens: TokenRegistry::new(),
                sources: HashMap::new(),
                active: 0,
            })),
        })
    }

    /// Alamat lokal (tes membuat URL).
    #[must_use]
    pub fn local_addr(&self) -> SocketAddr {
        self.listener
            .local_addr()
            .unwrap_or(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
    }

    /// Daftarkan sumber byte untuk `object_id`.
    pub fn register_source(
        &self,
        object_id: &str,
        source: Box<dyn ByteSource + Send>,
    ) -> Result<(), StreamError> {
        self.shared
            .lock()
            .map_err(|_| StreamError::Io("lock rusak".into()))?
            .sources
            .insert(object_id.to_string(), source);
        Ok(())
    }

    /// Terbitkan token 32-hex TTL default untuk object.
    pub fn issue_token(&self, object_id: &str) -> Result<String, StreamError> {
        self.issue_token_with_ttl(object_id, DEFAULT_TTL)
    }

    /// Terbitkan token dengan TTL khusus.
    pub fn issue_token_with_ttl(
        &self,
        object_id: &str,
        ttl: Duration,
    ) -> Result<String, StreamError> {
        let mut g = self
            .shared
            .lock()
            .map_err(|_| StreamError::Io("lock rusak".into()))?;
        g.tokens.issue(object_id, ttl, Instant::now())
    }

    /// Cabut token (revocation §15.5).
    pub fn revoke_token(&self, token: &str) -> bool {
        self.shared
            .lock()
            .map(|mut g| g.tokens.revoke(token))
            .unwrap_or(false)
    }

    /// Terima koneksi SATU (untuk tes deterministik) — `Ok(false)` bila
    /// server ditutup.
    pub fn serve_one(&self) -> Result<bool, StreamError> {
        let (stream, _peer) = match self.listener.accept() {
            Ok(x) => x,
            Err(e) if e.kind() == std::io::ErrorKind::ConnectionAborted => return Ok(true),
            Err(e) => return Err(e.into()),
        };
        let active_now = {
            let mut g = self
                .shared
                .lock()
                .map_err(|_| StreamError::Io("lock rusak".into()))?;
            if g.active >= MAX_CONCURRENT_STREAMS {
                // Tolak dengan 503 — tetap layani response yang benar.
                let mut s = stream;
                let _ = s.write_all(
                    b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
                return Ok(true);
            }
            g.active += 1;
            g.active
        };
        let _ = active_now;
        let result = self.handle(stream);
        if let Ok(mut g) = self.shared.lock() {
            g.active = g.active.saturating_sub(1);
        }
        // Klien putus BUKAN error server (§15.4).
        match result {
            Err(StreamError::ClientDisconnected) => Ok(true),
            other => other.map(|_| true),
        }
    }

    /// Loop terus sampai listener mati (thread server).
    pub fn run(&self) -> Result<(), StreamError> {
        loop {
            if !self.serve_one()? {
                return Ok(());
            }
        }
    }

    fn handle(&self, stream: TcpStream) -> Result<(), StreamError> {
        stream.set_nodelay(true).ok();
        let mut reader = BufReader::new(stream.try_clone()?);
        // Baca baris pertama + header (batas ketat).
        let mut head = Vec::new();
        loop {
            let mut line = Vec::new();
            let n = reader.read_until(b'\n', &mut line)?;
            if n == 0 {
                return Ok(()); // klien menutup tanpa request
            }
            head.extend_from_slice(&line);
            if head.len() > MAX_REQUEST_HEAD_BYTES {
                return self.write_status(reader.get_ref(), 416, 0, None, "");
            }
            if line == b"\r\n" || line == b"\n" {
                break;
            }
        }
        let head_str = String::from_utf8_lossy(&head).to_string();
        let mut lines = head_str.split("\r\n");
        let request_line = lines.next().unwrap_or_default().to_string();
        let parts: Vec<&str> = request_line.split_whitespace().collect();
        let (method, path) = match (parts.first().copied(), parts.get(1).copied()) {
            (Some(m), Some(p)) => (m.to_string(), p.to_string()),
            _ => return self.write_status(reader.get_ref(), 400, 0, None, ""),
        };
        if method != "GET" && method != "HEAD" {
            return self.write_status(reader.get_ref(), 405, 0, None, "");
        }
        // Header Range (multi-baris).
        let mut range_header: Option<String> = None;
        for line in lines {
            if let Some(v) = line.strip_prefix("Range:") {
                range_header = Some(v.trim().to_string());
            } else if let Some(v) = line.strip_prefix("range:") {
                range_header = Some(v.trim().to_string());
            }
        }

        // Path: /<token>/<object-id>
        let mut segs = path.trim_start_matches('/').split('/');
        let token = segs.next().unwrap_or_default().to_string();
        let object_id = segs.next().unwrap_or_default().to_string();
        if token.is_empty() || object_id.is_empty() || segs.next().is_some() {
            return self.write_status(reader.get_ref(), 404, 0, None, "");
        }

        // Validasi token → 403 (TANPA token di body/log).
        let (total, mut source_boxed): (u64, Option<Box<dyn ByteSource + Send>>) = {
            let mut g = self
                .shared
                .lock()
                .map_err(|_| StreamError::Io("lock rusak".into()))?;
            if g.tokens.verify(&token, &object_id, Instant::now()).is_err() {
                drop(g);
                return self.write_status(reader.get_ref(), 403, 0, None, "");
            }
            match g.sources.remove(&object_id) {
                Some(src) => (src.plain_len(), Some(src)),
                None => {
                    drop(g);
                    return self.write_status(reader.get_ref(), 404, 0, None, "");
                }
            }
        };

        // Range → status/len.
        let (status, start, len) = match range_header.as_deref() {
            None => (200u16, 0u64, total),
            Some(h) => match parse_range(h, total) {
                RangeResult::Partial { start, len } => (206, start, len),
                RangeResult::Full | RangeResult::MultipleIgnored => (200, 0, total),
                RangeResult::Unsatisfiable | RangeResult::Malformed => {
                    // Kembalikan sumber dulu sebelum menulis 416.
                    if let Some(src) = source_boxed.take() {
                        self.return_source(object_id, src)?;
                    }
                    return self.write_status(reader.get_ref(), 416, 0, None, "");
                }
            },
        };

        // Susun body (baca dari sumber).
        let mut body = vec![0u8; len as usize];
        let mut src = source_boxed.take();
        if let Some(s) = src.as_mut() {
            let got = s.read_at(start, &mut body)?;
            body.truncate(got);
        }
        // Kembalikan sumber ke registry (dipakai request berikutnya).
        if let Some(s) = src.take() {
            self.return_source(object_id, s)?;
        }

        // Tulis response.
        let mut w: &TcpStream = reader.get_ref();
        let reason = match status {
            200 => "OK",
            206 => "Partial Content",
            _ => "OK",
        };
        let mut head_out = format!(
            "HTTP/1.1 {status} {reason}\r\nContent-Length: {}\r\nContent-Type: application/octet-stream\r\nAccept-Ranges: bytes\r\nCache-Control: no-store\r\nConnection: close\r\n",
            body.len()
        );
        if status == 206 {
            head_out.push_str(&format!(
                "Content-Range: {}\r\n",
                content_range(start, len, total)
            ));
        }
        head_out.push_str("\r\n");
        w.write_all(head_out.as_bytes())?;
        if method != "HEAD" {
            w.write_all(&body)?;
        }
        w.flush()?;
        Ok(())
    }

    fn return_source(
        &self,
        object_id: String,
        source: Box<dyn ByteSource + Send>,
    ) -> Result<(), StreamError> {
        self.shared
            .lock()
            .map_err(|_| StreamError::Io("lock rusak".into()))?
            .sources
            .insert(object_id, source);
        Ok(())
    }

    fn write_status(
        &self,
        stream: &TcpStream,
        status: u16,
        _unused: usize,
        _content_range: Option<String>,
        _body: &str,
    ) -> Result<(), StreamError> {
        let reason = match status {
            200 => "OK",
            400 => "Bad Request",
            403 => "Forbidden",
            404 => "Not Found",
            405 => "Method Not Allowed",
            416 => "Range Not Satisfiable",
            503 => "Service Unavailable",
            _ => "Error",
        };
        // Body kosong — TANPA memuat token apa pun (§15.5).
        let resp = format!(
            "HTTP/1.1 {status} {reason}\r\nContent-Length: 0\r\nAccept-Ranges: bytes\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
        );
        let mut w: &TcpStream = stream;
        w.write_all(resp.as_bytes())?;
        w.flush()?;
        Ok(())
    }
}

fn is_loopback(addr: SocketAddr) -> bool {
    match addr {
        SocketAddr::V4(v4) => v4.ip().is_loopback(),
        SocketAddr::V6(v6) => v6.ip().is_loopback(),
    }
}

/// Klasifikasi BrokenPipe untuk pemanggil (§15.4).
#[must_use]
pub fn is_client_disconnect(e: &StreamError) -> bool {
    matches!(e, StreamError::ClientDisconnected)
}
