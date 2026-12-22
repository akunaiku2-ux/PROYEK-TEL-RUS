//! `mtproto-core` — implementasi MTProto 2.0 100% sans-IO.
//!
//! Seluruh state machine berupa fungsi murni input byte + waktu logis (Master Prompt §8):
//! framing/obfuscation transport, handshake `auth_key` 2048-bit (proof-of-work `pq`,
//! RSA_PAD, validasi `dh_prime`/`g`, AES-256-IGE), record layer MTProto 2.0
//! (`msg_key`, anti-replay, urutan msg_id/seqno), kompresi `gzip_packed`, dan SRP-6a 2FA.
//!
//! Tidak ada I/O jaringan di crate ini — I/O hidup di `mtproto-client` (ADR 0002).
//! Seluruh entropi disuntikkan pemanggil; tidak ada panggilan RNG OS.
//!
//! Referensi: dokumentasi resmi <https://core.telegram.org/mtproto>. Vektor tes resmi
//! disalin ke `tests/fixtures/*.json` dan diverifikasi byte-per-byte di CI.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod binary;
pub mod dh;
pub mod gzip;
pub mod handshake;
pub mod ige;
pub mod kdf;
pub mod msg_id;
pub mod pq;
pub mod record;
pub mod rsa;
pub mod srp;

use thiserror::Error;

/// Batas ukuran hasil dekompresi `gzip_packed` (anti gzip-bomb, Master Prompt §19).
pub const GZIP_MAX_DECOMPRESSED_BYTES: usize = 32 * 1024 * 1024;

/// Ukuran blok AES (byte) — AES-IGE memproses kelipatan 16 byte.
pub const AES_BLOCK_BYTES: usize = 16;

/// Ukuran kunci AES-256 (byte).
pub const AES_KEY_BYTES: usize = 32;

/// Panjang auth key MTProto (2048 bit).
pub const AUTH_KEY_BYTES: usize = 256;

/// Panjang `msg_key` record layer MTProto 2.0.
pub const MSG_KEY_BYTES: usize = 16;

/// Panjang salt sesi (`server_salt`).
pub const SERVER_SALT_BYTES: usize = 8;

// Invarian konstanta dikunci saat KOMPILASI (const assertion):
// gagal build bila dilanggar — lebih kuat dari unit test runtime, dan
// bebas dari clippy::assertions_on_constants tanpa perlu #[allow].
const _: () = {
    assert!(AES_BLOCK_BYTES == 16);
    assert!(AES_KEY_BYTES == 32);
    assert!(AUTH_KEY_BYTES == 256);
    assert!(MSG_KEY_BYTES == 16);
    assert!(SERVER_SALT_BYTES == 8);
    assert!(GZIP_MAX_DECOMPRESSED_BYTES == 32 * 1024 * 1024);
};

/// Error bertipe untuk seluruh modul mtproto-core (Master Prompt §7.6).
///
/// Tidak ada string bebas dari input, tidak ada error mentah bocor ke lapisan atas.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CoreError {
    /// Buffer kurang untuk membaca field berukuran `needed` byte.
    #[error("insufficient data: need {needed} bytes, have {available}")]
    Truncated {
        /// Jumlah byte yang dibutuhkan.
        needed: usize,
        /// Jumlah byte yang tersedia.
        available: usize,
    },
    /// Panjang buffer di luar spesifikasi protokol.
    #[error("invalid length: {0}")]
    InvalidLength(usize),
    /// Byte tak terduga saat membaca struktur data.
    #[error("unexpected byte: 0x{0:02x}")]
    UnexpectedByte(u8),
    /// String TL bukan UTF-8 valid.
    #[error("invalid UTF-8 in TL string")]
    InvalidUtf8,
    /// AES-256-IGE membutuhkan data kelipatan 16 byte.
    #[error("AES-256-IGE needs a multiple of 16 bytes, got {0}")]
    IgeNotBlockAligned(usize),
    /// `msg_key` hasil derivasi tidak cocok dengan `msg_key` paket.
    #[error("msg_key mismatch")]
    MsgKeyMismatch,
    /// `auth_key_id` tidak nol pada pesan yang diharapkan tak terenkripsi.
    #[error("expected unencrypted message (auth_key_id = 0)")]
    ExpectedUnencrypted,
    /// `auth_key_id` paket tidak cocok dengan auth_key yang dimiliki.
    #[error("auth_key_id mismatch")]
    AuthKeyIdMismatch,
    /// Padding di luar rentang 12..1024 byte atau tidak sejajar 16 byte.
    #[error("invalid padding: {0}")]
    InvalidPadding(&'static str),
    /// `msg_id` melanggar aturan paritas atau monotonisitas.
    #[error("invalid msg_id: {0}")]
    InvalidMsgId(&'static str),
    /// `msg_id` pernah terlihat (replay) atau berada di bawah jendela.
    #[error("msg_id replayed or below the stored window")]
    MsgIdReplayed,
    /// `msg_id` di luar jendela waktu (−300 detik lampau .. +30 detik masa depan).
    #[error("msg_id outside the allowed time window")]
    MsgIdTimeWindow,
    /// Faktorisasi `pq` (u128) tidak menemukan faktor prima.
    #[error("pq factorization failed")]
    PqFactorizationFailed,
    /// Tidak ada kunci RSA yang cocok dengan fingerprint yang ditawarkan server.
    #[error("unknown RSA key fingerprint {fingerprint:#018x}")]
    UnknownRsaKey {
        /// Fingerprint yang ditawarkan server (int64 little-endian).
        fingerprint: i64,
    },
    /// Data kunci RSA tidak memuat modulus yang valid.
    #[error("invalid RSA key: {0}")]
    InvalidRsaKey(&'static str),
    /// Ciphertext RSA harus lebih kecil dari modulus.
    #[error("RSA ciphertext not smaller than modulus")]
    RsaCiphertextTooLarge,
    /// Plaintext RSA harus lebih kecil dari modulus.
    #[error("RSA plaintext not smaller than modulus")]
    RsaPlaintextTooLarge,
    /// `dh_prime` gagal uji Miller–Rabin atau melanggar batas ukuran.
    #[error("DH: insecure prime: {0}")]
    DhInsecurePrime(&'static str),
    /// Residu generator `g` di luar {2..7}.
    #[error("DH: invalid generator residue: {0}")]
    DhInvalidResidue(&'static str),
    /// `g_a` di luar batas aman 2^1984 <= g_a <= p - 2^1984.
    #[error("DH: generator power out of safe range")]
    DhGOutOfRange,
    /// Nonce handshake tidak konsisten antar pesan.
    #[error("handshake: nonce mismatch")]
    HandshakeNonceMismatch,
    /// `new_nonce_hash` tidak cocok (deret byte salah pada byte ke-N).
    #[error("handshake: new_nonce hash mismatch (index {index})")]
    NewNonceHashMismatch {
        /// Indeks hash yang gagal (1, 2, atau 3).
        index: u8,
    },
    /// Constructor TL tak terduga pada pesan handshake.
    #[error("unexpected constructor {0:#010x}")]
    UnexpectedConstructor(u32),
    /// Metode handshake dipanggil sebelum prasyaratnya terpenuhi.
    #[error("handshake phase: {0}")]
    HandshakePhase(&'static str),
    /// SHA-1 `answer` pada `server_DH_params_ok` tidak cocok.
    #[error("handshake: answer SHA-1 mismatch")]
    AnswerHashMismatch,
    /// Server meminta pengulangan DH (`dh_gen_retry`).
    #[error("handshake: server meminta DH retry")]
    DhGenRetry,
    /// DH gagal di sisi server (`dh_gen_fail`).
    #[error("handshake: DH generation gagal")]
    DhGenFail,
    /// Langkah RSA_PAD gagal (hash, ukuran, atau entropi habis).
    #[error("RSA_PAD: {0}")]
    RsaPad(&'static str),
    /// Protokol SRP gagal pada langkah tertentu.
    #[error("SRP: {0}")]
    Srp(&'static str),
    /// Gzip melebihi batas ukuran atau stream rusak.
    #[error("gzip: {0}")]
    Gzip(&'static str),
    /// Melebihi batas ukuran maksimum yang diizinkan.
    #[error("size limit exceeded: {got} > {max}")]
    SizeLimit {
        /// Ukuran aktual.
        got: usize,
        /// Ukuran maksimum yang diizinkan.
        max: usize,
    },
}
