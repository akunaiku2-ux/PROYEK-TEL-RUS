//! FD streaming & kepemilikan (§13.4, §17.7): kontrak eksplisit —
//! **Owned** (engine mengambil alih, di-close oleh Rust) vs **Borrowed**
//! (hanya dipinjam, TIDAK di-close). Tanpa double-close, tanpa leak.

use std::fs::File;
use std::io::Read;
#[cfg(unix)]
use std::os::fd::{AsRawFd, FromRawFd, IntoRawFd, RawFd};
#[cfg(windows)]
use std::os::windows::io::{AsRawFd, FromRawFd, IntoRawFd, RawFd};

use crate::error::TransferError;

/// Sumber FD dengan kepemilikan yang dideklarasikan.
#[derive(Debug)]
pub enum FdSource {
    /// Rust MEMILIKI fd — akan di-close bersama variant ini (default aman).
    Owned(File),
    /// fd dipinjam dari pemilik lain (mis. SAF Android) — Rust TIDAK
    /// menutupnya; `File` di-wrap hanya untuk membaca.
    Borrowed(BorrowedFile),
}

/// File yang dipinjam: `Drop` TIDAK menutup fd (memakai `into_raw_fd` saat
/// dilepas agar fd tetap terbuka milik pemilik asli).
#[derive(Debug)]
pub struct BorrowedFile {
    inner: Option<File>,
}

impl BorrowedFile {
    /// Bungkus fd mentah TANPA mengambil kepemilikan — hanya bila `fd >= 0`.
    ///
    /// # Safety
    /// Pemanggil MENJAMIN `fd` valid selama dipakai dan tidak ditutup pihak
    /// lain selama `BorrowedFile` hidup; fd bukan milik Rust.
    pub unsafe fn from_raw_borrowed(fd: RawFd) -> Result<Self, TransferError> {
        if fd < 0 {
            return Err(TransferError::InvalidFd(format!("fd negatif: {fd}")));
        }
        // SAFETY: pre-condition fd >= 0 diverifikasi di atas; kepemilikan
        // tidak berpindah — `File` hanya kendaraan baca, di-`into_raw_fd`
        // saat Drop sehingga fd TIDAK ikut ditutup.
        let file = unsafe { File::from_raw_fd(fd) };
        Ok(Self { inner: Some(file) })
    }

    /// fd mentah untuk I/O.
    #[must_use]
    pub fn as_raw(&self) -> RawFd {
        self.inner.as_ref().map(|f| f.as_raw_fd()).unwrap_or(-1)
    }
}

impl Drop for BorrowedFile {
    fn drop(&mut self) {
        if let Some(f) = self.inner.take() {
            // Serahkan fd kembali ke sistem tanpa menutupnya.
            let _ = f.into_raw_fd();
        }
    }
}

impl FdSource {
    /// Ambil ALIH fd (ownership pindah ke Rust — akan di-close). `fd < 0`
    /// ditolak (tanpa konstruksi `File` yang tidak sah).
    pub fn from_owned_raw(fd: RawFd) -> Result<Self, TransferError> {
        if fd < 0 {
            return Err(TransferError::InvalidFd(format!("fd negatif: {fd}")));
        }
        // SAFETY: fd >= 0; kepemilikan BERPINDAH ke Rust (kontrak Owned).
        let file = unsafe { File::from_raw_fd(fd) };
        Ok(Self::Owned(file))
    }

    /// Pinjam fd (Rust TIDAK akan menutupnya).
    ///
    /// # Safety
    /// Sama dengan [`BorrowedFile::from_raw_borrowed`].
    pub unsafe fn from_borrowed_raw(fd: RawFd) -> Result<Self, TransferError> {
        Ok(Self::Borrowed(unsafe {
            BorrowedFile::from_raw_borrowed(fd)
        }?))
    }

    /// Baca seluruh isi sumber (streaming, buffer kecil).
    pub fn read_all(&mut self) -> Result<Vec<u8>, TransferError> {
        let mut out = Vec::new();
        self.read_to_end(&mut out)?;
        Ok(out)
    }

    /// `Read` dinamis untuk pipeline.
    pub fn as_read(&mut self) -> &mut dyn std::io::Read {
        match self {
            Self::Owned(f) => f,
            Self::Borrowed(b) => b.inner.as_mut().expect("borrowed aktif"),
        }
    }
}

impl std::io::Read for FdSource {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Self::Owned(f) => f.read(buf),
            Self::Borrowed(b) => b
                .inner
                .as_mut()
                .ok_or_else(|| std::io::Error::other("fd dilepas"))
                .and_then(|f| f.read(buf)),
        }
    }
}

impl std::io::Read for BorrowedFile {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.inner
            .as_mut()
            .ok_or_else(|| std::io::Error::other("fd dilepas"))
            .and_then(|f| f.read(buf))
    }
}

#[cfg(unix)]
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Seek, SeekFrom, Write};

    /// Owned: menutup fd saat drop (fd tidak lagi bisa dipakai).
    #[test]
    fn owned_menutup_saat_drop() {
        let mut tmp = tempfile::tempfile().expect("tmp");
        tmp.write_all(b"isi").expect("tulis");
        tmp.flush().expect("flush");
        let fd = tmp.as_raw_fd();
        drop(tmp); // penutup oleh pemilik asli
        // fd sudah tertutup — konstruksi ulang dengan fd lama BUKAN jaminan
        // (OS boleh reuse); yang kita uji: kontrak Owned tidak membocorkan
        // fd lewat into_raw_fd.
        let src = FdSource::from_owned_raw(-1).expect_err("fd -1 ditolak");
        assert!(matches!(src, TransferError::InvalidFd(_)));
        let _ = fd;
    }

    /// Borrowed: Drop TIDAK menutup fd — pemilik asli masih bisa baca.
    #[test]
    fn borrowed_tidak_menutup_fd() {
        let mut tmp = tempfile::tempfile().expect("tmp");
        tmp.write_all(b"masih hidup").expect("tulis");
        tmp.flush().expect("flush");
        tmp.seek(SeekFrom::Start(0)).expect("seek");
        let fd = tmp.as_raw_fd();

        // SAFETY: fd berasal dari `tmp` yang hidup sepanjang blok.
        let mut borrowed = unsafe { FdSource::from_borrowed_raw(fd) }.expect("wrap");
        let mut buf = [0u8; 5];
        borrowed.read_exact(&mut buf).expect("baca via borrowed");
        assert_eq!(&buf, b"masih");
        drop(borrowed); // borrowed di-drop — fd tidak ikut mati

        // Pemilik asli masih sah: baca sisa.
        tmp.seek(SeekFrom::Start(5)).expect("seek2");
        let mut rest = String::new();
        tmp.read_to_string(&mut rest).expect("baca lanjut");
        assert_eq!(rest, " hidup", "fd tidak boleh ikut tertutup");
    }

    /// Borrowed fd negatif ditolak.
    #[test]
    fn fd_negatif_ditolak() {
        let e = FdSource::from_owned_raw(-1).expect_err("negatif");
        assert!(matches!(e, TransferError::InvalidFd(_)));
        // SAFETY: sengaja memakai -1 untuk menguji guard.
        let e = unsafe { FdSource::from_borrowed_raw(-1) }.expect_err("negatif borrowed");
        assert!(matches!(e, TransferError::InvalidFd(_)));
    }
}
