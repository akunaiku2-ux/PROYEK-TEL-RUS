//! `tl-codegen` — parser skema `.tl` Telegram dan generator serializer/deserializer Rust.
//!
//! Tanggung jawab (Master Prompt §7):
//! - membaca schema resmi dari `schemas/api.tl` / `schemas/mtproto.tl` (provenance:
//!   `schemas/README.md`);
//! - memisahkan lexical analysis, parsing, validasi semantik, dan code generation;
//! - memvalidasi CRC32 constructor dengan aturan normalisasi terdokumentasi;
//! - serializer/deserializer bounded dengan guard anti-DoS terpusat (konstanta di bawah).
//!
//! Skema tidak diperbarui otomatis — hanya lewat review manual (ADR 0002).

pub mod ast;
pub mod codec;
pub mod crc;
pub mod generator;
pub mod lexer;
pub mod parser;
pub mod semantic;

/// Layer skema resmi yang dipakai engine (lihat `schemas/README.md`).
pub const TL_LAYER: i32 = 225;

/// Batas kedalaman nested object saat parsing (Master Prompt §7.6).
pub const MAX_DEPTH: usize = 64;

/// Batas ukuran tunggal `string`/`bytes` yang diterima parser (byte).
pub const MAX_BYTES: usize = 16 * 1024 * 1024;

/// Batas jumlah elemen `Vector<T>` tunggal.
pub const MAX_VECTOR_LEN: usize = 1 << 20;

/// Batas total alokasi untuk satu objek hasil parse (byte).
pub const MAX_TOTAL_BYTES: usize = 32 * 1024 * 1024;

/// Batas jumlah definisi dalam satu skema (anti-DoS input raksasa).
pub const MAX_DEFINITIONS: usize = 100_000;

// Invarian konstanta dikunci saat KOMPILASI (const assertion):
// gagal build bila dilanggar — lebih kuat dari unit test runtime, dan
// bebas dari clippy::assertions_on_constants tanpa perlu #[allow].
const _: () = {
    assert!(TL_LAYER == 225);
    assert!(MAX_DEPTH == 64);
    assert!(MAX_BYTES <= MAX_TOTAL_BYTES);
    assert!(MAX_VECTOR_LEN <= MAX_TOTAL_BYTES);
    assert!(MAX_DEFINITIONS >= 10_000);
};
