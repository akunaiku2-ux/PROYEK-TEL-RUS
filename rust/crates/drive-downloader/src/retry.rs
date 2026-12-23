//! Retry (§16.3): batas percobaan, backoff eksponensial + jitter deterministik,
//! klasifikasi error permanen vs sementara, batas waktu total.

use crate::error::DownloadError;

/// Klasifikasi kegagalan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    /// Jangan diulang (URL invalid, 404/403, dst).
    Permanent,
    /// Boleh diulang (timeout, 5xx, putus koneksi).
    Transient,
}

/// Klasifikasi error terhadap aturan §16.3.
#[must_use]
pub fn classify(err: &DownloadError) -> FailureKind {
    match err {
        DownloadError::InvalidUrl(_)
        | DownloadError::NotFound(_)
        | DownloadError::UnsafePath(_)
        | DownloadError::ChecksumMismatch { .. }
        | DownloadError::ValidatorChanged
        | DownloadError::EncryptionFailed => FailureKind::Permanent,
        DownloadError::RetriesExhausted { .. } => FailureKind::Permanent,
        DownloadError::Io(_) => FailureKind::Transient,
        DownloadError::InvalidSegments(_) | DownloadError::Torrent(_) => FailureKind::Permanent,
    }
}

/// Klasifikasi dari status HTTP.
#[must_use]
pub fn classify_status(status: u16) -> FailureKind {
    match status {
        408 | 425 | 429 | 500 | 502 | 503 | 504 => FailureKind::Transient,
        _ if (400..600).contains(&status) => FailureKind::Permanent,
        _ => FailureKind::Transient,
    }
}

/// Strategi retry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    /// Maksimum percobaan total (≥1).
    pub max_attempts: u32,
    /// Backoff dasar (ms).
    pub base_delay_ms: u64,
    /// Backoff maksimum (ms).
    pub max_delay_ms: u64,
    /// Batas waktu total semua percobaan (ms).
    pub total_deadline_ms: u64,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: 5,
            base_delay_ms: 500,
            max_delay_ms: 30_000,
            total_deadline_ms: 10 * 60 * 1000,
        }
    }
}

/// Jitter deterministik (xorshift ter-seed — tanpa dep rand).
#[must_use]
pub fn jitter_ms(seed: u64, attempt: u32) -> u64 {
    let mut x = seed ^ (u64::from(attempt)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    if x == 0 {
        x = 0x243F_6A88_85A3_08D3;
    }
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    let v = x.wrapping_mul(0x2545_F491_4F6C_DD1D);
    // ±25% jitter dari delay nominal.
    1_000 + (v % 500) // 1.000..=1.499 (pengali 1/1000 di bawah)
}

/// Delay backoff untuk percobaan `attempt` (1-based) + jitter.
#[must_use]
pub fn backoff_delay_ms(policy: &RetryPolicy, attempt: u32, seed: u64) -> u64 {
    let exp = policy
        .base_delay_ms
        .saturating_mul(1u64 << attempt.min(16).saturating_sub(1));
    let capped = exp.min(policy.max_delay_ms);
    let j = jitter_ms(seed, attempt);
    // j ∈ [1000,1499] → faktor 1.000..=1.499 → tambah 0..49.9% kasar.
    capped.saturating_add((capped * (j - 1_000)) / 1_000)
}

/// Evaluasi hasil percobaan → lanjut/berhenti.
#[must_use]
pub fn should_retry(
    policy: &RetryPolicy,
    attempt: u32,
    elapsed_ms: u64,
    kind: FailureKind,
) -> bool {
    if kind == FailureKind::Permanent {
        return false;
    }
    if attempt >= policy.max_attempts {
        return false;
    }
    elapsed_ms < policy.total_deadline_ms
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Error permanen tidak diulang; transient diulang sampai batas.
    #[test]
    fn klasifikasi_permanen_transient() {
        assert_eq!(
            classify(&DownloadError::InvalidUrl("x".into())),
            FailureKind::Permanent
        );
        assert_eq!(
            classify(&DownloadError::NotFound(404)),
            FailureKind::Permanent
        );
        assert_eq!(
            classify(&DownloadError::Io("timeout".into())),
            FailureKind::Transient
        );
        assert_eq!(classify_status(404), FailureKind::Permanent);
        assert_eq!(classify_status(503), FailureKind::Transient);
        assert_eq!(classify_status(429), FailureKind::Transient);
        assert_eq!(classify_status(403), FailureKind::Permanent);
    }

    /// Backoff tumbuh + tercap + jitter dalam rentang.
    #[test]
    fn backoff_terkendali() {
        let p = RetryPolicy::default();
        let d1 = backoff_delay_ms(&p, 1, 42);
        let d4 = backoff_delay_ms(&p, 4, 42);
        assert!(d4 > d1, "{d4} <= {d1}");
        assert!(d4 <= p.max_delay_ms + p.max_delay_ms / 2);
        let d_far = backoff_delay_ms(&p, 40, 42);
        assert!(d_far <= p.max_delay_ms + p.max_delay_ms / 2, "cap");
        for a in 1..=5 {
            let j = jitter_ms(7, a);
            assert!((1_000..=1_499).contains(&j), "jitter {j}");
        }
    }

    /// should_retry: permanen stop, deadline stop, percobaan maks stop.
    #[test]
    fn should_retry_batas() {
        let p = RetryPolicy {
            max_attempts: 3,
            ..RetryPolicy::default()
        };
        assert!(!should_retry(&p, 1, 0, FailureKind::Permanent));
        assert!(should_retry(&p, 1, 0, FailureKind::Transient));
        assert!(!should_retry(&p, 3, 0, FailureKind::Transient), "maks");
        assert!(
            !should_retry(&p, 2, p.total_deadline_ms, FailureKind::Transient),
            "deadline"
        );
    }
}
