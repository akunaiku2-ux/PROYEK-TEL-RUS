//! Mesin status worker (Master Prompt §12): **13 status** dengan transisi
//! idempoten — status sama = no-op tanpa event (nol spam log), status terminal
//! (`Revoked`/`Banned`) hanya menghasilkan SATU event pada perubahan pertama.

/// Status worker bot (13 varian — dikunci tes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WorkerState {
    /// Baru terdaftar, belum diperiksa.
    Pending,
    /// Sedang dipromosikan / diverifikasi ke channel.
    Registering,
    /// Sehat dan siap menerima pekerjaan.
    Active,
    /// Dingin setelah backoff sukses berikutnya menunggu jendela rate.
    Cooldown,
    /// Menunggu `FLOOD_WAIT_X` (detik server).
    FloodWait,
    /// Merespons tapi lambat / error rate naik.
    Degraded,
    /// Token dicabut pemilik.
    Revoked,
    /// Bot diban Telegram.
    Banned,
    /// Kehilangan hak admin di channel target.
    NotAdmin,
    /// Di-demote (hak dikosongkan) oleh operasi pool.
    Demoted,
    /// Tidak merespons health check.
    Offline,
    /// Dimatikan manual oleh pengguna.
    Disabled,
    /// Dihapus permanen dari pool.
    Retired,
}

impl WorkerState {
    /// Nama stabil untuk persistensi/UI.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Registering => "registering",
            Self::Active => "active",
            Self::Cooldown => "cooldown",
            Self::FloodWait => "flood_wait",
            Self::Degraded => "degraded",
            Self::Revoked => "revoked",
            Self::Banned => "banned",
            Self::NotAdmin => "not_admin",
            Self::Demoted => "demoted",
            Self::Offline => "offline",
            Self::Disabled => "disabled",
            Self::Retired => "retired",
        }
    }

    /// State terminal — tidak boleh bertransisi keluar.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Revoked | Self::Banned | Self::Retired)
    }

    /// State yang boleh menerima pekerjaan upload.
    #[must_use]
    pub const fn is_schedulable(self) -> bool {
        matches!(self, Self::Active)
    }

    /// "Sinyal senyap" §12: perubahan ke state ini wajib TEPAT SATU event.
    #[must_use]
    pub const fn is_silent_signal(self) -> bool {
        matches!(self, Self::Revoked | Self::Banned | Self::NotAdmin)
    }

    /// Validitas transisi (state terminal dikunci; sisanya longgar tapi
    /// self-transition selalu sah = idempoten).
    #[must_use]
    pub fn can_transition_to(self, to: Self) -> bool {
        if self == to {
            return true; // idempoten
        }
        if self.is_terminal() {
            return false;
        }
        true
    }
}

/// Hasil menerapkan transisi — membedakan no-op dari perubahan nyata.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transition {
    /// Status sama → tanpa event, tanpa perubahan (nol spam §12).
    NoOp,
    /// Status berubah → SATU event `StateChanged`.
    Changed,
    /// Transisi ilegal → pool menolak dengan `InvalidTransition`.
    Rejected,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Jumlah varian status = 13 (kontrak §12).
    #[test]
    fn jumlah_status_13() {
        let all = [
            WorkerState::Pending,
            WorkerState::Registering,
            WorkerState::Active,
            WorkerState::Cooldown,
            WorkerState::FloodWait,
            WorkerState::Degraded,
            WorkerState::Revoked,
            WorkerState::Banned,
            WorkerState::NotAdmin,
            WorkerState::Demoted,
            WorkerState::Offline,
            WorkerState::Disabled,
            WorkerState::Retired,
        ];
        let mut seen = std::collections::HashSet::new();
        for s in all {
            assert!(seen.insert(s), "duplikat: {s:?}");
        }
        assert_eq!(seen.len(), 13);
        assert_eq!(WorkerState::Retired.as_str(), "retired");
    }

    /// Self-transition selalu idempoten; terminal terkunci.
    #[test]
    fn transisi_idempoten_dan_terminal() {
        assert_eq!(
            WorkerState::Active.can_transition_to(WorkerState::Active),
            true
        );
        assert_eq!(
            WorkerState::Revoked.can_transition_to(WorkerState::Active),
            false
        );
        assert_eq!(
            WorkerState::Active.can_transition_to(WorkerState::FloodWait),
            true
        );
        assert!(WorkerState::Banned.is_terminal());
        assert!(WorkerState::Revoked.is_silent_signal());
        assert!(WorkerState::NotAdmin.is_silent_signal());
        assert!(WorkerState::Active.is_schedulable());
    }
}
