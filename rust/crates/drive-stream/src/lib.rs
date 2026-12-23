//! `drive-stream` — server stream lokal HTTP/1.1 (Master Prompt §15).
//!
//! Jaminan: bind **hanya** `127.0.0.1:0` (§15.1), token CSPRNG 32-hex +
//! TTL + revocation tanpa bocor ke log/error (§15.5), parser Range lengkap
//! (`200`/`206`/`416`, suffix, multiple → 200 terdokumentasi), TDE1 seek
//! lintas frame & lintas part (§15.3), batas koneksi 3 + header 8 KiB
//! (§15.4), `BrokenPipe` = putus klien bukan fatal.

pub mod error;
pub mod range;
pub mod server;
pub mod source;
pub mod token;

pub use error::StreamError;
pub use range::{RangeResult, content_range, parse_range, parse_range_checked, status_for};
pub use server::{MAX_CONCURRENT_STREAMS, StreamServer, is_client_disconnect};
pub use source::{ByteSource, CompositeTde1Source, SeekSource, Tde1Source};
pub use token::{DEFAULT_TTL, TokenRegistry, is_valid_token_shape};
