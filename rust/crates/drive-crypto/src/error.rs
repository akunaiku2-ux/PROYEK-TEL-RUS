//! Tipe error terstruktur `drive-crypto` (CORE-HC-05: tanpa string bebas).

/// Error format file TDE1 — semua jalur penolakan malformed/truncated ketat.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Tde1Error {
    /// 4 byte pertama bukan `b"TDE1"`.
    #[error("magic TDE1 tidak valid")]
    BadMagic,

    /// Versi format di luar yang didukung (perubahan format = ADR baru).
    #[error("versi TDE1 {got} tidak didukung (maksimum {supported})")]
    UnsupportedVersion {
        /// Versi yang ditemukan di header.
        got: u8,
        /// Versi tertinggi yang didukung build ini.
        supported: u8,
    },

    /// File berakhir di tengah field frame (truncation).
    #[error("frame terpotong pada offset {at}")]
    TruncatedFrame {
        /// Offset byte tempat kekurangan terdeteksi.
        at: u64,
    },

    /// `LEN_FIELD` di luar rentang sah (cipher < tag atau > batas frame).
    #[error("len field tidak sah: {raw:#010x}")]
    MalformedFrame {
        /// Nilai mentah `LEN_FIELD` u32 BE.
        raw: u32,
    },

    /// Tag AEAD tidak cocok — data rusak, disusun ulang, atau kunci salah.
    #[error("tag AEAD TDE1 tidak cocok (rusak/susun-ulang/salah kunci)")]
    AuthTagMismatch,

    /// EOF sebelum frame bertanda `is_last` — file terpotong.
    #[error("frame terakhir hilang (file terpotong)")]
    MissingLastFrame,

    /// Indeks frame melewati batas `u32` — nonce tidak boleh di-wrap (§10.3).
    #[error("indeks frame melewati batas u32 — buat file/kunci baru")]
    FrameIndexOverflow,

    /// Plain melebihi batas ukuran file TDE1.
    #[error("ukuran file melewati batas TDE1")]
    FileTooLarge,

    /// Gagal menghasilkan salt acak dari OS.
    #[error("CSPRNG OS tidak tersedia: {0}")]
    Entropy(String),

    /// Error I/O bawah (string agar turunan `Clone/Eq` tetap sah untuk tes).
    #[error("io TDE1: {0}")]
    Io(String),
}

impl From<std::io::Error> for Tde1Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e.to_string())
    }
}

/// Error blob backup kunci TDKB.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TdkbError {
    /// 4 byte pertama bukan `b"TDKB"`.
    #[error("magic TDKB tidak valid")]
    BadMagic,

    /// Versi blob di luar yang didukung.
    #[error("versi TDKB {got} tidak didukung")]
    UnsupportedVersion {
        /// Versi yang ditemukan.
        got: u8,
    },

    /// Iterasi di luar rentang aman 10.000..=10.000.000 — ditolak SEBELUM PBKDF2.
    #[error("iterasi {got} di luar rentang {min}..={max}")]
    IterationsOutOfRange {
        /// Nilai iterasi yang ditemukan/diminta.
        got: u64,
        /// Batas bawah rentang aman.
        min: u64,
        /// Batas atas rentang aman (anti-DoS).
        max: u64,
    },

    /// Passphrase salah — pesan generik, tanpa detail kunci (§10.4).
    #[error("passphrase salah")]
    PassphraseMismatch,

    /// Hint melebihi batas ukuran.
    #[error("hint melebihi {max} byte")]
    HintTooLong {
        /// Batas panjang hint.
        max: usize,
    },

    /// Tag AEAD header/konten tidak cocok (tamper atau passphrase salah).
    #[error("tag AEAD TDKB tidak cocok")]
    AuthTagMismatch,

    /// Struktur blob tidak konsisten (panjang melebihi buffer).
    #[error("blob TDKB terpotong atau strukturnya rusak")]
    MalformedBlob,

    /// Gagal menghasilkan salt/nonce acak dari OS.
    #[error("CSPRNG OS tidak tersedia: {0}")]
    Entropy(String),

}

/// Alias memudahkan pemakaian internal.
pub type Tde1Result<T> = Result<T, Tde1Error>;
/// Alias memudahkan pemakaian internal.
pub type TdkbResult<T> = Result<T, TdkbError>;
