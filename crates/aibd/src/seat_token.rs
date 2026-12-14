//! S89-talk-1 seat credential (DECISION-council-seat-talk-519d0-1118 §我裁的 3): when aibd
//! starts a seat's provider it makes one random token for that seat, writes it to a file only
//! this account can read ([`SeatTokens::hand_over`]) and names that file in the provider's
//! environment as [`ENV`]. The provider (and the `aibd mcp` tools it starts) shows the token
//! as `Authorization: Bearer …` to list the seats of its cabin and send to one of them;
//! nothing else ([`crate::guard`]). The token dies when the seat's session ends, its file with
//! it, and a new start gives a new one.
//!
//! In no environment and no argument: a command in a codex work seat's sandbox reads those of
//! any program of the account (MEASURE-seat-pass-001c4-1214), while the file is in aibd's `run`
//! folder, which no work seat reads ([`crate::seats::WORK_DENY_NAMES`]; codex's profile names
//! what may be read). Not a defence against a program outside every sandbox: the account reads
//! its own files. What a token bounds is what a seat can ask aibd for, and who a message is
//! from (the sender is the seat the token was made for, never a field the seat writes).
//!
//! aibd itself keeps only the SHA-256 of a token; a token is never logged or journaled.

use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

/// The env name that tells the seat's provider which file its token is in. Seat-owned: a
/// request can never set it ([`crate::allowlist::seat_owned`]).
pub use aib_plan::via_aibd::{seat_pass, SEAT_PASS_ENV as ENV};

/// The name the token itself was in before 12-14: never given, and still no request's to set.
pub const OLD_ENV: &str = "AIB_SEAT_TOKEN";

/// The folder of the token files, under `run` of aibd's data folder `data`.
pub fn folder(data: &Path) -> PathBuf {
    data.join("run").join("seat-pass")
}

/// aibd starts: no seat runs, so the files the last run left behind go.
pub fn clear_stale(data: &Path) -> std::io::Result<()> {
    match std::fs::remove_dir_all(folder(data)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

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
    /// The file each seat's token was handed over in.
    files: HashMap<String, PathBuf>,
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

    /// Writes `token` (one [`Self::issue_mode`] just gave) to the seat's own file under `data`
    /// and answers its path, for [`ENV`]. The file goes when the token does. An id that is not
    /// a plain name, and a token that is no longer the seat's, are refused.
    pub fn hand_over(&self, data: &Path, seat_id: &str, token: &str) -> std::io::Result<PathBuf> {
        let plain = !seat_id.is_empty()
            && seat_id.len() <= 80
            && seat_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
        // under the lock: a stop right now takes the file away after it is written, not before
        let mut g = self.lock();
        if !plain || g.by_seat.get(seat_id) != Some(&key_of(token)) {
            return Err(std::io::ErrorKind::InvalidInput.into());
        }
        let dir = folder(data);
        crate::platform::create_private_dir(&dir)?;
        let file = dir.join(seat_id);
        write_new(&file, token.as_bytes())?;
        g.files.insert(seat_id.to_owned(), file.clone());
        Ok(file)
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
        if let Some(f) = g.files.remove(seat_id) {
            if let Err(e) = std::fs::remove_file(f) {
                tracing::warn!(seat = seat_id, error = %e, "a stopped seat's token file is still there (the token is dead)");
            }
        }
    }
}

/// A pass file, always a new one: what is at `file` goes first (a link goes as a link, never
/// what it points to), then a file only this account reads is made there (`create_new`, so
/// nothing that came in between is written through) and the token goes in.
fn write_new(file: &Path, token: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    match std::fs::remove_file(file) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    crate::platform::new_private_file(file)?;
    let mut o = std::fs::OpenOptions::new();
    o.write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.custom_flags(nix::fcntl::OFlag::O_NOFOLLOW.bits());
    }
    let mut f = o.open(file)?;
    if f.metadata()?.len() != 0 {
        return Err(std::io::ErrorKind::AlreadyExists.into());
    }
    f.write_all(token)?;
    f.sync_all()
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

    /// The token goes to a file of this account alone, read back by [`seat_pass`]'s own reader,
    /// and is gone with the token; a new start's file holds the new one only.
    #[test]
    fn a_token_is_handed_over_in_a_file_that_goes_with_it() {
        let d = tempfile::tempdir().unwrap();
        let read = aib_plan::via_aibd::seat_pass_in;
        let t = SeatTokens::default();
        let a = t.issue("seat_a").unwrap();
        let f = t.hand_over(d.path(), "seat_a", &a).unwrap();
        assert!(
            f.starts_with(d.path().join("run")),
            "reason: pass_not_in_run"
        );
        assert_eq!(read(&f).as_deref(), Some(a.as_str()), "reason: pass_unread");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&f), 0o600, "reason: pass_open_to_others");
            assert_eq!(
                mode(&folder(d.path())),
                0o700,
                "reason: pass_open_to_others"
            );
        }
        let b = t.issue("seat_a").unwrap();
        assert!(
            t.hand_over(d.path(), "seat_a", &a).is_err(),
            "reason: dead_pass_handed_over"
        );
        assert_eq!(t.hand_over(d.path(), "seat_a", &b).unwrap(), f);
        assert_eq!(read(&f).as_deref(), Some(b.as_str()));
        for bad in ["", "..", "a/b", "a\\b", "a.b"] {
            let x = t.issue(bad).unwrap();
            assert!(
                t.hand_over(d.path(), bad, &x).is_err(),
                "reason: pass_name {bad}"
            );
        }
        t.revoke("seat_a");
        assert!(!f.exists(), "reason: pass_left_behind");
        assert!(read(&f).is_none());
        std::fs::write(&f, "two words").unwrap();
        assert!(read(&f).is_none(), "reason: not_a_token_read");
        clear_stale(d.path()).unwrap();
        assert!(!folder(d.path()).exists(), "reason: stale_pass_kept");
        clear_stale(d.path()).unwrap();
    }

    /// afb95 12-15 第 2 點: a pass file is always a new one of this account alone; a link left
    /// where it goes is taken away, never written through, and what it pointed to is untouched.
    #[cfg(unix)]
    #[test]
    fn a_pass_file_is_made_new_and_never_written_through_a_link() {
        let d = tempfile::tempdir().unwrap();
        let t = SeatTokens::default();
        let a = t.issue("seat_a").unwrap();
        let f = t.hand_over(d.path(), "seat_a", &a).unwrap();
        let outside = d.path().join("outside");
        std::fs::write(&outside, "kept").unwrap();
        std::fs::remove_file(&f).unwrap();
        std::os::unix::fs::symlink(&outside, &f).unwrap();
        let b = t.issue("seat_a").unwrap();
        assert_eq!(t.hand_over(d.path(), "seat_a", &b).unwrap(), f);
        assert_eq!(
            std::fs::read_to_string(&outside).unwrap(),
            "kept",
            "reason: pass_written_through_a_link"
        );
        let m = std::fs::symlink_metadata(&f).unwrap();
        assert!(m.file_type().is_file(), "reason: pass_is_a_link");
        assert_eq!(
            aib_plan::via_aibd::seat_pass_in(&f).as_deref(),
            Some(b.as_str()),
            "reason: pass_unread"
        );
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
