//! 自訂畫面「看改好的」: a read-only pass for a new tab (DECISION-custom-screen-5b560-1211
//! 12:3x; 39ac5 12:4x). The new tab shows the real page and the real data with the draft style,
//! and can neither type, approve nor change anything.
//!
//! 1. The built-in page in this pairing sends the act `web_preview` and gets a one-time code
//!    (good for [`CODE_LIFE`]).
//! 2. In the same click it opens an empty tab, clears that tab's sessionStorage (a tab opened
//!    from the page starts with a copy of the page's, credential included), sets its `opener`
//!    to null, and only then sends it to `/?look=draft#look=<code>` (spec r5; a tab opened with
//!    `noopener` cannot be reached to clear it). The fragment never reaches aibd.
//! 3. The new tab posts the code to [`WEB_PREVIEW_REDEEM`] (a form, our own origin, no credential)
//!    and gets a token for [`TOKEN_LIFE`]; the code is gone after one try, right or not.
//! 4. The guard takes that token for `GET` / `HEAD` outside `/api/v1/pair/` and for `POST /act`;
//!    the act handler then takes `web_state` only. The token ends with the pairing that opened
//!    it (revoked, expired) and with its own time, whichever comes first.
//!
//! Only digests are kept, in memory: a restart ends every code and token.
//!
//! [`WEB_PREVIEW_REDEEM`]: crate::guard::WEB_PREVIEW_REDEEM

use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use subtle::ConstantTimeEq;

type Hash = [u8; 32];

/// The act the built-in page sends for a code.
pub const ACT: &str = "web_preview";
/// How long a code may wait to be redeemed.
pub const CODE_LIFE: Duration = Duration::from_secs(60);
/// How long a preview token reads.
pub const TOKEN_LIFE: Duration = Duration::from_secs(30 * 60);
/// At most this many live codes, and as many live tokens (the oldest goes first).
pub const MAX_LIVE: usize = 8;
/// Every code and token starts with this: the guard refuses a URL that carries one.
pub const PREFIX: &str = "aibpv_";

#[derive(Debug, Clone)]
struct Entry {
    digest: Hash,
    /// The pairing credential's digest that asked for it.
    parent: Hash,
    ends: Instant,
}

/// The live codes and tokens.
#[derive(Debug, Default)]
pub struct Book {
    codes: Vec<Entry>,
    tokens: Vec<Entry>,
}

fn sha(s: &[u8]) -> Hash {
    use sha2::Digest;
    sha2::Sha256::digest(s).into()
}

fn fresh() -> Option<(String, Hash)> {
    use base64::Engine;
    let mut raw = [0u8; 32];
    getrandom::fill(&mut raw).ok()?;
    let s = format!(
        "{PREFIX}{}",
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(raw)
    );
    let d = sha(s.as_bytes());
    Some((s, d))
}

fn unix_after(life: Duration) -> u64 {
    SystemTime::now()
        .checked_add(life)
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs())
}

/// The entry whose digest is `d`, compared in constant time over every entry.
fn find(list: &[Entry], d: &Hash) -> Option<usize> {
    let mut found = None;
    for (i, e) in list.iter().enumerate() {
        if bool::from(e.digest.ct_eq(d)) {
            found = Some(i);
        }
    }
    found
}

fn push(list: &mut Vec<Entry>, e: Entry) {
    list.push(e);
    while list.len() > MAX_LIVE {
        list.remove(0);
    }
}

impl Book {
    fn purge(&mut self, now: Instant) {
        self.codes.retain(|e| e.ends > now);
        self.tokens.retain(|e| e.ends > now);
    }

    /// A new code for the pairing whose credential digest is `parent`: `(code, expires_at)`.
    pub fn new_code(&mut self, parent: Hash, now: Instant) -> Option<(String, u64)> {
        self.purge(now);
        let (code, digest) = fresh()?;
        let ends_unix = unix_after(CODE_LIFE);
        push(
            &mut self.codes,
            Entry {
                digest,
                parent,
                ends: now.checked_add(CODE_LIFE)?,
            },
        );
        Some((code, ends_unix))
    }

    /// The code's token `(token, expires_at)`; the code is gone after this call either way.
    pub fn redeem(&mut self, code: &str, now: Instant) -> Option<(String, u64)> {
        let i = find(&self.codes, &sha(code.as_bytes()));
        // one try: the code goes before its time is looked at
        let e = self.codes.remove(i?);
        self.purge(now);
        if e.ends <= now {
            return None;
        }
        let (token, digest) = fresh()?;
        let ends_unix = unix_after(TOKEN_LIFE);
        push(
            &mut self.tokens,
            Entry {
                digest,
                parent: e.parent,
                ends: now.checked_add(TOKEN_LIFE)?,
            },
        );
        Some((token, ends_unix))
    }

    /// `(token digest, parent digest)` of a live token.
    pub fn token(&mut self, presented: &str, now: Instant) -> Option<(Hash, Hash)> {
        if !presented.starts_with(PREFIX) {
            return None;
        }
        self.purge(now);
        let i = find(&self.tokens, &sha(presented.as_bytes()))?;
        let e = &self.tokens[i];
        Some((e.digest, e.parent))
    }
}

static BOOK: Mutex<Book> = Mutex::new(Book {
    codes: Vec::new(),
    tokens: Vec::new(),
});

fn book() -> std::sync::MutexGuard<'static, Book> {
    BOOK.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A new code for `parent` (the act `web_preview`).
pub fn new_code(parent: Hash) -> Option<(String, u64)> {
    book().new_code(parent, Instant::now())
}

/// The guard's lookup.
pub fn token(presented: &str) -> Option<(Hash, Hash)> {
    book().token(presented, Instant::now())
}

/// The parent pairing's credential digest of the live token whose digest is `d` (an event
/// stream a preview opened ends with its pairing).
pub fn parent_of(d: &Hash) -> Option<Hash> {
    let mut b = book();
    b.purge(Instant::now());
    let i = find(&b.tokens, d)?;
    Some(b.tokens[i].parent)
}

/// Does this piece of a URL carry a code or a token?
pub fn in_url(part: &str) -> bool {
    part.contains(PREFIX)
}

/// `POST /api/v1/web/preview/redeem`: a form `code=<code>` from our own origin (the guard
/// checks the origin); `{token, expires_at}`, or one refusal for every failure.
pub async fn redeem(
    headers: axum::http::HeaderMap,
    body: axum::body::Body,
) -> axum::response::Response {
    use axum::http::{header, StatusCode};
    use axum::response::IntoResponse;
    let failed = || {
        crate::guard::error_response(
            aib_core::ErrorCode::Unauthorized,
            "preview code not taken",
            &crate::guard::request_id(),
        )
    };
    let form = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split(';').next())
        .is_some_and(|m| {
            m.trim()
                .eq_ignore_ascii_case("application/x-www-form-urlencoded")
        });
    if !form {
        return failed();
    }
    let Ok(bytes) = axum::body::to_bytes(body, 256).await else {
        return failed();
    };
    let Some(code) = std::str::from_utf8(&bytes)
        .ok()
        .and_then(|s| s.trim().strip_prefix("code="))
        .filter(|c| {
            c.len() < 128
                && c.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
    else {
        return failed();
    };
    match book().redeem(code, Instant::now()) {
        Some((token, expires_at)) => (
            StatusCode::OK,
            [(header::CACHE_CONTROL, "no-store")],
            axum::Json(serde_json::json!({ "token": token, "expires_at": expires_at })),
        )
            .into_response(),
        None => failed(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: Hash = [7u8; 32];

    #[test]
    fn a_code_gives_one_token_once() {
        let mut b = Book::default();
        let t0 = Instant::now();
        let (code, _) = b.new_code(P, t0).unwrap();
        assert!(code.starts_with(PREFIX));
        let (tok, _) = b.redeem(&code, t0).expect("reason: code_not_taken");
        assert!(b.redeem(&code, t0).is_none(), "reason: code_taken_twice");
        let (_, parent) = b.token(&tok, t0).expect("reason: token_not_live");
        assert_eq!(parent, P, "reason: parent_lost");
    }

    #[test]
    fn a_late_code_and_a_late_token_are_refused() {
        let mut b = Book::default();
        let t0 = Instant::now();
        let (code, _) = b.new_code(P, t0).unwrap();
        assert!(
            b.redeem(&code, t0 + CODE_LIFE).is_none(),
            "reason: late_code_taken"
        );
        let (code, _) = b.new_code(P, t0).unwrap();
        let (tok, _) = b
            .redeem(&code, t0 + CODE_LIFE - Duration::from_secs(1))
            .unwrap();
        // (a look purges what ended: the earlier time first)
        assert!(
            b.token(&tok, t0 + TOKEN_LIFE).is_some(),
            "reason: token_ends_early"
        );
        assert!(
            b.token(&tok, t0 + CODE_LIFE + TOKEN_LIFE).is_none(),
            "reason: late_token_reads"
        );
    }

    #[test]
    fn a_wrong_code_takes_nothing_and_keeps_none() {
        let mut b = Book::default();
        let t0 = Instant::now();
        let (code, _) = b.new_code(P, t0).unwrap();
        assert!(b.redeem("aibpv_wrong", t0).is_none());
        assert!(
            b.redeem(&code, t0).is_some(),
            "reason: wrong_try_ate_the_code"
        );
        // a code is no token
        let (code2, _) = b.new_code(P, t0).unwrap();
        assert!(b.token(&code2, t0).is_none(), "reason: code_reads");
    }

    #[test]
    fn only_eight_live_at_once() {
        let mut b = Book::default();
        let t0 = Instant::now();
        let first = b.new_code(P, t0).unwrap().0;
        for _ in 0..MAX_LIVE {
            b.new_code(P, t0).unwrap();
        }
        assert!(
            b.redeem(&first, t0).is_none(),
            "reason: ninth_kept_the_first"
        );
    }
}
