//! The guide's host steps (ACCEPT-dev-and-host-f163c-1128, line B): what `aib-accept-host`
//! judges, kept here as plain functions so the judging is tested without a machine.
//!
//! The fields follow IFACE-host-reach-6770f-1128 r0: act `host_reach`, codes `ok` / `no_key` /
//! `no_answer` / `refused` / `unexpected`, guide step `host_reach` with `why` `ok` / `not_yet` /
//! `after_add` / `source_error`. A step the aibd under test still answers `next_version` is
//! reported as not built, never as passed.
//!
//! The script's own check of a machine is independent of aibd's: it reads the same pinned entry
//! and the same key file, writes its own one-line known_hosts, and runs the system ssh itself
//! with the options spelled out here ([`ssh_argv`]); the two answers must agree.

use serde_json::{json, Value};
use std::path::Path;

/// The one line the reach check says: a run id the gate accepts and no seat makes (`reach` is not
/// hex). The gate only reads that run's folder (none ⇒ `state none`), it creates nothing.
pub const REACH_LINE: &str = "status web-reach-000000000";
/// The gate's whole answer to [`REACH_LINE`] (`aib_receipt_gate::run::status_text(State::None)`).
pub const REACH_OK: &[u8] = b"OK status\nstate none\n";
/// The closed set of per-machine codes the act answers.
pub const CODES: [&str; 5] = ["ok", "no_key", "no_answer", "refused", "unexpected"];
/// The guide's words for `host_reach` (IFACE r0); `next_version` means not built.
pub const REACH_WHYS: [&str; 4] = ["ok", "not_yet", "after_add", "source_error"];
/// What the version before B2 answers for every step after `host_add`.
pub const NOT_BUILT: &str = "next_version";
/// A host key no machine has (the one the aibd unit tests use): a list entry carrying it can
/// never pass `StrictHostKeyChecking=yes`.
pub const VOID_HOSTKEY: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";
/// TEST-NET-1 (RFC 5737): never routed, so a connection there only times out.
pub const VOID_ADDR: &str = "192.0.2.10";
/// Keys an answer meant for the page must never carry (IFACE r0: name and result only).
pub const NEVER_SHOWN: [&str; 6] = ["hostname", "addr", "user", "port", "key", "key_path"];

/// The script's own reading of the gate's answer. `no_key` is decided before ssh runs.
pub fn judge(stdout: &[u8]) -> &'static str {
    if stdout.is_empty() {
        "no_answer"
    } else if stdout == REACH_OK {
        "ok"
    } else if stdout.starts_with(b"ERR ") {
        "refused"
    } else {
        "unexpected"
    }
}

/// One entry of aibd's pinned list (`<data>/trusted/hosts.json`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pinned {
    pub name: String,
    pub hostname: String,
    pub port: u16,
    pub user: String,
    pub hostkey: String,
}

/// The entry called `name` in a pinned list; `None` if it is not there or not whole.
pub fn pinned(list: &Value, name: &str) -> Option<Pinned> {
    let h = list["hosts"]
        .as_array()?
        .iter()
        .find(|h| h["name"] == name)?;
    let s = |k: &str| h[k].as_str().filter(|v| !v.is_empty()).map(str::to_owned);
    Some(Pinned {
        name: s("name")?,
        hostname: s("hostname")?,
        port: u16::try_from(h["port"].as_u64()?).ok()?,
        user: s("user")?,
        hostkey: s("hostkey")?,
    })
}

/// A list entry in the shape aibd reads (`deny_unknown_fields`: exactly these six keys).
pub fn entry(p: &Pinned) -> Value {
    json!({"name": p.name, "hostname": p.hostname, "port": p.port, "user": p.user,
           "hostkey": p.hostkey, "os": "mac"})
}

/// An entry no connection can complete: TEST-NET address, a key no machine has.
pub fn void_entry(name: &str) -> Value {
    entry(&Pinned {
        name: name.into(),
        hostname: VOID_ADDR.into(),
        port: 22,
        user: "accept".into(),
        hostkey: VOID_HOSTKEY.into(),
    })
}

/// The same machine as `real` under another name and a key it does not have: the connection
/// reaches it and must stop at the host key.
pub fn wrong_key_entry(real: &Pinned, name: &str) -> Value {
    entry(&Pinned {
        name: name.into(),
        hostkey: VOID_HOSTKEY.into(),
        ..real.clone()
    })
}

/// The ssh words of the script's own check (the program goes before them). Everything aibd's
/// `trusted_hosts::ssh_args_file_key` pins is pinned here too, with `ForwardAgent=no` and
/// `ClearAllForwardings=yes` (the seats' ssh rule), the command last.
pub fn ssh_argv(
    h: &Pinned,
    known_hosts: &Path,
    key: &Path,
    null_file: &str,
    connect_s: u32,
) -> Vec<String> {
    let opts = [
        format!("HostName={}", h.hostname),
        format!("Port={}", h.port),
        format!("User={}", h.user),
        format!("HostKeyAlias={}", h.name),
        format!("UserKnownHostsFile={}", known_hosts.display()),
        format!("GlobalKnownHostsFile={null_file}"),
        "StrictHostKeyChecking=yes".into(),
        "UpdateHostKeys=no".into(),
        "ProxyCommand=none".into(),
        "ProxyJump=none".into(),
        "ForwardAgent=no".into(),
        "ForwardX11=no".into(),
        "ClearAllForwardings=yes".into(),
        "PermitLocalCommand=no".into(),
        "BatchMode=yes".into(),
        "IdentitiesOnly=yes".into(),
        format!("IdentityFile={}", key.display()),
        "IdentityAgent=none".into(),
        format!("ConnectTimeout={connect_s}"),
    ];
    let mut a: Vec<String> = vec!["-F".into(), "none".into(), "-T".into()];
    for o in opts {
        a.push("-o".into());
        a.push(o);
    }
    a.push("--".into());
    a.push(h.name.clone());
    a.push(REACH_LINE.into());
    a
}

/// The words of `argv` that follow `-o`.
fn options(argv: &[String]) -> Vec<&str> {
    argv.windows(2)
        .filter(|w| w[0] == "-o")
        .map(|w| w[1].as_str())
        .collect()
}

/// An argv this script may run: no config file, the two forwarding options, a pinned host key,
/// no agent. Checked before every run, so an edit of [`ssh_argv`] that drops one stops the script.
pub fn hardened(argv: &[String]) -> Result<(), String> {
    if argv.first().map(String::as_str) != Some("-F")
        || argv.get(1).map(String::as_str) != Some("none")
    {
        return Err("ssh argv does not start -F none".into());
    }
    let o = options(argv);
    for need in [
        "ForwardAgent=no",
        "ClearAllForwardings=yes",
        "StrictHostKeyChecking=yes",
        "IdentityAgent=none",
        "IdentitiesOnly=yes",
        "BatchMode=yes",
        "ProxyCommand=none",
    ] {
        if !o.contains(&need) {
            return Err(format!("ssh argv lacks -o {need}"));
        }
    }
    Ok(())
}

/// A step of the guide answer, looked up in every project.
pub fn step<'a>(guide: &'a Value, id: &str) -> Option<&'a Value> {
    guide["projects"]
        .as_array()?
        .iter()
        .filter_map(|p| p["steps"].as_array())
        .flatten()
        .find(|s| s["id"] == id)
}

/// The step's `why`, or a reason it has none.
pub fn why_of(guide: &Value, id: &str) -> Result<String, String> {
    let s = step(guide, id).ok_or_else(|| format!("guide has no step {id}"))?;
    s["why"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("step {id} has no why: {s}"))
}

/// Does the aibd under test build this step at all (anything but `next_version`)?
pub fn built(guide: &Value, id: &str) -> Result<bool, String> {
    Ok(why_of(guide, id)? != NOT_BUILT)
}

/// The step is exactly `done` / `why`; `Ok` carries what was seen.
pub fn step_is(guide: &Value, id: &str, done: Option<bool>, why: &str) -> Result<String, String> {
    let s = step(guide, id).ok_or_else(|| format!("guide has no step {id}"))?;
    let seen_done = match &s["done"] {
        Value::Bool(b) => Some(*b),
        _ => None,
    };
    let seen_why = s["why"].as_str().unwrap_or("");
    if seen_done == done && seen_why == why {
        Ok(format!("{id} done={seen_done:?} why={seen_why}"))
    } else {
        Err(format!(
            "{id}: want done={done:?} why={why}, got done={seen_done:?} why={seen_why}"
        ))
    }
}

/// A `host_reach` answer, checked for shape: `state`, every row a listed name with a code of
/// [`CODES`], nothing of [`NEVER_SHOWN`]. Returns (state, [(name, code)]).
pub fn reach_rows(v: &Value) -> Result<(String, Vec<(String, String)>), String> {
    let state = v["state"]
        .as_str()
        .ok_or_else(|| format!("no state: {v}"))?
        .to_owned();
    if !["ok", "no_hosts", "list_error"].contains(&state.as_str()) {
        return Err(format!(
            "state {state} is not one of ok / no_hosts / list_error"
        ));
    }
    let rows = v["hosts"]
        .as_array()
        .ok_or_else(|| format!("no hosts: {v}"))?;
    let mut out = Vec::new();
    for r in rows {
        if let Some(k) = NEVER_SHOWN.iter().find(|k| !r[**k].is_null()) {
            return Err(format!("a row carries {k}: {r}"));
        }
        let name = r["name"]
            .as_str()
            .ok_or_else(|| format!("row without name: {r}"))?;
        let code = r["code"]
            .as_str()
            .ok_or_else(|| format!("row without code: {r}"))?;
        if !CODES.contains(&code) {
            return Err(format!("code {code} is not one of {CODES:?}"));
        }
        out.push((name.to_owned(), code.to_owned()));
    }
    Ok((state, out))
}

/// The code `host_reach` gave `name`.
pub fn code_for(v: &Value, name: &str) -> Result<String, String> {
    let (_, rows) = reach_rows(v)?;
    rows.into_iter()
        .find(|(n, _)| n == name)
        .map(|(_, c)| c)
        .ok_or_else(|| format!("no row for {name}: {v}"))
}

/// The home a run gives its aibd is apart from the person's: absolute, not the real home, not
/// under it, not above it (3e53b L1, ebab8: the script never touches the owner's `~/.ez2-aib`,
/// account book or plugin switches). `real_home` is the home this script was started with; none
/// or empty is refused (fail closed).
pub fn home_is_apart(run_home: &Path, real_home: Option<&Path>) -> Result<(), String> {
    if !run_home.is_absolute() {
        return Err(format!("run home {} is not absolute", run_home.display()));
    }
    // ebab8 22:01: a real home that cannot be read is no proof of being apart: refused
    let h = real_home
        .filter(|h| !h.as_os_str().is_empty())
        .ok_or("the real home cannot be read (HOME / USERPROFILE): nothing is started")?;
    if run_home.starts_with(h) || h.starts_with(run_home) {
        return Err(format!(
            "run home {} is inside or above the real home {}",
            run_home.display(),
            h.display()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn lin() -> Pinned {
        Pinned {
            name: "lin-mini".into(),
            hostname: "192.0.2.20".into(),
            port: 22,
            user: "receipts".into(),
            hostkey: VOID_HOSTKEY.into(),
        }
    }

    #[test]
    fn only_the_exact_answer_is_ok() {
        assert_eq!(judge(b"OK status\nstate none\n"), "ok");
        assert_eq!(judge(b""), "no_answer");
        assert_eq!(judge(b"ERR busy\n"), "refused");
        // a run that exists, an extra line, a missing newline: not the answer of a clean gate
        assert_eq!(judge(b"OK status\nstate done\n"), "unexpected");
        assert_eq!(judge(b"OK status\nstate none\nx\n"), "unexpected");
        assert_eq!(judge(b"OK status\nstate none"), "unexpected");
    }

    #[test]
    fn the_own_check_is_hardened_and_ends_with_the_one_line() {
        let a = ssh_argv(
            &lin(),
            &PathBuf::from("/w/kh"),
            &PathBuf::from("/d/k"),
            "/dev/null",
            12,
        );
        assert!(hardened(&a).is_ok(), "{a:?}");
        assert_eq!(a.last().map(String::as_str), Some(REACH_LINE));
        assert_eq!(
            a[a.len() - 2],
            "lin-mini",
            "reason: destination is the alias"
        );
        assert_eq!(a[a.len() - 3], "--");
        assert!(a.contains(&"HostName=192.0.2.20".to_string()));
        assert!(a.contains(&"IdentityFile=/d/k".to_string()));
    }

    #[test]
    fn dropping_a_forwarding_option_is_caught() {
        for drop in [
            "ForwardAgent=no",
            "ClearAllForwardings=yes",
            "StrictHostKeyChecking=yes",
        ] {
            let a: Vec<String> = ssh_argv(
                &lin(),
                &PathBuf::from("/w/kh"),
                &PathBuf::from("/d/k"),
                "NUL",
                12,
            )
            .into_iter()
            .filter(|w| w != drop)
            .collect();
            assert!(hardened(&a).is_err(), "reason: {drop} dropped yet accepted");
        }
        let mut a = ssh_argv(
            &lin(),
            &PathBuf::from("/w/kh"),
            &PathBuf::from("/d/k"),
            "NUL",
            12,
        );
        a[1] = "/etc/ssh/ssh_config".into();
        assert!(hardened(&a).is_err(), "reason: a config file accepted");
    }

    #[test]
    fn a_pinned_entry_reads_back_and_a_partial_one_does_not() {
        let list = json!({"hosts": [entry(&lin()), void_entry("void-a")]});
        assert_eq!(pinned(&list, "lin-mini"), Some(lin()));
        assert_eq!(
            pinned(&list, "void-a").map(|p| p.hostname),
            Some(VOID_ADDR.into())
        );
        assert_eq!(pinned(&list, "other"), None);
        let partial = json!({"hosts": [{"name": "x", "hostname": "192.0.2.1"}]});
        assert_eq!(pinned(&partial, "x"), None);
        let w = wrong_key_entry(&lin(), "lin-badkey");
        assert_eq!(w["hostname"], "192.0.2.20");
        assert_eq!(w["hostkey"], VOID_HOSTKEY);
        assert_eq!(
            w.as_object().map(|o| o.len()),
            Some(6),
            "reason: aibd denies unknown fields"
        );
    }

    fn guide(why: &str, done: Value) -> Value {
        json!({"projects": [
            {"id": "start", "steps": [{"id": "health", "done": true, "why": "ok"}]},
            {"id": "hosts", "steps": [
                {"id": "host_add", "done": true, "why": "ok"},
                {"id": "host_reach", "done": done, "why": why},
            ]},
        ]})
    }

    #[test]
    fn next_version_is_not_built_and_never_a_pass() {
        let g = guide(NOT_BUILT, json!(false));
        assert_eq!(built(&g, "host_reach"), Ok(false));
        assert!(step_is(&g, "host_reach", Some(true), "ok").is_err());
        assert_eq!(built(&guide("ok", json!(true)), "host_reach"), Ok(true));
        assert!(
            built(&g, "site_first").is_err(),
            "reason: a missing step is an error"
        );
    }

    #[test]
    fn a_step_must_match_both_done_and_why() {
        let g = guide("not_yet", json!(false));
        assert!(step_is(&g, "host_reach", Some(false), "not_yet").is_ok());
        assert!(step_is(&g, "host_reach", Some(true), "not_yet").is_err());
        assert!(step_is(&g, "host_reach", Some(false), "ok").is_err());
        let g = guide("source_error", Value::Null);
        assert!(step_is(&g, "host_reach", None, "source_error").is_ok());
    }

    #[test]
    fn a_reach_answer_is_closed_and_shows_no_address() {
        let ok = json!({"state": "ok", "hosts": [{"name": "lin-mini", "code": "ok", "at": 1, "ms": 800}]});
        assert_eq!(code_for(&ok, "lin-mini"), Ok("ok".into()));
        assert!(code_for(&ok, "other").is_err());
        let leak =
            json!({"state": "ok", "hosts": [{"name": "a", "code": "ok", "hostname": "192.0.2.1"}]});
        assert!(reach_rows(&leak).is_err(), "reason: address shown");
        let odd = json!({"state": "ok", "hosts": [{"name": "a", "code": "hostkey_changed"}]});
        assert!(
            reach_rows(&odd).is_err(),
            "reason: code outside the closed set"
        );
        let none = json!({"state": "no_hosts", "hosts": []});
        assert_eq!(
            reach_rows(&none).map(|(s, r)| (s, r.len())),
            Ok(("no_hosts".into(), 0))
        );
        assert!(reach_rows(&json!({"state": "fine", "hosts": []})).is_err());
    }

    /// An absolute path of this platform's shape (f163c 11-29: "/var/tmp/..." has no drive on
    /// Windows, so it is not absolute there and every case failed for that reason alone).
    fn abs(parts: &[&str]) -> PathBuf {
        let mut p = PathBuf::from(if cfg!(windows) { "C:\\" } else { "/" });
        p.extend(parts);
        p
    }

    #[test]
    fn the_run_home_is_never_the_owner_s() {
        let real = abs(&["Users", "someone"]);
        assert!(abs(&["x"]).is_absolute(), "reason: the test's own paths");
        let apart = home_is_apart(
            &abs(&["var", "tmp", "aib-accept-host-1", "home"]),
            Some(&real),
        );
        assert!(apart.is_ok(), "reason: {apart:?}");
        // each refusal for its own reason, not for a path that is not absolute here
        let inside = |run: PathBuf| home_is_apart(&run, Some(&real)).unwrap_err();
        assert!(inside(abs(&["Users", "someone"])).contains("inside or above"));
        assert!(
            inside(abs(&["Users", "someone", ".ez2-aib"])).contains("inside or above"),
            "reason: the real AIB home"
        );
        assert!(
            inside(abs(&["Users"])).contains("inside or above"),
            "reason: above it"
        );
        assert!(home_is_apart(&PathBuf::from("rel/home"), Some(&real))
            .unwrap_err()
            .contains("not absolute"));
        assert!(
            home_is_apart(&abs(&["tmp", "x"]), None)
                .unwrap_err()
                .contains("cannot be read"),
            "reason: no real home"
        );
        assert!(
            home_is_apart(&abs(&["tmp", "x"]), Some(&PathBuf::from("")))
                .unwrap_err()
                .contains("cannot be read"),
            "reason: empty real home"
        );
    }
}
