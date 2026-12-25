//! Lapisan payload terenkripsi MTProto 2.0 — padding 12..1024 byte, `msg_key`
//! (128 bit tengah SHA-256), dan AES-256-IGE. Struktur `encrypted_data`
//! (dokumen resmi): `salt(8) || session_id(8) || message_id(8) || seq_no(4)
//! || message_data_length(4) || message_data || padding(12..1024)`.
//!
//! Pesan luar: `auth_key_id(8) || msg_key(16) || AES-256-IGE(inner)`.
//! Pesan tak terenkripsi (`auth_key_id = 0`) dipakai saat handshake.

use std::fmt;

use subtle::ConstantTimeEq;
use zeroize::Zeroize;

use crate::binary::{ByteReader, ByteWriter};
use crate::ige;
use crate::kdf;
use crate::kdf::Direction;
use crate::{AUTH_KEY_BYTES, CoreError, MSG_KEY_BYTES, SERVER_SALT_BYTES};

/// Padding minimum (byte) pada record layer MTProto 2.0.
pub const PADDING_MIN: usize = 12;
/// Padding maksimum (byte) pada record layer MTProto 2.0.
pub const PADDING_MAX: usize = 1024;
/// Panjang prefix inner: salt + session_id + msg_id + seq_no + len.
const INNER_PREFIX: usize = SERVER_SALT_BYTES + 8 + 8 + 4 + 4;

/// Parameter pesan untuk [`RecordLayer::seal`].
#[derive(Debug, Clone, Copy)]
pub struct SealParams<'a> {
    /// Arah pesan (x = 0 klien→server, x = 8 server→klien).
    pub direction: Direction,
    /// Server salt sesi (8 byte).
    pub server_salt: [u8; SERVER_SALT_BYTES],
    /// Session id sesi.
    pub session_id: u64,
    /// Message id (paritas: genap untuk klien, ganjil untuk server).
    pub msg_id: u64,
    /// Sequence number sesi.
    pub seq_no: u32,
    /// Isi pesan (objek TL terserialisasi).
    pub body: &'a [u8],
    /// Byte acak untuk padding (minimal sepanjang yang dibutuhkan).
    pub padding: &'a [u8],
}

/// Hasil dekripsi dan verifikasi satu pesan terenkripsi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OuterMessage {
    /// Server salt sesi (8 byte).
    pub server_salt: [u8; SERVER_SALT_BYTES],
    /// Session id pesan.
    pub session_id: u64,
    /// Message id pesan.
    pub msg_id: u64,
    /// Sequence number pesan.
    pub seq_no: u32,
    /// Isi pesan (objek TL).
    pub body: Vec<u8>,
}

/// Pesan tak terenkripsi (`auth_key_id = 0`) untuk fase handshake.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnencryptedMessage {
    /// Message id pesan.
    pub msg_id: u64,
    /// Isi pesan (objek TL handshake).
    pub body: Vec<u8>,
}

/// Lapisan record dengan satu auth_key (arah per pemanggilan).
///
/// Menyimpan salinan auth_key dan meng-zeroize saat di-drop; Debug disamarkan
/// agar kunci tidak bocor ke log.
pub struct RecordLayer {
    auth_key: [u8; AUTH_KEY_BYTES],
}

impl RecordLayer {
    /// Buat lapisan dari auth_key 256 byte (disalin ke dalam struct).
    pub fn new(auth_key: &[u8]) -> Result<Self, CoreError> {
        if auth_key.len() != AUTH_KEY_BYTES {
            return Err(CoreError::InvalidLength(auth_key.len()));
        }
        let mut key = [0u8; AUTH_KEY_BYTES];
        key.copy_from_slice(auth_key);
        Ok(Self { auth_key: key })
    }

    /// `auth_key_id` lapisan ini (untuk memverifikasi paket masuk).
    pub fn auth_key_id(&self) -> Result<i64, CoreError> {
        kdf::auth_key_id(&self.auth_key)
    }

    /// Auth key 256 byte (untuk persistensi sesi oleh pemanggil; pemanggil
    /// bertanggung jawab menyimpan material ini terenkripsi).
    #[must_use]
    pub fn auth_key(&self) -> [u8; AUTH_KEY_BYTES] {
        self.auth_key
    }


    /// Bungkus pesan: bangun inner, derivasi kunci, AES-256-IGE, lalu
    /// `auth_key_id || msg_key || encrypted_data`.
    pub fn seal(&self, params: &SealParams) -> Result<Vec<u8>, CoreError> {
        let id = kdf::auth_key_id(&self.auth_key)?;
        if params.body.len() > u32::MAX as usize {
            return Err(CoreError::SizeLimit {
                got: params.body.len(),
                max: u32::MAX as usize,
            });
        }
        let pad_len = padding_len(params.body.len());
        if params.padding.len() < pad_len {
            return Err(CoreError::Truncated {
                needed: pad_len,
                available: params.padding.len(),
            });
        }
        let mut inner = ByteWriter::with_capacity(INNER_PREFIX + params.body.len() + pad_len);
        inner.write_bytes(&params.server_salt);
        inner.write_u64(params.session_id);
        inner.write_u64(params.msg_id);
        inner.write_u32(params.seq_no);
        inner.write_u32(params.body.len() as u32);
        inner.write_bytes(params.body);
        inner.write_bytes(&params.padding[..pad_len]);
        let mut inner = inner.into_vec();
        let keys = kdf::derive(&self.auth_key, params.direction, &inner)?;
        ige::encrypt(&keys.aes_key, &keys.aes_iv, &mut inner)?;
        let mut out = ByteWriter::with_capacity(8 + MSG_KEY_BYTES + inner.len());
        out.write_i64(id);
        out.write_bytes(&keys.msg_key);
        out.write_bytes(&inner);
        inner.zeroize();
        Ok(out.into_vec())
    }

    /// Buka paket: cek `auth_key_id`, derivasi dari `msg_key` paket, dekripsi
    /// AES-256-IGE, verifikasi `msg_key` (constant-time), lalu parse inner.
    pub fn open(&self, direction: Direction, packet: &[u8]) -> Result<OuterMessage, CoreError> {
        let expected_id = kdf::auth_key_id(&self.auth_key)?;
        let mut reader = ByteReader::new(packet);
        let packet_id = reader.read_i64()?;
        if packet_id != expected_id {
            return Err(CoreError::AuthKeyIdMismatch);
        }
        let mut msg_key = [0u8; MSG_KEY_BYTES];
        msg_key.copy_from_slice(reader.read_bytes(MSG_KEY_BYTES)?);
        let encrypted_len = reader.remaining();
        let mut inner = reader.read_bytes(encrypted_len)?.to_vec();
        if !inner.len().is_multiple_of(crate::AES_BLOCK_BYTES) {
            return Err(CoreError::IgeNotBlockAligned(inner.len()));
        }
        if inner.len() < INNER_PREFIX + PADDING_MIN {
            return Err(CoreError::InvalidLength(inner.len()));
        }
        let aes = kdf::derive_aes(&self.auth_key, direction, &msg_key)?;
        ige::decrypt(&aes.aes_key, &aes.aes_iv, &mut inner)?;
        let expected_key = kdf::compute_msg_key(&self.auth_key, direction, &inner)?;
        if expected_key.ct_eq(&msg_key).unwrap_u8() != 1 {
            return Err(CoreError::MsgKeyMismatch);
        }
        let mut inner_reader = ByteReader::new(&inner);
        let mut server_salt = [0u8; SERVER_SALT_BYTES];
        server_salt.copy_from_slice(inner_reader.read_bytes(SERVER_SALT_BYTES)?);
        let session_id = inner_reader.read_u64()?;
        let msg_id = inner_reader.read_u64()?;
        let seq_no = inner_reader.read_u32()?;
        let body_len = inner_reader.read_u32()? as usize;
        let body = inner_reader.read_bytes(body_len)?.to_vec();
        let pad_len = inner_reader.remaining();
        inner_reader.read_bytes(pad_len)?;
        check_padding(pad_len)?;
        if !(INNER_PREFIX + body_len + pad_len).is_multiple_of(crate::AES_BLOCK_BYTES) {
            return Err(CoreError::InvalidPadding("total not divisible by 16"));
        }
        inner_reader.finish()?;
        inner.zeroize();
        Ok(OuterMessage {
            server_salt,
            session_id,
            msg_id,
            seq_no,
            body,
        })
    }
}

impl fmt::Debug for RecordLayer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RecordLayer")
            .field("auth_key", &"[redacted]")
            .finish()
    }
}

impl Drop for RecordLayer {
    fn drop(&mut self) {
        self.auth_key.zeroize();
    }
}

/// Panjang padding terkecil >= [`PADDING_MIN`] yang menyelaraskan
/// `body + padding` ke kelipatan 16 byte (hasil selalu 12..=31).
fn padding_len(body_len: usize) -> usize {
    let mut pad = (16 - (body_len % 16)) % 16;
    if pad < PADDING_MIN {
        pad += 16;
    }
    pad
}

fn check_padding(pad_len: usize) -> Result<(), CoreError> {
    if !(PADDING_MIN..=PADDING_MAX).contains(&pad_len) {
        return Err(CoreError::InvalidPadding("outside 12..=1024"));
    }
    Ok(())
}

/// Bangun pesan tak terenkripsi: `auth_key_id=0 || msg_id || len || body`.
pub fn seal_unencrypted(msg_id: u64, body: &[u8]) -> Result<Vec<u8>, CoreError> {
    if body.len() > u32::MAX as usize {
        return Err(CoreError::SizeLimit {
            got: body.len(),
            max: u32::MAX as usize,
        });
    }
    let mut out = ByteWriter::with_capacity(16 + body.len());
    out.write_u64(0);
    out.write_u64(msg_id);
    out.write_u32(body.len() as u32);
    out.write_bytes(body);
    Ok(out.into_vec())
}

/// Baca pesan tak terenkripsi; gagal bila `auth_key_id != 0`.
pub fn open_unencrypted(packet: &[u8]) -> Result<UnencryptedMessage, CoreError> {
    let mut reader = ByteReader::new(packet);
    let id = reader.read_u64()?;
    if id != 0 {
        return Err(CoreError::ExpectedUnencrypted);
    }
    let msg_id = reader.read_u64()?;
    let body_len = reader.read_u32()? as usize;
    let body = reader.read_bytes(body_len)?.to_vec();
    reader.finish()?;
    Ok(UnencryptedMessage { msg_id, body })
}
