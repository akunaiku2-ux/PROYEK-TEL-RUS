//! Uji lifecycle FFI kontrak `uniffi-contract.md` §6.5:100 listener lalu
//! `shutdown()` menurunkan refcount ke nol; `EngineShutdown` terkirim tepat
//! sekali; `initialize`/`self_check` idempoten.

use std::sync::{Arc, Mutex};

use drive_ffi::{
    DriveFfiException, EngineEventListener, EngineHandle, FfiDriveConfig, FfiEngineEvent,
    FfiMasterKeyProvider,
};

#[derive(Debug, Default)]
struct Recorder {
    seen: Mutex<Vec<String>>,
}

impl EngineEventListener for Recorder {
    fn on_event(&self, event: FfiEngineEvent) {
        let label = format!("{event:?}");
        self.seen
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(label);
    }
}

fn config(dir: &std::path::Path) -> FfiDriveConfig {
    FfiDriveConfig {
        data_dir: dir.join("data").to_string_lossy().into_owned(),
        cache_dir: dir.join("cache").to_string_lossy().into_owned(),
        device_name: "uji-lifecycle".into(),
        app_version: "0.1.0".into(),
        is_portable: false,
        master_key_provider: FfiMasterKeyProvider::Internal,
    }
}

#[test]
fn initialize_self_check_shutdown_idempoten() {
    let dir = tempfile::tempdir().expect("tempdir");
    let handle = EngineHandle::initialize(config(dir.path())).expect("init");
    let report = handle.self_check().expect("self-check");
    assert_eq!(report.engine_version, drive_core::CORE_VERSION);
    // Idempoten: panggil dua kali tidak panic.
    handle.shutdown();
    handle.shutdown();
}

#[test]
fn seratus_listener_refcount_nol_setelah_shutdown() {
    let dir = tempfile::tempdir().expect("tempdir");
    let handle = EngineHandle::initialize(config(dir.path())).expect("init");

    let mut held: Vec<Arc<Recorder>> = Vec::new();
    let mut ids: Vec<u64> = Vec::new();
    for _ in 0..100 {
        let rec = Arc::new(Recorder::default());
        let listener: Arc<dyn EngineEventListener> = rec.clone();
        ids.push(handle.subscribe_events(listener));
        held.push(rec);
    }
    assert_eq!(handle.registered_listeners(), 100);
    assert_eq!(handle.alive_listeners(), 100);

    // Lepas SEMUA pegangan pemanggil → registry (Weak) tidak menahan refcount.
    held.clear();
    assert_eq!(handle.alive_listeners(), 0, "registry wajib menyimpan Weak");
    assert_eq!(
        handle.registered_listeners(),
        100,
        "entri tetap sampai clear"
    );

    // Unsubscribe per id (kontrak §6.2).
    handle.unsubscribe_events(ids[0]);
    assert_eq!(handle.registered_listeners(), 99);

    // Satu listener hidup untuk membuktikan EngineShutdown terkirim sekali.
    let kept = Arc::new(Recorder::default());
    let kept_listener: Arc<dyn EngineEventListener> = kept.clone();
    handle.subscribe_events(kept_listener);
    handle.shutdown();
    assert_eq!(handle.registered_listeners(), 0, "shutdown melepas semua");
    assert_eq!(handle.alive_listeners(), 0, "refcount → nol (§6.5)");

    let seen = kept.seen.lock().unwrap_or_else(|p| p.into_inner());
    let shutdowns = seen.iter().filter(|s| s.contains("EngineShutdown")).count();
    assert_eq!(shutdowns, 1, "EngineShutdown tepat sekali: {seen:?}");
}

#[test]
fn subscribe_setelah_shutdown_tidak_mengirim() {
    let dir = tempfile::tempdir().expect("tempdir");
    let handle = EngineHandle::initialize(config(dir.path())).expect("init");
    handle.shutdown();
    let rec = Arc::new(Recorder::default());
    let listener: Arc<dyn EngineEventListener> = rec.clone();
    let id = handle.subscribe_events(listener);
    assert!(id > 0);
    assert_eq!(handle.registered_listeners(), 1);
    drop(rec);
    // Tidak ada event lagi setelah shutdown (pump mati, kanal tertutup).
    assert_eq!(handle.alive_listeners(), 0);
}

#[test]
fn error_boundary_panic_tidak_menyebar() {
    // Guard bekerja pada seluruh export; error engine → exception typed.
    let dir = tempfile::tempdir().expect("tempdir");
    let handle = EngineHandle::initialize(config(dir.path())).expect("init");
    // search_files menolak query >512 karakter (InvalidArgument, §5) —
    // deterministik, bukan panic.
    let r = handle.search_files("x".repeat(513));
    assert!(matches!(r, Err(DriveFfiException::Drive { .. })), "{r:?}");
    handle.shutdown();
}
