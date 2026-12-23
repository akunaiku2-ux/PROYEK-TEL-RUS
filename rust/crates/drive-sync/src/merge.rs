//! Merge lintas perangkat (§14.1–§14.3): Last-Write-Wins dengan tie-breaker
//! NTP, toleransi clock skew, dan **tombstone anti-resurrect** — konflik yang
//! tak terputuskan DILAPORKAN, tidak dihapus diam-diam.

use serde::{Deserialize, Serialize};

use crate::error::SyncError;
use crate::manifest::ManifestEntry;

/// Maksimum clock skew yang dianggap wajar antar perangkat (ms) — di luar
/// ini timestamp tidak bisa dipercaya untuk LWW (§14.3).
pub const MAX_CLOCK_SKEW_MS: i64 = 5 * 60 * 1000;

/// Keputusan merge dua versi objek yang sama.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MergeDecision {
    /// Tidak ada perubahan — pertahankan lokal.
    KeepLocal,
    /// Remote menang (lebih baru / lokal basi) — ambil remote.
    TakeRemote,
    /// Lokal menang (lebih baru) — pertahankan lokal.
    KeepLocalNewer,
    /// Tak terputuskan: selisih ≤ skew DAN payload berbeda → LAPORKAN (§14.3).
    ReportConflict {
        /// Alasan teknis.
        reason: String,
    },
}

/// Tombstone operasi hapus (mencegah objek lama muncul kembali §14.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tombstone {
    /// Id objek yang dihapus.
    pub object_id: String,
    /// Waktu hapus (ms, sudah dinormalkan).
    pub deleted_at_ms: i64,
    /// Perangkat pelaku.
    pub by_device: String,
    /// Jenis operasi: `delete` | `move` | `restore`.
    pub op: String,
}

/// Sinkronkan jam lokal ke referensi NTP: kembalikan offset koreksi
/// (tambahkan ke waktu lokal). Skew besar → offset dipakai untuk menormalkan
/// timestamp operasi SEBELUM LWW.
#[must_use]
pub fn ntp_offset_ms(local_ms: i64, server_ms: i64) -> i64 {
    server_ms - local_ms
}

/// Normalkan timestamp operasi dengan offset NTP + jaga dalam rentang wajar.
#[must_use]
pub fn normalize_ts(ts_ms: i64, ntp_offset_ms: i64) -> i64 {
    ts_ms.saturating_add(ntp_offset_ms)
}

/// LWW dengan aturan §14.3:
/// - `|Δ| > skew` → menang yang lebih baru (timestamp sudah dinormalkan NTP).
/// - `|Δ| ≤ skew` DAN payload identik → `KeepLocal` (duplikat, bukan konflik).
/// - `|Δ| ≤ skew` DAN payload berbeda → `ReportConflict` (JANGAN diam-diam).
#[must_use]
pub fn merge_entry(
    local: &ManifestEntry,
    remote: &ManifestEntry,
    ntp_offset_local: i64,
    ntp_offset_remote: i64,
) -> MergeDecision {
    let lts = normalize_ts(local.ts, ntp_offset_local);
    let rts = normalize_ts(remote.ts, ntp_offset_remote);
    let delta = lts.abs_diff(rts);
    if delta > MAX_CLOCK_SKEW_MS as u64 {
        return if rts > lts {
            MergeDecision::TakeRemote
        } else {
            MergeDecision::KeepLocalNewer
        };
    }
    if payload_fingerprint(local) == payload_fingerprint(remote) {
        MergeDecision::KeepLocal
    } else {
        MergeDecision::ReportConflict {
            reason: format!("selisih {delta} ms ≤ skew {MAX_CLOCK_SKEW_MS} dan payload berbeda"),
        }
    }
}

/// Fingerprint payload — DIPAKAI HANYA untuk mendeteksi identitas byte yang
/// sama (bukan dedup OwnWrites; lihat `ownwrites` untuk identitas operasi).
#[must_use]
pub fn payload_fingerprint(e: &ManifestEntry) -> String {
    // Cukup field yang menentukan isi — provenance dikecualikan (bukan data).
    format!(
        "{}|{}|{}|{}|{}|{}|{}|{}",
        e.fid, e.p, e.n, e.m, e.s, e.pc, e.tr, e.hd
    )
}

/// Terapkan tombstone: objek dengan `ts <= deleted_at` TIDAK boleh hidup
/// lagi (resurrect ditolak); operasi restore dengan ts lebih baru BOLEH.
#[must_use]
pub fn tombstone_blocks(ts_ms: i64, tombstone: &Tombstone) -> bool {
    ts_ms <= tombstone.deleted_at_ms
}

/// Validasi konsistensi merge hasil: bila keputusan `TakeRemote`, remote
/// wajib valid (dipanggil engine sebelum menulis — gagal → error, jangan
/// menimpa state baik dengan data rusak).
pub fn validate_before_apply(entry: &ManifestEntry) -> Result<(), SyncError> {
    entry.validate()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::ManifestEntry;

    fn entry(ts: i64, name: &str) -> ManifestEntry {
        let mut e = ManifestEntry::new("f1", name, 0, ts);
        e.ts = ts;
        e
    }

    /// LWW jelas: lebih dari skew menang yang lebih baru.
    #[test]
    fn lww_di_luar_skew() {
        let local = entry(1_000_000, "a");
        let remote = entry(1_000_000 + MAX_CLOCK_SKEW_MS + 1, "b");
        assert_eq!(
            merge_entry(&local, &remote, 0, 0),
            MergeDecision::TakeRemote
        );
        assert_eq!(
            merge_entry(&remote, &local, 0, 0),
            MergeDecision::KeepLocalNewer
        );
    }

    /// Dalam skew + payload sama → duplikat (bukan konflik).
    #[test]
    fn dalam_skew_payload_sama_bukan_konflik() {
        let local = entry(5_000, "sama");
        let remote = entry(5_000 + 1_000, "sama");
        assert_eq!(merge_entry(&local, &remote, 0, 0), MergeDecision::KeepLocal);
    }

    /// Dalam skew + payload beda → KONFLIK DILAPORKAN (§14.3).
    #[test]
    fn konflik_dilaporkan_bukan_dihapus() {
        let local = entry(5_000, "versi-a");
        let remote = entry(5_000 + 1_000, "versi-b");
        match merge_entry(&local, &remote, 0, 0) {
            MergeDecision::ReportConflict { reason } => {
                assert!(reason.contains("berbeda"));
            }
            other => panic!("wajib konflik: {other:?}"),
        }
    }

    /// Offset NTP menormalkan perangkat yang jamnya melenceng.
    #[test]
    fn ntp_normalkan_skew() {
        // Perangkat B jamnya +10 menit dari A; operasi B ts=1_000_000.
        let offset_b = ntp_offset_ms(1_000_000 + 600_000, 1_000_000);
        assert_eq!(offset_b, -600_000);
        let normalized = normalize_ts(1_000_000 + 600_000, offset_b);
        assert_eq!(normalized, 1_000_000, "kembali sinkron dengan A");
        // B tanpa normalisasi: selisih 200 dtk masih ≤ skew → payload beda
        // dilaporkan sebagai konflik (benar — jangan menebak menang/kalah).
        let local = entry(1_000_000, "a");
        let mut remote = entry(1_200_000, "b");
        remote.m = 9;
        assert!(matches!(
            merge_entry(&local, &remote, 0, 0),
            MergeDecision::ReportConflict { .. }
        ));
        // Dengan offset NTP (-600_000): remote norm = 600_000 < local →
        // keputusan berBALIK: lokal yang lebih baru (operasi B memang lebih dulu).
        assert_eq!(
            merge_entry(&local, &remote, 0, offset_b),
            MergeDecision::KeepLocalNewer,
            "normalisasi NTP mengubah keputusan LWW secara benar"
        );
    }

    /// Tombstone: ts lama diblokir, restore lebih baru diizinkan.
    #[test]
    fn tombstone_anti_resurrect() {
        let ts = Tombstone {
            object_id: "f1".into(),
            deleted_at_ms: 10_000,
            by_device: "dev-a".into(),
            op: "delete".into(),
        };
        assert!(tombstone_blocks(9_999, &ts), "objek lama tak boleh hidup");
        assert!(tombstone_blocks(10_000, &ts));
        assert!(
            !tombstone_blocks(10_001, &ts),
            "restore lebih baru setelah hapus = sah"
        );
    }

    /// Sebelum menulis hasil merge — entry remote wajib valid.
    #[test]
    fn validasi_sebelum_terapkan() {
        let mut bad = entry(1, "x");
        bad.v = 99;
        assert!(validate_before_apply(&bad).is_err());
        assert!(validate_before_apply(&entry(1, "ok")).is_ok());
    }
}
