//! `aib-accept-host`: line B of ACCEPT-dev-and-host-f163c-1128 as a script (ebab8 11-28 21:38,
//! Andy 「這些要完成」). B2 「AIB 連得上那台」 tonight; B3 is only probed (built or not).
//!
//! It starts the aibd under test on a fresh data folder of its own, pairs itself to it the way
//! `aibd ctl pair` does (AIBD_PAIRING=terminal-unverified: this aibd is the script's, never the
//! owner's running one, whose token and page credential it never reads), and walks:
//!
//! - **B2 without a machine** (no fingerprint): no list ⇒ `no_hosts` / guide `after_add`; a body
//!   with another field ⇒ 400 `bad_host_reach`; a name not on the list ⇒ 404
//!   `host_not_in_list`; a TEST-NET entry ⇒ `no_answer` (or `no_key` when aibd has no key) and
//!   guide `not_yet`; the entry taken off ⇒ guide back to `after_add`.
//! - **B2 on a real test machine** (`--target`, the owner presses the fingerprint twice: add,
//!   remove): `test_host_add` through the owner's card ⇒ `host_reach` says `ok` and the guide
//!   `ok`; the script's own ssh with the same pinned entry and key says the same, byte for byte;
//!   the same machine under a wrong host key ⇒ `no_answer` both ways; after `test_host_remove`
//!   the key no longer gets in (own ssh `no_answer`) and the guide is back to `after_add`.
//!
//! Only a machine of the owner's ssh config that `test_host_list` offers is used, and only the one
//! named by `--target` (the owner's choice; without it nothing connects anywhere). What it says
//! there is the one read-only line of the check; it writes nothing on the machine itself (the
//! add and the removal are aibd's, through the owner's card). Every ssh it runs carries `-F none`,
//! `ForwardAgent=no` and `ClearAllForwardings=yes` ([`aib_accept::host::hardened`]).
//!
//! Exit: 0 every check passed; 1 a check failed; 2 usage or a broken environment; 3 nothing
//! failed but the aibd under test does not build B2 yet (`next_version`): not a pass.

use aib_accept::daemon::{self, wait_for, Aibd};
use aib_accept::host::{self, Pinned};
use aib_accept::{Answer, Receipt};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::Instant;

const USAGE: &str = "aib-accept-host --aibd PATH [--target NAME [--keep-host]] [--keep]\n  \
    --aibd       the aibd binary to accept (a CI or release build of the head under test)\n  \
    --target     a machine test_host_list offers: the live part (the owner presses the\n               \
                 fingerprint to add it and again to remove it). The aibd runs under the\n               \
                 script's own home, so the owner's ssh config is not read: until the managed-server\n               \
                 reach step lands this part finds no machine and says so\n  \
    --keep-host  leave the machine added (one fingerprint; the script's data folder is kept)\n  \
    --keep       keep the work folder (aibd logs, data) and print where it is";

/// One connection attempt of the script's own ssh (aibd's is 12 s).
const CONNECT_S: u32 = 12;
/// The most the script waits for its own ssh to end.
const OWN_SSH_S: u64 = 30;
/// The most one `host_reach` of one machine may take (IFACE r0: 20 s per machine), with slack.
const REACH_ONE_S: u64 = 40;
/// How long the owner has to press the fingerprint.
const FINGER_S: u64 = 600;

struct Args {
    aibd: PathBuf,
    target: Option<String>,
    keep_host: bool,
    keep: bool,
}

fn parse_args(a: &[String]) -> Result<Args, String> {
    let (mut aibd, mut target, mut keep_host, mut keep) = (None, None, false, false);
    let mut it = a.iter();
    while let Some(x) = it.next() {
        match x.as_str() {
            "--aibd" => aibd = it.next().map(PathBuf::from),
            "--target" => target = it.next().cloned(),
            "--keep-host" => keep_host = true,
            "--keep" => keep = true,
            _ => return Err(format!("unknown argument {x}")),
        }
    }
    let aibd = aibd.ok_or("--aibd is required")?;
    let aibd =
        std::fs::canonicalize(&aibd).map_err(|e| format!("--aibd {}: {e}", aibd.display()))?;
    if let Some(t) = &target {
        let ok = (1..=32).contains(&t.len())
            && !t.starts_with('-')
            && t.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.');
        if !ok {
            return Err(format!("--target {t}: not a host name"));
        }
    }
    if keep_host && target.is_none() {
        return Err("--keep-host needs --target".into());
    }
    Ok(Args {
        aibd,
        target,
        keep_host,
        keep: keep || keep_host,
    })
}

/// The system's ssh, never one found on PATH. On Windows the system folder the OS was started
/// with (`SystemRoot`): this script is a check, not a defence, and says which one it ran.
fn system_ssh() -> Result<PathBuf, String> {
    let p = if cfg!(windows) {
        let root = std::env::var_os("SystemRoot").ok_or("SystemRoot is not set")?;
        PathBuf::from(root)
            .join("System32")
            .join("OpenSSH")
            .join("ssh.exe")
    } else {
        PathBuf::from("/usr/bin/ssh")
    };
    if p.is_file() {
        Ok(p)
    } else {
        Err(format!("no system ssh at {}", p.display()))
    }
}

fn null_file() -> &'static str {
    if cfg!(windows) {
        "NUL"
    } else {
        "/dev/null"
    }
}

/// An act's answer is `code` with error `want` (the body's `code` or `reason`).
fn refused_with(a: &Answer, code: u16, want: &str) -> Result<String, String> {
    let said = a.json["code"]
        .as_str()
        .or_else(|| a.json["reason"].as_str())
        .unwrap_or("");
    if a.code == code && said == want {
        Ok(format!("http {code} {want}"))
    } else {
        Err(format!(
            "want http {code} {want}, got http {} {}",
            a.code, a.json
        ))
    }
}

/// `host_reach` of one machine: the answer checked for shape, and its code.
fn reach_one(d: &Aibd, name: &str) -> Result<(String, u64), String> {
    let t = Instant::now();
    let a = d.act(&json!({"type": "host_reach", "name": name}), REACH_ONE_S)?;
    let ms = u64::try_from(t.elapsed().as_millis()).unwrap_or(u64::MAX);
    if a.code != 200 {
        return Err(format!("host_reach {name}: http {} {}", a.code, a.json));
    }
    Ok((host::code_for(&a.json, name)?, ms))
}

/// The script's own check of `h` with `key`: (code, the bytes the machine said).
fn own_check(ssh: &Path, work: &Path, h: &Pinned, key: &Path) -> Result<(String, Vec<u8>), String> {
    if !key.is_file() {
        return Ok(("no_key".into(), Vec::new()));
    }
    let kh = work.join(format!("kh-{}", h.name));
    std::fs::write(&kh, format!("{} {}\n", h.name, h.hostkey))
        .map_err(|e| format!("known_hosts: {e}"))?;
    let argv = host::ssh_argv(h, &kh, key, null_file(), CONNECT_S);
    host::hardened(&argv)?;
    let mut child = Command::new(ssh)
        .args(&argv)
        .env_remove("SSH_AUTH_SOCK")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("run ssh: {e}"))?;
    let ended = wait_for(OWN_SSH_S, || child.try_wait().ok().flatten());
    if ended.is_none() {
        let _ = child.kill();
        let _ = child.wait();
        let _ = std::fs::remove_file(&kh);
        return Ok(("no_answer".into(), Vec::new()));
    }
    let mut out = Vec::new();
    if let Some(o) = child.stdout.take() {
        let _ = o.take(64 * 1024).read_to_end(&mut out);
    }
    let _ = std::fs::remove_file(&kh);
    Ok((host::judge(&out).into(), out))
}

/// Ask through the owner's card: the first answer is 202 with a ticket, the owner presses, the
/// same body goes again with the ticket. The script never answers the card itself.
fn with_fingerprint(d: &Aibd, body: &Value, what: &str) -> Result<Answer, String> {
    let first = d.act(body, 120)?;
    if first.code != 202 {
        return Err(format!(
            "{what}: want 202 with a ticket, got http {} {}",
            first.code, first.json
        ));
    }
    let ticket = first.json["ticket"].as_str().ok_or("no ticket")?.to_owned();
    if !ticket
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err("ticket is not one word".into());
    }
    println!(
        "FINGER {what}: 請 Andy 在跳出的驗證窗按指紋(這支腳本自己起的 aibd 發的;{FINGER_S} 秒內)"
    );
    let _ = std::io::stdout().flush();
    let path = format!("/api/v1/owner/tickets/{ticket}");
    let state = wait_for(FINGER_S, || {
        let s = d.call("GET", &path, None, 30).ok()?;
        let w = s.json["state"].as_str()?.to_owned();
        (w != "pending").then_some(w)
    })
    .ok_or_else(|| format!("{what}: nobody pressed within {FINGER_S} s"))?;
    if state != "approved" {
        return Err(format!("{what}: the card ended {state}"));
    }
    let mut again = body.clone();
    again["ticket"] = json!(ticket);
    d.act(&again, 180)
}

/// What the run found besides pass / fail.
#[derive(Default)]
struct Found {
    b2_built: bool,
}

/// The answer of `host_reach` on an aibd with no list: 200, `no_hosts`, no rows.
fn no_hosts(a: &Answer) -> Result<String, String> {
    if a.code != 200 {
        return Err(format!("http {} {}", a.code, a.json));
    }
    match host::reach_rows(&a.json)? {
        (s, rows) if s == "no_hosts" && rows.is_empty() => Ok("state no_hosts, hosts []".into()),
        (s, rows) => Err(format!("want no_hosts and no rows, got {s} {rows:?}")),
    }
}

fn b2_without_machine(d: &Aibd, r: &mut Receipt) -> Result<(), String> {
    d.set_list(None)?;
    let a = d.act(&json!({"type": "host_reach"}), 60)?;
    r.check("B2-0 no list", no_hosts(&a));
    r.check(
        "B2-0 guide",
        host::step_is(&d.guide()?, "host_reach", Some(false), "after_add"),
    );

    let a = d.act(&json!({"type": "host_reach", "x": 1}), 30)?;
    r.check("B2-1 other field", refused_with(&a, 400, "bad_host_reach"));

    d.set_list(Some(vec![host::void_entry("accept-void")]))?;
    let a = d.act(&json!({"type": "host_reach", "name": "accept-none"}), 30)?;
    r.check(
        "B2-2 name not on list",
        refused_with(&a, 404, "host_not_in_list"),
    );

    let want = if d.key_path().is_file() {
        "no_answer"
    } else {
        "no_key"
    };
    if want == "no_key" {
        r.note(
            "B2-3",
            "aibd made no key in its data folder (AIBD_RECEIPT_RUN=1): want no_key",
        );
    }
    let got = reach_one(d, "accept-void");
    r.check(
        "B2-3 TEST-NET machine",
        got.and_then(|(code, ms)| {
            if code != want {
                Err(format!("want {want}, got {code} after {ms} ms"))
            } else if ms > REACH_ONE_S * 1000 {
                Err(format!("{code} but after {ms} ms (over {REACH_ONE_S} s)"))
            } else {
                Ok(format!("{code} after {ms} ms"))
            }
        }),
    );
    r.check(
        "B2-3 guide",
        host::step_is(&d.guide()?, "host_reach", Some(false), "not_yet"),
    );

    // RH2: a machine taken off the list leaves no kept row behind (a list is 1 to 16 machines:
    // "taken off" is another machine in its place, then no list at all)
    d.set_list(Some(vec![host::void_entry("accept-other")]))?;
    let a = d.act(&json!({"type": "host_reach"}), REACH_ONE_S)?;
    let rows = host::reach_rows(&a.json).map(|(_, rows)| rows);
    let kept = kept_names(d);
    r.check(
        "B2-4 taken off",
        match (rows, kept) {
            (Ok(rows), Ok(kept))
                if rows.len() == 1 && rows[0].0 == "accept-other" && kept == ["accept-other"] =>
            {
                Ok("answer and reach.json name accept-other only".into())
            }
            (rows, kept) => Err(format!("answer {rows:?}, reach.json {kept:?}")),
        },
    );
    d.set_list(None)?;
    r.check(
        "B2-4 no list",
        host::step_is(&d.guide()?, "host_reach", Some(false), "after_add"),
    );
    Ok(())
}

/// The machine names `<data>/trusted/reach.json` keeps (none there: none).
fn kept_names(d: &Aibd) -> Result<Vec<String>, String> {
    let p = d.data.join("trusted").join("reach.json");
    match std::fs::read(&p) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("read reach.json: {e}")),
        Ok(b) => {
            let v: Value = serde_json::from_slice(&b).map_err(|e| format!("reach.json: {e}"))?;
            Ok(v.as_object()
                .map(|o| o.keys().cloned().collect())
                .unwrap_or_default())
        }
    }
}

fn b2_on_machine(
    d: &Aibd,
    work: &Path,
    target: &str,
    keep_host: bool,
    r: &mut Receipt,
) -> Result<(), String> {
    let ssh = system_ssh()?;
    r.note("B2-L ssh", ssh.display().to_string());
    let l = d.act(&json!({"type": "test_host_list"}), 60)?;
    let row = l.json["machines"]
        .as_array()
        .and_then(|m| m.iter().find(|m| m["name"] == target))
        .cloned()
        .ok_or_else(|| {
            format!(
                "{target} is not a machine of the owner's ssh config: {}",
                l.json
            )
        })?;
    if row["usable"] != json!(true) {
        return Err(format!("{target} is not usable: {}", row["why"]));
    }
    r.pass(
        "B2-L0 offered",
        format!("{target} usable, pinned={}", row["pinned"]),
    );

    let added = with_fingerprint(
        d,
        &json!({"type": "test_host_add", "name": target}),
        "加一台測試機",
    )?;
    if !r.check(
        "B2-L1 added",
        if added.code == 200 && added.json["pinned"] == json!(true) {
            Ok(format!("pinned {target}"))
        } else {
            Err(format!("http {} {}", added.code, added.json))
        },
    ) {
        return Ok(());
    }
    let g = d.guide()?;
    r.check(
        "B2-L1 guide host_add",
        host::step_is(&g, "host_add", Some(true), "ok"),
    );
    r.check(
        "B2-L1 guide host_reach",
        host::step_is(&g, "host_reach", Some(false), "not_yet"),
    );

    let list_bytes = std::fs::read(d.list_path()).map_err(|e| format!("read list: {e}"))?;
    let list: Value = serde_json::from_slice(&list_bytes).map_err(|e| format!("list: {e}"))?;
    let real = host::pinned(&list, target).ok_or("the added machine is not in the list")?;

    let aibd_says = reach_one(d, target);
    r.check(
        "B2-L2 aibd reach",
        match &aibd_says {
            Ok((c, ms)) if c == "ok" => Ok(format!("ok after {ms} ms")),
            Ok((c, ms)) => Err(format!("{c} after {ms} ms")),
            Err(e) => Err(e.clone()),
        },
    );
    r.check(
        "B2-L2 guide",
        host::step_is(&d.guide()?, "host_reach", Some(true), "ok"),
    );
    let (own, bytes) = own_check(&ssh, work, &real, &d.key_path())?;
    r.check(
        "B2-L3 own ssh agrees",
        match &aibd_says {
            Ok((c, _)) if *c == own && bytes == host::REACH_OK => {
                Ok(format!("both {own}, answer byte-equal ({} B)", bytes.len()))
            }
            Ok((c, _)) => Err(format!("aibd {c}, own {own} ({} B)", bytes.len())),
            Err(e) => Err(format!("aibd failed ({e}), own {own}")),
        },
    );

    // the same machine under a key it does not have: refused at the host key, both ways
    let mut hosts = list["hosts"].as_array().cloned().unwrap_or_default();
    hosts.push(host::wrong_key_entry(&real, "accept-badkey"));
    d.set_list(Some(hosts))?;
    let bad = host::pinned(
        &json!({"hosts": [host::wrong_key_entry(&real, "accept-badkey")]}),
        "accept-badkey",
    )
    .ok_or("wrong-key entry")?;
    let a = reach_one(d, "accept-badkey");
    let (o, _) = own_check(&ssh, work, &bad, &d.key_path())?;
    r.check(
        "B2-L4 wrong host key",
        match a {
            Ok((c, _)) if c == "no_answer" && o == "no_answer" => Ok("no_answer both ways".into()),
            Ok((c, _)) => Err(format!("aibd {c}, own {o}")),
            Err(e) => Err(e),
        },
    );
    // the list back exactly as aibd wrote it
    let p = d.list_path();
    let tmp = p.with_extension("json.accept");
    std::fs::write(&tmp, &list_bytes)
        .and_then(|()| std::fs::rename(&tmp, &p))
        .map_err(|e| format!("restore list: {e}"))?;
    r.check(
        "B2-L4 guide still ok",
        host::step_is(&d.guide()?, "host_reach", Some(true), "ok"),
    );

    // f163c L1 / 6770f pin: the same name put back for another address is not reached until
    // checked again (the guide reads only; nothing connects here)
    let moved = Pinned {
        hostname: host::VOID_ADDR.into(),
        ..real.clone()
    };
    d.set_list(Some(vec![host::entry(&moved)]))?;
    r.check(
        "B2-L4b same name, other address",
        host::step_is(&d.guide()?, "host_reach", Some(false), "not_yet"),
    );
    std::fs::write(&tmp, &list_bytes)
        .and_then(|()| std::fs::rename(&tmp, &p))
        .map_err(|e| format!("restore list: {e}"))?;
    r.check(
        "B2-L4b list back",
        host::step_is(&d.guide()?, "host_reach", Some(true), "ok"),
    );

    if keep_host {
        r.note(
            "B2-L5",
            format!("--keep-host: {target} stays added (data folder kept)"),
        );
        return Ok(());
    }
    let removed = with_fingerprint(
        d,
        &json!({"type": "test_host_remove", "name": target}),
        "收回測試機",
    )?;
    r.check(
        "B2-L5 removed",
        if removed.code == 200 && removed.json["done"] == json!(true) {
            Ok(format!("{target} removed"))
        } else {
            Err(format!("http {} {}", removed.code, removed.json))
        },
    );
    let (after, _) = own_check(&ssh, work, &real, &d.key_path())?;
    r.check(
        "B2-L5 key no longer gets in",
        if after == "no_answer" {
            Ok("own ssh no_answer".into())
        } else {
            Err(format!("own ssh still {after}"))
        },
    );
    let g = d.guide()?;
    r.check(
        "B2-L5 guide host_add",
        host::step_is(&g, "host_add", Some(false), "none"),
    );
    r.check(
        "B2-L5 guide host_reach",
        host::step_is(&g, "host_reach", Some(false), "after_add"),
    );
    Ok(())
}

fn run(args: &Args, work: &Path, r: &mut Receipt, f: &mut Found) -> Result<(), String> {
    let mut d = Aibd::start(&args.aibd, work)?;
    r.pass("start", format!("aibd on {}", d.addr));
    let paired = d.pair()?;
    r.pass("pair", paired);

    let g = d.guide()?;
    f.b2_built = host::built(&g, "host_reach")?;
    for id in ["host_reach", "host_handoff", "site_first"] {
        r.note(&format!("guide {id}"), host::why_of(&g, id)?);
    }
    if f.b2_built {
        b2_without_machine(&d, r)?;
        if let Some(t) = &args.target {
            b2_on_machine(&d, work, t, args.keep_host, r)?;
        } else {
            r.note(
                "B2-L",
                "no --target: the live part was not run (not a pass)",
            );
        }
    } else {
        r.note(
            "B2",
            "host_reach = next_version: this aibd does not build B2 (exit 3)",
        );
    }

    // B3: probed only
    let b3 = d.act(
        &json!({"type": "managed_host_candidates", "kind": "test"}),
        30,
    )?;
    r.note(
        "B3",
        if b3.code == 200 {
            format!("managed_host_candidates answers: {}", b3.json)
        } else {
            format!("managed_host_candidates http {}: not built", b3.code)
        },
    );
    d.finish();
    Ok(())
}

fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    if raw.iter().any(|a| a == "-h" || a == "--help") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let args = match parse_args(&raw) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    // a space in the path on purpose (ebab8 22:33): the owner's data folder has one
    let work = daemon::spaced_root().join(format!("aib-accept-host-{}", std::process::id()));
    println!("WORK {}", work.display());
    // ebab8 11-28 21:55: the AIB home of this run is printed and must be apart from the owner's;
    // if it is not (or the owner's cannot be read), no aibd is started
    if let Err(e) = daemon::home_check(&work) {
        eprintln!("refused: {e}");
        println!("ACCEPT_FAIL environment");
        return ExitCode::from(2);
    }
    if let Err(e) = std::fs::create_dir_all(&work) {
        eprintln!("work folder: {e}");
        return ExitCode::from(2);
    }
    println!(
        "aib-accept-host {} os={} aibd={} target={}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        args.aibd.display(),
        args.target.as_deref().unwrap_or("-")
    );
    let mut r = Receipt::default();
    let mut f = Found::default();
    let res = run(&args, &work, &mut r, &mut f);
    let code = match res {
        Err(e) => {
            r.fail("environment", e);
            2
        }
        Ok(()) if r.failed > 0 => 1,
        Ok(()) if !f.b2_built => 3,
        Ok(()) => 0,
    };
    println!("{}", r.last_line());
    if code == 3 {
        println!("ACCEPT_NOT_BUILT B2");
    }
    // a live run that did not pass keeps its folder: the key a machine may still accept is there
    if let (Some(t), true) = (&args.target, code != 0) {
        println!(
            "如果 {t} 已經加上(授權行還在那台):到頁面「加一台測試機」按收回;鑰匙在下面這個資料夾"
        );
    }
    if args.keep || (args.target.is_some() && code != 0) {
        println!("kept {}", work.display());
    } else {
        let _ = std::fs::remove_dir_all(&work);
    }
    ExitCode::from(code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use aib_accept::daemon::{run_env, run_home};

    /// 3e53b L1 / ebab8 21:55: every home the aibd under test may read is inside the work
    /// folder, and nothing else of the person's environment is handed over
    #[test]
    fn the_aibd_gets_only_the_run_s_homes() {
        let work = PathBuf::from("/var/tmp/aib-accept-host-7");
        let env = run_env(&work);
        for k in [
            "HOME",
            "USERPROFILE",
            "CODEX_HOME",
            "EZ2_AIB_STATE_ROOT",
            "EZ2_AIB_HOME",
            "TMPDIR",
            "TEMP",
            "TMP",
        ] {
            let v = env
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| PathBuf::from(v))
                .unwrap_or_else(|| panic!("reason: {k} not set"));
            assert!(
                v.starts_with(&work),
                "reason: {k} outside the work folder: {}",
                v.display()
            );
        }
        let names: Vec<&str> = env.iter().map(|(n, _)| *n).collect();
        for never in [
            "SSH_AUTH_SOCK",
            "CLAUDE_CONFIG_DIR",
            "AIB_SEAT_TOKEN",
            "AIB_SEAT_TOKEN_FILE",
            "XDG_CONFIG_HOME",
        ] {
            assert!(!names.contains(&never), "reason: {never} handed over");
        }
        let real = PathBuf::from(if cfg!(windows) {
            "C:\\Users\\someone"
        } else {
            "/Users/someone"
        });
        assert!(
            host::home_is_apart(&run_home(&daemon::work_root().join("x")), Some(&real)).is_ok()
        );
        daemon::homes_in(&work, &env).unwrap();
        let spaced = daemon::spaced_root();
        assert!(
            spaced.to_string_lossy().contains(' ') && spaced.starts_with(daemon::work_root()),
            "reason: work_folder_has_no_space {}",
            spaced.display()
        );
        let mut moved = env.clone();
        for (k, v) in moved.iter_mut() {
            if *k == "CODEX_HOME" {
                *v = real.join(".codex").into();
            }
        }
        assert!(
            daemon::homes_in(&work, &moved)
                .unwrap_err()
                .contains("CODEX_HOME"),
            "reason: codex_home_outside_passed"
        );
        let short: Vec<_> = env
            .into_iter()
            .filter(|(k, _)| *k != "USERPROFILE")
            .collect();
        assert!(
            daemon::homes_in(&work, &short).is_err(),
            "reason: missing_home_passed"
        );
    }
}
