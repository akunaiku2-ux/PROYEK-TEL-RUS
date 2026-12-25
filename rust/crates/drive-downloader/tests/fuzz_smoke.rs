//! Fuzz smoke (MP §21.2 — torrent metadata parser): bencode acak deterministik.

use std::time::{Duration, Instant};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
}

#[test]
fn fuzz_torrent_dan_magnet_acak() {
    let mut rng = Rng(0x70_2026_1223_0005);
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut n = 0u32;
    while Instant::now() < deadline && n < 30_000 {
        let len = (rng.next() % 400) as usize;
        let buf: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
        let _ = drive_downloader::torrent::parse_torrent(&buf);

        let slen = (rng.next() % 200) as usize;
        let s: String = (0..slen)
            .map(|_| char::from_u32((rng.next() % 0x7F) as u32).unwrap_or('?'))
            .collect();
        let _ = drive_downloader::torrent::parse_magnet(&s);
        n += 1;
    }
    assert!(n > 0);
}
