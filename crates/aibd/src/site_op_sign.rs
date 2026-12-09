// SPDX-License-Identifier: Apache-2.0
//! G3 (CONTRACT-acmetrade-site-ops-216d5-1201 §managed-host gate, FLOW-andywin-owner-key-c2f0b-1201 G3):
//! the owner's Hello signature over a managed-host site-operation plan, made by aibd.
//!
//! - [`parse_plan`]: the gate's `site-plan` answer (`key value` lines, fixed order), read
//!   strictly. The page never supplies a field: aibd keeps the parsed plan ([`PlanStore`]) and
//!   later signs only what it kept.
//! - [`payload`]: the bytes the gate verifies (`site_operation_proof::signing_payload`):
//!   `ez2-site-op-v1`, tenant, serial code, action, target, plan_sha256, nonce, expires_at,
//!   each followed by LF. [`tests::payload_is_the_gate_s_test_vector`] pins the same vector.
//! - [`hello_reason`]: the Hello window's text, composed here from the plan
//!   (「Ez2:新增 <domain>」 / 「Ez2:停機並封存 <domain>」); nothing from the page.
//! - [`sign`]: an unexpired kept plan whose `plan_sha256` is the one the page confirmed, signed
//!   by a [`Presence`] that really signs (the pair-key: Secure Enclave / Windows Hello), and
//!   checked by it; the answer is the gate's `site-apply` body `{"plan_id","signature"}`.
//!
//! What this module does not do: talk to the gate, choose the act names, keep anything on disk.
//! The act wiring (ez2_host) calls [`parse_plan`] after `site-plan`, [`PlanStore::keep`], and
//! [`PlanStore::take`] + [`sign`] in the confirmed act.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;

use crate::touch::Presence;

/// A remove plan for a site the gate did not read as archived.
pub const NOT_ARCHIVED: &str = "site_op_not_archived";
/// A golive plan for a site the gate did not read as waiting for its DNS.
pub const NOT_WAITING_DNS: &str = "site_op_not_waiting_dns";
/// A create plan's `www_mode` (6770f r0 1.1): a root domain with or without `www.`, or neither.
pub const WWW_MODES: [&str; 3] = ["with_www", "apex_only", "none"];
/// The first line of the signed text; the gate refuses any other.
pub const PREFIX: &str = "ez2-site-op-v1";
/// The gate's longest plan life (`site_operation_proof::MAX_VALIDITY`).
pub const MAX_VALIDITY: u64 = 600;
/// How long the Hello window waits.
pub const HELLO_WAIT: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Create,
    Archive,
    /// Permanently remove an archived site (Andy 12-02 02:09 / 04:37): archived sites only.
    Remove,
    /// Put a custom domain site waiting for its DNS on line (6770f r0 4).
    Golive,
}

impl Action {
    pub fn word(self) -> &'static str {
        match self {
            Action::Create => "create",
            Action::Archive => "archive",
            Action::Remove => "remove",
            Action::Golive => "golive",
        }
    }
}

/// One plan as the gate answered it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteOpPlan {
    pub plan_id: String,
    pub tenant: String,
    pub serial: String,
    pub action: Action,
    /// The domain (create) or the gate's site code (archive).
    pub target: String,
    pub nonce: String,
    pub expires_at: u64,
    /// The site's domain (archive and remove).
    pub domain: Option<String>,
    pub retention_days: Option<u32>,
    /// What the owner sets at their DNS (create, when the gate gave it): shown only, never
    /// signed; the host checks its own registration again before any route.
    pub dns: Option<DnsShown>,
    /// A custom domain create's `www_mode` ([`WWW_MODES`]); signed, as the gate keeps it in the
    /// stored plan the plan id covers (6770f r0 1.2).
    pub www_mode: Option<String>,
}

/// The create plan's DNS lines (CONTRACT 20:55 / 20:57): the A target, the names it is for,
/// and the `_ez2-verify` TXT record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DnsShown {
    pub target: String,
    pub names: Vec<String>,
    pub txt_name: String,
    pub txt_value: String,
}

/// The `_ez2-verify` TXT name of `domain`.
pub fn txt_name_of(domain: &str) -> String {
    format!("_ez2-verify.{domain}")
}

fn dns_shown(target_domain: &str, rest: &[(&str, &str)]) -> Option<DnsShown> {
    let [("dns_target", a), ("dns_names", n), ("verify_txt_name", tn), ("verify_txt_value", tv)] =
        rest
    else {
        return None;
    };
    // the canonical dotted IPv4 only (no leading zeros, no other spelling)
    let ip: std::net::Ipv4Addr = a.parse().ok()?;
    let names: Vec<String> = n.split(',').map(str::to_owned).collect();
    let ok = ip.to_string() == *a
        && !names.is_empty()
        && names.len() <= 4
        && names.iter().all(|d| domain_ok(d))
        && *tn == txt_name_of(target_domain)
        && (16..=128).contains(&tv.len())
        && tv
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    ok.then(|| DnsShown {
        target: (*a).to_owned(),
        names,
        txt_name: (*tn).to_owned(),
        txt_value: (*tv).to_owned(),
    })
}

impl SiteOpPlan {
    /// The domain the owner sees in the window and on the page.
    pub fn shown_domain(&self) -> &str {
        match self.action {
            Action::Create => &self.target,
            Action::Archive | Action::Remove | Action::Golive => {
                self.domain.as_deref().unwrap_or("")
            }
        }
    }
}

fn lower_hex(s: &str, len: usize) -> bool {
    s.len() == len
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub(crate) fn domain_ok(d: &str) -> bool {
    let labels: Vec<&str> = d.split('.').collect();
    !d.is_empty()
        && d.len() <= 253
        && labels.len() >= 2
        && labels.iter().all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}

pub(crate) fn site_code_ok(c: &str) -> bool {
    c.len() == 8
        && c.bytes()
            .all(|b| b.is_ascii_lowercase() || (b'2'..=b'7').contains(&b))
}

fn tenant_ok(t: &str) -> bool {
    !t.is_empty()
        && t.len() <= 32
        && t.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// The gate's `site-plan` answer, strictly: every key once, in the gate's order, each value in
/// its own grammar, `plan_sha256` equal to `plan_id`, archive with its domain and retention,
/// create with no more lines or (a custom domain) `www_mode` then the four DNS lines ([`DnsShown`])
/// all in order, golive with its domain and `state waiting_dns`. Anything else is
/// `site_op_plan_unreadable`.
pub fn parse_plan(text: &str) -> Result<SiteOpPlan, &'static str> {
    const BAD: &str = "site_op_plan_unreadable";
    // lines() would drop a CR before each LF: the gate's text has none
    if text.len() > 2048 || !text.ends_with('\n') || text.contains('\r') {
        return Err(BAD);
    }
    let lines: Vec<(&str, &str)> = text
        .lines()
        .map(|l| l.split_once(' ').ok_or(BAD))
        .collect::<Result<_, _>>()?;
    let head = [
        "plan_id",
        "plan_sha256",
        "tenant",
        "serial",
        "action",
        "target",
        "nonce",
        "expires_at",
    ];
    if lines.len() < head.len() || lines.iter().zip(head).any(|((k, _), want)| *k != want) {
        return Err(BAD);
    }
    let v = |i: usize| lines[i].1;
    let action = match v(4) {
        "create" => Action::Create,
        "archive" => Action::Archive,
        "remove" => Action::Remove,
        "golive" => Action::Golive,
        _ => return Err(BAD),
    };
    let rest: Vec<(&str, &str)> = lines[head.len()..].to_vec();
    let mut www_mode = None;
    let (domain, retention_days, dns) = match (action, rest.as_slice()) {
        (Action::Create, []) => (None, None, None),
        // a custom domain (6770f r0 1.2): www_mode, then the four DNS lines; the names are
        // exactly the target, and its www. too when with_www
        (Action::Create, [("www_mode", m), more @ ..]) => {
            let d = dns_shown(v(5), more).ok_or(BAD)?;
            let mut want = vec![v(5).to_owned()];
            if *m == "with_www" {
                want.push(format!("www.{}", v(5)));
            }
            if !WWW_MODES.contains(m) || d.names != want {
                return Err(BAD);
            }
            www_mode = Some((*m).to_owned());
            (None, None, Some(d))
        }
        (Action::Archive, [("domain", d), ("retention_days", r)]) => {
            let days: u32 = r.parse().map_err(|_| BAD)?;
            if !domain_ok(d) || r.starts_with('0') || days == 0 || days > 3650 {
                return Err(BAD);
            }
            (Some((*d).to_owned()), Some(days), None)
        }
        // remove: the gate's own reading that the site is archived now; anything else is
        // refused here too (a second check after the gate's, never a running site)
        (Action::Remove, [("domain", d), ("state", s)]) => {
            if !domain_ok(d) {
                return Err(BAD);
            }
            if *s != "archived" {
                return Err(NOT_ARCHIVED);
            }
            (Some((*d).to_owned()), None, None)
        }
        // golive: the gate's own reading that the site waits for its DNS (6770f r0 4.1)
        (Action::Golive, [("domain", d), ("state", s)]) => {
            if !domain_ok(d) {
                return Err(BAD);
            }
            if *s != "waiting_dns" {
                return Err(NOT_WAITING_DNS);
            }
            (Some((*d).to_owned()), None, None)
        }
        _ => return Err(BAD),
    };
    let target_ok = match action {
        Action::Create => domain_ok(v(5)),
        Action::Archive | Action::Remove | Action::Golive => site_code_ok(v(5)),
    };
    let expires_at: u64 = v(7).parse().map_err(|_| BAD)?;
    if !lower_hex(v(0), 64)
        || v(1) != v(0)
        || !tenant_ok(v(2))
        || !lower_hex(v(3), 16)
        || !target_ok
        || !lower_hex(v(6), 64)
        || v(7).starts_with('0')
    {
        return Err(BAD);
    }
    Ok(SiteOpPlan {
        plan_id: v(0).to_owned(),
        tenant: v(2).to_owned(),
        serial: v(3).to_owned(),
        action,
        target: v(5).to_owned(),
        nonce: v(6).to_owned(),
        expires_at,
        domain,
        retention_days,
        dns,
        www_mode,
    })
}

/// The bytes the gate verifies; the same text as `site_operation_proof::signing_payload`.
pub fn payload(p: &SiteOpPlan) -> String {
    format!(
        "{PREFIX}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n",
        p.tenant,
        p.serial,
        p.action.word(),
        p.target,
        p.plan_id,
        p.nonce,
        p.expires_at
    )
}

/// The Hello window's text, from the kept plan only.
pub fn hello_reason(p: &SiteOpPlan) -> String {
    match p.action {
        // 6770f r0 1.3: a root with www says where www goes
        Action::Create if p.www_mode.as_deref() == Some("with_www") => {
            format!("Ez2:新增 {d}(www.{d} 轉到這裡)", d = p.shown_domain())
        }
        Action::Create => format!("Ez2:新增 {}", p.shown_domain()),
        Action::Archive => format!("Ez2:停機並封存 {}", p.shown_domain()),
        Action::Remove => format!("Ez2:永久刪除 {}(不可還原)", p.shown_domain()),
        Action::Golive => format!("Ez2:讓 {} 上線(對外公開)", p.shown_domain()),
    }
}

/// The gate's `site-apply` body.
pub fn apply_body(plan_id: &str, der: &[u8]) -> String {
    serde_json::json!({ "plan_id": plan_id, "signature": STANDARD.encode(der) }).to_string()
}

/// A kept plan the page may have signed now: `plan_sha256` is the one the page confirmed, it is
/// not expired (nor longer-lived than the gate allows), and it has a name to show. Every
/// signing path checks this before any window.
pub fn ready(p: &SiteOpPlan, confirmed_sha: &str, now: u64) -> Result<(), &'static str> {
    if confirmed_sha != p.plan_id {
        return Err("site_op_plan_changed");
    }
    if now >= p.expires_at || p.expires_at - now > MAX_VALIDITY {
        return Err("site_op_plan_expired");
    }
    if p.shown_domain().is_empty() {
        return Err("site_op_plan_unreadable");
    }
    Ok(())
}

/// The fingerprint ticket's parameters (their SHA-256 binds the ticket to this plan) and what
/// [`crate::owner_ok::plain_words`] shows: every value comes from the gate's plan.
pub fn window_params(p: &SiteOpPlan) -> Vec<u8> {
    serde_json::json!({
        "action": p.action.word(),
        "domain": p.shown_domain(),
        "target": p.target,
        "tenant": p.tenant,
        "plan": p.plan_id,
        "expires_at": p.expires_at,
        "retention_days": p.retention_days,
        "www_mode": p.www_mode,
    })
    .to_string()
    .into_bytes()
}

/// Sign a kept plan. `confirmed_sha` is what the page confirmed; `now` is Unix seconds. The
/// presence must sign (a gesture alone proves nothing to the gate) and checks the signature
/// against the stored public key before handing it back.
pub fn sign(
    p: &SiteOpPlan,
    confirmed_sha: &str,
    now: u64,
    presence: &dyn Presence,
) -> Result<String, &'static str> {
    ready(p, confirmed_sha, now)?;
    if !presence.signs() {
        return Err("site_op_needs_owner_key");
    }
    let mut der = Vec::new();
    presence.ask_until_keep(
        &hello_reason(p),
        payload(p).as_bytes(),
        HELLO_WAIT,
        &mut der,
    )?;
    if der.is_empty() || !presence.verify(payload(p).as_bytes(), &der) {
        return Err("site_op_bad_signature");
    }
    Ok(apply_body(&p.plan_id, &der))
}

/// Plans aibd got from the gate, per host card, until signed once or expired. The page only
/// names a plan by id; what is signed always comes from here.
#[derive(Default)]
pub struct PlanStore {
    plans: Mutex<HashMap<(String, String), SiteOpPlan>>,
}

impl PlanStore {
    /// At most this many plans are kept (oldest expiry dropped first).
    pub const MAX: usize = 32;

    pub fn keep(&self, host_id: &str, p: SiteOpPlan, now: u64) {
        let Ok(mut m) = self.plans.lock() else { return };
        m.retain(|_, v| v.expires_at > now);
        while m.len() >= Self::MAX {
            let Some(k) = m
                .iter()
                .min_by_key(|(_, v)| v.expires_at)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            m.remove(&k);
        }
        m.insert((host_id.to_owned(), p.plan_id.clone()), p);
    }

    /// The plan without using it up (the first, asking step of the confirmed act).
    pub fn peek(&self, host_id: &str, plan_id: &str, now: u64) -> Option<SiteOpPlan> {
        let m = self.plans.lock().ok()?;
        m.get(&(host_id.to_owned(), plan_id.to_owned()))
            .filter(|p| p.expires_at > now)
            .cloned()
    }

    /// The newest unexpired plan kept for `host_id` that `want` picks (a golive act names its
    /// site by domain, not by plan id).
    pub fn find(
        &self,
        host_id: &str,
        want: impl Fn(&SiteOpPlan) -> bool,
        now: u64,
    ) -> Option<SiteOpPlan> {
        let m = self.plans.lock().ok()?;
        m.iter()
            .filter(|((h, _), p)| h == host_id && p.expires_at > now && want(p))
            .max_by_key(|(_, p)| p.expires_at)
            .map(|(_, p)| p.clone())
    }

    /// The plan, once: a second take of the same id is `None` (the gate also refuses a replay).
    pub fn take(&self, host_id: &str, plan_id: &str, now: u64) -> Option<SiteOpPlan> {
        let mut m = self.plans.lock().ok()?;
        let p = m.remove(&(host_id.to_owned(), plan_id.to_owned()))?;
        (p.expires_at > now).then_some(p)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    const ID: &str = "0303030303030303030303030303030303030303030303030303030303030303";
    const NONCE: &str = "0707070707070707070707070707070707070707070707070707070707070707";

    fn create_text() -> String {
        format!(
            "plan_id {ID}\nplan_sha256 {ID}\ntenant tenant-one\nserial 0123456789abcdef\naction create\ntarget shop.example.com\nnonce {NONCE}\nexpires_at 1600\n"
        )
    }

    /// f163c M1 (12-02): the gate's own plan answers, written by aib-cloud-host's dispatch test
    /// (fixtures/site-ops/README.md), read unchanged; a remove not archived any more is refused.
    #[test]
    fn the_gate_s_own_plan_answers_parse() {
        let create = include_str!("../../aib-cloud-host/fixtures/site-ops/plan-create.txt");
        let archive = include_str!("../../aib-cloud-host/fixtures/site-ops/plan-archive.txt");
        let remove = include_str!("../../aib-cloud-host/fixtures/site-ops/plan-remove.txt");
        let p = parse_plan(create).unwrap();
        assert_eq!(
            (p.action, p.shown_domain(), p.tenant.as_str()),
            (Action::Create, "new.sonar-inc.dev", "acmetrade"),
            "reason: gate_plan_create"
        );
        let p = parse_plan(archive).unwrap();
        assert_eq!(
            (p.action, p.shown_domain(), p.retention_days),
            (Action::Archive, "shop.sonar-inc.dev", Some(30)),
            "reason: gate_plan_archive"
        );
        let p = parse_plan(remove).unwrap();
        assert_eq!(
            (p.action, p.shown_domain(), p.target.as_str(), p.expires_at),
            (
                Action::Remove,
                "shop.sonar-inc.dev",
                "abcdefgh",
                1_796_130_600
            ),
            "reason: gate_plan_remove"
        );
        assert_eq!(
            parse_plan(&remove.replace("state archived\n", "state running\n")),
            Err(NOT_ARCHIVED),
            "reason: gate_plan_remove_running"
        );
    }

    /// f163c M1 for the custom domain: the gate's own with_www plan, through the same clean the
    /// real answer goes through, keeps its TXT value and both names and reads as with_www.
    #[test]
    fn the_gate_s_own_custom_domain_plan_parses() {
        let raw = include_str!("../../aib-cloud-host/fixtures/site-ops/plan-create-own.txt");
        let mut text = crate::ez2_host::clean(raw.as_bytes()).join("\n");
        text.push('\n');
        assert_eq!(text, raw, "reason: clean_keeps_the_plan");
        let p = parse_plan(&text).unwrap();
        let d = p.dns.as_ref().unwrap();
        assert_eq!(
            (
                p.www_mode.as_deref(),
                d.names.join(","),
                d.txt_value.as_str()
            ),
            (
                Some("with_www"),
                "own.example,www.own.example".to_owned(),
                "AbCdEf0123456789_-xyzQ"
            ),
            "reason: gate_plan_create_own"
        );
    }

    /// 08de5 r2: the gate's own go-live plan (site_operation_dispatch golive test), through
    /// clean, signs the bytes the gate's proof checks (site_operation_proof test, same file).
    #[test]
    fn the_gate_s_own_golive_plan_parses_and_signs_its_payload() {
        let raw = include_str!("../../aib-cloud-host/fixtures/site-ops/plan-golive.txt");
        let mut text = crate::ez2_host::clean(raw.as_bytes()).join("\n");
        text.push('\n');
        assert_eq!(text, raw, "reason: clean_keeps_the_golive_plan");
        let p = parse_plan(&text).unwrap();
        assert_eq!(
            (p.action, p.target.as_str(), p.shown_domain()),
            (Action::Golive, "cdefghij", "own.example"),
            "reason: gate_plan_golive"
        );
        assert_eq!(
            payload(&p),
            include_str!("../../aib-cloud-host/fixtures/site-ops/payload-golive.txt"),
            "reason: gate_payload_golive"
        );
        assert_eq!(hello_reason(&p), "Ez2:讓 own.example 上線(對外公開)");
    }

    /// The gate's own fixture (site_operation_proof tests: tenant-one, 0123456789abcdef,
    /// create shop.example.com, plan_sha256 [3; 32], nonce [7; 32], expires 1600), byte for byte.
    #[test]
    fn payload_is_the_gate_s_test_vector() {
        let p = parse_plan(&create_text()).unwrap();
        assert_eq!(
            payload(&p),
            format!("ez2-site-op-v1\ntenant-one\n0123456789abcdef\ncreate\nshop.example.com\n{ID}\n{NONCE}\n1600\n")
        );
        assert_eq!(hello_reason(&p), "Ez2:新增 shop.example.com");
    }

    #[test]
    fn an_archive_plan_names_its_domain() {
        let t = format!(
            "plan_id {ID}\nplan_sha256 {ID}\ntenant acmetrade\nserial 0123456789abcdef\naction archive\ntarget abcdefgh\nnonce {NONCE}\nexpires_at 1600\ndomain lab.sonar-inc.dev\nretention_days 30\n"
        );
        let p = parse_plan(&t).unwrap();
        assert_eq!(p.retention_days, Some(30));
        assert_eq!(hello_reason(&p), "Ez2:停機並封存 lab.sonar-inc.dev");
        assert!(payload(&p).contains("\narchive\nabcdefgh\n"));
    }

    /// Andy 12-02 04:37 / ebab8 04:38 bottom line 1: a remove plan is read only for a site the
    /// gate read as archived; a running (or any other) state is refused here as well.
    #[test]
    fn a_remove_plan_is_for_an_archived_site_only() {
        let head = format!(
            "plan_id {ID}\nplan_sha256 {ID}\ntenant acmetrade\nserial 0123456789abcdef\naction remove\ntarget abcdefgh\nnonce {NONCE}\nexpires_at 1600\n"
        );
        let p = parse_plan(&format!("{head}domain lab.sonar-inc.dev\nstate archived\n")).unwrap();
        assert_eq!(p.action, Action::Remove, "reason: remove_read");
        // the gate's answer is exactly these 10 lines (6770f 4f6cca99f7, site_operation_worker.rs
        // the_gate_plans_no_removal_of_a_site_that_is_not_archived)
        assert_eq!(
            format!("{head}domain lab.sonar-inc.dev\nstate archived\n")
                .lines()
                .count(),
            10,
            "reason: gate_shape_ten_lines"
        );
        assert_eq!(
            p.shown_domain(),
            "lab.sonar-inc.dev",
            "reason: remove_domain"
        );
        assert_eq!(p.retention_days, None, "reason: remove_no_retention");
        assert_eq!(
            hello_reason(&p),
            "Ez2:永久刪除 lab.sonar-inc.dev(不可還原)",
            "reason: remove_hello"
        );
        assert_eq!(
            payload(&p),
            format!("ez2-site-op-v1\nacmetrade\n0123456789abcdef\nremove\nabcdefgh\n{ID}\n{NONCE}\n1600\n"),
            "reason: remove_payload"
        );
        const BAD: &str = "site_op_plan_unreadable";
        for (case, tail, want) in [
            (
                "running",
                "domain lab.sonar-inc.dev\nstate running\n",
                NOT_ARCHIVED,
            ),
            (
                "stopped",
                "domain lab.sonar-inc.dev\nstate stopped\n",
                NOT_ARCHIVED,
            ),
            (
                "capital",
                "domain lab.sonar-inc.dev\nstate Archived\n",
                NOT_ARCHIVED,
            ),
            ("no_state", "domain lab.sonar-inc.dev\n", BAD),
            ("no_lines", "", BAD),
            ("swapped", "state archived\ndomain lab.sonar-inc.dev\n", BAD),
            (
                "extra",
                "domain lab.sonar-inc.dev\nstate archived\nretention_days 30\n",
                BAD,
            ),
            (
                "bad_domain",
                "domain Lab.sonar-inc.dev\nstate archived\n",
                BAD,
            ),
        ] {
            assert_eq!(
                parse_plan(&format!("{head}{tail}")).map(|_| ()),
                Err(want),
                "reason: {case}"
            );
        }
        let by_domain = head.replace("target abcdefgh", "target lab.sonar-inc.dev");
        assert_eq!(
            parse_plan(&format!(
                "{by_domain}domain lab.sonar-inc.dev\nstate archived\n"
            ))
            .map(|_| ()),
            Err(BAD),
            "reason: target_is_a_site_code"
        );
    }

    /// Every way a plan answer can be off is refused (reason: the case name).
    #[test]
    fn a_plan_answer_off_in_any_way_is_refused() {
        let good = create_text();
        let cases: Vec<(&str, String)> = vec![
            ("no_trailing_lf", good.trim_end().to_owned()),
            (
                "sha_differs",
                good.replacen(
                    &format!("plan_sha256 {ID}"),
                    &format!("plan_sha256 {NONCE}"),
                    1,
                ),
            ),
            (
                "order",
                good.replacen(
                    "tenant tenant-one\nserial 0123456789abcdef\n",
                    "serial 0123456789abcdef\ntenant tenant-one\n",
                    1,
                ),
            ),
            ("extra_key", format!("{good}extra x\n")),
            (
                "archive_fields_on_create",
                format!("{good}domain a.example.com\nretention_days 30\n"),
            ),
            (
                "upper_target",
                good.replacen("shop.example.com", "Shop.example.com", 1),
            ),
            (
                "two_words",
                good.replacen("target shop.example.com", "target shop.example.com x", 1),
            ),
            ("short_nonce", good.replacen(NONCE, &NONCE[2..], 1)),
            (
                "short_serial",
                good.replacen("0123456789abcdef", "0123456789abcde", 1),
            ),
            ("tenant_space", good.replacen("tenant-one", "Tenant", 1)),
            ("action", good.replacen("action create", "action remove", 1)),
            (
                "expires_word",
                good.replacen("expires_at 1600", "expires_at soon", 1),
            ),
            ("crlf", good.replace('\n', "\r\n")),
        ];
        for (why, text) in cases {
            assert_eq!(
                parse_plan(&text),
                Err("site_op_plan_unreadable"),
                "reason: {why}"
            );
        }
    }

    /// 6770f r0 1.2: a custom domain's create is www_mode, then the four DNS lines.
    const DNS: &str = "www_mode none\ndns_target 203.0.113.7\ndns_names shop.example.com\nverify_txt_name _ez2-verify.shop.example.com\nverify_txt_value AbCdEf0123456789_-xy\n";

    #[test]
    fn a_create_plan_may_carry_the_four_dns_lines_in_order() {
        let p = parse_plan(&format!("{}{DNS}", create_text())).unwrap();
        assert_eq!(p.www_mode.as_deref(), Some("none"), "reason: www_mode_read");
        assert_eq!(
            p.dns,
            Some(DnsShown {
                target: "203.0.113.7".into(),
                names: vec!["shop.example.com".into()],
                txt_name: "_ez2-verify.shop.example.com".into(),
                txt_value: "AbCdEf0123456789_-xy".into(),
            }),
            "reason: dns_read"
        );
        // shown only: the signed text is the same with or without them
        assert_eq!(
            payload(&p),
            payload(&parse_plan(&create_text()).unwrap()),
            "reason: dns_not_signed"
        );
        let good = format!("{}{DNS}", create_text());
        for (why, text) in [
            (
                "ip_leading_zero",
                good.replacen("203.0.113.7", "203.0.113.07", 1),
            ),
            ("ip_v6", good.replacen("203.0.113.7", "2001:db8::7", 1)),
            (
                "names_upper",
                good.replacen("dns_names shop", "dns_names Shop", 1),
            ),
            (
                "names_empty_item",
                good.replacen(
                    "dns_names shop.example.com",
                    "dns_names shop.example.com,",
                    1,
                ),
            ),
            (
                "txt_other_domain",
                good.replacen("_ez2-verify.shop", "_ez2-verify.other", 1),
            ),
            (
                "txt_short",
                good.replacen("AbCdEf0123456789_-xy", "AbCdEf012345678", 1),
            ),
            (
                "txt_char",
                good.replacen("AbCdEf0123456789_-xy", "AbCdEf0123456789_-x+", 1),
            ),
            (
                "dns_without_www_mode",
                good.replacen("www_mode none\n", "", 1),
            ),
            (
                "www_mode_unknown",
                good.replacen("www_mode none", "www_mode both", 1),
            ),
            (
                "www_mode_after_dns",
                good.replacen("www_mode none\n", "", 1) + "www_mode none\n",
            ),
            (
                "with_www_one_name",
                good.replacen("www_mode none", "www_mode with_www", 1),
            ),
            (
                "none_two_names",
                good.replacen(
                    "dns_names shop.example.com",
                    "dns_names shop.example.com,www.shop.example.com",
                    1,
                ),
            ),
            (
                "names_other_domain",
                good.replacen(
                    "dns_names shop.example.com",
                    "dns_names other.example.com",
                    1,
                ),
            ),
            (
                "three_of_four",
                good.replacen("verify_txt_value AbCdEf0123456789_-xy\n", "", 1),
            ),
            (
                "order",
                good.replacen(
                    "dns_target 203.0.113.7\ndns_names shop.example.com\n",
                    "dns_names shop.example.com\ndns_target 203.0.113.7\n",
                    1,
                ),
            ),
            (
                "on_archive",
                format!(
                    "{}{DNS}",
                    create_text()
                        .replacen(
                            "action create\ntarget shop.example.com",
                            "action archive\ntarget abcdefg2",
                            1
                        )
                        .to_owned()
                        + "domain shop.example.com\nretention_days 30\n"
                ),
            ),
        ] {
            assert_eq!(
                parse_plan(&text),
                Err("site_op_plan_unreadable"),
                "reason: {why}"
            );
        }
    }

    /// 6770f r0 1.1 / 1.3: a root with www names both, apex_only the root alone; the Hello line
    /// says where www goes; www_mode rides in the window's parameters (it is signed by plan id).
    #[test]
    fn a_root_domain_plan_names_www_only_with_www() {
        let with = format!(
            "{}{}",
            create_text(),
            DNS.replacen("www_mode none", "www_mode with_www", 1)
                .replacen(
                    "dns_names shop.example.com",
                    "dns_names shop.example.com,www.shop.example.com",
                    1
                )
        );
        let p = parse_plan(&with).unwrap();
        assert_eq!(
            (p.www_mode.as_deref(), p.dns.as_ref().map(|d| d.names.len())),
            (Some("with_www"), Some(2)),
            "reason: with_www_read"
        );
        assert_eq!(
            hello_reason(&p),
            "Ez2:新增 shop.example.com(www.shop.example.com 轉到這裡)",
            "reason: with_www_hello"
        );
        let w: serde_json::Value = serde_json::from_slice(&window_params(&p)).unwrap();
        assert_eq!(w["www_mode"], "with_www", "reason: with_www_window");
        let apex = format!(
            "{}{}",
            create_text(),
            DNS.replacen("www_mode none", "www_mode apex_only", 1)
        );
        let p = parse_plan(&apex).unwrap();
        assert_eq!(
            p.www_mode.as_deref(),
            Some("apex_only"),
            "reason: apex_read"
        );
        assert_eq!(
            hello_reason(&p),
            "Ez2:新增 shop.example.com",
            "reason: apex_hello"
        );
        assert_eq!(
            parse_plan(&apex.replacen(
                "dns_names shop.example.com",
                "dns_names shop.example.com,www.shop.example.com",
                1
            )),
            Err("site_op_plan_unreadable"),
            "reason: apex_with_www_name"
        );
    }

    /// 6770f r0 4.1: golive names the site by code, its domain and `state waiting_dns`;
    /// another state is refused here too; the Hello line says it goes public.
    #[test]
    fn a_golive_plan_is_a_waiting_site_s_code_and_domain() {
        let text = create_text().replacen(
            "action create\ntarget shop.example.com",
            "action golive\ntarget abcdefg2",
            1,
        ) + "domain own.example\nstate waiting_dns\n";
        let p = parse_plan(&text).unwrap();
        assert_eq!(
            (p.action, p.target.as_str(), p.shown_domain()),
            (Action::Golive, "abcdefg2", "own.example"),
            "reason: golive_read"
        );
        assert_eq!(
            hello_reason(&p),
            "Ez2:讓 own.example 上線(對外公開)",
            "reason: golive_hello"
        );
        assert!(
            payload(&p).contains("\ngolive\nabcdefg2\n"),
            "reason: golive_signed_word"
        );
        assert_eq!(
            parse_plan(&text.replacen("state waiting_dns", "state running", 1)),
            Err(NOT_WAITING_DNS),
            "reason: golive_running"
        );
        for (why, bad) in [
            (
                "golive_domain_target",
                text.replacen("target abcdefg2", "target own.example", 1),
            ),
            (
                "golive_no_state",
                text.replacen("state waiting_dns\n", "", 1),
            ),
            (
                "golive_retention",
                text.replacen("state waiting_dns", "retention_days 30", 1),
            ),
        ] {
            assert_eq!(
                parse_plan(&bad),
                Err("site_op_plan_unreadable"),
                "reason: {why}"
            );
        }
    }

    /// A presence that signs with a fixed answer and checks it as told.
    struct Fake {
        signs: bool,
        sig: Vec<u8>,
        ok: bool,
        asked: Mutex<Vec<(String, Vec<u8>)>>,
    }

    impl Presence for Fake {
        fn ask(&self, _: &str, _: &[u8]) -> Result<(), &'static str> {
            Err("unused")
        }
        fn ask_until(&self, _: &str, _: &[u8], _: Duration) -> Result<(), &'static str> {
            Err("unused")
        }
        fn ask_until_keep(
            &self,
            reason: &str,
            msg: &[u8],
            _: Duration,
            keep: &mut Vec<u8>,
        ) -> Result<(), &'static str> {
            self.asked
                .lock()
                .unwrap()
                .push((reason.to_owned(), msg.to_vec()));
            *keep = self.sig.clone();
            Ok(())
        }
        fn verify(&self, _: &[u8], _: &[u8]) -> bool {
            self.ok
        }
        fn signs(&self) -> bool {
            self.signs
        }
    }

    fn fake(signs: bool, ok: bool) -> Fake {
        Fake {
            signs,
            sig: vec![0x30, 0x06, 1, 2, 3],
            ok,
            asked: Mutex::new(Vec::new()),
        }
    }

    #[test]
    fn signing_asks_with_the_plan_s_own_words_and_bytes() {
        let p = parse_plan(&create_text()).unwrap();
        let f = fake(true, true);
        let body = sign(&p, ID, 1500, &f).unwrap();
        let v: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["plan_id"], ID);
        assert_eq!(v["signature"], STANDARD.encode([0x30, 0x06, 1, 2, 3]));
        assert_eq!(
            v.as_object().unwrap().len(),
            2,
            "only the two fields the gate takes"
        );
        let asked = f.asked.lock().unwrap();
        assert_eq!(asked.len(), 1);
        assert_eq!(asked[0].0, "Ez2:新增 shop.example.com");
        assert_eq!(asked[0].1, payload(&p).into_bytes());
    }

    /// Refusals before any window (reason: the case name).
    #[test]
    fn no_window_for_a_changed_expired_or_unsignable_plan() {
        let p = parse_plan(&create_text()).unwrap();
        for (why, sha, now, signs, want) in [
            ("changed", NONCE, 1500, true, "site_op_plan_changed"),
            ("expired", ID, 1600, true, "site_op_plan_expired"),
            ("too_far", ID, 900, true, "site_op_plan_expired"),
            ("gesture_only", ID, 1500, false, "site_op_needs_owner_key"),
        ] {
            let f = fake(signs, true);
            assert_eq!(sign(&p, sha, now, &f), Err(want), "reason: {why}");
            assert!(
                f.asked.lock().unwrap().is_empty(),
                "reason: {why}: no window"
            );
        }
        let bad = fake(true, false);
        assert_eq!(sign(&p, ID, 1500, &bad), Err("site_op_bad_signature"));
    }

    #[test]
    fn a_kept_plan_is_taken_once_and_only_by_its_card() {
        let s = PlanStore::default();
        let p = parse_plan(&create_text()).unwrap();
        s.keep("h1", p.clone(), 1000);
        assert_eq!(s.take("h2", ID, 1100), None, "reason: other_card");
        assert_eq!(s.take("h1", ID, 1100), Some(p.clone()));
        assert_eq!(s.take("h1", ID, 1100), None, "reason: second_take");
        s.keep("h1", p, 1000);
        assert_eq!(s.take("h1", ID, 1600), None, "reason: expired");
    }
}
