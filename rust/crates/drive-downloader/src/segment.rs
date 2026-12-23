//! Segment planner (§16.2): 1–16 segmen, tanpa overlap/lubang, dynamic split
//! aman, resume dengan validasi validator (ETag/Last-Modified).

use crate::error::DownloadError;

/// Minimum segmen.
pub const MIN_SEGMENTS: usize = 1;
/// Maksimum segmen (§16.1 deep: 1–16).
pub const MAX_SEGMENTS: usize = 16;

/// Satu segmen [start, end] inklusif.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Segment {
    /// Offset mulai.
    pub start: u64,
    /// Offset akhir inklusif.
    pub end: u64,
}

impl Segment {
    /// Panjang segmen.
    #[must_use]
    pub fn len(&self) -> u64 {
        self.end - self.start + 1
    }

    /// Kosong? (mustahil dari planner sah).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.start > self.end
    }
}

/// Validasi: urut, berurutan rapat (tak ada lubang/tumpang-tindih), dalam
/// ukuran total.
pub fn validate_segments(segs: &[Segment], total: u64) -> Result<(), DownloadError> {
    if segs.is_empty() {
        return Err(DownloadError::InvalidSegments("kosong".into()));
    }
    let mut expect = 0u64;
    for s in segs {
        if s.start != expect {
            return Err(DownloadError::InvalidSegments(format!(
                "lubang/tumpang: start {} != {expect}",
                s.start
            )));
        }
        if s.end < s.start {
            return Err(DownloadError::InvalidSegments("end < start".into()));
        }
        expect = s.end + 1;
    }
    if expect != total {
        return Err(DownloadError::InvalidSegments(format!(
            "cakupan {expect} != total {total}"
        )));
    }
    Ok(())
}

/// Bagi `total` byte menjadi `n` segmen rapat (n diklamping 1..=16).
#[must_use]
pub fn plan_segments(total: u64, n: usize) -> Vec<Segment> {
    let n = n.clamp(MIN_SEGMENTS, MAX_SEGMENTS).max(1);
    if total == 0 {
        return vec![];
    }
    let n = (n as u64).min(total).max(1) as usize;
    let base = total / n as u64;
    let extra = total % n as u64;
    let mut out = Vec::with_capacity(n);
    let mut start = 0u64;
    for i in 0..n as u64 {
        let len = base + u64::from(i < extra);
        let end = start + len - 1;
        out.push(Segment { start, end });
        start = end + 1;
    }
    out
}

/// Dynamic split: pecah segmen terpanjang bila aman (masih ≤ MAX_SEGMENTS
/// dan server mendukung Range — divalidasi pemanggil).
#[must_use]
pub fn split_longest(segs: &[Segment]) -> Option<Vec<Segment>> {
    if segs.len() >= MAX_SEGMENTS {
        return None;
    }
    let (idx, longest) = segs
        .iter()
        .enumerate()
        .max_by_key(|(_, s)| s.len())?;
    if longest.len() < 4 {
        return None; // terlalu kecil untuk dibagi berguna
    }
    let mid = longest.start + longest.len() / 2;
    let mut out = segs.to_vec();
    out[idx] = Segment {
        start: longest.start,
        end: mid - 1,
    };
    out.insert(
        idx + 1,
        Segment {
            start: mid,
            end: longest.end,
        },
    );
    Some(out)
}

/// Validator resume (§16.2): data lama HANYA boleh dipakai bila validator
/// sama; berubah → [`DownloadError::ValidatorChanged`] (reset, jangan campur).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ResourceValidator {
    /// ETag server.
    pub etag: Option<String>,
    /// Last-Modified server.
    pub last_modified: Option<String>,
}

impl ResourceValidator {
    /// Cocokkan dengan hasil probe baru.
    pub fn matches(&self, probe: &ResourceValidator) -> bool {
        // Utamakan ETag bila kedua-duanya ada di sisi yang sama.
        if let (Some(a), Some(b)) = (&self.etag, &probe.etag) {
            return a == b;
        }
        if let (Some(a), Some(b)) = (&self.last_modified, &probe.last_modified) {
            return a == b;
        }
        // Tidak ada validator tersimpan → tidak ada dasar menolak.
        self.etag.is_none() && self.last_modified.is_none()
    }

    /// Guard resume: gagal → reset penuh.
    pub fn ensure_resumable(&self, probe: &ResourceValidator) -> Result<(), DownloadError> {
        if self.matches(probe) {
            Ok(())
        } else {
            Err(DownloadError::ValidatorChanged)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Planner: rapat 1..16 segmen, tanpa lubang.
    #[test]
    fn planner_rapat() {
        for n in 1..=16 {
            let segs = plan_segments(1_000_003, n);
            validate_segments(&segs, 1_000_003).expect("valid");
            assert_eq!(segs.len(), n);
        }
        // >16 → diklamping.
        assert_eq!(plan_segments(1000, 99).len(), 16);
        // total 0 → kosong.
        assert!(plan_segments(0, 4).is_empty());
        // total kecil < n.
        let s = plan_segments(3, 16);
        assert_eq!(s.len(), 3);
        validate_segments(&s, 3).expect("kecil");
    }

    /// Deteksi lubang/tumpang-tindih.
    #[test]
    fn deteksi_lubang() {
        let bad = vec![
            Segment { start: 0, end: 9 },
            Segment { start: 11, end: 19 }, // lubang di 10
        ];
        assert!(validate_segments(&bad, 20).is_err());
        let bad2 = vec![
            Segment { start: 0, end: 9 },
            Segment { start: 5, end: 19 }, // tumpang
        ];
        assert!(validate_segments(&bad2, 20).is_err());
        let short = vec![Segment { start: 0, end: 9 }];
        assert!(validate_segments(&short, 20).is_err());
    }

    /// Dynamic split aman + tetap valid.
    #[test]
    fn dynamic_split() {
        let segs = plan_segments(1_000_000, 4);
        let split = split_longest(&segs).expect("split");
        assert_eq!(split.len(), 5);
        validate_segments(&split, 1_000_000).expect("tetap rapat");
        // Batas 16 → tak bisa lagi.
        let mut many = plan_segments(16_000, 16);
        assert!(split_longest(&many).is_none());
        many.truncate(1);
        many[0] = Segment { start: 0, end: 3 };
        assert!(split_longest(&many).is_none(), "terlalu kecil");
    }

    /// Resume validator: ETag berubah → reset; sama → lanjut.
    #[test]
    fn validator_resume() {
        let saved = ResourceValidator {
            etag: Some("\"abc\"".into()),
            last_modified: None,
        };
        let same = ResourceValidator {
            etag: Some("\"abc\"".into()),
            last_modified: None,
        };
        let changed = ResourceValidator {
            etag: Some("\"xyz\"".into()),
            last_modified: None,
        };
        assert!(saved.ensure_resumable(&same).is_ok());
        assert_eq!(
            saved.ensure_resumable(&changed),
            Err(DownloadError::ValidatorChanged)
        );
        // Tanpa validator → boleh lanjut (tidak ada dasar menolak).
        let none = ResourceValidator::default();
        assert!(none.ensure_resumable(&ResourceValidator::default()).is_ok());
    }
}
