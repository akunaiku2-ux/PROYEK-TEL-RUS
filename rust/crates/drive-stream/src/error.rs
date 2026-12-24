//! Error typed `drive-stream`.

use thiserror::Error;

/// Kegagalan operasi stream.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum StreamError {
    /// Bind bukan loopback (§15.1 — ditolak keras).
    #[error("hanya loopback 127.0.0.1 yang diizinkan, bukan {0}")]
    NotLoopback(String),

    /// Token tidak dikenal / dicabut / kedaluwarsa → 403.
    #[error("token tidak valid")]
    InvalidToken,

    /// Header Range tidak sah / terlalu besar / overflow → 416 atau abaikan.
    #[error("range tidak sah: {0}")]
    InvalidRange(String),

    /// Metode tidak didukung → 405.
    #[error("metode {0} tidak didukung")]
    MethodNotAllowed(String),

    /// Klien putus (BrokenPipe/Reset) — BUKAN error fatal (§15.4).
    #[error("klien terputus")]
    ClientDisconnected,

    /// Server tutup / I/O internal.
    #[error("I/O: {0}")]
    Io(String),
}

impl From<std::io::Error> for StreamError {
    fn from(e: std::io::Error) -> Self {
        use std::io::ErrorKind;
        match e.kind() {
            ErrorKind::BrokenPipe
            | ErrorKind::ConnectionReset
            | ErrorKind::ConnectionAborted
            | ErrorKind::UnexpectedEof => Self::ClientDisconnected,
            _ => Self::Io(e.to_string()),
        }
    }
}
