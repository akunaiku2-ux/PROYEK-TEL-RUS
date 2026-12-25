//! Matriks uji §19 untuk `drive-botpool`: chaos 5-bot `FLOOD_WAIT_30`,
//! demote trigger, admin 49/50 & 50/50, `REVOKED` no-spam, cap 2000 MiB,
//! preset + skor scheduler deterministik.

use drive_botpool::{
    Acquire, AdminEvent, AdminTracker, BotPool, BotPoolError, PoolEvent, RatePreset, Transition,
    WorkerState,
};

/// Churn kecil agar seed berbeda antar tes (deterministik per seed).
fn pool_with<const N: usize>() -> (BotPool, u64) {
    let mut pool = BotPool::new();
    let now = 1_800_000_000_000;
    for i in 0..N {
        pool.add_worker(&format!("bot-{i}"), RatePreset::Balanced, now)
            .expect("tambah");
    }
    (pool, now)
}

/// Chaos 5-bot: salah satu kena `FLOOD_WAIT_30` → cooldown X+jitter(1..=4),
/// pekerjaan dialihkan, worker lain tetap sehat, tick memulihkan.
#[test]
fn chaos_lima_bot_flood_wait_30() {
    let (mut pool, now) = pool_with::<5>();
    // Semua aktif.
    for i in 0..5 {
        pool.set_state(&format!("bot-{i}"), WorkerState::Active, now)
            .expect("state");
    }
    assert_eq!(pool.active_count(), 5);

    let events = pool.on_flood_wait("bot-1", 30, now).expect("flood");
    let fw = events
        .iter()
        .find_map(|e| match e {
            PoolEvent::FloodWait {
                seconds,
                cooldown_until_ms,
                failed_over_to,
                ..
            } => Some((*seconds, *cooldown_until_ms, failed_over_to.clone())),
            _ => None,
        })
        .expect("event FloodWait");
    assert_eq!(fw.0, 30, "detik flood = X");
    // cooldown = 30_000 + jitter 1000..=4000.
    let delta = fw.1 - now;
    assert!(
        (31_000..=34_000).contains(&delta),
        "cooldown {delta} di luar 30+jitter"
    );
    // Alihkan ke bot sehat LAIN (bukan dirinya sendiri).
    let target = fw.2.expect("failover ke bot lain");
    assert_ne!(target, "bot-1");
    // Bot flood tidak schedulable;4 lain tetap bisa dipick.
    assert!(!pool.worker("bot-1").unwrap().state.is_schedulable());
    let pick = pool.pick_worker(now + 1).expect("masih ada sehat");
    assert_ne!(pick.worker, "bot-1");
    // Semua 4 sehat tidak menghasilkan AllWorkersCooling.
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, PoolEvent::AllWorkersCooling { .. }))
    );

    // Tick setelah cooldown → pulih.
    let recovered = pool.tick(fw.1 + 1);
    assert!(recovered.iter().any(|e| matches!(
        e,
        PoolEvent::WorkerRecovered { worker } if worker == "bot-1"
    )));
    assert_eq!(pool.worker("bot-1").unwrap().state, WorkerState::Active);
}

/// Semua bot cooldown → event countdown `AllWorkersCooling` (§12).
#[test]
fn semua_dingin_countdown() {
    let (mut pool, now) = pool_with::<2>();
    for i in 0..2 {
        pool.set_state(&format!("bot-{i}"), WorkerState::Active, now)
            .expect("state");
    }
    pool.on_flood_wait("bot-0", 30, now).expect("flood1");
    let ev = pool.on_flood_wait("bot-1", 5, now).expect("flood2");
    assert!(
        ev.iter()
            .any(|e| matches!(e, PoolEvent::AllWorkersCooling { .. })),
        "wajib countdown: {ev:?}"
    );
    assert!(pool.pick_worker(now).is_none(), "tak ada yang sehat");
}

/// `set_state` idempoten: status sama → `NoOp` (nol event/spam §12).
#[test]
fn set_state_idempoten() {
    let (mut pool, now) = pool_with::<1>();
    let t1 = pool
        .set_state("bot-0", WorkerState::Active, now)
        .expect("a");
    assert_eq!(t1, Transition::Changed);
    let t2 = pool
        .set_state("bot-0", WorkerState::Active, now)
        .expect("b");
    assert_eq!(t2, Transition::NoOp, "state sama = no-op");
    // Terminal terkunci.
    pool.set_state("bot-0", WorkerState::Revoked, now)
        .expect("rev");
    let err = pool
        .set_state("bot-0", WorkerState::Active, now)
        .expect_err("terminal terkunci");
    assert!(matches!(err, BotPoolError::InvalidTransition { .. }));
    // Worker tak dikenal.
    let err = pool
        .set_state("ghost", WorkerState::Active, now)
        .expect_err("ghost");
    assert!(matches!(err, BotPoolError::UnknownWorker(_)));
}

/// REVOKED/BANNED/NOT_ADMIN: tepat SATU event pada sinyal pertama,
/// pengulangan nol event (nol log spam §12).
#[test]
fn sinyal_senyap_tepat_satu_event() {
    let mut t = AdminTracker::new(5);
    let e1 = t.note_server_signal("bot-9", "REVOKED");
    assert_eq!(e1.len(), 1);
    assert!(matches!(e1[0], AdminEvent::ServerSignal { .. }));
    // Pengulangan berulang → NOL event.
    for _ in 0..10 {
        assert!(t.note_server_signal("bot-9", "REVOKED").is_empty());
    }
    // Status berbeda untuk worker sama → event baru (bukan spam — beda info).
    let e2 = t.note_server_signal("bot-9", "BANNED");
    assert_eq!(e2.len(), 1);
    assert!(t.note_server_signal("bot-8", "NOT_ADMIN").len() == 1);
}

/// Admin 49/50 & 50/50 (§19): peringatan menyala di 48, promote ke-50 OK,
/// ke-51 DITOLAK `AdminCapReached`.
#[test]
fn admin_49_50_dan_50_50() {
    let mut t = AdminTracker::new(0);
    for i in 0..47 {
        t.try_promote(&format!("b{i}")).expect("promote <48");
    }
    let ev = t.try_promote("b47").expect("promote 48");
    assert!(
        ev.iter()
            .any(|e| matches!(e, AdminEvent::QuotaWarn { admin_count: 48 })),
        "peringatan saat count menyentuh 48: {ev:?}"
    );
    let ev = t.try_promote("b48").expect("promote 49");
    assert!(
        !ev.iter().any(|e| matches!(e, AdminEvent::QuotaWarn { .. })),
        "peringatan tidak dobel: {ev:?}"
    );
    let ev = t.try_promote("b49").expect("promote 50");
    assert!(
        ev.iter()
            .any(|e| matches!(e, AdminEvent::QuotaFull { admin_count: 50 }))
    );
    assert_eq!(t.admin_count(), 50);
    let err = t.try_promote("b50").expect_err("50/50 tolak");
    assert_eq!(err, BotPoolError::AdminCapReached);
    assert_eq!(t.admin_count(), 50);
}

/// Demote trigger: hapus bot → demote langsung (count turun) / offline →
/// antre `pending_admin_revokes`, flush saat pulih.
#[test]
fn demote_trigger_dan_antrean() {
    let mut t = AdminTracker::new(10);
    let ev = t.remove_worker("bot-x", true);
    assert!(matches!(ev[0], AdminEvent::Demoted { .. }));
    assert_eq!(t.admin_count(), 9);

    let ev = t.remove_worker("bot-y", false);
    assert!(matches!(ev[0], AdminEvent::DemoteQueued { .. }));
    assert_eq!(t.pending_revokes(), &["bot-y".to_string()]);
    // Duplikat antre → tanpa event baru (idempoten).
    assert!(t.remove_worker("bot-y", false).is_empty());
    let ev = t.flush_revokes();
    assert!(matches!(ev[0], AdminEvent::RevokesFlushed { count: 1 }));
    assert!(t.pending_revokes().is_empty());
    assert_eq!(t.admin_count(), 8);
    // Flush kosong → nol event.
    assert!(t.flush_revokes().is_empty());
}

/// Cap ukuran: bot SELALU 2000 MiB meski pemilik Premium; user 4000 MiB.
#[test]
fn cap_ukuran_file_2000_4000() {
    assert_eq!(BotPool::max_worker_file_bytes(), 2000 * 1024 * 1024);
    assert_eq!(BotPool::max_user_file_bytes(false), 2000 * 1024 * 1024);
    assert_eq!(BotPool::max_user_file_bytes(true), 4000 * 1024 * 1024);
    // Batas worker tidak berubah oleh status premium pemilik.
    assert_eq!(
        BotPool::max_worker_file_bytes(),
        drive_botpool::MAX_BOT_FILE_BYTES
    );
}

/// Token bucket + paralel: preset Gentle membatasi in_flight=2.
#[test]
fn acquire_hormati_preset_dan_paralel() {
    let mut pool = BotPool::new();
    let now = 0;
    pool.add_worker("g", RatePreset::Gentle, now).expect("add");
    pool.set_state("g", WorkerState::Active, now).expect("act");
    assert_eq!(pool.try_acquire("g", now), Acquire::Ok);
    assert_eq!(pool.try_acquire("g", now), Acquire::Ok);
    // Paralel Gentle = 2 → slot ketiga ditahan meski token ada (burst 4).
    assert_eq!(pool.try_acquire("g", now), Acquire::NoToken);
    pool.release("g", 50);
    assert_eq!(pool.try_acquire("g", now), Acquire::Ok);
    // Worker tak dikenal.
    assert_eq!(pool.try_acquire("ghost", now), Acquire::Unknown);
    // Bukan Active → NotReady.
    pool.add_worker("p", RatePreset::Fast, now).expect("add");
    assert_eq!(pool.try_acquire("p", now), Acquire::NotReady);
}

/// Skor scheduler §12: bot lebih idle (EWMA rendah, token penuh, in_flight 0)
/// menang; tiebreak deterministik = urutan registrasi.
#[test]
fn skor_scheduler_deterministik() {
    let mut pool = BotPool::new();
    let now = 10_000;
    pool.add_worker("idle", RatePreset::Fast, now).expect("a");
    pool.add_worker("busy", RatePreset::Fast, now).expect("b");
    pool.set_state("idle", WorkerState::Active, now)
        .expect("ai");
    pool.set_state("busy", WorkerState::Active, now)
        .expect("bi");
    // Buat "busy" sibuk + lambat.
    for _ in 0..3 {
        assert_eq!(pool.try_acquire("busy", now), Acquire::Ok);
    }
    pool.release("busy", 900);
    pool.release("busy", 900);
    pool.release("busy", 900);

    let pick = pool.pick_worker(now).expect("pick");
    assert_eq!(pick.worker, "idle", "idle menang: {pick:?}");
    // Tiebreak: dua idle identik → yang registrasi duluan (indeks lebih kecil).
    let mut p2 = BotPool::new();
    p2.add_worker("aaa", RatePreset::Balanced, now).expect("a");
    p2.add_worker("bbb", RatePreset::Balanced, now).expect("b");
    p2.set_state("aaa", WorkerState::Active, now).expect("aa");
    p2.set_state("bbb", WorkerState::Active, now).expect("bb");
    let pick = p2.pick_worker(now).expect("pick2");
    assert_eq!(pick.worker, "aaa");
    // Skor persis sesuai rumus §12 untuk worker idle:
    // in_flight0, ewma 0, token burst →0 + 0 - (8*2) + index*0.001
    let idle_score = 0.0 + 0.0 - (8.0 * 2.0) + (0.0 * 0.001);
    assert!((pick.score - idle_score).abs() < 1e-9, "{}", pick.score);
}

/// Peringatan performa: sekali setelah aktif >10, reset di <=10 (idempoten).
#[test]
fn peringatan_performa_sekali() {
    let mut pool = BotPool::new();
    let now = 0;
    for i in 0..12 {
        pool.add_worker(&format!("b{i}"), RatePreset::Balanced, now)
            .expect("add");
        pool.set_state(&format!("b{i}"), WorkerState::Active, now)
            .expect("act");
    }
    let w1 = pool.check_performance();
    assert!(matches!(
        w1,
        Some(PoolEvent::PerformanceWarning { active_count: 12 })
    ));
    assert!(pool.check_performance().is_none(), "sekali saja");
    // Turun ke 10 → reset; naik lagi → warning baru.
    pool.set_state("b11", WorkerState::Disabled, now)
        .expect("off11");
    pool.set_state("b10", WorkerState::Disabled, now)
        .expect("off10");
    assert_eq!(pool.active_count(), 10, "tepat 10 = di bawah ambang");
    assert!(
        pool.check_performance().is_none(),
        "<=10 reset, tanpa event"
    );
    pool.set_state("b11", WorkerState::Active, now).expect("on");
    assert_eq!(pool.active_count(), 11);
    assert!(
        pool.check_performance().is_some(),
        "warning baru setelah reset"
    );
}

/// Rekonsiliasi estimator admin dengan angka server (§12).
#[test]
fn rekonsiliasi_estimator() {
    let mut t = AdminTracker::new(3);
    assert!(t.reconcile(3).is_empty(), "angka sama = no-op");
    let ev = t.reconcile(7);
    assert!(matches!(ev[0], AdminEvent::Reconciled { server_count: 7 }));
    assert_eq!(t.admin_count(), 7);
}

/// `update_rate_limit` mengubah bucket worker; id asing = `UnknownWorker`.
#[test]
fn update_rate_limit_worker() {
    let (mut pool, _now) = pool_with::<2>();
    pool.update_rate_limit("bot-1", 33, 7).expect("update");
    let w = pool.worker("bot-1").expect("worker");
    assert_eq!(w.bucket.rate_interval_ms, 33);
    assert_eq!(w.bucket.burst, 7);
    let err = pool
        .update_rate_limit("hantu", 33, 7)
        .expect_err("wajib gagal");
    assert!(matches!(err, BotPoolError::UnknownWorker(_)), "{err:?}");
}
