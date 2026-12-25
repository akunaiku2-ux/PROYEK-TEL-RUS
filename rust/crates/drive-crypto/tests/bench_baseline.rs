//! Benchmark baseline M5 (MP §19.4) — dijalankan di CI (debug build, runner
//! GitHub `ubuntu-latest`) dengan dataset & ukuran tercatat. Angka dicatat di
//! `docs/perf/benchmark-baseline.md`. Format baris: `BENCH|name|size|metric|note`.

use std::io::Cursor;
use std::time::Instant;

use drive_crypto::hash::{blake3_of, sha256_of};
use drive_crypto::tde1::{Tde1Key, Tde1Reader, Tde1Writer};

#[test]
fn bench_baseline_crypto() {
    //1. Throughput hash — ukuran kecil (1 MiB) & besar (16 MiB), dataset = nol
    //    terkompresi (deterministik), sesuai §19.4 (beberapa ukuran).
    for size in [1usize << 20, 16 << 20] {
        let data = vec![0x5Au8; size];
        let t = Instant::now();
        let h = blake3_of(&data);
        let dt = t.elapsed();
        println!(
            "BENCH|blake3|{}KiB|{:.1} MB/s|{}",
            size / 1024,
            size as f64 / 1_048_576.0 / dt.as_secs_f64(),
            h.len()
        );
        let t = Instant::now();
        let h = sha256_of(&data);
        let dt = t.elapsed();
        println!(
            "BENCH|sha256|{}KiB|{:.1} MB/s|{}",
            size / 1024,
            size as f64 / 1_048_576.0 / dt.as_secs_f64(),
            h.len()
        );
    }

    //2. TDE1 encrypt (termasuk overhead AES-GCM per frame — dipisah dari hash
    //    di atas: `tde1_encrypt` vs `blake3` = overhead kripto framing).
    let size = 4 << 20; //4 MiB
    let key = Tde1Key::from_bytes([9; 32]);
    let data: Vec<u8> = (0..size).map(|i| (i % 251) as u8).collect();
    let t = Instant::now();
    let mut w = Tde1Writer::begin(Vec::new(), key, [1; 8]).expect("begin");
    for chunk in data.chunks(64 * 1024) {
        w.write_plain(chunk).expect("tulis");
    }
    let blob = w.finish().expect("finish");
    let dt = t.elapsed();
    println!(
        "BENCH|tde1_encrypt|{}KiB|{:.1} MB/s|frame+AES-GCM",
        size / 1024,
        size as f64 / 1_048_576.0 / dt.as_secs_f64()
    );

    //3. Latensi seek_plain (O(1) lintas frame) —4 offset deterministik.
    let key = Tde1Key::from_bytes([9; 32]);
    let mut r = Tde1Reader::open(Cursor::new(blob), key).expect("reader");
    let offsets = [0u64, 1_000_000, 2_500_000, 4_000_000 - 1];
    let t = Instant::now();
    for off in offsets {
        let _ = r.seek_plain(off).expect("seek");
    }
    let avg = t.elapsed().div_f64(offsets.len() as f64);
    println!("BENCH|tde1_seek_plain|avg4|{:?}/seek|-", avg);
}
