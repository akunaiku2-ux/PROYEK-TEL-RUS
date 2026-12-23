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
pub use manifest::{ManifestEntry, Provenance, MANIFEST_MAX_CHARS, MANIFEST_SCHEMA_VERSION};
pub use merge::{
    MergeDecision, MAX_CLOCK_SKEW_MS, Tombstone, merge_entry, ntp_offset_ms, normalize_ts,
    tombstone_blocks,
};
pub use ownwrites::{OwnWrites, WriteOp, WriteOrigin};
pub use scanner::{
    AutoFolderKind, ImportSource, PageOutcome, ScannedFile, ScannerCheckpoint, ScannerState,
    auto_folder_path, sanitize_segment,
};
pub use snapshot::{
    RecoveryAction, SnapshotHeader, SnapshotStatus, checksum_hex, recovery_action,
    SNAPSHOT_FORMAT_VERSION,
};
