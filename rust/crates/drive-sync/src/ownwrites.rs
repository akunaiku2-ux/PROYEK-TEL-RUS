//! Dedup **OwnWrites** (§14.4): update dari perangkat sendiri dibedakan dari
//! perangkat lain lewat **identitas operasi yang stabil** — BUKAN kemiripan
//! payload (dua perangkat boleh menulis isi sama tanpa dianggap duplikat).

use serde::{Deserialize, Serialize};

/// Identitas operasi untuk dedup OwnWrites.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WriteOp {
    /// Id perangkat penulis.
    pub device_id: String,
    /// Id operasi unik (UUID/kombinasi monotonic per perangkat).
    pub op_id: String,
    /// Jenis operasi (`create`/`rename`/`move`/`delete`/`restore`).
    pub kind: String,
    /// Timestamp operasi (ms, dinormalkan NTP).
    pub ts_ms: i64,
}

/// Klasifikasi sebuah update terhadap perangkat lokal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteOrigin {
    /// Dari perangkat ini — apply langsung + catat (idempoten per `op_id`).
    Own,
    /// Dari perangkat lain — jalur merge LWW biasa.
    Foreign,
}

/// Registry dedup: mengingat `op_id` milik sendiri yang sudah diproses.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OwnWrites {
    my_device: String,
    seen: Vec<String>,
}

impl OwnWrites {
    /// Registry untuk satu perangkat.
    #[must_use]
    pub fn new(my_device_id: &str) -> Self {
        Self {
            my_device: my_device_id.to_string(),
            seen: Vec::new(),
        }
    }

    /// Apakah operasi ini berasal dari perangkat ini?
    #[must_use]
    pub fn origin(&self, op: &WriteOp) -> WriteOrigin {
        if op.device_id == self.my_device {
            WriteOrigin::Own
        } else {
            WriteOrigin::Foreign
        }
    }

    /// Proses update: milik sendiri yang SUDAH tercatat → `true` (duplikat,
    /// lewati); selain itu catat `op_id` dan `false` (proses normal).
    ///
    /// PENTING (§14.4): keputusan hanya berbasis `(device_id, op_id)` —
    /// payload yang mirip TIDAK PERNAH dijadikan alasan penghapusan.
    pub fn should_skip(&mut self, op: &WriteOp) -> bool {
        if op.device_id != self.my_device {
            return false; // update asing selalu diproses merge — bukan urusan dedup ini
        }
        let key = op.op_id.clone();
        if self.seen.iter().any(|k| *k == key) {
            return true;
        }
        self.seen.push(key);
        false
    }

    /// Jumlah operasi sendiri tercatat (observabilitas/tes).
    #[must_use]
    pub fn seen_count(&self) -> usize {
        self.seen.len()
    }

    /// Lupakan op luar batas (panggilan engine — cegah pertumbuhan tanpa
    /// batas; aman karena id operasi monoton per perangkat).
    pub fn retain_recent(&mut self, keep_last: usize) {
        let n = self.seen.len();
        if n > keep_last {
            self.seen.drain(0..n - keep_last);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn op(device: &str, id: &str) -> WriteOp {
        WriteOp {
            device_id: device.into(),
            op_id: id.into(),
            kind: "rename".into(),
            ts_ms: 1,
        }
    }

    /// Milik sendiri sekali → proses; ulang → skip. Asing tak pernah diskip.
    #[test]
    fn dedup_hanya_identitas_bukan_payload() {
        let mut ow = OwnWrites::new("dev-a");
        assert_eq!(ow.origin(&op("dev-a", "op-1")), WriteOrigin::Own);
        assert_eq!(ow.origin(&op("dev-b", "op-9")), WriteOrigin::Foreign);
        assert!(!ow.should_skip(&op("dev-a", "op-1")), "pertama kali");
        assert!(ow.should_skip(&op("dev-a", "op-1")), "duplikat id");
        assert!(
            !ow.should_skip(&op("dev-b", "op-1")),
            "asing — beda identitas"
        );
        // Payload identik TAPI op_id beda → TETAP diproses (§14.4).
        assert!(!ow.should_skip(&op("dev-a", "op-2")));
        assert_eq!(ow.seen_count(), 2);
    }

    /// Batasi ingatan.
    #[test]
    fn retain_recent() {
        let mut ow = OwnWrites::new("me");
        for i in 0..10 {
            assert!(!ow.should_skip(&op("me", &format!("o{i}"))));
        }
        ow.retain_recent(3);
        assert_eq!(ow.seen_count(), 3);
        assert!(ow.should_skip(&op("me", "o9")), "masih diingat");
        assert!(
            !ow.should_skip(&op("me", "o0")),
            "sudah dilupakan → proses ulang aman (idempoten)"
        );
    }
}
