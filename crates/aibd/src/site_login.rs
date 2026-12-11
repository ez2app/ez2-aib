// SPDX-License-Identifier: Apache-2.0
//! The site card's login without a password (SPEC-site-login-card r7): the pieces that do not
//! talk to the host.
//!
//! - [`token_from`]: the one-time token, 43 of the 62 letters and digits, each from one random
//!   byte below 248 (= 62 × 4) so every letter is as likely; the host's `loginlink::token_from`
//!   and the site's plugin take the same shape (`^[A-Za-z0-9]{43}$`).
//! - [`token_sha256`]: what the host is given, the SHA-256 of the token's text in lowercase hex
//!   (the plugin's `hash('sha256', $t)`), never of the random bytes.
//! - [`login_ok`]: a WordPress `user_login` as a plan line may carry it.
//! - [`window_text`]: the owner's window, the fixed words first and the site's display name
//!   last, the only part cut.
//! - [`Recent`]: the last ten logins of each site, kept on this computer as a hint only (a seat
//!   of the same account can change the file; the owner reads the login in the window). Never a
//!   link, a token, a hash or an address.
//!
//! Nothing here is logged: the request log names the act only.

use serde::{Deserialize, Serialize};
use sha2::Digest as _;

pub const ADMINS: &str = "site_login_admins";
pub const OPEN: &str = "site_login_open";
pub const RECENT: &str = "site_login_recent";

/// Every act of this module, for `seat_input::PAGE_ACTS`.
pub const ACTS: [&str; 3] = [ADMINS, OPEN, RECENT];

/// The owner's window for one login.
pub const OP: &str = "site.login_open";

/// The token's letters, as the host's and the plugin's.
const ALPHABET: &[u8; 62] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
/// The token's length: about 256 bits.
pub const TOKEN_LEN: usize = 43;
/// A byte is taken only below this (62 × 4), so `% 62` favours no letter.
const BYTE_BELOW: u8 = 248;
/// How many times the system is asked for more bytes before giving up.
const FILLS_MAX: usize = 8;

/// The longest `user_login` WordPress keeps.
pub const LOGIN_MAX: usize = 60;
/// The site's display name in the window, cut here (characters).
pub const NAME_MAX: usize = 16;

/// Rows kept per site.
pub const RECENT_MAX: usize = 10;
/// The only `why` of a row that did not log in.
pub const WHYS: [&str; 4] = [
    "finger_cancelled",
    "host_unreachable",
    "not_admin",
    "link_failed",
];
/// The only `from` today: the owner's host page (`seat:<id>` is kept for later).
pub const FROM_PAGE: &str = "host_page";

/// The file the rows are kept in, under aibd's data folder, owner only.
pub const RECENT_FILE: &str = "site-login-recent.json";

/// A token from `fill` (the system's random bytes; a test gives its own): `None` when the
/// system gave no bytes, or too few usable ones after [`FILLS_MAX`] asks.
pub fn token_from(mut fill: impl FnMut(&mut [u8]) -> Result<(), ()>) -> Option<String> {
    let mut out = String::with_capacity(TOKEN_LEN);
    for _ in 0..FILLS_MAX {
        let mut buf = [0u8; 64];
        fill(&mut buf).ok()?;
        for b in buf {
            if b < BYTE_BELOW {
                out.push(char::from(ALPHABET[usize::from(b % 62)]));
                if out.len() == TOKEN_LEN {
                    return Some(out);
                }
            }
        }
    }
    None
}

/// A token from the system's random bytes.
pub fn new_token() -> Option<String> {
    token_from(|b| getrandom::fill(b).map_err(|_| ()))
}

/// The token's shape, as the plugin takes it.
pub fn token_ok(t: &str) -> bool {
    t.len() == TOKEN_LEN && t.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// SHA-256 of the token's text, lowercase hex.
pub fn token_sha256(token: &str) -> String {
    let d = sha2::Sha256::digest(token.as_bytes());
    d.iter().map(|b| format!("{b:02x}")).collect()
}

/// A WordPress `user_login` as a plan line carries it: letters, digits and `_ . @ -`, 1–60.
pub fn login_ok(login: &str) -> bool {
    (1..=LOGIN_MAX).contains(&login.len())
        && login
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'@' | b'-'))
}

/// The owner's window: the site and the login (aibd's own record, already checked) first; the
/// display name, a word the site can change, last and alone cut ([`crate::owner_ok`]'s rule).
pub fn window_text(domain: &str, code: &str, login: &str, name: &str) -> String {
    let site = format!("{domain}({code})");
    let who = format!("帳號 {login}");
    let name = crate::owner_ok::object_shown(name);
    crate::owner_ok::fixed_then_cut(&["登入網站後台", &site, &who], name.trim(), NAME_MAX)
}

/// The page's `site_login_admins` / `site_login_recent` body.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteRaw {
    #[serde(rename = "type")] // the act's type
    _kind: String,
    pub host_id: String,
    pub site_code: String,
}

/// The page's `site_login_open` body: no hash, no token, no link (any of them ⇒ refused).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpenRaw {
    #[serde(rename = "type")] // the act's type: site_login_open
    _kind: String,
    pub host_id: String,
    pub site_code: String,
    pub login: String,
    pub ticket: Option<String>,
}

/// One login, kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    /// RFC 3339
    pub at: String,
    pub login: String,
    pub name: String,
    pub from: String,
    pub ok: bool,
    /// one of [`WHYS`] when not `ok`
    pub why: Option<String>,
}

impl Row {
    /// Only what a row may hold: a login of [`login_ok`], a `why` of [`WHYS`], a known `from`.
    pub fn ok_shape(&self) -> bool {
        login_ok(&self.login)
            && self.name.chars().count() <= 200
            && self.from == FROM_PAGE
            && self.at.len() <= 40
            && match &self.why {
                None => self.ok,
                Some(w) => !self.ok && WHYS.contains(&w.as_str()),
            }
    }
}

/// Every site's rows, newest last; key `<host_id> <site_code>`.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recent(pub std::collections::BTreeMap<String, Vec<Row>>);

fn key(host_id: &str, site: &str) -> String {
    format!("{host_id} {site}")
}

impl Recent {
    /// The file read; a missing or unreadable one is empty (a hint, not a record).
    pub fn load(data: &std::path::Path) -> Recent {
        std::fs::read(data.join(RECENT_FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, data: &std::path::Path) -> std::io::Result<()> {
        let b = serde_json::to_vec(self).map_err(std::io::Error::other)?;
        crate::platform::write_private_file(&data.join(RECENT_FILE), &b)
    }

    /// A row added; the site keeps its newest [`RECENT_MAX`]. A row of another shape is dropped.
    pub fn push(&mut self, host_id: &str, site: &str, row: Row) {
        if !row.ok_shape() {
            return;
        }
        let rows = self.0.entry(key(host_id, site)).or_default();
        rows.push(row);
        let over = rows.len().saturating_sub(RECENT_MAX);
        rows.drain(..over);
    }

    /// The site's rows, newest first, only those of [`Row::ok_shape`].
    pub fn rows(&self, host_id: &str, site: &str) -> Vec<Row> {
        let rows = self.0.get(&key(host_id, site)).cloned().unwrap_or_default();
        let mut rows: Vec<Row> = rows.into_iter().filter(Row::ok_shape).collect();
        let over = rows.len().saturating_sub(RECENT_MAX);
        rows.drain(..over);
        rows.reverse();
        rows
    }

    /// The login used last that worked, for the page's default.
    pub fn last(&self, host_id: &str, site: &str) -> Option<String> {
        self.rows(host_id, site)
            .into_iter()
            .find(|r| r.ok)
            .map(|r| r.login)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;

    #[test]
    fn a_token_is_43_letters_each_byte_below_248() {
        // bytes 0..=255 in turn: 248..=255 are skipped, the rest taken % 62
        let mut next = 0u8;
        let t = token_from(|b| {
            for x in b.iter_mut() {
                *x = next;
                next = next.wrapping_add(1);
            }
            Ok(())
        })
        .unwrap();
        assert!(token_ok(&t), "reason: login_token_alphabet");
        assert!(t.starts_with("ABCDEFGHIJ"), "reason: login_token_alphabet");
        // only bytes ≥ 248: never a letter, and after FILLS_MAX asks no token
        assert_eq!(
            token_from(|b| {
                b.fill(250);
                Ok(())
            }),
            None,
            "reason: login_token_alphabet"
        );
        // 248 % 62 == 0: a byte 248 taken would make 'A' likelier
        let mut first = true;
        let t = token_from(|b| {
            b.fill(if first { 248 } else { 1 });
            first = false;
            Ok(())
        })
        .unwrap();
        assert_eq!(t, "B".repeat(TOKEN_LEN), "reason: login_token_alphabet");
        assert_eq!(token_from(|_| Err(())), None);
        let a = new_token().unwrap();
        assert!(token_ok(&a) && a != new_token().unwrap());
    }

    #[test]
    fn the_hash_is_of_the_token_s_text() {
        // sha256("abc"), the textbook vector
        assert_eq!(
            token_sha256("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            "reason: login_hash_of_text"
        );
    }

    #[test]
    fn a_login_is_wordpress_s_shape_only() {
        for good in ["admin", "a.b-c_d@e.f", &"x".repeat(LOGIN_MAX)] {
            assert!(login_ok(good), "reason: login_field_shape {good}");
        }
        for bad in [
            "",
            "a b",
            "a\nb",
            "管理員",
            &"x".repeat(LOGIN_MAX + 1),
            "a;b",
        ] {
            assert!(!login_ok(bad), "reason: login_field_shape {bad}");
        }
    }

    #[test]
    fn the_window_says_the_fixed_words_first_and_cuts_only_the_name() {
        let long = "名".repeat(NAME_MAX + 5);
        let w = window_text("shop.example.com", "abcd2345", "admin", &long);
        assert!(
            w.starts_with("登入網站後台 · shop.example.com(abcd2345) · 帳號 admin · "),
            "reason: login_window_name_first"
        );
        assert!(w.ends_with('…') && w.matches('名').count() == NAME_MAX);
    }

    #[test]
    fn bodies_carry_no_hash_token_or_link() {
        let open = |extra: &str| {
            let t = format!(
                r#"{{"type":"site_login_open","host_id":"z_a1","site_code":"abcd2345","login":"admin"{extra}}}"#
            );
            serde_json::from_str::<OpenRaw>(&t)
        };
        assert!(open("").is_ok());
        assert!(open(r#","ticket":"t1""#).is_ok());
        for bad in [
            r#","token_sha256":"00""#,
            r#","token":"x""#,
            r#","url":"https://x""#,
        ] {
            assert!(open(bad).is_err(), "reason: login_hash_from_body {bad}");
        }
        let site = r#"{"type":"site_login_recent","host_id":"z_a1","site_code":"abcd2345"}"#;
        assert!(serde_json::from_str::<SiteRaw>(site).is_ok());
    }

    fn row(i: usize, ok: bool) -> Row {
        Row {
            at: format!("2026-12-11T00:00:{i:02}Z"),
            login: format!("u{i}"),
            name: "Name".into(),
            from: FROM_PAGE.into(),
            ok,
            why: (!ok).then(|| "not_admin".into()),
        }
    }

    #[test]
    fn each_site_keeps_its_newest_ten_and_nothing_else() {
        let mut r = Recent::default();
        for i in 0..13 {
            r.push("z_a1", "abcd2345", row(i, i != 12));
        }
        r.push("z_a1", "other234", row(1, true));
        let rows = r.rows("z_a1", "abcd2345");
        assert_eq!(rows.len(), RECENT_MAX, "reason: login_recent_kept");
        assert_eq!(rows[0].login, "u12", "reason: login_recent_kept");
        assert_eq!(r.last("z_a1", "abcd2345").as_deref(), Some("u11"));
        // a row of another shape is not kept: a why not listed, a link for a login
        let mut bad = row(1, false);
        bad.why = Some("https://x/?ez2_otl=abc".into());
        r.push("z_a1", "abcd2345", bad);
        let mut bad = row(1, true);
        bad.login = "https://x/?ez2_otl=abc".into();
        r.push("z_a1", "abcd2345", bad);
        assert_eq!(
            r.rows("z_a1", "abcd2345")[0].login,
            "u12",
            "reason: login_recent_kept"
        );
        // the file never has a field a row does not
        let json = serde_json::to_string(&r).unwrap();
        assert!(
            !json.contains("ez2_otl") && !json.contains("url"),
            "reason: login_recent_kept"
        );
        let dir = std::env::temp_dir().join(format!("aibd-login-recent-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        r.save(&dir).unwrap();
        assert_eq!(Recent::load(&dir), r);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
