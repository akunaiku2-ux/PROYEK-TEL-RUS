//! `drive-sync` — sinkronisasi lintas perangkat (Master Prompt §14).
//!
//! Sumber kebenaran §14.1 (dokumen di `docs/contracts/sync-manifest.md`):
//! - **Database lokal** (`drive-db`) = kebenaran untuk state perangkat ini.
//! - **Manifest Telegram** (caption kompak) = kebenaran untuk perangkat lain.
//! - **Snapshot** (`drive.index.snapshot`) = cache terverifikasi checksum —
//!   rusak → rebuild scan, state lama dipertahankan.
//! - **Event update** = notifikasi, bukan kebenaran.
//!
//! Modul murni tanpa jaringan/Telegram: pemanggil (drive-core/engine) yang
//! menyediakan halaman pesan dan menulis hasil merge.

pub mod error;
pub mod manifest;
pub mod merge;
pub mod ownwrites;
pub mod scanner;
pub mod snapshot;

pub use error::SyncError;
pub use manifest::{MANIFEST_MAX_CHARS, MANIFEST_SCHEMA_VERSION, ManifestEntry, Provenance};
pub use merge::{
    MAX_CLOCK_SKEW_MS, MergeDecision, Tombstone, merge_entry, normalize_ts, ntp_offset_ms,
    tombstone_blocks,
};
pub use ownwrites::{OwnWrites, WriteOp, WriteOrigin};
pub use scanner::{
    AutoFolderKind, ImportSource, PageOutcome, ScannedFile, ScannerCheckpoint, ScannerState,
    auto_folder_path, sanitize_segment,
};
pub use snapshot::{
    RecoveryAction, SNAPSHOT_FORMAT_VERSION, SnapshotHeader, SnapshotStatus, checksum_hex,
    recovery_action,
};
