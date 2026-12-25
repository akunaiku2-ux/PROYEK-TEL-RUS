//! Lifecycle listener (kontrak `uniffi-contract.md` §6, WAJIB): registry
//! menyimpan `Weak` — engine → listener → engine dilarang; `shutdown()`
//! melepas SEMUA listener; exception callback ditangkap (listener tidak
//! dihapus otomatis — kontrak §7).

use std::collections::HashMap;
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

use crate::events::FfiEngineEvent;

/// Listener event engine dari sisi Kotlin (foreign trait UniFFI).
///
/// `#[uniffi::export(rust, foreign)]` — padanan modern `callback_interface`
/// (yang deprecated dan hanya menerima `Box<dyn Trait>`); foreign trait
/// mendukung `Arc<dyn Trait>` sehingga registry `Weak` kontrak §6.3 dapat
/// bekerja. Kotlin mengimplementasi interface ini; Rust juga (uji).
#[uniffi::export(rust, foreign)]
pub trait EngineEventListener: Send + Sync {
    fn on_event(&self, event: FfiEngineEvent);
}

/// Registry listener: `Weak` + id monoton; aman dipanggil lintas thread.
#[derive(Default)]
pub(crate) struct ListenerRegistry {
    next_id: AtomicU64,
    map: Mutex<HashMap<u64, Weak<dyn EngineEventListener>>>,
}

impl ListenerRegistry {
    /// Daftarkan listener; kembalikan `subscription_id` (kontrak §6.1).
    pub(crate) fn subscribe(&self, listener: Arc<dyn EngineEventListener>) -> u64 {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        let weak = Arc::downgrade(&listener);
        self.map
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(id, weak);
        id
    }

    /// Lepas satu listener (idempotent — kontrak §6.2).
    pub(crate) fn unsubscribe(&self, id: u64) {
        self.map
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(&id);
    }

    /// Lepas SEMUA listener (dipanggil `shutdown()` — kontrak §6.4).
    pub(crate) fn clear(&self) {
        self.map.lock().unwrap_or_else(|p| p.into_inner()).clear();
    }

    /// Jumlah listener terdaftar (diagnostik §6.5 / self-check).
    pub(crate) fn len(&self) -> usize {
        self.map.lock().unwrap_or_else(|p| p.into_inner()).len()
    }

    /// Jumlah listener yang masih hidup (Weak ter-upgrade) — bukti refcount
    /// untuk uji100-listener kontrak §6.5.
    pub(crate) fn alive(&self) -> usize {
        self.map
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .values()
            .filter(|w| w.strong_count() > 0)
            .count()
    }

    /// Kirim event ke semua listener hidup.
    ///
    /// Snapshot dulu, kunci DILEPAS sebelum memanggil callback (callback boleh
    /// `unsubscribe` tanpa deadlock). Exception callback ditangkap per
    /// listener: satu listener bermasalah tidak mematikan bus (kontrak §7).
    pub(crate) fn dispatch(&self, event: &FfiEngineEvent) {
        let targets: Vec<Arc<dyn EngineEventListener>> = {
            let map = self.map.lock().unwrap_or_else(|p| p.into_inner());
            map.values().filter_map(Weak::upgrade).collect()
        };
        for listener in targets {
            let ev = event.clone();
            let _ = std::panic::catch_unwind(AssertUnwindSafe(|| {
                listener.on_event(ev);
            }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex as StdMutex;

    #[derive(Debug, Default)]
    struct Recorder {
        seen: StdMutex<Vec<String>>,
        panic_on: Option<String>,
    }

    impl EngineEventListener for Recorder {
        fn on_event(&self, event: FfiEngineEvent) {
            let label = format!("{event:?}");
            if self.panic_on.as_deref() == Some("all") {
                panic!("listener uji");
            }
            self.seen
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(label);
        }
    }

    #[test]
    fn weak_tidak_mempertahankan_listener() {
        let reg = ListenerRegistry::default();
        let listener: Arc<dyn EngineEventListener> = Arc::new(Recorder::default());
        let id = reg.subscribe(Arc::clone(&listener));
        assert_eq!(reg.len(), 1);
        assert_eq!(reg.alive(), 1);
        // Pemegang tunggal dibuang → listener mati walau belum unsubscribe.
        drop(listener);
        assert_eq!(reg.alive(), 0);
        assert_eq!(reg.len(), 1); // entri Weak masih ada sampai unsubscribe
        reg.unsubscribe(id);
        assert_eq!(reg.len(), 0);
    }

    #[test]
    fn shutdown_clear_melepas_semua() {
        let reg = ListenerRegistry::default();
        for _ in 0..100 {
            let l: Arc<dyn EngineEventListener> = Arc::new(Recorder::default());
            reg.subscribe(l);
        }
        assert_eq!(reg.len(), 100);
        reg.clear();
        assert_eq!(reg.len(), 0);
        assert_eq!(reg.alive(), 0);
    }

    #[test]
    fn exception_callback_tidak_menghapus_listener() {
        let reg = ListenerRegistry::default();
        let bad: Arc<dyn EngineEventListener> = Arc::new(Recorder {
            seen: StdMutex::default(),
            panic_on: Some("all".into()),
        });
        let good_rec = Arc::new(Recorder::default());
        let good: Arc<dyn EngineEventListener> = good_rec.clone();
        reg.subscribe(bad);
        reg.subscribe(good);
        let ev = FfiEngineEvent::SettingsChanged;
        // Tidak panik; listener tetap terdaftar (kontrak §7).
        reg.dispatch(&ev);
        assert_eq!(reg.len(), 2);
        let seen = good_rec.seen.lock().unwrap_or_else(|p| p.into_inner());
        assert_eq!(seen.len(), 1);
    }
}
