//! Parser HTTP `Range` (§15.2): closed, open-ended, suffix, invalid, luar
//! ukuran, file kosong, overflow, header terlalu besar, multiple — tanpa
//! mengembalikan data yang salah.

use crate::error::StreamError;

/// Batas panjang header Range yang diterima (byte) — mencegah abuse.
pub const MAX_RANGE_HEADER_BYTES: usize = 512;

/// Hasil parsing Range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RangeResult {
    /// Tanpa header Range / diabaikan → `200` seluruh konten.
    Full,
    /// Satu rentang valid → `206` dengan offset+len.
    Partial {
        /// Offset mulai (inklusif).
        start: u64,
        /// Panjang bagian.
        len: u64,
    },
    /// Rentang valid tapi mulai ≥ ukuran → `416` (out of range).
    Unsatisfiable,
    /// Multiple ranges → layani `200` penuh (Range diabaikan; keputusan
    /// terdokumentasi §15.2 — tanpa multipart yang setengah-setengah).
    MultipleIgnored,
    /// Sintaks salah → `416` menurut praktik umum (request tak bisa
    /// dilayani apa adanya tanpa menebak).
    Malformed,
}

/// Parsing header `Range: bytes=…` terhadap `total` ukuran konten.
///
/// Aturan:
/// - `bytes=a-b` (a ≤ b, b dipangkas ke total-1)
/// - `bytes=a-` (sampai akhir)
/// - `bytes=-n` (suffix n byte terakhir; `n=0` → unsatisfiable)
/// - total==0 (file kosong) → SEMUA rentang unsatisfiable
/// - `a ≥ total` → unsatisfiable; overflow u64 → Malformed
/// - multiple (`bytes=0-1,3-4`) → [`RangeResult::MultipleIgnored`]
#[must_use]
pub fn parse_range(header: &str, total: u64) -> RangeResult {
    if header.len() > MAX_RANGE_HEADER_BYTES {
        return RangeResult::Malformed;
    }
    let Some(rest) = header.trim().strip_prefix("bytes=") else {
        return RangeResult::Malformed;
    };
    let parts: Vec<&str> = rest.split(',').collect();
    if parts.len() > 1 {
        return RangeResult::MultipleIgnored;
    }
    let spec = parts[0].trim();
    let Some((start_s, end_s)) = spec.split_once('-') else {
        return RangeResult::Malformed;
    };
    if total == 0 {
        // File kosong: setiap rentang tak memuaskan.
        return RangeResult::Unsatisfiable;
    }
    if start_s.is_empty() {
        // Suffix: `-n`
        let Ok(n) = end_s.trim().parse::<u64>() else {
            return RangeResult::Malformed;
        };
        if n == 0 {
            return RangeResult::Unsatisfiable;
        }
        let len = n.min(total);
        return RangeResult::Partial {
            start: total - len,
            len,
        };
    }
    let Ok(start) = start_s.trim().parse::<u64>() else {
        return RangeResult::Malformed;
    };
    if start >= total {
        return RangeResult::Unsatisfiable;
    }
    if end_s.is_empty() {
        // Open-ended: `a-`
        return RangeResult::Partial {
            start,
            len: total - start,
        };
    }
    let Ok(end) = end_s.trim().parse::<u64>() else {
        return RangeResult::Malformed;
    };
    if end < start {
        return RangeResult::Malformed;
    }
    // end ≥ total → pangkas (valid menurut RFC 7233).
    let end = end.min(total - 1);
    RangeResult::Partial {
        start,
        len: end - start + 1,
    }
}

/// Susun header `Content-Range` untuk `206`.
#[must_use]
pub fn content_range(start: u64, len: u64, total: u64) -> String {
    format!("bytes {}-{}/{}", start, start + len - 1, total)
}

/// Validasi pemanggilan: petakan hasil ke status HTTP.
#[must_use]
pub fn status_for(result: &RangeResult) -> u16 {
    match result {
        RangeResult::Full | RangeResult::MultipleIgnored => 200,
        RangeResult::Partial { .. } => 206,
        RangeResult::Unsatisfiable | RangeResult::Malformed => 416,
    }
}

/// Parse dengan error typed (jalur yang ingin `Result`).
pub fn parse_range_checked(header: &str, total: u64) -> Result<RangeResult, StreamError> {
    match parse_range(header, total) {
        RangeResult::Malformed => Err(StreamError::InvalidRange(header.to_string())),
        other => Ok(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Seluruh kasus §15.2.
    #[test]
    fn kasus_lengkap() {
        let total = 1000;
        // Closed.
        assert_eq!(
            parse_range("bytes=0-99", total),
            RangeResult::Partial { start: 0, len: 100 }
        );
        // B dipangkas ke total-1.
        assert_eq!(
            parse_range("bytes=900-5000", total),
            RangeResult::Partial {
                start: 900,
                len: 100
            }
        );
        // Open-ended.
        assert_eq!(
            parse_range("bytes=900-", total),
            RangeResult::Partial {
                start: 900,
                len: 100
            }
        );
        // Suffix.
        assert_eq!(
            parse_range("bytes=-100", total),
            RangeResult::Partial {
                start: 900,
                len: 100
            }
        );
        // Suffix lebih besar dari file → seluruh file.
        assert_eq!(
            parse_range("bytes=-5000", total),
            RangeResult::Partial {
                start: 0,
                len: 1000
            }
        );
        // Suffix 0 → unsatisfiable.
        assert_eq!(parse_range("bytes=-0", total), RangeResult::Unsatisfiable);
        // Start ≥ total → 416.
        assert_eq!(
            parse_range("bytes=1000-", total),
            RangeResult::Unsatisfiable
        );
        assert_eq!(
            parse_range("bytes=2000-3000", total),
            RangeResult::Unsatisfiable
        );
        // end < start → malformed.
        assert_eq!(parse_range("bytes=500-100", total), RangeResult::Malformed);
        // Bukan bytes= → malformed.
        assert_eq!(parse_range("items=0-1", total), RangeResult::Malformed);
        // Overflow u64 → malformed.
        assert_eq!(
            parse_range("bytes=0-99999999999999999999999", total),
            RangeResult::Malformed
        );
        // Multiple → diabaikan (200 penuh, terdokumentasi).
        assert_eq!(
            parse_range("bytes=0-1,3-4", total),
            RangeResult::MultipleIgnored
        );
        // Header terlalu besar → malformed.
        let big = format!("bytes=0-{}", "9".repeat(MAX_RANGE_HEADER_BYTES));
        assert_eq!(parse_range(&big, total), RangeResult::Malformed);
        // File kosong → unsatisfiable.
        assert_eq!(parse_range("bytes=0-10", 0), RangeResult::Unsatisfiable);
        assert_eq!(parse_range("bytes=-10", 0), RangeResult::Unsatisfiable);
        // Tanpa prefix bytes → Full? TIDAK — dianggap malformed (request aneh).
        assert_eq!(parse_range("", total), RangeResult::Malformed);
    }

    /// Content-Range & status.
    #[test]
    fn header_dan_status() {
        assert_eq!(content_range(0, 100, 1000), "bytes 0-99/1000");
        assert_eq!(content_range(900, 100, 1000), "bytes 900-999/1000");
        assert_eq!(status_for(&RangeResult::Full), 200);
        assert_eq!(status_for(&RangeResult::MultipleIgnored), 200);
        assert_eq!(status_for(&RangeResult::Partial { start: 0, len: 1 }), 206);
        assert_eq!(status_for(&RangeResult::Unsatisfiable), 416);
        assert_eq!(status_for(&RangeResult::Malformed), 416);
        assert!(parse_range_checked("bytes=5-1", total_1000()).is_err());
    }

    fn total_1000() -> u64 {
        1000
    }
}
