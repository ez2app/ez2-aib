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
        _ => None,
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
        for k in PUSH_ANSWER {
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
            tenant: "jiangneng",
            serial: CARD,
        }
    }

    fn plan(b: &Bed, marker: Option<&str>, words: [&str; 4]) -> Result<String, &'static str> {
        let facts = Facts {
            open: true,
            sites: &SITES,
            marker,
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
