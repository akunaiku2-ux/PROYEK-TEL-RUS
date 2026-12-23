//! Lifecycle admin channel (§12 — menutup discussion #566 teldrive): batas 50,
//! peringatan `>= 48`, hak minimal promote, demote saat hapus (atau antre
//! `pending_admin_revokes` saat offline), sinyal senyap 1-event.

use crate::error::BotPoolError;
use crate::{ADMIN_QUOTA_WARN_AT, MAX_CHANNEL_ADMINS};

/// Event UI/audit yang dihasilkan operasi admin (idempoten — hanya perubahan
/// nyata yang menghasilkan event).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdminEvent {
    /// Promote sukses dengan hak minimal.
    Promoted {
        /// Worker yang dipromosikan.
        worker: String,
        /// Estimasi jumlah admin setelah promote.
        admin_count: u32,
    },
    /// Jumlah admin menyentuh ambang peringatan (>= 48).
    QuotaWarn {
        /// Estimasi jumlah admin.
        admin_count: u32,
    },
    /// Batas 50 tercapai — promote berikutnya ditolak.
    QuotaFull {
        /// Estimasi jumlah admin.
        admin_count: u32,
    },
    /// Demote langsung dieksekusi (server terjangkau).
    Demoted {
        /// Worker yang di-demote.
        worker: String,
        /// Estimasi jumlah admin setelah demote.
        admin_count: u32,
    },
    /// Server tidak terjangkau → demote masuk antrean.
    DemoteQueued {
        /// Worker yang menunggu dicabut admin-nya.
        worker: String,
        /// Panjang antrean.
        queued: usize,
    },
    /// Antrean revoke dikirim saat koneksi pulih.
    RevokesFlushed {
        /// Jumlah revoke yang dikirim.
        count: usize,
    },
    /// Sinyal senyap: status server (`REVOKED`/`BANNED`/`NOT_ADMIN`) diterima
    /// PERTAMA KALI — tepat satu event, pengulangan = no-op (§12 nol spam).
    ServerSignal {
        /// Worker yang kena sinyal.
        worker: String,
        /// Status yang dilaporkan server.
        signal: String,
    },
    /// Rekonsiliasi estimator dengan angka server.
    Reconciled {
        /// Angka admin menurut server.
        server_count: u32,
    },
}

/// Tracker admin per channel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AdminTracker {
    /// Estimasi jumlah admin channel (dari DB/server, §12 `admin_count_est`).
    admin_count: u32,
    /// Peringatan kuota sudah dikirim (idempoten — sekali per crossing).
    warn_emitted: bool,
    /// Antrean `pending_admin_revokes` (worker offline saat hapus).
    pending_revokes: Vec<String>,
    /// Sinyal senyap yang sudah dilaporkan (worker → status) — cegah spam.
    silent_seen: Vec<(String, String)>,
}

impl AdminTracker {
    /// Tracker dengan estimasi awal (0 bila tak diketahui).
    #[must_use]
    pub fn new(admin_count_est: u32) -> Self {
        Self {
            admin_count: admin_count_est,
            ..Self::default()
        }
    }

    /// Estimasi jumlah admin saat ini.
    #[must_use]
    pub fn admin_count(&self) -> u32 {
        self.admin_count
    }

    /// Antrean revoke tertunda.
    #[must_use]
    pub fn pending_revokes(&self) -> &[String] {
        &self.pending_revokes
    }

    /// Promote bot ke channel dengan hak minimal
    /// (`post_messages`, `edit_messages`, `delete_messages`).
    ///
    /// - `>= ADMIN_QUOTA_WARN_AT` → event `QuotaWarn` (sekali).
    /// - `>= 50` → [`BotPoolError::AdminCapReached`] (tolak, §12).
    pub fn try_promote(&mut self, worker: &str) -> Result<Vec<AdminEvent>, BotPoolError> {
        if self.admin_count >= MAX_CHANNEL_ADMINS {
            return Err(BotPoolError::AdminCapReached);
        }
        let mut events = Vec::new();
        self.admin_count += 1;
        if self.admin_count >= ADMIN_QUOTA_WARN_AT && !self.warn_emitted {
            self.warn_emitted = true;
            events.push(AdminEvent::QuotaWarn {
                admin_count: self.admin_count,
            });
        }
        events.push(AdminEvent::Promoted {
            worker: worker.to_string(),
            admin_count: self.admin_count,
        });
        if self.admin_count >= MAX_CHANNEL_ADMINS {
            events.push(AdminEvent::QuotaFull {
                admin_count: self.admin_count,
            });
        }
        Ok(events)
    }

    /// Hapus bot dari channel: `server_reachable = true` → demote langsung
    /// (hak kosong); `false` → antrekan ke `pending_admin_revokes` (§12).
    pub fn remove_worker(&mut self, worker: &str, server_reachable: bool) -> Vec<AdminEvent> {
        let mut events = Vec::new();
        if server_reachable {
            if self.admin_count > 0 {
                self.admin_count -= 1;
            }
            self.pending_revokes.retain(|w| w != worker);
            events.push(AdminEvent::Demoted {
                worker: worker.to_string(),
                admin_count: self.admin_count,
            });
        } else if !self.pending_revokes.iter().any(|w| w == worker) {
            self.pending_revokes.push(worker.to_string());
            events.push(AdminEvent::DemoteQueued {
                worker: worker.to_string(),
                queued: self.pending_revokes.len(),
            });
        }
        events
    }

    /// Kirim antrean revoke saat koneksi pulih (idempoten: antrean dikosongkan).
    pub fn flush_revokes(&mut self) -> Vec<AdminEvent> {
        if self.pending_revokes.is_empty() {
            return Vec::new();
        }
        let count = self.pending_revokes.len();
        self.admin_count = self.admin_count.saturating_sub(count as u32);
        self.pending_revokes.clear();
        vec![AdminEvent::RevokesFlushed { count }]
    }

    /// Sinyal server senyap §12: `REVOKED`/`BANNED`/`NOT_ADMIN` — **tepat satu
    /// event per (worker, status)**; pengulangan = no-op nol spam.
    pub fn note_server_signal(&mut self, worker: &str, signal: &str) -> Vec<AdminEvent> {
        let key = (worker.to_string(), signal.to_string());
        if self.silent_seen.contains(&key) {
            return Vec::new();
        }
        self.silent_seen.push(key);
        vec![AdminEvent::ServerSignal {
            worker: worker.to_string(),
            signal: signal.to_string(),
        }]
    }

    /// Rekonsiliasi estimator dengan angka server (§12 counter estimasi).
    pub fn reconcile(&mut self, server_count: u32) -> Vec<AdminEvent> {
        if self.admin_count == server_count {
            return Vec::new();
        }
        self.admin_count = server_count;
        self.warn_emitted = server_count >= ADMIN_QUOTA_WARN_AT;
        vec![AdminEvent::Reconciled {
            server_count,
        }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Promote ditolak tepat di 50; peringatan menyala saat count menyentuh
    /// 48 (§12 `>= 48`).
    #[test]
    fn batas_50_dan_peringatan_48() {
        let mut t = AdminTracker::new(0);
        for i in 0..47 {
            let ev = t.try_promote(&format!("bot{i}")).expect("promote");
            assert!(!ev.iter().any(|e| matches!(e, AdminEvent::QuotaWarn { .. })));
        }
        assert_eq!(t.admin_count(), 47);
        // Promote ke-48 → count 48 → PERTAMA KALI peringatan.
        let ev = t.try_promote("bot47").expect("promote 48");
        assert!(
            ev.iter()
                .any(|e| matches!(e, AdminEvent::QuotaWarn { admin_count: 48 })),
            "peringatan wajib di 48/50: {ev:?}"
        );
        // 49 & 50 → tanpa peringatan baru; 50 menandai QuotaFull.
        let ev = t.try_promote("bot48").expect("promote 49");
        assert!(!ev.iter().any(|e| matches!(e, AdminEvent::QuotaWarn { .. })));
        let ev = t.try_promote("bot49").expect("promote 50");
        assert!(ev.iter().any(|e| matches!(e, AdminEvent::QuotaFull { .. })));
        assert_eq!(t.admin_count(), 50);
        // 50/50 → DITOLAK.
        let err = t.try_promote("bot50").expect_err("wajib tolak");
        assert_eq!(err, BotPoolError::AdminCapReached);
        assert_eq!(t.admin_count(), 50, "tolak tidak mengubah count");
    }
}
