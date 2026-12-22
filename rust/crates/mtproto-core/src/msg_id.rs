//! Aturan `msg_id` MTProto: paritas (klien genap, server ganjil), pembangkitan
//! monotonik kelipatan 4, jendela anti-replay, dan jendela waktu
//! (+30 detik masa depan / −300 detik lampau) — dokumen resmi §"Important Checks".

use std::collections::BTreeSet;

use crate::CoreError;

/// Jumlah `msg_id` terakhir yang diingat untuk anti-replay.
pub const REPLAY_WINDOW: usize = 64;
/// `msg_id` boleh maksimal selisih ini ke depan dari waktu sekarang (detik).
pub const MAX_FUTURE_SECS: i64 = 30;
/// `msg_id` boleh maksimal selisih ini ke belakang dari waktu sekarang (detik).
pub const MAX_PAST_SECS: i64 = 300;

/// Verifikasi paritas: `msg_id` klien→server harus genap, server→klien ganjil.
pub fn check_parity(msg_id: u64, from_client: bool) -> Result<(), CoreError> {
    let is_even = msg_id.is_multiple_of(2);
    if from_client != is_even {
        return Err(CoreError::InvalidMsgId("parity"));
    }
    Ok(())
}

/// Waktu detik Unix yang disandi `msg_id` (bit 32..64).
pub fn msg_id_time(msg_id: u64) -> i64 {
    (msg_id >> 32) as i64
}

/// Bangun `msg_id` klien berikutnya: `(waktu << 32)` — kelipatan 4, genap,
/// dan monotonik naik terhadap `last`.
pub fn next_client_msg_id(last: u64, now_unix: i64) -> u64 {
    let seconds = now_unix.max(0) as u64;
    let base = seconds << 32;
    if base > last { base } else { last + 4 }
}

/// Tolak `msg_id` di luar jendela waktu: terlalu jauh ke masa depan (>30 detik)
/// atau lampau (>300 detik) dihitung dari bit 32..64.
pub fn check_time_window(msg_id: u64, now_unix: i64) -> Result<(), CoreError> {
    let time = msg_id_time(msg_id);
    if time > now_unix + MAX_FUTURE_SECS || time < now_unix - MAX_PAST_SECS {
        return Err(CoreError::MsgIdTimeWindow);
    }
    Ok(())
}

/// Jendela anti-replay: simpan `msg_id` terakhir, tolak duplikat dan yang
/// berada di bawah seluruh isi jendela (aturan dokumen §"Important Checks").
#[derive(Debug, Clone, Default)]
pub struct MsgIdWindow {
    seen: BTreeSet<u64>,
}

impl MsgIdWindow {
    /// Jendela kosong.
    pub fn new() -> Self {
        Self::default()
    }

    /// Terima `msg_id` baru; tolak bila pernah terlihat (replay) atau lebih
    /// rendah dari seluruh yang tersimpan. Menjaga isi maksimal
    /// [`REPLAY_WINDOW`] dengan melupakan yang terendah.
    pub fn insert(&mut self, msg_id: u64) -> Result<(), CoreError> {
        if self.seen.contains(&msg_id) {
            return Err(CoreError::MsgIdReplayed);
        }
        if self
            .seen
            .iter()
            .next()
            .is_some_and(|&lowest| msg_id < lowest)
        {
            return Err(CoreError::MsgIdReplayed);
        }
        self.seen.insert(msg_id);
        while self.seen.len() > REPLAY_WINDOW {
            let lowest = self.seen.iter().next().copied();
            match lowest {
                Some(value) => {
                    self.seen.remove(&value);
                }
                None => break,
            }
        }
        Ok(())
    }

    /// Jumlah `msg_id` yang sedang diingat.
    pub fn len(&self) -> usize {
        self.seen.len()
    }

    /// Benarkah jendela kosong.
    pub fn is_empty(&self) -> bool {
        self.seen.is_empty()
    }
}
