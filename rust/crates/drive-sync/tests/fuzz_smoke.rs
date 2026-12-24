//! Fuzz smoke (MP §21.2 — manifest parser): caption acak deterministik.

use drive_sync::manifest::ManifestEntry;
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
fn fuzz_manifest_caption_acak() {
    let mut rng = Rng(0x5AFE_2026_1223_0004);
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut n = 0u32;
    while Instant::now() < deadline && n < 50_000 {
        let len = (rng.next() % 300) as usize;
        let s: String = (0..len)
            .map(|_| char::from_u32((rng.next() % 0x7F) as u32).unwrap_or('?'))
            .collect();
        if let Ok(m) = ManifestEntry::from_caption(&s) {
            let _ = m.validate();
            let _ = m.to_caption();
        }
        n += 1;
    }
    assert!(n > 0);
}
