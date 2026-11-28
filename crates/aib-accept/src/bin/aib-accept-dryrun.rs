//! `aib-accept-dryrun`: 預覽試跑 (DESIGN-preview-dryrun-ebab8-1128 r1; 08de5 pvtry59 3895d9fb18a)
//! accepted from outside on a built aibd, the same on Windows and macOS.
//!
//! Two aibd of the build under test on one work folder: a parent, and a preview it would have
//! started (`AIBD_PREVIEW=1`, `AIBD_PREVIEW_ID=pv_accept`, its data at
//! `<parent data>/previews/pv_accept/data`). The script pairs both itself and walks:
//!
//! - **D0** the preview says it is one (`GET /api/v1/health`); a switch left from before the preview's start is removed at start; the page reads
//!   `dryrun_state` off.
//! - **D1** the parent's switch route takes the start-up token only (a page: 403
//!   `preview_dryrun_terminal_only`), only `{"on": bool}` (400 `invalid_request`), never inside
//!   the preview (409 `in_preview`); nothing is written by a refusal.
//! - **D2** `on` writes the switch; the preview reads it on, `until` = the parent's, two hours.
//! - **D3** while dry, every JSON answer carries `dry_run: true`; a read act listed in RUNS_DRY
//!   runs; an act not listed (`seat_open`), a refused kind (`owner_batch`), a write route
//!   (`POST /api/v1/pair/codes`, a session `DELETE`) and the pairing confirm answer 501
//!   `dry_run_unsupported` before they run; no seat is made. The page's reads (ebab8 23:34: cb11's
//!   (a)) are served: tree / previews 200; preview_up of a missing node, a doc, a seat's tree, log,
//!   diff answered as off, hosts 200 (its round runs fixed read-only commands; the ssh count is printed);
//!   only a pair code (it mints a credential) answers 501.
//! - **D4** while dry nothing in the preview's data folder changes (each file's bytes and time),
//!   the switch aside.
//! - **D5** the switch for another preview id, turned on more than two hours ago, or in the
//!   future, is off.
//! - **D6** `off` removes it; the preview reads off and opens no 501 again.
//!
//! Not measured here (named on the receipt): an act with a plan (clean / perf apply) asked while
//! dry needs the owner's fingerprint key at start (owner_ok::set_presence); the unit tests and
//! knives DRK23–33 cover the ticket side.
//!
//! No AI program is started (watched as in the other scripts). Exit: 0 every check passed;
//! 1 a check failed; 2 usage or a broken environment.

use aib_accept::daemon::{self, work_root, Aibd};
use aib_accept::{aiwatch, Answer, Receipt};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "aib-accept-dryrun --aibd PATH [--keep]\n  \
    --aibd  the aibd binary to accept (a build of the head under test)\n  \
    --keep  keep the work folder (both aibd's logs and data) and print where it is";
/// The marker the planted ssh writes beside itself when something runs it.
const PLANTED_MARK: &str = "planted-ssh-ran";
/// The planted ssh's exit code (andymini 1ded940a6: with 255 its answer read "ssh failed" too).
const PLANTED_RC: u8 = 97;

/// The preview's id (preview::valid_id: `pv_` and lower case / digits / `_`).
const PV: &str = "pv_accept";
/// The switch's file in the preview's data folder (dryrun::FILE).
const SWITCH: &str = "dryrun";
/// dryrun::ON_SECS.
const ON_SECS: u64 = 2 * 3_600;
/// dryrun::UNSUPPORTED.
const UNSUPPORTED: &str = "dry_run_unsupported";
/// The program a round to the test machines starts.
const SSH: &[&str] = &["ssh"];

struct Args {
    aibd: PathBuf,
    keep: bool,
}

fn parse_args(a: &[String]) -> Result<Args, String> {
    let (mut aibd, mut keep) = (None, false);
    let mut it = a.iter();
    while let Some(x) = it.next() {
        match x.as_str() {
            "--aibd" => aibd = it.next().map(PathBuf::from),
            "--keep" => keep = true,
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(Args {
        aibd: aibd.ok_or("--aibd is required")?,
        keep,
    })
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The switch's text as the parent writes it (dryrun::switch_text).
fn switch_text(id: &str, at: u64) -> String {
    format!("{}\n", json!({"id": id, "on_at": at}))
}

fn reason(a: &Answer) -> &str {
    a.json["reason"]
        .as_str()
        .or_else(|| a.json["code"].as_str())
        .unwrap_or("")
}

/// A refusal before anything ran: `code` and `why` exactly.
fn want(a: &Answer, code: u16, why: &str) -> Result<String, String> {
    if a.code == code && reason(a) == why {
        Ok(format!("http {code} {why}"))
    } else {
        Err(format!(
            "want http {code} {why}, got http {} {}",
            a.code, a.json
        ))
    }
}

/// While dry: 501 `dry_run_unsupported`, marked.
fn want_501(a: &Answer) -> Result<String, String> {
    want(a, 501, UNSUPPORTED).and_then(|ok| marked(a).map(|_| ok))
}

fn marked(a: &Answer) -> Result<(), String> {
    if a.json["dry_run"] == json!(true) {
        Ok(())
    } else {
        Err(format!(
            "http {} answer has no dry_run: true: {}",
            a.code, a.json
        ))
    }
}

/// What the page reads: (dry_run, until).
fn state(d: &Aibd) -> Result<(bool, Option<u64>), String> {
    let a = d.act(&json!({"type": "dryrun_state"}), 30)?;
    if a.code != 200 {
        return Err(format!("dryrun_state: http {} {}", a.code, a.json));
    }
    let on = a.json["dry_run"]
        .as_bool()
        .ok_or_else(|| format!("dryrun_state has no dry_run: {}", a.json))?;
    Ok((on, a.json["until"].as_u64()))
}

fn want_state(d: &Aibd, on: bool) -> Result<String, String> {
    match state(d)? {
        (o, u) if o == on => Ok(format!("dryrun_state dry_run={o} until={u:?}")),
        (o, u) => Err(format!("dryrun_state dry_run={o} until={u:?}, want {on}")),
    }
}

fn seats_count(d: &Aibd) -> Result<usize, String> {
    let a = d.call("GET", "/api/v1/seats", None, 30)?;
    Ok(a.json["seats"].as_array().map_or(0, Vec::len))
}

/// Every file of a folder: relative name → (its bytes, modified time in nanoseconds).
type Snap = BTreeMap<String, (Vec<u8>, u128)>;

/// Every file under `dir`, byte for byte (ebab8 23:29: the folder before and after, each file
/// the same bytes).
fn snapshot(dir: &Path) -> Snap {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() {
                stack.push(p);
                continue;
            }
            let t = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos());
            let name = p
                .strip_prefix(dir)
                .map(|r| r.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
            out.insert(name, (std::fs::read(&p).unwrap_or_default(), t));
        }
    }
    out
}

/// The names that differ between two snapshots, `skip` aside.
fn changed(a: &Snap, b: &Snap, skip: &[&str]) -> Vec<String> {
    let mut names: Vec<&String> = a.keys().chain(b.keys()).collect();
    names.sort();
    names.dedup();
    names
        .into_iter()
        .filter(|n| !skip.contains(&n.as_str()) && a.get(*n) != b.get(*n))
        .cloned()
        .collect()
}

fn write_switch(pv_data: &Path, text: &str) -> Result<(), String> {
    let p = pv_data.join(SWITCH);
    let tmp = pv_data.join("dryrun.accept");
    std::fs::write(&tmp, text)
        .and_then(|()| std::fs::rename(&tmp, &p))
        .map_err(|e| format!("write switch: {e}"))
}

/// `f` run while the process list is read every 300 ms: what it gave, and how many ssh
/// processes that were not there before it came up meanwhile (3e53b C3: a read while dry
/// reaches no machine).
fn ssh_during<T>(f: impl FnOnce() -> T) -> Result<(T, usize), String> {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    let base = aiwatch::named_now(SSH)?;
    let stop = Arc::new(AtomicBool::new(false));
    let seen = Arc::new(Mutex::new(std::collections::BTreeSet::new()));
    let (s2, n2) = (stop.clone(), seen.clone());
    let t = std::thread::spawn(move || {
        while !s2.load(Ordering::SeqCst) {
            if let Ok(now) = aiwatch::named_now(SSH) {
                if let Ok(mut n) = n2.lock() {
                    n.extend(now.difference(&base).copied());
                }
            }
            daemon::pause(300);
        }
    });
    let out = f();
    daemon::pause(1_000);
    stop.store(true, Ordering::SeqCst);
    let _ = t.join();
    let n = seen.lock().map(|n| n.len()).unwrap_or(0);
    Ok((out, n))
}

/// The lease hosts file aibd's `GET /api/v1/hosts` reads (aib_lease::hosts::config_path):
/// one machine at a documentation address, so a round off dry starts an ssh that answers
/// nothing.
fn write_hosts_file(work: &Path) -> Result<(), String> {
    let p = daemon::aib_home(work).join("hosts.json");
    std::fs::create_dir_all(daemon::aib_home(work)).map_err(|e| format!("aib home: {e}"))?;
    std::fs::write(
        &p,
        json!({"hosts": [{"name": "accept-void", "ssh": "accept@192.0.2.1"}]}).to_string(),
    )
    .map_err(|e| format!("hosts file: {e}"))
}

fn ctl(d: &Aibd, body: &Value) -> Result<Answer, String> {
    d.call_token(
        "POST",
        &format!("/api/v1/previews/{PV}/dryrun"),
        Some(body),
        30,
    )
}

fn run(args: &Args, work: &Path, r: &mut Receipt) -> Result<(), String> {
    let data = work.join("data");
    let pv_data = data.join("previews").join(PV).join("data");
    std::fs::create_dir_all(&pv_data).map_err(|e| format!("preview folder: {e}"))?;
    // D0: a switch from before the preview started (another build of the same id)
    write_switch(&pv_data, &switch_text(PV, now()))?;
    write_hosts_file(work)?;

    let mut parent = Aibd::start_in(&args.aibd, work, &data, "parent", &[])?;
    r.pass("start parent", format!("aibd on {}", parent.addr));
    r.pass("pair parent", parent.pair()?);
    let mut pv = Aibd::start_in(
        &args.aibd,
        work,
        &pv_data,
        "preview",
        &[
            ("AIBD_PREVIEW", "1"),
            ("AIBD_PREVIEW_ID", PV),
            ("AIBD_PREVIEW_NAME", "accept"),
        ],
    )?;
    r.pass("start preview", format!("aibd on {}, id {PV}", pv.addr));
    r.check(
        "D0 left switch removed at start",
        if pv_data.join(SWITCH).exists() {
            Err("the switch written before the start is still there".into())
        } else {
            Ok("removed".into())
        },
    );
    r.pass("pair preview", pv.pair()?);
    r.check("D0 page reads off", want_state(&pv, false));
    let info = pv.call("GET", "/api/v1/health", None, 30)?;
    r.check(
        "D0 preview says it is one",
        if info.json["preview"] == json!(true) && info.json["preview_id"] == json!(PV) {
            Ok(format!("preview {PV}"))
        } else {
            Err(format!(
                "info: http {} preview={} id={}",
                info.code, info.json["preview"], info.json["preview_id"]
            ))
        },
    );

    // D1: who may turn it on
    let a = parent.call(
        "POST",
        &format!("/api/v1/previews/{PV}/dryrun"),
        Some(&json!({"on": true})),
        30,
    )?;
    r.check(
        "D1 page refused",
        // the guard refuses a page's write before the route (page_write_not_allowed); the
        // route's own refusal is preview_dryrun_terminal_only (andymini 3895 run: the guard's)
        want(&a, 403, "page_write_not_allowed")
            .or_else(|_| want(&a, 403, "preview_dryrun_terminal_only")),
    );
    let a = ctl(&parent, &json!({"on": true, "for": "x"}))?;
    r.check("D1 extra key refused", want(&a, 400, "invalid_request"));
    let a = ctl(&parent, &json!({"on": "yes"}))?;
    r.check("D1 not a bool refused", want(&a, 400, "invalid_request"));
    let a = ctl(&pv, &json!({"on": true}))?;
    r.check("D1 inside the preview refused", want(&a, 409, "in_preview"));
    r.check(
        "D1 refusals wrote nothing",
        if pv_data.join(SWITCH).exists() {
            Err("a switch file is there after refusals only".into())
        } else {
            Ok("no switch file".into())
        },
    );
    r.check("D1 page still reads off", want_state(&pv, false));

    // D2: on
    let t0 = now();
    let a = ctl(&parent, &json!({"on": true}))?;
    let until = a.json["until"].as_u64();
    r.check(
        "D2 parent turns it on",
        match (a.code, until) {
            (200, Some(u))
                if a.json["dry_run"] == json!(true)
                    && u >= t0 + ON_SECS
                    && u <= now() + ON_SECS =>
            {
                Ok(format!("http 200 until now+{}s", u - t0))
            }
            _ => Err(format!("http {} {}", a.code, a.json)),
        },
    );
    r.check(
        "D2 preview reads on",
        state(&pv).and_then(|(on, u)| {
            if on && u == until {
                Ok(format!("dry_run=true until={u:?} = the parent's"))
            } else {
                Err(format!("dry_run={on} until={u:?}, parent said {until:?}"))
            }
        }),
    );

    // D3 / D4: while dry
    let seats_before = seats_count(&pv)?;
    let before = snapshot(&pv_data);
    let g = pv.call("GET", "/api/v1/seats", None, 30)?;
    r.check(
        "D3 a read is marked",
        if g.code == 200 {
            marked(&g).map(|()| "GET /api/v1/seats 200, dry_run: true".into())
        } else {
            Err(format!("http {}", g.code))
        },
    );
    let a = pv.act(&json!({"type": "drive_status"}), 30)?;
    r.check(
        "D3 a listed read act runs",
        if a.code == 200 {
            marked(&a).map(|()| "drive_status 200, dry_run: true".into())
        } else {
            Err(format!("drive_status: http {} {}", a.code, a.json))
        },
    );
    let a = pv.act(
        &json!({"type": "seat_open", "provider": "claude", "mode": "safe", "persona_uid": "aib000", "idem_key": "dry-1"}),
        60,
    )?;
    r.check("D3 seat_open not listed", want_501(&a));
    let a = pv.act(&json!({"type": "owner_batch", "acts": []}), 30)?;
    r.check("D3 owner_batch refused", want_501(&a));
    let a = pv.act(&json!({"type": "message_read", "id": "x"}), 30)?;
    r.check("D3 message_read (a read mark) not listed", want_501(&a));
    let a = pv.act(&json!({}), 30)?;
    r.check("D3 an act with no type", want_501(&a));
    let a = pv.call_token("POST", "/api/v1/pair/codes", None, 30)?;
    r.check("D3 a write route (pair codes)", want_501(&a));
    let a = pv.call_token(
        "POST",
        "/api/v1/pair/codes/x/confirm",
        Some(&json!({"short_code": "000000"})),
        30,
    )?;
    r.check("D3 pairing confirm", want_501(&a));
    // as the start-up token: a page may not DELETE at all (the guard's 403 comes first)
    let a = pv.call_token("DELETE", "/api/v1/sessions/ses_accept_none", None, 30)?;
    r.check("D3 a session DELETE", want_501(&a));
    // ebab8 23:34 (cb11's (a), 49a1's tables): the page's reads are served while dry, their side
    // writes wait; only pair_code is refused
    for path in ["/api/v1/tree", "/api/v1/previews"] {
        let a = pv.call("GET", path, None, 30)?;
        r.check(
            &format!("D3 GET {path} served"),
            if a.code == 200 {
                marked(&a).map(|()| "http 200, dry_run: true".into())
            } else {
                Err(format!("http {} {}", a.code, a.json))
            },
        );
    }
    // a node, a doc and a seat that are not there: answered as off (4xx), not refused while dry
    // (preview_up needs ?node=: without it axum's own 400 is plain text)
    for path in [
        "/api/v1/preview_up?node=node_accept_none",
        "/api/v1/doc",
        "/api/v1/seats/seat_accept_none/tree",
        "/api/v1/seats/seat_accept_none/tree/log",
        "/api/v1/seats/seat_accept_none/tree/diff",
    ] {
        let a = pv.call("GET", path, None, 30)?;
        r.check(
            &format!("D3 GET {path} served"),
            if a.code != 501 && reason(&a) != UNSUPPORTED {
                marked(&a).map(|()| format!("http {} (not 501), dry_run: true", a.code))
            } else {
                Err(format!("http {} {}", a.code, a.json))
            },
        );
    }
    // hosts: read as off (a round to the machines runs only fixed read-only commands, 3e53b
    // 23:29); the folder is still compared in D4
    let t0 = std::time::Instant::now();
    let (a, n) = ssh_during(|| pv.call("GET", "/api/v1/hosts", None, 60))?;
    let ms = t0.elapsed().as_millis();
    let a = a?;
    // what aibd said of the run's one machine and how long it took: an ssh that ran and failed
    // fast between two looks of the watch still shows here (3e53b 23:52, andywin 0 / andymini 1)
    let h0 = a.json.get("hosts").and_then(|h| h.get(0));
    r.note(
        "D3 hosts answer",
        format!(
            "{ms} ms; state {}; why {}",
            h0.and_then(|h| h.get("state"))
                .unwrap_or(&serde_json::Value::Null),
            h0.and_then(|h| h.get("why"))
                .unwrap_or(&serde_json::Value::Null)
        ),
    );
    // the system ssh started and the documentation address did not answer: "ssh failed"; a run
    // whose ssh never started ("no exit status" before 08de5 b79322f39c, "no system ssh on this
    // computer" after) has measured no round to the machines (3e53b 00:02)
    let why = h0
        .and_then(|h| h.get("why"))
        .and_then(Value::as_str)
        .unwrap_or("");
    r.check(
        "D3 GET /api/v1/hosts served",
        if a.code == 200 && why == "ssh failed" {
            marked(&a).map(|()| format!("http 200, dry_run: true, why {why:?}, {n} ssh started"))
        } else if a.code == 200 {
            Err(format!(
                "http 200 but why {why:?}: no ssh was run, nothing measured"
            ))
        } else {
            Err(format!("http {} {}", a.code, a.json))
        },
    );
    let a = pv.call_token("GET", "/api/v1/pair/codes/pc_accept_none", None, 30)?;
    r.check(
        "D3 GET pair code refused (mints a credential)",
        want_501(&a),
    );
    r.note(
        "D3 node preview tree",
        "GET /api/v1/nodes/{id}/preview-tree needs a git worktree fixture: not measured here; preview_up::tests (08de5 DRK38)",
    );
    let seats_after = seats_count(&pv)?;
    r.check(
        "D3 no seat made",
        if seats_before == seats_after {
            Ok(format!("seats {seats_before} → {seats_after}"))
        } else {
            Err(format!("seats {seats_before} → {seats_after}"))
        },
    );
    let after = snapshot(&pv_data);
    let diff = changed(&before, &after, &[SWITCH]);
    r.check(
        "D4 nothing written while dry",
        if diff.is_empty() {
            Ok(format!("{} files, none changed", after.len()))
        } else {
            Err(format!("changed: {}", diff.join(", ")))
        },
    );
    // the names, so the two platforms' counts can be set side by side (andymini 20, andywin 15)
    let names: Vec<_> = after.keys().cloned().collect();
    for (i, part) in names.chunks(6).enumerate() {
        r.note(&format!("D4 files compared {}", i + 1), part.join(" "));
    }
    r.note(
        "D4 planned acts",
        "clean_apply / clean_empty / perf_apply asked while dry need the owner's fingerprint key at start (owner_ok::set_presence): not measured here; unit tests + DRK23–33",
    );

    // D5: a switch that is not this preview's, or not in its time
    for (step, text) in [
        ("D5 another id is off", switch_text("pv_other", now())),
        (
            "D5 past two hours is off",
            switch_text(PV, now().saturating_sub(ON_SECS + 5)),
        ),
        ("D5 in the future is off", switch_text(PV, now() + 600)),
        ("D5 not JSON is off", "on\n".to_string()),
    ] {
        write_switch(&pv_data, &text)?;
        r.check(step, want_state(&pv, false));
    }
    let a = pv.call_token("POST", "/api/v1/pair/codes", None, 30)?;
    r.check(
        "D5 off: a write route runs again",
        if a.code != 501 && a.json.get("dry_run").is_none() {
            Ok(format!("http {}", a.code))
        } else {
            Err(format!("http {} {}", a.code, a.json))
        },
    );

    // D6: on again, then the parent turns it off
    let a = ctl(&parent, &json!({"on": true}))?;
    r.check(
        "D6 on again",
        if a.code == 200 {
            Ok("http 200".into())
        } else {
            Err(format!("http {} {}", a.code, a.json))
        },
    );
    r.check("D6 preview reads on", want_state(&pv, true));
    let a = ctl(&parent, &json!({"on": false}))?;
    r.check(
        "D6 parent turns it off",
        if a.code == 200 && a.json["dry_run"] == json!(false) {
            Ok("http 200 dry_run false".into())
        } else {
            Err(format!("http {} {}", a.code, a.json))
        },
    );
    r.check(
        "D6 switch file removed",
        if pv_data.join(SWITCH).exists() {
            Err("still there".into())
        } else {
            Ok("removed".into())
        },
    );
    r.check("D6 preview reads off", want_state(&pv, false));
    let ev = parent.call("GET", "/api/v1/events?limit=500", None, 30)?;
    let n = ev.json["events"].as_array().map_or(0, |e| {
        e.iter().filter(|e| e["type"] == "preview.dryrun").count()
    });
    r.check(
        "D6 parent journals each turn",
        if n == 3 {
            Ok("preview.dryrun × 3 (on, on, off)".into())
        } else {
            Err(format!("preview.dryrun × {n}, want 3"))
        },
    );
    pv.finish();
    parent.finish();
    // every run (3e53b N1 on 6e6047343: else a plain run would not stop a return to PATH)
    planted_ssh(args, work, r)?;
    Ok(())
}

/// P1 (ebab8 00:0x, 08de5's fix): a copy of this program named ssh, first on the PATH aibd is
/// started with, and no OpenSSH folder on it. The hosts read must start the system's ssh by its
/// full path: the copy writes [`PLANTED_MARK`] if anything runs it.
fn planted_ssh(args: &Args, work: &Path, r: &mut Receipt) -> Result<(), String> {
    let bait = work.join("bait");
    std::fs::create_dir_all(&bait).map_err(|e| format!("bait folder: {e}"))?;
    let me = std::env::current_exe().map_err(|e| format!("this program: {e}"))?;
    let fake = bait.join(if cfg!(windows) { "ssh.exe" } else { "ssh" });
    std::fs::copy(&me, &fake).map_err(|e| format!("planted ssh: {e}"))?;
    let sep = if cfg!(windows) { ";" } else { ":" };
    let sys = if cfg!(windows) {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        format!("{root}\\System32;{root}")
    } else {
        "/usr/bin:/bin:/usr/sbin:/sbin".into()
    };
    let path = format!("{}{sep}{sys}", bait.display());
    let data = work.join("data-planted");
    std::fs::create_dir_all(&data).map_err(|e| format!("planted data folder: {e}"))?;
    let mut d = Aibd::start_in(&args.aibd, work, &data, "planted", &[("PATH", &path)])?;
    r.pass("P1 start", format!("aibd on {}, PATH {path}", d.addr));
    r.pass("P1 pair", d.pair()?);
    let t0 = std::time::Instant::now();
    let a = d.call("GET", "/api/v1/hosts", None, 60)?;
    let ms = t0.elapsed().as_millis();
    let h0 = a.json.get("hosts").and_then(|h| h.get(0));
    let why = h0
        .and_then(|h| h.get("why"))
        .and_then(Value::as_str)
        .unwrap_or("");
    r.note(
        "P1 hosts answer",
        format!("http {}; {ms} ms; why {why:?}", a.code),
    );
    let mark = bait.join(PLANTED_MARK);
    r.check(
        "P1 the planted ssh was not run",
        match std::fs::read_to_string(&mark) {
            Ok(argv) => Err(format!("aibd ran {}: {}", fake.display(), argv.trim())),
            Err(_) => Ok("no marker".into()),
        },
    );
    r.check(
        "P1 the system ssh was run",
        if a.code == 200 && why == "ssh failed" {
            Ok(format!(
                "why {why:?} (the documentation address did not answer)"
            ))
        } else {
            Err(format!("http {} why {why:?}", a.code))
        },
    );
    d.finish();
    Ok(())
}

/// Run as the planted ssh: write who ran it beside this copy and exit [`PLANTED_RC`] (not ssh's
/// 255, so aibd's answer for it is "rc 97, no status answer", never "ssh failed").
fn planted_run() -> Option<ExitCode> {
    let me = std::env::current_exe().ok()?;
    if me.file_stem()?.to_str()? != "ssh" {
        return None;
    }
    let argv: Vec<String> = std::env::args().collect();
    let _ = std::fs::write(me.with_file_name(PLANTED_MARK), argv.join(" "));
    Some(ExitCode::from(PLANTED_RC))
}

fn main() -> ExitCode {
    if let Some(rc) = planted_run() {
        return rc;
    }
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
    let work = work_root().join(format!("aib-accept-dryrun-{}", std::process::id()));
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
        "aib-accept-dryrun {} os={} aibd={}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        args.aibd.display()
    );
    let mut r = Receipt::default();
    let watch = match aiwatch::Watch::start() {
        Ok(w) => w,
        Err(e) => {
            eprintln!("process list: {e}");
            println!("ACCEPT_FAIL environment");
            return ExitCode::from(2);
        }
    };
    let ran = run(&args, &work, &mut r);
    let (line, none) = watch.finish().line();
    println!("{line}");
    let code = match ran {
        Err(e) => {
            r.fail("environment", e);
            2
        }
        Ok(()) => {
            if !none {
                r.fail("no AI program started", &line);
            }
            u8::from(r.failed > 0)
        }
    };
    println!("{}", r.last_line());
    if args.keep || code != 0 {
        println!("kept {}", work.display());
    } else {
        let _ = std::fs::remove_dir_all(&work);
    }
    ExitCode::from(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_switch_text_is_the_parents_shape() {
        let v: Value = serde_json::from_str(switch_text(PV, 7).trim()).unwrap();
        assert_eq!(v, json!({"id": PV, "on_at": 7}));
    }

    #[test]
    fn changed_names_a_new_a_gone_and_a_touched_file_but_not_the_skipped() {
        let a: Snap = [
            ("x".into(), (vec![1], 1)),
            ("y".into(), (vec![1], 1)),
            ("w".into(), (vec![1], 1)),
            (SWITCH.into(), (vec![1], 1)),
        ]
        .into();
        let b: Snap = [
            ("x".into(), (vec![1], 2)),
            ("z".into(), (vec![1], 1)),
            ("w".into(), (vec![2], 1)),
            (SWITCH.into(), (vec![9], 9)),
        ]
        .into();
        assert_eq!(changed(&a, &b, &[SWITCH]), vec!["w", "x", "y", "z"]);
        assert!(changed(&a, &a, &[]).is_empty());
    }

    #[test]
    fn a_501_needs_the_reason_and_the_mark() {
        let a = |code, j: Value| Answer {
            code,
            head: String::new(),
            json: j,
        };
        assert!(want_501(&a(501, json!({"reason": UNSUPPORTED, "dry_run": true}))).is_ok());
        assert!(want_501(&a(501, json!({"reason": UNSUPPORTED}))).is_err());
        assert!(want_501(&a(403, json!({"reason": UNSUPPORTED, "dry_run": true}))).is_err());
        assert!(want_501(&a(501, json!({"reason": "other", "dry_run": true}))).is_err());
    }

    #[test]
    fn the_preview_id_is_one_aibd_takes() {
        let r = PV.strip_prefix("pv_").unwrap();
        assert!(!r.is_empty() && r.len() <= 40);
        assert!(r
            .bytes()
            .all(|b| b.is_ascii_digit() || b.is_ascii_lowercase() || b == b'_'));
    }

    #[test]
    fn args_need_the_aibd() {
        assert!(parse_args(&[]).is_err());
        assert!(parse_args(&["--aibd".into(), "x".into(), "--keep".into()]).is_ok_and(|a| a.keep));
        assert!(parse_args(&["--what".into()]).is_err());
        // P1 always runs: there is no switch to leave it out
        assert!(parse_args(&["--aibd".into(), "x".into(), "--planted-ssh".into()]).is_err());
    }
}
