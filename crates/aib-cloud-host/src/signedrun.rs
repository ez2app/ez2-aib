// SPDX-License-Identifier: Apache-2.0
//! Root's side of [`signedplan`]'s actions (DESIGN-gate-signed-ops-001c4-1210 r6 §3): every look at
//! a v3 plan, then one claim, then [`Does::access`]. Whether a person or a computer agrees with the
//! roster, the computer's file and the stopped list is the action's own look, under its lock.
//!
//! [`Signed`] is what the actions take instead of a ticket. Its fields are closed and only
//! [`check`] makes one, so no command line and no file can stand in for the owner's signature, and
//! what was signed for one site cannot be used at another: the action reads the site, the key and
//! the end out of it. Linux host only.

use crate::cardcall::Planned;
use crate::gate::{self, TableRule};
use crate::signedplan::{self, PlanV3};
use crate::site_operation_worker::{self as worker, Does, Done, WorkPlace};
use aib_cloud_host::site_operation_people as people;
use aib_cloud_host::site_operation_proof as proof;

/// A plan whose owner signature root has checked, with what root's own files say of its site.
#[derive(Debug)]
pub struct Signed {
    plan: PlanV3,
    plan_id: String,
    tenant: String,
    sites: Vec<String>,
}

impl Signed {
    pub fn action(&self) -> &str {
        &self.plan.action
    }
    pub fn plan_id(&self) -> &str {
        &self.plan_id
    }
    /// The records' tenant.
    pub fn tenant(&self) -> &str {
        &self.tenant
    }
    /// The host's code of the site; of the first one when the plan names several, empty when it
    /// names none.
    pub fn site(&self) -> &str {
        self.sites.first().map_or("", String::as_str)
    }
    /// The people vouched for, each with the host's code of their site.
    pub fn people(&self) -> Vec<(&str, people::Vouched<'_>)> {
        let sites = self.sites.iter().map(String::as_str);
        sites.zip(self.plan.people()).collect()
    }
    /// One line of the plan, as signed; empty when its action has none.
    pub fn line(&self, key: &str) -> &str {
        self.plan.get(key)
    }
    pub fn domain(&self) -> &str {
        self.plan.get("domain")
    }
    /// Who signed.
    pub fn member(&self) -> &str {
        self.plan.get("member")
    }
    pub fn fingerprint(&self) -> &str {
        self.plan.get("fingerprint")
    }
    pub fn until(&self) -> &str {
        self.plan.get("until")
    }
    pub fn key(&self) -> Option<aib_cloud::sshkey::SshKey> {
        self.plan.key()
    }
    pub fn token_sha256(&self) -> &str {
        self.plan.get("token_sha256")
    }
    /// The WordPress user a login link logs in, as signed.
    pub fn login(&self) -> &str {
        self.plan.get("login")
    }
    /// The card behind it, as it is asked about again once the action holds its lock.
    pub fn card(&self) -> Planned {
        Planned {
            customer: self.plan.tenant.clone(),
            serial: self.plan.serial.clone(),
            // no one site: an owner of the whole customer
            code: (!signedplan::of_all(self.action())).then(|| self.plan.target.clone()),
            signed: true,
            member: Some(self.member().to_owned()),
        }
    }
}

pub fn is_v3(at: &WorkPlace, op: &str) -> bool {
    worker::recorded(at, op).is_ok_and(|(_, _, _, t)| t.starts_with("ez2-site-plan-v3\n"))
}

/// Every look at the plan; nothing is changed. `Err` is the result's code.
pub fn check(at: &WorkPlace, op: &str) -> Result<Signed, &'static str> {
    let (customer, serial, plan_id, text) = worker::recorded(at, op)?;
    let p = PlanV3::parse(&text).ok_or("bad_plan")?;
    if p.id() != plan_id || p.tenant != customer || p.serial != serial {
        return Err("plan_changed");
    }
    let (when, der) = worker::alive(at, op, &plan_id, p.issued, p.expires)?;
    // root's own files from here
    let owner = (at.read_policy)(
        &at.etc.join("owners").join(&customer),
        at.root_uid,
        proof::OWNER_FILE_MAX,
    )
    .ok_or("no_owner")?;
    let people = p.people();
    let plan = p.proof_plan(&people).ok_or("bad_plan")?;
    proof::verify(&plan, &customer, &serial, when, &owner, None, &der).map_err(|_| "forbidden")?;
    if !signedplan::open_for(worker::op_place(at), &customer, &p.action) {
        return Err("not_open_yet");
    }
    let tenant = worker::records_tenant(at, &customer)?;
    let rule = TableRule {
        owner_uid: at.root_uid,
        read_policy: at.read_policy,
    };
    let (mine, _) = gate::own_table(at.tables, &customer, rule).ok_or("no_table")?;
    let mut sites = Vec::new();
    for (code, domain) in p.sites() {
        let row = mine.iter().find(|c| c.code == code).ok_or("forbidden")?;
        // what the person read is the site the code names; a person is stopped all the same, the
        // key says who (§12.3)
        if row.domain != domain && p.action != signedplan::USER_STOP {
            return Err("state_changed");
        }
        // somebody is kept out wherever the site stands; let in only at one that is up
        if !signedplan::closes(&p.action) && row.mark != gate::Mark::Live {
            return Err("state_changed");
        }
        sites.push(row.site.clone());
    }
    Ok(Signed {
        sites,
        plan: p,
        plan_id,
        tenant,
    })
}

/// A v3 operation from its checks to its end, and its action for the result.
pub fn run_v3(at: &WorkPlace, op: &str, does: &mut dyn Does) -> (Done, String) {
    let signed = match check(at, op) {
        Ok(s) => s,
        Err(code) => return (Done::Failed(code), String::new()),
    };
    let card = signed.card();
    does.for_card(&card);
    let claimed = (at.card)(&card).and_then(|()| worker::claim_plan(at.results, signed.plan_id()));
    let done = match claimed {
        Err(code) => Done::Failed(code),
        Ok(()) => does.access(&signed, op),
    };
    (done, signed.action().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::site_operation_dispatch as d;
    use crate::site_operation_worker::tests::{dirs, gate_at, key, tenant, work, write, Starts};
    use std::path::Path;

    const NOW: u64 = crate::site_operation_worker::tests::NOW;
    const KEY: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIAABAgMEBQYHCAkKCwwNDg8QERITFBUWFxgZGhscHR4f";
    const OTHER: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIP8BAgMEBQYHCAkKCwwNDg8QERITFBUWFxgZGhscHR4f";
    /// A key of another kind, whole.
    const SK: &str =
        "sk-ssh-ed25519@openssh.com AAAAGnNrLXNzaC1lZDI1NTE5QG9wZW5zc2guY29tAAAAIAABAgMEBQYHCAkKCwwNDg8QERITFBUWFxgZGhscHR4fAAAABHNzaDo=";

    const U1: &str = "u-00000000000000aa";
    const U2: &str = "u-00000000000000bb";
    const C1: &str = "c-00000000000000aa";
    /// 花店小林
    const NAME: &str = "6Iqx5bqX5bCP5p6X";

    fn fp(b: &str) -> String {
        gate::fingerprint(&gate::b64_decode(b).unwrap())
    }

    fn until() -> String {
        aib_cloud::fresh::utc_stamp(NOW / 60 * 60 + 86_400)
    }

    fn lines(action: &str) -> String {
        match action {
            signedplan::ADD => format!("ssh-key-add abcdefgh {} ssh-ed25519 {KEY}", until()),
            signedplan::REMOVE => format!("ssh-key-remove abcdefgh {}", fp(KEY)),
            signedplan::LOGIN => format!("login-link abcdefgh {} ops", "ab".repeat(32)),
            signedplan::USER_ADD => format!(
                "ssh-user-add abcdefgh {U1} {NAME} {} ssh-ed25519 {KEY}",
                until()
            ),
            signedplan::USER_EXTEND => {
                format!(
                    "ssh-user-extend abcdefgh {U1} {NAME} {} {}",
                    fp(KEY),
                    until()
                )
            }
            signedplan::USER_STOP => {
                format!("ssh-user-stop abcdefgh {U1} {NAME} {}", fp(KEY))
            }
            signedplan::USER_PAUSE | signedplan::USER_RESUME => {
                format!("{action} abcdefgh {U1} {NAME} {}", fp(KEY))
            }
            signedplan::USER_VOUCH => format!(
                "ssh-user-vouch abcdefgh {U1} {NAME} {} abcdefgh {U2} {NAME} {}",
                fp(KEY),
                fp(OTHER)
            ),
            signedplan::COMPUTER_STOP => {
                format!("computer-stop {C1} m-02 {} replaced", until())
            }
            _ => panic!("reason: no_line_for {action}"),
        }
    }

    fn opened(b: &Path, text: &str) {
        std::fs::create_dir_all(b.join("etc/signed-ops")).unwrap();
        write(&b.join("etc/signed-ops/acmetrade"), text);
    }

    fn plan(b: &Path, action: &str) -> Result<String, &'static str> {
        let l = lines(action);
        let w: Vec<&str> = l.split(' ').collect();
        signedplan::plan(gate_at(b), &tenant(), Some("m-01"), &w, NOW).unwrap()
    }

    /// The bytes the owner signs, written out by hand from the answer.
    fn payload(out: &str, prefix: &str) -> String {
        let f = |k: &str| {
            out.lines()
                .find_map(|l| l.strip_prefix(&format!("{k} ")))
                .unwrap_or_default()
                .to_owned()
        };
        let own: String = out.lines().skip(8).map(|l| format!("{l}\n")).collect();
        format!(
            "{prefix}\nacmetrade\n{}\n{}\n{}\n{own}{}\n{}\n{}\n",
            f("serial"),
            f("action"),
            f("target"),
            f("plan_sha256"),
            f("nonce"),
            f("expires_at")
        )
    }

    fn signature(payload: &str) -> Vec<u8> {
        use p256::ecdsa::signature::Signer;
        let s: p256::ecdsa::Signature = key().0.sign(payload.as_bytes());
        s.to_der().as_bytes().to_vec()
    }

    fn id_of(out: &str) -> String {
        out.lines().next().unwrap()["plan_id ".len()..].to_owned()
    }

    fn json(id: &str, der: &[u8]) -> String {
        use base64::Engine;
        let b = base64::engine::general_purpose::STANDARD.encode(der);
        format!(r#"{{"plan_id":"{id}","signature":"{b}"}}"#)
    }

    fn apply(b: &Path, out: &str, prefix: &str) -> d::Answer {
        let j = json(&id_of(out), &signature(&payload(out, prefix)));
        d::apply(gate_at(b), &tenant(), &j, NOW, &Starts)
    }

    const V3: &str = "ez2-site-op-v3";
    const ALL: [&str; 10] = [
        signedplan::ADD,
        signedplan::REMOVE,
        signedplan::LOGIN,
        signedplan::USER_ADD,
        signedplan::USER_EXTEND,
        signedplan::USER_STOP,
        signedplan::USER_PAUSE,
        signedplan::USER_RESUME,
        signedplan::USER_VOUCH,
        signedplan::COMPUTER_STOP,
    ];
    /// Every word root's file may have.
    const OPEN: &str =
        "ssh-key-add\nlogin-link\nssh-user-add\nssh-user-extend\nssh-user-resume\nssh-user-vouch\n";

    fn applied(b: &Path, action: &str) -> String {
        let out = plan(b, action).unwrap();
        let a = apply(b, &out, V3).unwrap();
        assert!(a.ends_with(" queued\n"), "reason: queued {a}");
        a.split(' ').nth(1).unwrap().to_owned()
    }

    /// aibd reads these files: the same lines in the same order, the values pinned there.
    #[test]
    fn the_answers_have_the_lines_of_the_shared_fixtures() {
        let b = dirs();
        opened(&b.0, OPEN);
        let keys = |t: &str| {
            let first = t.lines().map(|l| l.split(' ').next().unwrap().to_owned());
            first.collect::<Vec<_>>()
        };
        for (action, want) in [
            (
                signedplan::USER_ADD,
                include_str!("../fixtures/site-ops/plan-ssh-user-add.txt"),
            ),
            (
                signedplan::USER_EXTEND,
                include_str!("../fixtures/site-ops/plan-ssh-user-extend.txt"),
            ),
            (
                signedplan::USER_STOP,
                include_str!("../fixtures/site-ops/plan-ssh-user-stop.txt"),
            ),
            (
                signedplan::LOGIN,
                include_str!("../fixtures/site-ops/plan-login-link.txt"),
            ),
        ] {
            let out =
                plan(&b.0, action).unwrap_or_else(|e| panic!("reason: plan_of {action}: {e}"));
            assert_eq!(keys(&out), keys(want), "reason: lines_of {action}");
            assert!(want.contains(&format!("\naction {action}\n")));
        }
    }

    #[derive(Default)]
    struct Rec(Vec<String>);
    impl Does for Rec {
        fn access(&mut self, s: &Signed, _: &str) -> Done {
            self.0.push(format!(
                "{} {} {} {} {}",
                s.action(),
                s.tenant(),
                s.site(),
                s.member(),
                s.domain()
            ));
            Done::Succeeded(vec![])
        }
        fn create(&mut self, _: &str, _: &str, _: &str, _: &str) -> Done {
            panic!("reason: another_action")
        }
        fn archive(&mut self, _: &str, _: &str, _: &str, _: &str) -> Done {
            panic!("reason: another_action")
        }
        fn remove(&mut self, _: &str, _: &str, _: &str, _: &str) -> Done {
            panic!("reason: another_action")
        }
    }

    #[test]
    fn each_of_them_is_carried_out_once() {
        for action in ALL {
            let b = dirs();
            opened(&b.0, OPEN);
            let op = applied(&b.0, action);
            let mut does = Rec::default();
            let done = worker::run(&work(&b.0), &op, &mut does).unwrap();
            assert_eq!(done, Done::Succeeded(vec![]), "reason: {action}");
            let (site, domain) = match action {
                signedplan::COMPUTER_STOP => ("", ""),
                _ => ("s-aaaaaa", "shop.example.test"),
            };
            let want = format!("{action} t-zz9zz9 {site} m-01 {domain}");
            assert_eq!(does.0, [want], "reason: {action}");
            // the same plan under another operation id, as the gate's account could write it
            let id = std::fs::read_to_string(b.0.join("store/ops").join(&op)).unwrap();
            let id = id.lines().nth(3).unwrap().to_owned();
            let op2 = format!("{}{}", &op[..17], "00000000");
            let ops = b.0.join("store/ops");
            let rec = std::fs::read_to_string(ops.join(&op)).unwrap();
            std::fs::write(ops.join(&op2), rec.replace(&op, &op2)).unwrap();
            std::fs::copy(
                ops.join(format!("{op}.proof")),
                ops.join(format!("{op2}.proof")),
            )
            .unwrap();
            std::fs::write(b.0.join("store/consumed").join(&id), format!("{op2}\n")).unwrap();
            let again = worker::run(&work(&b.0), &op2, &mut does).unwrap();
            assert_eq!(again, Done::Failed("already_used"), "reason: {action}");
            assert_eq!(does.0.len(), 1, "reason: once {action}");
        }
    }

    /// Neither of the older signatures is one of these, at the gate or at root.
    #[test]
    fn an_older_prefix_signs_none_of_them() {
        for action in ALL {
            let b = dirs();
            opened(&b.0, OPEN);
            for old in ["ez2-site-op-v1", "ez2-site-op-v2"] {
                let out = plan(&b.0, action).unwrap();
                assert_eq!(apply(&b.0, &out, old), Err(()), "reason: {action} {old}");
            }
            // past the gate: its account writes the proof itself
            let out = plan(&b.0, action).unwrap();
            let op = apply(&b.0, &out, V3).unwrap();
            let op = op.split(' ').nth(1).unwrap();
            let der = signature(&payload(&out, "ez2-site-op-v2"));
            let proof = b.0.join("store/ops").join(format!("{op}.proof"));
            std::fs::write(proof, d::proof_text(&id_of(&out), &der)).unwrap();
            assert_eq!(
                check(&work(&b.0), op).err(),
                Some("forbidden"),
                "reason: root {action}"
            );
        }
    }

    /// The gate's account changes one line of the plan and everything that names it: the
    /// signature is of another plan.
    #[test]
    fn every_line_is_what_was_signed() {
        let later = aib_cloud::fresh::utc_stamp(NOW / 60 * 60 + 2 * 86_400);
        let (u, f, o) = (until(), fp(KEY), fp(OTHER));
        let hash = "ab".repeat(32);
        let z = format!("SHA256:{:043}", 0);
        // the second person, whole
        let second = format!(
            "site abcdefgh\ndomain shop.example.test\nuser {U2}\nname {NAME}\nfingerprint {o}\n"
        );
        let changes: [(&str, &[(&str, &str)]); 33] = [
            (signedplan::ADD, &[("\nabcdefgh\n", "\nbcdefghi\n")]),
            (signedplan::ADD, &[("member m-01", "member m-02")]),
            (signedplan::ADD, &[("shop.example.test", "x.example.test")]),
            (signedplan::ADD, &[(&u, &later)]),
            (signedplan::ADD, &[(&f, &o), (KEY, OTHER)]),
            (signedplan::REMOVE, &[(&f, &o)]),
            (signedplan::LOGIN, &[("member m-01", "member m-02")]),
            (signedplan::LOGIN, &[(&hash, &"cd".repeat(32))]),
            (signedplan::LOGIN, &[("\nlogin ops\n", "\nlogin ops2\n")]),
            (signedplan::USER_ADD, &[(U1, U2)]),
            (signedplan::USER_ADD, &[(NAME, "S29iYXlhc2hp")]),
            (signedplan::USER_ADD, &[(&f, &o), (KEY, OTHER)]),
            (signedplan::USER_ADD, &[(&u, &later)]),
            (signedplan::USER_ADD, &[("member m-01", "member m-02")]),
            (
                signedplan::USER_ADD,
                &[("shop.example.test", "x.example.test")],
            ),
            (signedplan::USER_EXTEND, &[(U1, U2)]),
            (signedplan::USER_EXTEND, &[(NAME, "S29iYXlhc2hp")]),
            (signedplan::USER_EXTEND, &[(&f, &o)]),
            (signedplan::USER_EXTEND, &[(&u, &later)]),
            (signedplan::USER_STOP, &[(U1, "-")]),
            (signedplan::USER_STOP, &[(NAME, "-")]),
            (signedplan::USER_STOP, &[(&f, &o)]),
            (signedplan::USER_PAUSE, &[(U1, U2)]),
            (signedplan::USER_PAUSE, &[(&f, &o)]),
            (signedplan::USER_RESUME, &[(U1, U2)]),
            (signedplan::USER_RESUME, &[(&f, &o)]),
            // paused by the signature that was for stopping
            (
                signedplan::USER_STOP,
                &[(signedplan::USER_STOP, signedplan::USER_PAUSE)],
            ),
            (signedplan::USER_VOUCH, &[(&o, &z)]),
            (
                signedplan::USER_VOUCH,
                &[("count 2", "count 1"), (&second, "")],
            ),
            (signedplan::COMPUTER_STOP, &[(C1, "c-00000000000000bb")]),
            (signedplan::COMPUTER_STOP, &[("member m-02", "member m-03")]),
            (signedplan::COMPUTER_STOP, &[(&u, &later)]),
            (signedplan::COMPUTER_STOP, &[("replaced", "lost")]),
        ];
        for (action, change) in changes {
            let b = dirs();
            opened(&b.0, OPEN);
            let op = applied(&b.0, action);
            let s = b.0.join("store");
            let rec = std::fs::read_to_string(s.join("ops").join(&op)).unwrap();
            let id = rec.lines().nth(3).unwrap().to_owned();
            let mut t = std::fs::read_to_string(s.join("plans").join(&id)).unwrap();
            for (a, z) in change {
                assert!(t.contains(a), "reason: in_plan {a}");
                t = t.replace(a, z);
            }
            let new = PlanV3::parse(&t).expect("reason: still_a_plan").id();
            let proof = std::fs::read_to_string(s.join("ops").join(format!("{op}.proof"))).unwrap();
            let put = |p: &str, t: String| std::fs::write(s.join(p), t).unwrap();
            put(&format!("plans/{new}"), t);
            put(&format!("consumed/{new}"), format!("{op}\n"));
            put(&format!("ops/{op}"), rec.replace(&id, &new));
            put(&format!("ops/{op}.proof"), proof.replace(&id, &new));
            assert_eq!(
                check(&work(&b.0), &op).err(),
                Some("forbidden"),
                "reason: {action} {change:?}"
            );
        }
    }

    /// Another key under the signed fingerprint is not a plan at all.
    #[test]
    fn the_key_is_the_one_its_fingerprint_names() {
        let b = dirs();
        opened(&b.0, OPEN);
        for action in [signedplan::ADD, signedplan::USER_ADD] {
            let id = id_of(&plan(&b.0, action).unwrap());
            let t = std::fs::read_to_string(b.0.join("store/plans").join(id)).unwrap();
            assert!(PlanV3::parse(&t).is_some(), "reason: as_written {action}");
            assert!(
                PlanV3::parse(&t.replace(KEY, OTHER)).is_none(),
                "reason: other_key {action}"
            );
            assert!(
                PlanV3::parse(&format!("{t}member m-02\n")).is_none(),
                "reason: one_line_more {action}"
            );
        }
    }

    #[test]
    fn only_keeping_out_is_open_without_the_files() {
        for (text, add, login) in [
            (None, false, false),
            (Some(""), false, false),
            (Some("ssh-key-add"), false, false),
            (Some("ssh-key-add\nrestart\n"), false, false),
            (Some("ssh-key-add\n"), true, false),
            (Some("login-link\n"), false, true),
            (Some("ssh-user-extend\nssh-user-vouch\n"), false, false),
            (Some("ssh-user-resume\n"), false, false),
            // what always is open is no word of the file
            (Some("ssh-user-pause\nssh-key-add\n"), false, false),
            (Some(OPEN), true, true),
        ] {
            let b = dirs();
            if let Some(t) = text {
                opened(&b.0, t);
            }
            let said = |a| plan(&b.0, a).err();
            let want = |open: bool| (!open).then_some("not_open_yet");
            assert_eq!(said(signedplan::ADD), want(add), "reason: add {text:?}");
            assert_eq!(
                said(signedplan::LOGIN),
                want(login),
                "reason: login {text:?}"
            );
            for a in [
                signedplan::USER_ADD,
                signedplan::USER_EXTEND,
                signedplan::USER_RESUME,
                signedplan::USER_VOUCH,
            ] {
                let on = text.is_some_and(|t| t.contains(a));
                assert_eq!(said(a), want(on), "reason: {a} {text:?}");
            }
            for a in CLOSES {
                assert_eq!(said(a), None, "reason: {a} {text:?}");
            }
        }
        // closed between the plan and the worker
        let b = dirs();
        opened(&b.0, "ssh-key-add\n");
        let op = applied(&b.0, signedplan::ADD);
        opened(&b.0, "login-link\n");
        assert_eq!(
            check(&work(&b.0), &op).err(),
            Some("not_open_yet"),
            "reason: root_asks_too"
        );
        // writing closed altogether
        let b = dirs();
        opened(&b.0, "ssh-key-add\nlogin-link\n");
        let add = plan(&b.0, signedplan::ADD).unwrap();
        std::fs::remove_file(b.0.join("etc/site-ops-enabled")).unwrap();
        assert_eq!(apply(&b.0, &add, V3), Err(()), "reason: add_closed");
        assert_eq!(
            plan(&b.0, signedplan::LOGIN).err(),
            Some("ops_closed"),
            "reason: login_closed"
        );
        for a in CLOSES {
            let op = applied(&b.0, a);
            assert!(check(&work(&b.0), &op).is_ok(), "reason: open {a}");
        }
    }

    const CLOSES: [&str; 4] = [
        signedplan::REMOVE,
        signedplan::USER_STOP,
        signedplan::USER_PAUSE,
        signedplan::COMPUTER_STOP,
    ];

    /// The domain is for the person: it must be the one the code names now.
    #[test]
    fn the_domain_is_the_sites() {
        let b = dirs();
        let op = applied(&b.0, signedplan::REMOVE);
        write(
            &b.0.join("etc/customers/acmetrade.list"),
            "ct abcdefgh 115 s-aaaaaa new.example.test\n",
        );
        assert_eq!(
            check(&work(&b.0), &op).err(),
            Some("state_changed"),
            "reason: renamed"
        );
        write(
            &b.0.join("etc/customers/acmetrade.list"),
            "plan 50000000000\n",
        );
        assert_eq!(
            check(&work(&b.0), &op).err(),
            Some("forbidden"),
            "reason: gone"
        );
        // every site of the plan is looked at, and the one action the name does not hold back
        for (action, want) in [
            (signedplan::USER_VOUCH, Some("state_changed")),
            (signedplan::USER_ADD, Some("state_changed")),
            (signedplan::USER_EXTEND, Some("state_changed")),
            (signedplan::USER_PAUSE, Some("state_changed")),
            (signedplan::USER_RESUME, Some("state_changed")),
            (signedplan::USER_STOP, None),
            (signedplan::COMPUTER_STOP, None),
        ] {
            let b = dirs();
            opened(&b.0, OPEN);
            let op = applied(&b.0, action);
            write(
                &b.0.join("etc/customers/acmetrade.list"),
                "ct abcdefgh 115 s-aaaaaa new.example.test\n",
            );
            let got = check(&work(&b.0), &op).err();
            assert_eq!(got, want, "reason: renamed {action}");
        }
    }

    /// The site renamed between the plan and the signature: the person is stopped all the same.
    #[test]
    fn a_new_domain_keeps_nobody_in() {
        for (action, taken) in [
            (signedplan::USER_STOP, true),
            (signedplan::USER_PAUSE, false),
            (signedplan::USER_EXTEND, false),
        ] {
            let b = dirs();
            opened(&b.0, OPEN);
            let out = plan(&b.0, action).unwrap();
            let j = json(&id_of(&out), &signature(&payload(&out, V3)));
            let mut t = tenant();
            t.sites = vec![("abcdefgh", "new.example.test")];
            let a = d::apply(gate_at(&b.0), &t, &j, NOW, &Starts);
            assert_eq!(a.is_ok(), taken, "reason: {action}");
        }
    }

    /// People and computers are an owner's of the whole customer; a key and a login, of the site.
    #[test]
    fn which_card_is_asked_about() {
        for action in ALL {
            let b = dirs();
            opened(&b.0, OPEN);
            let op = applied(&b.0, action);
            let card = check(&work(&b.0), &op).unwrap().card();
            let of_site =
                [signedplan::ADD, signedplan::REMOVE, signedplan::LOGIN].contains(&action);
            assert_eq!(card.code.is_some(), of_site, "reason: {action}");
            assert!(card.signed && card.member.as_deref() == Some("m-01"));
        }
    }

    /// Nobody knows the person's id or name any more, and the page sends what it has.
    #[test]
    fn somebody_is_stopped_by_the_key_alone() {
        let b = dirs();
        let l = format!("ssh-user-stop abcdefgh ? YQpi {}", fp(KEY));
        let w: Vec<&str> = l.split(' ').collect();
        let out = signedplan::plan(gate_at(&b.0), &tenant(), Some("m-01"), &w, NOW);
        let out = out.unwrap().unwrap();
        assert!(out.contains("\nuser -\nname -\nfingerprint SHA256:"));
        let a = apply(&b.0, &out, V3).unwrap();
        let s = check(&work(&b.0), a.split(' ').nth(1).unwrap()).unwrap();
        assert_eq!((s.line("user"), s.fingerprint()), ("-", fp(KEY).as_str()));
    }

    /// Five people, each line as long as it may be, are one plan everybody reads to its end.
    #[test]
    fn five_people_are_one_plan() {
        let b = dirs();
        opened(&b.0, OPEN);
        let name = people::name_signed(&"林".repeat(24)).unwrap();
        let domain = format!("{}.example", "a".repeat(gate::DOMAIN_MAX - 8));
        let mut t = tenant();
        t.sites = vec![("abcdefgh", &domain)];
        write(
            &b.0.join("etc/customers/acmetrade.list"),
            &format!("ct abcdefgh 115 s-aaaaaa {domain}\n"),
        );
        let each = |n: usize| format!(" abcdefgh u-{n:016} {name} SHA256:{n:043}");
        let say = |n: usize| {
            let l = format!("ssh-user-vouch{}", (0..n).map(each).collect::<String>());
            let w: Vec<&str> = l.split(' ').collect();
            signedplan::plan(gate_at(&b.0), &t, Some("m-01"), &w, NOW)
        };
        let out = say(5).unwrap().unwrap();
        let j = json(&id_of(&out), &signature(&payload(&out, V3)));
        let a = d::apply(gate_at(&b.0), &t, &j, NOW, &Starts).unwrap();
        assert!(
            !d::busy(gate_at(&b.0), "archive", "abcdefgh"),
            "reason: holds_nothing"
        );
        let s = check(&work(&b.0), a.split(' ').nth(1).unwrap()).unwrap();
        let who = s.people();
        assert_eq!(who.len(), 5, "reason: everybody");
        for (n, (site, p)) in who.iter().enumerate() {
            assert_eq!((*site, p.domain), ("s-aaaaaa", domain.as_str()));
            assert_eq!(p.person.user, format!("u-{n:016}"), "reason: in_order");
            assert_eq!(p.person.fingerprint, format!("SHA256:{n:043}"));
        }
        for n in [0, 6] {
            assert_eq!(say(n), None, "reason: {n}_people");
        }
        // a count that is not how many there are is no plan
        let text = std::fs::read_to_string(b.0.join("store/plans").join(id_of(&out))).unwrap();
        assert!(PlanV3::parse(&text).is_some(), "reason: as_written");
        for count in ["4", "6", "05"] {
            let other = text.replace("count 5", &format!("count {count}"));
            assert!(PlanV3::parse(&other).is_none(), "reason: count_{count}");
        }
        let other = text.replace("\nabcdefgh\n", "\nbcdefghi\n");
        assert!(PlanV3::parse(&other).is_none(), "reason: the_first_site");
    }

    /// A key is taken away whatever else runs at the site, and one of these waiting holds
    /// nothing else back.
    #[test]
    fn they_hold_no_site_and_wait_for_none() {
        let b = dirs();
        applied(&b.0, signedplan::REMOVE);
        assert!(
            !d::busy(gate_at(&b.0), "archive", "abcdefgh"),
            "reason: holds_nothing"
        );
        applied(&b.0, signedplan::REMOVE);
    }

    #[test]
    fn a_card_stopped_in_the_queue_carries_nothing_out() {
        let b = dirs();
        let op = applied(&b.0, signedplan::REMOVE);
        let mut at = work(&b.0);
        at.card = |c| {
            assert_eq!(c.member.as_deref(), Some("m-01"), "reason: member_asked");
            Err(crate::cardcall::CARD_STOPPED)
        };
        let mut does = Rec::default();
        let done = worker::run(&at, &op, &mut does).unwrap();
        assert_eq!(done, Done::Failed("card_stopped"), "reason: stopped");
        assert!(does.0.is_empty(), "reason: nothing_done");
    }

    #[test]
    fn what_is_not_a_plan() {
        let b = dirs();
        opened(&b.0, OPEN);
        let say = |line: String| {
            let w: Vec<&str> = line.split(' ').collect();
            signedplan::plan(gate_at(&b.0), &tenant(), Some("m-01"), &w, NOW)
        };
        let past = aib_cloud::fresh::utc_stamp(NOW / 60 * 60);
        for (line, code) in [
            (
                format!("ssh-key-add abcdefgh {past} ssh-ed25519 {KEY}"),
                "until_past",
            ),
            (
                format!("ssh-key-add abcdefgh soon ssh-ed25519 {KEY}"),
                "plan_bad",
            ),
            (
                format!("ssh-key-add abcdefgh {} ssh-rsa {KEY}", until()),
                "key_bad",
            ),
            (
                format!("ssh-key-add bcdefghi {} ssh-ed25519 {KEY}", until()),
                "site_not_yours",
            ),
            ("ssh-key-remove abcdefgh SHA256:x".to_owned(), "plan_bad"),
            ("login-link abcdefgh abc ops".to_owned(), "plan_bad"),
            (
                format!("ssh-user-add abcdefgh {U1} {NAME} {past} ssh-ed25519 {KEY}"),
                "until_past",
            ),
            (
                format!(
                    "ssh-user-add abcdefgh - {NAME} {} ssh-ed25519 {KEY}",
                    until()
                ),
                "plan_bad",
            ),
            // another kind of key, whole
            (
                format!("ssh-user-add abcdefgh {U1} {NAME} {} {SK}", until()),
                "key_bad",
            ),
            (
                format!("ssh-user-extend abcdefgh {U1} {NAME} {} {past}", fp(KEY)),
                "until_past",
            ),
            (
                format!("ssh-user-extend abcdefgh - {NAME} {} {}", fp(KEY), until()),
                "plan_bad",
            ),
            (
                format!("ssh-user-pause abcdefgh - {NAME} {}", fp(KEY)),
                "plan_bad",
            ),
            (
                format!("ssh-user-resume abcdefgh {U1} - {}", fp(KEY)),
                "plan_bad",
            ),
            (
                format!("ssh-user-stop bcdefghi {U1} {NAME} {}", fp(KEY)),
                "site_not_yours",
            ),
            (
                format!("ssh-user-stop abcdefgh {U1} {NAME} SHA256:x"),
                "plan_bad",
            ),
            (
                lines(signedplan::USER_VOUCH).replace(
                    " abcdefgh u-00000000000000bb",
                    " bcdefghi u-00000000000000bb",
                ),
                "site_not_yours",
            ),
            (lines(signedplan::USER_VOUCH).replace(U2, U1), "plan_bad"),
            (
                lines(signedplan::COMPUTER_STOP).replace("replaced", "sold"),
                "plan_bad",
            ),
        ] {
            assert_eq!(say(line.clone()), Some(Err(code)), "reason: {line}");
        }
        assert_eq!(
            say("ssh-key-add abcdefgh".to_owned()),
            None,
            "reason: words"
        );
        // root did not say who the card's member is
        let l = lines(signedplan::REMOVE);
        let w: Vec<&str> = l.split(' ').collect();
        assert_eq!(
            signedplan::plan(gate_at(&b.0), &tenant(), None, &w, NOW),
            Some(Err("ops_closed")),
            "reason: no_member"
        );
        assert_eq!(signedplan::member_of("member m-01\n"), Some("m-01"));
        for bad in [
            "",
            "member m-01",
            "member M 1\n",
            "member m-01\nmember m-02\n",
        ] {
            assert_eq!(signedplan::member_of(bad), None, "reason: {bad:?}");
        }
    }

    /// 5b560 12-12: the plan line aibd's login card sends (`login-asks.txt`, written by aibd's own
    /// code in its test) is a plan here: this site, this hash, this login.
    #[test]
    fn the_login_card_s_plan_line_is_a_plan() {
        let b = dirs();
        opened(&b.0, OPEN);
        let asks = include_str!("../fixtures/site-ops/login-asks.txt");
        let line = asks.lines().find_map(|l| l.strip_prefix("site-plan "));
        // this test's customer has the site `abcdefgh`
        let line = line.unwrap().replace("abcd2345", "abcdefgh");
        let w: Vec<&str> = line.split(' ').collect();
        let out = signedplan::plan(gate_at(&b.0), &tenant(), Some("m-01"), &w, NOW);
        let out = out.expect("reason: login_card_plan_not_read").unwrap();
        assert!(
            out.ends_with(&format!("\ntoken_sha256 {}\nlogin {}\n", w[2], w[3])),
            "reason: login_card_plan_not_read {out}"
        );
    }

    /// SPEC-site-login-card r8 §七 (afb95 r4 L2): a login link is exactly four words, the
    /// login a WordPress login's shape; the old form of three words and one more word are no
    /// plan at all.
    #[test]
    fn a_login_link_is_four_words_and_a_login_of_its_shape() {
        let b = dirs();
        opened(&b.0, OPEN);
        let say = |line: String| {
            let w: Vec<&str> = line.split(' ').collect();
            signedplan::plan(gate_at(&b.0), &tenant(), Some("m-01"), &w, NOW)
        };
        let hash = "ab".repeat(32);
        let sixty = "a".repeat(60);
        for login in ["ops", "Ops.Admin@shop-1", "x_y-z", sixty.as_str()] {
            let out = say(format!("login-link abcdefgh {hash} {login}"));
            let out = out.unwrap().expect("reason: a_login_of_its_shape");
            assert!(
                out.ends_with(&format!("\ntoken_sha256 {hash}\nlogin {login}\n")),
                "reason: login_after_hash {out}"
            );
        }
        let sixty_one = "a".repeat(61);
        for login in [sixty_one.as_str(), "a'b", "a/b", "a+b", "a\\b", "\u{e9}"] {
            let line = format!("login-link abcdefgh {hash} {login}");
            assert_eq!(
                say(line),
                Some(Err("login_bad")),
                "reason: login_bad {login}"
            );
        }
        // the hash in its own shape, the login good
        for bad in ["AB".repeat(32), "ab".repeat(31)] {
            let line = format!("login-link abcdefgh {bad} ops");
            assert_eq!(say(line), Some(Err("plan_bad")), "reason: hash_bad {bad}");
        }
        // three words (the old form), five, a login with a blank in it, an empty one
        for line in [
            format!("login-link abcdefgh {hash}"),
            format!("login-link abcdefgh {hash} ops more"),
            format!("login-link abcdefgh {hash} a b"),
            format!("login-link abcdefgh {hash} "),
            "login-link abcdefgh".to_owned(),
        ] {
            let got = say(line.clone());
            let refused = got.is_none() || got == Some(Err("login_bad"));
            assert!(refused, "reason: words {line:?} {got:?}");
        }
        assert_eq!(
            say(format!("login-link abcdefgh {hash}")),
            None,
            "reason: three_words"
        );
        assert_eq!(
            say(format!("login-link abcdefgh {hash} ops more")),
            None,
            "reason: five_words"
        );
        // a stored plan without its login line, or with another shape there, is no plan
        let out = say(format!("login-link abcdefgh {hash} ops"))
            .unwrap()
            .unwrap();
        let t = std::fs::read_to_string(b.0.join("store/plans").join(id_of(&out))).unwrap();
        assert!(PlanV3::parse(&t).is_some(), "reason: as_written");
        let without = t.replace("login ops\n", "");
        assert!(PlanV3::parse(&without).is_none(), "reason: no_login_line");
        let other = t.replace("login ops\n", "login o'ps\n");
        assert!(
            PlanV3::parse(&other).is_none(),
            "reason: login_shape_stored"
        );
        // root reads the login as signed
        let a = apply(&b.0, &out, V3).unwrap();
        let s = check(&work(&b.0), a.split(' ').nth(1).unwrap()).unwrap();
        assert_eq!((s.login(), s.token_sha256()), ("ops", hash.as_str()));
    }

    /// Root's worker hands a login link to the login's own code and the people's actions to
    /// theirs; nothing falls to another action's hand.
    #[test]
    fn each_action_has_its_own_hand_on_the_host() {
        use crate::site_operation_worker::Hand;
        for action in ALL {
            let want = if action == signedplan::LOGIN {
                Hand::Login
            } else {
                Hand::People
            };
            assert_eq!(worker::hand(action), want, "reason: hand {action}");
        }
        for other in ["", "login", "login-link ", "create", "push"] {
            assert_eq!(worker::hand(other), Hand::Unknown, "reason: hand {other:?}");
        }
    }
}
