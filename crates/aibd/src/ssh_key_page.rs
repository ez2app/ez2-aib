//! A site's SSH keys on the site card (customer SSH P4-a): four page acts, each on one Ez2 card
//! whose role is `owner` or `admin`.
//!
//! - `site_ssh_key_check`: the kind and the full fingerprint of a pasted public key, worked out
//!   here; the host is not asked.
//! - `site_ssh_key_list`: the site's keys and this member's requests, as the host lists them.
//! - `site_ssh_key_request`: a request for support to add a key (no fingerprint: the identity
//!   is the logged-in entry, a confirmation support checks, and the key support adds coming from
//!   the request itself).
//! - `site_ssh_key_remove`: the owner's fingerprint first (owner: anyone's key; admin: their
//!   own, which the host decides).
//!
//! The key and the fingerprint go to the host on stdin, never in the line. A body is never
//! logged, journaled or echoed: a pasted private key must not land anywhere (the request log
//! names the act only; every refusal here is a fixed word).
//!
//! The card checks here read this computer's card book: a hint that saves a trip. What keeps
//! a member out is the host (its roles, its sites, and that an admin removes only their own
//! key; afb95 REVIEW-pr1014 N2).

use serde_json::{json, Map, Value};
use sha2::Digest as _;
use std::path::Path;

pub const LIST: &str = "site_ssh_key_list";
pub const CHECK: &str = "site_ssh_key_check";
pub const REQUEST: &str = "site_ssh_key_request";
pub const REMOVE: &str = "site_ssh_key_remove";

/// Every act of this module, for `seat_input::PAGE_ACTS`.
pub const ACTS: [&str; 4] = [LIST, CHECK, REQUEST, REMOVE];

/// The owner's window for a removal.
pub const OP_REMOVE: &str = "site.ssh_key_remove";

/// The longest a request asks a key to live (the host's own limit is the same).
pub const DAYS_MAX: u64 = aib_cloud::customer::SSH_KEY_DAYS_MAX as u64;

/// The longest pasted text read at all: a public key line with a comment is far shorter.
const PASTE_MAX: usize = 16 * 1024;

/// The longest answer of the host read at all.
const ANSWER_MAX: usize = 256 * 1024;

/// The host's answer as JSON, or `null` when it is longer than [`ANSWER_MAX`] or not JSON: an
/// answer past the cap is refused whole, never read cut (a cut answer padded with spaces would
/// still parse; 18992 REVIEW-pr1014 N4).
pub fn answer_of(out: &[u8]) -> Value {
    if out.len() > ANSWER_MAX {
        return Value::Null;
    }
    serde_json::from_slice(out).unwrap_or(Value::Null)
}

/// What a private key looks like in any of the usual files.
const PRIVATE_MARKS: [&str; 5] = [
    "PRIVATE KEY",
    "PuTTY-User-Key-File",
    "openssh-key-v1",
    // the same words as the base64 of an OpenSSH private key starts
    "b3BlbnNzaC1rZXktdjE",
    "Private-Lines:",
];

/// A pasted key: `<kind> <base64>`, a comment after it ignored. A private key is refused
/// first, and no word of the paste is ever given back.
pub fn check_key(paste: &str) -> Result<aib_cloud::sshkey::SshKey, &'static str> {
    if PRIVATE_MARKS.iter().any(|m| paste.contains(m)) {
        return Err("private_key_refused");
    }
    if paste.len() > PASTE_MAX {
        return Err("key_too_long");
    }
    let t = paste.trim();
    if t.contains(['\n', '\r']) {
        return Err("key_shape");
    }
    let mut words = t.split_ascii_whitespace();
    let (Some(kind), Some(b64)) = (words.next(), words.next()) else {
        return Err("key_shape");
    };
    aib_cloud::sshkey::valid_ssh_key(&format!("{kind} {b64}")).map_err(|b| b.as_str())
}

/// `SHA256:` and the unpadded base64 of the key's SHA-256, as `ssh-keygen -l` shows it.
pub fn fingerprint(blob: &[u8]) -> String {
    use base64::Engine as _;
    let d = sha2::Sha256::digest(blob);
    format!(
        "SHA256:{}",
        base64::engine::general_purpose::STANDARD_NO_PAD.encode(d)
    )
}

/// A fingerprint as this module writes it (and nothing else).
pub fn fingerprint_ok(fp: &str) -> bool {
    fp.strip_prefix("SHA256:").is_some_and(|b| {
        b.len() == 43
            && b.bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'+' || c == b'/')
    })
}

fn fields<'a>(
    body: &'a Value,
    kind: &str,
    allowed: &[&str],
) -> Result<&'a Map<String, Value>, &'static str> {
    let o = body.as_object().ok_or("invalid_request")?;
    if o.get("type").and_then(Value::as_str) != Some(kind) {
        return Err("invalid_request");
    }
    if o.keys()
        .any(|k| k != "type" && !allowed.contains(&k.as_str()))
    {
        return Err("invalid_request");
    }
    Ok(o)
}

fn text<'a>(o: &'a Map<String, Value>, k: &str) -> Result<&'a str, &'static str> {
    o.get(k).and_then(Value::as_str).ok_or("invalid_request")
}

/// The card and the site a body names: `host_id` one of this AIB's cards, `site_code` a site
/// code.
fn card_site(o: &Map<String, Value>) -> Result<(String, String), &'static str> {
    let id = text(o, "host_id")?;
    let site = text(o, "site_code")?;
    if id.is_empty() || id.len() > 80 || !aib_cloud::site::valid_code(site) {
        return Err("invalid_request");
    }
    Ok((id.to_owned(), site.to_owned()))
}

/// The card named, unexpired, `owner` or `admin`; its role.
pub fn card_role(
    rows: &[crate::ez2_host::Row],
    id: &str,
    now: u64,
) -> Result<String, &'static str> {
    let r = rows.iter().find(|r| r.id == id).ok_or("ez2_card_unknown")?;
    if r.expires_at <= now {
        return Err("ez2_code_expired");
    }
    if r.role != "owner" && r.role != "admin" {
        return Err("not_admin");
    }
    Ok(r.role.clone())
}

/// What a page body asks of the host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    List {
        card: String,
        site: String,
    },
    Request {
        card: String,
        site: String,
        key: String,
        days: u64,
    },
    Remove {
        card: String,
        site: String,
        fingerprint: String,
    },
}

/// A page body read. `request`: the key is read again here and its fingerprint must be the one
/// the page showed (`expect_fp` is only compared, never used).
pub fn parse(body: &Value) -> Result<Ask, &'static str> {
    match body.get("type").and_then(Value::as_str) {
        Some(LIST) => {
            let o = fields(body, LIST, &["host_id", "site_code"])?;
            let (card, site) = card_site(o)?;
            Ok(Ask::List { card, site })
        }
        Some(REQUEST) => {
            let o = fields(
                body,
                REQUEST,
                &["host_id", "site_code", "public_key", "expect_fp", "days"],
            )?;
            let (card, site) = card_site(o)?;
            let key = check_key(text(o, "public_key")?)?;
            if fingerprint(&key.blob) != text(o, "expect_fp")? {
                return Err("key_mismatch");
            }
            let days = o
                .get("days")
                .and_then(Value::as_u64)
                .ok_or("invalid_request")?;
            if !(1..=DAYS_MAX).contains(&days) {
                return Err("range");
            }
            Ok(Ask::Request {
                card,
                site,
                key: key.line,
                days,
            })
        }
        Some(REMOVE) => {
            let o = fields(
                body,
                REMOVE,
                &["host_id", "site_code", "fingerprint", "ticket"],
            )?;
            let (card, site) = card_site(o)?;
            let fingerprint = text(o, "fingerprint")?;
            if !fingerprint_ok(fingerprint) {
                return Err("invalid_request");
            }
            Ok(Ask::Remove {
                card,
                site,
                fingerprint: fingerprint.to_owned(),
            })
        }
        _ => Err("invalid_request"),
    }
}

impl Ask {
    fn card(&self) -> &str {
        match self {
            Ask::List { card, .. } | Ask::Request { card, .. } | Ask::Remove { card, .. } => card,
        }
    }

    /// The customer entry's line and what goes on stdin.
    pub fn line(&self) -> (String, Option<Vec<u8>>) {
        match self {
            Ask::List { site, .. } => (format!("site {site} ssh-key list"), None),
            Ask::Request {
                site, key, days, ..
            } => (
                format!("site {site} ssh-key request {days}"),
                Some(format!("{key}\n").into_bytes()),
            ),
            Ask::Remove {
                site, fingerprint, ..
            } => (
                format!("site {site} ssh-key remove"),
                Some(format!("{fingerprint}\n").into_bytes()),
            ),
        }
    }
}

/// The removal's window: the site and the full fingerprint; the card is in the params, so a
/// ticket is for that one host (afb95 REVIEW-pr1014 N1).
pub fn remove_ask(card: &str, site: &str, fingerprint: &str, by: String) -> crate::owner_ok::Ask {
    crate::owner_ok::Ask {
        category: aib_approve::category::Category::Command,
        operation: OP_REMOVE,
        resource: format!("site:{site}"),
        params: serde_json::to_vec(
            &json!({"host_id": card, "site": site, "fingerprint": fingerprint}),
        )
        .unwrap_or_default(),
        by,
    }
}

/// Where a removal stands with the owner's fingerprint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    /// No ticket: raise the window.
    Ask,
    /// A ticket that is not approved for exactly this removal.
    Refused,
    /// Approved: the host is asked.
    Go,
}

/// The removal's gate: no ticket asks, a ticket goes only when `approved` says it was for
/// exactly this removal (18992 REVIEW-pr1014 L1: kept apart from the act so it is tested).
pub fn remove_gate(ticket: Option<&str>, approved: impl Fn(&str) -> bool) -> Gate {
    match ticket {
        None => Gate::Ask,
        Some(t) if approved(t) => Gate::Go,
        Some(_) => Gate::Refused,
    }
}

/// The host's answer as one word, by its exit code (the host's table, 18992 REVIEW-pr1014 N1):
/// 2 `refused: <w>` (or `rolledback:` / `stuck:` → `rolled_back` / `host_stuck`), 3 `unread:
/// <w>` or "not available yet" (→ `not_available_yet`), 4 `rolled_back`, 7 `host_stuck`.
/// `<w>` must be a word ([`word_ok`]: a-z first, then a-z 0-9 _, at most 40), else `refused` /
/// `unavailable`; any other exit is `unavailable`. The page has a sentence for the words it
/// knows and a plain one for any other.
pub fn host_word(rc: Option<i32>, err: &[u8]) -> String {
    let text = String::from_utf8_lossy(err);
    let first = text.lines().next().unwrap_or("").trim();
    let word = |prefix: &str, other: &'static str| -> String {
        first
            .strip_prefix(prefix)
            .map(str::trim)
            .filter(|w| word_ok(w))
            .unwrap_or(other)
            .to_owned()
    };
    let fixed = match rc {
        Some(2) if first.starts_with("rolledback:") => "rolled_back",
        Some(2) if first.starts_with("stuck:") => "host_stuck",
        Some(2) => return word("refused:", "refused"),
        Some(3) if first == "not available yet" => "not_available_yet",
        Some(3) => return word("unread:", "unavailable"),
        Some(4) => "rolled_back",
        Some(7) => "host_stuck",
        _ => "unavailable",
    };
    fixed.to_owned()
}

/// A word as the host writes one: a-z first, then a-z 0-9 _, at most 40.
pub fn word_ok(w: &str) -> bool {
    (1..=40).contains(&w.len())
        && w.starts_with(|c: char| c.is_ascii_lowercase())
        && w.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

/// The host's list, with `now` and `you.role` from here; `not_migrated` never shown.
pub fn list_view(answer: &Value, site: &str, role: &str, now: &str) -> Option<Value> {
    let mut v = answer.as_object()?.clone();
    v.remove("not_migrated");
    v.insert("site".into(), json!(site));
    v.insert("now".into(), json!(now));
    let mut you = v
        .get("you")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    you.insert("role".into(), json!(role));
    v.insert("you".into(), Value::Object(you));
    Some(Value::Object(v))
}

/// One ask on the host, the card checked first.
fn on_host(
    data: &Path,
    ask: &Ask,
    now: u64,
) -> Result<(String, crate::site_seat::Ran), &'static str> {
    let role = card_role(&crate::ez2_host::load(data), ask.card(), now)?;
    let endpoint = crate::ez2_host::endpoint_of(data).ok_or("ez2_no_endpoint")?;
    let (line, stdin) = ask.line();
    let ran = crate::site_seat::entry_line(data, &endpoint, &line, stdin)?;
    Ok((role, ran))
}

fn refuse(status: axum::http::StatusCode, code: &str) -> axum::response::Response {
    use axum::response::IntoResponse;
    (status, axum::Json(json!({"code": code, "message": code}))).into_response()
}

fn refused(code: &str) -> axum::response::Response {
    use axum::http::StatusCode;
    let status = match code {
        "not_admin" | "ez2_code_expired" | "ez2_card_unknown" => StatusCode::FORBIDDEN,
        "ez2_unreachable" | "ez2_timeout" | "unavailable" | "not_available_yet"
        | "ez2_no_endpoint" => StatusCode::SERVICE_UNAVAILABLE,
        "internal" => StatusCode::INTERNAL_SERVER_ERROR,
        _ => StatusCode::BAD_REQUEST,
    };
    refuse(status, code)
}

/// The four acts (page, this pairing only; `seat_input` checks that before).
pub async fn act(st: &crate::api::AppState, body: Value, by: String) -> axum::response::Response {
    use axum::response::IntoResponse;
    if body.get("type").and_then(Value::as_str) == Some(CHECK) {
        let ok = fields(&body, CHECK, &["public_key"])
            .and_then(|o| text(o, "public_key"))
            .and_then(check_key);
        return match ok {
            Ok(k) => {
                axum::Json(json!({"kind": k.kind.as_str(), "fingerprint": fingerprint(&k.blob)}))
                    .into_response()
            }
            Err(c) => refused(c),
        };
    }
    let ask = match parse(&body) {
        Ok(a) => a,
        Err(c) => return refused(c),
    };
    let data = crate::registry::data_of(st);
    let now = crate::site_seat::now();
    if let Ask::Remove {
        card,
        site,
        fingerprint,
    } = &ask
    {
        let owner = remove_ask(card, site, fingerprint, by);
        let ticket = body.get("ticket").and_then(Value::as_str);
        match remove_gate(ticket, |t| crate::owner_ok::approved_for(t, &owner)) {
            Gate::Go => {}
            Gate::Refused => return crate::repos::not_approved(),
            Gate::Ask => {
                // the card and the host first: no window is raised for a removal the host
                // would not do anyway (afb95 REVIEW-pr1014 N3: "not available yet" asked
                // the owner for nothing)
                let probe = Ask::List {
                    card: card.clone(),
                    site: site.clone(),
                };
                let d = data.clone();
                let done = tokio::task::spawn_blocking(move || on_host(&d, &probe, now)).await;
                return match done {
                    Ok(Ok((_, ran))) if ran.rc == Some(0) => crate::repos::asked(&owner),
                    Ok(Ok((_, ran))) => refused(&host_word(ran.rc, &ran.err)),
                    Ok(Err(c)) => refused(c),
                    Err(_) => refused("internal"),
                };
            }
        }
    }
    let a = ask.clone();
    let done = tokio::task::spawn_blocking(move || on_host(&data, &a, now)).await;
    let (role, ran) = match done {
        Ok(Ok(t)) => t,
        Ok(Err(c)) => return refused(c),
        Err(_) => return refused("internal"),
    };
    if ran.rc != Some(0) {
        return refused(&host_word(ran.rc, &ran.err));
    }
    let answer = answer_of(&ran.out);
    match &ask {
        Ask::List { site, .. } => {
            match list_view(&answer, site, &role, &crate::install::rfc3339(now)) {
                Some(v) => axum::Json(v).into_response(),
                None => refused("unavailable"),
            }
        }
        Ask::Request { .. } => {
            let id = answer["request_id"].as_str().filter(|r| {
                r.strip_prefix("R-")
                    .is_some_and(|h| h.len() == 16 && h.bytes().all(|c| c.is_ascii_hexdigit()))
            });
            match id {
                Some(id) => axum::Json(json!({"done": true, "request_id": id})).into_response(),
                None => refused("unavailable"),
            }
        }
        Ask::Remove { .. } => {
            let mut v = json!({"done": true});
            // a disconnect that failed is the host's exit 7, never a field here (18992 N3)
            for k in ["legacy_lines", "ct_skipped"] {
                if let Some(n) = answer[k].as_u64().filter(|n| *n > 0) {
                    v[k] = json!(n);
                }
            }
            axum::Json(v).into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;

    /// A real ed25519 public key (made for this test with ssh-keygen; the private half was deleted).
    const ED: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIE11dLMDqJ8SkWAjeRG78BRavunxb1wCO5dfTp9eyOnU";

    fn ed_fp() -> String {
        fingerprint(&check_key(ED).unwrap().blob)
    }

    #[test]
    fn a_key_is_read_with_its_comment_ignored_and_a_private_key_refused_first() {
        let k = check_key(&format!("  {ED} me@laptop \n")).unwrap();
        assert_eq!(k.line, ED);
        assert!(fingerprint_ok(&fingerprint(&k.blob)), "reason: fp_shape");
        for (paste, want) in [
            ("-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAAA\n-----END OPENSSH PRIVATE KEY-----", "private_key_refused"),
            ("PuTTY-User-Key-File-3: ssh-ed25519\nEncryption: none", "private_key_refused"),
            ("b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQ openssh-key-v1", "private_key_refused"),
            ("ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAABAQ", "key_kind"),
            ("ssh-ed25519", "key_shape"),
            ("ssh-ed25519 AAAA\nssh-ed25519 AAAA", "key_shape"),
            ("ssh-ed25519 !!!!", "key_base64"),
        ] {
            assert_eq!(check_key(paste).err(), Some(want), "{want}");
        }
        assert_eq!(
            check_key(&"a".repeat(PASTE_MAX + 1)).err(),
            Some("key_too_long")
        );
    }

    #[test]
    fn the_fingerprint_is_ssh_keygen_s() {
        // what ssh-keygen -lf printed for ED
        assert_eq!(
            ed_fp(),
            "SHA256:YpTfabagN6t+Uy8MonYmrKLFnVbJ327Mo7jzr4uczSc"
        );
    }

    #[test]
    fn bodies_are_exactly_theirs_and_the_key_is_compared_not_taken() {
        let fp = ed_fp();
        let req = |extra: Value| {
            let mut b = json!({"type": REQUEST, "host_id": "z_a1", "site_code": "s-7jaygm",
                "public_key": ED, "expect_fp": fp, "days": 30});
            for (k, v) in extra.as_object().unwrap() {
                b[k] = v.clone();
            }
            b
        };
        assert_eq!(
            parse(&req(json!({}))),
            Ok(Ask::Request {
                card: "z_a1".into(),
                site: "s-7jaygm".into(),
                key: ED.into(),
                days: 30
            })
        );
        for (extra, want) in [
            (
                json!({"expect_fp": "SHA256:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"}),
                "key_mismatch",
            ),
            (json!({"days": 0}), "range"),
            (json!({"days": DAYS_MAX + 1}), "range"),
            (json!({"member": "m1"}), "invalid_request"),
            (json!({"tenant": "acme"}), "invalid_request"),
            (json!({"site_code": "S 1"}), "invalid_request"),
            (
                json!({"public_key": "-----BEGIN RSA PRIVATE KEY-----"}),
                "private_key_refused",
            ),
        ] {
            assert_eq!(parse(&req(extra.clone())), Err(want), "{extra}");
        }
        let rm =
            json!({"type": REMOVE, "host_id": "z_a1", "site_code": "s-7jaygm", "fingerprint": fp});
        let (line, stdin) = parse(&rm).unwrap().line();
        assert_eq!(line, "site s-7jaygm ssh-key remove");
        assert_eq!(stdin.unwrap(), format!("{fp}\n").into_bytes());
        let bad = json!({"type": REMOVE, "host_id": "z_a1", "site_code": "s-7jaygm", "fingerprint": "SHA256:x y"});
        assert_eq!(parse(&bad), Err("invalid_request"));
        let (line, stdin) = parse(&req(json!({}))).unwrap().line();
        assert_eq!(line, "site s-7jaygm ssh-key request 30");
        assert_eq!(stdin.unwrap(), format!("{ED}\n").into_bytes());
        assert_eq!(
            parse(&json!({"type": LIST, "host_id": "z_a1", "site_code": "s-7jaygm"}))
                .unwrap()
                .line(),
            ("site s-7jaygm ssh-key list".to_owned(), None)
        );
    }

    /// The lines aibd sends are the host's own grammar, the same request.
    #[test]
    fn the_lines_parse_on_the_host_as_sent() {
        use aib_cloud::customer::{parse_owner_request, OwnerRequest, SshKeyAction};
        let fp = ed_fp();
        for (body, want) in [
            (
                json!({"type": LIST, "host_id": "z", "site_code": "s-7jaygm"}),
                SshKeyAction::List,
            ),
            (
                json!({"type": REQUEST, "host_id": "z", "site_code": "s-7jaygm", "public_key": ED, "expect_fp": fp, "days": 365}),
                SshKeyAction::Request { days: 365 },
            ),
            (
                json!({"type": REMOVE, "host_id": "z", "site_code": "s-7jaygm", "fingerprint": fp}),
                SshKeyAction::Remove,
            ),
        ] {
            let (line, _) = parse(&body).unwrap().line();
            let got = parse_owner_request(&line).unwrap();
            assert_eq!(
                got,
                OwnerRequest::SshKey {
                    site: "s-7jaygm",
                    action: want
                },
                "{line}"
            );
        }
    }

    #[test]
    fn only_an_unexpired_owner_or_admin_card_asks() {
        let card = |id: &str, role: &str, exp: u64| crate::ez2_host::Row {
            id: id.into(),
            code: "c".into(),
            customer: "acme".into(),
            role: role.into(),
            key_id: "k".into(),
            expires_at: exp,
            ca_fp: "SHA256:x".into(),
            key: None,
        };
        let rows = [
            card("a", "owner", 200),
            card("b", "admin", 200),
            card("c", "analyst", 200),
            card("d", "owner", 100),
        ];
        assert_eq!(card_role(&rows, "a", 100), Ok("owner".into()));
        assert_eq!(card_role(&rows, "b", 100), Ok("admin".into()));
        assert_eq!(card_role(&rows, "c", 100), Err("not_admin"));
        assert_eq!(card_role(&rows, "d", 100), Err("ez2_code_expired"));
        assert_eq!(card_role(&rows, "x", 100), Err("ez2_card_unknown"));
    }

    #[test]
    fn the_host_s_answers_are_a_word_the_page_knows() {
        for (rc, err, want) in [
            (Some(2), "refused: not_owner\n", "not_owner"),
            (Some(3), "unread: key_kind", "key_kind"),
            (Some(3), "unread: Key Kind", "unavailable"),
            (Some(2), "rolledback:jump_keys", "rolled_back"),
            (Some(2), "stuck:roster_write", "host_stuck"),
            (Some(2), "refused: <img src=x>", "refused"),
            (Some(2), "refused: ssh-ed25519 AAAA", "refused"),
            (Some(3), "not available yet\n", "not_available_yet"),
            (Some(4), "not available yet\n", "rolled_back"),
            (Some(4), "", "rolled_back"),
            (Some(7), "", "host_stuck"),
            (Some(3), "could not", "unavailable"),
            (Some(9), "", "unavailable"),
            (None, "", "unavailable"),
        ] {
            assert_eq!(host_word(rc, err.as_bytes()), want, "{rc:?} {err}");
        }
    }

    #[test]
    fn the_list_carries_now_and_the_role_and_never_not_migrated() {
        let a = json!({"site": "other", "keys": [], "not_migrated": [1], "you": {"member": "m1", "role": "owner"}});
        let v = list_view(&a, "s-7jaygm", "admin", "2026-12-10T00:00:00Z").unwrap();
        assert_eq!(v["site"], "s-7jaygm");
        assert_eq!(v["now"], "2026-12-10T00:00:00Z");
        assert_eq!(v["you"], json!({"member": "m1", "role": "admin"}));
        assert!(v.get("not_migrated").is_none());
        assert_eq!(list_view(&json!([1]), "s", "owner", "t"), None);
    }

    #[test]
    fn the_removal_window_names_the_site_and_the_whole_fingerprint() {
        let fp = ed_fp();
        let a = remove_ask("z_a1", "s-7jaygm", &fp, "page:00".into());
        let p: Value = serde_json::from_slice(&a.params).unwrap();
        assert_eq!(p["host_id"], "z_a1", "reason: ticket_not_bound_to_the_host");
        let words = crate::owner_ok::plain_words(a.operation, &a.params).unwrap();
        assert!(words.contains("s-7jaygm") && words.contains(&fp), "{words}");
        let bad =
            serde_json::to_vec(&json!({"site": "s-7jaygm", "fingerprint": "SHA256:x"})).unwrap();
        assert_eq!(crate::owner_ok::plain_words(OP_REMOVE, &bad), None);
    }

    /// The host's answer is read whole up to the cap; past it, nothing is read.
    #[test]
    fn an_answer_past_the_cap_is_not_read() {
        assert_eq!(answer_of(br#"{"done":true}"#), json!({"done": true}));
        assert_eq!(answer_of(b"not json"), Value::Null);
        let mut long = br#"{"done":true}"#.to_vec();
        long.resize(ANSWER_MAX + 1, b' ');
        assert_eq!(
            answer_of(&long),
            Value::Null,
            "reason: an_answer_past_the_cap_read"
        );
        long.truncate(ANSWER_MAX);
        assert_eq!(answer_of(&long), json!({"done": true}));
    }

    /// No ticket raises the window, a ticket not approved for this removal is refused, and only
    /// an approved one goes to the host (18992 REVIEW-pr1014 L1).
    #[test]
    fn a_removal_goes_only_on_its_own_approved_ticket() {
        let approved = |t: &str| t == "ot_good";
        assert_eq!(remove_gate(None, approved), Gate::Ask);
        assert_eq!(
            remove_gate(Some("ot_other"), approved),
            Gate::Refused,
            "reason: another_ticket_went"
        );
        assert_eq!(remove_gate(Some("ot_good"), approved), Gate::Go);
    }
}
