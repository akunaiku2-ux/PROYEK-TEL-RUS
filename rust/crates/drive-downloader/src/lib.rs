//! `drive-downloader` — unduh HTTP multi-segment + BitTorrent (Master
//! Prompt §16, deep §16): klien HTTP clean-room dengan probe HEAD/GET-Range,
//! validator resume (ETag/Last-Modified), planner 1–16 segmen tanpa
//! overlap/lubang, retry terklasifikasi, sanitasi path, pipeline
//! unduh→verifikasi→enkripsi→unggah yang dapat dipulihkan, dan engine
//! **librqbit 9.1.0** (`default-features = false` — nol WebUI/JS/NPM).

pub mod error;
pub mod http;
pub mod path;
pub mod pipeline;
pub mod retry;
pub mod segment;
pub mod torrent;

pub use error::DownloadError;
pub use http::{HttpUrl, ProbeResult, fetch_range, parse_url, probe};
pub use path::{SafeName, ensure_within, parse_content_disposition, safe_name, sanitize};
pub use pipeline::{PipelineStage, PipelineState};
pub use retry::{FailureKind, RetryPolicy, backoff_delay_ms, classify, should_retry};
pub use segment::{MAX_SEGMENTS, ResourceValidator, Segment, plan_segments, validate_segments};
pub use torrent::{
    AddOutcome, MagnetInfo, SeedingPolicy, TorrentEngine, TorrentMeta, parse_magnet, parse_torrent,
    select_files,
};

/// Versi kontrak modul (dokumen §16).
pub const DOWNLOADER_CONTRACT_VERSION: &str = "1";

// Invarian dikunci saat kompilasi.
const _: () = {
    assert!(MAX_SEGMENTS == 16);
};
