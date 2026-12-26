//! Scheduler anti-`FLOOD_WAIT` (Master Prompt §12): token bucket per worker,
//! skor least-busy deterministik, failover eksplisit, preset rate-limit.

use crate::bucket::{RatePreset, TokenBucket, jitter_ms};
use crate::error::BotPoolError;
use crate::state::{Transition, WorkerState};

/// Event pool yang dihasilkan operasi (idempoten — hanya perubahan nyata).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PoolEvent {
    /// Worker masuk pool.
    WorkerAdded {
        /// Id worker.
        worker: String,
    },
    /// Status berubah (tepat SATU event per perubahan §12).
    StateChanged {
        /// Id worker.
        worker: String,
        /// Status lama.
        from: WorkerState,
        /// Status baru.
        to: WorkerState,
    },
    /// `FLOOD_WAIT_X` diterima: cooldown `X + jitter(1..=4)` + backoff lembut.
    FloodWait {
        /// Id worker kena flood.
        worker: String,
        /// Detik flood dari server.
        seconds: u64,
        /// Cooldown absolut (ms epoch).
        cooldown_until_ms: u64,
        /// Pekerjaan dialihkan ke worker ini (bila ada sehat lain).
        failed_over_to: Option<String>,
    },
    /// Semua worker sedang dingin — UI menampilkan countdown.
    AllWorkersCooling {
        /// Waktu worker pertama pulih (ms epoch).
        next_available_ms: u64,
    },
    /// Worker pulih dari cooldown/flood (tick).
    WorkerRecovered {
        /// Id worker.
        worker: String,
    },
    /// >10 bot aktif sekaligus — peringatan performa (sekali per crossing §12).
    PerformanceWarning {
        /// Jumlah aktif.
        active_count: usize,
    },
}

/// Worker dalam pool.
#[derive(Debug, Clone, PartialEq)]
pub struct Worker {
    /// Id unik.
    pub id: String,
    /// Status saat ini.
    pub state: WorkerState,
    /// Preset rate-limit aktif.
    pub preset: RatePreset,
    /// Bucket token.
    pub bucket: TokenBucket,
    /// Operasi paralel berjalan.
    pub in_flight: u32,
    /// Batas paralel (dari preset).
    pub max_parallel: u32,
    /// EWMA latensi (ms).
    pub ewma_latency_ms: f64,
    /// Cooldown absolut (ms) — 0 bila tidak dingin.
    pub cooldown_until_ms: u64,
    /// Username bot hasil `getMe` (`None` bila belum terverifikasi, M7e).
    pub username: Option<String>,
    /// Token Bot API hasil verifikasi — HANYA in-memory (M7e); persistensi
    /// menyimpan seal-nya di `bot_workers.token_sealed`, bukan mentah.
    pub token: Option<String>,
    /// Hitungan flood (untuk jitter deterministik).
    flood_seq: u64,
}

/// Hasil akuisisi token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Acquire {
    /// Dapat token — operasi boleh jalan.
    Ok,
    /// Bucket kosong (rate limit biasa — coba worker lain).
    NoToken,
    /// Worker dingin (cooldown/flood/offline).
    Cooling,
    /// Status worker bukan `Active`.
    NotReady,
    /// Worker tidak dikenal.
    Unknown,
}

/// Penjatahan worker: id terpilih + skornya (untuk audit/tes).
#[derive(Debug, Clone, PartialEq)]
pub struct Pick {
    /// Id worker terpilih.
    pub worker: String,
    /// Skor (lebih kecil = lebih baik).
    pub score: f64,
}

/// Pool bot dalam memori — persistensi (tabel `bot_workers`) menjadi tugas
/// pemanggil (drive-core/drive-sync) via [`Worker`] yang diekspos penuh.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BotPool {
    workers: Vec<Worker>,
    perf_warn_emitted: bool,
}

impl BotPool {
    /// Pool kosong.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Daftar worker (snapshot).
    #[must_use]
    pub fn workers(&self) -> &[Worker] {
        &self.workers
    }

    /// Cari worker.
    #[must_use]
    pub fn worker(&self, id: &str) -> Option<&Worker> {
        self.workers.iter().find(|w| w.id == id)
    }

    /// Tambah worker (state `Pending`; id unik — duplikat = error).
    pub fn add_worker(
        &mut self,
        id: &str,
        preset: RatePreset,
        now_ms: u64,
    ) -> Result<Vec<PoolEvent>, BotPoolError> {
        if self.workers.iter().any(|w| w.id == id) {
            return Err(BotPoolError::UnknownWorker(format!("duplikat: {id}")));
        }
        self.workers.push(Worker {
            id: id.to_string(),
            state: WorkerState::Pending,
            preset,
            bucket: TokenBucket::from_preset(preset, now_ms),
            in_flight: 0,
            max_parallel: preset.max_parallel(),
            ewma_latency_ms: 0.0,
            cooldown_until_ms: 0,
            flood_seq: 0,
            username: None,
            token: None,
        });
        Ok(vec![PoolEvent::WorkerAdded {
            worker: id.to_string(),
        }])
    }

    /// Tetapkan username/token hasil verifikasi Bot API (M7e); `None`
    /// mempertahankan nilai lama. Mengembalikan `false` bila tak ada.
    pub fn set_worker_identity(
        &mut self,
        id: &str,
        username: Option<String>,
        token: Option<String>,
    ) -> bool {
        match self.workers.iter_mut().find(|w| w.id == id) {
            Some(w) => {
                if username.is_some() {
                    w.username = username;
                }
                if token.is_some() {
                    w.token = token;
                }
                true
            }
            None => false,
        }
    }

    /// Terapkan transisi status — idempoten (state sama = `NoOp`, nol event).
    pub fn set_state(
        &mut self,
        id: &str,
        to: WorkerState,
        _now_ms: u64,
    ) -> Result<Transition, BotPoolError> {
        let w = self
            .workers
            .iter_mut()
            .find(|w| w.id == id)
            .ok_or_else(|| BotPoolError::UnknownWorker(id.to_string()))?;
        if !w.state.can_transition_to(to) {
            return Err(BotPoolError::InvalidTransition {
                from: w.state.as_str().to_string(),
                to: to.as_str().to_string(),
            });
        }
        if w.state == to {
            return Ok(Transition::NoOp);
        }
        w.state = to;
        if to.is_terminal() {
            // Terminal: jangan pernah lagi dipilih.
            w.cooldown_until_ms = u64::MAX;
        } else if to == WorkerState::Active {
            w.cooldown_until_ms = 0;
        }
        Ok(Transition::Changed)
    }

    /// Ambil event `StateChanged` setelah [`Self::set_state`] `Changed`
    /// (pemisahan agar pemanggil dapat mencatat 1 event tanpa duplikat).
    #[must_use]
    pub fn state_event(id: &str, from: WorkerState, to: WorkerState) -> PoolEvent {
        PoolEvent::StateChanged {
            worker: id.to_string(),
            from,
            to,
        }
    }

    /// Akuisisi satu slot kerja (token + paralel + sehat).
    pub fn try_acquire(&mut self, id: &str, now_ms: u64) -> Acquire {
        let Some(w) = self.workers.iter_mut().find(|w| w.id == id) else {
            return Acquire::Unknown;
        };
        if !w.state.is_schedulable() {
            return Acquire::NotReady;
        }
        if w.cooldown_until_ms > now_ms {
            return Acquire::Cooling;
        }
        if w.in_flight >= w.max_parallel {
            return Acquire::NoToken;
        }
        if w.bucket.try_acquire(now_ms) {
            w.in_flight += 1;
            Acquire::Ok
        } else {
            Acquire::NoToken
        }
    }

    /// Selesaikan satu slot kerja + perbarui EWMA latensi.
    pub fn release(&mut self, id: &str, latency_ms: u64) {
        if let Some(w) = self.workers.iter_mut().find(|w| w.id == id) {
            w.in_flight = w.in_flight.saturating_sub(1);
            // EWMA alpha = 0.2 — stabil terhadap spike tunggal.
            let sample = latency_ms as f64;
            w.ewma_latency_ms = if w.ewma_latency_ms == 0.0 {
                sample
            } else {
                w.ewma_latency_ms * 0.8 + sample * 0.2
            };
            if w.state == WorkerState::Cooldown {
                w.state = WorkerState::Active;
            }
            w.bucket.heal_interval(w.preset);
        }
    }

    /// `FLOOD_WAIT_X` (§12): cooldown `X*1000 + jitter(1..=4)*1000`, backoff
    /// lembut bucket, alihkan ke bot sehat lain; semua dingin → countdown event.
    pub fn on_flood_wait(
        &mut self,
        id: &str,
        seconds: u64,
        now_ms: u64,
    ) -> Result<Vec<PoolEvent>, BotPoolError> {
        let idx = self
            .workers
            .iter()
            .position(|w| w.id == id)
            .ok_or_else(|| BotPoolError::UnknownWorker(id.to_string()))?;
        {
            let w = &mut self.workers[idx];
            w.flood_seq = w.flood_seq.wrapping_add(1);
            let seed =
                w.id.bytes()
                    .fold(0u64, |a, b| a.wrapping_mul(31).wrapping_add(u64::from(b)));
            let jitter = jitter_ms(seed, w.flood_seq);
            w.cooldown_until_ms = now_ms + seconds * 1_000 + jitter;
            w.state = WorkerState::FloodWait;
            w.in_flight = 0; // in-flight lama batal — job dialihkan
            w.bucket.backoff();
        }
        let mut events = Vec::new();
        // Alihkan: pilih worker sehat berikutnya (skor, tanpa token — cukup
        // sehat & tak dingin).
        let failed_over_to = self.pick_worker(now_ms).map(|p| p.worker);
        events.push(PoolEvent::FloodWait {
            worker: id.to_string(),
            seconds,
            cooldown_until_ms: self.workers[idx].cooldown_until_ms,
            failed_over_to: failed_over_to.clone(),
        });
        if failed_over_to.is_none() {
            let next = self
                .workers
                .iter()
                .filter(|w| !w.state.is_terminal())
                .map(|w| w.cooldown_until_ms)
                .filter(|c| *c > now_ms)
                .min()
                .unwrap_or(now_ms);
            events.push(PoolEvent::AllWorkersCooling {
                next_available_ms: next,
            });
        }
        Ok(events)
    }

    /// Tick pemulihan: worker yang cooldown-nya lewat → `Active` (+ event).
    pub fn tick(&mut self, now_ms: u64) -> Vec<PoolEvent> {
        let mut events = Vec::new();
        for w in &mut self.workers {
            if matches!(w.state, WorkerState::FloodWait | WorkerState::Cooldown)
                && w.cooldown_until_ms <= now_ms
                && w.cooldown_until_ms != u64::MAX
            {
                w.state = WorkerState::Active;
                w.cooldown_until_ms = 0;
                events.push(PoolEvent::WorkerRecovered {
                    worker: w.id.clone(),
                });
            }
        }
        events
    }

    /// Pilih worker dengan skor §12:
    /// `(in_flight * 10.0) + (ewma / 100.0) - (tokens * 2.0) + tiebreak`.
    /// Lebih kecil = lebih baik; tiebreak deterministik (urutan registrasi).
    #[must_use]
    pub fn pick_worker(&mut self, now_ms: u64) -> Option<Pick> {
        let mut best: Option<Pick> = None;
        for (i, w) in self.workers.iter_mut().enumerate() {
            if !w.state.is_schedulable() || w.cooldown_until_ms > now_ms {
                continue;
            }
            let tokens = w.bucket.tokens(now_ms);
            let score = (f64::from(w.in_flight) * 10.0) + (w.ewma_latency_ms / 100.0)
                - (tokens * 2.0)
                + (i as f64 * 0.001);
            let better = match &best {
                None => true,
                Some(b) => score < b.score,
            };
            if better {
                best = Some(Pick {
                    worker: w.id.clone(),
                    score,
                });
            }
        }
        best
    }

    /// Jumlah worker `Active` (untuk peringatan performa >10 §12).
    #[must_use]
    pub fn active_count(&self) -> usize {
        self.workers
            .iter()
            .filter(|w| w.state == WorkerState::Active)
            .count()
    }

    /// Peringatan performa idempoten: sekali setelah crossing `> 10`.
    pub fn check_performance(&mut self) -> Option<PoolEvent> {
        let active = self.active_count();
        if active > 10 && !self.perf_warn_emitted {
            self.perf_warn_emitted = true;
            return Some(PoolEvent::PerformanceWarning {
                active_count: active,
            });
        }
        if active <= 10 {
            self.perf_warn_emitted = false;
        }
        None
    }

    /// Hapus worker dari pool (state `Retired` tersimpan di event saja —
    /// baris DB dihapus/diarsipkan oleh pemanggil).
    pub fn remove_worker(&mut self, id: &str) -> Result<Vec<PoolEvent>, BotPoolError> {
        let idx = self
            .workers
            .iter()
            .position(|w| w.id == id)
            .ok_or_else(|| BotPoolError::UnknownWorker(id.to_string()))?;
        let w = self.workers.remove(idx);
        Ok(vec![PoolEvent::StateChanged {
            worker: w.id,
            from: w.state,
            to: WorkerState::Retired,
        }])
    }

    /// Ubah rate-limit worker (interval/burst bucket) — `update_bot_rate_limit`.
    /// Preset awal tetap tercatat; nilai bucket adalah kebenaran terbaca.
    pub fn update_rate_limit(
        &mut self,
        id: &str,
        interval_ms: u64,
        burst: u32,
    ) -> Result<(), BotPoolError> {
        let w = self
            .workers
            .iter_mut()
            .find(|w| w.id == id)
            .ok_or_else(|| BotPoolError::UnknownWorker(id.to_string()))?;
        w.bucket.set_limits(interval_ms, burst);
        Ok(())
    }

    /// Batas ukuran file worker bot SELALU 2000 MiB (§12 — meski pemilik
    /// Premium); user Premium sendiri 4000 MiB.
    #[must_use]
    pub const fn max_worker_file_bytes() -> u64 {
        crate::MAX_BOT_FILE_BYTES
    }

    /// Batas file untuk akun user: Premium 4000 MiB, reguler 2000 MiB.
    #[must_use]
    pub const fn max_user_file_bytes(is_premium: bool) -> u64 {
        if is_premium {
            crate::MAX_PREMIUM_FILE_BYTES
        } else {
            crate::MAX_BOT_FILE_BYTES
        }
    }
}
