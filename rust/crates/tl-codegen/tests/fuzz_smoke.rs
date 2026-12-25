//! Fuzz smoke (MP §21.2 — TL parser + codec): input acak DETERMINISTIK
//! (xorshift64* seed tercatat), batas iterasi/waktu. Tak pernah panic.
//! Temuan crash → reproduksi jadi regression test.

use std::time::{Duration, Instant};
use tl_codegen::codec::Reader;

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
fn fuzz_tl_parser_dan_codec_acak() {
    let mut rng = Rng(0x00C0_DE01_2026_1223); // seed tercatat
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut n = 0u32;
    while Instant::now() < deadline && n < 50_000 {
        let len = (rng.next() % 256) as usize;
        let buf: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();

        //1. Lexer/parser TL — teks acak (mayoritas bukan TL valid).
        let text = String::from_utf8_lossy(&buf);
        let _ = tl_codegen::lexer::tokenize("fuzz.tl", &text);
        let _ = tl_codegen::parser::parse("fuzz.tl", &text);

        //2. Codec binary — baca acak; semua jalur Result.
        if let Ok(mut r) = Reader::new(&buf) {
            let _ = r.read_u32();
            let _ = r.read_u64();
            let _ = r.read_string();
            let _ = r.read_bytes();
        }
        n += 1;
    }
    assert!(n > 0, "iterasi ≥1");
}
