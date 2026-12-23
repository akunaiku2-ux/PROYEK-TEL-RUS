//! TDE1 — format file terenkripsi frame-indexed AES-256-GCM (Master Prompt §10.2).
//!
//! Layout (terkunci oleh versi `0x01`; perubahan = ADR + versioning baru):
//!
//! ```text
//! header  : b"TDE1" (4B) || VERSION 0x01 (1B) || FILE_SALT (8B)          = 13B
//! frame   : LEN_FIELD u32 BE (bit 31 = isLast) || ciphertext + tag 16B
//! cipher  : AES-256-GCM(plain_frame), nonce = FILE_SALT(8) || idx u32 BE
//! aad     : version(1B) || idx u32 BE || is_last(1B)                      = 6B
//! ```
//!
//! - Plain per frame penuh: `1 MiB` (`1_048_576 B`).
//! - Frame penuh ter-encode: `4 + 1_048_576 + 16 = 1_048_596 B`.
//! - **Seek O(1):** `ciphertext_start = 13 + (offset / 1_048_576) * 1_048_596`.
//! - **File kosong:** header + SATU frame nol-byte bertanda `is_last`
//!   (membedakan file kosong sah dari file terpotong tepat setelah header).
//! - Frame terakhir boleh parsial (plain `< 1 MiB`); `is_last` wajib muncul
//!   sebelum EOF, kalau tidak: [`Tde1Error::MissingLastFrame`].
//! - Nonce unik per (salt, idx); idx `u32` tidak pernah di-wrap — overflow →
//!   [`Tde1Error::FrameIndexOverflow`] (§10.3).

use std::io::{Read, Seek, SeekFrom, Write};

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::aes::cipher::consts::U12;
use aes_gcm::{Aes256Gcm, Nonce};
use zeroize::Zeroize;

use crate::error::{Tde1Error, Tde1Result};

/// Magic 4 byte pembuka header.
pub const TDE1_MAGIC: &[u8; 4] = b"TDE1";
/// Versi format yang didukung build ini.
pub const TDE1_VERSION: u8 = 0x01;
/// Ukuran header penuh (byte).
pub const TDE1_HEADER_BYTES: usize = 13;
/// Plain per frame penuh: 1 MiB.
pub const FRAME_PLAIN_BYTES: usize = 1_048_576;
/// Tag AEAD AES-GCM (byte).
pub const TAG_BYTES: usize = 16;
/// Panjang `LEN_FIELD` (byte).
pub const LEN_FIELD_BYTES: usize = 4;
/// Encoded size frame penuh: 4 + 1 MiB + 16.
pub const ENCODED_FRAME_BYTES: u64 = (LEN_FIELD_BYTES + FRAME_PLAIN_BYTES + TAG_BYTES) as u64;
/// Batas indeks frame (nonce u32 — tidak boleh wrap).
pub const MAX_FRAME_INDEX: u32 = u32::MAX;
/// Batas ukuran file logis TDE1 (frame terakhir boleh parsial).
pub const MAX_FILE_BYTES: u64 = (MAX_FRAME_INDEX as u64 + 1) * FRAME_PLAIN_BYTES as u64;
/// Panjang salt per file (byte).
pub const FILE_SALT_BYTES: usize = 8;
/// Panjang AAD (byte).
pub const AAD_BYTES: usize = 6;
/// Maksimum cipher per frame (plain + tag).
const MAX_CIPHER_BYTES: u32 = (FRAME_PLAIN_BYTES + TAG_BYTES) as u32;
/// Minimum cipher per frame (tag saja — frame kosong terakhir).
const MIN_CIPHER_BYTES: u32 = TAG_BYTES as u32;
/// Bit penanda frame terakhir pada `LEN_FIELD`.
const LAST_BIT: u32 = 1 << 31;
/// Mask panjang cipher (31 bit bawah).
const LEN_MASK: u32 = !LAST_BIT;

/// Kunci konten TDE1 (32 byte) — zeroize saat drop; `Debug` tanpa secret.
#[derive(Clone)]
pub struct Tde1Key([u8; 32]);

impl Tde1Key {
    /// Bungkus byte kunci (harus 32 byte — divalidasi pemanggil).
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// Baca dari slice panjang tepat 32.
    pub fn try_from_slice(bytes: &[u8]) -> Result<Self, Tde1Error> {
        let arr: [u8; 32] = bytes.try_into().map_err(|_| Tde1Error::AuthTagMismatch)?;
        Ok(Self(arr))
    }

    /// Referensi byte kunci — HANYA untuk konstruksi cipher internal.
    pub(crate) fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl Drop for Tde1Key {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl std::fmt::Debug for Tde1Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Tde1Key(<redacted>)")
    }
}

/// Posisi logis seek: indeks frame + offset di dalam plain frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FramePos {
    /// Indeks frame (0-based).
    pub frame_index: u64,
    /// Offset byte di dalam plain frame.
    pub inner_offset: usize,
}

/// Rumus seek O(1) — divalidasi tes terhadap encoding aktual (§10.2).
#[must_use]
pub const fn frame_layout(offset: u64) -> FramePos {
    FramePos {
        frame_index: offset / FRAME_PLAIN_BYTES as u64,
        inner_offset: (offset % FRAME_PLAIN_BYTES as u64) as usize,
    }
}

/// Offset cipher frame `idx` (semua frame sebelumnya penuh).
#[must_use]
pub const fn ciphertext_start(frame_index: u64) -> u64 {
    TDE1_HEADER_BYTES as u64 + frame_index * ENCODED_FRAME_BYTES
}

/// Total ukuran ter-encode file untuk plain `plain_len` (semua frame kecuali
/// terakhir penuh; kosong = 1 frame nol-byte).
#[must_use]
pub fn encoded_file_size(plain_len: u64) -> u64 {
    if plain_len == 0 {
        return TDE1_HEADER_BYTES as u64 + LEN_FIELD_BYTES as u64 + TAG_BYTES as u64;
    }
    let full = plain_len / FRAME_PLAIN_BYTES as u64;
    let rem = plain_len % FRAME_PLAIN_BYTES as u64;
    let mut size =
        (TDE1_HEADER_BYTES as u64).saturating_add(full.saturating_mul(ENCODED_FRAME_BYTES));
    if rem > 0 {
        size = size.saturating_add(LEN_FIELD_BYTES as u64 + rem + TAG_BYTES as u64);
    }
    size
}

/// AES-256-GCM per frame.
fn seal_frame(
    key: &Tde1Key,
    salt: &[u8; FILE_SALT_BYTES],
    frame_index: u32,
    is_last: bool,
    plain: &[u8],
) -> Result<Vec<u8>, Tde1Error> {
    let cipher =
        Aes256Gcm::new_from_slice(key.as_bytes()).map_err(|_| Tde1Error::AuthTagMismatch)?;
    let mut nonce_bytes = [0u8; 12];
    nonce_bytes[..FILE_SALT_BYTES].copy_from_slice(salt);
    nonce_bytes[FILE_SALT_BYTES..].copy_from_slice(&frame_index.to_be_bytes());
    let nonce =
        <&Nonce<U12>>::try_from(&nonce_bytes[..]).map_err(|_| Tde1Error::AuthTagMismatch)?;
    let aad = aad_bytes(TDE1_VERSION, frame_index, is_last);
    cipher
        .encrypt(
            nonce,
            Payload {
                msg: plain,
                aad: &aad,
            },
        )
        .map_err(|_| Tde1Error::AuthTagMismatch)
}

/// Buka satu frame; tag gagal → [`Tde1Error::AuthTagMismatch`].
fn open_frame(
    key: &Tde1Key,
    salt: &[u8; FILE_SALT_BYTES],
    frame_index: u32,
    is_last: bool,
    cipher: &[u8],
) -> Result<Vec<u8>, Tde1Error> {
    let c = Aes256Gcm::new_from_slice(key.as_bytes()).map_err(|_| Tde1Error::AuthTagMismatch)?;
    let mut nonce_bytes = [0u8; 12];
    nonce_bytes[..FILE_SALT_BYTES].copy_from_slice(salt);
    nonce_bytes[FILE_SALT_BYTES..].copy_from_slice(&frame_index.to_be_bytes());
    let nonce =
        <&Nonce<U12>>::try_from(&nonce_bytes[..]).map_err(|_| Tde1Error::AuthTagMismatch)?;
    let aad = aad_bytes(TDE1_VERSION, frame_index, is_last);
    c.decrypt(
        nonce,
        Payload {
            msg: cipher,
            aad: &aad,
        },
    )
    .map_err(|_| Tde1Error::AuthTagMismatch)
}

/// AAD 6 byte: version || idx BE || is_last.
fn aad_bytes(version: u8, frame_index: u32, is_last: bool) -> [u8; AAD_BYTES] {
    let mut aad = [0u8; AAD_BYTES];
    aad[0] = version;
    aad[1..5].copy_from_slice(&frame_index.to_be_bytes());
    aad[5] = u8::from(is_last);
    aad
}

/// Salt acak 8 byte dari CSPRNG OS (unik per file → nonce unik per key scope).
pub fn random_file_salt() -> Result<[u8; FILE_SALT_BYTES], Tde1Error> {
    let mut salt = [0u8; FILE_SALT_BYTES];
    getrandom::fill(&mut salt).map_err(|e| Tde1Error::Entropy(e.to_string()))?;
    Ok(salt)
}

/// Penulis streaming TDE1.
///
/// Frame penuh di-seal begitu data BERIKUTNYA datang (supaya `is_last` akurat);
/// `finish()` menutup sisa buffer (penuh atau parsial) sebagai frame terakhir.
pub struct Tde1Writer<W: Write> {
    inner: W,
    key: Tde1Key,
    salt: [u8; FILE_SALT_BYTES],
    buffer: Vec<u8>,
    frame_index: u64,
    plain_written: u64,
    finished: bool,
}

impl<W: Write> Tde1Writer<W> {
    /// Tulis header dan siapkan penulis dengan salt tetap (dari luar — mis.
    /// determinisme tes) — salt acak: [`Tde1Writer::begin_random_salt`].
    pub fn begin(inner: W, key: Tde1Key, salt: [u8; FILE_SALT_BYTES]) -> Tde1Result<Self> {
        let mut w = Self {
            inner,
            key,
            salt,
            buffer: Vec::with_capacity(FRAME_PLAIN_BYTES),
            frame_index: 0,
            plain_written: 0,
            finished: false,
        };
        w.write_header()?;
        Ok(w)
    }

    /// Seperti [`begin`](Self::begin) tetapi salt diambil dari CSPRNG OS.
    pub fn begin_random_salt(inner: W, key: Tde1Key) -> Tde1Result<Self> {
        let salt = random_file_salt()?;
        Self::begin(inner, key, salt)
    }

    fn write_header(&mut self) -> Tde1Result<()> {
        self.inner.write_all(TDE1_MAGIC)?;
        self.inner.write_all(&[TDE1_VERSION])?;
        self.inner.write_all(&self.salt)?;
        Ok(())
    }

    fn seal_pending(&mut self, is_last: bool) -> Tde1Result<()> {
        if self.frame_index > u64::from(MAX_FRAME_INDEX) {
            return Err(Tde1Error::FrameIndexOverflow);
        }
        let idx = self.frame_index as u32;
        let cipher = seal_frame(&self.key, &self.salt, idx, is_last, &self.buffer)?;
        let raw = (cipher.len() as u32) | if is_last { LAST_BIT } else { 0 };
        self.inner.write_all(&raw.to_be_bytes())?;
        self.inner.write_all(&cipher)?;
        self.buffer.clear();
        self.frame_index += 1;
        Ok(())
    }

    /// Terima plain — buffer 1 MiB, seal otomatis saat frame berikutnya mulai.
    pub fn write_plain(&mut self, mut data: &[u8]) -> Tde1Result<()> {
        if self.finished {
            return Err(Tde1Error::Io(
                std::io::Error::other("penulis TDE1 sudah finish").to_string(),
            ));
        }
        self.plain_written = self
            .plain_written
            .checked_add(data.len() as u64)
            .ok_or(Tde1Error::FileTooLarge)?;
        if self.plain_written > MAX_FILE_BYTES {
            return Err(Tde1Error::FileTooLarge);
        }
        while !data.is_empty() {
            let space = FRAME_PLAIN_BYTES - self.buffer.len();
            let take = space.min(data.len());
            self.buffer.extend_from_slice(&data[..take]);
            data = &data[take..];
            if self.buffer.len() == FRAME_PLAIN_BYTES && !data.is_empty() {
                self.seal_pending(false)?;
            }
        }
        Ok(())
    }

    /// Tutup file: frame sisa (termasuk nol-byte bila kosong) jadi `is_last`.
    pub fn finish(mut self) -> Tde1Result<W> {
        self.finish_inner()?;
        Ok(self.inner)
    }

    fn finish_inner(&mut self) -> Tde1Result<()> {
        if self.finished {
            return Ok(());
        }
        self.seal_pending(true)?;
        self.finished = true;
        self.inner.flush()?;
        Ok(())
    }

    /// Jumlah plain yang sudah diterima (byte).
    #[must_use]
    pub fn plain_written(&self) -> u64 {
        self.plain_written
    }

    /// Salt file (untuk penyimpanan metadata).
    #[must_use]
    pub fn salt(&self) -> [u8; FILE_SALT_BYTES] {
        self.salt
    }
}

/// Pembaca streaming TDE1 dengan seek O(1) ke offset plain.
pub struct Tde1Reader<R: Read + Seek> {
    inner: R,
    key: Tde1Key,
    salt: [u8; FILE_SALT_BYTES],
    frame_index: u64,
    /// Posisi plain virtual (hasil seek/read).
    plain_pos: u64,
    /// Plain frame saat ini yang sudah didekripsi (cache per frame).
    frame_plain: Vec<u8>,
    /// Offset di dalam `frame_plain`.
    frame_inner: usize,
    /// Frame saat ini sudah habis dibaca.
    frame_exhausted: bool,
    /// Sudah menemui frame `is_last`.
    saw_last: bool,
}

impl<R: Read + Seek> Tde1Reader<R> {
    /// Buka dan validasi header; posisi awal = frame pertama.
    pub fn open(mut inner: R, key: Tde1Key) -> Tde1Result<Self> {
        let mut header = [0u8; TDE1_HEADER_BYTES];
        inner.read_exact(&mut header)?;
        if &header[..4] != TDE1_MAGIC {
            return Err(Tde1Error::BadMagic);
        }
        if header[4] != TDE1_VERSION {
            return Err(Tde1Error::UnsupportedVersion {
                got: header[4],
                supported: TDE1_VERSION,
            });
        }
        let mut salt = [0u8; FILE_SALT_BYTES];
        salt.copy_from_slice(&header[5..TDE1_HEADER_BYTES]);
        Ok(Self {
            inner,
            key,
            salt,
            frame_index: 0,
            plain_pos: 0,
            frame_plain: Vec::new(),
            frame_inner: 0,
            frame_exhausted: true,
            saw_last: false,
        })
    }

    /// Baca + dekripsi frame berikutnya ke cache; `false` bila sudah `is_last`.
    fn load_next_frame(&mut self) -> Tde1Result<bool> {
        if self.saw_last {
            return Ok(false);
        }
        if self.frame_index > u64::from(MAX_FRAME_INDEX) {
            return Err(Tde1Error::FrameIndexOverflow);
        }
        let mut len_raw = [0u8; LEN_FIELD_BYTES];
        let start = ciphertext_start(self.frame_index);
        match self.inner.read_exact(&mut len_raw) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                return Err(Tde1Error::MissingLastFrame);
            }
            Err(e) => return Err(Tde1Error::Io(e.to_string())),
        }
        let raw = u32::from_be_bytes(len_raw);
        let is_last = raw & LAST_BIT != 0;
        let cipher_len = raw & LEN_MASK;
        if !(MIN_CIPHER_BYTES..=MAX_CIPHER_BYTES).contains(&cipher_len) {
            return Err(Tde1Error::MalformedFrame { raw });
        }
        let mut cipher = vec![0u8; cipher_len as usize];
        self.inner.read_exact(&mut cipher).map_err(|e| {
            if e.kind() == std::io::ErrorKind::UnexpectedEof {
                Tde1Error::TruncatedFrame { at: start }
            } else {
                Tde1Error::Io(e.to_string())
            }
        })?;
        let idx_u32: u32 = self
            .frame_index
            .try_into()
            .map_err(|_| Tde1Error::FrameIndexOverflow)?;
        let plain = open_frame(&self.key, &self.salt, idx_u32, is_last, &cipher)?;
        self.frame_plain = plain;
        self.frame_inner = 0;
        self.frame_exhausted = false;
        if is_last {
            self.saw_last = true;
        }
        self.frame_index += 1;
        Ok(true)
    }

    /// Baca sampai `buf` penuh atau EOF logis — implementasi `Read`.
    pub fn read_plain(&mut self, buf: &mut [u8]) -> Tde1Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let mut filled = 0usize;
        while filled < buf.len() {
            if self.frame_exhausted {
                if self.saw_last {
                    break;
                }
                if !self.load_next_frame()? {
                    break;
                }
            }
            let avail = &self.frame_plain[self.frame_inner..];
            let take = avail.len().min(buf.len() - filled);
            buf[filled..filled + take].copy_from_slice(&avail[..take]);
            self.frame_inner += take;
            filled += take;
            if self.frame_inner >= self.frame_plain.len() {
                self.frame_exhausted = true;
            }
            self.plain_pos += take as u64;
        }
        Ok(filled)
    }

    /// Seek absolut ke offset plain — MATEMATIKA O(1) (§10.2): lompat frame
    /// langsung ke `13 + idx * 1_048_596`, dekripsi hanya frame itu.
    pub fn seek_plain(&mut self, offset: u64) -> Tde1Result<u64> {
        if offset > MAX_FILE_BYTES {
            return Err(Tde1Error::FileTooLarge);
        }
        let pos = frame_layout(offset);
        // File kosong = tepat 1 frame nol-byte: offset 0 valid, >0 tidak.
        let seek_to = ciphertext_start(pos.frame_index);
        self.inner.seek(SeekFrom::Start(seek_to))?;
        self.frame_index = pos.frame_index;
        self.frame_plain.clear();
        self.frame_inner = 0;
        self.frame_exhausted = true;
        self.saw_last = false;
        self.plain_pos = offset;
        if pos.frame_index > 0 || pos.inner_offset > 0 {
            // Pastikan frame ada; load men-validasi is_last/ukuran.
            if !self.load_next_frame()? {
                // Melewati frame terakhir — offset di luar isi.
                return Err(Tde1Error::TruncatedFrame { at: seek_to });
            }
            if pos.inner_offset > self.frame_plain.len() {
                return Err(Tde1Error::TruncatedFrame { at: seek_to });
            }
            self.frame_inner = pos.inner_offset;
        }
        Ok(offset)
    }

    /// Offset plain saat ini.
    #[must_use]
    pub fn plain_position(&self) -> u64 {
        self.plain_pos
    }

    /// Salt dari header (metadata).
    #[must_use]
    pub fn salt(&self) -> [u8; FILE_SALT_BYTES] {
        self.salt
    }

    /// Akses I/O bawah (mis. untuk memindai ukuran ter-encode).
    pub fn into_inner(self) -> R {
        self.inner
    }
}

impl<R: Read + Seek> Read for Tde1Reader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.read_plain(buf)
            .map_err(|e| std::io::Error::other(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rumus O(1) konsisten dengan `encoded_file_size` total.
    #[test]
    fn layout_total_konsisten() {
        for plain in [
            0u64,
            1,
            FRAME_PLAIN_BYTES as u64 - 1,
            FRAME_PLAIN_BYTES as u64,
        ] {
            let total = encoded_file_size(plain);
            if plain == 0 {
                assert_eq!(total, 33);
                continue;
            }
            let last = frame_layout(plain - 1);
            let end = ciphertext_start(last.frame_index)
                + LEN_FIELD_BYTES as u64
                + (plain - last.frame_index * FRAME_PLAIN_BYTES as u64)
                + TAG_BYTES as u64;
            assert_eq!(total, end, "plain={plain}");
        }
    }

    /// Frame penuh = 1_048_596 byte ter-encode.
    #[test]
    fn encoded_full_frame_size() {
        assert_eq!(ENCODED_FRAME_BYTES, 1_048_596);
        assert_eq!(ciphertext_start(0), 13);
        assert_eq!(ciphertext_start(1), 13 + 1_048_596);
    }
}
