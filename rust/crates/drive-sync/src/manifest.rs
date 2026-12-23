//! Manifest JSON kompak (§14.2, deep §14): caption `< 1024` char, kunci
//! pendek stabil, TANPA secret, validasi field eksplisit, versioning schema.
//!
//! E2EE: caption disegel di lapis transport oleh `drive-crypto` (TDE1/Keyring)
//! saat diaktifkan — crate ini TIDAK pernah menaruh secret di manifest dan
//! memvalidasi hal itu secara aktif.

use serde::{Deserialize, Serialize};

use crate::error::SyncError;

/// Versi schema manifest build ini.
pub const MANIFEST_SCHEMA_VERSION: u32 = 1;
/// Batas panjang caption per entri (§14 deep: `< 1024 char`).
pub const MANIFEST_MAX_CHARS: usize = 1024;

/// provenance nilai field impor (§14.6): jangan mengklaim yang tak diketahui.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Provenance {
    /// Nilai persis dari sumber.
    #[default]
    Exact,
    /// Disimpulkan (mis. dari nama file).
    Inferred,
    /// Tidak tersedia pada sumber.
    Unknown,
}

/// Satu entri file pada manifest (kunci JSON = singkatan §14 deep).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestEntry {
    /// `v` — schema version.
    pub v: u32,
    /// `fid` — id file logis.
    pub fid: String,
    /// `p` — parent folder id (`""` = root).
    pub p: String,
    /// `n` — nama file.
    pub n: String,
    /// `m` — mtime (ms epoch, sudah dinormalkan NTP).
    pub m: i64,
    /// `s` — ukuran byte.
    pub s: i64,
    /// `pc` — jumlah part.
    pub pc: i32,
    /// `pi` — indeks part entri ini (manifest per-part bila pc > 1).
    pub pi: i32,
    /// `po` — offset plain awal (byte).
    pub po: i64,
    /// `ps` — panjang plain part (byte).
    pub ps: i64,
    /// `b3` — BLAKE3 hex (dedup) — `""` bila tak diketahui.
    pub b3: String,
    /// `tr` — trashed.
    pub tr: bool,
    /// `hd` — hidden.
    pub hd: bool,
    /// `ts` — timestamp operasi (ms epoch, tie-breaker LWW).
    pub ts: i64,
    /// Asal data (bukan bagian kunci singkat — hanya untuk impor lokal;
    /// TIDAK dikirim bila `Exact` agar caption tetap ramping).
    #[serde(default, skip_serializing_if = "is_exact")]
    pub provenance: Provenance,
}

fn is_exact(p: &Provenance) -> bool {
    *p == Provenance::Exact
}

impl ManifestEntry {
    /// Entri baru dengan nilai default wajar.
    #[must_use]
    pub fn new(fid: &str, name: &str, mtime_ms: i64, ts_ms: i64) -> Self {
        Self {
            v: MANIFEST_SCHEMA_VERSION,
            fid: fid.to_string(),
            p: String::new(),
            n: name.to_string(),
            m: mtime_ms,
            s: 0,
            pc: 1,
            pi: 0,
            po: 0,
            ps: 0,
            b3: String::new(),
            tr: false,
            hd: false,
            ts: ts_ms,
            provenance: Provenance::Exact,
        }
    }

    /// Validasi field (§14.2): versi dikenal, id/nama tak kosong, angka
    /// non-negatif yang wajar, dan **tanpa secret** (pola token/key).
    pub fn validate(&self) -> Result<(), SyncError> {
        if self.v != MANIFEST_SCHEMA_VERSION {
            return Err(SyncError::ManifestInvalid {
                field: "v".into(),
                reason: format!("versi tidak dikenal: {}", self.v),
            });
        }
        if self.fid.is_empty() {
            return Err(SyncError::ManifestInvalid {
                field: "fid".into(),
                reason: "id file kosong".into(),
            });
        }
        if self.n.is_empty() {
            return Err(SyncError::ManifestInvalid {
                field: "n".into(),
                reason: "nama kosong".into(),
            });
        }
        if self.n.len() > 4096 {
            return Err(SyncError::ManifestInvalid {
                field: "n".into(),
                reason: "nama > 4096 byte".into(),
            });
        }
        if self.s < 0 || self.ps < 0 || self.po < 0 {
            return Err(SyncError::ManifestInvalid {
                field: "s".into(),
                reason: "ukuran/offset negatif".into(),
            });
        }
        if self.pc < 1 || self.pi < 0 || self.pi >= self.pc {
            return Err(SyncError::ManifestInvalid {
                field: "pi".into(),
                reason: format!("part index {} di luar 0..{}", self.pi, self.pc),
            });
        }
        if !self.b3.is_empty()
            && (self.b3.len() != 64 || !self.b3.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return Err(SyncError::ManifestInvalid {
                field: "b3".into(),
                reason: "bukan hex 64".into(),
            });
        }
        self.reject_secrets()?;
        Ok(())
    }

    /// Tolak konten yang menyerupai secret (§14.2 "tanpa secret"): pola
    /// token bot `digits:alnum{35}`, `api_hash` 32-hex panjang berlabel, atau
    /// passphrase berlabel. String diperiksa apa adanya — tanpa regex eksternal.
    fn reject_secrets(&self) -> Result<(), SyncError> {
        for (field, value) in [
            ("n", self.n.as_str()),
            ("p", self.p.as_str()),
            ("b3", self.b3.as_str()),
        ] {
            if looks_like_secret(value) {
                return Err(SyncError::ManifestInvalid {
                    field: field.into(),
                    reason: "kemungkinan secret terdeteksi".into(),
                });
            }
        }
        Ok(())
    }

    /// Serialisasi caption kompak + validasi ukuran `< 1024` char.
    pub fn to_caption(&self) -> Result<String, SyncError> {
        self.validate()?;
        let json = serde_json::to_string(self).map_err(|e| SyncError::ManifestInvalid {
            field: "json".into(),
            reason: e.to_string(),
        })?;
        if json.chars().count() >= MANIFEST_MAX_CHARS {
            return Err(SyncError::ManifestTooLarge {
                actual: json.chars().count(),
            });
        }
        Ok(json)
    }

    /// Deserialisasi + validasi caption.
    pub fn from_caption(caption: &str) -> Result<Self, SyncError> {
        let entry: Self =
            serde_json::from_str(caption).map_err(|e| SyncError::ManifestInvalid {
                field: "json".into(),
                reason: e.to_string(),
            })?;
        entry.validate()?;
        Ok(entry)
    }
}

/// Deteksi pola secret tanpa regex: `123456789:AA...` (token bot) atau
/// label `api_hash=`/`passphrase=` diikuti isi panjang.
fn looks_like_secret(value: &str) -> bool {
    // Token bot Telegram: digit + ':' + 35 karakter [A-Za-z0-9_-].
    let bytes = value.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i > 0 && i < 20 && i < bytes.len() && bytes[i] == b':' {
        let rest = &value[i + 1..];
        if rest.len() >= 30
            && rest
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return true;
        }
    }
    // Label bersecret dengan nilai panjang.
    for label in ["api_hash=", "passphrase=", "auth_key=", "token="] {
        if let Some(pos) = value.find(label) {
            let tail = &value[pos + label.len()..];
            let v = tail
                .split(|c: char| c == '&' || c == ' ' || c == ',')
                .next()
                .unwrap_or("");
            if v.len() >= 16 {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Caption entri normal jauh di bawah 1024 char.
    #[test]
    fn caption_kompak() {
        let e = ManifestEntry::new("f-1", "laporan.pdf", 1_700_000_000_000, 1_700_000_001_000);
        let cap = e.to_caption().expect("caption");
        assert!(cap.chars().count() < MANIFEST_MAX_CHARS, "{cap}");
        let back = ManifestEntry::from_caption(&cap).expect("balik");
        assert_eq!(back, e);
    }

    /// Secret terdeteksi → ditolak.
    #[test]
    fn secret_ditolak() {
        let mut e = ManifestEntry::new("f", "ok.txt", 0, 0);
        e.n = "123456789:AAHdqTcvCH1vGWJxfjgyXig6Et".into();
        assert!(matches!(
            e.validate(),
            Err(SyncError::ManifestInvalid { .. })
        ));
        let mut e2 = ManifestEntry::new("f", "ok.txt", 0, 0);
        e2.n = "x api_hash=0123456789abcdef0123456789abcdef y".into();
        assert!(e2.validate().is_err());
    }

    /// Field tak valid (versi/id/panjang part) ditolak.
    #[test]
    fn validasi_field() {
        let mut e = ManifestEntry::new("f", "n.txt", 0, 0);
        e.v = 99;
        assert!(e.validate().is_err());
        let mut e = ManifestEntry::new("", "n.txt", 0, 0);
        assert!(e.validate().is_err());
        let mut e = ManifestEntry::new("f", "n.txt", 0, 0);
        e.pc = 2;
        assert!(e.validate().is_ok(), "pc=2 pi=0 valid");
        e.pi = 2;
        assert!(e.validate().is_err());
        let mut e = ManifestEntry::new("f", "n.txt", 0, 0);
        e.b3 = "abc".into();
        assert!(e.validate().is_err());
        let mut e = ManifestEntry::new("f", "n.txt", 0, 0);
        e.s = -1;
        assert!(e.validate().is_err());
    }

    /// Caption terlalu panjang (nama raksasa) → `ManifestTooLarge`.
    #[test]
    fn batas_1024() {
        let mut e = ManifestEntry::new("f", &"x".repeat(1100), 0, 0);
        e.n = "x".repeat(1100);
        let err = e.to_caption().expect_err("wajib gagal");
        assert!(matches!(err, SyncError::ManifestTooLarge { .. }), "{err:?}");
    }
}
