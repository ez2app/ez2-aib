// SPDX-License-Identifier: Apache-2.0
//! 乙 (PLAN-site-pv19 r26 §1 / §9.3 / §15.1–15.2; IFACE-site-push-host-aibd-001c4-1208 r0;
//! DESIGN-site-push-aibd-18992-1208 r0): a 管理網站 seat's push to a stage site, through the
//! owner card's gate (`put → plan → stage-push-apply`), never through the customer entry.
//!
//! This file is the part with no I/O: the gate lines aibd sends (its own words, built from
//! values it checked), and the gate's answers read strictly (`key value` lines in a fixed order,
//! LF only). The host speaks first: every answer shape here follows the host's fixtures
//! (`crates/aib-cloud-host/fixtures/site-ops/`), never the other way.
//!
//! IFACE r1 (961eab009b4b479d): `overwrite` / `active` are in the result, not the plan (the
//! gate account cannot look into the container; the worker reads them).
//!
//! A stage push is `sign none` (D1: no owner signature to a stage site). A plan that says
//! anything else is not applied here: `sign owner` plans go through `site-apply` and Hello
//! ([`crate::site_op_sign`]).
//!
//! What guards it is the host, not this file (afb95 REVIEW-site-push-aibd r0 M1). The owner
//! card's key and certificate are plain files the same user can read, so an AI can reach the gate
//! without aibd. Everything aibd does here is a hint that keeps aibd's own path right: the
//! seat's window and fingerAct, the rate, these checks, the narrowed answer. The line is on the
//! host. `stage-push-apply` takes only a `sign none` plan for a site with root's stage marker, and
//! the host keeps the rate, the put limits, put ids bound to the card and an hour old at most, and
//! an undo of the latest push only.

/// A site code, a slug, a hex id: the gate's own alphabets.
fn lower_hex(s: &str, len: usize) -> bool {
    s.len() == len
        && s.bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

/// `put_id` / `push_id`: 128 random bits as 32 lowercase hex (§9.3 L2).
pub fn id_ok(s: &str) -> bool {
    lower_hex(s, 32)
}

/// A sha256 as lowercase hex.
pub fn sha_ok(s: &str) -> bool {
    lower_hex(s, 64)
}

/// A decimal with no leading zero (`0` itself allowed), at most 20 digits.
fn number(s: &str) -> Option<u64> {
    if s.is_empty() || s.len() > 20 || (s.len() > 1 && s.starts_with('0')) {
        return None;
    }
    if !s.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

/// Where a push lands (IFACE §1: `plugin` / `theme`; no mu-plugin).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Theme,
    Plugin,
}

impl Kind {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "theme" => Some(Kind::Theme),
            "plugin" => Some(Kind::Plugin),
            _ => None,
        }
    }
    pub fn word(self) -> &'static str {
        match self {
            Kind::Theme => "theme",
            Kind::Plugin => "plugin",
        }
    }
}

/// A slug: `[a-z0-9][a-z0-9-]{0,62}` (narrower than the host's `[a-z0-9-]{1,64}`).
pub fn slug_ok(s: &str) -> bool {
    let b = s.as_bytes();
    (1..=63).contains(&b.len())
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

// ---------------------------------------------------------------- the lines aibd sends

/// `site-push-put <code> <sha256> <size>`; the package follows on stdin.
pub fn put_line(site: &str, sha: &str, size: u64) -> Option<String> {
    (aib_cloud::site::valid_code(site) && sha_ok(sha))
        .then(|| format!("site-push-put {site} {sha} {size}"))
}

/// `site-plan push <code> <kind> <slug> <put_id>`.
pub fn plan_push_line(site: &str, kind: Kind, slug: &str, put_id: &str) -> Option<String> {
    (aib_cloud::site::valid_code(site) && slug_ok(slug) && id_ok(put_id))
        .then(|| format!("site-plan push {site} {} {slug} {put_id}", kind.word()))
}

/// `site-plan push-undo <code> <push_id>`.
pub fn plan_undo_line(site: &str, push_id: &str) -> Option<String> {
    (aib_cloud::site::valid_code(site) && id_ok(push_id))
        .then(|| format!("site-plan push-undo {site} {push_id}"))
}

/// `stage-push-apply {"plan_id":"…"}` (IFACE §6-1: its own command; site-apply stays strict).
pub fn apply_line(plan_id: &str) -> Option<String> {
    lower_hex(plan_id, 64).then(|| format!("stage-push-apply {{\"plan_id\":\"{plan_id}\"}}"))
}

/// `site-push-list <code>`.
pub fn list_line(site: &str) -> Option<String> {
    aib_cloud::site::valid_code(site).then(|| format!("site-push-list {site}"))
}

/// `site-op-status <op>`.
pub fn status_line(op: &str) -> Option<String> {
    crate::site_op_web::op_id_ok(op).then(|| format!("site-op-status {op}"))
}

// ---------------------------------------------------------------- the gate's answers

const BAD: &str = "push_answer_unreadable";

/// The gate's lines as `(key, value)`: exactly `keys`, in that order, one space each.
fn fields<'a>(lines: &'a [String], keys: &[&str]) -> Result<Vec<&'a str>, &'static str> {
    if lines.len() != keys.len() {
        return Err(BAD);
    }
    lines
        .iter()
        .zip(keys)
        .map(|(l, k)| match l.split_once(' ') {
            Some((a, v)) if a == *k && !v.is_empty() && !v.contains(' ') => Ok(v),
            _ => Err(BAD),
        })
        .collect()
}

/// The gate's answer to [`put_line`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Put {
    pub put_id: String,
    pub expires_at: u64,
}

/// `put_id` / `sha256` / `size` / `expires_at`; the sha and size must be the ones aibd sent.
pub fn parse_put(lines: &[String], sha: &str, size: u64) -> Result<Put, &'static str> {
    let v = fields(lines, &["put_id", "sha256", "size", "expires_at"])?;
    if !id_ok(v[0]) || number(v[2]).is_none() {
        return Err(BAD);
    }
    if v[1] != sha || number(v[2]) != Some(size) {
        return Err("put_mismatch");
    }
    Ok(Put {
        put_id: v[0].to_owned(),
        expires_at: number(v[3]).ok_or(BAD)?,
    })
}

/// The eight head lines every plan starts with (`site_op_sign::parse_plan`'s).
const HEAD: [&str; 8] = [
    "plan_id",
    "plan_sha256",
    "tenant",
    "serial",
    "action",
    "target",
    "nonce",
    "expires_at",
];
/// 001c4 68f0e584a2: no `pkg_files` (the gate does not open the package; the worker counts).
const PUSH_TAIL: [&str; 7] = [
    "domain",
    "site_kind",
    "kind",
    "slug",
    "pkg_sha256",
    "pkg_bytes",
    "sign",
];
const UNDO_TAIL: [&str; 7] = [
    "domain",
    "site_kind",
    "push_id",
    "kind",
    "slug",
    "pushed_at",
    "sign",
];

/// A stage push / undo plan as the gate answered it, checked against what aibd asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub plan_id: String,
    pub expires_at: u64,
    pub domain: String,
    pub kind: Kind,
    pub slug: String,
}

/// What aibd asked, for [`parse_plan`] to hold the answer to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked<'a> {
    Push {
        site: &'a str,
        kind: Kind,
        slug: &'a str,
        sha: &'a str,
        bytes: u64,
    },
    Undo {
        site: &'a str,
        push_id: &'a str,
    },
}

/// A plan answer, read strictly. A plan for a live site, one to be signed, or one whose fields
/// are not what aibd asked is refused here, and aibd's path does not apply it (the host refuses
/// the first two on its own).
pub fn parse_plan(lines: &[String], asked: &Asked<'_>) -> Result<Plan, &'static str> {
    let (action, site, tail): (&str, &str, &[&str]) = match asked {
        Asked::Push { site, .. } => ("push", site, &PUSH_TAIL),
        Asked::Undo { site, .. } => ("push-undo", site, &UNDO_TAIL),
    };
    let keys: Vec<&str> = HEAD.iter().chain(tail).copied().collect();
    let v = fields(lines, &keys)?;
    let t = &v[HEAD.len()..];
    if !lower_hex(v[0], 64) || v[1] != v[0] || !lower_hex(v[6], 64) {
        return Err(BAD);
    }
    let expires_at = number(v[7]).filter(|n| *n > 0).ok_or(BAD)?;
    if v[4] != action || v[5] != site {
        return Err("plan_mismatch");
    }
    if !crate::site_op_sign::domain_ok(t[0]) {
        return Err(BAD);
    }
    match t[1] {
        "stage" => {}
        "live" => return Err("push_live_refused"),
        _ => return Err(BAD),
    }
    if t[tail.len() - 1] != "none" {
        return Err("plan_not_unsigned");
    }
    match asked {
        Asked::Push {
            kind,
            slug,
            sha,
            bytes,
            ..
        } => {
            let k = Kind::parse(t[2]).ok_or(BAD)?;
            let size = number(t[5]).ok_or(BAD)?;
            if k != *kind || t[3] != *slug || t[4] != *sha || size != *bytes {
                return Err("plan_mismatch");
            }
            Ok(Plan {
                plan_id: v[0].to_owned(),
                expires_at,
                domain: t[0].to_owned(),
                kind: k,
                slug: t[3].to_owned(),
            })
        }
        Asked::Undo { push_id, .. } => {
            let k = Kind::parse(t[3]).ok_or(BAD)?;
            if !slug_ok(t[4]) || !at_ok(t[5]) {
                return Err(BAD);
            }
            if t[2] != *push_id {
                return Err("plan_mismatch");
            }
            Ok(Plan {
                plan_id: v[0].to_owned(),
                expires_at,
                domain: t[0].to_owned(),
                kind: k,
                slug: t[4].to_owned(),
            })
        }
    }
}

/// A time as the gate writes it in a push row / an undo plan: `YYYYMMDDtHHMMSSz`, lowercase
/// (DESIGN-jn-siteseat r1: it stays in the gate's alphabet, which `ez2_host::clean` keeps).
pub fn at_ok(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 16
        && b[8] == b't'
        && b[15] == b'z'
        && b[..8].iter().chain(&b[9..15]).all(u8::is_ascii_digit)
}

/// One row of [`list_line`]'s answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub push_id: String,
    pub at: String,
    pub kind: Kind,
    pub slug: String,
    pub state: &'static str,
}

/// The push states (IFACE §1).
pub const STATES: [&str; 4] = ["applied", "undone", "restored", "needs_recovery"];
/// The most rows the gate gives.
pub const LIST_MAX: usize = 20;

/// `push <push_id> <at> <kind> <slug> <state>` lines, at most [`LIST_MAX`]; one bad line
/// refuses the whole answer.
pub fn parse_list(lines: &[String]) -> Result<Vec<Row>, &'static str> {
    if lines.len() > LIST_MAX {
        return Err(BAD);
    }
    lines
        .iter()
        .map(|l| {
            let w: Vec<&str> = l.split(' ').collect();
            match w.as_slice() {
                ["push", id, at, k, slug, state] if id_ok(id) && at_ok(at) && slug_ok(slug) => {
                    Ok(Row {
                        push_id: (*id).to_owned(),
                        at: (*at).to_owned(),
                        kind: Kind::parse(k).ok_or(BAD)?,
                        slug: (*slug).to_owned(),
                        state: STATES.iter().find(|s| *s == state).copied().ok_or(BAD)?,
                    })
                }
                _ => Err(BAD),
            }
        })
        .collect()
}

/// A finished push / undo, as `site-op-status` gave it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Done {
    /// `check ok` / `check restored` (restored: the site looked broken, the old files are back).
    Applied {
        push_id: String,
        /// The folder was there before (`existing`) or not (`new`), read by the worker.
        existed: bool,
        /// The plugin / theme was active before the push, read by the worker.
        active: bool,
        added: u64,
        replaced: u64,
        removed: u64,
        /// Old files the package does not hold, left in the folder (001c4 8d0188e555).
        kept: u64,
        restored: bool,
    },
    /// `action push-undo`, `check undone`: the push's added files are gone and the old folder is
    /// back (001c4 8eb1dcbfed; the gate passes it as fixtures/site-ops/status-push-undo-succeeded.txt).
    Undone {
        push_id: String,
        /// The files that push added, now removed.
        removed: u64,
        /// The old folder's files read back (0 when there was no folder before the push).
        put_back: u64,
        /// `reload ok`; `not_ready` when the host refused the opcache reload (before A8 is read
        /// back it always does): the undo still stands (001c4 41253b5806, afb95 N1).
        reloaded: bool,
    },
    /// `needs_recovery` + the worker's code (push_restore_failed, push_undo_extra_files, ...):
    /// a person has to look; the code says which (001c4 41253b5806, afb95 N2).
    NeedsRecovery(String),
    /// The gate's own refusal word (its alphabet, at most 64).
    Failed(String),
}

/// `site-op-status` lines: `None` while queued / running; the result once it ended.
pub fn parse_status(lines: &[String], site: &str) -> Result<Option<Done>, &'static str> {
    let (first, rest) = lines.split_first().ok_or(BAD)?;
    let state = match first.split(' ').collect::<Vec<_>>().as_slice() {
        ["operation", op, state] if crate::site_op_web::op_id_ok(op) => *state,
        _ => return Err(BAD),
    };
    match state {
        "queued" | "running" if rest.is_empty() => Ok(None),
        "succeeded" if rest.first().map(String::as_str) == Some("action push-undo") => {
            let v = fields(
                rest,
                &[
                    "action",
                    "site_code",
                    "push_id",
                    "files_removed",
                    "files_put_back",
                    "reload",
                    "check",
                ],
            )?;
            if v[1] != site || !id_ok(v[2]) || v[6] != "undone" {
                return Err(BAD);
            }
            let reloaded = match v[5] {
                "ok" => true,
                "not_ready" => false,
                _ => return Err(BAD),
            };
            Ok(Some(Done::Undone {
                push_id: v[2].to_owned(),
                removed: number(v[3]).ok_or(BAD)?,
                put_back: number(v[4]).ok_or(BAD)?,
                reloaded,
            }))
        }
        "succeeded" => {
            let v = fields(
                rest,
                &[
                    "action",
                    "site_code",
                    "push_id",
                    "overwrite",
                    "active",
                    "files_added",
                    "files_replaced",
                    "files_removed",
                    "files_kept",
                    "check",
                ],
            )?;
            if v[0] != "push" || v[1] != site || !id_ok(v[2]) {
                return Err(BAD);
            }
            let existed = match v[3] {
                "existing" => true,
                "new" => false,
                _ => return Err(BAD),
            };
            let active = match v[4] {
                "yes" => true,
                "no" => false,
                _ => return Err(BAD),
            };
            let restored = match v[9] {
                "ok" => false,
                "restored" => true,
                _ => return Err(BAD),
            };
            Ok(Some(Done::Applied {
                push_id: v[2].to_owned(),
                existed,
                active,
                added: number(v[5]).ok_or(BAD)?,
                replaced: number(v[6]).ok_or(BAD)?,
                removed: number(v[7]).ok_or(BAD)?,
                kept: number(v[8]).ok_or(BAD)?,
                restored,
            }))
        }
        "failed" | "needs_recovery" => {
            let v = fields(rest, &["code"])?;
            let ok = (1..=64).contains(&v[0].len())
                && v[0]
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_');
            if !ok {
                return Err(BAD);
            }
            Ok(Some(if state == "needs_recovery" {
                Done::NeedsRecovery(v[0].to_owned())
            } else {
                Done::Failed(v[0].to_owned())
            }))
        }
        _ => Err(BAD),
    }
}

#[cfg(test)]
mod tests {
    //! Shapes written from IFACE r0 until the host's fixtures land; then these read the
    //! fixture files as they are (the host speaks first).
    use super::*;

    fn l(s: &str) -> Vec<String> {
        s.lines().map(str::to_owned).collect()
    }
    const SHA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const PID: &str = "0123456789abcdef0123456789abcdef";
    const PLAN: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const NONCE: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";

    /// The host's own put answer (fixtures/site-ops/put-ok.txt, 8cc4dd89cc), read unchanged:
    /// for the sha / size it names it is read; for any other it is not.
    #[test]
    fn the_host_s_put_answer_is_read_as_it_is() {
        let text = include_str!("../../aib-cloud-host/fixtures/site-ops/put-ok.txt");
        let lines = crate::ez2_host::clean(text.as_bytes());
        let sha = "a8d0c34a3ff7ca9e9f7d8de1179d3b10735ad5ec377038b2dd421fec392e8985";
        assert_eq!(
            parse_put(&lines, sha, 12).map(|p| p.put_id),
            Ok("5".repeat(32))
        );
        assert_eq!(parse_put(&lines, sha, 13), Err("put_mismatch"));
        assert_eq!(parse_put(&lines, SHA, 12), Err("put_mismatch"));
    }

    #[test]
    fn lines_aibd_sends() {
        assert_eq!(
            put_line("abcd2345", SHA, 10).as_deref(),
            Some(format!("site-push-put abcd2345 {SHA} 10").as_str())
        );
        assert_eq!(put_line("abcd2345", &SHA[1..], 10), None);
        assert_eq!(put_line("ABCD2345", SHA, 10), None);
        assert_eq!(
            plan_push_line("abcd2345", Kind::Plugin, "hello-ez2", PID).as_deref(),
            Some(format!("site-plan push abcd2345 plugin hello-ez2 {PID}").as_str())
        );
        assert_eq!(plan_push_line("abcd2345", Kind::Plugin, "a b", PID), None);
        assert_eq!(
            plan_push_line("abcd2345", Kind::Plugin, "a", &PID[1..]),
            None
        );
        assert_eq!(
            plan_undo_line("abcd2345", PID).as_deref(),
            Some(format!("site-plan push-undo abcd2345 {PID}").as_str())
        );
        assert_eq!(plan_undo_line("abcd2345", "../x"), None);
        assert_eq!(
            apply_line(PLAN).as_deref(),
            Some(format!("stage-push-apply {{\"plan_id\":\"{PLAN}\"}}").as_str())
        );
        assert_eq!(apply_line("x\"}"), None);
        assert_eq!(Kind::parse("mu-plugin"), None);
        assert_eq!(Kind::parse("plugin"), Some(Kind::Plugin));
    }

    #[test]
    fn put_answer_holds_what_was_sent() {
        let a = l(&format!(
            "put_id {PID}\nsha256 {SHA}\nsize 10\nexpires_at 1765000000\n"
        ));
        assert_eq!(parse_put(&a, SHA, 10).map(|p| p.put_id), Ok(PID.to_owned()));
        assert_eq!(parse_put(&a, SHA, 11), Err("put_mismatch"));
        let other = SHA.replace('a', "b");
        assert_eq!(parse_put(&a, &other, 10), Err("put_mismatch"));
        let swapped = l(&format!(
            "sha256 {SHA}\nput_id {PID}\nsize 10\nexpires_at 1\n"
        ));
        assert_eq!(parse_put(&swapped, SHA, 10), Err(BAD));
        let extra = l(&format!(
            "put_id {PID}\nsha256 {SHA}\nsize 10\nexpires_at 1\nx y\n"
        ));
        assert_eq!(parse_put(&extra, SHA, 10), Err(BAD));
        let lead0 = l(&format!(
            "put_id {PID}\nsha256 {SHA}\nsize 010\nexpires_at 1\n"
        ));
        assert_eq!(parse_put(&lead0, SHA, 10), Err(BAD));
    }

    fn push_plan(site_kind: &str, sign: &str, sha: &str) -> Vec<String> {
        l(&format!(
            "plan_id {PLAN}\nplan_sha256 {PLAN}\ntenant t-andy\nserial 0123456789abcdef\naction push\ntarget abcd2345\nnonce {NONCE}\nexpires_at 1765000600\n\
             domain x.ez2.pm\nsite_kind {site_kind}\nkind plugin\nslug hello-ez2\npkg_sha256 {sha}\npkg_bytes 10\nsign {sign}\n"
        ))
    }
    fn asked_push() -> Asked<'static> {
        Asked::Push {
            site: "abcd2345",
            kind: Kind::Plugin,
            slug: "hello-ez2",
            sha: SHA,
            bytes: 10,
        }
    }

    #[test]
    fn a_stage_unsigned_plan_for_what_was_asked_is_read() {
        let p = parse_plan(&push_plan("stage", "none", SHA), &asked_push()).unwrap();
        assert_eq!(p.plan_id, PLAN);
    }

    /// The host's own push plan (fixtures/site-ops/plan-push.txt, 001c4 68f0e584a2), read
    /// unchanged through `ez2_host::clean`: for what it names it is read; for another package,
    /// slug or site it is not applied.
    #[test]
    fn the_host_s_push_plan_is_read_as_it_is() {
        let text = include_str!("../../aib-cloud-host/fixtures/site-ops/plan-push.txt");
        let lines = crate::ez2_host::clean(text.as_bytes());
        let sha = "a8d0c34a3ff7ca9e9f7d8de1179d3b10735ad5ec377038b2dd421fec392e8985";
        let asked = |site, slug, sha, bytes| Asked::Push {
            site,
            kind: Kind::Plugin,
            slug,
            sha,
            bytes,
        };
        let p = parse_plan(&lines, &asked("cdefghij", "my-shop-tools", sha, 12)).unwrap();
        assert_eq!(p.plan_id, "1".repeat(64));
        assert_eq!(p.domain, "dev.shop.example.com");
        assert_eq!(
            parse_plan(&lines, &asked("cdefghij", "my-shop-tools", sha, 13)),
            Err("plan_mismatch")
        );
        assert_eq!(
            parse_plan(&lines, &asked("cdefghij", "other", sha, 12)),
            Err("plan_mismatch")
        );
        assert_eq!(
            parse_plan(&lines, &asked("zzzzzzzz", "my-shop-tools", sha, 12)),
            Err("plan_mismatch")
        );
    }

    /// The host's own undo plan and push list (fixtures/site-ops/plan-push-undo.txt,
    /// push-list.txt; 001c4 b2042824b1), read unchanged through `ez2_host::clean`.
    #[test]
    fn the_host_s_undo_plan_and_list_are_read_as_they_are() {
        let text = include_str!("../../aib-cloud-host/fixtures/site-ops/plan-push-undo.txt");
        let lines = crate::ez2_host::clean(text.as_bytes());
        let id = "fedcba9876543210fedcba9876543210";
        let asked = |push_id| Asked::Undo {
            site: "cdefghij",
            push_id,
        };
        let p = parse_plan(&lines, &asked(id)).unwrap();
        assert_eq!((p.kind, p.slug.as_str()), (Kind::Plugin, "my-shop-tools"));
        assert_eq!(
            parse_plan(&lines, &asked("0123456789abcdef0123456789abcdef")),
            Err("plan_mismatch")
        );
        let text = include_str!("../../aib-cloud-host/fixtures/site-ops/push-list.txt");
        let rows = parse_list(&crate::ez2_host::clean(text.as_bytes())).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].kind, rows[0].state), (Kind::Theme, "restored"));
        assert_eq!((rows[1].push_id.as_str(), rows[1].state), (id, "applied"));
        assert_eq!(rows[1].at, "20261208t013059z");
    }

    /// The gate's own `site-op-status` answers for the worker's push / push-undo results
    /// (fixtures/site-ops/status-push-*.txt, written by the host's
    /// `answers_are_the_shared_fixtures_aibd_reads`: status() lets the push lines through),
    /// read unchanged through `ez2_host::clean` (aeb5c #944 M: never the result file itself).
    #[test]
    fn the_host_s_push_and_undo_results_are_read_as_they_are() {
        let status =
            |text: &str| parse_status(&crate::ez2_host::clean(text.as_bytes()), "abcdefgh");
        let id = "44444444444444444444444444444444";
        let push = include_str!("../../aib-cloud-host/fixtures/site-ops/status-push-succeeded.txt");
        assert_eq!(
            status(push),
            Ok(Some(Done::Applied {
                push_id: id.into(),
                existed: true,
                active: true,
                added: 1,
                replaced: 1,
                removed: 0,
                kept: 1,
                restored: false,
            }))
        );
        let restored = push.replace("check ok", "check restored");
        assert!(matches!(
            status(&restored),
            Ok(Some(Done::Applied { restored: true, .. }))
        ));
        let undo =
            include_str!("../../aib-cloud-host/fixtures/site-ops/status-push-undo-succeeded.txt");
        assert_eq!(
            status(undo),
            Ok(Some(Done::Undone {
                push_id: id.into(),
                removed: 1,
                put_back: 1,
                reloaded: true,
            }))
        );
        // the fixture puts back as many files as it removes (f081e51685): each is read
        // from its own line (SPK14)
        assert!(matches!(
            status(&undo.replace("files_put_back 1", "files_put_back 2")),
            Ok(Some(Done::Undone {
                removed: 1,
                put_back: 2,
                ..
            }))
        ));
        // the host refused the reload (before A8 it always does): the undo still stands
        assert!(matches!(
            status(&undo.replace("reload ok", "reload not_ready")),
            Ok(Some(Done::Undone {
                reloaded: false,
                ..
            }))
        ));
        assert_eq!(status(&undo.replace("reload ok", "reload maybe")), Err(BAD));
        assert_eq!(status(&undo.replace("reload ok\n", "")), Err(BAD));
        // a person has to look, and the worker's code says why
        let nr = |code: &str| {
            parse_status(
                &l(&format!(
                    "operation 20261201T130000Z-0123abcd needs_recovery\ncode {code}\n"
                )),
                "abcdefgh",
            )
        };
        for code in ["push_restore_failed", "push_undo_extra_files"] {
            assert_eq!(nr(code), Ok(Some(Done::NeedsRecovery(code.into()))));
        }
        // an undo of another site is not this one's
        assert_eq!(
            parse_status(&crate::ez2_host::clean(undo.as_bytes()), "zzzzzzzz"),
            Err(BAD),
            "reason: undo_other_site"
        );
        // an undo is `check undone` only; a push never is
        assert_eq!(status(&undo.replace("check undone", "check ok")), Err(BAD));
        assert_eq!(status(&push.replace("check ok", "check undone")), Err(BAD));
        assert_eq!(
            status(&push.replace("action push", "action push-undo")),
            Err(BAD)
        );
    }

    #[test]
    fn a_live_signed_or_other_plan_is_never_applied() {
        assert_eq!(
            parse_plan(&push_plan("live", "none", SHA), &asked_push()),
            Err("push_live_refused")
        );
        assert_eq!(
            parse_plan(&push_plan("stage", "owner", SHA), &asked_push()),
            Err("plan_not_unsigned")
        );
        let other = SHA.replace('a', "d");
        assert_eq!(
            parse_plan(&push_plan("stage", "none", &other), &asked_push()),
            Err("plan_mismatch")
        );
        let mut short = push_plan("stage", "none", SHA);
        short.remove(12);
        assert_eq!(parse_plan(&short, &asked_push()), Err(BAD));
        let mut swapped = push_plan("stage", "none", SHA);
        swapped.swap(10, 11);
        assert_eq!(parse_plan(&swapped, &asked_push()), Err(BAD));
        let other_site = Asked::Push {
            site: "zzzz2345",
            kind: Kind::Plugin,
            slug: "hello-ez2",
            sha: SHA,
            bytes: 10,
        };
        assert_eq!(
            parse_plan(&push_plan("stage", "none", SHA), &other_site),
            Err("plan_mismatch")
        );
    }

    #[test]
    fn an_undo_plan_names_the_push_asked() {
        let a = l(&format!(
            "plan_id {PLAN}\nplan_sha256 {PLAN}\ntenant t-andy\nserial 0123456789abcdef\naction push-undo\ntarget abcd2345\nnonce {NONCE}\nexpires_at 1765000600\n\
             domain x.ez2.pm\nsite_kind stage\npush_id {PID}\nkind theme\nslug t1\npushed_at 20261208t000000z\nsign none\n"
        ));
        let asked = Asked::Undo {
            site: "abcd2345",
            push_id: PID,
        };
        assert_eq!(parse_plan(&a, &asked).map(|p| p.kind), Ok(Kind::Theme));
        let other = PID.replace('0', "f");
        let asked2 = Asked::Undo {
            site: "abcd2345",
            push_id: &other,
        };
        assert_eq!(parse_plan(&a, &asked2), Err("plan_mismatch"));
    }

    #[test]
    fn list_rows_are_read_whole_or_not_at_all() {
        let a = l(&format!(
            "push {PID} 20261208t000000z plugin hello-ez2 applied\npush {PID} 20261207t230000z theme t1 undone\n"
        ));
        let rows = parse_list(&a).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].state, "undone");
        let nr = l(&format!(
            "push {PID} 20261208t000000z plugin hello-ez2 needs_recovery\n"
        ));
        assert_eq!(parse_list(&nr).map(|r| r[0].state), Ok("needs_recovery"));
        let bad = l(&format!(
            "push {PID} 20261208t000000z plugin hello-ez2 gone\n"
        ));
        assert_eq!(parse_list(&bad), Err(BAD));
        let mu = l(&format!(
            "push {PID} 20261208t000000z mu-plugin x applied\n"
        ));
        assert_eq!(parse_list(&mu), Err(BAD));
        assert_eq!(parse_list(&[]), Ok(vec![]));
        let many: Vec<String> = (0..=LIST_MAX).map(|_| a[0].clone()).collect();
        assert_eq!(parse_list(&many), Err(BAD));
    }

    #[test]
    fn status_reads_running_done_restored_and_failed() {
        let op = "20261208T000000Z-0123abcd";
        assert_eq!(
            parse_status(&l(&format!("operation {op} running\n")), "abcd2345"),
            Ok(None)
        );
        let ok = |check: &str, site: &str| {
            parse_status(
                &l(&format!(
                    "operation {op} succeeded\naction push\nsite_code abcd2345\npush_id {PID}\noverwrite existing\nactive yes\nfiles_added 1\nfiles_replaced 0\nfiles_removed 0\nfiles_kept 3\ncheck {check}\n"
                )),
                site,
            )
        };
        assert!(matches!(
            ok("ok", "abcd2345"),
            Ok(Some(Done::Applied {
                restored: false,
                ..
            }))
        ));
        assert!(matches!(
            ok("restored", "abcd2345"),
            Ok(Some(Done::Applied { restored: true, .. }))
        ));
        assert_eq!(ok("maybe", "abcd2345"), Err(BAD));
        assert_eq!(ok("ok", "zzzz2345"), Err(BAD));
        assert_eq!(
            parse_status(
                &l(&format!("operation {op} failed\ncode push_pkg_bad\n")),
                "abcd2345"
            ),
            Ok(Some(Done::Failed("push_pkg_bad".into())))
        );
        assert_eq!(
            parse_status(
                &l(&format!("operation {op} failed\ncode Push Bad\n")),
                "abcd2345"
            ),
            Err(BAD)
        );
        assert_eq!(
            parse_status(
                &l(&format!("operation {op} needs_recovery\ncode x\n")),
                "abcd2345"
            ),
            Ok(Some(Done::NeedsRecovery("x".into())))
        );
    }
}
