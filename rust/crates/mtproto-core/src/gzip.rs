//! Dekompresi `gzip_packed` dengan batas anti gzip-bomb (Master Prompt §19).

use std::io::Read;

use flate2::read::GzDecoder;

use crate::CoreError;
use crate::GZIP_MAX_DECOMPRESSED_BYTES;

/// Dekompresi payload `gzip_packed`.
///
/// Hasil dekompresi dibatasi `GZIP_MAX_DECOMPRESSED_BYTES`; stream rusak atau
/// melebihi batas menghasilkan [`CoreError::Gzip`] tanpa panik.
pub fn decompress(data: &[u8]) -> Result<Vec<u8>, CoreError> {
    let mut decoder = GzDecoder::new(data);
    let budget = GZIP_MAX_DECOMPRESSED_BYTES as u64 + 1;
    let mut limited = (&mut decoder).take(budget);
    let mut out = Vec::new();
    limited
        .read_to_end(&mut out)
        .map_err(|_| CoreError::Gzip("stream rusak"))?;
    if out.len() > GZIP_MAX_DECOMPRESSED_BYTES {
        return Err(CoreError::Gzip("melebihi batas"));
    }
    Ok(out)
}
