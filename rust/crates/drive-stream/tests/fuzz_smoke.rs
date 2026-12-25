//! Fuzz smoke (MP §21.2 — HTTP Range parser): acak deterministik, batas waktu.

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
fn fuzz_range_parser_acak() {
    let mut rng = Rng(0x4242_2026_1223_0001);
    let deadline = Instant::now() + Duration::from_secs(2);
    let alphabet = b"bytes=-0123456789, /abcdef";
    let mut n = 0u32;
    while Instant::now() < deadline && n < 50_000 {
        let len = (rng.next() % 64) as usize;
        let s: String = (0..len)
            .map(|_| alphabet[(rng.next() % alphabet.len() as u64) as usize] as char)
            .collect();
        let total = rng.next() % 1_000_000;
        // Kedua jalur harus Result/enum — tak pernah panic.
        let _ = drive_stream::range::parse_range(&s, total);
        let _ = drive_stream::range::parse_range_checked(&s, total);
        n += 1;
    }
    assert!(n > 0);
}
