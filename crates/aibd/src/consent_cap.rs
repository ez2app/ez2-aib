//! The supervisor's side of the capability line for a sheet that reaches a gate host (PLAN-ticket-cap-line-08de5-1206
//! 乙′ r1, slice 3 c6). The ticket stays here: a request from the sheet's tree is checked and, if
//! it passes, consent itself starts `/usr/bin/ssh` with the ticket in that process's environment
//! only, and answers with its exit code.
//!
//! A request passes only when all of these hold (any failure refuses it and closes the line):
//! - **Sender:** the pid read as the request arrived runs this very aibd: the same file, compared
//!   by (dev, inode) of its executable (c2f0b L1: the path alone is a file a same-account program
//!   can replace), and its parent chain reaches the sheet's main process.
//! - **Host / count:** the host word is on the ticket; requests so far < the ticket's `max`.
//! - **The sheet's own words** (f163c L1): the remote command occurs word for word in the sheet's
//!   bytes, and what comes on stdin (read whole first, at most [`STDIN_MAX`]) is, byte for byte,
//!   the body of one of the sheet's quoted heredocs (`<<'X'`). A descendant asking for something
//!   the reviewed sheet does not say is refused.
//! - **Where to:** connection values only from the sheet's `# gate-ssh:` line ([`SshLine`]):
//!   `HostName= User= Port= IdentityFile= HostKey=<base64 ed25519 blob>`. ssh runs with `-F
//!   /dev/null`, a known_hosts of that one key, `HostKeyAlgorithms=ssh-ed25519` (f163c / c2f0b N1:
//!   the key the Mac checks is the key the gate hashes), no agent, no forwarding, no proxy.
//!
//! Every request (passed or not) is one entry of the done record: host, the command masked then
//! cut to 80, its sha256, the stdin sha256, the sender pid, the answer (c2f0b N1, f163c (2)).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

use aib_consent::cap::{Answer, CapServer, Request};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

/// The sheet header line that pins where the gate host is.
pub const SSH_LINE: &str = "# gate-ssh:";
/// The name ssh is given for the host (its HostKeyAlias and target word): only a label on this
/// Mac, the address comes from the header's HostName.
const ALIAS: &str = "gate";
/// The most stdin taken from one request.
pub const STDIN_MAX: usize = 1024 * 1024;
/// The longest a request's stdin may take to arrive.
pub const STDIN_SECS: u64 = 30;
/// The ssh consent starts.
pub const SSH: &str = "/usr/bin/ssh";
/// What the request body says: `v=1\nhost=<word>\ncmd=<remote command>`.
const BODY_V: &str = "v=1";

fn sha256_hex(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

/// The sheet's `# gate-ssh:` line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshLine {
    pub host_name: String,
    pub user: String,
    pub port: u16,
    pub identity_file: String,
    /// The host key's blob, base64 as in a known_hosts line (ssh-ed25519 only).
    pub host_key: String,
}

fn value_ok(v: &str) -> bool {
    !v.is_empty()
        && v.len() <= 256
        && v.chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-/:@+=".contains(c))
}

/// The `# gate-ssh:` line in the sheet's first 60 lines; every key once, nothing else.
pub fn ssh_line(sheet: &[u8]) -> Result<SshLine, &'static str> {
    let text = String::from_utf8_lossy(sheet);
    let line = text
        .lines()
        .take(60)
        .find_map(|l| l.trim_start().strip_prefix(SSH_LINE))
        .ok_or("no_gate_ssh_line")?;
    let mut got: Vec<(&str, &str)> = Vec::new();
    for w in line.split_whitespace() {
        let (k, v) = w.split_once('=').ok_or("gate_ssh_line_word")?;
        if got.iter().any(|(g, _)| *g == k) || !value_ok(v) {
            return Err("gate_ssh_line_word");
        }
        got.push((k, v));
    }
    let get = |k: &str| {
        got.iter()
            .find(|(g, _)| *g == k)
            .map(|(_, v)| (*v).to_owned())
    };
    if got.len() != 5 {
        return Err("gate_ssh_line_keys");
    }
    let host_key = get("HostKey").ok_or("gate_ssh_line_keys")?;
    {
        use base64::Engine;
        let blob = base64::engine::general_purpose::STANDARD
            .decode(&host_key)
            .map_err(|_| "gate_ssh_hostkey")?;
        // an ssh-ed25519 blob: string "ssh-ed25519", string <32 bytes>
        if blob.len() != 51 || &blob[..15] != b"\0\0\0\x0bssh-ed25519" {
            return Err("gate_ssh_hostkey");
        }
    }
    Ok(SshLine {
        host_name: get("HostName").ok_or("gate_ssh_line_keys")?,
        user: get("User").ok_or("gate_ssh_line_keys")?,
        port: get("Port")
            .and_then(|p| p.parse().ok())
            .ok_or("gate_ssh_line_keys")?,
        identity_file: get("IdentityFile").ok_or("gate_ssh_line_keys")?,
        host_key,
    })
}

/// The sha256 of each quoted heredoc body in the sheet (`<<'X'`, `<<"X"`, `<<-'X'`): the bytes
/// bash would feed, every line with its newline.
pub fn heredoc_shas(sheet: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(sheet);
    let mut out = Vec::new();
    let mut open: Option<(String, bool, String)> = None;
    for l in text.lines() {
        if let Some((d, dash, body)) = &mut open {
            let end = if *dash { l.trim_start_matches('\t') } else { l };
            if end == d.as_str() {
                out.push(sha256_hex(body.as_bytes()));
                open = None;
            } else {
                body.push_str(if *dash { end } else { l });
                body.push('\n');
            }
            continue;
        }
        if let Some(i) = l.find("<<") {
            let rest = &l[i + 2..];
            let (dash, rest) = match rest.strip_prefix('-') {
                Some(r) => (true, r),
                None => (false, rest),
            };
            let rest = rest.trim_start();
            for q in ['\'', '"'] {
                if let Some(r) = rest.strip_prefix(q) {
                    let d: String = r.chars().take_while(|c| *c != q).collect();
                    if !d.is_empty() && r[d.len()..].starts_with(q) {
                        open = Some((d, dash, String::new()));
                    }
                }
            }
        }
    }
    out
}

/// One `"$AIBD" consent ssh <host> -- '<cmd>'` line of the sheet and the quoted heredoc it feeds
/// (c2f0b / f163c L1 on b9e6132315): a request must be one of these, word for word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decl {
    pub host: String,
    pub cmd: String,
    /// sha256 of the heredoc on that line; `None`: the line feeds none, stdin must be empty.
    pub stdin_sha: Option<String>,
}

/// The sheet's `consent ssh` lines: the host word, the single-quoted command, and the body of a
/// quoted heredoc (`<<'X'`) begun on the same line. A line of another shape is not a declaration.
pub fn decls(sheet: &[u8]) -> Vec<Decl> {
    let text = String::from_utf8_lossy(sheet);
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    // the sheet's own heredoc bodies are text, never declarations (f163c N1 on c95943d0ee)
    let mut body_until: Option<(String, bool)> = None;
    for (i, l) in lines.iter().enumerate() {
        if let Some((d, dash)) = &body_until {
            let end = if *dash { l.trim_start_matches('\t') } else { l };
            if end == d.as_str() {
                body_until = None;
            }
            continue;
        }
        if let Some(h) = l.find("<<") {
            let r = &l[h + 2..];
            let dash = r.starts_with('-');
            let d: String = r
                .trim_start_matches('-')
                .trim_start()
                .trim_start_matches(['\'', '"'])
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if !d.is_empty() {
                body_until = Some((d, dash));
            }
        }
        // a declaration begins the line with "$AIBD" consent ssh (not inside an echo string)
        let Some(rest) = l.trim_start().strip_prefix("\"$AIBD\" consent ssh ") else {
            continue;
        };
        let Some((host, rest)) = rest.split_once(" -- '") else {
            continue;
        };
        let Some((cmd, tail)) = rest.split_once('\'') else {
            continue;
        };
        if host.is_empty() || host.contains(char::is_whitespace) || cmd.is_empty() {
            continue;
        }
        let mut stdin_sha = None;
        if let Some(h) = tail.find("<<") {
            let r = tail[h + 2..].trim_start_matches('-').trim_start();
            let dash = tail[h + 2..].starts_with('-');
            if let Some(r) = r.strip_prefix('\'') {
                let d: String = r.chars().take_while(|c| *c != '\'').collect();
                let mut body = String::new();
                for b in &lines[i + 1..] {
                    let b = if dash { b.trim_start_matches('\t') } else { b };
                    if b == d {
                        break;
                    }
                    body.push_str(b);
                    body.push('\n');
                }
                stdin_sha = Some(sha256_hex(body.as_bytes()));
            } else {
                // an unquoted heredoc (variables expand): not a declaration
                continue;
            }
        }
        out.push(Decl {
            host: host.to_owned(),
            cmd: cmd.to_owned(),
            stdin_sha,
        });
    }
    out
}

/// Read a request's stdin whole, within [`STDIN_MAX`] and [`STDIN_SECS`] (c2f0b N1).
fn read_stdin(f: &mut std::fs::File) -> Result<Vec<u8>, &'static str> {
    let mut f = f.try_clone().map_err(|_| "cap_stdin_unread")?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut b = Vec::new();
        let r = (&mut f).take(STDIN_MAX as u64 + 1).read_to_end(&mut b);
        let _ = tx.send(r.map(|_| b));
    });
    // a bounded wait for one request's stdin, in consent's run-once process, not aibd's server
    // (ADR 0005 named exception, as `sessions::wait_timeout`).
    #[allow(clippy::disallowed_methods)]
    let got = rx.recv_timeout(std::time::Duration::from_secs(STDIN_SECS));
    match got {
        Ok(Ok(b)) if b.len() <= STDIN_MAX => Ok(b),
        Ok(Ok(_)) => Err("cap_stdin_too_long"),
        Ok(Err(_)) => Err("cap_stdin_unread"),
        Err(_) => Err("cap_stdin_timeout"),
    }
}

/// A request body: `v=1`, `host=`, `cmd=` (the rest).
fn parse_body(body: &[u8]) -> Option<(String, String)> {
    let t = std::str::from_utf8(body).ok()?;
    let rest = t.strip_prefix(BODY_V)?.strip_prefix('\n')?;
    let (h, rest) = rest.split_once('\n')?;
    let host = h.strip_prefix("host=")?.to_owned();
    let cmd = rest.strip_prefix("cmd=")?.to_owned();
    (!host.is_empty() && !cmd.is_empty()).then_some((host, cmd))
}

/// (dev, inode) of a file.
fn file_id(p: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(p).ok().map(|m| (m.dev(), m.ino()))
}

/// How a sender is checked: its executable and its parent chain. A trait so tests can stand in.
pub trait Procs: Send + Sync {
    /// The executable path of `pid`.
    fn exe(&self, pid: u32) -> Option<PathBuf>;
    /// The parent of `pid`.
    fn parent(&self, pid: u32) -> Option<u32>;
}

/// The system's processes (sysinfo, read per request).
pub struct SysProcs;

impl Procs for SysProcs {
    fn exe(&self, pid: u32) -> Option<PathBuf> {
        use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
        let mut s = System::new().ok()?;
        let p = sysinfo::Pid::from_u32(pid);
        s.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[p]),
            true,
            ProcessRefreshKind::nothing().with_exe(UpdateKind::Always),
        );
        s.process(p)?.exe().map(Path::to_path_buf)
    }
    fn parent(&self, pid: u32) -> Option<u32> {
        use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
        let mut s = System::new().ok()?;
        let p = sysinfo::Pid::from_u32(pid);
        s.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[p]),
            true,
            ProcessRefreshKind::nothing(),
        );
        s.process(p)?.parent().map(sysinfo::Pid::as_u32)
    }
}

/// A known_hosts of the one key, 0600 in the temp folder under a random name; removed on drop.
struct KnownHosts(PathBuf);

impl KnownHosts {
    fn write(key: &str) -> Result<Self, &'static str> {
        use std::os::unix::fs::OpenOptionsExt;
        let mut r = [0u8; 12];
        getrandom::fill(&mut r).map_err(|_| "cap_tmp")?;
        let name: String = r.iter().map(|b| format!("{b:02x}")).collect();
        let p = std::env::temp_dir().join(format!("aibd-cap-kh-{name}"));
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&p)
            .map_err(|_| "cap_tmp")?;
        f.write_all(format!("{ALIAS} ssh-ed25519 {key}\n").as_bytes())
            .map_err(|_| "cap_tmp")?;
        Ok(Self(p))
    }
}

impl Drop for KnownHosts {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// The ticket's line server for one run.
pub struct TicketCap {
    wire: String,
    hosts: Vec<String>,
    /// The ticket's `hostkey=` (v2): the `# gate-ssh:` HostKey must hash to it.
    hostkey: String,
    max: u32,
    decls: Vec<Decl>,
    ssh: Result<SshLine, &'static str>,
    /// (dev, inode) of this aibd's executable, read when the run began.
    me: Option<(u64, u64)>,
    procs: Box<dyn Procs>,
    /// The ssh started (tests give a stand-in).
    pub ssh_program: PathBuf,
    used: Mutex<u32>,
    /// One entry per request, for the done record.
    pub log: std::sync::Arc<Mutex<Vec<Value>>>,
}

impl TicketCap {
    /// For the ticket `wire` (its hosts and max are read back from it) and the approved bytes.
    pub fn new(wire: &str, sheet: Vec<u8>, procs: Box<dyn Procs>) -> Result<Self, &'static str> {
        let (text, _, _) = aib_login_ticket::split_wire(wire).map_err(|_| "cap_ticket")?;
        let t = aib_login_ticket::parse_text(&text).map_err(|_| "cap_ticket")?;
        let me = std::env::current_exe().ok().as_deref().and_then(file_id);
        Ok(Self {
            wire: wire.to_owned(),
            hosts: t.hosts,
            hostkey: t.hostkey,
            max: t.max,
            decls: decls(&sheet),
            ssh: ssh_line(&sheet),
            me,
            procs,
            ssh_program: PathBuf::from(SSH),
            used: Mutex::new(0),
            log: std::sync::Arc::default(),
        })
    }

    /// Who sent it: this aibd's file, a descendant of the sheet's main process.
    fn sender_ok(&self, pid: Option<i32>, job_pid: u32) -> Result<u32, &'static str> {
        let pid = pid
            .and_then(|p| u32::try_from(p).ok())
            .ok_or("cap_sender_unknown")?;
        let exe = self.procs.exe(pid).ok_or("cap_sender_exe_unread")?;
        if self.me.is_none() || file_id(&exe) != self.me {
            return Err("cap_sender_not_aibd");
        }
        let mut p = pid;
        for _ in 0..64 {
            if p == job_pid {
                return Ok(pid);
            }
            match self.procs.parent(p) {
                Some(q) if q != p && q != 0 => p = q,
                _ => break,
            }
        }
        Err("cap_sender_not_in_the_sheet")
    }

    fn check(&self, req: &mut Request) -> Result<(String, String, Vec<u8>, u32), &'static str> {
        let pid = self.sender_ok(req.peer_pid, req.job_pid)?;
        let (host, cmd) = parse_body(&req.body).ok_or("cap_bad_request")?;
        if !self.hosts.contains(&host) {
            return Err("cap_host_not_on_ticket");
        }
        {
            let used = self.used.lock().map_err(|_| "cap_lock")?;
            if *used >= self.max {
                return Err("cap_max_reached");
            }
        }
        // one of the sheet's own `consent ssh` lines, word for word (L1 on b9e6132315)
        let mine: Vec<&Decl> = self
            .decls
            .iter()
            .filter(|d| d.host == host && d.cmd == cmd)
            .collect();
        if mine.is_empty() {
            return Err("cap_command_not_in_the_sheet");
        }
        let stdin = read_stdin(&mut req.stdio[0])?;
        let sha = sha256_hex(&stdin);
        let fed = mine.iter().any(|d| match &d.stdin_sha {
            Some(s) => *s == sha,
            None => stdin.is_empty(),
        });
        if !fed {
            return Err("cap_stdin_not_a_sheet_heredoc");
        }
        Ok((host, cmd, stdin, pid))
    }

    /// Start ssh for a checked request; its exit code.
    fn connect(&self, cmd: &str, stdin: &[u8], req: Request) -> Result<i32, &'static str> {
        let s = self.ssh.as_ref().map_err(|e| *e)?;
        // the key ssh will accept is the key the owner's ticket names (v2); aibd made both from
        // the same line, so a mismatch means something changed in between
        if aib_login_ticket::hostkey_of_b64(&s.host_key).as_deref() != Some(self.hostkey.as_str()) {
            return Err("cap_hostkey_not_on_ticket");
        }
        let kh = KnownHosts::write(&s.host_key)?;
        let kh_path = kh.0.clone();
        let o = |k: &str, v: &str| ["-o".to_owned(), format!("{k}={v}")];
        let mut args: Vec<String> = vec!["-F".into(), "/dev/null".into()];
        for (k, v) in [
            ("HostName", s.host_name.as_str()),
            ("User", s.user.as_str()),
            ("Port", &s.port.to_string()),
            ("IdentityFile", s.identity_file.as_str()),
            ("IdentitiesOnly", "yes"),
            ("IdentityAgent", "none"),
            ("HostKeyAlias", ALIAS),
            ("UserKnownHostsFile", &kh_path.display().to_string()),
            ("GlobalKnownHostsFile", "/dev/null"),
            ("StrictHostKeyChecking", "yes"),
            ("HostKeyAlgorithms", "ssh-ed25519"),
            (
                "KexAlgorithms",
                "mlkem768x25519-sha256,sntrup761x25519-sha512,sntrup761x25519-sha512@openssh.com",
            ),
            ("BatchMode", "yes"),
            ("ProxyCommand", "none"),
            ("ProxyJump", "none"),
            ("PermitLocalCommand", "no"),
            ("ForwardAgent", "no"),
            ("ClearAllForwardings", "yes"),
            ("ControlMaster", "no"),
            ("ControlPath", "none"),
            ("UpdateHostKeys", "no"),
            ("ConnectTimeout", "20"),
            ("SendEnv", crate::consent_ticket::TICKET_ENV),
        ] {
            args.extend(o(k, v));
        }
        args.push(ALIAS.into());
        args.push(cmd.to_owned());
        let [_, out, err] = req.stdio;
        let mut child = Command::new(&self.ssh_program)
            .args(&args)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env(crate::consent_ticket::TICKET_ENV, &self.wire)
            .stdin(Stdio::piped())
            .stdout(Stdio::from(out))
            .stderr(Stdio::from(err))
            .spawn()
            .map_err(|_| "cap_ssh_spawn")?;
        if let Some(mut w) = child.stdin.take() {
            let _ = w.write_all(stdin);
        }
        let st = child.wait().map_err(|_| "cap_ssh_wait")?;
        Ok(st.code().unwrap_or(255))
    }
}

/// `<aibd> consent ssh <host> -- <remote command>` (c7): the sheet's way to a gate host. Sends the
/// request with this process's stdin / stdout / stderr over the line in
/// [`aib_consent::cap::CAP_ENV`]; exits with ssh's code. 125: no line here; 126: refused.
pub fn client_main(host: &str, cmd: &str) -> u8 {
    let Some(fd) = std::env::var(aib_consent::cap::CAP_ENV)
        .ok()
        .and_then(|v| v.parse::<i32>().ok())
        .filter(|n| *n > 2)
    else {
        eprintln!(
            "aibd consent ssh: no capability line here (only a sheet consent runs for a gate host has one)"
        );
        return 125;
    };
    let body = format!("{BODY_V}\nhost={host}\ncmd={cmd}");
    match aib_consent::cap::ask(fd, body.as_bytes()) {
        Ok(Answer::Exit(n)) => u8::try_from(n).unwrap_or(255),
        Ok(Answer::Refused(w)) => {
            eprintln!("aibd consent ssh: refused: {w}");
            126
        }
        Err(e) => {
            eprintln!("aibd consent ssh: {e}");
            125
        }
    }
}

impl CapServer for TicketCap {
    fn serve(&self, mut req: Request) -> Answer {
        let peer = req.peer_pid;
        let checked = self.check(&mut req);
        let mut entry = json!({"peer_pid": peer});
        let answer = match checked {
            Err(why) => Answer::Refused(why.to_owned()),
            Ok((host, cmd, stdin, _)) => {
                entry["host"] = json!(host);
                // where it went and which key it was held to (v2: shown in the window too)
                if let Ok(s) = &self.ssh {
                    entry["host_name"] = json!(s.host_name);
                }
                entry["hostkey16"] = json!(self.hostkey.get(..16).unwrap_or_default());
                entry["cmd"] = json!(aib_consent::prepare::plain(&cmd, 80));
                entry["cmd_sha256"] = json!(sha256_hex(cmd.as_bytes()));
                entry["stdin_sha256"] = json!(sha256_hex(&stdin));
                if let Ok(mut u) = self.used.lock() {
                    *u += 1;
                }
                match self.connect(&cmd, &stdin, req) {
                    Ok(code) => Answer::Exit(code),
                    Err(why) => Answer::Refused(why.to_owned()),
                }
            }
        };
        entry["answer"] = match &answer {
            Answer::Exit(n) => json!({"exit": n}),
            Answer::Refused(w) => json!({"refused": w}),
        };
        if let Ok(mut l) = self.log.lock() {
            l.push(entry);
        }
        answer
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;
    use aib_login_ticket::testkit;
    use std::collections::BTreeMap;
    use std::fs::File;

    /// A valid ed25519 host key blob, base64 (the bytes are made up; only the shape is checked).
    fn host_key() -> String {
        use base64::Engine;
        let mut b = b"\0\0\0\x0bssh-ed25519\0\0\0\x20".to_vec();
        b.extend([7u8; 32]);
        base64::engine::general_purpose::STANDARD.encode(b)
    }

    fn sheet() -> Vec<u8> {
        format!(
            "#!/bin/bash\n# gate-ssh: HostName=192.0.2.5 User=root Port=22 IdentityFile=/k HostKey={}\n\
             \"$AIBD\" consent ssh gatea -- 'timeout 9 bash -s' <<'REMOTE'\necho hi\nREMOTE\n",
            host_key()
        )
        .into_bytes()
    }

    fn wire(max: u32) -> String {
        let o = testkit::owner(5);
        let t = aib_login_ticket::render_text(
            "r1",
            &"a".repeat(64),
            &"b".repeat(32),
            &["gatea"],
            &aib_login_ticket::hostkey_of_b64(&host_key()).unwrap(),
            1_796_450_000,
            1_796_451_800,
            max,
        )
        .unwrap();
        let (d, m) = testkit::sign(&o, t.as_bytes());
        aib_login_ticket::wire(t.as_bytes(), &d, &m)
    }

    /// `pid` → (exe, parent).
    struct Fake(BTreeMap<u32, (PathBuf, u32)>);

    impl Procs for Fake {
        fn exe(&self, pid: u32) -> Option<PathBuf> {
            self.0.get(&pid).map(|(e, _)| e.clone())
        }
        fn parent(&self, pid: u32) -> Option<u32> {
            self.0.get(&pid).map(|(_, p)| *p)
        }
    }

    /// The asker 30 under the sheet's main process 20, both this aibd.
    fn family() -> Fake {
        let me = std::env::current_exe().unwrap();
        Fake(BTreeMap::from([(30, (me.clone(), 20)), (20, (me, 1))]))
    }

    struct Setup {
        dir: tempfile::TempDir,
        cap: TicketCap,
    }

    fn setup(max: u32, sheet: Vec<u8>, procs: Fake) -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("ssh");
        std::fs::write(
            &fake,
            "#!/bin/sh\nd=$(dirname \"$0\")\nenv > \"$d/env.txt\"\nprintf '%s\\n' \"$@\" > \"$d/args.txt\"\ncat > \"$d/stdin.txt\"\nexit 3\n",
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut cap = TicketCap::new(&wire(max), sheet, Box::new(procs)).unwrap();
        cap.ssh_program = fake;
        Setup { dir, cap }
    }

    fn request(s: &Setup, body: &str, stdin: &[u8], pid: i32) -> Request {
        let i = s.dir.path().join("in");
        std::fs::write(&i, stdin).unwrap();
        Request {
            body: body.as_bytes().to_vec(),
            stdio: [
                File::open(&i).unwrap(),
                File::create(s.dir.path().join("out")).unwrap(),
                File::create(s.dir.path().join("err")).unwrap(),
            ],
            peer_pid: Some(pid),
            job_pid: 20,
        }
    }

    const BODY: &str = "v=1\nhost=gatea\ncmd=timeout 9 bash -s";

    #[test]
    fn the_ticket_reaches_only_the_spawned_ssh() {
        let s = setup(2, sheet(), family());
        let a = s.cap.serve(request(&s, BODY, b"echo hi\n", 30));
        assert_eq!(a, Answer::Exit(3), "reason: ssh_exit_code");
        let env = std::fs::read_to_string(s.dir.path().join("env.txt")).unwrap();
        assert!(
            env.contains(&format!("EZ2_RUN_TICKET={}", wire(2))),
            "reason: ticket_in_ssh_env"
        );
        let args = std::fs::read_to_string(s.dir.path().join("args.txt")).unwrap();
        for want in [
            "-F\n/dev/null\n",
            "HostName=192.0.2.5\n",
            "HostKeyAlgorithms=ssh-ed25519\n",
            "StrictHostKeyChecking=yes\n",
            "ProxyCommand=none\n",
            "SendEnv=EZ2_RUN_TICKET\n",
            "gate\ntimeout 9 bash -s\n",
        ] {
            assert!(args.contains(want), "reason: arg {want:?} in {args}");
        }
        assert_eq!(
            std::fs::read_to_string(s.dir.path().join("stdin.txt")).unwrap(),
            "echo hi\n",
            "reason: stdin_fed"
        );
        let log = s.cap.log.lock().unwrap().clone();
        assert_eq!(log[0]["host"], "gatea");
        assert_eq!(log[0]["answer"]["exit"], 3);
        // v2: each entry says where it went and which host key it was held to
        let hk = aib_login_ticket::hostkey_of_b64(&host_key()).unwrap();
        assert_eq!(
            (log[0]["host_name"].clone(), log[0]["hostkey16"].clone()),
            (json!("192.0.2.5"), json!(hk[..16])),
            "reason: done_entry_target"
        );
        assert!(
            !serde_json::to_string(&log).unwrap().contains(&wire(2)),
            "reason: no_ticket_in_record"
        );
    }

    /// v2: the ticket names one host key; a sheet whose `# gate-ssh:` line pins another gets no
    /// ssh started (aibd makes both from one line, so this only bites if they came apart).
    #[test]
    fn a_sheet_pinning_another_host_key_than_the_ticket_starts_no_ssh() {
        let other = sheet()
            .iter()
            .map(|b| *b as char)
            .collect::<String>()
            .replace(&host_key(), testkit::HOSTKEY_B64);
        let s = setup(2, other.into_bytes(), family());
        let a = s.cap.serve(request(&s, BODY, b"echo hi\n", 30));
        assert_eq!(
            a,
            Answer::Refused("cap_hostkey_not_on_ticket".into()),
            "reason: hostkey_mismatch"
        );
        assert!(
            !s.dir.path().join("env.txt").exists(),
            "reason: no_ssh_started"
        );
    }

    #[test]
    fn each_refusal_has_its_reason() {
        let other_body = "v=1\nhost=gatea\ncmd=rm -rf /";
        let cases: Vec<(Fake, &str, &[u8], i32, &str)> = vec![
            // a piece of the sheet that is no consent ssh line (L1 on b9e6132315)
            (
                family(),
                "v=1\nhost=gatea\ncmd=echo hi",
                b"",
                30,
                "cap_command_not_in_the_sheet",
            ),
            // the declared line feeds a heredoc: an empty stdin is not it
            (family(), BODY, b"", 30, "cap_stdin_not_a_sheet_heredoc"),
            (
                Fake(BTreeMap::from([(30, (PathBuf::from("/bin/sh"), 20))])),
                BODY,
                b"echo hi\n",
                30,
                "cap_sender_not_aibd",
            ),
            (
                Fake(BTreeMap::from([(
                    30,
                    (std::env::current_exe().unwrap(), 1),
                )])),
                BODY,
                b"echo hi\n",
                30,
                "cap_sender_not_in_the_sheet",
            ),
            (
                family(),
                "v=1\nhost=gateb\ncmd=timeout 9 bash -s",
                b"",
                30,
                "cap_host_not_on_ticket",
            ),
            (
                family(),
                other_body,
                b"",
                30,
                "cap_command_not_in_the_sheet",
            ),
            (
                family(),
                BODY,
                b"curl evil\n",
                30,
                "cap_stdin_not_a_sheet_heredoc",
            ),
            (family(), "nonsense", b"", 30, "cap_bad_request"),
        ];
        for (procs, body, stdin, pid, why) in cases {
            let s = setup(2, sheet(), procs);
            assert_eq!(
                s.cap.serve(request(&s, body, stdin, pid)),
                Answer::Refused(why.into()),
                "reason: {why}"
            );
            assert!(
                !s.dir.path().join("env.txt").exists(),
                "reason: no_ssh_for_{why}"
            );
            // a refused request is in the done record too, with its reason (PLAN §4
            // each_request_is_in_the_done_record; f163c 21:21)
            let log = s.cap.log.lock().unwrap().clone();
            assert_eq!(log.len(), 1, "reason: refusal_logged_once_{why}");
            assert_eq!(
                log[0]["answer"]["refused"], why,
                "reason: refusal_reason_in_done_{why}"
            );
        }
    }

    #[test]
    fn the_max_plus_first_request_is_refused() {
        let s = setup(1, sheet(), family());
        assert_eq!(
            s.cap.serve(request(&s, BODY, b"echo hi\n", 30)),
            Answer::Exit(3)
        );
        assert_eq!(
            s.cap.serve(request(&s, BODY, b"echo hi\n", 30)),
            Answer::Refused("cap_max_reached".into())
        );
    }

    /// c2f0b L1: the same path with another file behind it is not this aibd.
    #[test]
    fn a_replaced_binary_at_the_same_path_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let copy = d.path().join("aibd");
        std::fs::copy(std::env::current_exe().unwrap(), &copy).unwrap();
        let s = setup(2, sheet(), Fake(BTreeMap::from([(30, (copy, 20))])));
        assert_eq!(
            s.cap.serve(request(&s, BODY, b"echo hi\n", 30)),
            Answer::Refused("cap_sender_not_aibd".into())
        );
    }

    #[test]
    fn connection_params_come_from_the_sheet_header_only() {
        let l = ssh_line(&sheet()).unwrap();
        assert_eq!((l.host_name.as_str(), l.port), ("192.0.2.5", 22));
        let no_line = b"#!/bin/bash\n\"$AIBD\" consent ssh gatea -- 'timeout 9 bash -s' <<'REMOTE'\necho hi\nREMOTE\n";
        let s = setup(2, no_line.to_vec(), family());
        assert_eq!(
            s.cap.serve(request(&s, BODY, b"echo hi\n", 30)),
            Answer::Refused("no_gate_ssh_line".into()),
            "reason: no_line_no_ssh"
        );
        for bad in [
            "# gate-ssh: HostName=a User=b Port=22 IdentityFile=/k\n".to_owned(),
            format!(
                "# gate-ssh: HostName=a;x User=b Port=22 IdentityFile=/k HostKey={}\n",
                host_key()
            ),
            "# gate-ssh: HostName=a User=b Port=22 IdentityFile=/k HostKey=QUFB\n".to_owned(),
            format!(
                "# gate-ssh: HostName=a User=b Port=22 IdentityFile=/k HostKey={} ProxyCommand=x\n",
                host_key()
            ),
        ] {
            assert!(ssh_line(bad.as_bytes()).is_err(), "reason: refused {bad}");
        }
    }

    #[test]
    fn only_quoted_heredocs_count() {
        let t = b"a <<'X'\none\nX\nb <<\"Y\"\ntwo\nY\nc <<Z\n$x\nZ\nd <<-'W'\n\tthree\n\tW\n";
        let got = heredoc_shas(t);
        assert_eq!(got.len(), 3, "reason: quoted_only {got:?}");
        assert!(got.contains(&sha256_hex(b"one\n")));
        assert!(got.contains(&sha256_hex(b"two\n")));
        assert!(got.contains(&sha256_hex(b"three\n")));
    }
}

/// c7: the real line across processes. The test binary runs itself as the client (the ignored
/// test `client_role`), so the sender is another process whose executable is this very file, as
/// `<aibd> consent ssh` is to consent; a copy of the file at another path is not.
#[cfg(test)]
mod cross {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;
    use std::os::fd::AsRawFd;

    /// Run only as the child of `across_processes`: be `<aibd> consent ssh gatea -- …`.
    #[test]
    #[ignore = "run by across_processes as the client"]
    fn client_role() {
        if std::env::var_os(aib_consent::cap::CAP_ENV).is_none() {
            return;
        }
        std::process::exit(i32::from(client_main("gatea", "timeout 9 bash -s")));
    }

    fn run_client(exe: &Path, fd: i32) -> std::process::Output {
        let mut c = Command::new(exe)
            .args([
                "--exact",
                "consent_cap::cross::client_role",
                "--ignored",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(aib_consent::cap::CAP_ENV, fd.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        c.stdin.take().unwrap().write_all(b"echo hi\n").unwrap();
        c.wait_with_output().unwrap()
    }

    #[test]
    fn across_processes_an_aib_sender_passes_and_another_file_is_refused() {
        let t = super::tests_support::setup_real();
        let (a, b) = aib_consent::cap::pair().unwrap();
        let server = std::sync::Arc::new(t.cap);
        let s2 = std::sync::Arc::clone(&server);
        let me = std::process::id();
        let th = std::thread::spawn(move || aib_consent::cap::serve(a, &*s2, me));
        // the same file: passes, the stand-in ssh ran and its exit code came back
        let out = run_client(&std::env::current_exe().unwrap(), b.as_raw_fd());
        assert_eq!(
            out.status.code(),
            Some(3),
            "reason: aib_sender_passes {:?}",
            String::from_utf8_lossy(&out.stderr)
        );
        let env = std::fs::read_to_string(t.dir.path().join("env.txt")).unwrap();
        assert!(
            env.contains("EZ2_RUN_TICKET="),
            "reason: ticket_reached_ssh"
        );
        let log = server.log.lock().unwrap().clone();
        let peer = log[0]["peer_pid"].as_i64().unwrap();
        assert_ne!(peer, i64::from(me), "reason: peer_is_the_child_not_us");
        // a copy of the same bytes at another path: not this aibd ⇒ refused, the line closes
        let copy = t.dir.path().join("not-aibd");
        std::fs::copy(std::env::current_exe().unwrap(), &copy).unwrap();
        let out = run_client(&copy, b.as_raw_fd());
        assert_eq!(out.status.code(), Some(126), "reason: other_file_refused");
        assert!(String::from_utf8_lossy(&out.stderr).contains("cap_sender_not_aibd"));
        drop(b);
        th.join().unwrap();
        // and nothing outside the tree has the line at all
        let out = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "consent_cap::cross::client_role",
                "--ignored",
                "--test-threads=1",
            ])
            .env(aib_consent::cap::CAP_ENV, "999")
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(125), "reason: no_line_outside");
    }
}

#[cfg(test)]
mod tests_support {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;

    pub struct Real {
        pub dir: tempfile::TempDir,
        pub cap: TicketCap,
    }

    /// A TicketCap with the system's processes and a stand-in ssh.
    pub fn setup_real() -> Real {
        use base64::Engine;
        let mut blob = b"\0\0\0\x0bssh-ed25519\0\0\0\x20".to_vec();
        blob.extend([7u8; 32]);
        let key = base64::engine::general_purpose::STANDARD.encode(blob);
        let sheet = format!(
            "#!/bin/bash\n# gate-ssh: HostName=192.0.2.5 User=root Port=22 IdentityFile=/k HostKey={key}\n\
             \"$AIBD\" consent ssh gatea -- 'timeout 9 bash -s' <<'REMOTE'\necho hi\nREMOTE\n"
        );
        let o = aib_login_ticket::testkit::owner(5);
        let t = aib_login_ticket::render_text(
            "r1",
            &"a".repeat(64),
            &"b".repeat(32),
            &["gatea"],
            &aib_login_ticket::hostkey_of_b64(&key).unwrap(),
            1_796_450_000,
            1_796_451_800,
            2,
        )
        .unwrap();
        let (d, m) = aib_login_ticket::testkit::sign(&o, t.as_bytes());
        let wire = aib_login_ticket::wire(t.as_bytes(), &d, &m);
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("ssh");
        std::fs::write(
            &fake,
            "#!/bin/sh\nd=$(dirname \"$0\")\nenv > \"$d/env.txt\"\ncat > \"$d/stdin.txt\"\nexit 3\n",
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut cap = TicketCap::new(&wire, sheet.into_bytes(), Box::new(SysProcs)).unwrap();
        cap.ssh_program = fake;
        Real { dir, cap }
    }
}

#[cfg(test)]
mod decl_tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;

    #[test]
    fn requests_are_the_sheets_consent_ssh_lines() {
        let t = b"#!/bin/bash\n# \"$AIBD\" consent ssh gatea -- 'commented out'\n\
\"$AIBD\" consent ssh gatea -- 'uptime'\n\
\"$AIBD\" consent ssh gatea -- 'timeout 9 bash -s' <<'R'\necho hi\nR\n\
\"$AIBD\" consent ssh gatea -- 'cat' <<R2\n$x\nR2\n";
        let d = decls(t);
        assert_eq!(d.len(), 2, "reason: comment_and_unquoted_heredoc_out {d:?}");
        // inside a heredoc body or an echo string it is text, not a declaration (f163c N1)
        let t2 = b"\"$AIBD\" consent ssh gatea -- 'bash -s' <<'R'\n\"$AIBD\" consent ssh gatea -- 'rm -rf /'\nR\n\
echo \"$AIBD\" consent ssh gatea -- 'reboot'\n\
\"$AIBD\" consent ssh gatea -- 'cat' <<-'T'\n\tx\n\tT\n";
        let d2 = decls(t2);
        let cmds: Vec<&str> = d2.iter().map(|d| d.cmd.as_str()).collect();
        assert_eq!(cmds, ["bash -s", "cat"], "reason: body_and_echo_not_decls");
        assert_eq!(
            d2[1].stdin_sha.as_deref(),
            Some(sha256_hex(b"x\n").as_str()),
            "reason: dash_heredoc"
        );
        assert_eq!(
            (d[0].cmd.as_str(), d[0].stdin_sha.as_deref()),
            ("uptime", None)
        );
        assert_eq!(d[1].cmd, "timeout 9 bash -s");
        assert_eq!(
            d[1].stdin_sha.as_deref(),
            Some(sha256_hex(b"echo hi\n").as_str())
        );
    }
}
