//! What `ez2-login-gate` does with one root login (SPEC-host-login-ticket-3e53b-1205 v2.1 §3;
//! PLAN-host-login-gate-6770f-1205 r1 part 2). The ticket itself is
//! [`login_ticket`](aib_login_ticket); here are the files around it and the decision what to
//! exec. [`gate`] does everything except the exec: it returns an [`Outcome`] and the binary
//! either execs [`Outcome::exec`] or prints [`Outcome::say`] and leaves with exit 1.
//!
//! In order: mode file, host file, key files, the ticket (`EZ2_RUN_TICKET`), the count under
//! `flock` in the runs folder, the log line, the dispatch of `SSH_ORIGINAL_COMMAND`.
//!
//! - **Log mode never locks anyone out** (D4): whatever fails, the command runs; the failure is
//!   a red (a missing ticket: yellow) line in logins.log, and when that file cannot be written
//!   the same line goes to stderr, which sshd puts in the journal.
//! - **Enforce mode** runs only a green login.
//! - **No command** (an interactive login) is refused in both modes: the way in without a
//!   command is the host's own console.
//! - **The ticket never reaches the command:** the exec plan always drops `EZ2_RUN_TICKET`.
//! - **sftp:** `SSH_ORIGINAL_COMMAND` equal to one of [`SFTP_LITERALS`] or a line of the
//!   literals file runs the sftp server; sshd_config is never read here (f163c L1).

use aib_login_ticket::{self as login_ticket, Color, Mode, Reason, Ticket};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

pub const TICKET_ENV: &str = "EZ2_RUN_TICKET";
pub const SFTP_SERVER: &str = "/usr/lib/openssh/sftp-server";
pub const BASH: &str = "/bin/bash";
pub const SFTP_LITERALS: [&str; 2] = ["internal-sftp", SFTP_SERVER];
pub const LOG_MAX: u64 = 1024 * 1024;
pub const LOG_KEEP: u32 = 3;
/// How much of a command the log masking reads (the log keeps 60 characters of the result).
pub const MASK_SCAN: usize = 4096;

/// Every path the gate touches; the tests point them at a scratch folder.
#[derive(Debug, Clone)]
pub struct Place {
    pub mode: PathBuf,
    pub host: PathBuf,
    /// This host's ed25519 host key (`.pub`): the ticket must name it (v2).
    pub hostkey: PathBuf,
    pub p256: PathBuf,
    pub mldsa: PathBuf,
    pub sftp: PathBuf,
    pub runs: PathBuf,
    pub log: PathBuf,
    /// The two programs a login is handed to; only `--self-test` reads these (the exec plan
    /// uses the fixed paths).
    pub bash: PathBuf,
    pub sftp_server: PathBuf,
}

impl Place {
    pub fn host_default() -> Self {
        let etc = Path::new("/etc/ez2-cloud");
        Place {
            mode: etc.join("login-gate.mode"),
            host: etc.join("login-gate.host"),
            hostkey: PathBuf::from("/etc/ssh/ssh_host_ed25519_key.pub"),
            p256: etc.join("consent-keys/p256.pub"),
            mldsa: etc.join("consent-keys/mldsa65.pub"),
            sftp: etc.join("login-gate.sftp"),
            runs: PathBuf::from("/var/lib/ez2-login/runs"),
            log: PathBuf::from("/var/log/ez2-cloud/logins.log"),
            bash: PathBuf::from(BASH),
            sftp_server: PathBuf::from(SFTP_SERVER),
        }
    }
}

/// What the login brought: the three things sshd hands the forced command.
#[derive(Debug, Clone, Default)]
pub struct Login {
    pub ticket: Option<String>,
    pub command: Option<String>,
    pub connection: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Exec {
    Sftp,
    Bash(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    /// `Some` = run this (always without [`TICKET_ENV`]); `None` = refused, exit 1.
    pub exec: Option<Exec>,
    /// One line for the client when refused.
    pub say: String,
    /// The line written to logins.log (or to stderr when that failed).
    pub line: String,
    /// The log file could not be written: the binary prints [`Outcome::line`] to stderr.
    pub log_failed: bool,
}

/// The program to exec for a plan, always without the ticket in its environment (c2f0b N2).
pub fn command_for(exec: &Exec) -> std::process::Command {
    let mut c = match exec {
        Exec::Sftp => std::process::Command::new(SFTP_SERVER),
        Exec::Bash(cmd) => {
            let mut c = std::process::Command::new(BASH);
            c.arg("-c").arg(cmd);
            c
        }
    };
    c.env_remove(TICKET_ENV);
    c
}

/// Which program the original command is for; `None` = no command (interactive).
pub fn dispatch(command: Option<&str>, extra_sftp: &[String]) -> Option<Exec> {
    let c = command.filter(|c| !c.trim().is_empty())?;
    if SFTP_LITERALS.contains(&c) || extra_sftp.iter().any(|l| l == c) {
        Some(Exec::Sftp)
    } else {
        Some(Exec::Bash(c.to_owned()))
    }
}

/// The literals file: one literal per line, blank lines and `#` comments skipped.
pub fn parse_sftp_literals(file: Option<&str>) -> Vec<String> {
    file.unwrap_or("")
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

/// Where the connection came from, as a class (never the address): `SSH_CONNECTION` is
/// `<client ip> <client port> <server ip> <server port>`.
pub fn source_class(connection: Option<&str>) -> &'static str {
    use std::net::IpAddr;
    let Some(ip) = connection
        .and_then(|c| c.split(' ').next())
        .and_then(|a| a.parse::<IpAddr>().ok())
    else {
        return "unknown";
    };
    match ip {
        IpAddr::V4(v) if v.is_loopback() => "local",
        // 100.64.0.0/10
        IpAddr::V4(v) if v.octets()[0] == 100 && (v.octets()[1] & 0xc0) == 64 => "tailnet",
        IpAddr::V6(v) if v.is_loopback() => "local",
        // the tailnet ULA /48: segments fd7a 115c a1e0
        IpAddr::V6(v) if v.segments()[..3] == [0xfd7a, 0x115c, 0xa1e0] => "tailnet",
        _ => "public",
    }
}

/// The command for the log: printable ASCII only (anything else and `"` become `?`), a run of
/// 20 or more key-like characters cut to its first 4 and `...`, and then the first 60 characters.
/// The masking runs over the command before the cut (f163c L1): a key that starts near
/// character 60 is masked as a whole, not printed up to the cut. Only the first
/// [`MASK_SCAN`] characters are looked at.
pub fn mask_command(command: &str) -> String {
    let keyish = |c: char| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=' | '_' | '-');
    let all: Vec<char> = command
        .chars()
        .take(MASK_SCAN)
        .map(|c| {
            if (c.is_ascii_graphic() || c == ' ') && c != '"' {
                c
            } else {
                '?'
            }
        })
        .collect();
    let mut out = String::new();
    let mut i = 0;
    while i < all.len() {
        let mut j = i;
        while j < all.len() && keyish(all[j]) {
            j += 1;
        }
        if j - i >= 20 {
            out.extend(&all[i..i + 4]);
            out.push_str("...");
            i = j;
        } else if j > i {
            out.extend(&all[i..j]);
            i = j;
        } else {
            out.push(all[i]);
            i += 1;
        }
    }
    out.chars().take(60).collect()
}

/// `YYYY-MM-DDTHH:MM:SSZ` from UTC seconds (no time zone database on the path of a login).
pub fn iso_utc(secs: u64) -> String {
    let days = secs / 86400;
    let (h, m, s) = ((secs % 86400) / 3600, (secs % 3600) / 60, secs % 60);
    // civil-from-days (H. Hinnant), valid for every day from 1970 on
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + u64::from(mo <= 2);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{m:02}:{s:02}Z")
}

/// What one login comes to, before the files around it are written.
struct Judged {
    ticket: Option<Ticket>,
    reason: Option<Reason>,
    count: Option<u32>,
}

#[allow(clippy::too_many_arguments)]
fn log_line(
    now: u64,
    mode: Mode,
    j: &Judged,
    color: Color,
    ran: bool,
    why_not: Option<&str>,
    source: &str,
    command: Option<&str>,
) -> String {
    let t = j.ticket.as_ref();
    let dash = || "-".to_owned();
    format!(
        "{} run={} sheet={} rid={} result={} reason={} ran={} mode={} src={} count={} cmd=\"{}\"",
        iso_utc(now),
        t.map_or_else(dash, |t| t.run.clone()),
        t.map_or_else(dash, |t| t.sheet[..16].to_owned()),
        t.map_or_else(dash, |t| t.rid.clone()),
        color.word(),
        why_not.or(j.reason.map(Reason::word)).unwrap_or("-"),
        if ran { "yes" } else { "no" },
        match mode {
            Mode::Log => "log",
            Mode::Enforce => "enforce",
        },
        source,
        j.count.map_or_else(dash, |c| c.to_string()),
        command.map(mask_command).unwrap_or_default(),
    )
}

fn read(p: &Path) -> Option<String> {
    fs::read_to_string(p).ok()
}

/// One more connection for this run, under an exclusive lock on its runs file. Any failure
/// of the folder, the lock or the file is the gate's own fault ([`Reason::CountUnusable`]).
pub fn count_under_lock(runs: &Path, t: &Ticket) -> Result<u32, Reason> {
    let bad = |_| Reason::CountUnusable;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(runs)
        .map_err(bad)?;
    let f = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(nix::libc::O_NOFOLLOW)
        .open(runs.join(&t.run))
        .map_err(bad)?;
    let mut f = nix::fcntl::Flock::lock(f, nix::fcntl::FlockArg::LockExclusive)
        .map_err(|_| Reason::CountUnusable)?;
    let mut before = String::new();
    f.read_to_string(&mut before).map_err(bad)?;
    let existing = (!before.is_empty()).then_some(before.as_str());
    let count = login_ticket::next_count(existing, t)?;
    f.seek(SeekFrom::Start(0)).map_err(bad)?;
    f.set_len(0).map_err(bad)?;
    f.write_all(login_ticket::render_run_file(t.exp, count).as_bytes())
        .map_err(bad)?;
    f.sync_all().map_err(bad)?;
    Ok(count)
}

/// Remove runs files whose ticket ended more than a day ago. Best effort: nothing here can
/// change what a login is allowed.
pub fn clear_stale_runs(runs: &Path, now: u64) {
    let Ok(dir) = fs::read_dir(runs) else { return };
    for e in dir.flatten() {
        let p = e.path();
        let is_file = e.file_type().is_ok_and(|t| t.is_file());
        if is_file && read(&p).is_some_and(|c| login_ticket::run_file_stale(&c, now)) {
            let _ = fs::remove_file(&p);
        }
    }
}

fn rotate(log: &Path) {
    if fs::metadata(log).map_or(0, |m| m.len()) < LOG_MAX {
        return;
    }
    let numbered = |n: u32| PathBuf::from(format!("{}.{n}", log.display()));
    for n in (1..LOG_KEEP).rev() {
        let _ = fs::rename(numbered(n), numbered(n + 1));
    }
    let _ = fs::rename(log, numbered(1));
}

fn append_log(log: &Path, line: &str) -> std::io::Result<()> {
    if let Some(dir) = log.parent() {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o750)
            .create(dir)?;
    }
    rotate(log);
    let mut f: File = OpenOptions::new()
        .append(true)
        .create(true)
        .mode(0o640)
        .custom_flags(nix::libc::O_NOFOLLOW)
        .open(log)?;
    f.write_all(format!("{line}\n").as_bytes())
}

/// This host's name for tickets: one line of lower-case letters and digits.
pub fn parse_host(file: Option<&str>) -> Option<String> {
    let h = file?.trim();
    let ok = (1..=16).contains(&h.len())
        && h.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
    ok.then(|| h.to_owned())
}

/// Everything but the exec.
pub fn gate(place: &Place, login: &Login, now: u64) -> Outcome {
    let mode = login_ticket::parse_mode(read(&place.mode).as_deref());
    let keys =
        login_ticket::parse_keys(read(&place.p256).as_deref(), read(&place.mldsa).as_deref());
    let host = parse_host(read(&place.host).as_deref());
    let hostkey = login_ticket::hostkey_of_pub(read(&place.hostkey).as_deref());
    let mut j = Judged {
        ticket: None,
        reason: None,
        count: None,
    };
    // a missing ticket is told apart first; then the gate's own files; then the ticket
    // ... then this host's key (v2: the ticket must name the key this host answers with)
    let checked = match (
        &host,
        &hostkey,
        login.ticket.as_deref().filter(|w| !w.is_empty()),
    ) {
        (_, _, None) => Err(Reason::NoTicket),
        (None, _, Some(_)) => Err(Reason::HostUnset),
        (_, None, Some(_)) => Err(Reason::HostkeyUnset),
        (Some(me), Some(hk), Some(w)) => {
            login_ticket::check(Some(w), keys.as_ref().map_err(|e| *e), me, hk, now)
        }
    };
    let plan = dispatch(
        login.command.as_deref(),
        &parse_sftp_literals(read(&place.sftp).as_deref()),
    );
    let outcome = match checked {
        // a login that will be refused for having no command does not use up a connection
        // (f163c L3, c2f0b N1)
        Ok(t) if plan.is_none() => {
            j.ticket = Some(t);
            Ok(())
        }
        Ok(t) => {
            let counted = count_under_lock(&place.runs, &t);
            clear_stale_runs(&place.runs, now);
            j.ticket = Some(t);
            counted.map(|c| j.count = Some(c))
        }
        Err(r) => Err(r),
    };
    let verdict = login_ticket::decide(mode, outcome);
    j.reason = verdict.reason;
    let (exec, why_not) = match (verdict.run, plan) {
        (true, Some(p)) => (Some(p), None),
        (_, None) => (None, Some("no-command")),
        (false, Some(_)) => (None, None),
    };
    let line = log_line(
        now,
        mode,
        &j,
        verdict.color,
        exec.is_some(),
        why_not,
        source_class(login.connection.as_deref()),
        login.command.as_deref(),
    );
    let log_failed = append_log(&place.log, &line).is_err();
    let say = match (&exec, why_not, j.reason) {
        (Some(_), _, _) => String::new(),
        (None, Some(w), _) => format!("ez2-login-gate: refused ({w}): this key runs commands only, use the host console to log in"),
        (None, None, r) => format!(
            "ez2-login-gate: refused ({}): this login carries no valid run ticket; nothing was run",
            r.map_or("-", Reason::word)
        ),
    };
    Outcome {
        exec,
        say,
        line,
        log_failed,
    }
}

/// `--self-test` (c2f0b D1): what a new gate file must pass before it replaces the old one.
/// The lines say what was found; `false` = do not install.
pub fn self_test(place: &Place) -> (Vec<String>, bool) {
    let mut out = Vec::new();
    let mut ok = true;
    let keys =
        login_ticket::parse_keys(read(&place.p256).as_deref(), read(&place.mldsa).as_deref());
    out.push(format!(
        "keys {}",
        if keys.is_ok() { "ok" } else { "UNUSABLE" }
    ));
    ok &= keys.is_ok();
    let host = parse_host(read(&place.host).as_deref());
    out.push(format!("host {}", host.as_deref().unwrap_or("UNSET")));
    ok &= host.is_some();
    // v2 tickets name this key; without it every ticket is the gate's fault
    let hostkey = login_ticket::hostkey_of_pub(read(&place.hostkey).as_deref());
    out.push(format!(
        "hostkey {}",
        hostkey.as_deref().map_or("UNSET", |h| &h[..16])
    ));
    ok &= hostkey.is_some();
    let raw = read(&place.mode);
    let mode = match (
        raw.as_deref().map(str::trim),
        login_ticket::parse_mode(raw.as_deref()),
    ) {
        (None, _) => "log (no mode file)",
        (Some("log"), _) => "log",
        (Some(_), Mode::Enforce) => "enforce",
        (Some(_), Mode::Log) => {
            ok = false;
            "UNREADABLE WORD (would run as log)"
        }
    };
    out.push(format!("mode {mode}"));
    // a missing program would only show after a good ticket had been counted (f163c L2)
    for (name, path) in [("bash", &place.bash), ("sftp-server", &place.sftp_server)] {
        use std::os::unix::fs::PermissionsExt;
        let runs =
            fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
        out.push(format!(
            "{name} {}",
            if runs { "ok" } else { "NOT EXECUTABLE" }
        ));
        ok &= runs;
    }
    (out, ok)
}

#[cfg(test)]
mod tests {
    use super::*;
    use aib_login_ticket::testkit::{self, Owner};

    const NBF: u64 = 1_796_450_000;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "ez2-login-gate-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// A host named hosta with the owner's keys; no mode file (= log).
    fn place(name: &str, o: &Owner) -> Place {
        let d = scratch(name);
        let (p, m) = testkit::key_files(o);
        fs::create_dir_all(d.join("keys")).unwrap();
        fs::write(d.join("keys/p256.pub"), p).unwrap();
        fs::write(d.join("keys/mldsa65.pub"), m).unwrap();
        fs::write(d.join("hostkey.pub"), testkit::hostkey_pub()).unwrap();
        fs::write(d.join("host"), "hosta\n").unwrap();
        Place {
            mode: d.join("mode"),
            host: d.join("host"),
            hostkey: d.join("hostkey.pub"),
            p256: d.join("keys/p256.pub"),
            mldsa: d.join("keys/mldsa65.pub"),
            sftp: d.join("sftp"),
            runs: d.join("runs"),
            log: d.join("log/logins.log"),
            bash: PathBuf::from("/bin/bash"),
            sftp_server: PathBuf::from("/bin/sh"),
        }
    }

    fn enforce(p: &Place) {
        fs::write(&p.mode, "enforce\n").unwrap();
    }

    fn login(ticket: Option<String>, command: &str) -> Login {
        Login {
            ticket,
            command: Some(command.to_owned()),
            connection: Some("100.64.0.9 50000 100.64.0.1 22".to_owned()),
        }
    }

    fn good(o: &Owner, max: u32) -> String {
        testkit::signed(o, &testkit::text("hosta", NBF, NBF + 1200, max))
    }

    fn log_of(p: &Place) -> String {
        fs::read_to_string(&p.log).unwrap_or_default()
    }

    #[test]
    fn a_good_ticket_runs_the_command_and_logs_green() {
        let o = testkit::owner(7);
        let p = place("green", &o);
        enforce(&p);
        let out = gate(&p, &login(Some(good(&o, 32)), "pct list"), NBF + 1);
        assert_eq!(
            out.exec,
            Some(Exec::Bash("pct list".into())),
            "reason: runs"
        );
        assert!(!out.log_failed, "reason: logged");
        let l = log_of(&p);
        for part in [
            "result=green",
            "reason=-",
            "ran=yes",
            "mode=enforce",
            "src=tailnet",
            "count=1",
            "rid=r1",
            "cmd=\"pct list\"",
            &format!("run={}", "b".repeat(32)),
            &format!("sheet={} ", "a".repeat(16)),
        ] {
            assert!(l.contains(part), "reason: {part} in {l}");
        }
        assert_eq!(l.lines().count(), 1, "reason: one line");
    }

    #[test]
    fn no_ticket_runs_yellow_in_log_mode_and_is_refused_in_enforce() {
        let o = testkit::owner(7);
        let p = place("noticket", &o);
        let out = gate(&p, &login(None, "uptime"), NBF);
        assert_eq!(
            out.exec,
            Some(Exec::Bash("uptime".into())),
            "reason: log runs"
        );
        assert!(
            log_of(&p).contains("result=yellow reason=no-ticket ran=yes mode=log"),
            "reason: yellow"
        );
        enforce(&p);
        let out = gate(&p, &login(None, "uptime"), NBF);
        assert_eq!(out.exec, None, "reason: enforce refuses");
        assert!(out.say.contains("refused (no-ticket)"), "reason: says why");
        assert!(
            log_of(&p).contains("result=red reason=no-ticket ran=no mode=enforce"),
            "reason: red"
        );
    }

    #[test]
    fn a_bad_ticket_runs_red_in_log_mode_and_is_refused_in_enforce() {
        let o = testkit::owner(7);
        let other = testkit::owner(9);
        let p = place("bad", &o);
        let out = gate(&p, &login(Some(good(&other, 32)), "uptime"), NBF);
        assert!(out.exec.is_some(), "reason: log runs");
        assert!(
            log_of(&p).contains("result=red reason=bad-p256 ran=yes"),
            "reason: red"
        );
        enforce(&p);
        let out = gate(&p, &login(Some(good(&other, 32)), "uptime"), NBF);
        assert_eq!(out.exec, None, "reason: enforce refuses");
        assert!(!p.runs.exists(), "reason: a bad ticket never counts");
    }

    #[test]
    fn max_plus_one_is_refused_and_counts_are_kept_per_run() {
        let o = testkit::owner(7);
        let p = place("max", &o);
        enforce(&p);
        let w = good(&o, 2);
        for n in 1..=2 {
            let out = gate(&p, &login(Some(w.clone()), "true"), NBF);
            assert!(out.exec.is_some(), "reason: connection {n}");
        }
        let out = gate(&p, &login(Some(w), "true"), NBF);
        assert_eq!(out.exec, None, "reason: third refused");
        assert!(out.say.contains("too-many"), "reason: says too-many");
        let l = log_of(&p);
        assert!(
            l.contains("count=1") && l.contains("count=2"),
            "reason: counts logged"
        );
        assert_eq!(
            fs::read_to_string(p.runs.join("b".repeat(32))).unwrap(),
            login_ticket::render_run_file(NBF + 1200, 2),
            "reason: the refused one did not count"
        );
    }

    #[test]
    fn same_run_in_parallel_counts_every_connection_once() {
        let o = testkit::owner(7);
        let p = place("parallel", &o);
        let t = login_ticket::parse_text(testkit::text("hosta", NBF, NBF + 1200, 32).as_bytes())
            .unwrap();
        let hands: Vec<_> = (0..8)
            .map(|_| {
                let (runs, t) = (p.runs.clone(), t.clone());
                std::thread::spawn(move || {
                    (0..4)
                        .map(|_| count_under_lock(&runs, &t).unwrap())
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        let mut all: Vec<u32> = hands.into_iter().flat_map(|h| h.join().unwrap()).collect();
        all.sort_unstable();
        assert_eq!(
            all,
            (1..=32).collect::<Vec<_>>(),
            "reason: 32 distinct counts"
        );
        assert_eq!(
            count_under_lock(&p.runs, &t),
            Err(Reason::TooMany),
            "reason: the 33rd"
        );
    }

    #[test]
    fn a_runs_folder_that_cannot_be_used_is_the_gates_fault() {
        let o = testkit::owner(7);
        let p = place("runsbad", &o);
        fs::write(&p.runs, "a file where the folder should be").unwrap();
        let out = gate(&p, &login(Some(good(&o, 32)), "true"), NBF);
        assert!(out.exec.is_some(), "reason: log mode still runs (D4)");
        assert!(
            log_of(&p).contains("result=red reason=gate-error-count ran=yes"),
            "reason: red, named"
        );
        enforce(&p);
        let out = gate(&p, &login(Some(good(&o, 32)), "true"), NBF);
        assert_eq!(out.exec, None, "reason: enforce refuses");
    }

    #[test]
    fn a_runs_file_that_is_a_link_is_not_followed() {
        let o = testkit::owner(7);
        let p = place("runslink", &o);
        fs::create_dir_all(&p.runs).unwrap();
        let target = p.runs.join("elsewhere");
        fs::write(&target, "").unwrap();
        std::os::unix::fs::symlink(&target, p.runs.join("b".repeat(32))).unwrap();
        enforce(&p);
        let out = gate(&p, &login(Some(good(&o, 32)), "true"), NBF);
        assert_eq!(out.exec, None, "reason: refused");
        assert_eq!(
            fs::read_to_string(&target).unwrap(),
            "",
            "reason: the target untouched"
        );
    }

    #[test]
    fn runs_files_a_day_past_their_end_are_cleared_and_younger_ones_kept() {
        let o = testkit::owner(7);
        let p = place("stale", &o);
        fs::create_dir_all(&p.runs).unwrap();
        let old = p.runs.join("0".repeat(32));
        let young = p.runs.join("1".repeat(32));
        let odd = p.runs.join("2".repeat(32));
        fs::write(
            &old,
            login_ticket::render_run_file(NBF - login_ticket::RUN_KEEP - 1, 3),
        )
        .unwrap();
        fs::write(
            &young,
            login_ticket::render_run_file(NBF - login_ticket::RUN_KEEP, 3),
        )
        .unwrap();
        fs::write(&odd, "garbage").unwrap();
        let out = gate(&p, &login(Some(good(&o, 32)), "true"), NBF);
        assert!(out.exec.is_some(), "reason: runs");
        assert!(!old.exists(), "reason: old cleared");
        assert!(
            young.exists() && odd.exists(),
            "reason: young and unreadable kept"
        );
    }

    #[test]
    fn keys_that_cannot_be_read_run_red_in_log_mode_and_refuse_in_enforce() {
        let o = testkit::owner(7);
        let p = place("keys", &o);
        fs::remove_file(&p.mldsa).unwrap();
        let out = gate(&p, &login(Some(good(&o, 32)), "true"), NBF);
        assert!(out.exec.is_some(), "reason: log mode runs (D4)");
        assert!(
            log_of(&p).contains("result=red reason=gate-error-keys ran=yes"),
            "reason: red, named"
        );
        // without a ticket it stays a yellow: the keys are not the reason
        let out = gate(&p, &login(None, "true"), NBF);
        assert!(
            out.exec.is_some() && out.line.contains("result=yellow reason=no-ticket"),
            "reason: yellow"
        );
        enforce(&p);
        let out = gate(&p, &login(Some(good(&o, 32)), "true"), NBF);
        assert_eq!(out.exec, None, "reason: enforce refuses");
        assert!(out.say.contains("gate-error-keys"), "reason: named");
    }

    #[test]
    fn a_host_file_that_is_missing_is_the_gates_fault() {
        let o = testkit::owner(7);
        let p = place("host", &o);
        fs::remove_file(&p.host).unwrap();
        let out = gate(&p, &login(Some(good(&o, 32)), "true"), NBF);
        assert!(out.exec.is_some(), "reason: log mode runs");
        assert!(
            out.line.contains("result=red reason=gate-error-host"),
            "reason: named"
        );
        enforce(&p);
        assert_eq!(
            gate(&p, &login(Some(good(&o, 32)), "true"), NBF).exec,
            None,
            "reason: enforce refuses"
        );
        assert_eq!(parse_host(Some("HOSTA")), None, "reason: case");
        assert_eq!(
            parse_host(Some("hosta\n")).as_deref(),
            Some("hosta"),
            "reason: good"
        );
    }

    /// v2 (PLAN-ticket-cap-line r1, f163c M1): the ticket names this host's ed25519 key. A
    /// ticket made for another key (what a fake host would have collected) is red in log mode and
    /// refused in enforce; a key file that is missing or not one ed25519 key is the gate's fault.
    #[test]
    fn a_ticket_for_another_host_key_and_a_missing_key_file() {
        let o = testkit::owner(7);
        let p = place("hostkey", &o);
        // another ed25519 key (bytes all 0x22)
        let other =
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAICIiIiIiIiIiIiIiIiIiIiIiIiIiIiIiIiIiIiIiIiIi x\n";
        assert!(
            login_ticket::hostkey_of_pub(Some(other)).is_some()
                && login_ticket::hostkey_of_pub(Some(other))
                    != login_ticket::hostkey_of_pub(Some(&testkit::hostkey_pub())),
            "reason: another_real_key {other:?}"
        );
        fs::write(&p.hostkey, other).unwrap();
        let out = gate(&p, &login(Some(good(&o, 32)), "true"), NBF);
        assert!(
            out.exec.is_some() && out.line.contains("result=red reason=wrong-hostkey"),
            "reason: log mode runs red {}",
            out.line
        );
        fs::remove_file(&p.hostkey).unwrap();
        let out = gate(&p, &login(Some(good(&o, 32)), "true"), NBF);
        assert!(
            out.exec.is_some() && out.line.contains("result=red reason=gate-error-hostkey"),
            "reason: missing key file {}",
            out.line
        );
        // without a ticket it stays a yellow: the key file is not the reason
        assert!(gate(&p, &login(None, "true"), NBF)
            .line
            .contains("result=yellow reason=no-ticket"));
        enforce(&p);
        let out = gate(&p, &login(Some(good(&o, 32)), "true"), NBF);
        assert!(
            out.exec.is_none() && out.say.contains("gate-error-hostkey"),
            "reason: enforce refuses"
        );
        fs::write(&p.hostkey, other).unwrap();
        let out = gate(&p, &login(Some(good(&o, 32)), "true"), NBF);
        assert!(
            out.exec.is_none() && out.say.contains("wrong-hostkey"),
            "reason: enforce refuses other key"
        );
        fs::write(&p.hostkey, testkit::hostkey_pub()).unwrap();
        assert!(
            gate(&p, &login(Some(good(&o, 32)), "true"), NBF)
                .exec
                .is_some(),
            "reason: own key runs"
        );
    }

    #[test]
    fn a_log_that_cannot_be_written_changes_no_verdict_and_says_so() {
        let o = testkit::owner(7);
        // enforce, no ticket: refused
        let p = place("logbad1", &o);
        enforce(&p);
        fs::write(p.log.parent().unwrap(), "a file where the folder should be").unwrap();
        let out = gate(&p, &login(None, "true"), NBF);
        assert!(
            out.exec.is_none() && out.log_failed,
            "reason: enforce + no ticket refused"
        );
        assert!(
            out.line.contains("reason=no-ticket ran=no"),
            "reason: the line is still made"
        );
        // enforce, good ticket: runs
        let out = gate(&p, &login(Some(good(&o, 32)), "true"), NBF);
        assert!(
            out.exec.is_some() && out.log_failed,
            "reason: enforce + good ticket runs"
        );
        // log mode: runs
        let p = place("logbad2", &o);
        fs::write(p.log.parent().unwrap(), "x").unwrap();
        let out = gate(&p, &login(None, "true"), NBF);
        assert!(
            out.exec.is_some() && out.log_failed,
            "reason: log mode runs"
        );
        assert!(
            out.line.contains("result=yellow"),
            "reason: line for stderr"
        );
    }

    #[test]
    fn no_command_is_refused_in_both_modes_even_with_a_good_ticket() {
        let o = testkit::owner(7);
        let p = place("nocmd", &o);
        for cmd in [None, Some(String::new()), Some("  ".to_owned())] {
            let l = Login {
                ticket: Some(good(&o, 32)),
                command: cmd,
                connection: None,
            };
            let out = gate(&p, &l, NBF);
            assert_eq!(out.exec, None, "reason: log mode refuses");
            assert!(out.say.contains("no-command"), "reason: named");
            assert!(
                out.line.contains("reason=no-command ran=no") && out.line.contains("src=unknown"),
                "reason: line"
            );
            assert!(out.line.contains("count=- "), "reason: not counted");
        }
        enforce(&p);
        let l = Login {
            ticket: Some(good(&o, 32)),
            command: None,
            connection: None,
        };
        assert_eq!(gate(&p, &l, NBF).exec, None, "reason: enforce refuses");
        assert!(
            !p.runs.exists(),
            "reason: a login without a command uses up no connection"
        );
    }

    #[test]
    fn sftp_literals_go_to_the_sftp_server_and_anything_else_to_bash() {
        let none: Vec<String> = Vec::new();
        assert_eq!(dispatch(Some("internal-sftp"), &none), Some(Exec::Sftp));
        assert_eq!(dispatch(Some(SFTP_SERVER), &none), Some(Exec::Sftp));
        assert_eq!(
            dispatch(Some("internal-sftp -l INFO"), &none),
            Some(Exec::Bash("internal-sftp -l INFO".into())),
            "reason: only the exact literal"
        );
        let extra = parse_sftp_literals(Some("# measured in S0\n/usr/libexec/sftp-server\n\n"));
        assert_eq!(extra, ["/usr/libexec/sftp-server"], "reason: file parsed");
        assert_eq!(
            dispatch(Some("/usr/libexec/sftp-server"), &extra),
            Some(Exec::Sftp)
        );
        assert_eq!(
            dispatch(Some("scp -t /root/x"), &extra),
            Some(Exec::Bash("scp -t /root/x".into()))
        );
        assert_eq!(dispatch(None, &extra), None);
        // through the gate, with the file
        let o = testkit::owner(7);
        let p = place("sftp", &o);
        fs::write(&p.sftp, "/usr/libexec/sftp-server\n").unwrap();
        let out = gate(
            &p,
            &login(Some(good(&o, 32)), "/usr/libexec/sftp-server"),
            NBF,
        );
        assert_eq!(out.exec, Some(Exec::Sftp), "reason: literal from the file");
    }

    #[test]
    fn the_ticket_is_dropped_from_the_environment_of_whatever_runs() {
        use std::ffi::OsStr;
        let dropped = |c: &std::process::Command| {
            c.get_envs()
                .any(|(k, v)| k == OsStr::new(TICKET_ENV) && v.is_none())
        };
        let b = command_for(&Exec::Bash("pct list".into()));
        assert_eq!(b.get_program(), OsStr::new("/bin/bash"), "reason: bash");
        assert_eq!(
            b.get_args().collect::<Vec<_>>(),
            [OsStr::new("-c"), OsStr::new("pct list")],
            "reason: the command is one argument"
        );
        assert!(dropped(&b), "reason: bash without the ticket");
        let s = command_for(&Exec::Sftp);
        assert_eq!(
            s.get_program(),
            OsStr::new(SFTP_SERVER),
            "reason: sftp server"
        );
        assert_eq!(s.get_args().count(), 0, "reason: no arguments");
        assert!(dropped(&s), "reason: sftp without the ticket");
        // the same plan in log mode and in enforce mode: one function makes both
        let o = testkit::owner(7);
        let p = place("unset", &o);
        let out = gate(&p, &login(None, "true"), NBF);
        assert!(
            dropped(&command_for(&out.exec.unwrap())),
            "reason: log mode"
        );
    }

    #[test]
    fn mode_file_missing_or_garbage_is_log() {
        let o = testkit::owner(7);
        let p = place("mode", &o);
        assert!(
            gate(&p, &login(None, "true"), NBF).exec.is_some(),
            "reason: missing = log"
        );
        fs::write(&p.mode, "Enforce!\n").unwrap();
        let out = gate(&p, &login(None, "true"), NBF);
        assert!(
            out.exec.is_some() && out.line.contains("mode=log"),
            "reason: garbage = log"
        );
    }

    #[test]
    fn the_log_rotates_at_one_mebibyte_and_keeps_three() {
        let o = testkit::owner(7);
        let p = place("rotate", &o);
        fs::create_dir_all(p.log.parent().unwrap()).unwrap();
        let n = |i: u32| PathBuf::from(format!("{}.{i}", p.log.display()));
        fs::write(&p.log, vec![b'x'; LOG_MAX as usize]).unwrap();
        fs::write(n(1), "one").unwrap();
        fs::write(n(2), "two").unwrap();
        fs::write(n(3), "three").unwrap();
        gate(&p, &login(None, "true"), NBF);
        assert_eq!(
            log_of(&p).lines().count(),
            1,
            "reason: fresh file with the new line"
        );
        assert_eq!(
            fs::metadata(n(1)).unwrap().len(),
            LOG_MAX,
            "reason: full file is .1"
        );
        assert_eq!(fs::read_to_string(n(2)).unwrap(), "one", "reason: .1 -> .2");
        assert_eq!(
            fs::read_to_string(n(3)).unwrap(),
            "two",
            "reason: .2 -> .3, old .3 gone"
        );
        // under the limit nothing moves
        gate(&p, &login(None, "true"), NBF);
        assert_eq!(log_of(&p).lines().count(), 2, "reason: appended");
    }

    /// The cross-end fixture aibd's consent_ticket test signs (PLAN-login-ticket-issue-aibd r2).
    const AIBD_FIXTURE: &str =
        include_str!("../../aib-login-ticket/fixtures/cross-end/ticket-v2.txt");

    fn aibd_fixture(key: &str) -> &'static str {
        AIBD_FIXTURE
            .lines()
            .find_map(|l| l.strip_prefix(key).and_then(|r| r.strip_prefix('=')))
            .unwrap()
    }

    /// The host key value of the fixture's `.pub` line, as the gate reads its own file. aibd
    /// wrote that line from the sheet's `# gate-ssh:` HostKey (PLAN-ticket-cap-line r1 N1: one
    /// ed25519 key, the same value on both ends).
    fn aibd_fixture_hostkey() -> String {
        login_ticket::hostkey_of_pub(Some(aibd_fixture("hostkey_pub"))).unwrap()
    }

    /// The fixture owner's two public key files, as the host has them.
    fn aibd_fixture_keys() -> login_ticket::Keys {
        let seed: u8 = aibd_fixture("seed").parse().unwrap();
        let o = testkit::owner(seed);
        let ml = aib_login_ticket::mldsa::SigningKey::from_seed(&[seed; 32]).public_bytes();
        login_ticket::parse_keys(
            Some(&testkit::key_files(&o).0),
            Some(&login_ticket::key_line("mldsa65", &ml)),
        )
        .unwrap()
    }

    #[test]
    fn login_gate_accepts_the_aibd_fixture_ticket() {
        let now: u64 = aibd_fixture("now").parse().unwrap();
        let keys = aibd_fixture_keys();
        let hk = aibd_fixture_hostkey();
        let w = aibd_fixture("wire");
        let got = login_ticket::check(Some(w), Ok(&keys), aibd_fixture("host"), &hk, now);
        let v = login_ticket::decide(Mode::Enforce, got.as_ref().map(|_| ()).map_err(|r| *r));
        assert!(v.run && v.color == Color::Green, "reason: green {v:?}");
        let t = got.unwrap();
        assert_eq!((t.rid.as_str(), t.max), ("r1", 3), "reason: fixture_fields");
        // the wrong host
        assert_eq!(
            login_ticket::check(Some(w), Ok(&keys), "eu03", &hk, now).err(),
            Some(Reason::WrongHost),
            "reason: other_host_refused"
        );
        // the host named, but answering with another key (a ticket a fake host collected)
        assert_eq!(
            login_ticket::check(Some(w), Ok(&keys), "gatea", &"0".repeat(64), now).err(),
            Some(Reason::WrongHostkey),
            "reason: other_hostkey_refused"
        );
        // one byte of the text changed
        let (text, der, ml) = login_ticket::split_wire(w).unwrap();
        let mut t2 = text.clone();
        let at = t2.iter().position(|b| *b == b'r').unwrap();
        t2[at + 4] ^= 1;
        assert!(
            login_ticket::check(
                Some(&login_ticket::wire(&t2, &der, &ml)),
                Ok(&keys),
                "gatea",
                &hk,
                now
            )
            .is_err(),
            "reason: changed_text_refused"
        );
    }

    /// f163c L2 (r2): P-256 right, only the ML-DSA part changed ⇒ refused (the knife that takes
    /// out the ML-DSA check bites here).
    #[test]
    fn login_gate_refuses_a_ticket_with_only_the_mldsa_part_changed() {
        let now: u64 = aibd_fixture("now").parse().unwrap();
        let keys = aibd_fixture_keys();
        let hk = aibd_fixture_hostkey();
        let (text, der, mut ml) = login_ticket::split_wire(aibd_fixture("wire")).unwrap();
        ml[100] ^= 1;
        assert_eq!(
            login_ticket::check(
                Some(&login_ticket::wire(&text, &der, &ml)),
                Ok(&keys),
                "gatea",
                &hk,
                now
            )
            .err(),
            Some(Reason::BadMlDsa),
            "reason: mldsa_only_change_refused"
        );
    }

    #[test]
    fn source_is_a_class_never_an_address() {
        assert_eq!(source_class(Some("100.64.0.1 1 100.64.0.2 22")), "tailnet");
        assert_eq!(source_class(Some("100.127.255.255 1 x 22")), "tailnet"); // ip-literal-ok: the top of 100.64.0.0/10 (RFC 6598), a range edge, not a machine

        // both sides of each edge of 100.64.0.0/10; the two just outside are public addresses,
        // which this repository never writes as text (public-leak, #932): built from numbers
        let below = format!("{} 1 x 22", std::net::Ipv4Addr::new(100, 63, 0, 1));
        let above = format!("{} 1 x 22", std::net::Ipv4Addr::new(100, 128, 0, 1));
        for (c, want) in [
            (below.as_str(), "public"),
            ("100.64.0.1 1 x 22", "tailnet"),
            ("100.127.0.1 1 x 22", "tailnet"), // ip-literal-ok: inside the top of 100.64.0.0/10, a range edge, not a machine
            (above.as_str(), "public"),
        ] {
            assert_eq!(source_class(Some(c)), want, "reason: {c}");
        }
        assert_eq!(source_class(Some("127.0.0.1 1 x 22")), "local");
        assert_eq!(source_class(Some("::1 1 x 22")), "local");
        assert_eq!(source_class(Some("fd7a:115c:a1e0::1 1 x 22")), "tailnet"); // ip-literal-ok: inside Tailscale's ULA /48, a range sample, not a machine
        assert_eq!(source_class(Some("2001:db8::1 1 x 22")), "public");
        assert_eq!(source_class(Some("192.0.2.7 1 x 22")), "public");
        assert_eq!(source_class(Some("garbage")), "unknown");
        assert_eq!(source_class(None), "unknown");
        let o = testkit::owner(7);
        let p = place("src", &o);
        let l = Login {
            ticket: None,
            command: Some("true".into()),
            connection: Some("192.0.2.7 50000 198.51.100.1 22".into()),
        };
        let out = gate(&p, &l, NBF);
        assert!(
            out.line.contains("src=public") && !out.line.contains("192.0.2.7"),
            "reason: no address"
        );
    }

    #[test]
    fn the_command_in_the_log_is_cut_and_masked() {
        assert_eq!(mask_command("pct list"), "pct list");
        assert_eq!(
            mask_command(&"x ".repeat(40)).chars().count(),
            60,
            "reason: 60 characters"
        );
        assert_eq!(
            mask_command("TOKEN=abcdefghijklmnopqrstuvwxyz0123456789 run"),
            "TOKE... run",
            "reason: a long key-like run"
        );
        assert_eq!(
            mask_command("echo 0123456789abcdefghi"),
            "echo 0123456789abcdefghi",
            "reason: 19 kept"
        );
        assert_eq!(
            mask_command("say \"hi\"\n\u{4e2d}"),
            "say ?hi???",
            "reason: quotes, control, non-ASCII"
        );
        // a key that starts near the cut is masked as a whole, never printed up to the cut (f163c L1)
        let near = format!("{}{}", ". ".repeat(22), "K".repeat(40));
        assert_eq!(
            mask_command(&near),
            format!("{}KKKK...", ". ".repeat(22)),
            "reason: key from character 45"
        );
        let at = format!("{}{}", "a ".repeat(29), "S".repeat(40));
        assert!(
            !mask_command(&at).contains("SSSSS"),
            "reason: key from character 59"
        );
        assert_eq!(
            mask_command(&"y ".repeat(5000)).chars().count(),
            60,
            "reason: long command"
        );
    }

    #[test]
    fn iso_utc_is_right_on_known_days() {
        assert_eq!(iso_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_utc(951_782_399), "2000-02-28T23:59:59Z");
        assert_eq!(iso_utc(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(iso_utc(1_709_251_199), "2024-02-29T23:59:59Z");
        assert_eq!(iso_utc(1_796_450_000), "2026-12-05T05:53:20Z");
    }

    #[test]
    fn self_test_fails_on_a_missing_key_or_host_and_an_odd_mode_word() {
        let o = testkit::owner(7);
        let p = place("selftest", &o);
        let (lines, ok) = self_test(&p);
        assert!(ok, "reason: good place {lines:?}");
        assert_eq!(
            lines,
            [
                "keys ok",
                "host hosta",
                "hostkey 4907c2faf4db2d44",
                "mode log (no mode file)",
                "bash ok",
                "sftp-server ok"
            ]
        );
        let mut q = p.clone();
        q.sftp_server = p.host.clone(); // a file that is there but not executable
        let (lines, ok) = self_test(&q);
        assert!(
            !ok && lines[5] == "sftp-server NOT EXECUTABLE",
            "reason: sftp-server {lines:?}"
        );
        q.sftp_server = p.sftp_server.clone();
        q.bash = p.runs.join("no-such-program");
        let (lines, ok) = self_test(&q);
        assert!(
            !ok && lines[4] == "bash NOT EXECUTABLE",
            "reason: bash {lines:?}"
        );
        enforce(&p);
        assert_eq!(self_test(&p).0[3], "mode enforce");
        fs::write(&p.mode, "enforced\n").unwrap();
        assert!(!self_test(&p).1, "reason: odd mode word");
        fs::write(&p.mode, "log\n").unwrap();
        assert!(self_test(&p).1, "reason: log word");
        fs::remove_file(&p.host).unwrap();
        assert!(!self_test(&p).1, "reason: host unset");
        fs::write(&p.host, "hosta\n").unwrap();
        fs::write(&p.hostkey, format!("ssh-rsa {}\n", testkit::HOSTKEY_B64)).unwrap();
        let (lines, ok) = self_test(&p);
        assert!(
            !ok && lines[2] == "hostkey UNSET",
            "reason: hostkey {lines:?}"
        );
        fs::write(&p.hostkey, testkit::hostkey_pub()).unwrap();
        fs::remove_file(&p.p256).unwrap();
        let (lines, ok) = self_test(&p);
        assert!(!ok && lines[0] == "keys UNUSABLE", "reason: keys");
    }
}
