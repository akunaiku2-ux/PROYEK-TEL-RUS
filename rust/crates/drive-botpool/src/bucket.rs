//! Token bucket per worker + preset rate-limit (§12): Gentle/Balanced/Fast.

/// Preset rate-limit (Master Prompt §12: `rate-interval`/`rate-burst`/paralel).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RatePreset {
    /// `200 ms / burst 4 / paralel 2` — paling konservatif.
    Gentle,
    /// `80 ms / burst 8 / paralel 4` — default seimbang.
    Balanced,
    /// `40 ms / burst 12 / paralel 8` — agresif (premium/network bagus).
    Fast,
}

impl RatePreset {
    /// Interval pengisian ulang token (ms).
    #[must_use]
    pub const fn rate_interval_ms(self) -> u64 {
        match self {
            Self::Gentle => 200,
            Self::Balanced => 80,
            Self::Fast => 40,
        }
    }

    /// Kapasitas bucket (token).
    #[must_use]
    pub const fn burst(self) -> u32 {
        match self {
            Self::Gentle => 4,
            Self::Balanced => 8,
            Self::Fast => 12,
        }
    }

    /// Batas operasi paralel in-flight.
    #[must_use]
    pub const fn max_parallel(self) -> u32 {
        match self {
            Self::Gentle => 2,
            Self::Balanced => 4,
            Self::Fast => 8,
        }
    }
}

/// Token bucket refill kontinu (tanpa dependensi rand — waktu masuk sebagai
/// argumen, deterministik untuk tes).
#[derive(Debug, Clone, PartialEq)]
pub struct TokenBucket {
    /// Interval isi ulang per token (ms) — dapat dibackoff sementara.
    pub rate_interval_ms: u64,
    /// Kapasitas maksimum.
    pub burst: u32,
    /// Token tersedia (f64 untuk refill halus).
    tokens: f64,
    /// Terakhir kali bucket disentuh (ms).
    last_refill_ms: u64,
}

impl TokenBucket {
    /// Bucket penuh pada `now_ms` dengan preset.
    #[must_use]
    pub fn from_preset(preset: RatePreset, now_ms: u64) -> Self {
        Self {
            rate_interval_ms: preset.rate_interval_ms(),
            burst: preset.burst(),
            tokens: f64::from(preset.burst()),
            last_refill_ms: now_ms,
        }
    }

    /// Ubah interval/burst secara langsung (kontrak `update_bot_rate_limit`);
    /// token dicap ke burst baru agar invarian bucket tidak dilanggar.
    pub fn set_limits(&mut self, interval_ms: u64, burst: u32) {
        self.rate_interval_ms = interval_ms.max(1);
        self.burst = burst.max(1);
        let cap = f64::from(self.burst);
        if self.tokens > cap {
            self.tokens = cap;
        }
    }

    /// Refill sejak sentuhan terakhir (dipanggil internal).
    fn refill(&mut self, now_ms: u64) {
        if now_ms <= self.last_refill_ms {
            self.last_refill_ms = self.last_refill_ms.max(now_ms);
            return;
        }
        let elapsed = now_ms - self.last_refill_ms;
        let gained = elapsed as f64 / self.rate_interval_ms.max(1) as f64;
        self.tokens = (self.tokens + gained).min(f64::from(self.burst));
        self.last_refill_ms = now_ms;
    }

    /// Ambil satu token bila tersedia.
    pub fn try_acquire(&mut self, now_ms: u64) -> bool {
        self.refill(now_ms);
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }

    /// Token tersedia sekarang (untuk skor scheduler).
    #[must_use]
    pub fn tokens(&mut self, now_ms: u64) -> f64 {
        self.refill(now_ms);
        self.tokens
    }

    /// Backoff lembut §12: gandakan interval (cap 10 dtk) saat FLOOD_WAIT —
    /// dipulihkan bertahap oleh [`Self::heal_interval`] pada sukses.
    pub fn backoff(&mut self) {
        self.rate_interval_ms = self.rate_interval_ms.saturating_mul(2).min(10_000);
    }

    /// Pulihkan interval menuju nilai preset (satu langkah ×0.75, bulat).
    pub fn heal_interval(&mut self, preset: RatePreset) {
        let target = preset.rate_interval_ms();
        if self.rate_interval_ms > target {
            let step = (self.rate_interval_ms as f64 * 0.75) as u64;
            self.rate_interval_ms = step.max(target);
        }
    }
}

/// Jitter deterministik 1..=4 detik (§12 `cooldown = X + jitter(1..=4)`) —
/// PRNG xorshift dalam krate, ter-seed dari (id, hitungan flood) → tanpa `rand`.
#[must_use]
pub fn jitter_ms(seed: u64, flood_seq: u64) -> u64 {
    let mut x = seed ^ flood_seq.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03;
    if x == 0 {
        x = 0xA24B_AED4_96E5_C8D9;
    }
    // xorshift64*
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    let v = x.wrapping_mul(0x2545_F491_4F6C_DD1D);
    1_000 + (v % 4) * 1_000 // 1..=4 detik dalam ms
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Preset terkunci nilai §12.
    #[test]
    fn preset_terkunci() {
        assert_eq!(
            (
                RatePreset::Gentle.rate_interval_ms(),
                RatePreset::Gentle.burst(),
                RatePreset::Gentle.max_parallel()
            ),
            (200, 4, 2)
        );
        assert_eq!(
            (
                RatePreset::Balanced.rate_interval_ms(),
                RatePreset::Balanced.burst(),
                RatePreset::Balanced.max_parallel()
            ),
            (80, 8, 4)
        );
        assert_eq!(
            (
                RatePreset::Fast.rate_interval_ms(),
                RatePreset::Fast.burst(),
                RatePreset::Fast.max_parallel()
            ),
            (40, 12, 8)
        );
    }

    /// Refill + konsumsi token bekerja sesuai waktu.
    #[test]
    fn bucket_refill() {
        let mut b = TokenBucket::from_preset(RatePreset::Gentle, 0);
        for _ in 0..4 {
            assert!(b.try_acquire(0));
        }
        assert!(!b.try_acquire(0), "burst habis");
        // +200ms → 1 token.
        assert!(b.try_acquire(200));
        assert!(!b.try_acquire(200));
        // +400ms → 2 token (cap burst 4 tidak terlampaui).
        assert!(b.try_acquire(600));
        assert!(b.try_acquire(600));
        assert!(!b.try_acquire(600));
    }

    /// Backoff gandakan interval + heal bertahap.
    #[test]
    fn backoff_dan_heal() {
        let mut b = TokenBucket::from_preset(RatePreset::Fast, 0);
        b.backoff();
        assert_eq!(b.rate_interval_ms, 80);
        b.backoff();
        assert_eq!(b.rate_interval_ms, 160);
        for _ in 0..20 {
            b.backoff();
        }
        assert_eq!(b.rate_interval_ms, 10_000, "cap 10 dtk");
        b.heal_interval(RatePreset::Fast);
        assert!(b.rate_interval_ms < 10_000);
        assert!(b.rate_interval_ms >= 40);
    }

    /// Jitter deterministik dalam rentang 1..=4 detik.
    #[test]
    fn jitter_rentang() {
        for seed in 0..50 {
            for seq in 0..10 {
                let j = jitter_ms(seed, seq);
                assert!((1_000..=4_000).contains(&j), "jitter {j} di luar 1..=4 dtk");
            }
        }
        assert_eq!(jitter_ms(42, 7), jitter_ms(42, 7), "deterministik");
    }

    /// `set_limits`: interval/burst baru berlaku; token dicap ke burst baru.
    #[test]
    fn set_limits_mencap_token() {
        let mut b = TokenBucket::from_preset(RatePreset::Balanced, 100);
        assert_eq!(b.rate_interval_ms, 80);
        assert_eq!(b.burst, 8);
        b.set_limits(120, 5);
        assert_eq!(b.rate_interval_ms, 120);
        assert_eq!(b.burst, 5);
        assert!((b.tokens(100) - 5.0).abs() < f64::EPSILON, "token dicap 5");
        b.set_limits(0, 0);
        assert_eq!(b.rate_interval_ms, 1);
        assert_eq!(b.burst, 1);
    }
}
