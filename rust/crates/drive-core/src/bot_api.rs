//! Klien minimal Telegram Bot API (M7e): `getMe`, `getChatMember`,
//! `promoteChatMember` (demote) lewat HTTP/1.1 polos atau HTTPS (rustls).
//! Base URL dari setting `bot_api_base_url` (default
//! `https://api.telegram.org`); server bot lokal (http) didukung penuh.
//! Token hanya transit di path permintaan — tidak pernah di-log.

use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;

/// Batas ukuran respons Bot API yang diterima (byte).
const MAX_RESPONSE_BYTES: usize = 1024 * 1024;
/// Timeout total satu panggilan Bot API.
const CALL_TIMEOUT: Duration = Duration::from_secs(20);

/// Identitas bot hasil `getMe`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BotMe {
    /// Id numerik bot.
    pub id: i64,
    /// Username (tanpa @), bila ada.
    pub username: Option<String>,
    /// Nama depan bot.
    pub first_name: String,
}

/// Error klien Bot API.
#[derive(Debug, thiserror::Error)]
pub enum BotApiError {
    /// Gagal jaringan/TLS/timeout.
    #[error("jaringan Bot API: {0}")]
    Network(String),
    /// Respons API `ok:false`.
    #[error("Bot API {code}: {description}")]
    Api { code: i32, description: String },
    /// Respons tak ter-parse / bentuk tak dikenal.
    #[error("respons Bot API tak valid: {0}")]
    Decode(String),
    /// Base URL tak valid.
    #[error("base URL Bot API tak valid: {0}")]
    InvalidBaseUrl(String),
}

fn net<E: std::fmt::Display>(e: E) -> BotApiError {
    BotApiError::Network(e.to_string())
}

/// Koneksi baca-tulis (polos atau TLS) terobstraksi.
trait ReadWrite: AsyncRead + AsyncWrite {}
impl ReadWrite for TcpStream {}
impl ReadWrite for tokio_rustls::client::TlsStream<TcpStream> {}
type BoxedConn = Box<dyn ReadWrite + Unpin + Send>;

/// Klien Bot API pada satu base URL.
pub struct BotApiClient {
    base_url: String,
    tls_config: Option<Arc<rustls::ClientConfig>>,
}

impl BotApiClient {
    /// Bangun klien; `base_url` seperti `https://api.telegram.org` atau
    /// `http://127.0.0.1:8081` (trailing slash diabaikan).
    pub fn new(base_url: &str) -> Result<Self, BotApiError> {
        let base = base_url.trim_end_matches('/').to_string();
        let tls = if let Some(rest) = base.strip_prefix("https://") {
            if rest.is_empty() || rest.contains(['/', '?', '#', '@']) {
                return Err(BotApiError::InvalidBaseUrl(base));
            }
            let mut roots = rustls::RootCertStore::empty();
            roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
            // Provider ring: tanpa suite post-quantum (cukup untuk Bot
            // API) dan tanpa dependensi build aws-lc/cmake.
            #[allow(deprecated)]
            let provider = Arc::new(rustls::crypto::ring::default_provider());
            let config = rustls::ClientConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .expect("versi protokol TLS valid")
                .with_root_certificates(roots)
                .with_no_client_auth();
            Some(Arc::new(config))
        } else if let Some(rest) = base.strip_prefix("http://") {
            if rest.is_empty() || rest.contains(['/', '?', '#', '@']) {
                return Err(BotApiError::InvalidBaseUrl(base));
            }
            None
        } else {
            return Err(BotApiError::InvalidBaseUrl(base));
        };
        Ok(Self {
            base_url: base,
            tls_config: tls,
        })
    }

    /// `getMe` — validasi token + identitas bot.
    pub async fn get_me(&self, token: &str) -> Result<BotMe, BotApiError> {
        let v = self.request(token, "getMe", "", None).await?;
        parse_bot_me(&v)
    }

    /// `getChatMember` — status keanggotaan bot di satu chat.
    pub async fn get_chat_member_status(
        &self,
        token: &str,
        chat_id: &str,
        user_id: i64,
    ) -> Result<String, BotApiError> {
        let query = format!("chat_id={chat_id}&user_id={user_id}");
        let v = self.request(token, "getChatMember", &query, None).await?;
        let result = v
            .get("result")
            .ok_or_else(|| BotApiError::Decode("getChatMember tanpa result".into()))?;
        result
            .get("status")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| BotApiError::Decode("getChatMember tanpa status".into()))
    }

    /// `promoteChatMember` dengan semua hak admin dikosongkan (demote).
    pub async fn demote_chat_admin(
        &self,
        token: &str,
        chat_id: &str,
        user_id: i64,
    ) -> Result<(), BotApiError> {
        let body = serde_json::json!({
            "chat_id": chat_id,
            "user_id": user_id,
            "is_anonymous": false,
            "can_manage_chat": false,
            "can_change_info": false,
            "can_delete_messages": false,
            "can_invite_users": false,
            "can_restrict_members": false,
            "can_pin_messages": false,
            "can_promote_members": false,
            "can_manage_video_chats": false,
            "can_manage_topics": false,
            "can_post_stories": false,
            "can_edit_stories": false,
            "can_delete_stories": false,
        })
        .to_string();
        self.request(token, "promoteChatMember", "", Some(&body))
            .await?;
        Ok(())
    }

    async fn request(
        &self,
        token: &str,
        method: &str,
        query: &str,
        body: Option<&str>,
    ) -> Result<serde_json::Value, BotApiError> {
        match tokio::time::timeout(CALL_TIMEOUT, self.request_inner(token, method, query, body))
            .await
        {
            Ok(r) => r,
            Err(_) => Err(BotApiError::Network("timeout".into())),
        }
    }

    async fn request_inner(
        &self,
        token: &str,
        method: &str,
        query: &str,
        body: Option<&str>,
    ) -> Result<serde_json::Value, BotApiError> {
        let (host, port, use_tls) = parse_authority(&self.base_url)?;
        let path = if query.is_empty() {
            format!("/bot{token}/{method}")
        } else {
            format!("/bot{token}/{method}?{query}")
        };
        let verb = if body.is_some() { "POST" } else { "GET" };
        let mut req = format!(
            "{verb} {path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\nAccept: application/json\r\n",
            host_header(&host, port, use_tls)
        );
        if let Some(b) = body {
            req.push_str(&format!(
                "Content-Type: application/json\r\nContent-Length: {}\r\n",
                b.len()
            ));
        }
        req.push_str("\r\n");
        if let Some(b) = body {
            req.push_str(b);
        }
        let mut conn = self.connect(&host, port, use_tls).await?;
        conn.write_all(req.as_bytes()).await.map_err(net)?;
        let mut raw = Vec::new();
        conn.read_to_end(&mut raw).await.map_err(net)?;
        if raw.len() > MAX_RESPONSE_BYTES {
            return Err(BotApiError::Decode("respons terlalu besar".into()));
        }
        parse_http_json_response(&raw)
    }

    async fn connect(
        &self,
        host: &str,
        port: u16,
        use_tls: bool,
    ) -> Result<BoxedConn, BotApiError> {
        let tcp = TcpStream::connect((host, port)).await.map_err(net)?;
        if !use_tls {
            return Ok(Box::new(tcp));
        }
        let config = self
            .tls_config
            .clone()
            .ok_or_else(|| BotApiError::Network("TLS tak terkonfigurasi".into()))?;
        let server_name = rustls::pki_types::ServerName::try_from(host.to_string())
            .map_err(|e| BotApiError::Network(format!("nama server tak valid: {e}")))?;
        let tls = tokio_rustls::TlsConnector::from(config)
            .connect(server_name, tcp)
            .await
            .map_err(net)?;
        Ok(Box::new(tls))
    }
}

/// Parse hasil `getMe` dari nilai JSON `result`.
fn parse_bot_me(v: &serde_json::Value) -> Result<BotMe, BotApiError> {
    let result = v
        .get("result")
        .ok_or_else(|| BotApiError::Decode("getMe tanpa result".into()))?;
    let id = result
        .get("id")
        .and_then(serde_json::Value::as_i64)
        .ok_or_else(|| BotApiError::Decode("getMe tanpa id".into()))?;
    let is_bot = result
        .get("is_bot")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    if !is_bot {
        return Err(BotApiError::Decode("akun bukan bot".into()));
    }
    Ok(BotMe {
        id,
        username: result
            .get("username")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string),
        first_name: result
            .get("first_name")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_string(),
    })
}

/// Pisah (host, port, tls) dari base URL yang sudah divalidasi `new`.
fn parse_authority(base_url: &str) -> Result<(String, u16, bool), BotApiError> {
    if let Some(rest) = base_url.strip_prefix("https://") {
        Ok(split_host_port(rest, 443, true))
    } else if let Some(rest) = base_url.strip_prefix("http://") {
        Ok(split_host_port(rest, 80, false))
    } else {
        Err(BotApiError::InvalidBaseUrl(base_url.to_string()))
    }
}

fn split_host_port(authority: &str, default_port: u16, tls: bool) -> (String, u16, bool) {
    match authority.rsplit_once(':') {
        Some((host, port)) if !host.is_empty() => match port.parse::<u16>() {
            Ok(p) => (host.to_string(), p, tls),
            Err(_) => (authority.to_string(), default_port, tls),
        },
        _ => (authority.to_string(), default_port, tls),
    }
}

fn host_header(host: &str, port: u16, tls: bool) -> String {
    let default_port = if tls { 443 } else { 80 };
    if port == default_port {
        host.to_string()
    } else {
        format!("{host}:{port}")
    }
}

/// Parse respons HTTP mentah (header + body) menjadi nilai JSON Bot API,
/// termasuk dechunk bila `Transfer-Encoding: chunked`.
fn parse_http_json_response(raw: &[u8]) -> Result<serde_json::Value, BotApiError> {
    let text = String::from_utf8_lossy(raw);
    let Some(split) = text.find("\r\n\r\n") else {
        return Err(BotApiError::Decode("respons HTTP tak valid".into()));
    };
    let head = &text[..split];
    let body_bytes = &raw[split + 4..];
    let body_owned;
    let body: &[u8] = if head
        .lines()
        .any(|l| l.to_ascii_lowercase().starts_with("transfer-encoding:"))
        && head.to_ascii_lowercase().contains("chunked")
    {
        body_owned = dechunk(body_bytes);
        &body_owned
    } else {
        body_bytes
    };
    let body_text = String::from_utf8_lossy(body);
    let v: serde_json::Value = serde_json::from_str(body_text.trim())
        .map_err(|e| BotApiError::Decode(format!("JSON: {e}")))?;
    match v.get("ok").and_then(serde_json::Value::as_bool) {
        Some(true) => Ok(v),
        Some(false) => Err(BotApiError::Api {
            code: v
                .get("error_code")
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0) as i32,
            description: v
                .get("description")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("error")
                .to_string(),
        }),
        None => Err(BotApiError::Decode("JSON tanpa field ok".into())),
    }
}

/// Decode transfer-encoding chunked sederhana (ukuran hex per baris).
fn dechunk(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < data.len() {
        let Some(nl) = data[pos..].iter().position(|&b| b == b'\n') else {
            break;
        };
        let size_line = String::from_utf8_lossy(&data[pos..pos + nl]);
        let size_str = size_line.trim().split(';').next().unwrap_or("0");
        let Ok(size) = usize::from_str_radix(size_str, 16) else {
            break;
        };
        pos += nl + 1;
        if size == 0 {
            break;
        }
        let end = (pos + size).min(data.len());
        out.extend_from_slice(&data[pos..end]);
        pos = end;
        // Lewati CRLF setelah chunk.
        if data.get(pos) == Some(&b'\r') {
            pos += 1;
        }
        if data.get(pos) == Some(&b'\n') {
            pos += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_me_ok() {
        let v: serde_json::Value = serde_json::from_str(
            r#"{"ok":true,"result":{"id":42,"is_bot":true,"first_name":"Penyimpan","username":"simpan_bot"}}"#,
        )
        .expect("json");
        let me = parse_bot_me(&v).expect("me");
        assert_eq!(me.id, 42);
        assert_eq!(me.username.as_deref(), Some("simpan_bot"));
        assert_eq!(me.first_name, "Penyimpan");
    }

    #[test]
    fn authority_dan_host_header() {
        assert_eq!(
            parse_authority("https://api.telegram.org").expect("a"),
            ("api.telegram.org".to_string(), 443, true)
        );
        assert_eq!(
            parse_authority("http://127.0.0.1:8081").expect("a"),
            ("127.0.0.1".to_string(), 8081, false)
        );
        assert_eq!(
            host_header("api.telegram.org", 443, true),
            "api.telegram.org"
        );
        assert_eq!(host_header("127.0.0.1", 8081, false), "127.0.0.1:8081");
        assert!(matches!(
            BotApiClient::new("ftp://x"),
            Err(BotApiError::InvalidBaseUrl(_))
        ));
    }

    #[test]
    fn dechunk_dan_respons_api_error() {
        let chunked: &[u8] = b"5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n";
        assert_eq!(dechunk(chunked), b"hello world");
        let raw: &[u8] = b"HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nContent-Length: 55\r\n\r\n{\"ok\":false,\"error_code\":401,\"description\":\"Unauthorized\"}";
        match parse_http_json_response(raw) {
            Err(BotApiError::Api { code, description }) => {
                assert_eq!(code, 401);
                assert_eq!(description, "Unauthorized");
            }
            other => panic!("tak disangka: {other:?}"),
        }
    }
}
