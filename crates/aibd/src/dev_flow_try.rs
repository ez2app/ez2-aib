//! AI Dev Flow, 開工前試跑: before the page opens a seat of the team, whether what the project's
//! tests are run with starts in the kind of sandbox a writer works in. A test that cannot run is
//! no green run, and no work passes its review without one ([`crate::dev_flow_tickets::runs_short`]):
//! said here, the person hears it before an AI is opened and not after its work is done.
//!
//! - `dev_flow_try_tools {project}`: the built-in page's only. It writes nothing and changes no
//!   seat; with the plugin off nothing is run (409 `plugin_off`).
//! - **What is tried** ([`wanted`]): the commands 怎麼試 names, those of a task put aside left out;
//!   none there, what the names in the project's folder say. A program a work seat may not run is
//!   said and not run ([`allowed`]): it runs tests with `node --test` alone, never `npm test`.
//!   None named at all: `known` false, and `node` is tried, which it would have to use.
//! - **One is enough**: one green run lets a work pass, so `go` is true when one of them starts.
//! - **How** ([`argv`]): `<program> --version` in a sandbox made of the same rules: macOS
//!   `sandbox-exec`, Linux `bwrap`, both with what a work seat's own settings read-deny
//!   ([`aib_seatopen::work_settings`]). It is AIB's own copy of claude's rules and not claude's
//!   sandbox: what it says is a warning, never a proof, and no test record. What counts as a
//!   test run is not touched.
//! - macOS: claude keeps a command's output in a folder those settings read-deny, and a program
//!   that looks at its own output there may be refused. So it is tried twice, and one that fails
//!   only so is [`MAY_NOT_START`], not [`NO_START`] (not seen on a Mac yet).
//! - Windows: claude has no sandbox there, so no writer opens: [`NOT_ON_WINDOWS`], nothing run.
//! - One not ended in time is [`TOO_SLOW`]: not known, and not told as one that does not start.
//! - `go` false holds nothing: the page says why and the person may go on. It is no guard.
//!
//! No path, no output of a program and no word of a task is in an answer (R32): names of
//! programs, codes and an exit code only; the page has the words (R22).

use crate::api::AppState;
use crate::dev_flow::{gate, not_finished, opened, plugin_on, read_failed};
use crate::dev_flow_api::{bad, id_ok, parse, said, Said};
use axum::http::StatusCode;
use axum::response::Response;
use serde::Deserialize;
use serde_json::{json, Value};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};

/// The page asks before it opens the team.
pub const TRY: &str = "dev_flow_try_tools";
pub(crate) const TAKES: &str = "type, project";

/// It started.
pub const STARTS: &str = "starts";
/// It did not start in the sandbox.
pub const NO_START: &str = "no_start";
/// It started, but not with its output where claude keeps a command's.
pub const MAY_NOT_START: &str = "may_not_start";
/// Not found where aibd, and so a seat of it, looks for programs.
pub const NOT_FOUND: &str = "not_found";
/// A work seat's list of commands has none for it, whatever the sandbox says.
pub const NOT_ALLOWED: &str = "not_allowed";
/// It is under the person's home folder, which a work seat does not read: not tried.
pub const IN_HOME: &str = "in_home";
/// Not ended in [`crate::timers::DEV_FLOW_TRY_WAIT`]: a slow machine, or a hang; not known.
pub const TOO_SLOW: &str = "too_slow";
/// The sandbox itself ran nothing, so nothing is known of it.
pub const NOT_TRIED: &str = "not_tried";

/// claude has no sandbox on Windows: a work seat does not open there.
pub const NOT_ON_WINDOWS: &str = "sandbox_not_on_windows";
/// Linux without `bwrap` or `socat`, which claude's sandbox is made with.
pub const TOOLS_MISSING: &str = "sandbox_tools_missing";
/// No sandbox AIB knows of on this system.
pub const NO_SANDBOX: &str = "sandbox_not_here";

/// What a work seat runs tests with.
const NODE: &str = "node";
/// The words after one of these that run something of the project's own.
const RUNS: [&str; 6] = ["test", "t", "run", "exec", "vitest", "jest"];
/// The most of a `package.json` that is read.
const PACKAGE_MAX: u64 = 1024 * 1024;

/// What tests are run with, as the project says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    pub programs: Vec<&'static str>,
    /// The project says so; false: nothing in it does.
    pub known: bool,
}

/// The program `word` runs a test with, when `next` is what follows it: written as a command and
/// not as a word in a sentence (「不用裝 Python 也能開」 names none).
fn command(word: &str, next: Option<&str>) -> Option<&'static str> {
    let next = next.unwrap_or_default();
    let file = next.starts_with('-') || next.contains(['.', '/']);
    match word {
        "node" if next.starts_with("--test") => Some(NODE),
        "npm" if RUNS.contains(&next) => Some("npm"),
        "pnpm" if RUNS.contains(&next) => Some("pnpm"),
        "yarn" if RUNS.contains(&next) => Some("yarn"),
        "npx" if !next.is_empty() => Some("npx"),
        "cargo" if next.starts_with(|c: char| c.is_ascii_lowercase()) => Some("cargo"),
        "python" | "python3" if file => Some("python3"),
        "pytest" => Some("pytest"),
        _ => None,
    }
}

/// The commands in `text`. A word ends at a space, at a letter that is not ASCII (`跑npm test`)
/// and at what stands around a command in a sentence.
fn commands(text: &str) -> Vec<&'static str> {
    let ends = |c: char| !c.is_ascii_graphic() || "`'\"(),;|&".contains(c);
    let words: Vec<&str> = text.split(ends).filter(|w| !w.is_empty()).collect();
    let at = |i: usize| command(words[i], words.get(i + 1).copied());
    (0..words.len()).filter_map(at).collect()
}

/// What the folder says: its files by name, and `test`, the test script of its `package.json`.
fn of_folder(files: &[String], test: Option<&str>) -> Vec<&'static str> {
    let has = |n: &str| files.iter().any(|f| f == n);
    let mut out = match test {
        Some(t) if commands(t).contains(&NODE) => vec![NODE],
        Some(_) => vec!["npm"],
        None => Vec::new(),
    };
    if has("Cargo.toml") {
        out.push("cargo");
    }
    if has("pyproject.toml") || has("pytest.ini") {
        out.push("pytest");
    }
    out
}

/// The programs to try for a project whose folder has `files` and the test script `test`, and
/// whose 怎麼試 is `tests`.
pub fn wanted(files: &[String], test: Option<&str>, tests: &[&str]) -> Wanted {
    let mut programs: Vec<&'static str> = Vec::new();
    for p in tests.iter().flat_map(|t| commands(t)) {
        if !programs.contains(&p) {
            programs.push(p);
        }
    }
    if programs.is_empty() {
        programs = of_folder(files, test);
    }
    let known = !programs.is_empty();
    if !known {
        programs.push(NODE);
    }
    Wanted { programs, known }
}

/// The test script of the `package.json` in `folder`.
fn test_script(folder: &Path) -> Option<String> {
    use std::io::Read;
    let file = std::fs::File::open(folder.join("package.json")).ok()?;
    let mut text = String::new();
    file.take(PACKAGE_MAX).read_to_string(&mut text).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    let test = v.pointer("/scripts/test")?.as_str()?.trim();
    (!test.is_empty()).then(|| test.to_owned())
}

/// Whether a work seat may run `program` at all.
pub fn allowed(program: &str) -> bool {
    let rule = format!("Bash({program} ");
    aib_seatopen::WORK_ALLOWED
        .iter()
        .any(|r| r.starts_with(&rule))
}

/// The sandbox of a work seat on this system, as AIB can make one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fence {
    /// `sandbox-exec`, with the rules in a file.
    Mac(PathBuf),
    /// `bwrap`.
    Linux(PathBuf),
}

/// The fence on `os` (`std::env::consts::OS`), or why there is none. `find` finds a program.
pub fn fence(os: &str, find: &dyn Fn(&str) -> Option<PathBuf>) -> Result<Fence, &'static str> {
    match os {
        "macos" => find("/usr/bin/sandbox-exec")
            .map(Fence::Mac)
            .ok_or(NO_SANDBOX),
        "linux" => match (find("bwrap"), find("socat")) {
            (Some(b), Some(_)) => Ok(Fence::Linux(b)),
            _ => Err(TOOLS_MISSING),
        },
        "windows" => Err(NOT_ON_WINDOWS),
        _ => Err(NO_SANDBOX),
    }
}

/// Why this machine has no sandbox for a work seat, by the `PATH` aibd runs with; none: it has one.
pub(crate) fn no_fence() -> Option<&'static str> {
    let path = std::env::var_os("PATH");
    fence(std::env::consts::OS, &|p| found(p, path.as_deref())).err()
}

/// The folders a work seat's settings read-deny.
pub fn read_denied(settings: &str) -> Vec<String> {
    let v: Value = serde_json::from_str(settings).unwrap_or_default();
    let list = v.pointer("/sandbox/filesystem/denyRead");
    list.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|p| p.as_str().map(str::to_owned))
        .collect()
}

/// Whether those are where claude keeps the output of a seat's commands.
pub fn output_denied(denied: &[String]) -> bool {
    denied.iter().any(|d| d.starts_with("/private/tmp/claude-"))
}

/// `p` as it stands in a rule: none with a quote, a backslash or a control character, which could
/// end the string it is in.
fn quoted(p: &str) -> Option<String> {
    let bad = |c: char| c == '"' || c == '\\' || c.is_control();
    (!p.is_empty() && !p.contains(bad)).then(|| format!("\"{p}\""))
}

/// What claude's own rules let a command read of the system by name, and by how a name begins.
const SYSCTLS: [&str; 49] = [
    "hw.activecpu",
    "hw.busfrequency_compat",
    "hw.byteorder",
    "hw.cacheconfig",
    "hw.cachelinesize_compat",
    "hw.cpufamily",
    "hw.cpufrequency",
    "hw.cpufrequency_compat",
    "hw.cputype",
    "hw.l1dcachesize_compat",
    "hw.l1icachesize_compat",
    "hw.l2cachesize_compat",
    "hw.l3cachesize_compat",
    "hw.logicalcpu",
    "hw.logicalcpu_max",
    "hw.machine",
    "hw.memsize",
    "hw.ncpu",
    "hw.nperflevels",
    "hw.packages",
    "hw.pagesize_compat",
    "hw.pagesize",
    "hw.physicalcpu",
    "hw.physicalcpu_max",
    "hw.tbfrequency_compat",
    "hw.vectorunit",
    "kern.argmax",
    "kern.bootargs",
    "kern.hostname",
    "kern.maxfiles",
    "kern.maxfilesperproc",
    "kern.maxproc",
    "kern.ngroups",
    "kern.osproductversion",
    "kern.osrelease",
    "kern.ostype",
    "kern.osvariant_status",
    "kern.osversion",
    "kern.secure_kernel",
    "kern.tcsm_available",
    "kern.tcsm_enable",
    "kern.usrstack64",
    "kern.version",
    "kern.willshutdown",
    "machdep.cpu.brand_string",
    "machdep.ptrauth_enabled",
    "security.mac.lockdown_mode_state",
    "sysctl.proc_cputype",
    "vm.loadavg",
];
const SYSCTLS_FROM: [&str; 9] = [
    "hw.optional.arm",
    "hw.optional.arm.",
    "hw.optional.armv8_",
    "hw.perflevel",
    "kern.proc.all",
    "kern.proc.pgrp.",
    "kern.proc.pid.",
    "machdep.cpu.",
    "net.routetable.",
];

/// The `sandbox-exec` rules: what claude's own profile allows a command that has no network
/// (@anthropic-ai/sandbox-runtime 0.0.84), writes in `room` only and no read of `denied`. `None`:
/// a path that cannot stand in a rule.
pub fn mac_rules(room: &str, denied: &[String]) -> Option<String> {
    let mut deny = String::new();
    for d in denied {
        deny.push_str(&format!("(deny file-read* (subpath {}))\n", quoted(d)?));
    }
    let room = quoted(room)?;
    let mut names = String::new();
    for n in SYSCTLS {
        names.push_str(&format!(" (sysctl-name \"{n}\")"));
    }
    for n in SYSCTLS_FROM {
        names.push_str(&format!(" (sysctl-name-prefix \"{n}\")"));
    }
    Some(format!(
        r#"(version 1)
(deny default)
(allow process-exec)
(allow process-fork)
(allow process-info* (target same-sandbox))
(allow signal (target same-sandbox))
(allow mach-priv-task-port (target same-sandbox))
(allow user-preference-read)
(allow mach-lookup
  (global-name "com.apple.logd")
  (global-name "com.apple.system.logger")
  (global-name "com.apple.system.notification_center")
  (global-name "com.apple.system.opendirectoryd.libinfo")
  (global-name "com.apple.system.opendirectoryd.membership")
  (global-name "com.apple.bsd.dirhelper")
  (global-name "com.apple.securityd.xpc")
  (global-name "com.apple.SecurityServer"))
(allow ipc-posix-shm)
(allow ipc-posix-sem)
(allow iokit-get-properties)
(allow sysctl-read{names})
(allow sysctl-write (sysctl-name "kern.tcsm_enable"))
(allow file-ioctl (literal "/dev/null") (literal "/dev/zero") (literal "/dev/random") (literal "/dev/urandom") (literal "/dev/dtracehelper") (literal "/dev/tty"))
(allow file-read*)
{deny}(allow file-read-metadata (vnode-type DIRECTORY))
(allow file-write* (subpath {room}) (literal "/dev/null"))
"#
    ))
}

/// The whole command line that runs `program` with `args` behind `fence`, in `room` (which holds
/// the mac's rules as `rules`), `denied` not read. Only folders there are can be hidden by `bwrap`.
pub fn argv(
    fence: &Fence,
    program: &Path,
    args: &[&str],
    room: &Path,
    denied: &[String],
) -> Vec<OsString> {
    let mut v: Vec<OsString> = Vec::new();
    match fence {
        Fence::Mac(exec) => {
            v.push(exec.into());
            v.push("-f".into());
            v.push(room.join(RULES).into());
        }
        Fence::Linux(bwrap) => {
            v.push(bwrap.into());
            for a in ["--die-with-parent", "--new-session", "--unshare-all"] {
                v.push(a.into());
            }
            for a in ["--ro-bind", "/", "/", "--dev", "/dev", "--proc", "/proc"] {
                v.push(a.into());
            }
            for d in denied.iter().filter(|d| Path::new(d).is_dir()) {
                v.push("--tmpfs".into());
                v.push(d.into());
            }
            for a in [OsString::from("--bind"), room.into(), room.into()] {
                v.push(a);
            }
            v.push("--chdir".into());
            v.push(room.into());
            v.push("--".into());
        }
    }
    v.push(program.into());
    v.extend(args.iter().map(OsString::from));
    v
}

/// The exit code of one that did not start, as a shell says it (128 and the signal for one that
/// was killed); none where there is no code to tell.
pub type Ended = Option<i32>;

/// How a run ended: its exit code, or why there is none ([`TOO_SLOW`], [`NOT_TRIED`]).
type Ran = Result<i32, &'static str>;

/// A program, what came of it and, where it did not start, its exit code.
type Tried = (&'static str, &'static str, Ended);

/// Where a run's output goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Out {
    /// A file it may read.
    Open,
    /// One it may not, as claude's own folder.
    Denied,
}

/// What came of `program` (found at `at`), and its exit code where it did not start. `run` runs a
/// program behind the fence.
pub fn judged(
    at: Option<&Path>,
    home: Option<&Path>,
    out_denied: bool,
    run: &dyn Fn(&Path, Out) -> Ran,
) -> (&'static str, Ended) {
    let Some(at) = at else {
        return (NOT_FOUND, None);
    };
    // where a link leads counts too: the name may stand outside and the program inside
    let own = |p: &Path| home.is_some_and(|h| p.starts_with(h));
    if own(at) || at.canonicalize().is_ok_and(|p| own(&p)) {
        return (IN_HOME, None);
    }
    match run(at, Out::Open) {
        Ok(0) => {}
        Ok(code) => return (NO_START, Some(code)),
        Err(why) => return (why, None),
    }
    if !out_denied {
        return (STARTS, None);
    }
    match run(at, Out::Denied) {
        Ok(0) => (STARTS, None),
        Ok(code) => (MAY_NOT_START, Some(code)),
        Err(why) => (why, None),
    }
}

/// The answer: each program with what came of it, the fence's own code where there is none,
/// whether the project says what its tests are run with, and whether there is nothing to tell the
/// person first: one of them starts, and one green run is what a review asks for.
pub fn answer_of(fence: Option<&'static str>, known: bool, tried: &[(&str, &str, Ended)]) -> Value {
    let rows: Vec<Value> = tried
        .iter()
        .map(|(t, s, code)| json!({ "tool": t, "said": s, "exit": code }))
        .collect();
    let go = fence.is_none() && known && tried.iter().any(|(_, s, _)| *s == STARTS);
    json!({ "go": go, "known": known, "sandbox": fence, "tools": rows })
}

const RULES: &str = "rules";
const OPEN_DIR: &str = "open";
const DENIED_DIR: &str = "denied";

/// A folder of a run's own, gone with it.
struct Room(PathBuf);

impl Room {
    /// Under `/private/tmp` or `/tmp`, never the account's own temp folder: a work seat does not
    /// read that one. The name is made up and must be new; only this account reads it.
    fn new() -> std::io::Result<Room> {
        let mac = Path::new("/private/tmp");
        let top = if mac.is_dir() { mac } else { Path::new("/tmp") };
        let id = crate::sessions::new_id("aib-try-").map_err(std::io::Error::other)?;
        let room = Room(top.join(id));
        std::fs::create_dir(&room.0)?;
        crate::platform::create_private_dir(&room.0)?;
        for d in [OPEN_DIR, DENIED_DIR] {
            std::fs::create_dir(room.0.join(d))?;
        }
        Ok(room)
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_dir_all(&self.0) {
            tracing::warn!(error = %e, "dev-flow: a trial's folder not removed");
        }
    }
}

/// Run `line`, its output into `out`, with the search path and the home folder of aibd and
/// nothing else of its environment.
fn run_line(line: &[OsString], cwd: &Path, out: &Path) -> Ran {
    let (program, args) = line.split_first().ok_or(NOT_TRIED)?;
    let file = std::fs::File::create(out).map_err(|_| NOT_TRIED)?;
    let mut cmd = Command::new(program);
    cmd.args(args)
        .current_dir(cwd)
        .env_clear()
        .stdin(Stdio::null())
        .stderr(file.try_clone().map_err(|_| NOT_TRIED)?)
        .stdout(file);
    for k in ["PATH", "HOME"] {
        if let Some(v) = std::env::var_os(k) {
            cmd.env(k, v);
        }
    }
    let mut child = cmd.spawn().map_err(|_| NOT_TRIED)?;
    let op = crate::timers::DEV_FLOW_TRY_WAIT.begin(None);
    loop {
        match child.try_wait() {
            Ok(Some(s)) => return code_of(s),
            Ok(None) if op.tick() => {}
            not_ended => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(not_ended.map_or(NOT_TRIED, |_| TOO_SLOW));
            }
        }
    }
}

fn code_of(s: std::process::ExitStatus) -> Ran {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(n) = s.signal() {
            return Ok(128 + n);
        }
    }
    s.code().ok_or(NOT_TRIED)
}

/// `name` in `path`, a file as it really stands; a whole path is itself.
fn found(name: &str, path: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    let there = |p: PathBuf| p.is_file().then_some(p);
    if Path::new(name).is_absolute() {
        return there(PathBuf::from(name));
    }
    std::env::split_paths(path?).find_map(|d| there(d.join(name)))
}

/// Try `programs` behind `fence`, one trial at a time on this aibd.
fn try_all(fence: &Fence, programs: &[&'static str]) -> Vec<Tried> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let none = |why| programs.iter().map(|p| (*p, why, None)).collect();
    let denied = read_denied(&aib_seatopen::work_settings(aib_seatopen::home_uid()));
    let out_denied = matches!(fence, Fence::Mac(_)) && output_denied(&denied);
    let room = match Room::new() {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!(error = %e, "dev-flow: no folder for a trial");
            return none(NOT_TRIED);
        }
    };
    let mut hidden = denied;
    hidden.push(room.0.join(DENIED_DIR).to_string_lossy().into_owned());
    if matches!(fence, Fence::Mac(_)) {
        let rules = mac_rules(&room.0.to_string_lossy(), &hidden);
        let kept = rules.map(|r| std::fs::write(room.0.join(RULES), r));
        if !matches!(kept, Some(Ok(()))) {
            return none(NOT_TRIED);
        }
    }
    let run = |program: &Path, args: &[&str], out: Out| {
        let dir = match out {
            Out::Open => OPEN_DIR,
            Out::Denied => DENIED_DIR,
        };
        let line = argv(fence, program, args, &room.0, &hidden);
        run_line(&line, &room.0, &room.0.join(dir).join("out"))
    };
    let path = std::env::var_os("PATH");
    // the sandbox itself first: one that runs nothing says nothing of a program
    let real = |name: &str| found(name, path.as_deref());
    match real("true").map(|t| run(&t, &[], Out::Open)) {
        Some(Ok(0)) => {}
        Some(Err(TOO_SLOW)) => return none(TOO_SLOW),
        _ => return none(NOT_TRIED),
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    programs
        .iter()
        .map(|p| {
            if !allowed(p) {
                return (*p, NOT_ALLOWED, None);
            }
            let at = real(p);
            let (s, code) = judged(at.as_deref(), home.as_deref(), out_denied, &|a, o| {
                run(a, &["--version"], o)
            });
            (*p, s, code)
        })
        .collect()
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct In {
    #[serde(rename = "type")]
    _kind: String,
    project: String,
}

/// The names in `folder`, its own files only; none when it is not read.
fn names_in(folder: &Path) -> Vec<String> {
    let Ok(dir) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    dir.filter_map(|e| e.ok()?.file_name().into_string().ok())
        .collect()
}

/// `dev_flow_try_tools`: see the module text. `try_them` runs the programs.
pub(crate) fn answer(
    on: bool,
    opened: crate::dev_flow::Opened,
    os: &str,
    body: &Value,
    find: &dyn Fn(&str) -> Option<PathBuf>,
    try_them: &dyn Fn(&Fence, &[&'static str]) -> Vec<Tried>,
) -> Said {
    let db = gate(on, opened)?;
    let b: In = parse(body, TAKES)?;
    if !id_ok(&b.project) {
        return Err(bad("invalid_request", "project is an id"));
    }
    let Some(view) = db.split_view(&b.project).map_err(read_failed)? else {
        return Err(crate::dev_flow::Refused::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "no such project",
        ));
    };
    let fence = match fence(os, find) {
        Ok(f) => f,
        Err(why) => return Ok((StatusCode::OK, answer_of(Some(why), true, &[]))),
    };
    let kept = db.project_folder(&b.project).map_err(read_failed)?;
    let folder = kept.map(|f| PathBuf::from(f.folder));
    let files = folder.as_deref().map_or_else(Vec::new, names_in);
    let script = folder.as_deref().and_then(test_script);
    // a task put aside is not worked, so nothing asks whether its tests run
    let aside = db.aside_now().map_err(read_failed)?;
    let tests: Vec<&str> = view
        .items
        .iter()
        .filter(|i| i.skip_at.is_none() && !aside.contains(&i.id))
        .map(|i| i.how_to_test.as_str())
        .collect();
    let w = wanted(&files, script.as_deref(), &tests);
    let tried = try_them(&fence, &w.programs);
    Ok((StatusCode::OK, answer_of(None, w.known, &tried)))
}

/// The page's act (seat_input let only the built-in page in this pairing through).
pub async fn page_act(_st: AppState, body: Value) -> Response {
    let got = tokio::task::spawn_blocking(move || {
        let path = std::env::var_os("PATH");
        let find = |n: &str| found(n, path.as_deref());
        answer(
            plugin_on(),
            opened(),
            std::env::consts::OS,
            &body,
            &find,
            &try_all,
        )
    })
    .await;
    said(got.unwrap_or_else(|_| Err(not_finished())))
}

#[cfg(test)]
mod tests;
