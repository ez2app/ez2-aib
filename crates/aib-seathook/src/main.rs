// SPDX-License-Identifier: Apache-2.0
//! aib-seathook — seat-side checks (see lib.rs).
//!
//!   aib-seathook pre-push [REMOTE [URL]]      git's pre-push hook; refs on standard input
//!   aib-seathook sheetguard [--warn] [--seats a,b] Claude Code PreToolUse hook (matcher Bash): the hook's JSON
//!                                              on standard input; exit 2 + a reason on standard error
//!                                              blocks the call (HOOK-sheet-snippet-guard-fc7f9-1206-r1)
//!   aib-seathook install-pre-push [--repo DIR] writes the clone's pre-push hook (a two-line shim
//!                                              that runs this binary by its absolute path);
//!                                              a pre-push hook that is not ours is left alone (exit 2)
//!
//! Config: `~/.ez2-aib/seathook.toml`, key `pre_push = "warn" | "block"` (default warn);
//! sheetguard takes its mode and seats only from its own arguments in the hook line (block by default,
//! every seat); sheetguard keys in seathook.toml are ignored with a warning. Each stop or warning
//! appends one line to `~/.ez2-aib/pending/HOOKLOG-sheetguard-<seat>.log`.
//! Every run appends one line per check to `~/.ez2-aib/seathook/events.jsonl`.
//! Env: AIB_SEATHOOK_HOME (instead of ~/.ez2-aib, for tests), AIB_LEAK_BIN (the leak program).
//! Exit: 0 pass or warn mode; 1 block mode and a check failed; 2 usage / install refused.

use aib_seathook::{
    deleted_lines, exit_code, freeze_verdict, mode_from_config, parse_pushed, report_line,
    workflow_verdict, Mode, Verdict,
};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const SHIM_MARK: &str = "# aib-seathook pre-push shim";

fn state_home() -> PathBuf {
    if let Some(h) = std::env::var_os("AIB_SEATHOOK_HOME") {
        return PathBuf::from(h);
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_default();
    home.join(".ez2-aib")
}

fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("git not run: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn leak_program() -> PathBuf {
    if let Some(p) = std::env::var_os("AIB_LEAK_BIN") {
        return PathBuf::from(p);
    }
    let name = format!("aib-public-leak{}", std::env::consts::EXE_SUFFIX);
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
    {
        let sib = dir.join(&name);
        if sib.is_file() {
            return sib;
        }
    }
    PathBuf::from(name)
}

fn leak_check(top: &Path, stdin: &str, remote: Option<&str>) -> Verdict {
    let prog = leak_program();
    let mut cmd = Command::new(&prog);
    cmd.args(["--local-sources", "--pre-push", "--repo"])
        .arg(top);
    if let Some(r) = remote {
        cmd.args(["--remote", r]);
    }
    let child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(e) => return Verdict::Error(format!("{} not run: {e}", prog.display())),
    };
    if let Some(mut w) = child.stdin.take() {
        let _ = w.write_all(stdin.as_bytes());
    }
    match child.wait_with_output() {
        Err(e) => Verdict::Error(format!("{} did not finish: {e}", prog.display())),
        Ok(o) => match o.status.code() {
            Some(0) => Verdict::Pass,
            Some(1) => Verdict::Fail(format!(
                "leak scan found something: {}",
                last_line(&o.stdout, &o.stderr)
            )),
            c => Verdict::Error(format!(
                "leak scan exit {c:?}: {}",
                last_line(&o.stdout, &o.stderr)
            )),
        },
    }
}

fn last_line(out: &[u8], err: &[u8]) -> String {
    let all = format!(
        "{}\n{}",
        String::from_utf8_lossy(out),
        String::from_utf8_lossy(err)
    );
    all.lines()
        .map(str::trim)
        .rfind(|l| !l.is_empty())
        .unwrap_or("-")
        .to_owned()
}

fn fmt_check(top: &Path) -> Verdict {
    if !top.join("Cargo.toml").is_file() {
        return Verdict::Pass;
    }
    match Command::new("cargo")
        .args(["fmt", "--all", "--", "--check"])
        .current_dir(top)
        .stdin(Stdio::null())
        .output()
    {
        Err(e) => Verdict::Error(format!("cargo not run: {e}")),
        Ok(o) if o.status.success() => Verdict::Pass,
        Ok(o) if o.status.code() == Some(1) => {
            let files: Vec<String> = String::from_utf8_lossy(&o.stdout)
                .lines()
                .filter_map(|l| l.strip_prefix("Diff in "))
                .map(|l| l.split(':').next().unwrap_or(l).trim().to_owned())
                .collect();
            Verdict::Fail(format!(
                "cargo fmt --check: {} place(s) not formatted",
                files.len().max(1)
            ))
        }
        Ok(o) => Verdict::Error(format!("cargo fmt exit {:?}", o.status.code())),
    }
}

fn workflow_checks(top: &Path, stdin: &str) -> Vec<Verdict> {
    let pushed = parse_pushed(stdin);
    let base = match git(top, &["rev-parse", "--verify", "--quiet", "origin/main"]) {
        Ok(b) => b.trim().to_owned(),
        Err(e) => return vec![Verdict::Error(format!("no origin/main: {e}"))],
    };
    pushed
        .iter()
        .map(|p| {
            if p.remote_ref == "refs/heads/main" || p.local_ref.starts_with("refs/tags/") {
                return Verdict::Pass;
            }
            let range = format!("{base}...{}", p.local_sha);
            match git(top, &["diff", "--numstat", &range, "--", ".github/"]) {
                Ok(ns) => workflow_verdict(&p.remote_ref, deleted_lines(&ns)),
                Err(e) => Verdict::Error(e),
            }
        })
        .collect()
}

fn append_ledger(home: &Path, mode: Mode, verdicts: &[(&str, Verdict)]) {
    let dir = home.join("seathook");
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let at_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    let seat = std::env::var("AIB_SEAT_CODE").unwrap_or_default();
    let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("events.jsonl"))
    else {
        return;
    };
    for (check, v) in verdicts {
        let line = serde_json::json!({
            "fmt": "aib-ev/1", "at_ms": at_ms, "seat": seat, "kind": "pre-push",
            "mode": mode.to_string(), "check": check, "verdict": v.word(), "why": v.why(),
        });
        let _ = writeln!(f, "{line}");
    }
}

fn pre_push(args: &[String]) -> i32 {
    let mut stdin = String::new();
    let _ = std::io::stdin().read_to_string(&mut stdin);
    let home = state_home();
    let mode =
        mode_from_config(&std::fs::read_to_string(home.join("seathook.toml")).unwrap_or_default());
    let top = match git(Path::new("."), &["rev-parse", "--show-toplevel"]) {
        Ok(t) => PathBuf::from(t.trim()),
        Err(e) => {
            eprintln!("{}", report_line(mode, "repo", &Verdict::Error(e)));
            return 0;
        }
    };
    let freeze = std::fs::read_to_string(home.join("pending").join("PUSH-FREEZE")).ok();
    let mut verdicts: Vec<(&str, Verdict)> = vec![
        ("freeze", freeze_verdict(freeze.as_deref())),
        (
            "leak",
            leak_check(&top, &stdin, args.first().map(String::as_str)),
        ),
        ("fmt", fmt_check(&top)),
    ];
    for v in workflow_checks(&top, &stdin) {
        verdicts.push(("workflow", v));
    }
    for (check, v) in &verdicts {
        eprintln!("{}", report_line(mode, check, v));
    }
    append_ledger(&home, mode, &verdicts);
    let rc = exit_code(mode, &verdicts);
    if rc != 0 {
        eprintln!("seathook pre-push: push stopped (block mode); fix the lines above or ask the coordinator");
    }
    rc
}

fn install(args: &[String]) -> i32 {
    let repo = match args {
        [flag, dir] if flag == "--repo" => PathBuf::from(dir),
        [] => PathBuf::from("."),
        _ => {
            eprintln!("usage: aib-seathook install-pre-push [--repo DIR]");
            return 2;
        }
    };
    let hooks = match git(&repo, &["rev-parse", "--git-path", "hooks"]) {
        Ok(h) => {
            let h = PathBuf::from(h.trim());
            if h.is_absolute() {
                h
            } else {
                repo.join(h)
            }
        }
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    let target = hooks.join("pre-push");
    if let Ok(old) = std::fs::read_to_string(&target) {
        if !old.contains(SHIM_MARK) {
            eprintln!("{} is not ours; left alone", target.display());
            return 2;
        }
    }
    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("cannot find this program: {e}");
            return 2;
        }
    };
    // git for Windows runs hooks with its own sh too; forward slashes work there
    let exe = exe.to_string_lossy().replace('\\', "/");
    let shim = format!(
        "#!/bin/sh\n{SHIM_MARK} (warn / block is in ~/.ez2-aib/seathook.toml)\n[ -x '{exe}' ] || {{ echo \"aib-seathook missing: {exe}\" >&2; exit 0; }}\nexec '{exe}' pre-push \"$@\"\n"
    );
    if let Err(e) = std::fs::create_dir_all(&hooks).and_then(|()| std::fs::write(&target, shim)) {
        eprintln!("write {}: {e}", target.display());
        return 2;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755));
    }
    println!("installed {}", target.display());
    0
}

/// PreToolUse: read {"tool_name", "tool_input": {"command"}, "session_id"} and judge the command.
/// Anything that cannot be read passes (exit 0): a broken hook must not stop every Bash call.
fn sheetguard(rest: &[String]) -> i32 {
    use aib_seathook::sheetguard::{
        config_tries_guard, guard_args, judge, seat_in_scope, seat_of_session, Guard,
    };
    if rest.iter().any(|a| a == "--help") {
        // rc 0 without reading standard input: the install check (PATCH P0) tells a new binary from an
        // old one, which prints its usage and exits 2 for an unknown subcommand
        println!("usage: aib-seathook sheetguard [--warn] [--seats a,b]   (Claude Code PreToolUse hook; the hook JSON on standard input)");
        return 0;
    }
    let g = guard_args(rest);
    let mut input = String::new();
    if std::io::stdin().read_to_string(&mut input).is_err() {
        return 0;
    }
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&input) else {
        return 0;
    };
    if v.get("tool_name").and_then(|x| x.as_str()) != Some("Bash") {
        return 0;
    }
    let Some(cmd) = v.pointer("/tool_input/command").and_then(|x| x.as_str()) else {
        return 0;
    };
    let home = state_home();
    // M2 (c2f0b dbf9afedd4): the config file has no say over the guard; say so and go on
    if config_tries_guard(&std::fs::read_to_string(home.join("seathook.toml")).unwrap_or_default())
    {
        eprintln!("sheetguard: seathook.toml sets sheetguard keys; they are ignored (only the hook command's own arguments count)");
    }
    let seat = v
        .get("session_id")
        .and_then(|x| x.as_str())
        .and_then(seat_of_session);
    if !seat_in_scope(&g, seat.as_deref()) {
        return 0;
    }
    let Guard::Block { rule, piece } = judge(cmd) else {
        return 0;
    };
    let who = seat.as_deref().unwrap_or("unknown");
    let head: String = cmd.chars().take(120).collect::<String>().replace('\n', " ");
    let line = format!(
        "{} {who} {rule} {} | {head}\n",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        if g.warn { "warn" } else { "block" }
    );
    let log = home
        .join("pending")
        .join(format!("HOOKLOG-sheetguard-{who}.log"));
    // c2f0b N3 → L: a log that cannot be written is said, and the command is still blocked
    let wrote = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log)
        .and_then(|mut f| f.write_all(line.as_bytes()));
    if let Err(e) = wrote {
        eprintln!("sheetguard: could not write {}: {e}", log.display());
    }
    let why = format!(
        "sheetguard {rule}: this command names a sign sheet (SIGN- / sheetcut/) and runs something not on the read-only list: {piece}\nA piece of a sheet is never run outside the walk shell. To check behaviour, write it as a walk cell (input => expected) for c2f0b. Allowed: bash -n, node --check, aib-signlint check, shasum, diff, grep, sed -n '<address>p', cat / head into sheetcut/, cp into WALKCOPY-*, mv to -VOID."
    );
    eprintln!("{why}");
    if g.warn {
        0
    } else {
        2
    }
}

fn main() {
    // afb95 REVIEW-rules-l1-cc3675ea8a M1: a seat started under L1 throttles its disk IO, and
    // this guard runs in it with 10 s; it takes its own IO back first (the nice value stays)
    #[cfg(target_os = "macos")]
    let io_at_start = aib_sys::background::io_policy_self();
    #[cfg(target_os = "macos")]
    let _ = aib_sys::background::io_default_self();
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(target_os = "macos")]
    if args.first().map(String::as_str) == Some("io-policy") {
        // hidden: what the IO policy was at start and is now (tests/io_policy.rs)
        println!(
            "start={io_at_start} now={}",
            aib_sys::background::io_policy_self()
        );
        std::process::exit(0);
    }
    let rc = match args.split_first() {
        Some((cmd, rest)) if cmd == "pre-push" => pre_push(rest),
        Some((cmd, rest)) if cmd == "install-pre-push" => install(rest),
        Some((cmd, rest)) if cmd == "sheetguard" => sheetguard(rest),
        _ => {
            eprintln!(
                "usage: aib-seathook pre-push [REMOTE [URL]] | sheetguard [--warn] [--seats a,b] | install-pre-push [--repo DIR]"
            );
            2
        }
    };
    std::process::exit(rc);
}
