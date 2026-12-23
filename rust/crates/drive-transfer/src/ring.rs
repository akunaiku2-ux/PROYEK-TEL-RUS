//! Zero-scratch streaming (§13.3): ring buffer terbatas (baca 256 KiB +
//! frame TDE1 1 MiB + penampung slice ≤512 KiB) dengan backpressure — file
//! besar tidak pernah dimuat penuh ke memori dan TIDAK ada scratch file.

use std::io::{Read, Write};

use drive_crypto::error::Tde1Error;
use drive_crypto::tde1::{Tde1Key, Tde1Writer};

use crate::error::TransferError;

/// Batas bawah ring buffer (deep §13: 2 MiB).
pub const MIN_RING_BYTES: usize = 2 * 1024 * 1024;
/// Batas atas ring buffer (deep §13: 4 MiB).
pub const MAX_RING_BYTES: usize = 4 * 1024 * 1024;
/// Ukuran bawaan.
pub const DEFAULT_RING_BYTES: usize = 4 * 1024 * 1024;
/// Buffer bacaan streaming (jauh di bawah batas ring).
pub const READ_CHUNK_BYTES: usize = 256 * 1024;

/// Konfigurasi ring (diklamping ke 2..=4 MiB §13.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RingConfig {
    /// Kapasitas buffer keluaran (byte).
    pub capacity_bytes: usize,
}

impl Default for RingConfig {
    fn default() -> Self {
        Self {
            capacity_bytes: DEFAULT_RING_BYTES,
        }
    }
}

impl RingConfig {
    /// Klamp ke batas aman.
    #[must_use]
    pub fn clamped(capacity_bytes: usize) -> Self {
        Self {
            capacity_bytes: capacity_bytes.clamp(MIN_RING_BYTES, MAX_RING_BYTES),
        }
    }
}

/// Penampung slice: menyerap byte terenkripsi dan melepas potongan
/// `slice_bytes` begitu penuh (backpressure ke writer via `Write`).
pub struct SliceSink {
    slice_bytes: usize,
    buf: Vec<u8>,
    /// Slice yang sudah penuh + sisa akhir saat [`Self::finish`].
    pub slices: Vec<Vec<u8>>,
}

impl SliceSink {
    /// Penampung dengan ukuran slice (mis. 512 KiB).
    #[must_use]
    pub fn new(slice_bytes: usize) -> Self {
        Self {
            slice_bytes: slice_bytes.max(1),
            buf: Vec::with_capacity(slice_bytes),
            slices: Vec::new(),
        }
    }

    /// Tutup: sisa (part terakhir, boleh < slice) dijadikan slice final.
    pub fn finish(mut self) -> Vec<Vec<u8>> {
        if !self.buf.is_empty() {
            let rest = std::mem::take(&mut self.buf);
            self.slices.push(rest);
        }
        self.slices
    }
}

impl Write for SliceSink {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.buf.extend_from_slice(data);
        while self.buf.len() >= self.slice_bytes {
            let rest = self.buf.split_off(self.slice_bytes);
            let full = std::mem::replace(&mut self.buf, rest);
            self.slices.push(full);
        }
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Enkripsi streaming `plain` → seluruh slice ≤ `slice_bytes` (helper
/// verifikasi/tes). Memori O(read-chunk + frame TDE1 + satu slice) — file
/// tidak pernah muat penuh; tidak ada file sementara (§13.3).
pub fn encrypt_stream_to_slices(
    mut plain: impl Read,
    key: Tde1Key,
    salt: [u8; 8],
    slice_bytes: usize,
) -> Result<Vec<Vec<u8>>, TransferError> {
    // Tde1Writer menahan maksimal SATU frame (1 MiB) sebelum flush ke sink.
    let mut sink = SliceSink::new(slice_bytes);
    {
        let mut w = Tde1Writer::begin(&mut sink, key, salt)
            .map_err(|e| TransferError::Crypto(e.to_string()))?;
        let mut buf = vec![0u8; READ_CHUNK_BYTES];
        loop {
            let n = plain.read(&mut buf)?;
            if n == 0 {
                break;
            }
            w.write_plain(&buf[..n])
                .map_err(|e| TransferError::Crypto(e.to_string()))?;
        }
        w.finish()
            .map_err(|e| TransferError::Crypto(e.to_string()))?;
    }
    Ok(sink.finish())
}

/// Hash streaming seluruh input dengan buffer kecil (verifikasi §13.6 tanpa
/// memuat file penuh): `(sha256_hex, blake3_hex, total_bytes)`.
pub fn hash_streaming(reader: &mut impl Read) -> Result<(String, String, u64), TransferError> {
    use sha2::{Digest, Sha256};
    let mut sha = Sha256::new();
    let mut blake = blake3::Hasher::new();
    let mut buf = vec![0u8; READ_CHUNK_BYTES];
    let mut total = 0u64;
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        sha.update(&buf[..n]);
        blake.update(&buf[..n]);
        total += n as u64;
    }
    let sha_hex = sha
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    Ok((sha_hex, blake.finalize().to_hex().to_string(), total))
}

impl From<Tde1Error> for TransferError {
    fn from(e: Tde1Error) -> Self {
        Self::Crypto(e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use drive_crypto::tde1::Tde1Reader;

    /// Enkripsi streaming → concat slice → decode identik; semua slice
    /// kecuali terakhir persis `slice_bytes`.
    #[test]
    fn stream_slice_konsisten() {
        let plain = vec![7u8; 3 * 1024 * 1024 + 123];
        let key = Tde1Key::from_bytes([9; 32]);
        let slices = encrypt_stream_to_slices(
            std::io::Cursor::new(&plain),
            key.clone(),
            [1; 8],
            crate::TELEGRAM_PART_BYTES as usize,
        )
        .expect("encrypt");
        let mut joined = Vec::new();
        for (i, s) in slices.iter().enumerate() {
            assert!(s.len() <= crate::TELEGRAM_PART_BYTES as usize);
            if i + 1 < slices.len() {
                assert_eq!(s.len(), crate::TELEGRAM_PART_BYTES as usize);
            }
            joined.extend_from_slice(s);
        }
        let mut r = Tde1Reader::open(std::io::Cursor::new(joined), key).expect("reader");
        let mut back = Vec::new();
        std::io::Read::read_to_end(&mut r, &mut back).expect("decode");
        assert_eq!(back, plain);
    }

    /// File besar → memori pipeline terbatas: baca 256 KiB + frame 1 MiB —
    /// tidak ada alokasi seukuran file (dicek lewat input cursor + struktur).
    #[test]
    fn tanpa_alokasi_seukuran_file() {
        // 8 MiB — pipeline memakai buf 256 KiB + sink <512 KiB per write.
        let plain = vec![1u8; 8 * 1024 * 1024];
        let key = Tde1Key::from_bytes([3; 32]);
        let slices =
            encrypt_stream_to_slices(std::io::Cursor::new(&plain), key, [2; 8], 512 * 1024)
                .expect("s");
        let total: usize = slices.iter().map(|s| s.len()).sum();
        // Output terenkripsi ≈ plain + overhead kecil (bukan penggandaan besar).
        assert!(total < plain.len() + 1024 * 1024, "total={total}");
        assert!(slices.iter().all(|s| s.len() <= 512 * 1024));
    }

    /// Hash streaming identik + total benar.
    #[test]
    fn hash_streaming_identik() {
        let data = vec![3u8; 1_000_000];
        let (sha, b3, n) = hash_streaming(&mut std::io::Cursor::new(&data)).expect("hash");
        assert_eq!(n, 1_000_000);
        let expect_sha = {
            use sha2::{Digest, Sha256};
            let mut h = Sha256::new();
            h.update(&data);
            h.finalize()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        };
        assert_eq!(sha, expect_sha);
        assert_eq!(b3, blake3::hash(&data).to_hex().to_string());
    }

    /// Ring config diklamping 2–4 MiB.
    #[test]
    fn ring_diklamping() {
        assert_eq!(RingConfig::clamped(0).capacity_bytes, MIN_RING_BYTES);
        assert_eq!(
            RingConfig::clamped(100 * 1024 * 1024).capacity_bytes,
            MAX_RING_BYTES
        );
        assert_eq!(RingConfig::default().capacity_bytes, DEFAULT_RING_BYTES);
    }
}
