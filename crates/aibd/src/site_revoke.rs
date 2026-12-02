//! n=62: taking the partner key back from a registered site container (`source` = `site`, reached
//! through its host's `aibhop`), from the built-in page (DESIGN-site-host-revoke-c2f0b-1129 r4,
//! 3e53b PRE-READ-site-host-revoke-3e53b-1129).
//!
//! The owner's login never reaches such a container (it sits on the host's private network) and
//! its root is only reached by a sign sheet, so the partner account takes its own line away, over
//! the very path a seat's `host_exec` uses ([`crate::host_jump`]). Everything that account answers
//! is its own word (its shell start files run first, and an AI seat has had its shell), so the
//! revoke is judged only by what the ssh client itself prints before anything runs remotely
//! (`-v`, measured on OpenSSH 9.9p2 and 10.3p1, MEASURE-ssh-v-twohop-*-1129):
//!
//! - `Authenticated to <container> (via proxy) using "publickey".` — the key opened the container;
//! - `Authenticated to <host> ([<host>]:<port>) using "publickey".` — the jump was passed.
//!
//! The order (r4): a control run of a fixed `true` must show the container line (else this ssh's
//! words are not known and nothing is touched); then the removal; then the same `true` again,
//! which must show the jump line and not the container line. Only then are the rows removed.
//!
//! What it proves is that this key no longer opens this container. It does not prove the
//! container clean (what the account did meanwhile is out of sight), and the host's `aibhop` line
//! (`command="/bin/false"`, unremovable by the key itself) stays until the site is removed.

use aib_store::managed_test::ManagedHost;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

/// A run of one step: the seconds it may take.
pub const STEP_TIMEOUT_S: u64 = 60;

/// The owner is asked under the page removal's operation (`managed_host_web::OP_REMOVE`, the
/// same top line and idle rule); written as a constant of this file, the way owner_ok's scan
/// of every ask reads it (5d33a N2), and held equal to that one by a test.
const OP_REMOVE: &str = "host.partner_remove";

/// Whether `row` is one this path takes back (and the trusted-machine path never does).
pub fn is_site_row(row: &ManagedHost) -> bool {
    row.source == crate::site_register::SOURCE
}

/// What a take-back needs, all read before the owner is asked (step 0: nothing is connected).
#[derive(Debug, Clone)]
pub struct Plan {
    pub target: ManagedHost,
    pub hop: ManagedHost,
    pub hop_user: String,
    pub t_ip: IpAddr,
    pub h_ip: IpAddr,
    /// The partner public line (`ssh-ed25519 <b64> aib-partner`), read, never made.
    pub partner_public: String,
    /// Its base64 field, the one word the removal matches.
    pub b64: String,
    pub key: PathBuf,
}

/// When [`plan`] is read: before the window (a run going on it refuses), or with the ticket back
/// (3e53b REVIEW-siterevoke L1: a run started while the owner was asked is stopped, not a reason
/// to throw the ticket away).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    BeforeWindow,
    Approved,
}

/// Step 0 (3e53b: what would fail anyway is refused before the window): the row, its jump, both
/// pinned host keys, both addresses and the partner key, read now; and, before the window, no
/// run going on it.
pub fn plan(
    db: &aib_store::MessageDb,
    data: &Path,
    own: &[IpAddr],
    id: &str,
    when: When,
) -> Result<Plan, &'static str> {
    let target = db
        .managed_host_get(id)
        .map_err(|_| "store")?
        .ok_or("host_unknown")?;
    if !is_site_row(&target) || !crate::managed_test::handoff_target(&target.kind) {
        return Err("host_unknown");
    }
    let (Some(via), Some(hop_user)) = (target.via.clone(), target.hop_user.clone()) else {
        return Err("site_no_jump");
    };
    let hop = db
        .managed_host_get(&via)
        .map_err(|_| "store")?
        .ok_or("site_no_jump")?;
    if hop.kind != "server" {
        return Err("site_no_jump");
    }
    for k in [&target.hostkey, &hop.hostkey] {
        if crate::test_host_add::fingerprint(k).is_none() {
            return Err("host_key_unpinned");
        }
    }
    let t_ip = crate::host_exec::address(&target, own)?;
    let h_ip = crate::host_exec::address(&hop, own)?;
    let key = crate::managed_test::key_for_kind(data, &target.kind).ok_or("host_unknown")?;
    let partner_public = crate::managed_test::partner_public_now(data)?;
    let b64 = partner_public
        .split(' ')
        .nth(1)
        .filter(|b| crate::managed_test::valid_b64_key(b))
        .ok_or("bad_public_key")?
        .to_owned();
    if when == When::BeforeWindow && crate::host_exec::running_on(&target.id) > 0 {
        return Err("host_busy");
    }
    Ok(Plan {
        target,
        hop,
        hop_user,
        t_ip,
        h_ip,
        partner_public,
        b64,
        key,
    })
}

/// The window's words: the container, its jump and the key, each pinned (the ticket binds them).
pub fn ask(plan: &Plan, by: String) -> crate::owner_ok::Ask {
    let fp = crate::test_host_add::fingerprint;
    let t = &plan.target;
    let params = serde_json::json!({
        "name": t.name, "hostname": t.addr, "port": t.port, "user": t.user,
        "hostkey": t.hostkey, "fingerprint": fp(&t.hostkey).unwrap_or_default(),
        "via": plan.hop.name, "via_hostname": plan.hop.addr, "via_port": plan.hop.port,
        "via_user": plan.hop_user, "via_fingerprint": fp(&plan.hop.hostkey).unwrap_or_default(),
        "partner_fingerprint": fp(&plan.partner_public).unwrap_or_default(),
        "path": "hop",
    });
    crate::owner_ok::Ask {
        category: aib_approve::category::Category::Command,
        operation: OP_REMOVE,
        resource: format!("{}@{}:{} via {}", t.user, t.addr, t.port, plan.hop.name),
        params: serde_json::to_vec(&params).unwrap_or_default(),
        by,
    }
}

/// The removal, as the partner account's shell runs it: every line of both files sshd reads
/// (measured: `authorized_keys authorized_keys2`) that has a field, split on blanks and
/// tabs, equal to the key's base64 is dropped (3e53b L4: the type word and the options are not
/// matched, so `ssh-ed25519<tab><b64>` or extra blanks are dropped too; more may go, never less).
/// `b64` is checked by [`plan`] (base64 letters only) and quoted besides.
pub fn remove_script(b64: &str) -> Option<String> {
    if !crate::managed_test::valid_b64_key(b64) {
        return None;
    }
    Some(format!(
        r#"K='{b64}'
for F in "$HOME/.ssh/authorized_keys" "$HOME/.ssh/authorized_keys2"; do
  [ -f "$F" ] || continue
  T="$F.aib.$$"
  awk -v k="$K" '{{for(i=1;i<=NF;i++) if($i==k) next; print}}' "$F" > "$T" || {{ rm -f "$T"; exit 4; }}
  chmod 600 "$T" && mv "$T" "$F" || {{ rm -f "$T"; exit 4; }}
  echo "LEFT $(grep -c . "$F")"
done"#
    ))
}

/// What one step's client lines said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seen {
    /// The container line: the key opened it.
    Open,
    /// The jump line and not the container line: the jump let it by, the container did not.
    Shut,
    /// Neither: the jump was not passed (or this ssh words it otherwise); nothing can be said.
    Neither,
}

/// [`Seen`] from a step's stderr: whole lines, trimmed, against the two lines made from the rows'
/// own addresses (never read from the output).
pub fn seen(stderr: &str, t_ip: IpAddr, h_ip: IpAddr, h_port: u16) -> Seen {
    let open = format!("Authenticated to {t_ip} (via proxy) using \"publickey\".");
    let jump = format!("Authenticated to {h_ip} ([{h_ip}]:{h_port}) using \"publickey\".");
    let mut hop = false;
    for l in stderr.lines().map(str::trim) {
        if l == open {
            return Seen::Open;
        }
        hop |= l == jump;
    }
    if hop {
        Seen::Shut
    } else {
        Seen::Neither
    }
}

/// One step as it ran: its stderr (kept inside aibd only) and its stdout.
pub struct StepOut {
    pub stderr: String,
    pub stdout: String,
}

/// A step's name and when it ran (3e53b N2: the login records a revoke leaves are matched to it).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Step {
    pub step: &'static str,
    pub at: i64,
}

/// A take-back that held: the steps' times and what the account said is left (its own word).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    pub steps: Vec<Step>,
    pub account_said: Vec<String>,
}

/// A take-back that did not hold: why, and the steps that were started (3e53b L2: an attempt is
/// on record whatever came of it; the host keeps its login records of it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failed {
    pub why: &'static str,
    pub steps: Vec<Step>,
}

/// Steps 2.5–4 with `run` doing each step (a test gives its own): control, removal, verify.
/// A failure names what happened; only [`Held`] lets the rows go.
pub fn carry_out(
    plan: &Plan,
    run: &mut dyn FnMut(&str) -> Result<StepOut, &'static str>,
    now: &dyn Fn() -> i64,
) -> Result<Held, Failed> {
    let mut steps = Vec::new();
    match steps_of(plan, run, now, &mut steps) {
        Ok(account_said) => Ok(Held {
            steps,
            account_said,
        }),
        Err(why) => Err(Failed { why, steps }),
    }
}

fn steps_of(
    plan: &Plan,
    run: &mut dyn FnMut(&str) -> Result<StepOut, &'static str>,
    now: &dyn Fn() -> i64,
    steps: &mut Vec<Step>,
) -> Result<Vec<String>, &'static str> {
    let look = |o: &StepOut| seen(&o.stderr, plan.t_ip, plan.h_ip, plan.hop.port);
    let script = remove_script(&plan.b64).ok_or("bad_public_key")?;
    steps.push(Step {
        step: "control",
        at: now(),
    });
    match look(&run("true")?) {
        Seen::Open => {}
        // r4: shut already, or this ssh's words unknown: not told apart, so not judged revoked
        Seen::Shut => return Err("remove_unverified"),
        Seen::Neither => return Err("ssh_words_unknown"),
    }
    steps.push(Step {
        step: "remove",
        at: now(),
    });
    let removed = run(&script)?;
    if look(&removed) != Seen::Open {
        return Err("remove_unverified");
    }
    steps.push(Step {
        step: "verify",
        at: now(),
    });
    match look(&run("true")?) {
        Seen::Shut => {}
        Seen::Open => return Err("site_key_still_opens"),
        Seen::Neither => return Err("remove_unverified"),
    }
    Ok(removed
        .stdout
        .lines()
        .filter(|l| l.starts_with("LEFT "))
        .take(2)
        .map(str::to_owned)
        .collect())
}

/// One step for real: this run's two files, `ssh -v` over the jump, started in their folder.
pub fn run_step(
    plan: &Plan,
    data: &Path,
    ssh: &Path,
    command: &str,
) -> Result<StepOut, &'static str> {
    use crate::host_ssh::Target;
    let target = Target {
        id: &plan.target.id,
        ip: plan.t_ip,
        port: plan.target.port,
        user: &plan.target.user,
        key: &plan.key,
    };
    let hop = Target {
        id: &plan.hop.id,
        ip: plan.h_ip,
        port: plan.hop.port,
        user: &plan.hop_user,
        key: &plan.key,
    };
    let dir = crate::host_jump::run_dir(data)?;
    let files = crate::host_jump::write_run(
        &dir,
        crate::host_ssh::Os::here(),
        Some((&hop, plan.hop.hostkey.as_str())),
        (&target, &plan.target.hostkey),
    )?;
    let args = verbose(crate::host_jump::argv(&files.config, command, None)?);
    let cwd = files.dir().ok_or("run_dir")?;
    let o = crate::host_exec::run_in(
        ssh,
        &args,
        Some(cwd),
        STEP_TIMEOUT_S,
        &crate::host_exec::Stop::default(),
    );
    drop(files);
    if !o.started || o.stopped.is_some() {
        return Err("remove_unverified");
    }
    Ok(StepOut {
        stderr: String::from_utf8_lossy(&o.stderr).into_owned(),
        stdout: String::from_utf8_lossy(&o.stdout).into_owned(),
    })
}

/// One step, done by [`run_step`] or by what [`set_step_runner`] put in its place.
pub type StepRunner = dyn Fn(&Plan, &str) -> Result<StepOut, &'static str> + Send + Sync + 'static;

static RUNNER: std::sync::OnceLock<std::sync::Arc<StepRunner>> = std::sync::OnceLock::new();

/// An integration test's steps in place of real ssh (3e53b L3: the approved half walked on a real
/// store); the first call wins, like [`crate::owner_ok::set_presence`]. Nothing in aibd calls it.
pub fn set_step_runner(r: std::sync::Arc<StepRunner>) {
    let _ = RUNNER.set(r);
}

/// The step: the one [`set_step_runner`] gave, else real ssh.
pub fn step(plan: &Plan, data: &Path, ssh: &Path, command: &str) -> Result<StepOut, &'static str> {
    match RUNNER.get() {
        Some(r) => r(plan, command),
        None => run_step(plan, data, ssh, command),
    }
}

/// [`crate::host_jump::argv`] with `-v` first (the client's own lines; the jump's ssh gets it too).
pub fn verbose(mut args: Vec<String>) -> Vec<String> {
    args.insert(0, "-v".into());
    args
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;

    const T: &str = "10.0.0.5";
    const H: &str = "203.0.113.7";

    #[test]
    fn the_take_back_asks_under_the_page_removals_operation() {
        assert_eq!(OP_REMOVE, crate::managed_host_web::OP_REMOVE);
    }

    // the client lines as OpenSSH 9.9p2 and 10.3p1 print them (MEASURE-ssh-v-twohop-*-1129),
    // the measured 127.0.0.1 / 22221 put in the rows' places
    fn jump_line() -> String {
        format!("Authenticated to {H} ([{H}]:22) using \"publickey\".")
    }
    fn open_line() -> String {
        format!("Authenticated to {T} (via proxy) using \"publickey\".")
    }
    fn look(e: &str) -> Seen {
        seen(e, T.parse().unwrap(), H.parse().unwrap(), 22)
    }

    #[test]
    fn the_client_lines_say_open_shut_or_neither() {
        let open = format!(
            "debug1: x\n{}\ndebug1: y\n{}\nREMOTE\n",
            jump_line(),
            open_line()
        );
        assert_eq!(look(&open), Seen::Open);
        let shut = format!(
            "{}\ndebug1: Authentications that can continue: publickey\naibpartner@{T}: Permission denied (publickey).\n",
            jump_line()
        );
        assert_eq!(look(&shut), Seen::Shut);
        assert_eq!(
            look("kex_exchange_identification: Connection closed by remote host\n"),
            Seen::Neither
        );
    }

    /// 3e53b M1: what the remote prints is not believed; a line only counts whole, for these
    /// addresses (another container's line, a line inside a longer one, a wrong jump port: none).
    #[test]
    fn only_whole_lines_for_the_rows_addresses_count() {
        let other = "Authenticated to 10.0.0.9 (via proxy) using \"publickey\".".to_owned();
        assert_eq!(look(&format!("{}\n{other}\n", jump_line())), Seen::Shut);
        let inside = format!("{}\necho {}\n", jump_line(), open_line());
        assert_eq!(look(&inside), Seen::Shut);
        let port = format!("Authenticated to {H} ([{H}]:2222) using \"publickey\".");
        assert_eq!(look(&port), Seen::Neither);
        assert_eq!(
            look(&format!("Permission denied (publickey).\n{}", "x")),
            Seen::Neither
        );
    }

    fn plan() -> Plan {
        let row = |id: &str, addr: &str, kind: &str| ManagedHost {
            id: id.into(),
            name: id.into(),
            addr: addr.into(),
            port: 22,
            user: "aibpartner".into(),
            hostkey: String::new(),
            kind: kind.into(),
            source: "site".into(),
            key_path: String::new(),
            added_at: 0,
            added_by: String::new(),
            via: None,
            hop_user: None,
        };
        Plan {
            target: row("h_t", T, "test_container"),
            hop: row("h_h", H, "server"),
            hop_user: "aibhop".into(),
            t_ip: T.parse().unwrap(),
            h_ip: H.parse().unwrap(),
            partner_public: String::new(),
            b64: "AAAAC3NzaC1lZDI1NTE5AAAAIExampleExampleExampleExampleExample01".into(),
            key: PathBuf::new(),
        }
    }

    fn out(e: String) -> Result<StepOut, &'static str> {
        Ok(StepOut {
            stderr: e,
            stdout: "LEFT 1\nLEFT 0\n".into(),
        })
    }

    /// r4 order: control, removal, verify, each judged by the client lines only.
    fn go(answers: Vec<String>) -> (Result<Held, &'static str>, Vec<String>) {
        let (r, sent) = go_whole(answers);
        (r.map_err(|f| f.why), sent)
    }

    fn go_whole(answers: Vec<String>) -> (Result<Held, Failed>, Vec<String>) {
        let p = plan();
        let mut sent = Vec::new();
        let mut a = answers.into_iter();
        let r = carry_out(
            &p,
            &mut |c| {
                sent.push(c.to_owned());
                out(a.next().unwrap_or_default())
            },
            &|| 7,
        );
        (r, sent)
    }

    #[test]
    fn it_holds_only_when_the_key_opened_before_and_not_after() {
        let open = format!("{}\n{}", jump_line(), open_line());
        let shut = format!("{}\nPermission denied (publickey).", jump_line());
        let (r, sent) = go(vec![open.clone(), open.clone(), shut.clone()]);
        let held = r.unwrap();
        assert_eq!(
            held.steps.iter().map(|s| s.step).collect::<Vec<_>>(),
            ["control", "remove", "verify"]
        );
        assert_eq!(held.account_said, ["LEFT 1", "LEFT 0"]);
        assert_eq!(sent[0], "true");
        assert!(sent[1].contains("authorized_keys2"));
        assert_eq!(sent[2], "true");
        // the key still opens it after the removal: failed, never held
        assert_eq!(
            go(vec![open.clone(), open.clone(), open.clone()]).0,
            Err("site_key_still_opens")
        );
        // the jump not passed on verify: not known
        assert_eq!(
            go(vec![open.clone(), open.clone(), String::new()]).0,
            Err("remove_unverified")
        );
        // the removal did not run as the key (no container line): not judged
        assert_eq!(
            go(vec![open.clone(), shut.clone(), shut.clone()]).0,
            Err("remove_unverified")
        );
    }

    /// 3e53b L5 (r4): the control comes first and alone; without the container line nothing is
    /// sent after it.
    #[test]
    fn without_the_control_line_nothing_is_removed() {
        let shut = format!("{}\nPermission denied (publickey).", jump_line());
        let (r, sent) = go(vec![shut]);
        assert_eq!(r, Err("remove_unverified"));
        assert_eq!(sent, ["true"]);
        let (r, sent) = go(vec!["OpenSSH_11.0 says it otherwise".into()]);
        assert_eq!(r, Err("ssh_words_unknown"));
        assert_eq!(sent, ["true"]);
    }

    /// 3e53b REVIEW-siterevoke L2: a take-back that did not hold still names the steps it started
    /// (the host has their login records), so the failure can be put on record too.
    #[test]
    fn a_failed_take_back_keeps_the_steps_it_started() {
        let open = format!("{}\n{}", jump_line(), open_line());
        let f = go_whole(vec![open.clone(), open.clone(), open])
            .0
            .unwrap_err();
        assert_eq!(f.why, "site_key_still_opens");
        assert_eq!(
            f.steps.iter().map(|s| s.step).collect::<Vec<_>>(),
            ["control", "remove", "verify"]
        );
        let f = go_whole(vec![String::new()]).0.unwrap_err();
        assert_eq!(
            f.steps.iter().map(|s| s.step).collect::<Vec<_>>(),
            ["control"]
        );
    }

    /// 3e53b REVIEW-siterevoke (b8b5df79da): the test entry points are pinned by the source. No
    /// file under `src` calls [`set_step_runner`] (its definition is the one mention), and the
    /// owner's presence is set only where aibd starts (`server.rs`, the real one).
    #[test]
    fn only_tests_replace_the_steps_and_the_presence_is_set_once_at_start() {
        fn files(d: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(d).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    files(&p, out);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    out.push(p);
                }
            }
        }
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut all = Vec::new();
        files(&src, &mut all);
        // the words made at run time, so this test's own lines do not count
        let (step, set_p) = (
            ["set_step", "_runner("].concat(),
            ["set_pres", "ence("].concat(),
        );
        // a call of the free function however it is written (with its path, after a `use`, or
        // inside owner_ok.rs): not a method call (`pairing.set_presence(` is Pairing's own) and
        // not a definition (3e53b REVIEW-siterevoke 72e42891f9 N)
        let calls = |l: &str| {
            l.match_indices(set_p.as_str()).any(|(i, _)| {
                let before = &l[..i];
                !before.ends_with('.') && !before.ends_with("fn ")
            })
        };
        let (mut runner, mut presence) = (Vec::new(), Vec::new());
        for p in &all {
            let text = std::fs::read_to_string(p).unwrap();
            let name = p.strip_prefix(&src).unwrap().display().to_string();
            for l in text.lines().map(str::trim) {
                if l.starts_with("//") {
                    continue;
                }
                if l.contains(step.as_str()) {
                    runner.push((name.clone(), l.to_owned()));
                }
                if calls(l) {
                    presence.push(name.clone());
                }
            }
        }
        assert_eq!(
            runner.len(),
            1,
            "reason: step_runner_called_in_aibd {runner:?}"
        );
        assert!(
            runner[0].1.starts_with(&format!("pub fn {step}")),
            "{runner:?}"
        );
        presence.sort();
        assert_eq!(
            presence,
            ["server.rs"],
            "reason: presence_set_outside_start"
        );
    }

    #[test]
    fn the_removal_takes_no_word_but_base64() {
        assert!(remove_script("abc'; rm -rf ~; '").is_none());
        assert!(remove_script("").is_none());
        let s = remove_script(&plan().b64).unwrap();
        assert!(s.starts_with("K='AAAAC3"));
        assert_eq!(verbose(vec!["-F".into()]), ["-v", "-F"]);
    }

    /// 3e53b L4, as `/bin/sh` and the system awk run it on a home of its own: a line whose field
    /// is the key goes whatever the spacing (tab, blanks, options, no comment), in both files;
    /// every other line stays.
    #[cfg(unix)]
    #[test]
    fn the_removal_drops_the_key_whatever_the_spacing_in_both_files() {
        let b64 = plan().b64;
        let home = tempfile::tempdir().unwrap();
        let ssh = home.path().join(".ssh");
        std::fs::create_dir(&ssh).unwrap();
        let other =
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOtherOtherOtherOtherOtherOtherOther owner";
        std::fs::write(
            ssh.join("authorized_keys"),
            format!("restrict ssh-ed25519 {b64}\n{other}\nssh-ed25519\t{b64}\n  ssh-ed25519   {b64}   x\n"),
        )
        .unwrap();
        std::fs::write(
            ssh.join("authorized_keys2"),
            format!("no-pty ssh-ed25519 {b64} aib-partner\n"),
        )
        .unwrap();
        let o = std::process::Command::new("/bin/sh")
            .args(["-c", &remove_script(&b64).unwrap()])
            .env_clear()
            .env("HOME", home.path())
            .env("PATH", "/usr/bin:/bin")
            .output()
            .unwrap();
        assert!(o.status.success());
        assert_eq!(String::from_utf8_lossy(&o.stdout), "LEFT 1\nLEFT 0\n");
        assert_eq!(
            std::fs::read_to_string(ssh.join("authorized_keys")).unwrap(),
            format!("{other}\n")
        );
        assert_eq!(
            std::fs::read_to_string(ssh.join("authorized_keys2")).unwrap(),
            ""
        );
    }
}
