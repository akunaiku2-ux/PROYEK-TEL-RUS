//! Token stream (§15.5, §15.1): CSPRNG 32-hex, scope, TTL, revocation —
//! token TIDAK PERNAH muncul di log/error/string (redaksi bawaan).

use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::error::StreamError;

/// Panjang token: 32 karakter hex (16 byte CSPRNG).
pub const TOKEN_HEX_LEN: usize = 32;
/// TTL default token eksternal (§15.5: singkat).
pub const DEFAULT_TTL: Duration = Duration::from_secs(15 * 60);

/// Token terdaftar.
#[derive(Debug, Clone)]
struct TokenEntry {
    /// Scope: hanya melayani object_id ini.
    scope_object_id: String,
    /// Kedaluwarsa absolut.
    expires_at: Instant,
}

/// Registry token per server.
#[derive(Debug, Default)]
pub struct TokenRegistry {
    entries: HashMap<String, TokenEntry>,
}

impl TokenRegistry {
    /// Registry kosong.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Terbitkan token baru (CSPRNG 16 byte → 32-hex) untuk satu object.
    pub fn issue(
        &mut self,
        object_id: &str,
        ttl: Duration,
        now: Instant,
    ) -> Result<String, StreamError> {
        let mut raw = [0u8; TOKEN_HEX_LEN / 2];
        getrandom::fill(&mut raw).map_err(|e| StreamError::Io(e.to_string()))?;
        let token: String = raw.iter().map(|b| format!("{b:02x}")).collect();
        self.entries.insert(
            token.clone(),
            TokenEntry {
                scope_object_id: object_id.to_string(),
                expires_at: now + ttl,
            },
        );
        Ok(token)
    }

    /// Validasi token: ada, belum kedaluwarsa → scope object. Token salah =
    /// [`StreamError::InvalidToken`] — TANPA menyebut token di pesan.
    pub fn verify(
        &self,
        token: &str,
        object_id: &str,
        now: Instant,
    ) -> Result<(), StreamError> {
        let Some(e) = self.entries.get(token) else {
            return Err(StreamError::InvalidToken);
        };
        if now >= e.expires_at {
            return Err(StreamError::InvalidToken);
        }
        if e.scope_object_id != object_id {
            return Err(StreamError::InvalidToken);
        }
        Ok(())
    }

    /// Cabut satu token (idempoten).
    pub fn revoke(&mut self, token: &str) -> bool {
        self.entries.remove(token).is_some()
    }

    /// Bersihkan yang kedaluwarsa (panggil periodik).
    pub fn prune(&mut self, now: Instant) -> usize {
        let before = self.entries.len();
        self.entries.retain(|_, e| now < e.expires_at);
        before - self.entries.len()
    }

    /// Jumlah token aktif.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Kosong?
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Format token untuk URL path (`/<token>/<nama>`): HANYA 32-hex valid —
/// tolak apa pun agar path traversal lewat token mustahil.
#[must_use]
pub fn is_valid_token_shape(token: &str) -> bool {
    token.len() == TOKEN_HEX_LEN && token.bytes().all(|b| b.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bentuk token 32-hex; apapun di luar itu ditolak.
    #[test]
    fn bentuk_token() {
        assert!(is_valid_token_shape("0123456789abcdef0123456789abcdef"));
        assert!(!is_valid_token_shape("0123456789abcdef")); // pendek
        assert!(!is_valid_token_shape(&"z".repeat(32))); // non-hex
        assert!(!is_valid_token_shape(&"0".repeat(33)));
        assert!(!is_valid_token_shape("../../etc/passwd"));
    }

    /// Issue → verify ok; scope beda / kedaluwarsa / dicabut → InvalidToken
    /// tanpa menyebut token di pesan error.
    #[test]
    fn ttl_scope_revocation() {
        let mut r = TokenRegistry::new();
        let now = Instant::now();
        let t = r.issue("obj-1", DEFAULT_TTL, now).expect("issue");
        assert!(is_valid_token_shape(&t));
        assert!(r.verify(&t, "obj-1", now).is_ok());
        // Scope lain → tolak.
        assert_eq!(
            r.verify(&t, "obj-2", now),
            Err(StreamError::InvalidToken)
        );
        // Kedaluwarsa → tolak.
        assert_eq!(
            r.verify(&t, "obj-1", now + DEFAULT_TTL + Duration::from_secs(1)),
            Err(StreamError::InvalidToken)
        );
        // Pesan error TANPA token.
        let err = r.verify(&t, "obj-2", now).expect_err("scope");
        assert!(!err.to_string().contains(&t), "token bocor di error: {err}");
        // Revocation.
        assert!(r.revoke(&t));
        assert!(!r.revoke(&t), "idempoten");
        assert_eq!(r.verify(&t, "obj-1", now), Err(StreamError::InvalidToken));
    }

    /// Prune membersihkan kedaluwarsa.
    #[test]
    fn prune() {
        let mut r = TokenRegistry::new();
        let now = Instant::now();
        let a = r.issue("o", Duration::from_secs(1), now).expect("a");
        let _b = r.issue("o", Duration::from_secs(600), now).expect("b");
        assert_eq!(r.len(), 2);
        let removed = r.prune(now + Duration::from_secs(5));
        assert_eq!(removed, 1);
        assert_eq!(r.len(), 1);
        assert!(r.verify(&a, "o", now + Duration::from_secs(5)).is_err());
    }
}
