//! Error terkunci `mtproto-client` (Master Prompt §6.3 — thiserror, tanpa
//! string bebas sebagai satu-satunya informasi).

use mtproto_core::CoreError;

/// Error protokol/klien. `FLOOD_WAIT` dan migrasi DC BUKAN error — mereka
/// sampai sebagai [`crate::Event`] terstruktur.
#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    /// Error dari mesin protokol inti (`mtproto-core`).
    #[error("protokol inti: {0}")]
    Core(#[from] CoreError),

    /// Pemanggil melanggar urutan fase state machine.
    #[error("fase tidak sah: {0}")]
    Phase(&'static str),

    /// `bad_msg_notification` dengan kode yang tidak ditangani engine.
    #[error("kode bad_msg_notification tidak ditangani: {0}")]
    BadMsgCode(i32),

    /// Pool entropy habis sebelum pesan selesai dibungkus.
    #[error("pool entropy habis — suplai entropy baru diperlukan")]
    EntropyExhausted,

    /// RPC diajukan sebelum sesi terautentikasi (`Ready`).
    #[error("sesi belum siap (handshake belum selesai)")]
    NotReady,

    /// Pesan masuk tidak konsisten dengan state sesi.
    #[error("state sesi tidak konsisten: {0}")]
    Session(&'static str),

    /// Kegagalan transport (TCP putus/tulis-baca gagal/timeout koneksi).
    #[error("transport: {0}")]
    Transport(String),

    /// RPC tidak selesai dalam batas waktu (detik).
    #[error("rpc timeout setelah {0} dtk")]
    Timeout(u64),

    /// `rpc_error` server yang bukan flood-wait/migrasi.
    #[error("rpc error {code}: {message}")]
    Rpc {
        /// Kode error Telegram.
        code: i32,
        /// Pesan error mentah (mis. `PHONE_CODE_INVALID`).
        message: String,
    },

    /// `FLOOD_WAIT_X` / `FLOOD_PREMIUM_WAIT_X` terstruktur (bukan kegagalan
    /// permanen — pemanggil boleh mencoba lagi setelah jeda).
    #[error("flood wait {seconds} dtk (premium={premium})")]
    FloodWait {
        /// Detik cooldown.
        seconds: u64,
        /// True bila varian premium.
        premium: bool,
    },

    /// Server meminta pindah DC (`*_MIGRATE_X`).
    #[error("migrasi DC diperlukan: {kind:?} ke DC {dc}")]
    Migrate {
        /// Jenis migrasi.
        kind: crate::engine::MigrateKind,
        /// DC tujuan.
        dc: i32,
    },

    /// Objek TL dari server tidak dikenal parser (constructor asing/rusak).
    #[error("objek TL tak terduga: {0}")]
    UnexpectedObject(String),
}
