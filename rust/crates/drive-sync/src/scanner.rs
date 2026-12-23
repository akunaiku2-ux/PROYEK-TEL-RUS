//! Channel scanner (§14.6): pagination, checkpoint, rate limit, resume —
//! impor pesan histori termasuk file manual (`imported_channel`) dengan
//! provenance jujur (`exact`/`inferred`/`unknown`), plus auto-folder generator.

use serde::{Deserialize, Serialize};

use crate::error::SyncError;
use crate::manifest::Provenance;

/// Sumber impor file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImportSource {
    /// File nyata di channel drive (metadata lengkap).
    DriveChannel,
    /// File manual dari Telegram (tanpa metadata drive) — §14.6.
    ImportedChannel,
    /// Hasil auto-folder generator (backup/download).
    AutoFolder,
}

/// Satu temuan scanner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScannedFile {
    /// msg_id pesan sumber.
    pub msg_id: i64,
    /// Nama file (bila tak ada → `""` + provenance Unknown).
    pub name: String,
    /// Ukuran byte (bila tak diketahui → -1 + provenance Unknown).
    pub size_bytes: i64,
    /// Asal impor.
    pub source: ImportSource,
    /// Provenance nama (exact/inferred/unknown).
    pub name_provenance: Provenance,
    /// Provenance ukuran.
    pub size_provenance: Provenance,
    /// Folder tujuan hasil auto-generator (kosong bila tidak).
    pub auto_folder: String,
}

/// Checkpoint scanner (serializable — resume lintas proses §14.6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScannerCheckpoint {
    /// msg_id terakhir yang diproses (0 = belum mulai).
    pub last_msg_id: i64,
    /// Total baris sudah diproses.
    pub scanned: u64,
    /// Total file diimpor (provenance bukan Unknown).
    pub imported: u64,
    /// Halaman terakhir (diagnostik).
    pub page: u64,
    /// Wallclock halaman terakhir (ms) — dasar rate limit; 0 = belum pernah.
    pub last_page_wall_ms: u64,
}

impl Default for ScannerCheckpoint {
    fn default() -> Self {
        Self {
            last_msg_id: 0,
            scanned: 0,
            imported: 0,
            page: 0,
            last_page_wall_ms: 0,
        }
    }
}

/// Hasil satu halaman.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageOutcome {
    /// Jumlah file diimpor pada halaman ini.
    pub imported: u64,
    /// Histori habis (halaman < limit / state sudah finished).
    pub done: bool,
}

/// Engine scanner — state murni TANPA jaringan: konsumen menyediakan halaman
/// (pagination `WHERE msg_id > checkpoint ORDER BY msg_id LIMIT n`), engine
/// menjaga checkpoint + rate limit + resume.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScannerState {
    /// Checkpoint resume.
    pub checkpoint: ScannerCheckpoint,
    /// Ukuran halaman.
    pub page_size: u64,
    /// Interval minimum antar halaman (ms) — rate limit §14.6.
    pub min_interval_ms: u64,
    /// Histori habis.
    pub finished: bool,
}

impl ScannerState {
    /// Scanner baru.
    #[must_use]
    pub fn new(page_size: u64, min_interval_ms: u64) -> Self {
        Self {
            checkpoint: ScannerCheckpoint::default(),
            page_size: page_size.max(1),
            min_interval_ms,
            finished: false,
        }
    }

    /// Resume dari checkpoint tersimpan (proses hidup lagi persis di posisi
    /// terakhir — tidak mengulang halaman sebelumnya).
    #[must_use]
    pub fn resume(checkpoint: ScannerCheckpoint, page_size: u64, min_interval_ms: u64) -> Self {
        Self {
            checkpoint,
            page_size: page_size.max(1),
            min_interval_ms,
            finished: false,
        }
    }

    /// Proses SATU halaman:
    /// 1. rate limit dulu → `ScannerRateLimited { retry_after_ms }` jujur;
    /// 2. provenance `Unknown` TIDAK dihitung diimpor (jangan klaim data);
    /// 3. checkpoint maju ke msg_id terakhir + counter;
    /// 4. `done` bila halaman < limit (akhir histori).
    pub fn process_page(
        &mut self,
        page: Vec<ScannedFile>,
        now_ms: u64,
    ) -> Result<PageOutcome, SyncError> {
        if self.finished {
            return Ok(PageOutcome {
                imported: 0,
                done: true,
            });
        }
        // Rate limit antar halaman.
        if self.checkpoint.last_page_wall_ms != 0 {
            let elapsed = now_ms.saturating_sub(self.checkpoint.last_page_wall_ms);
            if elapsed < self.min_interval_ms {
                return Err(SyncError::ScannerRateLimited {
                    retry_after_ms: self.min_interval_ms - elapsed,
                });
            }
        }
        self.checkpoint.last_page_wall_ms = now_ms;

        let batch_len = page.len() as u64;
        let mut imported = 0u64;
        for f in &page {
            self.checkpoint.scanned += 1;
            // File tanpa nama/ukuran (manual) tetap tercatat, tapi klaim
            // impor hanya bila provenance bukan Unknown (§14.6).
            if f.name_provenance != Provenance::Unknown && !f.name.is_empty() {
                self.checkpoint.imported += 1;
                imported += 1;
            }
            if f.msg_id > self.checkpoint.last_msg_id {
                self.checkpoint.last_msg_id = f.msg_id;
            }
        }
        self.checkpoint.page += 1;
        let done = batch_len < self.page_size;
        if done {
            self.finished = true;
        }
        Ok(PageOutcome { imported, done })
    }
}

/// Template auto-folder generator (§14 deep: MIME, backup, download).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutoFolderKind {
    /// Template MIME: `Templates/{mime}`.
    TemplateMime {
        /// MIME type file.
        mime: String,
    },
    /// Backup berkala: `Backups/{device}/{yyyy}/{mm}`.
    Backup {
        /// Id perangkat sumber.
        device: String,
        /// Tahun.
        yyyy: u32,
        /// Bulan 1–12.
        mm: u32,
    },
    /// Unduh HTTP: `Downloads/HTTP`.
    DownloadHttp,
    /// Unduh torrent: `Downloads/Torrents/{name}`.
    DownloadTorrent {
        /// Nama torrent.
        name: String,
    },
}

/// Bangun path folder otomatis + sanitasi anti path traversal (§14.6/§16).
#[must_use]
pub fn auto_folder_path(kind: &AutoFolderKind) -> String {
    match kind {
        AutoFolderKind::TemplateMime { mime } => {
            format!("Templates/{}", sanitize_segment(mime))
        }
        AutoFolderKind::Backup { device, yyyy, mm } => {
            let mm = (*mm).clamp(1, 12);
            format!("Backups/{}/{yyyy:04}/{mm:02}", sanitize_segment(device))
        }
        AutoFolderKind::DownloadHttp => "Downloads/HTTP".to_string(),
        AutoFolderKind::DownloadTorrent { name } => {
            format!("Downloads/Torrents/{}", sanitize_segment(name))
        }
    }
}

/// Bersihkan satu segmen path: buang `..`, pemisah, kontrol, dan trim —
/// tanpa regex.
#[must_use]
pub fn sanitize_segment(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| match c {
            '/' | '\\' | '\0'..='\x1f' => '_',
            c => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        "_".to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(msg_id: i64, name: &str, prov: Provenance) -> ScannedFile {
        ScannedFile {
            msg_id,
            name: name.to_string(),
            size_bytes: 10,
            source: ImportSource::DriveChannel,
            name_provenance: prov,
            size_provenance: Provenance::Exact,
            auto_folder: String::new(),
        }
    }

    /// Pagination: checkpoint maju per halaman; halaman pendek = selesai.
    #[test]
    fn pagination_checkpoint_dan_finish() {
        let mut s = ScannerState::new(2, 0);
        let p1 = s
            .process_page(
                vec![
                    file(10, "a", Provenance::Exact),
                    file(20, "b", Provenance::Exact),
                ],
                1_000,
            )
            .expect("p1");
        assert!(!p1.done);
        assert_eq!(s.checkpoint.last_msg_id, 20);
        assert_eq!(s.checkpoint.scanned, 2);
        let p2 = s
            .process_page(vec![file(30, "c", Provenance::Exact)], 2_000)
            .expect("p2");
        assert!(p2.done);
        assert!(s.finished);
        assert_eq!(s.checkpoint.last_msg_id, 30);
    }

    /// Rate limit: halaman terlalu cepat → `retry_after_ms` jujur; setelah
    /// jendela boleh lanjut.
    #[test]
    fn rate_limit_jujur() {
        let mut s = ScannerState::new(2, 500);
        s.process_page(vec![file(1, "a", Provenance::Exact)], 10_000)
            .expect("p1");
        let err = s
            .process_page(vec![file(2, "b", Provenance::Exact)], 10_200)
            .expect_err("terlalu cepat");
        match err {
            SyncError::ScannerRateLimited { retry_after_ms } => {
                assert_eq!(retry_after_ms, 300, "500 - 200 elapsed");
            }
            other => panic!("{other:?}"),
        }
        s.process_page(vec![file(2, "b", Provenance::Exact)], 10_500)
            .expect("setelah jendela");
    }

    /// Resume dari checkpoint: tidak mengulang msg_id lama.
    #[test]
    fn resume_tanpa_pengulangan() {
        let mut s1 = ScannerState::new(2, 0);
        s1.process_page(
            vec![
                file(10, "a", Provenance::Exact),
                file(20, "b", Provenance::Exact),
            ],
            1_000,
        )
        .expect("p1");
        let saved = s1.checkpoint.clone();
        let mut s2 = ScannerState::resume(saved, 2, 0);
        assert_eq!(s2.checkpoint.last_msg_id, 20, "posisi terakhir terbawa");
        s2.process_page(vec![file(30, "c", Provenance::Exact)], 5_000)
            .expect("lanjut");
        assert_eq!(s2.checkpoint.scanned, 3, "total kumulatif");
    }

    /// Provenance Unknown tidak diklaim diimpor (§14.6).
    #[test]
    fn provenance_unknown_tidak_diklaim() {
        let mut s = ScannerState::new(4, 0);
        let out = s
            .process_page(
                vec![
                    file(1, "", Provenance::Unknown),
                    file(2, "diketahui", Provenance::Exact),
                    file(3, "disimpulkan", Provenance::Inferred),
                ],
                1_000,
            )
            .expect("p");
        assert_eq!(s.checkpoint.scanned, 3);
        assert_eq!(out.imported, 2, "Unknown tidak dihitung");
        assert_eq!(s.checkpoint.imported, 2);
    }

    /// Auto-folder: template + sanitasi traversal.
    #[test]
    fn auto_folder_sanitasi() {
        assert_eq!(
            auto_folder_path(&AutoFolderKind::DownloadHttp),
            "Downloads/HTTP"
        );
        assert_eq!(
            auto_folder_path(&AutoFolderKind::TemplateMime {
                mime: "application/pdf".into()
            }),
            "Templates/application_pdf"
        );
        assert_eq!(
            auto_folder_path(&AutoFolderKind::Backup {
                device: "pixel-7".into(),
                yyyy: 2026,
                mm: 12,
            }),
            "Backups/pixel-7/2026/12"
        );
        // Traversal netralisir.
        assert_eq!(
            auto_folder_path(&AutoFolderKind::DownloadTorrent {
                name: "../../etc/passwd".into()
            }),
            "Downloads/Torrents/_.._etc_passwd"
        );
        assert_eq!(
            auto_folder_path(&AutoFolderKind::DownloadTorrent { name: "...".into() }),
            "Downloads/Torrents/_"
        );
    }
}
