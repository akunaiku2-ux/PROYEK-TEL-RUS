//! Matriks uji §19 `drive-sync`: manifest kompak tanpa secret, LWW + NTP +
//! tombstone, OwnWrites dedup, snapshot checksum/rebuild, scanner resume.

use drive_sync::{
    AutoFolderKind, ImportSource, ManifestEntry, MergeDecision, OwnWrites, Provenance,
    RecoveryAction, ScannerCheckpoint, ScannerState, SnapshotHeader, SnapshotStatus, SyncError,
    Tombstone, WriteOp, auto_folder_path, checksum_hex, merge_entry, ntp_offset_ms,
    recovery_action, tombstone_blocks,
};

/// Caption manifest < 1024 char + roundtrip + tanpa secret (§14.2).
#[test]
fn manifest_kompak_tanpa_secret() {
    let mut e = ManifestEntry::new(
        "file-abc",
        "rapat-q4.xlsx",
        1_765_000_000_000,
        1_765_000_001_000,
    );
    e.s = 12_345;
    e.pc = 3;
    e.pi = 1;
    e.po = 1_048_576;
    e.ps = 1_048_576;
    e.b3 = "64".repeat(32);
    let cap = e.to_caption().expect("caption");
    assert!(
        cap.chars().count() < 1024,
        "panjang {}",
        cap.chars().count()
    );
    let back = ManifestEntry::from_caption(&cap).expect("balik");
    assert_eq!(back, e);
    // Secret apa pun pada nama → ditolak.
    let mut evil = ManifestEntry::new("f", "ok.txt", 0, 0);
    evil.n = "999888777:AAE3xAMPLETOKENabcdefGHIJKLMNO123".into();
    assert!(matches!(
        evil.to_caption(),
        Err(SyncError::ManifestInvalid { .. })
    ));
}

/// LWW + NTP + konflik terlapor + tombstone anti-resurrect (§14.3).
#[test]
fn merge_lww_ntp_tombstone() {
    // Perangkat B clock +10 menit.
    let offset_b = ntp_offset_ms(2_000_000, 1_400_000);
    assert_eq!(offset_b, -600_000);

    let mut local = ManifestEntry::new("f1", "a.txt", 0, 1_000_000);
    local.ts = 1_000_000;
    let mut remote = ManifestEntry::new("f1", "b.txt", 0, 1_200_000);
    remote.ts = 1_200_000;

    // Tanpa NTP: selisih 200 dtk ≤ skew + payload beda → konflik dilaporkan
    // (jangan menebak menang/kalah tanpa bukti §14.3).
    assert!(matches!(
        merge_entry(&local, &remote, 0, 0),
        MergeDecision::ReportConflict { .. }
    ));
    // Dengan NTP: remote ternyata lebih lama → lokal menang.
    assert_eq!(
        merge_entry(&local, &remote, 0, offset_b),
        MergeDecision::KeepLocalNewer
    );

    // Selisih ≤ skew + payload beda → konflik DILAPORKAN.
    let mut r2 = ManifestEntry::new("f1", "c.txt", 0, 1_000_500);
    r2.ts = 1_000_500;
    assert!(matches!(
        merge_entry(&local, &r2, 0, 0),
        MergeDecision::ReportConflict { .. }
    ));

    // Tombstone: hidup kembali setelah hapus diblokir; restore lebih baru OK.
    let ts = Tombstone {
        object_id: "f1".into(),
        deleted_at_ms: 5_000,
        by_device: "dev-a".into(),
        op: "delete".into(),
    };
    assert!(tombstone_blocks(4_000, &ts));
    assert!(!tombstone_blocks(6_000, &ts));
}

/// OwnWrites: dedup identitas operasi, payload mirip tidak dihapus (§14.4).
#[test]
fn ownwrites_dedup_identitas() {
    let mut ow = OwnWrites::new("dev-ku");
    let mk = |dev: &str, op: &str| WriteOp {
        device_id: dev.into(),
        op_id: op.into(),
        kind: "create".into(),
        ts_ms: 10,
    };
    assert!(!ow.should_skip(&mk("dev-ku", "op-1")));
    assert!(ow.should_skip(&mk("dev-ku", "op-1")), "id sama = duplikat");
    // Perangkat lain dengan payload/ID berbeda → selalu diproses.
    assert!(!ow.should_skip(&mk("dev-lain", "op-1")));
    // Identitas beda walau "mirip" → tetap diproses (bukan kemiripan).
    assert!(!ow.should_skip(&mk("dev-ku", "op-2")));
}

/// Snapshot: validasi checksum + recovery jujur (§14.5).
#[test]
fn snapshot_checksum_dan_recovery() {
    let payload = b"{\"entries\":[...]agen}";
    let h = SnapshotHeader::from_payload(payload, 42, 999, "dev-x");
    assert_eq!(h.validate(payload), SnapshotStatus::Valid);
    assert_eq!(
        recovery_action(h.validate(payload)),
        RecoveryAction::UseSnapshot
    );
    // Rusak → rebuild, state lama jangan dihapus (engine memutuskan).
    let status = h.validate(b"payload-lain");
    assert!(matches!(status, SnapshotStatus::Corrupt { .. }));
    assert!(matches!(
        recovery_action(status),
        RecoveryAction::RebuildViaScan { .. }
    ));
    // checksum deterministik.
    assert_eq!(checksum_hex(b"abc"), checksum_hex(b"abc"));
    assert_ne!(checksum_hex(b"abc"), checksum_hex(b"abd"));
}

/// Scanner: pagination + resume + rate limit + provenance jujur (§14.6).
#[test]
fn scanner_paging_resume_rate() {
    let mut s = ScannerState::new(2, 300);
    let page1 = vec![
        scanned(10, "a.txt", Provenance::Exact),
        scanned(20, "b.txt", Provenance::Inferred),
    ];
    let out = s.process_page(page1, 1_000).expect("p1");
    assert!(!out.done);
    assert_eq!(out.imported, 2);
    // Terlalu cepat → jujur.
    let err = s
        .process_page(vec![scanned(30, "c.txt", Provenance::Exact)], 1_100)
        .expect_err("rate");
    assert!(matches!(
        err,
        SyncError::ScannerRateLimited {
            retry_after_ms: 200
        }
    ));
    // Resume dari checkpoint (proses baru).
    let saved = s.checkpoint.clone();
    let mut s2 = ScannerState::resume(saved, 2, 0);
    let out = s2
        .process_page(vec![scanned(30, "c.txt", Provenance::Exact)], 5_000)
        .expect("lanjut");
    assert!(out.done, "halaman pendek = selesai");
    assert_eq!(s2.checkpoint.last_msg_id, 30);
    assert_eq!(s2.checkpoint.scanned, 3);
}

fn scanned(msg_id: i64, name: &str, prov: Provenance) -> drive_sync::ScannedFile {
    drive_sync::ScannedFile {
        msg_id,
        name: name.to_string(),
        size_bytes: 5,
        source: ImportSource::DriveChannel,
        name_provenance: prov,
        size_provenance: Provenance::Exact,
        auto_folder: String::new(),
    }
}

/// Auto-folder generator + sanitasi traversal (§14 deep).
#[test]
fn auto_folder_template() {
    assert_eq!(
        auto_folder_path(&AutoFolderKind::Backup {
            device: "hp-ku".into(),
            yyyy: 2026,
            mm: 3
        }),
        "Backups/hp-ku/2026/03"
    );
    assert_eq!(
        auto_folder_path(&AutoFolderKind::TemplateMime {
            mime: "image/png".into()
        }),
        "Templates/image_png"
    );
    let evil = auto_folder_path(&AutoFolderKind::DownloadTorrent {
        name: "../../../secrets".into(),
    });
    assert!(!evil.contains("../"), "{evil}");
}

/// Checkpoint default bersih.
#[test]
fn checkpoint_default() {
    let c = ScannerCheckpoint::default();
    assert_eq!(c.last_msg_id, 0);
    assert_eq!(c.page, 0);
    assert_eq!(c.last_page_wall_ms, 0);
}
