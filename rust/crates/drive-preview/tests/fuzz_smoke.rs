//! Fuzz smoke (MP §21.2 — preview extractor: ZIP/XML/gzip guards): acak
//! deterministik, batas waktu. Kegagalan = Err terkontrol, bukan panic.

use std::time::{Duration, Instant};
use drive_preview::extract::{extract_preview, DocKind};
use drive_preview::guards::ExtractLimits;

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
fn fuzz_preview_extractor_acak() {
    let mut rng = Rng(0x2BAD_F00D_2026_1223);
    let deadline = Instant::now() + Duration::from_secs(2);
    let kinds = [DocKind::Docx, DocKind::Xlsx, DocKind::Pptx, DocKind::Odf];
    let mut n = 0u32;
    while Instant::now() < deadline && n < 20_000 {
        let len = (rng.next() % 512) as usize;
        let buf: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
        let kind = kinds[(rng.next() % 4) as usize];
        // Guards (bomb/path/xml) harus menghasilkan Err — tak pernah panic.
        let _ = extract_preview(&buf, kind, ExtractLimits::default());
        n += 1;
    }
    assert!(n > 0);
}
