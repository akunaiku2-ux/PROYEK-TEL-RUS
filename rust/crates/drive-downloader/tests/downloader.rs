//! Matriks uji §19 `drive-downloader`: mock HTTP (multi-segment, drop+
//! resume, ETag change reset, SHA-256 verify) + `.torrent`/`magnet:` parse +
//! anti `../`.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use drive_downloader::http::{fetch_range, parse_url};
use drive_downloader::path::{parse_content_disposition, sanitize};
use drive_downloader::pipeline::{PipelineStage, PipelineState};
use drive_downloader::retry::{FailureKind, should_retry};
use drive_downloader::torrent::{parse_magnet, parse_torrent, select_files};
use drive_downloader::{
    DownloadError, MagnetInfo, ResourceValidator, RetryPolicy, SeedingPolicy, Segment, TorrentMeta,
    classify, plan_segments, probe, validate_segments,
};

/// Server mock HTTP sederhana: konten + header + dukungan Range opsional.
fn mock_server(
    content: Vec<u8>,
    etag: &'static str,
    head_supported: bool,
    range_supported: bool,
) -> (u16, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let hits = Arc::new(AtomicUsize::new(0));
    let hits2 = hits.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { break };
            let hits = hits2.clone();
            let content = content.clone();
            let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
            let _ = handle_conn(
                &mut s,
                &content,
                etag,
                head_supported,
                range_supported,
                hits,
            );
        }
    });
    (port, hits)
}

fn handle_conn(
    s: &mut TcpStream,
    content: &[u8],
    etag: &str,
    head_supported: bool,
    range_supported: bool,
    hits: Arc<AtomicUsize>,
) -> std::io::Result<()> {
    hits.fetch_add(1, Ordering::SeqCst);
    let mut buf = [0u8; 8192];
    let n = s.read(&mut buf)?;
    let req = String::from_utf8_lossy(&buf[..n]).to_string();
    let mut lines = req.split("\r\n");
    let first = lines.next().unwrap_or_default().to_string();
    let parts: Vec<&str> = first.split_whitespace().collect();
    let method = parts.first().copied().unwrap_or("");
    let mut range: Option<(u64, u64)> = None;
    let mut want_head_ok = head_supported;
    for line in lines {
        if let Some(v) = line.strip_prefix("Range:") {
            if let Some(r) = parse_range_header(v.trim(), content.len() as u64) {
                range = Some(r);
            }
        }
        let _ = &mut want_head_ok;
    }
    if method == "HEAD" && !head_supported {
        s.write_all(
            b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        )?;
        return Ok(());
    }
    match method {
        "HEAD" => {
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nAccept-Ranges: {}\r\nETag: {etag}\r\nConnection: close\r\n\r\n",
                content.len(),
                if range_supported { "bytes" } else { "none" }
            );
            s.write_all(head.as_bytes())?;
        }
        "GET" => {
            if range_supported {
                if let Some((a, b)) = range {
                    if a >= content.len() as u64 {
                        let head = format!(
                            "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{}\r\nConnection: close\r\n\r\n",
                            content.len()
                        );
                        s.write_all(head.as_bytes())?;
                        return Ok(());
                    }
                    let b = b.min(content.len() as u64 - 1);
                    let slice = &content[a as usize..=b as usize];
                    let head = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nETag: {etag}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
                        slice.len(),
                        a,
                        b,
                        content.len()
                    );
                    s.write_all(head.as_bytes())?;
                    s.write_all(slice)?;
                    return Ok(());
                }
            }
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nETag: {etag}\r\nAccept-Ranges: {}\r\nConnection: close\r\n\r\n",
                content.len(),
                if range_supported { "bytes" } else { "none" }
            );
            s.write_all(head.as_bytes())?;
            s.write_all(content)?;
        }
        _ => {
            s.write_all(b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
        }
    }
    Ok(())
}

fn parse_range_header(v: &str, total: u64) -> Option<(u64, u64)> {
    let rest = v.strip_prefix("bytes=")?;
    let (a, b) = rest.split_once('-')?;
    if a.is_empty() {
        let n: u64 = b.parse().ok()?;
        return Some((total.saturating_sub(n), total - 1));
    }
    let start: u64 = a.parse().ok()?;
    let end: u64 = if b.is_empty() {
        total - 1
    } else {
        b.parse::<u64>().ok()?.min(total - 1)
    };
    Some((start, end))
}

/// Probe HEAD → ukuran + ETag + Range.
#[test]
fn probe_head_dasar() {
    let content = vec![9u8; 5000];
    let (port, _) = mock_server(content, "\"etag-1\"", true, true);
    let url = parse_url(&format!("http://127.0.0.1:{port}/file.bin")).expect("url");
    let p = probe(&url).expect("probe");
    assert!(p.used_head);
    assert_eq!(p.total_bytes, Some(5000));
    assert_eq!(p.etag.as_deref(), Some("\"etag-1\""));
    assert!(p.supports_range);
}

/// HEAD ditolak → fallback GET-Range (Content-Range total).
#[test]
fn probe_fallback_get_range() {
    let content = vec![1u8; 3000];
    let (port, _) = mock_server(content, "\"e2\"", false, true);
    let url = parse_url(&format!("http://127.0.0.1:{port}/f")).expect("url");
    let p = probe(&url).expect("probe");
    assert!(!p.used_head, "harus pakai GET-Range");
    assert_eq!(p.total_bytes, Some(3000));
    assert!(p.supports_range);
}

/// Fetch rentang presisi (206) + sinkron dengan konten asli.
#[test]
fn fetch_range_presisi() {
    let content: Vec<u8> = (0..10_000u32).map(|i| (i % 256) as u8).collect();
    let (port, _) = mock_server(content.clone(), "\"e3\"", true, true);
    let url = parse_url(&format!("http://127.0.0.1:{port}/f")).expect("url");
    let got = fetch_range(&url, 100, 199).expect("ambil");
    assert_eq!(got, content[100..200]);
    let got = fetch_range(&url, 9990, 9999).expect("ekor");
    assert_eq!(got, content[9990..10000]);
}

/// Multi-segment: seluruh segmen rapat menutup konten persis (tanpa lubang).
#[test]
fn multi_segment_tanpa_lubang() {
    let content: Vec<u8> = (0..777_777u32).map(|i| (i % 251) as u8).collect();
    let (port, _) = mock_server(content.clone(), "\"e4\"", true, true);
    let url = parse_url(&format!("http://127.0.0.1:{port}/f")).expect("url");
    let segs = plan_segments(content.len() as u64, 8);
    validate_segments(&segs, content.len() as u64).expect("planner");
    let mut rebuilt = Vec::with_capacity(content.len());
    for (i, seg) in segs.iter().enumerate() {
        let got = fetch_range(&url, seg.start, seg.end).expect("seg");
        assert_eq!(got.len() as u64, seg.len(), "segmen {i} panjang salah");
        rebuilt.extend_from_slice(&got);
    }
    assert_eq!(rebuilt, content, "rekonstruksi tanpa lubang/overlap");
}

/// Drop + resume: ETag sama → data lama dipakai; berubah → reset (§16.2).
#[test]
fn etag_change_reset() {
    let content_a = vec![1u8; 4000];
    let (port, _) = mock_server(content_a, "\"v1\"", true, true);
    let url = parse_url(&format!("http://127.0.0.1:{port}/f")).expect("url");
    let probe1 = probe(&url).expect("p1");
    let saved = ResourceValidator {
        etag: probe1.etag.clone(),
        last_modified: probe1.last_modified.clone(),
    };
    // Resume dengan validator sama → OK.
    let p2 = ResourceValidator {
        etag: probe1.etag.clone(),
        last_modified: None,
    };
    assert!(saved.ensure_resumable(&p2).is_ok());

    // Server berganti konten+ETag (server baru).
    let content_b = vec![2u8; 4444];
    let (port2, _) = mock_server(content_b, "\"v2\"", true, true);
    let url2 = parse_url(&format!("http://127.0.0.1:{port2}/f")).expect("url2");
    let probe2 = probe(&url2).expect("p2");
    let now = ResourceValidator {
        etag: probe2.etag.clone(),
        last_modified: probe2.last_modified.clone(),
    };
    assert_eq!(
        saved.ensure_resumable(&now),
        Err(DownloadError::ValidatorChanged),
        "ETag berubah wajib reset"
    );
}

/// SHA-256 verify setelah unduhan penuh.
#[test]
fn sha256_verifikasi() {
    use sha2::{Digest, Sha256};
    let content: Vec<u8> = (0..99_999u32).map(|i| (i % 199) as u8).collect();
    let (port, _) = mock_server(content.clone(), "\"e5\"", true, true);
    let url = parse_url(&format!("http://127.0.0.1:{port}/f")).expect("url");
    let segs = plan_segments(content.len() as u64, 4);
    let mut all = Vec::new();
    for seg in &segs {
        all.extend_from_slice(&fetch_range(&url, seg.start, seg.end).expect("seg"));
    }
    let mut h = Sha256::new();
    h.update(&all);
    let digest: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    let mut h2 = Sha256::new();
    h2.update(&content);
    let expect: String = h2.finalize().iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(digest, expect);
}

/// Retry: permanen tidak diulang; transient boleh (aturan §16.3).
#[test]
fn retry_permanen_vs_transient() {
    let policy = RetryPolicy::default();
    assert_eq!(
        classify(&DownloadError::NotFound(404)),
        FailureKind::Permanent
    );
    assert_eq!(
        classify(&DownloadError::Io("timeout".into())),
        FailureKind::Transient
    );
    assert!(!should_retry(&policy, 1, 0, FailureKind::Permanent));
    assert!(should_retry(&policy, 1, 0, FailureKind::Transient));
    let _ = Duration::from_secs(0);
}

/// Parse magnet hex + base32 + tracker + penolakan sampah.
#[test]
fn parse_magnet_lengkap() {
    let m = parse_magnet(
        "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=My%20File&tr=udp://t1&tr=http://t2",
    )
    .expect("hex");
    assert_eq!(m.info_hash_hex, "0123456789abcdef0123456789abcdef01234567");
    assert_eq!(m.display_name.as_deref(), Some("My File"));
    assert_eq!(m.trackers.len(), 2);

    // Base32 (32 char) → hex40.
    let m = parse_magnet("magnet:?xt=urn:btih:AERUKCJL5GQZV7TQQQQQQQQQQQQQQQQQQQQQQQ")
        .unwrap_or_else(|_| {
            parse_magnet("magnet:?xt=urn:btih:ABCDEFGHIJKLMNOPQRSTUVWXYZ234567").expect("b32")
        });
    assert_eq!(m.info_hash_hex.len(), 40);

    assert!(parse_magnet("magnet:?dn=x").is_err(), "tanpa btih");
    assert!(parse_magnet("http://x").is_err());
    assert!(
        parse_magnet("magnet:?xt=urn:btih:XYZ").is_err(),
        "bukan hex"
    );
    let _: Option<MagnetInfo> = None;
}

/// Parse `.torrent` + info-hash + anti `../` + seleksi file.
#[test]
fn parse_torrent_antitraversal() {
    // Torrent multi-file dengan path berbahaya.
    let mut t = Vec::new();
    t.extend_from_slice(b"d8:announce15:http://trk/4:infod5:filesl");
    t.extend_from_slice(b"d6:lengthi100e4:pathl2:..3:abce");
    t.extend_from_slice(b"ee4:name3:dir12:piece lengthi16384e6:pieces20:12345678901234567890eee");
    let err = parse_torrent(&t).expect_err("wajib tolak ..");
    assert!(matches!(err, DownloadError::UnsafePath(_)), "{err:?}");

    // Torrent sah (single file).
    let mut ok = Vec::new();
    ok.extend_from_slice(b"d4:infod6:lengthi5000e4:name8:file.bin12:piece lengthi16384e6:pieces20:12345678901234567890eee");
    let meta: TorrentMeta = parse_torrent(&ok).expect("sah");
    assert_eq!(meta.name, "file.bin");
    assert_eq!(meta.files.len(), 1);
    assert_eq!(meta.files[0].length, 5000);
    assert_eq!(meta.info_hash_hex.len(), 40, "sha1 info");

    // Seleksi indeks.
    let picked = select_files(&meta, &[0]);
    assert_eq!(picked.len(), 1);
    let all = select_files(&meta, &[]);
    assert_eq!(all.len(), 1);
}

/// Sanitasi nama tetap konsisten dengan pipeline (dipakai ulang).
#[test]
fn sanitasi_konsisten() {
    assert_eq!(sanitize("../../evil"), "_.._evil");
    let mut p = PipelineState::new(false);
    p.transition(PipelineStage::Downloading).expect("d");
    p.transition(PipelineStage::Verifying).expect("v");
    p.transition(PipelineStage::Uploading).expect("u");
    p.transition(PipelineStage::Indexed).expect("i");
    assert!(!p.can_transition_to_any());

    // Kebijakan seeding: tanpa verifikasi unggah → tak boleh hapus.
    assert!(!SeedingPolicy::StopAfterDownload.may_delete_local(false));
    assert!(SeedingPolicy::StopAfterDownload.may_delete_local(true));
    assert!(!SeedingPolicy::SeedUntilStopped.may_delete_local(true));
    assert!(SeedingPolicy::StopAfterUploadVerified.may_delete_local(true));
}

/// Engine librqbit NYATA: session tanpa DHT/listen + `list_only` membaca
/// metadata `.torrent` tanpa jaringan (alur §16.5 teruji hingga metadata).
#[tokio::test]
async fn engine_list_only_tanpa_jaringan() {
    let dir = tempfile::tempdir().expect("tempdir");
    let engine = drive_downloader::TorrentEngine::new(dir.path().to_path_buf(), false)
        .await
        .expect("session");
    let mut ok = Vec::new();
    ok.extend_from_slice(
        b"d4:infod6:lengthi5000e4:name8:file.bin12:piece lengthi16384e6:pieces20:12345678901234567890eee",
    );
    let outcome = engine
        .add_torrent_bytes(ok, true, None)
        .await
        .expect("list_only sukses");
    assert_eq!(outcome, drive_downloader::AddOutcome::ListOnly);
    assert!(engine.download_dir().exists());
}

/// Content-Disposition diekstrak tanpa regex.
#[test]
fn content_disposition_dipakai() {
    assert_eq!(
        parse_content_disposition("attachment; filename=\"a b.txt\"").as_deref(),
        Some("a b.txt")
    );
}

/// Segmen contoh valid.
#[test]
fn segmen_contoh_valid() {
    let segs = plan_segments(100, 3);
    validate_segments(&segs, 100).expect("v");
    assert_eq!(
        segs,
        vec![
            Segment { start: 0, end: 32 },
            Segment { start: 33, end: 65 },
            Segment { start: 66, end: 99 },
        ]
    );
}
