//! Codec wire TL terbatas (Master Prompt §7.4): semua pembacaan dibatasi,
//! setiap panjang divalidasi sebelum alokasi, aritmetika checked.
//!
//! Endianness: `int`/`long` little-endian; `bytes`/`string` ber-prefix panjang
//! TL lalu dipadatkan ke kelipatan 4; `Vector` terkotak memakai ctor
//! `vector#1cb5c415`.

use std::fmt;

use crate::{MAX_BYTES, MAX_TOTAL_BYTES, MAX_VECTOR_LEN};

/// Ctor `vector#1cb5c415` (little-endian pada wire).
pub const VECTOR_CTOR: u32 = 0x1cb5_c415;
/// Ctor `boolTrue#997275b5`.
pub const BOOL_TRUE: u32 = 0x9972_75b5;
/// Ctor `boolFalse#bc799737`.
pub const BOOL_FALSE: u32 = 0xbc79_9737;

/// Kesalahan codec (input tidak tepercaya).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CodecError {
    /// Buffer berakhir sebelum panjang yang diminta.
    #[error("terpotong: butuh {needed} byte, tersisa {remaining}")]
    Truncated {
        /// Byte yang dibutuhkan.
        needed: usize,
        /// Byte yang tersisa.
        remaining: usize,
    },
    /// Panjang `bytes`/`string` melebihi batas.
    #[error("panjang {len} melebihi batas {max}")]
    LengthLimit {
        /// Panjang yang dibaca.
        len: usize,
        /// Batas maksimum.
        max: usize,
    },
    /// Jumlah elemen vector melebihi batas.
    #[error("jumlah vector {count} melebihi batas {max}")]
    VectorLimit {
        /// Jumlah yang dibaca.
        count: usize,
        /// Batas maksimum.
        max: usize,
    },
    /// Masih ada byte setelah nilai selesai.
    #[error("sisa {trailing} byte setelah nilai")]
    TrailingBytes {
        /// Jumlah byte sisa.
        trailing: usize,
    },
    /// Ctor `bool` tidak dikenal.
    #[error("ctor bool tidak dikenal: #{value:08x}")]
    InvalidBool {
        /// Ctor yang dibaca.
        value: u32,
    },
    /// Ctor vector tidak dikenal.
    #[error("ctor vector tidak dikenal: #{value:08x}")]
    InvalidVectorCtor {
        /// Ctor yang dibaca.
        value: u32,
    },
    /// `string` bukan UTF-8 valid.
    #[error("string bukan UTF-8 valid")]
    InvalidUtf8,
    /// Input melebihi total byte yang diizinkan.
    #[error("input {len} byte melebihi batas {max}")]
    InputLimit {
        /// Ukuran input.
        len: usize,
        /// Batas maksimum.
        max: usize,
    },
    /// Byte panjang `255` tidak valid pada TL.
    #[error("prefix panjang tidak valid: {value}")]
    InvalidLengthPrefix {
        /// Byte pembuka yang dibaca.
        value: u8,
    },
    /// Overflow ukuran saat menulis.
    #[error("overflow ukuran saat menulis")]
    Overflow,
}

/// Pembaca wire TL yang selalu dibatasi.
#[derive(Debug, Clone)]
pub struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    /// Baca dari buffer; menolak input di atas [`MAX_TOTAL_BYTES`].
    pub fn new(data: &'a [u8]) -> Result<Self, CodecError> {
        if data.len() > MAX_TOTAL_BYTES {
            return Err(CodecError::InputLimit {
                len: data.len(),
                max: MAX_TOTAL_BYTES,
            });
        }
        Ok(Self { data, pos: 0 })
    }

    /// Jumlah byte yang belum terbaca.
    pub fn remaining(&self) -> usize {
        self.data.len() - self.pos
    }

    /// Posisi pembacaan saat ini.
    pub fn position(&self) -> usize {
        self.pos
    }

    /// Ambil `n` byte mentah; gagal bila buffer kurang.
    pub fn read_exact(&mut self, n: usize) -> Result<&'a [u8], CodecError> {
        let remaining = self.remaining();
        if n > remaining {
            return Err(CodecError::Truncated {
                needed: n,
                remaining,
            });
        }
        let start = self.pos;
        self.pos = self.pos.saturating_add(n);
        Ok(&self.data[start..self.pos])
    }

    /// Baca `u8`.
    pub fn read_u8(&mut self) -> Result<u8, CodecError> {
        Ok(self.read_exact(1)?[0])
    }

    /// Baca `u32` little-endian.
    pub fn read_u32(&mut self) -> Result<u32, CodecError> {
        let bytes = self.read_exact(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    /// Baca `u64` little-endian.
    pub fn read_u64(&mut self) -> Result<u64, CodecError> {
        let bytes = self.read_exact(8)?;
        let mut array = [0u8; 8];
        array.copy_from_slice(bytes);
        Ok(u64::from_le_bytes(array))
    }

    /// Baca `double` IEEE-754 little-endian.
    pub fn read_f64(&mut self) -> Result<f64, CodecError> {
        Ok(f64::from_bits(self.read_u64()?))
    }

    /// Baca field `bytes` (prefix panjang TL + pad-4).
    pub fn read_bytes(&mut self) -> Result<Vec<u8>, CodecError> {
        let first = self.read_u8()?;
        let len = match first {
            0..=253 => usize::from(first),
            254 => {
                let b1 = usize::from(self.read_u8()?);
                let b2 = usize::from(self.read_u8()?);
                let b3 = usize::from(self.read_u8()?);
                b1 | (b2 << 8) | (b3 << 16)
            }
            other => return Err(CodecError::InvalidLengthPrefix { value: other }),
        };
        if len > MAX_BYTES {
            return Err(CodecError::LengthLimit {
                len,
                max: MAX_BYTES,
            });
        }
        let prefix = if first < 254 { 1 } else { 4 };
        let pad = (4 - ((prefix + len) % 4)) % 4;
        let data = self.read_exact(len)?.to_vec();
        self.read_exact(pad)?;
        Ok(data)
    }

    /// Baca field `string` (bytes + validasi UTF-8).
    pub fn read_string(&mut self) -> Result<String, CodecError> {
        let bytes = self.read_bytes()?;
        String::from_utf8(bytes).map_err(|_| CodecError::InvalidUtf8)
    }

    /// Baca `Bool` (ctor `boolTrue`/`boolFalse`).
    pub fn read_bool(&mut self) -> Result<bool, CodecError> {
        match self.read_u32()? {
            BOOL_TRUE => Ok(true),
            BOOL_FALSE => Ok(false),
            value => Err(CodecError::InvalidBool { value }),
        }
    }

    /// Baca header vector terkotak + jumlah elemen (dibatasi
    /// [`MAX_VECTOR_LEN`] sebelum alokasi apa pun).
    pub fn read_vector_len(&mut self) -> Result<usize, CodecError> {
        let ctor = self.read_u32()?;
        if ctor != VECTOR_CTOR {
            return Err(CodecError::InvalidVectorCtor { value: ctor });
        }
        let count = self.read_u32()? as usize;
        if count > MAX_VECTOR_LEN {
            return Err(CodecError::VectorLimit {
                count,
                max: MAX_VECTOR_LEN,
            });
        }
        Ok(count)
    }

    /// Baca vector terkotak dengan pembaca per elemen.
    pub fn read_vector<T>(
        &mut self,
        mut read_item: impl FnMut(&mut Self) -> Result<T, CodecError>,
    ) -> Result<Vec<T>, CodecError> {
        let count = self.read_vector_len()?;
        let mut items = Vec::new();
        for _ in 0..count {
            items.push(read_item(self)?);
        }
        Ok(items)
    }

    /// Baca `flags` (u32 penampung bit).
    pub fn read_flags(&mut self) -> Result<Flags, CodecError> {
        Ok(Flags(self.read_u32()?))
    }

    /// Pastikan seluruh buffer sudah terbaca (kebijakan trailing bytes).
    pub fn finish(&self) -> Result<(), CodecError> {
        let trailing = self.remaining();
        if trailing != 0 {
            return Err(CodecError::TrailingBytes { trailing });
        }
        Ok(())
    }
}

/// Penulis wire TL dengan batas total [`MAX_TOTAL_BYTES`].
#[derive(Debug, Clone)]
pub struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    /// Buat penulis kosong.
    pub fn new() -> Self {
        Self { buf: Vec::new() }
    }

    /// Byte yang sudah ditulis.
    pub fn len(&self) -> usize {
        self.buf.len()
    }

    /// true bila belum ada byte.
    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    fn guard(&self, extra: usize) -> Result<(), CodecError> {
        let next = self
            .buf
            .len()
            .checked_add(extra)
            .ok_or(CodecError::Overflow)?;
        if next > MAX_TOTAL_BYTES {
            return Err(CodecError::LengthLimit {
                len: next,
                max: MAX_TOTAL_BYTES,
            });
        }
        Ok(())
    }

    /// Tulis `u8`.
    pub fn write_u8(&mut self, value: u8) -> Result<(), CodecError> {
        self.guard(1)?;
        self.buf.push(value);
        Ok(())
    }

    /// Tulis `u32` little-endian.
    pub fn write_u32(&mut self, value: u32) -> Result<(), CodecError> {
        self.guard(4)?;
        self.buf.extend_from_slice(&value.to_le_bytes());
        Ok(())
    }

    /// Tulis `u64` little-endian.
    pub fn write_u64(&mut self, value: u64) -> Result<(), CodecError> {
        self.guard(8)?;
        self.buf.extend_from_slice(&value.to_le_bytes());
        Ok(())
    }

    /// Tulis `double` IEEE-754 little-endian.
    pub fn write_f64(&mut self, value: f64) -> Result<(), CodecError> {
        self.write_u64(value.to_bits())
    }

    /// Tulis field `bytes` (prefix panjang + pad-4).
    pub fn write_bytes(&mut self, data: &[u8]) -> Result<(), CodecError> {
        if data.len() > MAX_BYTES {
            return Err(CodecError::LengthLimit {
                len: data.len(),
                max: MAX_BYTES,
            });
        }
        let len = data.len();
        if len < 254 {
            self.guard(1 + len + 3)?;
            self.write_u8(len as u8)?;
        } else {
            self.guard(4 + len + 3)?;
            self.write_u8(254)?;
            self.write_u8((len & 0xff) as u8)?;
            self.write_u8(((len >> 8) & 0xff) as u8)?;
            self.write_u8(((len >> 16) & 0xff) as u8)?;
        }
        self.buf.extend_from_slice(data);
        let prefix = if len < 254 { 1 } else { 4 };
        let pad = (4 - ((prefix + len) % 4)) % 4;
        for _ in 0..pad {
            self.buf.push(0);
        }
        Ok(())
    }

    /// Tulis field `string`.
    pub fn write_string(&mut self, value: &str) -> Result<(), CodecError> {
        self.write_bytes(value.as_bytes())
    }

    /// Tulis `Bool` (ctor terkotak).
    pub fn write_bool(&mut self, value: bool) -> Result<(), CodecError> {
        self.write_u32(if value { BOOL_TRUE } else { BOOL_FALSE })
    }

    /// Tulis header vector terkotak + jumlah elemen.
    pub fn write_vector_len(&mut self, count: usize) -> Result<(), CodecError> {
        if count > MAX_VECTOR_LEN {
            return Err(CodecError::VectorLimit {
                count,
                max: MAX_VECTOR_LEN,
            });
        }
        self.write_u32(VECTOR_CTOR)?;
        self.write_u32(count as u32)
    }

    /// Tulis `flags`.
    pub fn write_flags(&mut self, flags: Flags) -> Result<(), CodecError> {
        self.write_u32(flags.to_bits())
    }

    /// Konsumsi penulis menjadi buffer mentah.
    pub fn into_vec(self) -> Vec<u8> {
        self.buf
    }
}

impl Default for Writer {
    fn default() -> Self {
        Self::new()
    }
}

/// Kumpulan bit `flags`/`flags2` (32 bit).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Flags(u32);

impl Flags {
    /// Dari potongan bit mentah.
    pub fn from_bits(bits: u32) -> Self {
        Self(bits)
    }

    /// Potongan bit mentah.
    pub fn to_bits(self) -> u32 {
        self.0
    }

    /// Ambil bit ke-`index` (di luar 0..32 selalu `false`, tanpa panik).
    pub fn get(self, index: u32) -> bool {
        if index < 32 {
            (self.0 >> index) & 1 == 1
        } else {
            false
        }
    }

    /// Set bit ke-`index` bila `present`; no-op di luar 0..32.
    pub fn set(&mut self, index: u32, present: bool) {
        if index < 32 {
            if present {
                self.0 |= 1 << index;
            } else {
                self.0 &= !(1 << index);
            }
        }
    }
}

impl fmt::Display for Flags {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:#010x}", self.0)
    }
}
