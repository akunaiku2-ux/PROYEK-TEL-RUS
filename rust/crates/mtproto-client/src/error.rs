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
}
