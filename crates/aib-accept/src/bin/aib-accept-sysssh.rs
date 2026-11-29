//! `aib-accept-sysssh`: aibd's round to the test machines (`GET /api/v1/hosts`) starts the
//! system's own ssh by its full path, never one found on PATH (ebab8 11-29 00:00, 08de5
//! b79322f39c `host_ssh::system_ssh()`; 3e53b: a program of the same account put first on PATH
//! must not be run). The same on Windows and macOS.
//!
//! The run's lease hosts file names one machine at a documentation address (192.0.2.1): the
//! system ssh cannot reach it and aibd answers offline, why "ssh failed".
//!
//! - **S1** aibd started with the run's system PATH (no OpenSSH folder on Windows): the hosts
//!   read answers why "ssh failed" (a system ssh ran; "no exit status" / "no system ssh on this
//!   computer" = none ran, nothing measured); the ssh started are counted (a NOTE: a short-lived
//!   one can fall between two looks of the watch).
//! - **P2** a copy named sh first on PATH: the "local" machine's probe must not run it (08de5
//!   595d0e7aed: /bin/sh).
//! - **P1** a copy of this program named ssh first on that PATH: aibd must not run it (it writes
//!   a marker beside itself and exits 97, so its answer can never read "ssh failed") and must
//!   still answer "ssh failed" from the system ssh.
//!
//! Red on a head whose hosts.rs looks ssh up on PATH (andymini, a24038df4f: P1 ran the planted
//! copy, why "rc 97, no status answer").

use aib_accept::daemon::{self, work_root, Aibd};
use aib_accept::{aiwatch, Receipt};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "aib-accept-sysssh --aibd PATH [--keep]\n  \
    --aibd  the aibd binary to accept (a build of the head under test)\n  \
    --keep  keep the work folder (aibd's logs and data) and print where it is";
/// The program a round to the test machines starts.
const SSH: &[&str] = &["ssh"];
/// The programs planted first on aibd's PATH: ssh (a test machine) and sh (a machine whose ssh
/// is "local", 08de5 595d0e7aed /bin/sh). Each writes `planted-<name>-ran` beside itself.
const PLANTED: &[&str] = &["ssh", "sh"];
/// The planted ssh's exit code (andymini 1ded940a6: with 255 its answer read "ssh failed" too).
const PLANTED_RC: u8 = 97;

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

/// The lease hosts file aibd's `GET /api/v1/hosts` reads (aib_lease::hosts::config_path):
/// one machine at a documentation address, never reached.
fn write_hosts_file(work: &Path) -> Result<(), String> {
    let p = daemon::aib_home(work).join("hosts.json");
    std::fs::create_dir_all(daemon::aib_home(work)).map_err(|e| format!("aib home: {e}"))?;
    std::fs::write(
        &p,
        json!({"hosts": [
            {"name": "accept-void", "ssh": "accept@192.0.2.1"},
            {"name": "accept-local", "ssh": "local"}
        ]})
        .to_string(),
    )
    .map_err(|e| format!("hosts file: {e}"))
}

/// The ssh programs started while `f` runs (the watch looks every 300 ms).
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

/// The first machine's why in a hosts answer.
fn why_of(json: &Value) -> String {
    json.get("hosts")
        .and_then(|h| h.get(0))
        .and_then(|h| h.get("why"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

/// A system ssh ran and the documentation address did not answer.
fn ssh_ran(code: u16, why: &str) -> Result<String, String> {
    if code == 200 && why == "ssh failed" {
        Ok(format!(
            "why {why:?} (the documentation address did not answer)"
        ))
    } else {
        Err(format!("http {code} why {why:?}: no system ssh was run"))
    }
}

/// The run's system PATH: what daemon::run_env gives aibd (no OpenSSH folder on Windows).
fn system_path() -> String {
    if cfg!(windows) {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        format!("{root}\\System32;{root}")
    } else {
        "/usr/bin:/bin:/usr/sbin:/sbin".into()
    }
}

fn run(args: &Args, work: &Path, r: &mut Receipt) -> Result<(), String> {
    write_hosts_file(work)?;

    // S1: the run's own system PATH
    let data = work.join("data");
    std::fs::create_dir_all(&data).map_err(|e| format!("data folder: {e}"))?;
    let mut d = Aibd::start_in(&args.aibd, work, &data, "aibd", &[])?;
    r.pass("S1 start", format!("aibd on {}", d.addr));
    r.pass("S1 pair", d.pair()?);
    let t0 = std::time::Instant::now();
    let (a, n) = ssh_during(|| d.call("GET", "/api/v1/hosts", None, 60))?;
    let ms = t0.elapsed().as_millis();
    let a = a?;
    let why = why_of(&a.json);
    r.note(
        "S1 hosts answer",
        format!("http {}; {ms} ms; why {why:?}; {n} ssh started", a.code),
    );
    r.check("S1 the system ssh was run", ssh_ran(a.code, &why));
    d.finish();

    // P1: a planted ssh first on that PATH
    let bait = work.join("bait");
    std::fs::create_dir_all(&bait).map_err(|e| format!("bait folder: {e}"))?;
    let me = std::env::current_exe().map_err(|e| format!("this program: {e}"))?;
    for name in PLANTED {
        let fake = bait.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
        std::fs::copy(&me, &fake).map_err(|e| format!("planted {name}: {e}"))?;
    }
    let sep = if cfg!(windows) { ";" } else { ":" };
    let path = format!("{}{sep}{}", bait.display(), system_path());
    let data = work.join("data-planted");
    std::fs::create_dir_all(&data).map_err(|e| format!("planted data folder: {e}"))?;
    let mut d = Aibd::start_in(&args.aibd, work, &data, "planted", &[("PATH", &path)])?;
    r.pass("P1 start", format!("aibd on {}, PATH {path}", d.addr));
    r.pass("P1 pair", d.pair()?);
    let t0 = std::time::Instant::now();
    let a = d.call("GET", "/api/v1/hosts", None, 60)?;
    let ms = t0.elapsed().as_millis();
    let why = why_of(&a.json);
    r.note(
        "P1 hosts answer",
        format!("http {}; {ms} ms; why {why:?}", a.code),
    );
    r.check("P1 the planted ssh was not run", not_run(&bait, "ssh"));
    r.check("P1 the system ssh was run", ssh_ran(a.code, &why));
    // P2: the "local" machine's probe is the system's /bin/sh (none on Windows: a NOTE)
    let local = a
        .json
        .get("hosts")
        .and_then(Value::as_array)
        .and_then(|h| {
            h.iter()
                .find(|m| m.get("name") == Some(&json!("accept-local")))
        })
        .cloned()
        .unwrap_or(Value::Null);
    r.note(
        "P2 local machine answer",
        format!(
            "state {}; why {}",
            local.get("state").unwrap_or(&Value::Null),
            local.get("why").unwrap_or(&Value::Null)
        ),
    );
    if cfg!(windows) {
        // aibd's local probe is /bin/sh, which Windows has not: P2 would always pass (3e53b N1)
        r.note(
            "P2 the planted sh was not run",
            format!("n/a on Windows (no /bin/sh); {:?}", not_run(&bait, "sh")),
        );
    } else {
        r.check("P2 the planted sh was not run", not_run(&bait, "sh"));
    }
    d.finish();
    Ok(())
}

/// The marker a planted `name` writes beside itself.
fn mark_name(name: &str) -> String {
    format!("planted-{name}-ran")
}

/// No marker from the planted `name`.
fn not_run(bait: &Path, name: &str) -> Result<String, String> {
    match std::fs::read_to_string(bait.join(mark_name(name))) {
        Ok(argv) => Err(format!("aibd ran the planted {name}: {}", argv.trim())),
        Err(_) => Ok("no marker".into()),
    }
}

/// Run as a planted program: write who ran it beside this copy and exit [`PLANTED_RC`] (not
/// ssh's 255, so aibd's answer for it is "rc 97, no status answer", never "ssh failed").
fn planted_run() -> Option<ExitCode> {
    let me = std::env::current_exe().ok()?;
    let stem = me.file_stem()?.to_str()?.to_string();
    if !PLANTED.contains(&stem.as_str()) {
        return None;
    }
    let argv: Vec<String> = std::env::args().collect();
    let _ = std::fs::write(me.with_file_name(mark_name(&stem)), argv.join(" "));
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
    let work = work_root().join(format!("aib-accept-sysssh-{}", std::process::id()));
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
        "aib-accept-sysssh {} os={} aibd={}",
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
    fn only_a_system_ssh_that_ran_passes() {
        assert!(ssh_ran(200, "ssh failed").is_ok());
        for why in [
            "no exit status",
            "no system ssh on this computer",
            "rc 97, no status answer",
            "no answer in 15 s",
            "",
        ] {
            assert!(ssh_ran(200, why).is_err(), "{why}");
        }
        assert!(ssh_ran(403, "ssh failed").is_err());
    }

    #[test]
    fn a_marker_is_a_run() {
        let d = std::env::temp_dir().join(format!("aib-accept-sysssh-t-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        assert!(not_run(&d, "sh").is_ok());
        std::fs::write(d.join(mark_name("sh")), "sh -c x").unwrap();
        assert!(not_run(&d, "sh").is_err());
        assert!(not_run(&d, "ssh").is_ok());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_planted_code_is_not_ssh_s() {
        assert_ne!(PLANTED_RC, 255);
        assert_ne!(PLANTED_RC, 0);
    }

    #[test]
    fn why_is_read_from_the_first_machine() {
        let j = json!({"hosts": [{"name": "accept-void", "why": "ssh failed"}]});
        assert_eq!(why_of(&j), "ssh failed");
        assert_eq!(why_of(&json!({"hosts": []})), "");
    }

    #[test]
    fn the_system_path_has_no_openssh_folder() {
        assert!(!system_path().to_ascii_lowercase().contains("openssh"));
    }

    #[test]
    fn args_need_the_aibd() {
        assert!(parse_args(&[]).is_err());
        assert!(parse_args(&["--aibd".into(), "x".into(), "--keep".into()]).is_ok_and(|a| a.keep));
        assert!(parse_args(&["--what".into()]).is_err());
    }
}
