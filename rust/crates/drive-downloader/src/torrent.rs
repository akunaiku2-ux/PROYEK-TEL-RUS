//! BitTorrent (§16.5–§16.6): parse `magnet:` + `.torrent` (bencode) dengan
//! anti path-traversal, seleksi file, kebijakan seeding — engine sesungguhnya
//! **librqbit 9.1.0** (`default-features = false` — tanpa WebUI/JS/HTTP-API).

use std::path::{Path, PathBuf};

use crate::error::DownloadError;
use crate::path::sanitize;

/// Batas ukuran `.torrent` yang diterima (meta biasanya < 1 MiB).
pub const MAX_TORRENT_BYTES: usize = 4 * 1024 * 1024;

/// Hasil parse magnet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MagnetInfo {
    /// info-hash SHA-1 sebagai hex40 lowercase.
    pub info_hash_hex: String,
    /// `dn` (display name) bila ada.
    pub display_name: Option<String>,
    /// Tracker `tr=` berurutan.
    pub trackers: Vec<String>,
}

/// Satu file dalam torrent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TorrentFile {
    /// Path relatif hasil sanitasi (aman ditulis).
    pub path: String,
    /// Path asli dari torrent (metadata).
    pub original_path: String,
    /// Panjang file.
    pub length: u64,
}

/// Metadata `.torrent` yang sudah divalidasi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TorrentMeta {
    /// info-hash hex40 (SHA-1 dari dictionary `info` mentah).
    pub info_hash_hex: String,
    /// Nama torrent (sanitasi).
    pub name: String,
    /// Daftar file (path aman + asli).
    pub files: Vec<TorrentFile>,
    /// Tracker announce bila ada.
    pub announce: Option<String>,
}

/// Parse `magnet:?xt=urn:btih:<40-hex|32-base32>&dn=...&tr=...`.
pub fn parse_magnet(raw: &str) -> Result<MagnetInfo, DownloadError> {
    let raw = raw.trim();
    let Some(q) = raw.strip_prefix("magnet:?") else {
        return Err(DownloadError::InvalidUrl("bukan magnet URI".into()));
    };
    let mut info_hash_hex: Option<String> = None;
    let mut display_name = None;
    let mut trackers = Vec::new();
    for pair in q.split('&') {
        let Some((k, v)) = pair.split_once('=') else {
            continue;
        };
        let v = percent_decode_simple(v);
        match k {
            "xt" => {
                if let Some(h) = v.strip_prefix("urn:btih:") {
                    info_hash_hex = Some(normalize_btih(h)?);
                }
            }
            "dn" => display_name = Some(v),
            "tr" => {
                if !v.is_empty() {
                    trackers.push(v);
                }
            }
            _ => {}
        }
    }
    let info_hash_hex = info_hash_hex
        .ok_or_else(|| DownloadError::InvalidUrl("magnet tanpa xt=urn:btih:".into()))?;
    Ok(MagnetInfo {
        info_hash_hex,
        display_name,
        trackers,
    })
}

/// Normalisasi btih: hex40 → lowercase; base32 32-char → hex40.
fn normalize_btih(h: &str) -> Result<String, DownloadError> {
    if h.len() == 40 && h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Ok(h.to_ascii_lowercase());
    }
    if h.len() == 32 && h.bytes().all(|b| matches!(b, b'A'..=b'Z' | b'2'..=b'7')) {
        // Base32 (RFC 4648) manual → 20 byte.
        let mut bits: u32 = 0;
        let mut nbits = 0u32;
        let mut out = Vec::with_capacity(20);
        for c in h.bytes() {
            let val = match c {
                b'A'..=b'Z' => c - b'A',
                b'2'..=b'7' => c - b'2' + 26,
                _ => return Err(DownloadError::InvalidUrl("btih base32 tak sah".into())),
            };
            bits = (bits << 5) | u32::from(val);
            nbits += 5;
            if nbits >= 8 {
                nbits -= 8;
                out.push(((bits >> nbits) & 0xFF) as u8);
            }
        }
        if out.len() != 20 {
            return Err(DownloadError::InvalidUrl(
                "btih base32 panjang salah".into(),
            ));
        }
        return Ok(out.iter().map(|b| format!("{b:02x}")).collect());
    }
    Err(DownloadError::InvalidUrl(
        "btih bukan hex40/base32-32".into(),
    ))
}

/// Parse `.torrent` bencode minim: announce + info (nama, files, info-hash).
pub fn parse_torrent(bytes: &[u8]) -> Result<TorrentMeta, DownloadError> {
    if bytes.len() > MAX_TORRENT_BYTES {
        return Err(DownloadError::Torrent(".torrent terlalu besar".into()));
    }
    let mut pos = 0usize;
    let top = parse_value(bytes, &mut pos)?;
    let Value::Dict(entries) = top else {
        return Err(DownloadError::Torrent("bukan dictionary".into()));
    };
    let mut announce = None;
    let mut info_raw: Option<(usize, usize)> = None;
    for (k, v) in &entries {
        match k.as_str() {
            "announce" => {
                if let Value::Str(s) = v {
                    announce = Some(s.clone());
                }
            }
            "info" => info_raw = v.raw_span(),
            _ => {}
        }
    }
    let (info_start, info_len) =
        info_raw.ok_or_else(|| DownloadError::Torrent("tanpa key info".into()))?;
    let info_bytes = &bytes[info_start..info_start + info_len];
    let info_hash_hex = {
        use sha1::{Digest, Sha1};
        let mut h = Sha1::new();
        h.update(info_bytes);
        h.finalize().iter().map(|b| format!("{b:02x}")).collect()
    };

    // Baca field info (parse ulang dari stream asli pada offset info).
    let mut pos2 = info_start;
    let Value::Dict(info_map) = parse_value(bytes, &mut pos2)? else {
        return Err(DownloadError::Torrent("info bukan dictionary".into()));
    };
    let name_raw = info_map
        .iter()
        .find(|(k, _)| k == "name")
        .and_then(|(_, v)| match v {
            Value::Str(s) => Some(s.clone()),
            _ => None,
        })
        .unwrap_or_default();
    if name_raw.is_empty() {
        return Err(DownloadError::Torrent("info tanpa name".into()));
    }
    let name = sanitize(&name_raw);

    // files (multi) atau length (single).
    let mut files = Vec::new();
    if let Some((_, Value::List(list))) = info_map.iter().find(|(k, _)| k == "files") {
        for item in list {
            let Value::Dict(f) = item else {
                continue;
            };
            let length = f
                .iter()
                .find(|(k, _)| k == "length")
                .and_then(|(_, v)| v.as_int())
                .unwrap_or(0);
            let Some((_, Value::List(path_parts))) = f.iter().find(|(k, _)| k == "path") else {
                continue;
            };
            let mut parts = Vec::new();
            let mut original_parts = Vec::new();
            for p in path_parts {
                if let Value::Str(s) = p {
                    // Anti traversal: tolak `..` apa pun bentuknya (§16.5).
                    if s == ".." || s == "." {
                        return Err(DownloadError::UnsafePath(format!(
                            "elemen path torrent: {s}"
                        )));
                    }
                    original_parts.push(s.clone());
                    parts.push(sanitize(s));
                }
            }
            if parts.is_empty() {
                continue;
            }
            let original_path = original_parts.join("/");
            let safe_path = format!("{}/{}", name, parts.join("/"));
            files.push(TorrentFile {
                path: safe_path,
                original_path: format!("{name}/{original_path}"),
                length: length.max(0) as u64,
            });
        }
    } else if let Some((_, v)) = info_map.iter().find(|(k, _)| k == "length") {
        let length = v.as_int().unwrap_or(0);
        files.push(TorrentFile {
            path: format!("{name}/{name}"),
            original_path: name.clone(),
            length: length.max(0) as u64,
        });
    }
    if files.is_empty() {
        return Err(DownloadError::Torrent("tanpa file".into()));
    }
    Ok(TorrentMeta {
        info_hash_hex,
        name,
        files,
        announce,
    })
}

/// Seleksi file berdasarkan indeks (0-based) — tanpa path asli dipakai.
#[must_use]
pub fn select_files<'a>(meta: &'a TorrentMeta, only: &[usize]) -> Vec<&'a TorrentFile> {
    if only.is_empty() {
        return meta.files.iter().collect();
    }
    only.iter().filter_map(|i| meta.files.get(*i)).collect()
}

/// Kebijakan seeding (§16.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeedingPolicy {
    /// Berhenti segera setelah download selesai (default mode unggah-TG).
    StopAfterDownload,
    /// Lanjut seeding sampai user berhenti manual.
    SeedUntilStopped,
    /// Berhenti SETELAH unggah Telegram terverifikasi (auto-stop aman §16.6).
    StopAfterUploadVerified,
}

impl SeedingPolicy {
    /// Apakah boleh menghapus data lokal setelah tahap tertentu?
    /// ATURAN KUNCI §16.6: data TIDAK boleh dihapus sebelum unggah terverifikasi.
    #[must_use]
    pub fn may_delete_local_after_upload_verified(self) -> bool {
        matches!(
            self,
            Self::StopAfterDownload | Self::StopAfterUploadVerified
        )
    }

    /// Data belum terverifikasi unggah → TIDAK PERNAH hapus.
    #[must_use]
    pub fn may_delete_local(self, upload_verified: bool) -> bool {
        upload_verified && self.may_delete_local_after_upload_verified()
    }
}

/// Engine librqbit (session async) — konfigurasi jaringan MINIMAL untuk
/// pemakaian di aplikasi: DHT off bisa dipilih, listen off untuk tes tanpa
/// jaringan; tanpa `http-api`/`webui` (default-features=false §16.5).
pub struct TorrentEngine {
    /// Session librqbit — `Arc` (API add_torrent tersedia pada Arc).
    session: std::sync::Arc<librqbit::Session>,
    download_dir: PathBuf,
}

impl TorrentEngine {
    /// Buat session (async — pemanggil menyediakan runtime tokio).
    pub async fn new(download_dir: PathBuf, enable_dht: bool) -> Result<Self, DownloadError> {
        std::fs::create_dir_all(&download_dir)?;
        let opts = librqbit::SessionOptions {
            dht: if enable_dht {
                Some(Default::default())
            } else {
                None
            },
            listen: None,
            disable_local_service_discovery: true,
            fastresume: false,
            persistence: None,
            ..Default::default()
        };
        let session = librqbit::Session::new_with_opts(download_dir.clone(), opts)
            .await
            .map_err(|e| DownloadError::Torrent(e.to_string()))?;
        Ok(Self {
            session,
            download_dir,
        })
    }

    /// Direktori unduh.
    #[must_use]
    pub fn download_dir(&self) -> &Path {
        &self.download_dir
    }

    /// Tambah `.torrent` (bytes) — `list_only = true` untuk pratinjau tanpa
    /// jaringan (tes alur §19); `only_files` = seleksi indeks.
    pub async fn add_torrent_bytes(
        &self,
        bytes: Vec<u8>,
        list_only: bool,
        only_files: Option<Vec<usize>>,
    ) -> Result<AddOutcome, DownloadError> {
        use librqbit::{AddTorrent, AddTorrentOptions, AddTorrentResponse};
        if bytes.len() > MAX_TORRENT_BYTES {
            return Err(DownloadError::Torrent(".torrent terlalu besar".into()));
        }
        let response = self
            .session
            .add_torrent(
                AddTorrent::from_bytes(bytes),
                Some(AddTorrentOptions {
                    list_only,
                    overwrite: true,
                    only_files,
                    ..Default::default()
                }),
            )
            .await
            .map_err(|e| DownloadError::Torrent(e.to_string()))?;
        match response {
            AddTorrentResponse::Added(id, _) => Ok(AddOutcome::Added(id)),
            AddTorrentResponse::AlreadyManaged(id, _) => Ok(AddOutcome::AlreadyManaged(id)),
            AddTorrentResponse::ListOnly(_) => Ok(AddOutcome::ListOnly),
        }
    }

    /// Tambah magnet — hash divalidasi parser lokal dulu (tanpa jaringan saat
    /// validasi; penambahan ke swarm mengikuti konfigurasi session).
    pub async fn add_magnet(&self, magnet: &str) -> Result<AddOutcome, DownloadError> {
        use librqbit::{AddTorrent, AddTorrentOptions, AddTorrentResponse};
        let info = parse_magnet(magnet)?;
        let _ = &info; // hash sudah tervalidasi; librqbit parse ulang untuk id
        let response = self
            .session
            .add_torrent(
                AddTorrent::from_url(magnet.to_string()),
                Some(AddTorrentOptions {
                    overwrite: true,
                    ..Default::default()
                }),
            )
            .await
            .map_err(|e| DownloadError::Torrent(e.to_string()))?;
        match response {
            AddTorrentResponse::Added(id, _) => Ok(AddOutcome::Added(id)),
            AddTorrentResponse::AlreadyManaged(id, _) => Ok(AddOutcome::AlreadyManaged(id)),
            AddTorrentResponse::ListOnly(_) => Ok(AddOutcome::ListOnly),
        }
    }
}

/// Hasil penambahan torrent ke session librqbit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddOutcome {
    /// Torrent aktif baru (id session).
    Added(usize),
    /// Sudah dikelola session (id lama).
    AlreadyManaged(usize),
    /// Hanya metadata terbaca (list_only — tanpa jaringan).
    ListOnly,
}

// —— bencode mini ——

/// Nilai bencode dengan span asli (untuk hash info).
enum Value {
    Int(i64),
    Str(String),
    List(Vec<Value>),
    Dict(Vec<(String, Value)>),
    // Span dictionary mentah (offset, len) pada stream asal.
    Raw { start: usize, len: usize },
}

impl Value {
    fn as_int(&self) -> Option<i64> {
        match self {
            Self::Int(i) => Some(*i),
            _ => None,
        }
    }

    fn raw_span(&self) -> Option<(usize, usize)> {
        match self {
            Self::Raw { start, len } => Some((*start, *len)),
            _ => None,
        }
    }
}

fn parse_value(input: &[u8], pos: &mut usize) -> Result<Value, DownloadError> {
    let first = *input
        .get(*pos)
        .ok_or_else(|| DownloadError::Torrent("bencode terpotong".into()))?;
    match first {
        b'i' => {
            let end = input[*pos..]
                .iter()
                .position(|&b| b == b'e')
                .ok_or_else(|| DownloadError::Torrent("int tak berakhir".into()))?
                + *pos;
            let s = std::str::from_utf8(&input[*pos + 1..end])
                .map_err(|_| DownloadError::Torrent("int bukan utf8".into()))?;
            let v: i64 = s
                .parse()
                .map_err(|_| DownloadError::Torrent("int rusak".into()))?;
            *pos = end + 1;
            Ok(Value::Int(v))
        }
        b'l' => {
            *pos += 1;
            let mut out = Vec::new();
            while input.get(*pos) != Some(&b'e') {
                if *pos >= input.len() {
                    return Err(DownloadError::Torrent("list tak berakhir".into()));
                }
                out.push(parse_value(input, pos)?);
            }
            *pos += 1;
            Ok(Value::List(out))
        }
        b'd' => {
            *pos += 1;
            let mut out: Vec<(String, Value)> = Vec::new();
            while input.get(*pos) != Some(&b'e') {
                if *pos >= input.len() {
                    return Err(DownloadError::Torrent("dict tak berakhir".into()));
                }
                let key_v = parse_value(input, pos)?;
                let Value::Str(key) = key_v else {
                    return Err(DownloadError::Torrent("key bukan string".into()));
                };
                let val_start = *pos;
                let val = parse_value(input, pos)?;
                // Simpan span mentah untuk key `info` (hash info-hash).
                let val = if key == "info" {
                    Value::Raw {
                        start: val_start,
                        len: *pos - val_start,
                    }
                } else {
                    val
                };
                out.push((key, val));
            }
            *pos += 1;
            Ok(Value::Dict(out))
        }
        b'0'..=b'9' => {
            let colon = input[*pos..]
                .iter()
                .position(|&b| b == b':')
                .ok_or_else(|| DownloadError::Torrent("string tanpa ':'".into()))?
                + *pos;
            let len_str = std::str::from_utf8(&input[*pos..colon])
                .map_err(|_| DownloadError::Torrent("panjang bukan angka".into()))?;
            let len: usize = len_str
                .parse()
                .map_err(|_| DownloadError::Torrent("panjang rusak".into()))?;
            let start = colon + 1;
            let end = start
                .checked_add(len)
                .filter(|e| *e <= input.len())
                .ok_or_else(|| DownloadError::Torrent("string melebihi buffer".into()))?;
            let s = std::str::from_utf8(&input[start..end])
                .map_err(|_| DownloadError::Torrent("string bukan utf8".into()))?;
            *pos = end;
            Ok(Value::Str(s.to_string()))
        }
        _ => Err(DownloadError::Torrent(format!(
            "byte tak dikenal: {:?}",
            first as char
        ))),
    }
}

fn percent_decode_simple(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 3 <= bytes.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}
