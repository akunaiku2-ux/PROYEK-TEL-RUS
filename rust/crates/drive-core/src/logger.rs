//! Redacted ring logger (§17.4, §19): sensor nomor HP, bot token, `api_hash`,
//! auth key, stream token, passphrase — SEBELUM masuk ring; termasuk varian
//! percent-encoded/URL/JSON. Ring berkapasitas tetap, tanpa payload protokol
//! mentah.

use std::collections::VecDeque;
use std::sync::Mutex;

/// Kapasitas baris ring (memory terbatas §17.4).
pub const RING_CAPACITY: usize = 512;

/// Placeholder sensor.
pub const REDACTED: &str = "[REDACTED]";

/// Level log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogLevel {
    /// Debug (hanya non-secret).
    Debug,
    /// Info.
    Info,
    /// Peringatan.
    Warn,
    /// Error.
    Error,
}

/// Satu baris log TELAH disensor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogEntry {
    /// Waktu epoch ms.
    pub at_ms: u64,
    /// Level.
    pub level: LogLevel,
    /// Pesan hasil sensor.
    pub message: String,
}

/// Ring logger dengan sensor agresif.
#[derive(Debug)]
pub struct RedactedRingLogger {
    ring: Mutex<VecDeque<LogEntry>>,
    capacity: usize,
    level: LogLevel,
}

impl Default for RedactedRingLogger {
    fn default() -> Self {
        Self::new(RING_CAPACITY, LogLevel::Info)
    }
}

impl RedactedRingLogger {
    /// Ring baru.
    #[must_use]
    pub fn new(capacity: usize, level: LogLevel) -> Self {
        Self {
            ring: Mutex::new(VecDeque::with_capacity(capacity.min(4096))),
            capacity: capacity.max(1),
            level,
        }
    }

    /// Catat satu baris — sensor DIJALANKAN DI SINI (bukan saat baca).
    pub fn log(&self, level: LogLevel, message: &str, now_ms: u64) {
        if level < self.level {
            return;
        }
        let safe = redact(message);
        let mut ring = match self.ring.lock() {
            Ok(g) => g,
            Err(_) => return, // lock keracunan — jangan panik di logger
        };
        if ring.len() >= self.capacity {
            ring.pop_front();
        }
        ring.push_back(LogEntry {
            at_ms: now_ms,
            level,
            message: safe,
        });
    }

    /// Ambil salinan ring (terbaru di belakang).
    #[must_use]
    pub fn entries(&self) -> Vec<LogEntry> {
        self.ring
            .lock()
            .map(|g| g.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Jumlah baris tersimpan.
    #[must_use]
    pub fn len(&self) -> usize {
        self.ring.lock().map(|g| g.len()).unwrap_or(0)
    }

    /// Kosong?
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Ganti level minimum.
    pub fn set_level(&mut self, level: LogLevel) {
        self.level = level;
    }
}

/// Sensor utama: hilangkan SELURUH kategori secret §19 dari teks.
#[must_use]
pub fn redact(input: &str) -> String {
    // Normalisasi colon ter-encode DULU agar pola bot token `digits:alnum`
    // terdeteksi pada teks URL/JSON (§17.4 varian encoding).
    let mut out = input.replace("%3A", ":").replace("%3a", ":");

    // 1. Bot token `digits:alnum{20,}` (label tak perlu — bentuk cukup unik).
    out = replace_matches(&out, |s| {
        let bytes = s.as_bytes();
        let mut i = 0;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i == 0 || i >= 20 || i >= bytes.len() || bytes[i] != b':' {
            return None;
        }
        let rest = &s[i + 1..];
        let len = rest
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-')
            .count();
        if len >= 20 { Some(i + 1 + len) } else { None }
    });

    // 2. Label bersecret dengan nilai panjang: api_hash, auth_key, passphrase,
    //    token, secret, password, session, cookie.
    for label in [
        "api_hash=",
        "apihash=",
        "auth_key=",
        "authkey=",
        "passphrase=",
        "password=",
        "token=",
        "secret=",
        "session=",
        "cookie=",
    ] {
        out = redact_after_label(&out, label);
    }

    // 3. Nomor HP: `+` opsional + digit 9..=15 (E.164 wajar).
    out = replace_matches(&out, |s| {
        let b = s.as_bytes();
        let mut i = 0;
        let mut plus = false;
        if i < b.len() && b[i] == b'+' {
            plus = true;
            i += 1;
        }
        let start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        let digits = i - start;
        if (9..=15).contains(&digits) && (plus || digits >= 10) {
            // Cegah menelan angka tunggal di tengah UUID/hex: tetap hanya
            // digit murni di sekitarnya.
            let before_ok = start == 0 || !b[start - 1].is_ascii_alphanumeric();
            let after_ok = i == b.len() || !b[i].is_ascii_alphanumeric();
            if before_ok && after_ok {
                return Some(i);
            }
        }
        None
    });

    // 4. Hex/base64 panjang (auth key, stream token 32-hex, api_hash 32-hex):
    //    run karakter [A-Za-z0-9+/=_-] sepanjang >= 32 yang mengandung
    //    minimal satu digit DAN satu huruf (menghindari kata biasa).
    out = replace_matches(&out, |s| {
        let len = s
            .bytes()
            .take_while(|b| {
                b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=' | b'_' | b'-')
            })
            .count();
        if len >= 32 {
            let has_digit = s.as_bytes()[..len].iter().any(|b| b.is_ascii_digit());
            let has_alpha = s.as_bytes()[..len].iter().any(|b| b.is_ascii_alphabetic());
            if has_digit && has_alpha {
                return Some(len);
            }
        }
        None
    });

    // 5. Varian percent-encoded (URL): decode berulang (maks 3x) lalu sensor
    //    ulang — secret ter-encode ikut terhapus dari teks ASLI dengan
    //    mengganti run percent yang menghasilkan secret.
    out = redact_percent_encoded(&out);

    out
}

/// Ganti semua kemunculan yang cocok panjangnya lewat predikat.
fn replace_matches<F>(s: &str, mut pred: F) -> String
where
    F: FnMut(&str) -> Option<usize>,
{
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < bytes.len() {
        let rest = &s[i..];
        match pred(rest) {
            Some(len) if len > 0 => {
                out.push_str(REDACTED);
                i += len;
            }
            _ => {
                // Salin satu char UTF-8 utuh.
                let ch_len = rest.chars().next().map(|c| c.len_utf8()).unwrap_or(1);
                out.push_str(&rest[..ch_len]);
                i += ch_len;
            }
        }
    }
    out
}

/// Sensor nilai setelah label (sampai pemisah umum).
fn redact_after_label(s: &str, label: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(pos) = rest.find(label) {
        let (head, tail) = rest.split_at(pos + label.len());
        out.push_str(head);
        out.push_str(REDACTED);
        // Buang nilai sampai pemisah.
        let value_len = tail
            .chars()
            .take_while(|c| !matches!(c, '&' | ' ' | ',' | '"' | '\'' | '\n' | '\r' | ';' | '}'))
            .count();
        rest = &tail[value_len..];
    }
    out.push_str(rest);
    out
}

/// Deteksi percent-encoded yang MENDECODE jadi secret → ganti run `%XX…`.
fn redact_percent_encoded(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            // Ambil run percent-encoding berurutan.
            let mut j = i;
            while j + 2 < bytes.len() + 1 && j + 3 <= bytes.len() && bytes[j] == b'%' {
                j += 3;
            }
            if j > i {
                let run = &s[i..j];
                let decoded = percent_decode(run);
                if decoded != run {
                    let safe = redact_once(&decoded);
                    if safe.contains(REDACTED) {
                        out.push_str(REDACTED);
                        i = j;
                        continue;
                    }
                }
                out.push_str(run);
                i = j;
                continue;
            }
        }
        let ch_len = s[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
        out.push_str(&s[i..i + ch_len]);
        i += ch_len;
    }
    out
}

/// Sensor sekali tanpa rekursi percent (pemanggilan dalam).
fn redact_once(s: &str) -> String {
    let mut out = s.to_string();
    for label in [
        "api_hash=",
        "auth_key=",
        "passphrase=",
        "token=",
        "password=",
    ] {
        out = redact_after_label(&out, label);
    }
    // Bentuk token/phone langsung.
    out = replace_matches(&out, |r| {
        let b = r.as_bytes();
        let mut i = 0;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i > 0 && i < b.len() && b[i] == b':' {
            let rest = &r[i + 1..];
            let len = rest
                .bytes()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == b'_' || *c == b'-')
                .count();
            if len >= 20 {
                return Some(i + 1 + len);
            }
        }
        None
    });
    out
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 3 <= b.len()
            && let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// §19: SEMUA kategori secret tersensor.
    #[test]
    fn semua_kategori_secret_disensor() {
        // Nomor HP.
        let s = redact("login +6281234567890 sekarang");
        assert!(!s.contains("6281234567890"), "{s}");
        assert!(s.contains(REDACTED));
        let s = redact("nomor 081234567890 terdaftar");
        assert!(!s.contains("081234567890"), "{s}");

        // Bot token.
        let s = redact("gagal kirim dengan 1234567890:AAE3xAMPLETOKENabcdefGHIJK12");
        assert!(!s.contains("AAE3xAMPLETOKENabcdef"), "{s}");
        assert!(s.contains(REDACTED));

        // api_hash berlabel.
        let s = redact("cfg api_hash=0123456789abcdef0123456789abcdef lain");
        assert!(!s.contains("0123456789abcdef0123456789abcdef"), "{s}");

        // auth key (hex panjang campur).
        let s = redact("auth_key=deadbeefdeadbeefdeadbeefdeadbeefdeadbeef");
        assert!(!s.contains("deadbeefdeadbeef"), "{s}");

        // stream token 32-hex polos (ada digit+huruf).
        let s = redact("token path0123456789abcdef0123456789abcdef/x");
        assert!(!s.contains("0123456789abcdef0123456789abcdef"), "{s}");

        // passphrase.
        let s = redact("unlock passphrase=rahasia-sangat-panjang ok");
        assert!(!s.contains("rahasia-sangat-panjang"), "{s}");

        // Percent-encoded (URL) dari token bot.
        let s = redact("redirect ?t=1234567890%3AAAE3xAMPLETOKENabcdefGHIJK123");
        assert!(!s.contains("AAE3xAMPLETOKENabcdef"), "{s}");
        assert!(s.contains(REDACTED), "{s}");
    }

    /// Kata biasa TIDAK ikut tersensor (false positive terkendali).
    #[test]
    fn kata_biasa_amman() {
        let s = redact("file laporan-anggaran-2026.pdf di folder kerja");
        assert!(s.contains("laporan-anggaran-2026.pdf"), "{s}");
        let s = redact("selesai dalam 12345 detik");
        assert!(s.contains("12345"), "{s}");
    }

    /// Ring kapasitas + level + sensor saat MENULIS.
    #[test]
    fn ring_kapasitas_dan_sensor() {
        let mut log = RedactedRingLogger::new(3, LogLevel::Info);
        log.log(LogLevel::Info, "baris1 +628111111111", 1);
        log.log(LogLevel::Debug, "debug-disembunyikan", 2); // di bawah Info
        log.log(LogLevel::Info, "baris3", 4);
        log.log(
            LogLevel::Info,
            "baris4 1234567890:AAE3TOKENabcdefGHIJKLMNOP123",
            5,
        );
        let entries = log.entries();
        assert_eq!(entries.len(), 3, "kapasitas 3");
        assert_eq!(entries[0].message, format!("baris1 {REDACTED}"));
        assert!(entries[2].message.contains(REDACTED), "sensor saat tulis");
        assert!(!entries.iter().any(|e| e.message.contains("debug")));
        // Set level → debug ikut.
        log.set_level(LogLevel::Debug);
        log.log(LogLevel::Debug, "kini tampil", 6);
        assert!(log.entries().iter().any(|e| e.message == "kini tampil"));
    }
}
