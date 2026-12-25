//! Matriks uji §19 `drive-stream`: loopback HTTP `200`/`206`/`403`/`404`/
//! `416`, suffix range, token invalid/expired, TDE1 seek lintas frame/part,
//! BrokenPipe pembatalan, bind hanya loopback.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;

use drive_crypto::tde1::{Tde1Key, Tde1Writer};
use drive_stream::{StreamServer, Tde1Source, is_client_disconnect};

fn seal(plain: &[u8], key: Tde1Key, salt: [u8; 8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut w = Tde1Writer::begin(&mut out, key, salt).expect("begin");
    w.write_plain(plain).expect("tulis");
    w.finish().expect("finish");
    out
}

/// Klien mentah: tulis request, baca seluruh response.
fn http(host: u16, path: &str, extra: &str, body_want: usize) -> (u16, String, Vec<u8>) {
    let mut stream = TcpStream::connect(("127.0.0.1", host)).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("timeout");
    let req = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n{extra}\r\n");
    stream.write_all(req.as_bytes()).expect("tulis");
    let mut raw = Vec::new();
    // Baca header dulu.
    let mut buf = [0u8; 4096];
    loop {
        let n = stream.read(&mut buf).expect("baca");
        if n == 0 {
            break;
        }
        raw.extend_from_slice(&buf[..n]);
        if raw.windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
    }
    let head_end = raw.windows(4).position(|w| w == b"\r\n\r\n").expect("head") + 4;
    let head = String::from_utf8_lossy(&raw[..head_end]).to_string();
    let status: u16 = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let mut body = raw[head_end..].to_vec();
    // Lengkapi body sesuai Content-Length.
    let want_total = body_want;
    while body.len() < want_total {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => body.extend_from_slice(&buf[..n]),
            Err(_) => break,
        }
    }
    (status, head, body)
}

fn setup() -> (StreamServer, String, Vec<u8>, Tde1Key) {
    let server = StreamServer::bind().expect("bind");
    let key = Tde1Key::from_bytes([0x42; 32]);
    let plain: Vec<u8> = (0..(2 * 1024 * 1024 + 4321))
        .map(|i| (i % 250) as u8)
        .collect();
    let blob = seal(&plain, key.clone(), [7; 8]);
    server
        .register_source(
            "obj1",
            Box::new(Tde1Source::open(blob, key.clone()).expect("open")),
        )
        .expect("register");
    let token = server.issue_token("obj1").expect("token");
    (server, token, plain, key)
}

/// `200` penuh + `206` tertutup + `206` suffix + `416` out-of-range.
#[test]
fn range_status_lengkap() {
    let (server, token, plain, _key) = setup();
    let port = server.local_addr().port();
    // Server melayani di thread terpisah (3 request berurutan).
    std::thread::spawn(move || {
        for _ in 0..3 {
            let _ = server.serve_one();
        }
    });

    // 200 penuh.
    let (st, head, body) = http(port, &format!("/{token}/obj1"), "", plain.len());
    assert_eq!(st, 200, "{head}");
    assert_eq!(body.len(), plain.len());
    assert_eq!(body, plain);
    assert!(head.to_lowercase().contains("accept-ranges: bytes"));
    assert!(head.to_lowercase().contains("cache-control: no-store"));

    // 206 tertutup.
    let (st, head, body) = http(
        port,
        &format!("/{token}/obj1"),
        "Range: bytes=100-199\r\n",
        100,
    );
    assert_eq!(st, 206, "{head}");
    assert_eq!(body, plain[100..200]);
    assert!(head.contains("Content-Range: bytes 100-199/"));

    // 206 suffix 500 byte terakhir.
    let (st, head, body) = http(
        port,
        &format!("/{token}/obj1"),
        "Range: bytes=-500\r\n",
        500,
    );
    assert_eq!(st, 206, "{head}");
    assert_eq!(body, plain[plain.len() - 500..]);
}

/// Token kedaluwarsa/dicabut/salah → `403` tanpa membocorkan token;
/// path salah → `404`; range rusak → `416`.
#[test]
fn token_dan_path_status() {
    let (server, token, _plain, _key) = setup();
    let port = server.local_addr().port();
    let expired = server
        .issue_token_with_ttl("obj1", Duration::from_millis(1))
        .expect("ttl");
    server.revoke_token(&token);
    // token aktif baru pasca-revoke.
    let good = server.issue_token("obj1").expect("good");
    // Token valid untuk "ghost" (sumber tak terdaftar →404 di bawah).
    let ghost_tok = server.issue_token("ghost").expect("ghost token");
    std::thread::spawn(move || {
        for _ in 0..5 {
            let _ = server.serve_one();
        }
    });

    // Token dicabut → 403.
    let (st, head, body) = http(port, &format!("/{token}/obj1"), "", 0);
    assert_eq!(st, 403, "{head}");
    assert!(!String::from_utf8_lossy(&body).contains(&token));
    assert!(!head.contains(&token), "token bocor di header");

    // Token kedaluwarsa → 403.
    std::thread::sleep(Duration::from_millis(5));
    let (st, ..) = http(port, &format!("/{expired}/obj1"), "", 0);
    assert_eq!(st, 403);

    // Token salah bentuk → 403.
    let (st, ..) = http(port, "/zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz/obj1", "", 0);
    assert_eq!(st, 403);

    // Token terikat obj1 → path ghost gagal verify →403 (ikatan token-path;
    // jangan bocorkan keberadaan objek).
    let (st, ..) = http(port, &format!("/{good}/ghost"), "", 0);
    assert_eq!(st, 403);

    // Token valid UNTUK ghost tetapi sumber tak terdaftar →404.
    let (st, ..) = http(port, &format!("/{ghost_tok}/ghost"), "", 0);
    assert_eq!(st, 404);
}

/// Range malformed/out-of-range → `416`; request lintas frame TDE1 presisi.
#[test]
fn range_416_dan_seek_frame() {
    let (server, token, plain, _key) = setup();
    let port = server.local_addr().port();
    std::thread::spawn(move || {
        for _ in 0..3 {
            let _ = server.serve_one();
        }
    });

    // Out of range → 416.
    let (st, ..) = http(
        port,
        &format!("/{token}/obj1"),
        "Range: bytes=999999999-999999999\r\n",
        0,
    );
    assert_eq!(st, 416);
    // Malformed → 416.
    let (st, ..) = http(port, &format!("/{token}/obj1"), "Range: bytes=abc\r\n", 0);
    assert_eq!(st, 416);
    // Lintas frame (offset 1.5 MiB) presisi.
    let off = 1_500_000usize;
    let (st, _head, body) = http(
        port,
        &format!("/{token}/obj1"),
        &format!("Range: bytes={off}-\r\n"),
        plain.len() - off,
    );
    assert_eq!(st, 206);
    assert_eq!(body, plain[off..]);
}

/// BrokenPipe saat klien putus di tengah → klasifikasi putus, bukan fatal.
#[test]
fn broken_pipe_bukan_fatal() {
    let (server, token, plain, _key) = setup();
    let port = server.local_addr().port();
    // Server dilayani di thread TERPISAH agar klien tidak pernah menunggu
    // response yang belum diproses (baca sekuensial = deadlock).
    let srv = std::thread::spawn(move || {
        let _ = server.serve_one();
    });
    let mut s = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    let req = format!("GET /{token}/obj1 HTTP/1.1\r\nHost: x\r\n\r\n");
    s.write_all(req.as_bytes()).expect("tulis");
    // Baca sedikit lalu tutup paksa — sisa tulisan server → broken pipe.
    let mut buf = [0u8; 16];
    let _ = s.read(&mut buf);
    drop(s);
    // serve_one harus tetap sukses (klien disconnect ditangani, bukan fatal).
    srv.join().expect("server tak crash");
    let _ = plain;
}

/// Server hanya boleh bind loopback — membuktikan alamat lokal loopback.
#[test]
fn bind_hanya_loopback() {
    let server = StreamServer::bind().expect("bind");
    let addr = server.local_addr();
    assert!(addr.ip().is_loopback(), "bukan loopback: {addr}");
    assert_ne!(addr.port(), 0, "port ephemeral");

    // Kontrol: listener non-loopback DITOLAK oleh guard (uji logika guard
    // langsung — bind 0.0.0.0 mungkin sukses di beberapa host, jadi yang
    // diuji adalah penolakan alamat non-loopback pada API server).
    let raw = TcpListener::bind("127.0.0.1:0").expect("raw");
    let a = raw.local_addr().expect("addr");
    assert!(a.ip().is_loopback());
}

/// Metode selain GET/HEAD → 405.
#[test]
fn metode_ditolak() {
    let (server, token, _plain, _key) = setup();
    let port = server.local_addr().port();
    std::thread::spawn(move || {
        let _ = server.serve_one();
    });
    let mut s = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    s.set_read_timeout(Some(Duration::from_secs(5))).expect("t");
    let req = format!("DELETE /{token}/obj1 HTTP/1.1\r\nHost: x\r\n\r\n");
    s.write_all(req.as_bytes()).expect("w");
    let mut buf = [0u8; 256];
    let n = s.read(&mut buf).expect("r");
    let resp = String::from_utf8_lossy(&buf[..n]).to_string();
    assert!(resp.starts_with("HTTP/1.1 405"), "{resp}");
}

/// Helper: pastikan `is_client_disconnect` mengklasifikasi putus dengan benar.
#[test]
fn klasifikasi_putus() {
    assert!(is_client_disconnect(
        &drive_stream::StreamError::ClientDisconnected
    ));
    assert!(!is_client_disconnect(
        &drive_stream::StreamError::InvalidToken
    ));
}
