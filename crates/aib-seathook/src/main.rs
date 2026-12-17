// SPDX-License-Identifier: Apache-2.0
//! aib-seathook — seat-side checks (see lib.rs).
//!
//!   aib-seathook pre-push [REMOTE [URL]]      git's pre-push hook; refs on standard input
//!   aib-seathook sheetguard [--warn] [--seats a,b] Claude Code PreToolUse hook (matcher Bash): the hook's JSON
//!                                              on standard input; exit 2 + a reason on standard error
//!                                              blocks the call (HOOK-sheet-snippet-guard-fc7f9-1206-r1)
//!   aib-seathook keyguard [--warn]            Claude Code PreToolUse hook (matcher Bash), layer A of
//!                                              keyguard (r45): an ssh / scp / sftp / rsync in the command
//!                                              text that would use Andy's own key is refused (exit 2)
//!   ssh / scp / sftp / rsync (a link to this binary in ~/.ez2-aib/keyguard/bin, first on the seat's PATH):
//!                                              layer B, the same judgement on the real argv; passed ⇒
//!                                              the real program found on PATH is run in its place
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

/// keyguard's machine side: the real `ssh -G` and the key files (afb95 L1: 5 s, the whole process
/// group killed).
struct RealProbe {
    ssh: Option<PathBuf>,
}

const KG_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

fn run5(prog: &Path, args: &[String]) -> Result<String, String> {
    let a: Vec<std::ffi::OsString> = args.iter().map(Into::into).collect();
    let cwd = std::env::temp_dir();
    match aib_sys::run_group::run_with_timeout(prog.as_os_str(), &a, &cwd, &[], KG_WAIT) {
        Err(e) => Err(format!("{} not run: {e}", prog.display())),
        Ok(r) if r.timed_out => Err(format!("{} took more than 5 s", prog.display())),
        Ok(r) if r.rc == Some(0) => Ok(r.output),
        Ok(r) => Err(format!("{} exit {:?}", prog.display(), r.rc)),
    }
}

impl aib_seathook::keyguard::Probe for RealProbe {
    fn ssh_g(&self, opts: &[String], dest: &str) -> Result<String, String> {
        let ssh = self
            .ssh
            .as_ref()
            .ok_or("the real ssh was not found on PATH")?;
        let mut a = vec!["-G".to_owned()];
        a.extend(opts.iter().cloned());
        a.push(dest.to_owned());
        run5(ssh, &a)
    }
    fn fingerprint(&self, path: &str) -> Result<Option<String>, String> {
        use aib_seathook::keyguard::fingerprint_of_pub;
        if !Path::new(path).exists() {
            return Ok(None);
        }
        let pubf = format!("{path}.pub");
        if let Ok(t) = std::fs::read_to_string(&pubf) {
            let line = t.lines().next().unwrap_or("");
            return fingerprint_of_pub(line).map(Some);
        }
        // M4: no .pub ⇒ the public half from the key itself; a key that asks for a passphrase
        // fails or takes 5 s, and is refused
        let keygen = self
            .ssh
            .as_ref()
            .and_then(|s| s.parent())
            .map(|d| d.join(format!("ssh-keygen{}", std::env::consts::EXE_SUFFIX)))
            .filter(|p| p.is_file())
            .unwrap_or_else(|| PathBuf::from("ssh-keygen"));
        let out = run5(&keygen, &["-y".into(), "-f".into(), path.into()])?;
        let line = out
            .lines()
            .find(|l| {
                l.split_whitespace().count() >= 2
                    && ["ssh-", "ecdsa-", "sk-"].iter().any(|p| l.starts_with(p))
            })
            .ok_or("ssh-keygen -y printed no key")?;
        fingerprint_of_pub(line).map(Some)
    }
    fn home(&self) -> String {
        std::env::var("HOME")
            .or_else(|_| std::env::var("USERPROFILE"))
            .unwrap_or_default()
    }
}

/// Two names for one file: the inode on unix, the canonical path elsewhere.
fn same_file(a: &Path, b: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        match (std::fs::metadata(a), std::fs::metadata(b)) {
            (Ok(x), Ok(y)) => x.dev() == y.dev() && x.ino() == y.ino(),
            _ => false,
        }
    }
    #[cfg(not(unix))]
    {
        match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
            (Ok(x), Ok(y)) => x == y,
            _ => false,
        }
    }
}

fn kg_standin_dir() -> PathBuf {
    state_home().join("keyguard").join("bin")
}

fn kg_real(prog: &str) -> Option<PathBuf> {
    let me = std::env::current_exe().ok()?;
    let dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    let sd = kg_standin_dir();
    aib_seathook::keyguard::find_real(prog, &dirs, Some(&sd), &me, &same_file)
}

fn kg_config() -> Result<aib_seathook::keyguard::Config, String> {
    let p = state_home().join("keyguard.toml");
    let t = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    aib_seathook::keyguard::parse_config(&t)
}

fn kg_seat(session: Option<&str>) -> String {
    std::env::var("AIB_SEAT_CODE")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| session.and_then(aib_seathook::sheetguard::seat_of_session))
        .unwrap_or_else(|| "unknown".into())
}

/// One event line; the file is moved to `.1` past 5 MB (afb95 L3). A line not written is said.
fn kg_log(line: &str) {
    let dir = state_home().join("seathook");
    let f = dir.join("events.jsonl");
    let _ = std::fs::create_dir_all(&dir);
    if std::fs::metadata(&f).is_ok_and(|m| m.len() > 5 * 1024 * 1024) {
        let _ = std::fs::rename(&f, dir.join("events.jsonl.1"));
    }
    let wrote = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&f)
        .and_then(|mut h| h.write_all(format!("{line}\n").as_bytes()));
    if let Err(e) = wrote {
        eprintln!("keyguard: could not write {}: {e}", f.display());
    }
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn kg_refusal(what: &str, why: &str) -> String {
    format!(
        "keyguard: {what} refused.\n{why}\nA seat reaches a test machine with its own key (the *-seat names, ez2-* keys), never with Andy's.\nRecord: ~/.ez2-aib/seathook/events.jsonl"
    )
}

/// Layer A: the PreToolUse hook on Bash. Anything that cannot be read as hook input passes.
fn keyguard_hook(rest: &[String]) -> i32 {
    use aib_seathook::keyguard::{check_command, event_line, mentions_call, Verdict as K};
    if rest.iter().any(|a| a == "--help") {
        println!("usage: aib-seathook keyguard [--warn]   (Claude Code PreToolUse hook; the hook JSON on standard input)");
        return 0;
    }
    let warn = rest.iter().any(|a| a == "--warn");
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
    if !mentions_call(cmd) {
        return 0;
    }
    let probe = RealProbe {
        ssh: kg_real("ssh"),
    };
    let cfg = kg_config();
    let Some((verdict, seen)) =
        check_command(&cfg, &probe, cmd, aib_seathook::sheetguard::pieces_of(cmd))
    else {
        return 0;
    };
    let seat = kg_seat(v.get("session_id").and_then(|x| x.as_str()));
    kg_log(&event_line(now_secs(), &seat, "cmd", cmd, &verdict, &seen));
    match verdict {
        K::Block(why) => {
            eprintln!("{}", kg_refusal("this command", &why));
            if warn {
                0
            } else {
                2
            }
        }
        K::Pass | K::LogOnly => 0,
    }
}

/// Layer B: run as `ssh` / `scp` / `sftp` / `rsync` from the stand-in folder.
fn keyguard_standin(prog: &str, args: &[String]) -> i32 {
    use aib_seathook::keyguard::{check_standin, event_line, Verdict as K};
    let depth: u32 = std::env::var("AIB_KEYGUARD_DEPTH")
        .ok()
        .and_then(|d| d.parse().ok())
        .unwrap_or(0);
    let env: Vec<(String, String)> = std::env::vars().collect();
    let probe = RealProbe {
        ssh: kg_real("ssh"),
    };
    let cfg = kg_config();
    let (verdict, seen) = if prog == "ssh" && args == ["-V"] {
        (K::Pass, Vec::new())
    } else {
        check_standin(&cfg, &probe, prog, args, &env, depth)
    };
    let line = format!("{prog} {}", args.join(" "));
    kg_log(&event_line(
        now_secs(),
        &kg_seat(None),
        "path",
        &line,
        &verdict,
        &seen,
    ));
    if let K::Block(why) = &verdict {
        eprintln!(
            "{}",
            kg_refusal(
                &format!("{prog} ({})", aib_seathook::keyguard::mask(&line)),
                why
            )
        );
        return 255;
    }
    let Some(real) = kg_real(prog) else {
        eprintln!(
            "{}",
            kg_refusal(prog, &format!("the real {prog} was not found on PATH (the stand-in folder and this file are skipped)"))
        );
        return 255;
    };
    let mut c = Command::new(&real);
    c.args(args)
        .env("AIB_KEYGUARD_DEPTH", (depth + 1).to_string());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let e = c.arg0(prog).exec();
        eprintln!("keyguard: {} not run: {e}", real.display());
        255
    }
    #[cfg(not(unix))]
    {
        match c.status() {
            Ok(s) => s.code().unwrap_or(255),
            Err(e) => {
                eprintln!("keyguard: {} not run: {e}", real.display());
                255
            }
        }
    }
}

/// knifeguard (DESIGN-r45-knife-fleet-receipt §11): PreToolUse on Bash, its own hook line so a
/// failure here never touches sheetguard (afb95 L1). Anything not read passes and is logged.
fn knifeguard_hook(rest: &[String]) -> i32 {
    use aib_seathook::knifeguard::{check, switch_on, Outcome, REFUSAL};
    if rest.iter().any(|a| a == "--help") {
        println!("usage: aib-seathook knifeguard [--warn]   (Claude Code PreToolUse hook; the hook JSON on standard input)");
        return 0;
    }
    let warn = rest.iter().any(|a| a == "--warn");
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
    if !aib_seathook::knifeguard::mentions(cmd) {
        return 0;
    }
    let sw_path = state_home()
        .join("state")
        .join("aib-plugin")
        .join("switches.json");
    let switch = match std::fs::read_to_string(&sw_path) {
        Ok(t) => switch_on(Some(&t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => switch_on(None),
        Err(e) => Err(format!("{}: {e}", sw_path.display())),
    };
    let out = check(
        cmd,
        switch,
        aib_seathook::sheetguard::pieces_of(cmd),
        &aib_seathook::sheetguard::pieces_of,
    );
    let seat = kg_seat(v.get("session_id").and_then(|x| x.as_str()));
    let (verdict, why) = match &out {
        Outcome::Pass => return 0,
        Outcome::Block(r) => (if warn { "warn" } else { "block" }, r.clone()),
        Outcome::PassNotRead(e) => ("pass_not_read", e.clone()),
    };
    let line = serde_json::json!({
        "at": now_secs(), "check": "knifeguard", "seat": seat, "verdict": verdict,
        "why": why, "cmd": aib_seathook::keyguard::mask(&cmd.chars().take(200).collect::<String>()),
    });
    kg_log(&line.to_string());
    match out {
        Outcome::Block(r) => {
            eprintln!("{REFUSAL}\n({r})");
            if warn {
                0
            } else {
                2
            }
        }
        Outcome::PassNotRead(e) => {
            eprintln!("knifeguard: not read, this rule lets it through: {e}");
            0
        }
        Outcome::Pass => 0,
    }
}

fn main() {
    // afb95 REVIEW-rules-l1-cc3675ea8a M1: a seat started under L1 throttles its disk IO, and
    // this guard runs in it with 10 s; it takes its own IO back first (the nice value stays)
    #[cfg(target_os = "macos")]
    let io_at_start = aib_sys::background::io_policy_self();
    #[cfg(target_os = "macos")]
    let _ = aib_sys::background::io_default_self();
    // layer B: this binary run by the name of a stand-in
    let argv0 = std::env::args().next().unwrap_or_default();
    let name = argv0
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim_end_matches(".exe")
        .to_owned();
    if matches!(name.as_str(), "ssh" | "scp" | "sftp" | "rsync") {
        let rest: Vec<String> = std::env::args().skip(1).collect();
        std::process::exit(keyguard_standin(&name, &rest));
    }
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
        Some((cmd, rest)) if cmd == "keyguard" => keyguard_hook(rest),
        Some((cmd, rest)) if cmd == "knifeguard" => knifeguard_hook(rest),
        _ => {
            eprintln!(
                "usage: aib-seathook pre-push [REMOTE [URL]] | sheetguard [--warn] [--seats a,b] | keyguard [--warn] | knifeguard [--warn] | install-pre-push [--repo DIR]"
            );
            2
        }
    };
    std::process::exit(rc);
}
