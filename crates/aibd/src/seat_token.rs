//! S89-talk-1 seat credential (DECISION-council-seat-talk-519d0-1118 §我裁的 3): when aibd
//! starts a seat's provider it makes one random token for that seat and puts it in the
//! provider's environment as [`ENV`]. The provider (and the `aibd mcp` tools it starts) shows
//! it as `Authorization: Bearer …` to list the seats of its cabin and send to one of them;
//! nothing else ([`crate::guard`]). The token dies when the seat's session ends, and a new
//! start gives a new one.
//!
//! Not a defence against the same account: the environment of a process is readable by that
//! account. What it bounds is what a seat can ask aibd for, and who a message is from (the
//! sender is the seat the token was made for, never a field the seat writes).
//!
//! Only the SHA-256 of a token is kept; a token is never logged or journaled.

use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard};

/// The env name the seat's provider gets its token in. Seat-owned: a request can never set
/// it ([`crate::allowlist::seat_owned`]).
pub const ENV: &str = "AIB_SEAT_TOKEN";

/// Who a seat token belongs to: the key the guard puts in the request (the token's digest,
/// so [`crate::guard::Caller`] stays `Copy` and no secret travels further).
pub type Key = [u8; 32];

#[derive(Default)]
pub struct SeatTokens {
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    by_key: HashMap<Key, String>,
    by_seat: HashMap<String, Key>,
    /// C18 (LIST-host-seat-outbound-tools r1): keys that reach their seat's host tools and
    /// nothing else: a host seat's, or one whose mode was not one aibd knows (fail closed).
    host_only: HashSet<Key>,
}

/// Whether a seat opened in `mode` gets a token that only runs its host tools: a host seat,
/// and any mode that is not one of the three others (an unknown word is refused, not let by).
pub fn host_only_mode(mode: &str) -> bool {
    !matches!(mode, "dgrs" | "safe" | "work")
}

fn key_of(token: &str) -> Key {
    Sha256::digest(token.as_bytes()).into()
}

impl SeatTokens {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A new token for `seat_id`; the seat's earlier token (if any) stops working. Not
    /// narrowed by mode: aibd's own start uses [`Self::issue_mode`] (a source test in
    /// `seats.rs` keeps it so); this one is for tests that make a seat by hand.
    pub fn issue(&self, seat_id: &str) -> std::io::Result<String> {
        self.issue_inner(seat_id, false)
    }

    /// A new token for `seat_id` opened in `mode`: a host seat's (or an unknown mode's) only
    /// reaches the host tools ([`Self::host_only`], C18).
    pub fn issue_mode(&self, seat_id: &str, mode: &str) -> std::io::Result<String> {
        self.issue_inner(seat_id, host_only_mode(mode))
    }

    fn issue_inner(&self, seat_id: &str, host_only: bool) -> std::io::Result<String> {
        let t = crate::token::Token::generate()?;
        let token = t.expose().to_owned();
        let key = key_of(&token);
        let mut g = self.lock();
        if let Some(old) = g.by_seat.insert(seat_id.to_owned(), key) {
            g.by_key.remove(&old);
            g.host_only.remove(&old);
        }
        g.by_key.insert(key, seat_id.to_owned());
        if host_only {
            g.host_only.insert(key);
        }
        Ok(token)
    }

    /// Whether a live key only reaches its seat's host tools (C18).
    pub fn host_only(&self, key: &Key) -> bool {
        self.lock().host_only.contains(key)
    }

    /// The key of `presented` when it is a live seat token.
    pub fn key(&self, presented: &str) -> Option<Key> {
        let key = key_of(presented);
        self.lock().by_key.contains_key(&key).then_some(key)
    }

    /// The seat a live key belongs to (`None` once the seat stopped).
    pub fn seat(&self, key: &Key) -> Option<String> {
        self.lock().by_key.get(key).cloned()
    }

    /// Whether `seat_id` has a live token now (its session runs).
    pub fn live(&self, seat_id: &str) -> bool {
        self.lock().by_seat.contains_key(seat_id)
    }

    /// The seat's session ended: its token stops working.
    pub fn revoke(&self, seat_id: &str) {
        let mut g = self.lock();
        if let Some(k) = g.by_seat.remove(seat_id) {
            g.by_key.remove(&k);
            g.host_only.remove(&k);
        }
    }
}

static TOKENS: std::sync::LazyLock<SeatTokens> = std::sync::LazyLock::new(SeatTokens::default);

/// This aibd's seat tokens (one process, one table; gone on restart like the seats' sessions).
pub fn tokens() -> &'static SeatTokens {
    &TOKENS
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A token names its seat; a new start replaces it; a stop ends it.
    #[test]
    fn a_seat_token_names_its_seat_until_replaced_or_revoked() {
        let t = SeatTokens::default();
        let a = t.issue("seat_a").unwrap();
        let k = t.key(&a).expect("issued");
        assert_eq!(t.seat(&k).as_deref(), Some("seat_a"));
        assert!(t.key("not-a-token").is_none());
        let a2 = t.issue("seat_a").unwrap();
        assert!(t.key(&a).is_none(), "reason: old_token_kept");
        let k2 = t.key(&a2).unwrap();
        t.revoke("seat_a");
        assert!(t.key(&a2).is_none(), "reason: revoked_token_kept");
        assert!(t.seat(&k2).is_none());
    }

    /// C18: a host seat's token (and one whose mode aibd does not know) is host-only; the
    /// three other modes' are not; a new token for the seat drops the old key's mark, and so
    /// does revoking it.
    #[test]
    fn a_host_seats_token_is_host_only_and_no_other() {
        for m in ["host", "", "no-such-mode"] {
            assert!(host_only_mode(m), "reason: not_host_only {m:?}");
        }
        for m in ["dgrs", "safe", "work"] {
            assert!(!host_only_mode(m), "reason: host_only {m}");
        }
        let t = SeatTokens::default();
        let h = t.issue_mode("seat_h", "host").unwrap();
        let kh = t.key(&h).unwrap();
        assert!(t.host_only(&kh), "reason: host_token_not_marked");
        let d = t.issue_mode("seat_d", "dgrs").unwrap();
        assert!(
            !t.host_only(&t.key(&d).unwrap()),
            "reason: dgrs_token_marked"
        );
        let h2 = t.issue("seat_h").unwrap();
        assert!(!t.host_only(&kh), "reason: old_key_still_marked");
        assert!(!t.host_only(&t.key(&h2).unwrap()));
        let h3 = t.issue_mode("seat_h", "host").unwrap();
        let k3 = t.key(&h3).unwrap();
        t.revoke("seat_h");
        assert!(!t.host_only(&k3), "reason: revoked_key_still_marked");
    }

    /// C18: aibd's own start gives a seat its token by its mode; the unnarrowed `issue` is for
    /// tests that make a seat by hand, never called from aibd's own code.
    #[test]
    fn aibds_own_start_issues_by_mode() {
        let seats = include_str!("seats.rs");
        assert!(
            seats.contains("tokens().issue_mode(seat_id, mode)"),
            "reason: start_not_by_mode"
        );
        for (name, src) in [
            ("seats.rs", seats),
            ("seat_input.rs", include_str!("seat_input.rs")),
            ("guard.rs", include_str!("guard.rs")),
            ("revive.rs", include_str!("revive.rs")),
            ("sessions.rs", include_str!("sessions.rs")),
        ] {
            let code = src.split("#[cfg(test)]").next().unwrap_or(src);
            assert!(
                !code.contains("tokens().issue("),
                "reason: unnarrowed_issue_in {name}"
            );
        }
    }
}
