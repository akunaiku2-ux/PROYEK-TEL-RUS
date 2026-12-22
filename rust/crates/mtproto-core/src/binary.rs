//! Pembaca/penulis byte little-endian untuk framing protokol dan skema TL.
//!
//! Semua operasi pembacaan mengembalikan [`CoreError`] — tidak ada panik pada
//! input tak terpercaya (Master Prompt §7.6).

use crate::CoreError;

/// Pembaca byte bertipe aman dengan posisi baca.
#[derive(Debug, Clone)]
pub struct ByteReader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> ByteReader<'a> {
    /// Reader baru yang menunjuk ke awal `buf`.
    pub fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    /// Jumlah byte yang belum terbaca.
    pub fn remaining(&self) -> usize {
        self.buf.len() - self.pos
    }

    /// Posisi baca saat ini dari awal buffer.
    pub fn position(&self) -> usize {
        self.pos
    }

    /// Baca tepat `n` byte; gagal bila sisa kurang.
    pub fn read_bytes(&mut self, n: usize) -> Result<&'a [u8], CoreError> {
        let available = self.remaining();
        if n > available {
            return Err(CoreError::Truncated {
                needed: n,
                available,
            });
        }
        let start = self.pos;
        self.pos += n;
        Ok(&self.buf[start..self.pos])
    }

    /// Baca satu byte.
    pub fn read_u8(&mut self) -> Result<u8, CoreError> {
        let bytes = self.read_bytes(1)?;
        Ok(bytes[0])
    }

    /// Baca `u32` little-endian.
    pub fn read_u32(&mut self) -> Result<u32, CoreError> {
        let bytes = self.read_bytes(4)?;
        let mut out = [0u8; 4];
        out.copy_from_slice(bytes);
        Ok(u32::from_le_bytes(out))
    }

    /// Baca `u64` little-endian.
    pub fn read_u64(&mut self) -> Result<u64, CoreError> {
        let bytes = self.read_bytes(8)?;
        let mut out = [0u8; 8];
        out.copy_from_slice(bytes);
        Ok(u64::from_le_bytes(out))
    }

    /// Baca `i64` little-endian.
    pub fn read_i64(&mut self) -> Result<i64, CoreError> {
        Ok(self.read_u64()? as i64)
    }

    /// Baca field TL `bytes`/`string`: prefix panjang 1 byte (<=253) atau
    /// bentuk panjang `fe` + u24.
    pub fn read_tl_bytes(&mut self) -> Result<&'a [u8], CoreError> {
        let first = self.read_u8()?;
        let len = if first < 254 {
            usize::from(first)
        } else {
            let bytes = self.read_bytes(3)?;
            usize::from(bytes[0]) | (usize::from(bytes[1]) << 8) | (usize::from(bytes[2]) << 16)
        };
        self.read_bytes(len)
    }

    /// Selaraskan posisi ke kelipatan 4 (padding stream TL).
    pub fn align4(&mut self) -> Result<(), CoreError> {
        let rem = self.pos % 4;
        if rem != 0 {
            self.read_bytes(4 - rem)?;
        }
        Ok(())
    }

    /// Pastikan seluruh buffer sudah terbaca.
    pub fn finish(&self) -> Result<(), CoreError> {
        let rest = self.remaining();
        if rest != 0 {
            return Err(CoreError::InvalidLength(rest));
        }
        Ok(())
    }
}

/// Penulis byte little-endian.
#[derive(Debug, Default, Clone)]
pub struct ByteWriter {
    buf: Vec<u8>,
}

impl ByteWriter {
    /// Penulis kosong.
    pub fn new() -> Self {
        Self::default()
    }

    /// Penulis dengan kapasitas awal `cap` byte.
    pub fn with_capacity(cap: usize) -> Self {
        Self {
            buf: Vec::with_capacity(cap),
        }
    }

    /// Tulis slice byte apa pun.
    pub fn write_bytes(&mut self, data: &[u8]) {
        self.buf.extend_from_slice(data);
    }

    /// Tulis satu byte.
    pub fn write_u8(&mut self, value: u8) {
        self.buf.push(value);
    }

    /// Tulis `u32` little-endian.
    pub fn write_u32(&mut self, value: u32) {
        self.buf.extend_from_slice(&value.to_le_bytes());
    }

    /// Tulis `u64` little-endian.
    pub fn write_u64(&mut self, value: u64) {
        self.buf.extend_from_slice(&value.to_le_bytes());
    }

    /// Tulis `i32` little-endian.
    pub fn write_i32(&mut self, value: i32) {
        self.write_u32(value as u32);
    }

    /// Tulis `i64` little-endian.
    pub fn write_i64(&mut self, value: i64) {
        self.write_u64(value as u64);
    }

    /// Tulis field TL `bytes` dengan prefix panjang (bentuk pendek <=253 atau
    /// bentuk panjang `fe` + u24, maksimum 16 MiB - 1).
    pub fn write_tl_bytes(&mut self, data: &[u8]) -> Result<(), CoreError> {
        const TL_BYTES_MAX: usize = 0x00FF_FFFF;
        if data.len() > TL_BYTES_MAX {
            return Err(CoreError::SizeLimit {
                got: data.len(),
                max: TL_BYTES_MAX,
            });
        }
        if data.len() < 254 {
            self.write_u8(data.len() as u8);
        } else {
            self.write_u8(254);
            let len = data.len() as u32;
            self.write_u8((len & 0xFF) as u8);
            self.write_u8(((len >> 8) & 0xFF) as u8);
            self.write_u8(((len >> 16) & 0xFF) as u8);
        }
        self.write_bytes(data);
        Ok(())
    }

    /// Jumlah byte yang sudah ditulis.
    pub fn len(&self) -> usize {
        self.buf.len()
    }

    /// Benarkah belum ada byte yang ditulis.
    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    /// Lihat isi buffer tanpa mengonsumsi.
    pub fn as_slice(&self) -> &[u8] {
        &self.buf
    }

    /// Konversi menjadi `Vec<u8>` (mengonsumsi writer).
    pub fn into_vec(self) -> Vec<u8> {
        self.buf
    }
}
