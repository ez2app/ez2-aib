// SPDX-License-Identifier: Apache-2.0
//! `site-plan push <code> <kind> <slug> <put_id>` (IFACE-site-push-host-aibd-001c4-1208 r1 §1,
//! PLAN-site-pv19 r26 §15.2, §16.0): the gate writes a v2 plan for one plugin or theme folder from a
//! staged package onto one of the tenant's **stage** sites.
//!
//! - A v2 plan has a store format of its own (`ez2-site-plan-v2`): v1's `Stored::parse` refuses it,
//!   so `site-apply` (and its worker path) never takes a push; pushes go through
//!   `stage-push-apply` only.
//! - Stage only (r26 §16.0: no push onto a live site): root's one-line file
//!   `/etc/ez2/stage-sites/<code>` (`guard yes` / `guard no`) says a site is a stage site; no file ⇒
//!   `push_live_refused`. The site's domain is never what decides.
//! - `sign none` (D1, owner only): the plan id still covers every line, so what is applied is what
//!   was planned.
//! - The package is the one this owner card put ([`crate::site_push_stage::staged`]): its hash and
//!   size go into the plan; the worker counts them again.

use std::path::Path;

use crate::site_operation_dispatch as d;
use crate::site_push_stage::{self as stage, Stage, Who};

/// Root's stage-site markers (`/etc/ez2/stage-sites/<code>`).
pub const STAGE_SITES: &str = "stage-sites";

/// A v2 plan as the gate stores it. The plan id is the SHA-256 of [`PlanV2::text`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanV2 {
    pub tenant: String,
    pub serial: String,
    pub action: String,
    pub target: String,
    pub nonce: [u8; 32],
    pub issued: u64,
    pub expires: u64,
    /// the action's fixed lines, in [`rest_keys`] order
    pub rest: Vec<(String, String)>,
}

/// The lines after the head, in order, for each v2 action.
pub fn rest_keys(action: &str) -> Option<&'static [&'static str]> {
    match action {
        "push" => Some(&[
            "domain",
            "site_kind",
            "guard",
            "kind",
            "slug",
            "pkg_sha256",
            "pkg_bytes",
            "put_id",
            "sign",
        ]),
        "push-undo" => Some(&[
            "domain",
            "site_kind",
            "guard",
            "push_id",
            "kind",
            "slug",
            "pushed_at",
            "sign",
        ]),
        _ => None,
    }
}

/// The lines after the head the gate answers for an undo (IFACE r1 §1).
pub const PUSH_UNDO_ANSWER: [&str; 7] = [
    "domain",
    "site_kind",
    "push_id",
    "kind",
    "slug",
    "pushed_at",
    "sign",
];

/// Root's push folder under the host state, one folder a site.
pub const PUSHES_DIR: &str = "site-pushes";

/// A site's ledger (root 0644 in root 0755 folders: the gate reads it).
pub fn ledger_path(state: &Path, code: &str) -> std::path::PathBuf {
    state.join(PUSHES_DIR).join(code).join("ledger")
}

/// One ledger line: `push <push_id> <YYYYMMDDtHHMMSSz> <kind> <slug> <state>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub push_id: String,
    pub at: String,
    pub kind: String,
    pub slug: String,
    pub state: String,
}

impl Row {
    pub fn line(&self) -> String {
        format!(
            "push {} {} {} {} {}\n",
            self.push_id, self.at, self.kind, self.slug, self.state
        )
    }
}

fn ledger_time_ok(t: &str) -> bool {
    let b = t.as_bytes();
    b.len() == 16
        && b[8] == b't'
        && b[15] == b'z'
        && b[..8].iter().chain(&b[9..15]).all(u8::is_ascii_digit)
}

/// A ledger line's time as unix seconds.
pub fn ledger_secs(t: &str) -> Option<u64> {
    if !ledger_time_ok(t) {
        return None;
    }
    let iso = format!(
        "{}-{}-{}T{}:{}:{}Z",
        &t[..4],
        &t[4..6],
        &t[6..8],
        &t[9..11],
        &t[11..13],
        &t[13..15]
    );
    aib_cloud::errsum::line_time(&iso)
}

/// Every line of a ledger, or `None` when any line is not one root writes.
pub fn ledger_rows(t: &str) -> Option<Vec<Row>> {
    let mut v = Vec::new();
    for l in t.lines() {
        let [w, id, at, kind, slug, state] = l.split(' ').collect::<Vec<_>>()[..] else {
            return None;
        };
        let row = Row {
            push_id: id.into(),
            at: at.into(),
            kind: kind.into(),
            slug: slug.into(),
            state: state.into(),
        };
        if w != "push"
            || id.len() != 32
            || !id
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            || !ledger_time_ok(at)
            || !matches!(kind, "plugin" | "theme")
            || !aib_cloud_host::site_operation_proof::slug_ok(slug)
            || !matches!(state, "applied" | "restored" | "undone" | "needs_recovery")
            || row.line() != format!("{l}\n")
        {
            return None;
        }
        v.push(row);
    }
    (t.is_empty() || t.ends_with('\n')).then_some(v)
}

/// afb95 M4: a push a person must look at stops every later push and undo of the site, so no
/// one piles up needs_recovery runs (each keeps its folder on the host) before a person has.
pub fn needs_recovery(rows: &[Row]) -> bool {
    rows.iter().any(|r| r.state == "needs_recovery")
}

/// The push whose files are on the site: the last one, not counting those put back by themselves
/// (the site then stands as the push before left it).
pub fn standing(rows: &[Row]) -> Option<&Row> {
    rows.iter().rev().find(|r| r.state != "restored")
}

/// The push an undo may take back: only the site's [`standing`] one, and only while applied.
pub fn undoable<'a>(rows: &'a [Row], push_id: &str) -> Result<&'a Row, &'static str> {
    if !rows.iter().any(|r| r.push_id == push_id) {
        return Err("push_id_unknown");
    }
    match standing(rows) {
        Some(r) if r.push_id == push_id && r.state == "applied" => Ok(r),
        _ => Err("push_not_latest"),
    }
}

/// The lines the gate answers after the eight head lines (the stored `guard` and `put_id` are
/// root's business, not the page's).
pub const PUSH_ANSWER: [&str; 7] = [
    "domain",
    "site_kind",
    "kind",
    "slug",
    "pkg_sha256",
    "pkg_bytes",
    "sign",
];

impl PlanV2 {
    pub fn text(&self) -> String {
        let mut t = format!(
            "ez2-site-plan-v2\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n",
            self.tenant,
            self.serial,
            self.action,
            self.target,
            d::hex(&self.nonce),
            self.issued,
            self.expires
        );
        for (k, v) in &self.rest {
            t.push_str(&format!("{k} {v}\n"));
        }
        t
    }

    pub fn id(&self) -> String {
        use sha2::Digest;
        d::hex(&sha2::Sha256::digest(self.text().as_bytes()))
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.rest
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// Only a text [`PlanV2::text`] would write again, byte for byte.
    pub fn parse(t: &str) -> Option<PlanV2> {
        let l: Vec<&str> = t.strip_suffix('\n')?.split('\n').collect();
        let (head, rest) = l.split_at_checked(8)?;
        let ["ez2-site-plan-v2", tenant, serial, action, target, nonce, issued, expires] = head
        else {
            return None;
        };
        let keys = rest_keys(action)?;
        if rest.len() != keys.len() {
            return None;
        }
        let mut pairs = Vec::new();
        for (line, want) in rest.iter().zip(keys) {
            let (k, v) = line.split_once(' ')?;
            if k != *want || v.is_empty() || v.contains(' ') {
                return None;
            }
            pairs.push((k.to_owned(), v.to_owned()));
        }
        let p = PlanV2 {
            tenant: (*tenant).into(),
            serial: (*serial).into(),
            action: (*action).into(),
            target: (*target).into(),
            nonce: d::unhex32(nonce)?,
            issued: issued.parse().ok()?,
            expires: expires.parse().ok()?,
            rest: pairs,
        };
        (p.text() == t).then_some(p)
    }

    /// The gate's answer: the eight head lines aibd already reads, then [`PUSH_ANSWER`].
    pub fn answer(&self) -> String {
        let id = self.id();
        let mut out = format!(
            "plan_id {id}\nplan_sha256 {id}\ntenant {}\nserial {}\naction {}\ntarget {}\nnonce {}\nexpires_at {}\n",
            self.tenant,
            self.serial,
            self.action,
            self.target,
            d::hex(&self.nonce),
            self.expires
        );
        let keys: &[&str] = if self.action == "push-undo" {
            &PUSH_UNDO_ANSWER
        } else {
            &PUSH_ANSWER
        };
        for k in keys {
            out.push_str(&format!("{k} {}\n", self.get(k).unwrap_or_default()));
        }
        out
    }
}

/// Root's marker for a stage site: `Some(true)` for `guard yes`, `Some(false)` for `guard no`,
/// `None` when there is none (a live site) or it says anything else.
pub fn stage_marker(text: Option<&str>) -> Option<bool> {
    match text? {
        "guard yes\n" => Some(true),
        "guard no\n" => Some(false),
        _ => None,
    }
}

/// What the gate read before planning (all from host files, never the request).
pub struct Facts<'a> {
    /// root's v2 switch is there
    pub open: bool,
    /// the tenant's own sites, code and domain
    pub sites: &'a [(&'a str, &'a str)],
    /// root's marker text for the asked site, read through the host policy reader
    pub marker: Option<&'a str>,
    /// root's push ledger of the asked site, read the same way (`None`: no push yet)
    pub ledger: Option<&'a str>,
}

/// `site-plan push <code> <kind> <slug> <put_id>`.
pub fn plan_push(
    at: d::OpPlace,
    pushes: Stage,
    facts: &Facts,
    who: Who,
    words: [&str; 4],
    now: u64,
) -> Result<String, &'static str> {
    let [code, kind, slug, put_id] = words;
    if !facts.open || !d::store_ok(at) {
        return Err("push_ops_closed");
    }
    let Some((_, domain)) = facts.sites.iter().find(|(c, _)| *c == code) else {
        return Err("site_not_yours");
    };
    let Some(guard) = stage_marker(facts.marker) else {
        return Err("push_live_refused");
    };
    if let Some(t) = facts.ledger {
        if needs_recovery(&ledger_rows(t).ok_or("push_ops_closed")?) {
            return Err("push_needs_recovery");
        }
    }
    if !matches!(kind, "plugin" | "theme") {
        return Err("push_kind_bad");
    }
    if !aib_cloud_host::site_operation_proof::slug_ok(slug) {
        return Err("push_slug_bad");
    }
    let staged = stage::staged(pushes, who, put_id, now).ok_or("push_put_unknown")?;
    if staged.code != code {
        return Err("push_put_unknown");
    }
    let mut nonce = [0u8; 32];
    getrandom::fill(&mut nonce).map_err(|_| "push_ops_closed")?;
    let v = |k: &str, v: &str| (k.to_owned(), v.to_owned());
    let p = PlanV2 {
        tenant: who.tenant.into(),
        serial: who.serial.into(),
        action: "push".into(),
        target: code.into(),
        nonce,
        issued: now,
        expires: now + d::PLAN_SECS,
        rest: vec![
            v("domain", domain),
            v("site_kind", "stage"),
            v("guard", if guard { "yes" } else { "no" }),
            v("kind", kind),
            v("slug", slug),
            v("pkg_sha256", &staged.sha256),
            v("pkg_bytes", &staged.size.to_string()),
            v("put_id", put_id),
            v("sign", "none"),
        ],
    };
    // the plan reads back as itself before it is stored
    if PlanV2::parse(&p.text()).as_ref() != Some(&p) {
        return Err("push_ops_closed");
    }
    d::put_new(&at.store.join("plans"), &p.id(), &p.text()).map_err(|_| "push_ops_closed")?;
    Ok(p.answer())
}

/// `site-plan push-undo <code> <push_id>`: a v2 plan to take back the site's last push, from
/// root's ledger (`ledger`: its text, `None` when the site has none).
pub fn plan_push_undo(
    at: d::OpPlace,
    facts: &Facts,
    who: Who,
    words: [&str; 2],
    ledger: Option<&str>,
    now: u64,
) -> Result<String, &'static str> {
    let [code, push_id] = words;
    if !facts.open || !d::store_ok(at) {
        return Err("push_ops_closed");
    }
    let Some((_, domain)) = facts.sites.iter().find(|(c, _)| *c == code) else {
        return Err("site_not_yours");
    };
    let Some(guard) = stage_marker(facts.marker) else {
        return Err("push_live_refused");
    };
    let rows = ledger_rows(ledger.ok_or("push_id_unknown")?).ok_or("push_ops_closed")?;
    if needs_recovery(&rows) {
        return Err("push_needs_recovery");
    }
    let row = undoable(&rows, push_id)?;
    let mut nonce = [0u8; 32];
    getrandom::fill(&mut nonce).map_err(|_| "push_ops_closed")?;
    let v = |k: &str, v: &str| (k.to_owned(), v.to_owned());
    let p = PlanV2 {
        tenant: who.tenant.into(),
        serial: who.serial.into(),
        action: "push-undo".into(),
        target: code.into(),
        nonce,
        issued: now,
        expires: now + d::PLAN_SECS,
        rest: vec![
            v("domain", domain),
            v("site_kind", "stage"),
            v("guard", if guard { "yes" } else { "no" }),
            v("push_id", &row.push_id),
            v("kind", &row.kind),
            v("slug", &row.slug),
            v("pushed_at", &row.at),
            v("sign", "none"),
        ],
    };
    if PlanV2::parse(&p.text()).as_ref() != Some(&p) {
        return Err("push_ops_closed");
    }
    d::put_new(&at.store.join("plans"), &p.id(), &p.text()).map_err(|_| "push_ops_closed")?;
    Ok(p.answer())
}

/// Pushes one stage site may take in an hour (r26 §15.9 D11 / aibd's 20 an hour; afb95 M2: the
/// host counts too, the 21st is `push_rate_limited`).
pub const PUSHES_PER_HOUR: usize = 20;

/// Only the plan id (IFACE r1 §1: `stage-push-apply {"plan_id"}`; site-apply's shape is not
/// widened).
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct StageApplyWire {
    plan_id: String,
}

/// What the gate reads again at apply time (host files only).
pub struct ApplyFacts<'a> {
    pub open: bool,
    pub sites: &'a [(&'a str, &'a str)],
    /// root's marker text for a site, read through the host policy reader
    pub marker: &'a dyn Fn(&str) -> Option<String>,
    /// root's push ledger of a site ([`ledger_path`]), read the same way
    pub ledger: &'a dyn Fn(&str) -> Option<String>,
}

/// The site's pushes in the last hour, kept in the gate's store (`push-rate/<code>`, one unix
/// time a line); `false` when the hour is full. Counted under the store lock.
fn rate_take(at: d::OpPlace, code: &str, now: u64) -> Result<bool, ()> {
    use std::os::unix::fs::DirBuilderExt;
    let dir = at.store.join("push-rate");
    if std::fs::symlink_metadata(&dir).is_err() {
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&dir)
            .map_err(|_| ())?;
    }
    let file = dir.join(code);
    let kept: Vec<u64> = if std::fs::symlink_metadata(&file).is_ok() {
        d::read_small(&file, at.store_uid, 4096)
            .ok_or(())?
            .lines()
            .map(|l| l.parse::<u64>().map_err(|_| ()))
            .collect::<Result<Vec<_>, ()>>()?
            .into_iter()
            .filter(|t| now.saturating_sub(*t) < 3600)
            .collect()
    } else {
        Vec::new()
    };
    if kept.len() >= PUSHES_PER_HOUR {
        return Ok(false);
    }
    let mut text: String = kept.iter().map(|t| format!("{t}\n")).collect();
    text.push_str(&format!("{now}\n"));
    let tmp = format!(".tmp-{code}");
    let _ = std::fs::remove_file(dir.join(&tmp));
    d::put_new(&dir, &tmp, &text).map_err(|_| ())?;
    std::fs::rename(dir.join(&tmp), &file).map_err(|_| ())?;
    Ok(true)
}

/// `stage-push-apply {"plan_id"}`: a `sign none` v2 plan onto a stage site, with no signature
/// (D1, owner only). Under the store lock: the plan is read back from the store, its hash, owner
/// card, stage marker, package and expiry checked again, the site's hour counted, then the plan is
/// consumed durably and the operation record written before root's worker is started. The same
/// plan again ⇒ the same operation.
pub fn stage_apply(
    at: d::OpPlace,
    pushes: Stage,
    facts: &ApplyFacts,
    who: Who,
    json: &str,
    now: u64,
    worker: &dyn d::Worker,
) -> Result<String, &'static str> {
    use aib_cloud_host::site_operation_replay as replay;
    if !facts.open || !d::store_ok(at) {
        return Err("push_ops_closed");
    }
    if json.len() > 128 || !json.trim_start().starts_with('{') {
        return Err("push_apply_bad");
    }
    let w: StageApplyWire = serde_json::from_str(json).map_err(|_| "push_apply_bad")?;
    if w.plan_id.len() != 64
        || !w
            .plan_id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err("push_apply_bad");
    }
    let _lock = d::StoreLock::take(at).ok_or("push_ops_closed")?;
    let text = d::read_small(&at.store.join("plans").join(&w.plan_id), at.store_uid, 2048)
        .ok_or("push_plan_unknown")?;
    let p = PlanV2::parse(&text).ok_or("push_plan_unknown")?;
    if p.id() != w.plan_id || p.tenant != who.tenant || p.serial != who.serial {
        return Err("push_plan_unknown");
    }
    // afb95 M2 ②: only a plan that asks no signature comes this way
    if p.get("sign") != Some("none") || !matches!(p.action.as_str(), "push" | "push-undo") {
        return Err("push_sign_needed");
    }
    let consumed = at.store.join("consumed");
    if std::fs::symlink_metadata(consumed.join(&w.plan_id)).is_ok() {
        let op = d::new_op_id(now).ok_or("push_ops_closed")?;
        return match replay::consume(&consumed, &w.plan_id, &op) {
            Ok(replay::Consumption::Existing(old)) => Ok(answer_of(at, &p, &w.plan_id, &old, now)),
            _ => Err("push_ops_closed"),
        };
    }
    if now < p.issued || now >= p.expires {
        return Err("push_plan_expired");
    }
    // the site is still this tenant's and still a stage site (afb95 M2 ①)
    if !facts.sites.iter().any(|(c, _)| *c == p.target) {
        return Err("site_not_yours");
    }
    let guard = stage_marker((facts.marker)(&p.target).as_deref()).ok_or("push_live_refused")?;
    if p.get("guard") != Some(if guard { "yes" } else { "no" }) {
        return Err("push_live_refused");
    }
    // afb95 M4: nothing more onto a site a person must look at first
    if let Some(t) = (facts.ledger)(&p.target) {
        if needs_recovery(&ledger_rows(&t).ok_or("push_ops_closed")?) {
            return Err("push_needs_recovery");
        }
    }
    match p.action.as_str() {
        // the package is still this card's, for this site, the same bytes
        "push" => {
            let put_id = p.get("put_id").unwrap_or_default();
            let s = stage::staged(pushes, who, put_id, now).ok_or("push_put_unknown")?;
            if s.code != p.target
                || Some(s.sha256.as_str()) != p.get("pkg_sha256")
                || Some(s.size.to_string().as_str()) != p.get("pkg_bytes")
            {
                return Err("push_put_unknown");
            }
        }
        // the push to take back is still the site's last, still standing, the one planned
        "push-undo" => {
            let text = (facts.ledger)(&p.target).ok_or("push_id_unknown")?;
            let rows = ledger_rows(&text).ok_or("push_ops_closed")?;
            let row = undoable(&rows, p.get("push_id").unwrap_or_default())?;
            if Some(row.kind.as_str()) != p.get("kind")
                || Some(row.slug.as_str()) != p.get("slug")
                || Some(row.at.as_str()) != p.get("pushed_at")
            {
                return Err("push_not_latest");
            }
        }
        _ => return Err("push_sign_needed"),
    }
    if d::busy(at, &p.action, &p.target) {
        return Err("push_site_busy");
    }
    if !rate_take(at, &p.target, now).map_err(|()| "push_ops_closed")? {
        return Err("push_rate_limited");
    }
    let op = d::new_op_id(now).ok_or("push_ops_closed")?;
    match replay::consume(&consumed, &w.plan_id, &op) {
        Ok(replay::Consumption::New) => {}
        Ok(replay::Consumption::Existing(old)) => {
            return Ok(answer_of(at, &p, &w.plan_id, &old, now))
        }
        Err(_) => return Err("push_ops_closed"),
    }
    // consumed and fsynced: from here the answer is always this operation id
    let ops = at.store.join("ops");
    if d::put_new(&ops, &op, &op_text(&p, &w.plan_id, &op)).is_err() || worker.start(&op).is_err() {
        let _ = d::put_new(&ops, &format!("{op}.nostart"), "nostart\n");
        return Ok(format!(
            "operation {op} needs_recovery\ncode worker_not_started\n"
        ));
    }
    Ok(format!("operation {op} queued\n"))
}

/// The operation record, the same four lines as a v1 operation's (root's worker reads it).
fn op_text(p: &PlanV2, plan_id: &str, op: &str) -> String {
    format!("{op}\n{}\n{}\n{plan_id}\n", p.tenant, p.serial)
}

/// A used plan's operation: its record (written now if the gate stopped before it), its state.
fn answer_of(at: d::OpPlace, p: &PlanV2, plan_id: &str, op: &str, now: u64) -> String {
    let ops = at.store.join("ops");
    if std::fs::symlink_metadata(ops.join(op)).is_err() {
        let _ = d::put_new(&ops, op, &op_text(p, plan_id, op));
        let _ = d::put_new(&ops, &format!("{op}.nostart"), "nostart\n");
    }
    let st = d::state_of(at, op, now);
    format!("operation {op} {st}\n{}", d::stop_code(at, op, &st))
}

/// Root's marker file for a site.
pub fn marker_path(etc: &Path, code: &str) -> std::path::PathBuf {
    etc.join(STAGE_SITES).join(code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};

    struct Scratch(std::path::PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn mkdir(p: &Path) {
        std::fs::DirBuilder::new()
            .mode(0o700)
            .recursive(true)
            .create(p)
            .unwrap();
    }

    fn read_policy(p: &Path, _uid: u32, max: usize) -> Option<String> {
        std::fs::read_to_string(p).ok().filter(|t| t.len() <= max)
    }

    const NOW: u64 = 1_796_130_600;
    const CARD: &str = "0123456789abcdef";
    const SITES: [(&str, &str); 2] = [
        ("cdefghij", "dev.shop.example.com"),
        ("klmnopqr", "shop.example.com"),
    ];

    struct Bed {
        _s: Scratch,
        base: std::path::PathBuf,
        uid: u32,
    }

    fn bed() -> Bed {
        let mut r = [0u8; 8];
        getrandom::fill(&mut r).unwrap();
        let base = std::env::temp_dir().join(format!("pushplan-{}", d::hex(&r)));
        for p in [
            "store/plans",
            "store/consumed",
            "store/ops",
            "results",
            "etc",
            "stage",
        ] {
            mkdir(&base.join(p));
        }
        let uid = std::fs::metadata(&base).unwrap().uid();
        Bed {
            _s: Scratch(base.clone()),
            base,
            uid,
        }
    }

    impl Bed {
        fn at(&self) -> d::OpPlace<'_> {
            d::OpPlace {
                store: Box::leak(self.base.join("store").into_boxed_path()),
                results: Box::leak(self.base.join("results").into_boxed_path()),
                etc: Box::leak(self.base.join("etc").into_boxed_path()),
                enabled: Box::leak(self.base.join("etc/on").into_boxed_path()),
                root_uid: self.uid,
                store_uid: self.uid,
                read_policy,
            }
        }

        fn stage(&self) -> Stage<'_> {
            Stage {
                dir: Box::leak(self.base.join("stage").into_boxed_path()),
                uid: self.uid,
            }
        }

        fn put(&self, code: &str, pkg: &[u8]) -> String {
            use sha2::Digest;
            let sha = d::hex(&sha2::Sha256::digest(pkg));
            let a = stage::put(
                self.stage(),
                who(),
                code,
                &sha,
                &pkg.len().to_string(),
                &mut &pkg[..],
                NOW,
            )
            .unwrap();
            a.lines().next().unwrap()["put_id ".len()..].to_owned()
        }
    }

    fn who() -> Who<'static> {
        Who {
            tenant: "acmetrade",
            serial: CARD,
        }
    }

    fn plan(b: &Bed, marker: Option<&str>, words: [&str; 4]) -> Result<String, &'static str> {
        let facts = Facts {
            open: true,
            sites: &SITES,
            marker,
            ledger: None,
        };
        plan_push(b.at(), b.stage(), &facts, who(), words, NOW + 1)
    }

    /// The gate's push plan as aibd reads it (plan id, nonce pinned like the v1 fixtures).
    #[test]
    fn a_push_plan_answers_the_shared_fixture_and_stores_what_it_answers() {
        let b = bed();
        let id = b.put("cdefghij", b"PK\x03\x04 fixture");
        let a = plan(
            &b,
            Some("guard yes\n"),
            ["cdefghij", "plugin", "my-shop-tools", &id],
        )
        .unwrap_or_else(|e| panic!("reason: push_plan_refused {e}"));
        let plan_id = &a.lines().next().unwrap()["plan_id ".len()..];
        let stored = std::fs::read_to_string(b.base.join("store/plans").join(plan_id)).unwrap();
        let p = PlanV2::parse(&stored).expect("reason: stored_plan_unreadable");
        assert_eq!(p.id(), plan_id, "reason: plan_id_not_text_hash");
        assert_eq!(p.get("put_id"), Some(id.as_str()), "reason: plan_put_id");
        assert_eq!(p.get("guard"), Some("yes"));
        let nonce = d::hex(&p.nonce);
        let pinned = a
            .replace(plan_id, &"11".repeat(32))
            .replace(&nonce, &"22".repeat(32));
        assert_eq!(
            pinned,
            include_str!("../fixtures/site-ops/plan-push.txt"),
            "reason: fixture_plan_push"
        );
        // a v1 reader refuses it: site-apply never takes a push
        assert!(
            d::Stored::parse(&stored).is_none(),
            "reason: v1_reads_v2_plan"
        );
    }

    /// afb95 M2 knives on the host: each refusal with its good neighbour.
    #[test]
    fn a_push_is_planned_only_for_an_own_stage_site_and_this_cards_put() {
        let b = bed();
        let id = b.put("cdefghij", b"abc");
        let go = |m: Option<&str>, w: [&str; 4]| plan(&b, m, w);
        let y = Some("guard yes\n");
        assert!(go(y, ["cdefghij", "plugin", "a", &id]).is_ok());
        assert!(go(Some("guard no\n"), ["cdefghij", "theme", "a", &id]).is_ok());
        assert_eq!(
            go(None, ["cdefghij", "plugin", "a", &id]),
            Err("push_live_refused"),
            "reason: push_no_marker"
        );
        assert_eq!(
            go(Some("guard maybe\n"), ["cdefghij", "plugin", "a", &id]),
            Err("push_live_refused"),
            "reason: push_marker_shape"
        );
        assert_eq!(
            go(y, ["stuvwxyz", "plugin", "a", &id]),
            Err("site_not_yours"),
            "reason: push_other_site"
        );
        assert_eq!(
            go(y, ["cdefghij", "mu-plugin", "a", &id]),
            Err("push_kind_bad"),
            "reason: push_kind"
        );
        assert_eq!(
            go(y, ["cdefghij", "plugin", "A", &id]),
            Err("push_slug_bad"),
            "reason: push_slug"
        );
        assert_eq!(
            go(y, ["cdefghij", "plugin", "a", &"0".repeat(32)]),
            Err("push_put_unknown"),
            "reason: push_put_unknown"
        );
        // a package put for another of the tenant's sites is not this site's
        assert_eq!(
            go(y, ["klmnopqr", "plugin", "a", &id]),
            Err("push_put_unknown"),
            "reason: push_put_other_site"
        );
        let facts = Facts {
            open: false,
            sites: &SITES,
            marker: y,
            ledger: None,
        };
        assert_eq!(
            plan_push(
                b.at(),
                b.stage(),
                &facts,
                who(),
                ["cdefghij", "plugin", "a", &id],
                NOW + 1
            ),
            Err("push_ops_closed"),
            "reason: push_plan_closed"
        );
    }

    struct Starts(std::cell::Cell<u32>, bool);
    impl d::Worker for Starts {
        fn start(&self, _: &str) -> Result<(), ()> {
            self.0.set(self.0.get() + 1);
            if self.1 {
                Ok(())
            } else {
                Err(())
            }
        }
    }

    fn marker_yes(_: &str) -> Option<String> {
        Some("guard yes\n".into())
    }

    fn marker_none(_: &str) -> Option<String> {
        None
    }

    fn apply_facts(marker: &dyn Fn(&str) -> Option<String>) -> ApplyFacts<'_> {
        ApplyFacts {
            open: true,
            sites: &SITES,
            marker,
            ledger: &marker_none,
        }
    }

    fn planned(b: &Bed) -> String {
        let id = b.put("cdefghij", b"abc");
        let a = plan(b, Some("guard yes\n"), ["cdefghij", "plugin", "a", &id])
            .unwrap_or_else(|e| panic!("reason: push_plan_refused {e}"));
        a.lines().next().unwrap()["plan_id ".len()..].to_owned()
    }

    fn body(plan_id: &str) -> String {
        format!("{{\"plan_id\":\"{plan_id}\"}}")
    }

    const LIST: &str = include_str!("../fixtures/site-ops/push-list.txt");
    const LAST: &str = "fedcba9876543210fedcba9876543210";
    const EARLIER: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn the_ledger_reads_only_what_root_writes() {
        let rows = ledger_rows(LIST).expect("reason: ledger_fixture");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].push_id, LAST);
        assert_eq!(rows.iter().map(Row::line).collect::<String>(), LIST);
        assert_eq!(ledger_rows(""), Some(vec![]));
        let good =
            "push fedcba9876543210fedcba9876543210 20261208t013059z plugin my-shop-tools applied";
        assert!(ledger_rows(&format!("{good}\n")).is_some());
        for bad in [
            good.to_owned(), // no newline at the end
            good.replace("push ", "pull "),
            good.replace(LAST, &LAST.to_uppercase()),
            good.replace(LAST, &LAST[..31]),
            good.replace("20261208t013059z", "20261208T013059Z"),
            good.replace("20261208t013059z", "2026120xt013059z"),
            good.replace(" plugin ", " mu-plugin "),
            good.replace("my-shop-tools", "../x"),
            good.replace("applied", "done"),
            good.replace(" applied", "  applied"),
            format!("{good} extra"),
        ] {
            let t = if bad == good {
                bad.clone()
            } else {
                format!("{bad}\n")
            };
            assert_eq!(ledger_rows(&t), None, "reason: ledger_strict {bad:?}");
        }
    }

    #[test]
    fn only_the_last_standing_push_can_be_taken_back() {
        let rows = ledger_rows(LIST).unwrap();
        assert_eq!(
            undoable(&rows, LAST).map(|r| r.slug.as_str()),
            Ok("my-shop-tools")
        );
        assert_eq!(
            undoable(&rows, EARLIER),
            Err("push_not_latest"),
            "reason: undo_not_latest"
        );
        assert_eq!(
            undoable(&rows, &"ab".repeat(16)),
            Err("push_id_unknown"),
            "reason: undo_unknown"
        );
        for st in ["restored", "undone", "needs_recovery"] {
            let t = LIST.replace("my-shop-tools applied", &format!("my-shop-tools {st}"));
            let rows = ledger_rows(&t).unwrap();
            assert_eq!(
                undoable(&rows, LAST),
                Err("push_not_latest"),
                "reason: undo_not_standing {st}"
            );
        }
    }

    fn plan_undo(
        b: &Bed,
        marker: Option<&str>,
        ledger: Option<&str>,
        words: [&str; 2],
    ) -> Result<String, &'static str> {
        let facts = Facts {
            open: true,
            sites: &SITES,
            marker,
            ledger,
        };
        plan_push_undo(b.at(), &facts, who(), words, ledger, NOW + 1)
    }

    #[test]
    fn an_undo_plan_answers_the_shared_fixture_and_is_refused_off_the_ledger() {
        let b = bed();
        let y = Some("guard no\n");
        let a = plan_undo(&b, y, Some(LIST), ["cdefghij", LAST])
            .unwrap_or_else(|e| panic!("reason: undo_plan_refused {e}"));
        let plan_id = &a.lines().next().unwrap()["plan_id ".len()..];
        let stored = std::fs::read_to_string(b.base.join("store/plans").join(plan_id)).unwrap();
        let p = PlanV2::parse(&stored).expect("reason: undo_stored_unreadable");
        assert_eq!(p.id(), plan_id);
        assert_eq!(p.get("guard"), Some("no"), "reason: undo_guard_stored");
        let pinned = a
            .replace(plan_id, &"11".repeat(32))
            .replace(&d::hex(&p.nonce), &"22".repeat(32));
        assert_eq!(
            pinned,
            include_str!("../fixtures/site-ops/plan-push-undo.txt"),
            "reason: fixture_plan_push_undo"
        );
        assert!(d::Stored::parse(&stored).is_none());
        assert_eq!(
            plan_undo(&b, y, None, ["cdefghij", LAST]),
            Err("push_id_unknown"),
            "reason: undo_no_ledger"
        );
        assert_eq!(
            plan_undo(&b, y, Some(LIST), ["cdefghij", EARLIER]),
            Err("push_not_latest"),
            "reason: undo_plan_latest"
        );
        assert_eq!(
            plan_undo(&b, None, Some(LIST), ["cdefghij", LAST]),
            Err("push_live_refused"),
            "reason: undo_plan_marker"
        );
        assert_eq!(
            plan_undo(&b, y, Some(LIST), ["stuvwxyz", LAST]),
            Err("site_not_yours"),
            "reason: undo_plan_mine"
        );
        assert_eq!(
            plan_undo(&b, y, Some(&format!("{LIST}junk\n")), ["cdefghij", LAST]),
            Err("push_ops_closed"),
            "reason: undo_plan_bad_ledger"
        );
    }

    #[test]
    fn an_undo_is_applied_only_while_its_push_is_still_the_last() {
        let w = Starts(std::cell::Cell::new(0), true);
        let marker_no = |_: &str| Some("guard no\n".to_owned());
        let list = |_: &str| Some(LIST.to_owned());
        let b = bed();
        let a = plan_undo(&b, Some("guard no\n"), Some(LIST), ["cdefghij", LAST]).unwrap();
        let pid = a.lines().next().unwrap()["plan_id ".len()..].to_owned();
        // another push landed after the plan: refused
        let later = |_: &str| {
            Some(format!(
                "{LIST}push {} 20261208t013059z plugin my-shop-tools applied\n",
                "ab".repeat(16)
            ))
        };
        let f = ApplyFacts {
            open: true,
            sites: &SITES,
            marker: &marker_no,
            ledger: &later,
        };
        assert_eq!(
            stage_apply(b.at(), b.stage(), &f, who(), &body(&pid), NOW + 2, &w),
            Err("push_not_latest"),
            "reason: undo_apply_latest"
        );
        // the same push id, but not the push the plan named (its time differs): refused
        let other = |_: &str| Some(LIST.replace("20261208t013059z", "20261208t013100z"));
        let f = ApplyFacts {
            open: true,
            sites: &SITES,
            marker: &marker_no,
            ledger: &other,
        };
        assert_eq!(
            stage_apply(b.at(), b.stage(), &f, who(), &body(&pid), NOW + 2, &w),
            Err("push_not_latest"),
            "reason: undo_apply_same_row"
        );
        // the ledger gone: refused
        let f = ApplyFacts {
            open: true,
            sites: &SITES,
            marker: &marker_no,
            ledger: &marker_none,
        };
        assert_eq!(
            stage_apply(b.at(), b.stage(), &f, who(), &body(&pid), NOW + 2, &w),
            Err("push_id_unknown"),
            "reason: undo_apply_no_ledger"
        );
        // as planned: queued, the worker started once
        let f = ApplyFacts {
            open: true,
            sites: &SITES,
            marker: &marker_no,
            ledger: &list,
        };
        let a = stage_apply(b.at(), b.stage(), &f, who(), &body(&pid), NOW + 2, &w)
            .unwrap_or_else(|e| panic!("reason: undo_apply_refused {e}"));
        assert!(a.ends_with(" queued\n"), "reason: undo_apply_queued {a}");
        assert_eq!(w.0.get(), 1);
        // and it holds the site like a push does
        assert!(
            d::busy(b.at(), "push", "cdefghij"),
            "reason: undo_holds_site"
        );
    }

    /// afb95 M4, both ways: an older push a person must look at stops every plan and apply of
    /// a push or an undo of the site; the same ledger without it goes on.
    #[test]
    fn a_site_needing_a_person_takes_no_more_push_or_undo() {
        let nr = LIST.replace(" restored\n", " needs_recovery\n");
        assert_ne!(nr, LIST);
        let y = Some("guard yes\n");
        // site-plan push
        let b = bed();
        let id = b.put("cdefghij", b"abc");
        let go = |ledger: Option<&str>| {
            let facts = Facts {
                open: true,
                sites: &SITES,
                marker: y,
                ledger,
            };
            plan_push(
                b.at(),
                b.stage(),
                &facts,
                who(),
                ["cdefghij", "plugin", "a", &id],
                NOW + 1,
            )
        };
        assert_eq!(
            go(Some(&nr)),
            Err("push_needs_recovery"),
            "reason: m4_plan_push"
        );
        assert!(go(Some(LIST)).is_ok(), "reason: m4_plan_push_clean");
        // site-plan push-undo
        let b = bed();
        assert_eq!(
            plan_undo(&b, y, Some(&nr), ["cdefghij", LAST]),
            Err("push_needs_recovery"),
            "reason: m4_plan_undo"
        );
        // stage-push-apply of a push planned before the line turned needs_recovery
        let w = Starts(std::cell::Cell::new(0), true);
        let marker_yes = |_: &str| Some("guard yes\n".to_owned());
        let with_nr = |_: &str| Some(nr.clone());
        let clean = |_: &str| Some(LIST.to_owned());
        let b = bed();
        let pid = planned(&b);
        let f = ApplyFacts {
            open: true,
            sites: &SITES,
            marker: &marker_yes,
            ledger: &with_nr,
        };
        assert_eq!(
            stage_apply(b.at(), b.stage(), &f, who(), &body(&pid), NOW + 2, &w),
            Err("push_needs_recovery"),
            "reason: m4_apply_push"
        );
        assert_eq!(w.0.get(), 0);
        let f = ApplyFacts {
            open: true,
            sites: &SITES,
            marker: &marker_yes,
            ledger: &clean,
        };
        let a = stage_apply(b.at(), b.stage(), &f, who(), &body(&pid), NOW + 2, &w)
            .unwrap_or_else(|e| panic!("reason: m4_apply_clean {e}"));
        assert!(a.ends_with(" queued\n"));
        // stage-push-apply of an undo planned on the clean ledger
        let marker_no = |_: &str| Some("guard no\n".to_owned());
        let b = bed();
        let a = plan_undo(&b, Some("guard no\n"), Some(LIST), ["cdefghij", LAST]).unwrap();
        let pid = a.lines().next().unwrap()["plan_id ".len()..].to_owned();
        let f = ApplyFacts {
            open: true,
            sites: &SITES,
            marker: &marker_no,
            ledger: &with_nr,
        };
        assert_eq!(
            stage_apply(b.at(), b.stage(), &f, who(), &body(&pid), NOW + 2, &w),
            Err("push_needs_recovery"),
            "reason: m4_apply_undo"
        );
    }

    /// One stage push: queued once, the same plan again answers the same operation, the worker is
    /// started once; the record is the four lines root's worker reads.
    #[test]
    fn a_stage_push_is_applied_once_without_a_signature() {
        let b = bed();
        let pid = planned(&b);
        let w = Starts(std::cell::Cell::new(0), true);
        let f = apply_facts(&marker_yes);
        let a = stage_apply(b.at(), b.stage(), &f, who(), &body(&pid), NOW + 2, &w)
            .unwrap_or_else(|e| panic!("reason: stage_apply_refused {e}"));
        let op = a.split(' ').nth(1).unwrap().to_owned();
        assert_eq!(
            a,
            format!("operation {op} queued\n"),
            "reason: stage_apply_answer"
        );
        // the replay answers before anything else is looked at (the first operation is still open)
        let again = stage_apply(b.at(), b.stage(), &f, who(), &body(&pid), NOW + 3, &w)
            .unwrap_or_else(|e| panic!("reason: stage_apply_replay_refused {e}"));
        assert!(
            again.starts_with(&format!("operation {op} ")),
            "reason: stage_apply_replay {again}"
        );
        assert_eq!(w.0.get(), 1, "reason: worker_started_twice");
        let rec = std::fs::read_to_string(b.base.join("store/ops").join(&op)).unwrap();
        assert_eq!(
            rec,
            format!("{op}\nacmetrade\n{CARD}\n{pid}\n"),
            "reason: op_record"
        );
        // the push holds its own site code only (v1's busy reads the v2 plan)
        assert!(
            d::busy(b.at(), "archive", "cdefghij"),
            "reason: push_not_holding_site"
        );
        assert!(
            !d::busy(b.at(), "archive", "klmnopqr"),
            "reason: push_holds_every_site"
        );
        assert!(
            !d::busy(b.at(), "create", "new.example.com"),
            "reason: push_holds_creates"
        );
    }

    /// afb95 M2: each refusal with the same plan going through once the one thing is right.
    #[test]
    fn a_stage_push_is_refused_without_marker_card_time_or_hour() {
        let w = Starts(std::cell::Cell::new(0), true);
        // no marker at apply (it went away after planning) ⇒ refused; with it ⇒ queued
        let b = bed();
        let pid = planned(&b);
        assert_eq!(
            stage_apply(
                b.at(),
                b.stage(),
                &apply_facts(&marker_none),
                who(),
                &body(&pid),
                NOW + 2,
                &w
            ),
            Err("push_live_refused"),
            "reason: apply_no_marker"
        );
        let guard_no = |_: &str| Some("guard no\n".to_owned());
        assert_eq!(
            stage_apply(
                b.at(),
                b.stage(),
                &apply_facts(&guard_no),
                who(),
                &body(&pid),
                NOW + 2,
                &w
            ),
            Err("push_live_refused"),
            "reason: apply_guard_changed"
        );
        let other = Who {
            tenant: "acmetrade",
            serial: "fedcba9876543210",
        };
        assert_eq!(
            stage_apply(
                b.at(),
                b.stage(),
                &apply_facts(&marker_yes),
                other,
                &body(&pid),
                NOW + 2,
                &w
            ),
            Err("push_plan_unknown"),
            "reason: apply_other_card"
        );
        assert_eq!(
            stage_apply(
                b.at(),
                b.stage(),
                &apply_facts(&marker_yes),
                who(),
                &body(&pid),
                NOW + 1 + d::PLAN_SECS,
                &w
            ),
            Err("push_plan_expired"),
            "reason: apply_expired"
        );
        for bad in [
            format!("{{\"plan_id\":\"{pid}\",\"signature\":\"x\"}}"),
            format!("{{\"plan_id\":\"{}\"}}", pid.to_uppercase()),
            "[]".to_owned(),
        ] {
            assert_eq!(
                stage_apply(
                    b.at(),
                    b.stage(),
                    &apply_facts(&marker_yes),
                    who(),
                    &bad,
                    NOW + 2,
                    &w
                ),
                Err("push_apply_bad"),
                "reason: apply_body {bad}"
            );
        }
        assert!(stage_apply(
            b.at(),
            b.stage(),
            &apply_facts(&marker_yes),
            who(),
            &body(&pid),
            NOW + 2,
            &w
        )
        .is_ok());
        // a plan that asks a signature never comes this way
        let b = bed();
        let pid = planned(&b);
        let t = std::fs::read_to_string(b.base.join("store/plans").join(&pid)).unwrap();
        let mut p = PlanV2::parse(&t).unwrap();
        p.rest.iter_mut().for_each(|(k, v)| {
            if k == "sign" {
                *v = "owner".into();
            }
        });
        d::put_new(&b.base.join("store/plans"), &p.id(), &p.text()).unwrap();
        assert_eq!(
            stage_apply(
                b.at(),
                b.stage(),
                &apply_facts(&marker_yes),
                who(),
                &body(&p.id()),
                NOW + 2,
                &w
            ),
            Err("push_sign_needed"),
            "reason: apply_sign_owner"
        );
        assert!(stage_apply(
            b.at(),
            b.stage(),
            &apply_facts(&marker_yes),
            who(),
            &body(&pid),
            NOW + 2,
            &w
        )
        .is_ok());
    }

    /// The site's 21st push in an hour is refused; an hour later the site takes pushes again.
    #[test]
    fn a_stage_site_takes_twenty_pushes_an_hour() {
        let b = bed();
        let rate = b.base.join("store/push-rate");
        mkdir(&rate);
        let lines: String = (0..PUSHES_PER_HOUR as u64)
            .map(|i| format!("{}\n", NOW - 3500 + i))
            .collect();
        d::put_new(&rate, "cdefghij", &lines).unwrap();
        let w = Starts(std::cell::Cell::new(0), true);
        let pid = planned(&b);
        assert_eq!(
            stage_apply(
                b.at(),
                b.stage(),
                &apply_facts(&marker_yes),
                who(),
                &body(&pid),
                NOW + 2,
                &w
            ),
            Err("push_rate_limited"),
            "reason: apply_21st"
        );
        // 100 s later the oldest are past the hour
        assert!(
            stage_apply(
                b.at(),
                b.stage(),
                &apply_facts(&marker_yes),
                who(),
                &body(&pid),
                NOW + 102,
                &w
            )
            .is_ok(),
            "reason: apply_after_hour"
        );
    }

    /// The worker not starting: the answer stops at needs_recovery, the plan stays used.
    #[test]
    fn a_worker_that_does_not_start_is_needs_recovery() {
        let b = bed();
        let pid = planned(&b);
        let w = Starts(std::cell::Cell::new(0), false);
        let a = stage_apply(
            b.at(),
            b.stage(),
            &apply_facts(&marker_yes),
            who(),
            &body(&pid),
            NOW + 2,
            &w,
        )
        .unwrap();
        assert!(
            a.ends_with(" needs_recovery\ncode worker_not_started\n"),
            "reason: apply_nostart {a}"
        );
    }

    #[test]
    fn a_v2_plan_reads_back_only_byte_for_byte() {
        let b = bed();
        let id = b.put("cdefghij", b"abc");
        let a = plan(&b, Some("guard yes\n"), ["cdefghij", "plugin", "a", &id]).unwrap();
        let plan_id = &a.lines().next().unwrap()["plan_id ".len()..];
        let t = std::fs::read_to_string(b.base.join("store/plans").join(plan_id)).unwrap();
        assert!(PlanV2::parse(&t).is_some());
        for (from, to) in [
            ("sign none\n", "sign owner\nx y\n"),
            ("site_kind stage\n", ""),
            ("kind plugin\n", "kind  plugin\n"),
            ("ez2-site-plan-v2\n", "ez2-site-plan-v1\n"),
        ] {
            let bad = t.replacen(from, to, 1);
            assert!(
                PlanV2::parse(&bad).is_none(),
                "reason: v2_parse_loose {from:?}"
            );
        }
    }
}
