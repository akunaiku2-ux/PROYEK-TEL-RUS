//! Sumber byte stream: TDE1 seek lintas **frame** (via `seek_plain` O(1))
//! dan lintas **part** (komposit beberapa blob TDE1 di ruang plain).

use std::io::{Cursor, Read, Seek, SeekFrom};

use drive_crypto::tde1::{Tde1Key, Tde1Reader};

use crate::error::StreamError;

/// Sumber byte ter-enkripsi dengan panjang plain total.
pub trait ByteSource {
    /// Panjang plain total (byte).
    fn plain_len(&self) -> u64;
    /// Baca `buf` mulai offset plain `start` (boleh melewati batas — hasil
    /// dipangkas). Mengembalikan jumlah byte yang diisi.
    fn read_at(&mut self, start: u64, buf: &mut [u8]) -> Result<usize, StreamError>;
}

/// Satu blob TDE1 (seek lintas frame).
pub struct Tde1Source {
    /// Seluruh byte terenkripsi (dalam memori untuk v1; production membaca
    /// dari part Telegram via trait ini juga).
    blob: Vec<u8>,
    key: Tde1Key,
    len: u64,
}

impl Tde1Source {
    /// Buka blob: dekripsi sekali untuk mengukur panjang plain.
    pub fn open(blob: Vec<u8>, key: Tde1Key) -> Result<Self, StreamError> {
        let len = {
            let mut r = Tde1Reader::open(Cursor::new(blob.clone()), key.clone())
                .map_err(|e| StreamError::Io(e.to_string()))?;
            let mut sink = Vec::new();
            std::io::Read::read_to_end(&mut r, &mut sink)
                .map_err(|e| StreamError::Io(e.to_string()))?;
            sink.len() as u64
        };
        Ok(Self { blob, key, len })
    }
}

impl ByteSource for Tde1Source {
    fn plain_len(&self) -> u64 {
        self.len
    }

    fn read_at(&mut self, start: u64, buf: &mut [u8]) -> Result<usize, StreamError> {
        if start >= self.len || buf.is_empty() {
            return Ok(0);
        }
        let mut r = Tde1Reader::open(Cursor::new(self.blob.clone()), self.key.clone())
            .map_err(|e| StreamError::Io(e.to_string()))?;
        r.seek_plain(start)
            .map_err(|e| StreamError::Io(e.to_string()))?;
        let want = (buf.len() as u64).min(self.len - start) as usize;
        let mut read = 0;
        while read < want {
            let n = std::io::Read::read(&mut r, &mut buf[read..want])
                .map_err(|e| StreamError::Io(e.to_string()))?;
            if n == 0 {
                break;
            }
            read += n;
        }
        Ok(read)
    }
}

/// Komposit beberapa blob TDE1 berurutan di ruang PLAIN — seek **lintas part**
/// (part 0 → 1 → dst) tanpa memedulikan batas 512 KiB asli.
pub struct CompositeTde1Source {
    /// (blob, panjang plain) per part — dihitung saat konstruksi.
    parts: Vec<(Vec<u8>, Tde1Key, u64)>,
    /// Offset plain awal tiap part.
    offsets: Vec<u64>,
    total: u64,
}

impl CompositeTde1Source {
    /// Susun komposit dari blob berurutan; semua blob wajib non-kosong.
    pub fn new(blobs: Vec<Vec<u8>>, key: Tde1Key) -> Result<Self, StreamError> {
        let mut parts = Vec::new();
        let mut offsets = Vec::new();
        let mut total = 0u64;
        for blob in blobs {
            let len = {
                let mut r = Tde1Reader::open(Cursor::new(&blob), key.clone())
                    .map_err(|e| StreamError::Io(e.to_string()))?;
                let mut sink = Vec::new();
                std::io::Read::read_to_end(&mut r, &mut sink)
                    .map_err(|e| StreamError::Io(e.to_string()))?;
                sink.len() as u64
            };
            offsets.push(total);
            total += len;
            parts.push((blob, key.clone(), len));
        }
        if parts.is_empty() {
            return Err(StreamError::Io("komposit tanpa part".into()));
        }
        Ok(Self {
            parts,
            offsets,
            total,
        })
    }

    /// Cari part + offset lokal untuk offset plain global.
    fn locate(&self, start: u64) -> Option<(usize, u64)> {
        if start >= self.total {
            return None;
        }
        // Part terakhir yang offset-nya ≤ start.
        let mut idx = 0;
        for (i, off) in self.offsets.iter().enumerate() {
            if *off <= start {
                idx = i;
            } else {
                break;
            }
        }
        Some((idx, start - self.offsets[idx]))
    }
}

impl ByteSource for CompositeTde1Source {
    fn plain_len(&self) -> u64 {
        self.total
    }

    fn read_at(&mut self, start: u64, buf: &mut [u8]) -> Result<usize, StreamError> {
        let Some((mut part_idx, mut local)) = self.locate(start) else {
            return Ok(0);
        };
        let mut filled = 0usize;
        while filled < buf.len() {
            let (blob, key, part_len) = self.parts[part_idx].clone();
            let mut r = Tde1Reader::open(Cursor::new(blob), key.clone())
                .map_err(|e| StreamError::Io(e.to_string()))?;
            if local < part_len {
                r.seek_plain(local)
                    .map_err(|e| StreamError::Io(e.to_string()))?;
                let want = (buf.len() - filled) as u64;
                let avail = part_len - local;
                let take = want.min(avail) as usize;
                let mut got = 0;
                while got < take {
                    let n = std::io::Read::read(&mut r, &mut buf[filled + got..filled + take])
                        .map_err(|e| StreamError::Io(e.to_string()))?;
                    if n == 0 {
                        break;
                    }
                    got += n;
                }
                filled += got;
                local += got as u64;
                if got < take {
                    // Blob tak terduga pendek — berhenti (jangan salah data).
                    break;
                }
            }
            // Lanjut ke part berikutnya bila buffer masih kosong.
            if filled < buf.len() {
                part_idx += 1;
                if part_idx >= self.parts.len() {
                    break;
                }
                local = 0;
            }
        }
        Ok(filled)
    }
}

/// Wrapper: baca dari `Read+Seek` apa pun (untuk file lokal) — seek plain.
pub struct SeekSource<R> {
    inner: R,
    len: u64,
}

impl<R: Read + Seek> SeekSource<R> {
    /// Bungkus sumber seekable + panjang diketahui.
    #[must_use]
    pub fn new(inner: R, len: u64) -> Self {
        Self { inner, len }
    }
}

impl<R: Read + Seek> ByteSource for SeekSource<R> {
    fn plain_len(&self) -> u64 {
        self.len
    }

    fn read_at(&mut self, start: u64, buf: &mut [u8]) -> Result<usize, StreamError> {
        if start >= self.len || buf.is_empty() {
            return Ok(0);
        }
        self.inner.seek(SeekFrom::Start(start))?;
        let want = (buf.len() as u64).min(self.len - start) as usize;
        let mut read = 0;
        while read < want {
            let n = self.inner.read(&mut buf[read..want])?;
            if n == 0 {
                break;
            }
            read += n;
        }
        Ok(read)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use drive_crypto::tde1::{Tde1Key, Tde1Writer};

    fn seal(plain: &[u8], key: Tde1Key, salt: [u8; 8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut w = Tde1Writer::begin(&mut out, key, salt).expect("begin");
        w.write_plain(plain).expect("tulis");
        w.finish().expect("finish");
        out
    }

    /// Seek lintas FRAME (blob >1 MiB) presisi.
    #[test]
    fn seek_lintas_frame() {
        let key = Tde1Key::from_bytes([1; 32]);
        let plain: Vec<u8> = (0..(3 * 1024 * 1024 + 999))
            .map(|i| (i % 251) as u8)
            .collect();
        let blob = seal(&plain, key.clone(), [9; 8]);
        let mut src = Tde1Source::open(blob, key).expect("open");
        assert_eq!(src.plain_len(), plain.len() as u64);
        // Baca di 4 titik lintas frame.
        for off in [0u64, 1_048_576, 2_097_152, plain.len() as u64 - 10] {
            let mut buf = [0u8; 64];
            let n = src.read_at(off, &mut buf).expect("baca");
            assert!(n > 0, "off {off}");
            assert_eq!(
                &buf[..n],
                &plain[off as usize..off as usize + n],
                "off {off}"
            );
        }
        // Di luar batas → 0.
        let mut buf = [0u8; 8];
        assert_eq!(src.read_at(plain.len() as u64, &mut buf).expect("oob"), 0);
    }

    /// Seek lintas PART (dua blob) presisi — bagian inti §19.
    #[test]
    fn seek_lintas_part() {
        let key = Tde1Key::from_bytes([2; 32]);
        // 3 "part" plain berbeda ukuran.
        let p0: Vec<u8> = vec![0x11; 600_000];
        let p1: Vec<u8> = (0..512_000u32).map(|i| (i % 200) as u8).collect();
        let p2: Vec<u8> = vec![0x33; 700_000];
        let blobs = vec![
            seal(&p0, key.clone(), [1; 8]),
            seal(&p1, key.clone(), [2; 8]),
            seal(&p2, key.clone(), [3; 8]),
        ];
        let mut c = CompositeTde1Source::new(blobs, key).expect("composite");
        let total = (600_000 + 512_000 + 700_000) as u64;
        assert_eq!(c.plain_len(), total);
        let full: Vec<u8> = [p0.as_slice(), p1.as_slice(), p2.as_slice()].concat();
        // Titik: dalam part0, tepat batas 0|1, dalam part1, batas 1|2, dalam part2.
        for off in [
            0u64,
            599_999,
            600_000,
            700_000,
            1_111_999,
            1_112_000,
            total - 5,
        ] {
            let mut buf = [0u8; 32];
            let n = c.read_at(off, &mut buf).expect("baca");
            assert!(n > 0, "off {off}");
            assert_eq!(
                &buf[..n],
                &full[off as usize..off as usize + n],
                "off {off}"
            );
        }
        // Baca melintasi BATAS PART dalam satu read (lintas part sungguhan).
        let mut buf = [0u8; 50];
        let n = c.read_at(599_990, &mut buf).expect("lintas");
        assert_eq!(&buf[..n], &full[599_990..599_990 + n]);
        assert!(n > 10, "harus menyeberangi batas part: {n}");
    }
}
