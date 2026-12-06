// SPDX-License-Identifier: Apache-2.0
//! `aib-cloud-host host-seat` — the only command the read-only host seat's key reaches
//! (PLAN-host-seat-readonly-and-site-ssh-6770f-1206 r1 甲; THREAT-host-seat-on-server-c2f0b-1206).
//!
//! The key's line (in a root-owned `authorized_keys` of the `ez2seat` account, which has no
//! password and is in no admin group) is
//! `restrict,command="sudo -n /usr/local/sbin/aib-cloud-host host-seat"`, and
//! `/etc/sudoers.d/ez2seat` allows exactly that, with `env_keep` for `SSH_ORIGINAL_COMMAND`
//! only. So this runs as root, asked for by `ez2seat`, never by anyone else:
//!
//! - **Who** ([`who_ok`]): effective uid 0, `SUDO_USER` is `ez2seat`, `SUDO_UID` is that
//!   account's uid, and `SUDO_COMMAND` is this command word for word. Under sudo the real uid
//!   is root too, so `SUDO_UID` is what says who asked.
//! - **Off switch**: while [`OFF_FILE`] exists everything is refused.
//! - **What** ([`parse`]): `SSH_ORIGINAL_COMMAND` is data, never run. A closed table of
//!   read-only actions, each one an existing, reviewed subcommand of this binary (or
//!   `pct status`); a CT must be one a site record names, a site code one a record has.
//!   Anything else is `refused` (exit 2). The table is not to grow (f163c r0 2).
//! - **Output** ([`shape`]): every line through the secret-value mask, the host's own words
//!   and every address and domain name masked, cut at [`OUT_MAX`] bytes.
//! - **Log**: one line per request in [`LOG`] (time, action, outcome; never the output).
//!
//! Not a defence on its own (c2f0b N1): the key is a file the owner's account can read; what
//! holds is that this is all the key can run.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::probe::run_capture_bounded;

pub const SELF_BIN: &str = "/usr/local/sbin/aib-cloud-host";
pub const SEAT_USER: &str = "ez2seat";
/// What sudo is allowed to run, and what `SUDO_COMMAND` must say.
pub const SUDO_LINE: &str = "/usr/local/sbin/aib-cloud-host host-seat";
pub const OFF_FILE: &str = "/etc/ez2-cloud/host-seat.off";
pub const LOG: &str = "/var/log/ez2-cloud/host-seat.log";
pub const RECORDS: &str = "/var/lib/ez2-cloud/sites";
/// One request at a time (c2f0b N2): a second one while this is held is `busy`.
pub const LOCK: &str = "/run/ez2-cloud-host-seat.lock";
pub const PCT: &str = "/usr/sbin/pct";
/// Most bytes answered to the seat for one request.
pub const OUT_MAX: usize = 64 * 1024;
/// Longest request taken at all.
pub const REQUEST_MAX: usize = 200;
const RUN_SECS: u64 = 120;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// `site verify`: every site's checks.
    Status,
    /// `pct status <ct>` for a CT a site record names.
    CtStatus(u32),
    /// `site usage`: each site's disk use.
    Disk,
    /// `backup last`: the last nightly backup.
    Backup,
    /// `ct mask-status`: the host-information mask per CT.
    Mask,
    /// `site errors <code>`: one site's error summary.
    Errors(String),
    /// `site facts`: the host's facts.
    Facts,
}

impl Action {
    pub fn word(&self) -> &'static str {
        match self {
            Action::Status => "status",
            Action::CtStatus(_) => "ct-status",
            Action::Disk => "disk",
            Action::Backup => "backup",
            Action::Mask => "mask",
            Action::Errors(_) => "errors",
            Action::Facts => "facts",
        }
    }

    /// The program and its arguments; never anything from the request but a checked CT
    /// number or site code.
    pub fn argv(&self) -> (String, Vec<String>) {
        let own = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        match self {
            Action::Status => (SELF_BIN.to_owned(), own(&["site", "verify"])),
            Action::CtStatus(ct) => (PCT.to_owned(), vec!["status".to_owned(), ct.to_string()]),
            Action::Disk => (SELF_BIN.to_owned(), own(&["site", "usage"])),
            Action::Backup => (SELF_BIN.to_owned(), own(&["backup", "last"])),
            Action::Mask => (SELF_BIN.to_owned(), own(&["ct", "mask-status"])),
            Action::Errors(code) => (
                SELF_BIN.to_owned(),
                vec!["site".to_owned(), "errors".to_owned(), code.clone()],
            ),
            Action::Facts => (SELF_BIN.to_owned(), own(&["site", "facts"])),
        }
    }
}

/// The request (`SSH_ORIGINAL_COMMAND`) as one action of the table, against the CTs and
/// site codes the records name.
pub fn parse(request: Option<&str>, cts: &[u32], codes: &[String]) -> Result<Action, &'static str> {
    let r = request
        .map(str::trim)
        .filter(|r| !r.is_empty())
        .ok_or("no_command")?;
    if r.len() > REQUEST_MAX {
        return Err("refused");
    }
    // said on its own: the table would refuse these too, this says why
    if !r.bytes().all(|b| b.is_ascii_graphic() || b == b' ') {
        return Err("bad_bytes");
    }
    let w: Vec<&str> = r.split(' ').filter(|s| !s.is_empty()).collect();
    match w.as_slice() {
        ["status"] => Ok(Action::Status),
        ["disk"] => Ok(Action::Disk),
        ["backup"] => Ok(Action::Backup),
        ["mask"] => Ok(Action::Mask),
        ["facts"] => Ok(Action::Facts),
        ["ct-status", n] => {
            let ct = n
                .parse::<u32>()
                .ok()
                .filter(|_| n.len() <= 4 && n.bytes().all(|b| b.is_ascii_digit()))
                .ok_or("refused")?;
            if cts.contains(&ct) {
                Ok(Action::CtStatus(ct))
            } else {
                Err("unknown_ct")
            }
        }
        ["errors", code] => {
            if !aib_cloud::site::valid_code(code) {
                return Err("refused");
            }
            if codes.iter().any(|c| c == code) {
                Ok(Action::Errors((*code).to_owned()))
            } else {
                Err("unknown_site")
            }
        }
        _ => Err("refused"),
    }
}

/// Who asked: root by sudo, for the seat account, through exactly [`SUDO_LINE`].
pub fn who_ok(
    euid: u32,
    seat_uid: Option<u32>,
    sudo_uid: Option<&str>,
    sudo_user: Option<&str>,
    sudo_command: Option<&str>,
) -> Result<(), &'static str> {
    if euid != 0 {
        return Err("not_root");
    }
    let seat = seat_uid.ok_or("no_seat_account")?;
    if sudo_user != Some(SEAT_USER) || sudo_uid != Some(seat.to_string().as_str()) {
        return Err("not_the_seat");
    }
    if sudo_command != Some(SUDO_LINE) {
        return Err("not_the_seat_command");
    }
    Ok(())
}

/// The off switch (c2f0b M1): anything at `path`, a file, a link or a folder, turns the seat off.
pub fn off(path: &str) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// Whole e-mail addresses to `<email>` and everything after a `?` up to a blank to `?<query>`
/// (f163c L1: the address mask cuts at `@` and `=`, so `alice@` and `?token=abc` stayed).
pub fn mask_email_query(line: &str) -> String {
    let mut out = String::new();
    for (i, piece) in line.split(' ').enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let mut p = piece.to_owned();
        if let Some(q) = p.find('?') {
            p.truncate(q);
            p.push_str("?<query>");
        }
        let at = p.find('@');
        let is_email = at.is_some_and(|a| {
            let (l, r) = (&p[..a], &p[a + 1..]);
            !l.is_empty() && r.contains('.') && !r.starts_with('.')
        });
        if is_email {
            // keep what wraps the address (quotes, brackets, a trailing comma)
            let keep = |c: char| c.is_ascii_alphanumeric() || "._%+-@".contains(c);
            let s = p.find(keep).unwrap_or(0);
            let e = p.rfind(keep).map_or(p.len(), |e| e + 1);
            p = format!("{}<email>{}", &p[..s], &p[e..]);
        }
        out.push_str(&p);
    }
    out
}

/// What the seat is told: every line masked for secret values, e-mail addresses, query
/// strings, host words, addresses and domain names; at most [`OUT_MAX`] bytes, cut on a
/// character boundary and said.
pub fn shape(out: &str, hide: &aib_cloud::svc::HostHide) -> String {
    let mut s = String::new();
    for line in out.lines() {
        let l = aib_cloud::svc::mask_line(line);
        let l = mask_email_query(&l);
        let (l, _) = hide.hide(&l);
        s.push_str(&crate::worker_err::mask(&l));
        s.push('\n');
    }
    if s.len() > OUT_MAX {
        let mut end = OUT_MAX;
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        s.truncate(end);
        s.push_str("\n… cut at 64 KB\n");
    }
    s
}

/// `(ct, code)` of every site record.
pub fn records(dir: &str) -> (Vec<u32>, Vec<String>) {
    let (mut cts, mut codes) = (Vec::new(), Vec::new());
    let Ok(rd) = fs::read_dir(dir) else {
        return (cts, codes);
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.extension().and_then(|x| x.to_str()) != Some("json") {
            continue;
        }
        let Some(v) = fs::read_to_string(&p)
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        else {
            continue;
        };
        if let Some(ct) = v.get("ct").and_then(serde_json::Value::as_u64) {
            if let Ok(ct) = u32::try_from(ct) {
                cts.push(ct);
            }
        }
        if let Some(code) = v.get("site").and_then(serde_json::Value::as_str) {
            if aib_cloud::site::valid_code(code) {
                codes.push(code.to_owned());
            }
        }
    }
    (cts, codes)
}

fn log_line(word: &str, outcome: &str) {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let line = format!("{now} action={word} outcome={outcome}\n");
    let wrote = OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(LOG)
        .and_then(|mut f| f.write_all(line.as_bytes()));
    if wrote.is_err() {
        eprintln!("host-seat: the log could not be written");
    }
}

fn seat_uid() -> Option<u32> {
    let mut c = Command::new("id");
    c.args(["-u", SEAT_USER]);
    let (t, _) = run_capture_bounded(&mut c, Duration::from_secs(5), 64).ok()?;
    t.trim().parse().ok()
}

pub fn cmd(args: &[String]) -> Result<u8, String> {
    if !args.is_empty() {
        return Err(
            "host-seat takes no arguments (the request is SSH_ORIGINAL_COMMAND)".to_owned(),
        );
    }
    let env = |k: &str| std::env::var(k).ok();
    // /proc/self belongs to the effective uid (no libc call, no extra feature)
    let euid = {
        use std::os::unix::fs::MetadataExt;
        fs::metadata("/proc/self").map_or(u32::MAX, |m| m.uid())
    };
    if let Err(why) = who_ok(
        euid,
        seat_uid(),
        env("SUDO_UID").as_deref(),
        env("SUDO_USER").as_deref(),
        env("SUDO_COMMAND").as_deref(),
    ) {
        log_line("-", why);
        println!("refused {why}");
        return Ok(3);
    }
    if off(OFF_FILE) {
        log_line("-", "off");
        println!("refused off");
        return Ok(3);
    }
    // one at a time: held until this process ends
    let _held = match OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .mode(0o600)
        .open(LOCK)
        .map_err(|_| ())
        .and_then(|f| {
            nix::fcntl::Flock::lock(f, nix::fcntl::FlockArg::LockExclusiveNonblock).map_err(|_| ())
        }) {
        Ok(l) => l,
        Err(()) => {
            log_line("-", "busy");
            println!("refused busy");
            return Ok(3);
        }
    };
    let (cts, codes) = records(RECORDS);
    let action = match parse(env("SSH_ORIGINAL_COMMAND").as_deref(), &cts, &codes) {
        Ok(a) => a,
        Err(why) => {
            log_line("-", why);
            println!("refused {why}");
            return Ok(2);
        }
    };
    let Some(hide) = crate::customercmd::read_host_hide(0) else {
        log_line(action.word(), "unmaskable");
        println!("refused unmaskable");
        return Ok(3);
    };
    let (prog, argv) = action.argv();
    let mut c = Command::new(prog);
    c.args(&argv)
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .env("LC_ALL", "C");
    match run_capture_bounded(&mut c, Duration::from_secs(RUN_SECS), OUT_MAX * 4) {
        Ok((out, more)) => {
            print!("{}", shape(&out, &hide));
            if more {
                println!("… more than {} bytes, not read", OUT_MAX * 4);
            }
            log_line(action.word(), "ok");
            Ok(0)
        }
        Err(_) => {
            log_line(action.word(), "run_failed");
            println!("unavailable");
            Ok(3)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cts() -> Vec<u32> {
        vec![115, 116]
    }
    fn codes() -> Vec<String> {
        vec!["s-abc123".to_owned()]
    }

    #[test]
    fn the_table_is_closed() {
        let p = |r: &str| parse(Some(r), &cts(), &codes());
        assert_eq!(p("status"), Ok(Action::Status));
        assert_eq!(p("  disk "), Ok(Action::Disk));
        assert_eq!(p("backup"), Ok(Action::Backup));
        assert_eq!(p("mask"), Ok(Action::Mask));
        assert_eq!(p("facts"), Ok(Action::Facts));
        assert_eq!(p("ct-status 115"), Ok(Action::CtStatus(115)));
        assert_eq!(p("errors s-abc123"), Ok(Action::Errors("s-abc123".into())));
        for bad in [
            "bash",
            "status; rm -rf /",
            "status --json",
            "backup last --write x",
            "facts --write x",
            "site verify",
            "ct-status",
            "ct-status 115 116",
            "errors",
            "STATUS",
        ] {
            assert_eq!(p(bad), Err("refused"), "{bad}");
        }
        assert_eq!(parse(None, &cts(), &codes()), Err("no_command"));
        assert_eq!(p("   "), Err("no_command"));
    }

    #[test]
    fn a_ct_or_site_no_record_names_is_refused() {
        let p = |r: &str| parse(Some(r), &cts(), &codes());
        assert_eq!(p("ct-status 117"), Err("unknown_ct"));
        assert_eq!(p("ct-status 0115"), Ok(Action::CtStatus(115)));
        assert_eq!(p("ct-status 11500"), Err("refused"));
        assert_eq!(p("ct-status -1"), Err("refused"));
        assert_eq!(p("errors s-zzz999"), Err("unknown_site"));
        assert_eq!(p("errors ../etc"), Err("refused"));
    }

    #[test]
    fn odd_bytes_or_a_long_request_are_refused() {
        let p = |r: &str| parse(Some(r), &cts(), &codes());
        assert_eq!(p("status\nbash"), Err("bad_bytes"));
        assert_eq!(p("status\tx"), Err("bad_bytes"));
        assert_eq!(p("statüs"), Err("bad_bytes"));
        assert_eq!(p(&"x".repeat(REQUEST_MAX + 1)), Err("refused"));
    }

    #[test]
    fn the_argv_carries_only_checked_values() {
        assert_eq!(
            Action::Errors("s-abc123".into()).argv(),
            (
                SELF_BIN.to_owned(),
                vec!["site".into(), "errors".into(), "s-abc123".into()]
            )
        );
        assert_eq!(
            Action::CtStatus(115).argv(),
            (PCT.to_owned(), vec!["status".into(), "115".into()])
        );
        for a in [
            Action::Status,
            Action::Disk,
            Action::Backup,
            Action::Mask,
            Action::Facts,
        ] {
            let (_, v) = a.argv();
            assert!(!v.iter().any(|x| x.starts_with("--write")), "{v:?}");
        }
    }

    #[test]
    fn only_the_seat_through_its_sudo_line_gets_in() {
        let ok = who_ok(0, Some(990), Some("990"), Some(SEAT_USER), Some(SUDO_LINE));
        assert_eq!(ok, Ok(()));
        assert_eq!(
            who_ok(
                990,
                Some(990),
                Some("990"),
                Some(SEAT_USER),
                Some(SUDO_LINE)
            ),
            Err("not_root")
        );
        assert_eq!(
            who_ok(0, None, Some("990"), Some(SEAT_USER), Some(SUDO_LINE)),
            Err("no_seat_account")
        );
        assert_eq!(
            who_ok(0, Some(990), Some("1000"), Some(SEAT_USER), Some(SUDO_LINE)),
            Err("not_the_seat")
        );
        assert_eq!(
            who_ok(0, Some(990), Some("990"), Some("root"), Some(SUDO_LINE)),
            Err("not_the_seat")
        );
        assert_eq!(who_ok(0, Some(990), None, None, None), Err("not_the_seat"));
        assert_eq!(
            who_ok(
                0,
                Some(990),
                Some("990"),
                Some(SEAT_USER),
                Some("/usr/local/sbin/aib-cloud-host host-seat x")
            ),
            Err("not_the_seat_command")
        );
    }

    #[test]
    fn output_is_masked_and_capped() {
        let hide = aib_cloud::svc::HostHide::new(&["pve-eu-x9".to_owned()], "", 0);
        let out = "host pve-eu-x9 at 192.0.2.7 serves shop.example.com\ndb_password=hunter2\n";
        let s = shape(out, &hide);
        for leaked in ["pve-eu-x9", "192.0.2.7", "shop.example.com", "hunter2"] {
            assert!(!s.contains(leaked), "{leaked} in {s}");
        }
        let big = "a".repeat(OUT_MAX * 2);
        let s = shape(&big, &hide);
        assert!(
            s.len() <= OUT_MAX + 32 && s.ends_with("cut at 64 KB\n"),
            "{}",
            s.len()
        );
    }

    #[test]
    fn the_off_switch_is_anything_at_its_path() {
        let d = std::env::temp_dir().join(format!("aib-hostseat-off-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let f = d.join("host-seat.off");
        assert!(!off(f.to_str().unwrap()));
        fs::write(&f, "").unwrap();
        assert!(off(f.to_str().unwrap()));
        fs::remove_file(&f).unwrap();
        std::os::unix::fs::symlink("/nonexistent-target", &f).unwrap();
        assert!(off(f.to_str().unwrap()), "a dangling link is still off");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn emails_and_query_strings_are_masked_whole() {
        assert_eq!(
            mask_email_query("from alice@shop.example.com: x"),
            "from <email>: x"
        );
        assert_eq!(mask_email_query("\"bob.smith+1@x.io\","), "\"<email>\",");
        assert_eq!(
            mask_email_query("GET /wp-login.php?token=abc123&u=2 200"),
            "GET /wp-login.php?<query> 200"
        );
        assert_eq!(mask_email_query("a@b c@ @d x@.y"), "a@b c@ @d x@.y");
        let hide = aib_cloud::svc::HostHide::new(&[], "", 0);
        let s = shape("err for alice@shop.example.com at /x?key=s3cr3t\n", &hide);
        assert!(!s.contains("alice") && !s.contains("s3cr3t"), "{s}");
    }

    #[test]
    fn records_give_cts_and_codes() {
        let d = std::env::temp_dir().join(format!("aib-hostseat-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("a.json"), r#"{"site":"s-abc123","ct":115}"#).unwrap();
        fs::write(d.join("b.json"), r#"{"site":"../x","ct":"116"}"#).unwrap();
        fs::write(d.join("c.txt"), r#"{"site":"s-def456","ct":117}"#).unwrap();
        let (c, k) = records(d.to_str().unwrap());
        let _ = fs::remove_dir_all(&d);
        assert_eq!(c, vec![115]);
        assert_eq!(k, vec!["s-abc123".to_owned()]);
    }
}
