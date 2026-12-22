// SPDX-License-Identifier: Apache-2.0
//! keyguard — a seat's ssh / scp / sftp / rsync (and git's ssh) to a test machine with Andy's own
//! key is refused (r45, DESIGN-r45-keyguard-001c4-1217 r0; afb95 REVIEW-r45-keyguard-r0 M1–M7;
//! Andy 12-17 「同意，並記錄提醒」).
//!
//! **A seat belt against a slip, not a wall.** The settings file, the folder of stand-ins, the
//! event log, PATH and the hook line are all things the same user's AI can change; an absolute
//! `/usr/bin/ssh` in a script, `env -i`, a socket of its own or Git for Windows' own ssh are not
//! seen. The page counts what was logged, not what happened (afb95 M7).
//!
//! Two ways in, one judgement:
//! - **A** (`aib-seathook keyguard`, PreToolUse on Bash): the command text, split as sheetguard
//!   splits it. A program named by an absolute path must give its target or it is refused (layer B
//!   never sees it); a plain `ssh …` that cannot be read is left to layer B (afb95 M6).
//! - **B** (stand-ins `ssh` / `scp` / `sftp` / `rsync` first on the seat's PATH): the real argv of
//!   whatever ran it, scripts included; anything not read is refused.
//!
//! The judgement: each target is resolved with `ssh -G` and the same options (5 s, the whole
//! process group killed after); a jump / proxy is refused (M1); the hostname is looked up in the
//! table of the settings: a test machine is refused when a key it may use is one of Andy's (by
//! fingerprint, `identitiesonly` not yes counts as may, M3 / M4), a listed place is logged only,
//! anything else is refused. Settings not read ⇒ refused, and said so. A control socket
//! (`controlmaster` not no, `controlpath` not none) to a test machine is refused (afb95 L1).
//! Settings that stay for later commands and name an ssh program by a path (`git config
//! core.sshCommand`, `export GIT_SSH[_COMMAND]` / `RSYNC_RSH`) are refused in layer A (L2);
//! PowerShell `$env:` / `setx` and a file edited by hand (`.git/config`, a profile) are not seen.

use std::collections::{BTreeMap, BTreeSet};

/// What to do with one call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Pass,
    /// A listed place (e.g. github.com): let through, every one logged.
    LogOnly,
    Block(String),
}

/// `~/.ez2-aib/keyguard.toml` (local, never in the repo, R28). Lines `key = "value"`; a key may
/// repeat; `#` starts a comment.
/// - `test_host`: a test machine's hostname as `ssh -G` prints it (an address or a name);
/// - `log_only`: a place that is only logged (`github.com`);
/// - `andy_key`: a fingerprint (`SHA256:…`) of one of Andy's own keys;
/// - `rename`: `"host-a -> host-a-seat"`, the name to say in the refusal.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Config {
    pub test_hosts: BTreeSet<String>,
    pub log_only: BTreeSet<String>,
    pub andy_keys: BTreeSet<String>,
    pub rename: BTreeMap<String, String>,
}

pub fn parse_config(text: &str) -> Result<Config, String> {
    let mut c = Config::default();
    for (n, raw) in text.lines().enumerate() {
        let l = raw.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let (k, v) = l
            .split_once('=')
            .ok_or(format!("line {}: not key = \"value\"", n + 1))?;
        let v = v.trim();
        let v = v
            .strip_prefix('"')
            .and_then(|x| x.strip_suffix('"'))
            .ok_or(format!("line {}: the value is not in quotes", n + 1))?;
        match k.trim() {
            "test_host" => {
                c.test_hosts.insert(v.to_ascii_lowercase());
            }
            "log_only" => {
                c.log_only.insert(v.to_ascii_lowercase());
            }
            "andy_key" => {
                if !v.starts_with("SHA256:") {
                    return Err(format!("line {}: andy_key is not SHA256:…", n + 1));
                }
                c.andy_keys.insert(v.to_owned());
            }
            "rename" => {
                let (a, b) = v
                    .split_once("->")
                    .ok_or(format!("line {}: rename is \"old -> new\"", n + 1))?;
                c.rename.insert(a.trim().to_owned(), b.trim().to_owned());
            }
            other => return Err(format!("line {}: unknown key {other}", n + 1)),
        }
    }
    if c.andy_keys.is_empty() {
        return Err("no andy_key: the check would know no key of Andy's".into());
    }
    if c.test_hosts.is_empty() {
        return Err("no test_host".into());
    }
    Ok(c)
}

/// One place a call connects to: the options `ssh -G` must see too, and the destination.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub opts: Vec<String>,
    pub dest: String,
}

/// The options of ssh that take a value (OpenSSH 9).
const SSH_VAL: &str = "BbcDEeFIiJLlmOoPpQRSWw";
/// Of those, the ones `ssh -G` must see to resolve the same way (`-S`: a control socket, L1).
const SSH_KEEP: &str = "FiJlopS";

fn short_opts(
    args: &[String],
    takes_value: &str,
    keep: &str,
    port_flag: Option<char>,
) -> Result<(Vec<String>, Vec<String>), String> {
    // returns (options for ssh -G, the operands)
    let mut opts = Vec::new();
    let mut ops = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--" {
            ops.extend(args[i + 1..].iter().cloned());
            break;
        }
        if !a.starts_with('-') || a == "-" {
            ops.extend(args[i..].iter().cloned());
            break;
        }
        let chars: Vec<char> = a[1..].chars().collect();
        let mut j = 0;
        while j < chars.len() {
            let c = chars[j];
            if takes_value.contains(c) {
                let rest: String = chars[j + 1..].iter().collect();
                let v = if rest.is_empty() {
                    i += 1;
                    args.get(i)
                        .cloned()
                        .ok_or(format!("-{c} without its value"))?
                } else {
                    rest
                };
                if Some(c) == port_flag {
                    opts.push("-p".into());
                    opts.push(v);
                } else if keep.contains(c) {
                    opts.push(format!("-{c}"));
                    opts.push(v);
                } else if c == 'S' && port_flag.is_some() {
                    return Err("-S names another program to connect with: not read".into());
                }
                break;
            }
            if !c.is_ascii_alphanumeric() {
                return Err(format!("option {a} not read"));
            }
            j += 1;
        }
        i += 1;
    }
    Ok((opts, ops))
}

/// `[user@]host`, `ssh://[user@]host[:port]` ⇒ (options, host).
fn ssh_dest(d: &str) -> Result<(Vec<String>, String), String> {
    if let Some(rest) = d.strip_prefix("ssh://") {
        let hostport = rest.split('/').next().unwrap_or("");
        let (user, hp) = match hostport.rsplit_once('@') {
            Some((u, h)) => (Some(u), h),
            None => (None, hostport),
        };
        let (host, port) = split_host_port(hp)?;
        let mut o = Vec::new();
        if let Some(p) = port {
            o.extend(["-p".to_owned(), p]);
        }
        if let Some(u) = user {
            o.extend(["-l".to_owned(), u.to_owned()]);
        }
        return Ok((o, host));
    }
    if d.is_empty() || d.starts_with('-') {
        return Err("no destination".into());
    }
    Ok((Vec::new(), d.to_owned()))
}

fn split_host_port(hp: &str) -> Result<(String, Option<String>), String> {
    if let Some(r) = hp.strip_prefix('[') {
        let (h, after) = r.split_once(']').ok_or("an [address] not closed")?;
        let port = after.strip_prefix(':').map(str::to_owned);
        return Ok((h.to_owned(), port.filter(|p| !p.is_empty())));
    }
    match hp.rsplit_once(':') {
        Some((h, p)) if !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) => {
            Ok((h.to_owned(), Some(p.to_owned())))
        }
        _ => Ok((hp.to_owned(), None)),
    }
}

/// An scp / sftp / rsync operand that names a remote place: `[user@]host:path`, `[addr]:path`,
/// `scp://…` / `sftp://…`. None = a local path (a `/` before the first `:`, or no `:`).
fn remote_of(op: &str) -> Option<String> {
    for scheme in ["scp://", "sftp://"] {
        if let Some(rest) = op.strip_prefix(scheme) {
            let hp = rest.split('/').next().unwrap_or("");
            return Some(hp.to_owned());
        }
    }
    if let Some(r) = op
        .strip_prefix('[')
        .or_else(|| op.split_once("@[").map(|(_, r)| r))
    {
        let (h, after) = r.split_once(']')?;
        return after.starts_with(':').then(|| {
            let user = op.split_once("@[").map(|(u, _)| format!("{u}@"));
            format!("{}{h}", user.unwrap_or_default())
        });
    }
    let colon = op.find(':')?;
    if op[..colon].contains('/') || colon == 0 {
        return None;
    }
    Some(op[..colon].to_owned())
}

/// The places a call goes to. `prog` is the program's base name; `env` the variables it runs
/// with (RSYNC_RSH, GIT_SSH, GIT_SSH_COMMAND). Err = not read (the caller decides).
pub fn targets(
    prog: &str,
    args: &[String],
    env: &[(String, String)],
) -> Result<Vec<Target>, String> {
    let envv = |k: &str| {
        env.iter()
            .rev()
            // afb95 L7: Windows variable names are one name in any case (git reads git_ssh_command)
            .find(|(n, _)| n.eq_ignore_ascii_case(k))
            .map(|(_, v)| v.clone())
    };
    match prog {
        "ssh" => {
            let (opts, ops) = short_opts(args, SSH_VAL, SSH_KEEP, None)?;
            let dest = ops.first().ok_or("ssh without a destination")?;
            let (mut o, host) = ssh_dest(dest)?;
            o.splice(0..0, opts);
            Ok(vec![Target {
                opts: o,
                dest: host,
            }])
        }
        "scp" | "sftp" => {
            let vals = if prog == "scp" {
                "cDFiJloPSX"
            } else {
                "BbcDFiJloPRSsX"
            };
            let (opts, ops) = short_opts(args, vals, "FiJlo", Some('P'))?;
            let remotes: Vec<String> = if prog == "sftp" {
                let d = ops.first().ok_or("sftp without a destination")?;
                vec![d
                    .strip_prefix("sftp://")
                    .map(|r| r.split('/').next().unwrap_or("").to_owned())
                    .unwrap_or_else(|| d.split(':').next().unwrap_or("").to_owned())]
            } else {
                ops.iter().filter_map(|o| remote_of(o)).collect()
            };
            Ok(remotes
                .into_iter()
                .map(|r| {
                    let (h, port) = split_host_port(&r).unwrap_or((r.clone(), None));
                    let mut o = opts.clone();
                    if let Some(p) = port {
                        o.extend(["-p".to_owned(), p]);
                    }
                    Target { opts: o, dest: h }
                })
                .collect())
        }
        "rsync" => {
            let mut rsh = envv("RSYNC_RSH");
            let mut ops = Vec::new();
            let mut i = 0;
            while i < args.len() {
                let a = &args[i];
                if let Some(v) = a.strip_prefix("--rsh=") {
                    rsh = Some(v.to_owned());
                } else if a == "-e" || a == "--rsh" {
                    i += 1;
                    rsh = Some(args.get(i).cloned().ok_or("-e without its value")?);
                } else if a.starts_with("-e") && !a.starts_with("--") {
                    rsh = Some(a[2..].to_owned());
                } else if !a.starts_with('-') {
                    ops.push(a.clone());
                }
                i += 1;
            }
            let mut out = Vec::new();
            for o in &ops {
                if o.starts_with("rsync://") || o.contains("::") {
                    return Err(format!("{o}: an rsync daemon is not on the table"));
                }
                if let Some(r) = remote_of(o) {
                    let mut opts = Vec::new();
                    if let Some(sh) = &rsh {
                        let w = words(sh)?;
                        let first = w.first().ok_or("an empty -e")?;
                        if base(first) != "ssh" {
                            return Err(format!("-e {first}: not ssh, not read"));
                        }
                        let (so, rest) = short_opts(&w[1..], SSH_VAL, SSH_KEEP, None)?;
                        if !rest.is_empty() {
                            return Err("-e with words after its options: not read".into());
                        }
                        opts = so;
                    }
                    out.push(Target { opts, dest: r });
                }
            }
            Ok(out)
        }
        _ => Err(format!("{prog}: not a program of this check")),
    }
}

fn base(w: &str) -> &str {
    w.rsplit(['/', '\\']).next().unwrap_or(w)
}

/// Words of a short command line (`-e 'ssh -i k'`, GIT_SSH_COMMAND): quotes, no expansion; a `$`
/// or a backtick is not read.
pub fn words(s: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut have = false;
    let mut q: Option<char> = None;
    let mut it = s.chars();
    while let Some(c) = it.next() {
        match (q, c) {
            (None, '\'' | '"') => {
                q = Some(c);
                have = true;
            }
            (Some(x), _) if c == x => q = None,
            (Some('"') | None, '$' | '`') => return Err("an expansion is not read".into()),
            (None, '\\') | (Some('"'), '\\') => {
                if let Some(n) = it.next() {
                    cur.push(n);
                    have = true;
                }
            }
            (None, c) if c.is_whitespace() => {
                if have {
                    out.push(std::mem::take(&mut cur));
                    have = false;
                }
            }
            (_, c) => {
                cur.push(c);
                have = true;
            }
        }
    }
    if q.is_some() {
        return Err("a quote not closed".into());
    }
    if have {
        out.push(cur);
    }
    Ok(out)
}

/// What `ssh -G` said, the fields that matter.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Resolved {
    pub hostname: String,
    pub identityfiles: Vec<String>,
    pub identitiesonly: bool,
    pub proxyjump: String,
    pub proxycommand: String,
    /// `false` / `no` when not set (afb95 L1)
    pub controlmaster: String,
    /// empty or `none` when not set
    pub controlpath: String,
}

pub fn parse_ssh_g(out: &str) -> Result<Resolved, String> {
    let mut r = Resolved::default();
    let mut seen_host = false;
    for l in out.lines() {
        let Some((k, v)) = l.split_once(' ') else {
            continue;
        };
        match k {
            "hostname" => {
                r.hostname = v.trim().to_ascii_lowercase();
                seen_host = true;
            }
            "identityfile" => r.identityfiles.push(v.trim().to_owned()),
            "identitiesonly" => r.identitiesonly = v.trim() == "yes",
            "proxyjump" => r.proxyjump = v.trim().to_owned(),
            "proxycommand" => r.proxycommand = v.trim().to_owned(),
            "controlmaster" => r.controlmaster = v.trim().to_ascii_lowercase(),
            "controlpath" => r.controlpath = v.trim().to_owned(),
            _ => {}
        }
    }
    if !seen_host {
        return Err("ssh -G gave no hostname".into());
    }
    Ok(r)
}

/// The machine side: `ssh -G`, and a key file's fingerprint.
pub trait Probe {
    /// `ssh -G <opts> <dest>`'s standard output; Err on a failure or 5 s.
    fn ssh_g(&self, opts: &[String], dest: &str) -> Result<String, String>;
    /// The SHA256 fingerprint of the key in `path` (its `.pub`, else `ssh-keygen -y`); Ok(None)
    /// when the key file is not there (ssh skips it); Err when it cannot be told.
    fn fingerprint(&self, path: &str) -> Result<Option<String>, String>;
    fn home(&self) -> String;
}

/// `~` and `%d` opened; any other `%` token is not read.
fn expand(path: &str, home: &str) -> Result<String, String> {
    let p = if let Some(r) = path.strip_prefix("~/") {
        format!("{home}/{r}")
    } else {
        path.replace("%d", home)
    };
    if p.contains('%') || p.starts_with('~') {
        return Err(format!("{path}: a token not read"));
    }
    Ok(p)
}

/// One target, judged.
pub fn judge_target(cfg: &Config, probe: &dyn Probe, t: &Target) -> (Verdict, Option<Resolved>) {
    let out = match probe.ssh_g(&t.opts, &t.dest) {
        Ok(o) => o,
        Err(e) => return (Verdict::Block(format!("ssh -G {}: {e}", t.dest)), None),
    };
    let r = match parse_ssh_g(&out) {
        Ok(r) => r,
        Err(e) => return (Verdict::Block(e), None),
    };
    let v = match judge_resolved(cfg, probe, &r, &t.dest) {
        // afb95 6: every refusal of a name that has a seat name says which one to use
        Verdict::Block(m) => match cfg.rename.get(&t.dest) {
            Some(n) => Verdict::Block(format!("{m}; use {n}")),
            None => Verdict::Block(m),
        },
        other => other,
    };
    (v, Some(r))
}

fn judge_resolved(cfg: &Config, probe: &dyn Probe, r: &Resolved, dest: &str) -> Verdict {
    if r.proxyjump != "none" && !r.proxyjump.is_empty()
        || r.proxycommand != "none" && !r.proxycommand.is_empty()
    {
        return Verdict::Block(format!(
            "{dest} goes through a jump or a proxy command: keyguard does not judge those"
        ));
    }
    if cfg.log_only.contains(&r.hostname) {
        return Verdict::LogOnly;
    }
    if !cfg.test_hosts.contains(&r.hostname) {
        return Verdict::Block(format!("{dest} ({}) is not on the table", r.hostname));
    }
    // afb95 L1: a control socket may ride a connection someone opened with another key
    if !matches!(r.controlmaster.as_str(), "" | "no" | "false")
        || !matches!(r.controlpath.as_str(), "" | "none")
    {
        return Verdict::Block(format!(
            "{dest}: a control socket (controlmaster {}, controlpath {}) may use a connection opened with another key",
            if r.controlmaster.is_empty() { "-" } else { &r.controlmaster },
            if r.controlpath.is_empty() { "-" } else { &r.controlpath }
        ));
    }
    if !r.identitiesonly {
        return Verdict::Block(format!(
            "{dest}: identitiesonly is not yes, so the agent may hand over Andy's key"
        ));
    }
    let home = probe.home();
    for f in &r.identityfiles {
        let p = match expand(f, &home) {
            Ok(p) => p,
            Err(e) => return Verdict::Block(e),
        };
        match probe.fingerprint(&p) {
            Ok(Some(fp)) if cfg.andy_keys.contains(&fp) => {
                return Verdict::Block(format!("{dest} would use Andy's own key ({f})"));
            }
            Ok(_) => {}
            Err(e) => return Verdict::Block(format!("{f}: fingerprint not read: {e}")),
        }
    }
    Verdict::Pass
}

/// All the targets of a call: the strictest verdict (Block, then LogOnly, then Pass).
pub fn judge_call(cfg: &Config, probe: &dyn Probe, ts: &[Target]) -> (Verdict, Vec<Resolved>) {
    let mut worst = Verdict::Pass;
    let mut seen = Vec::new();
    for t in ts {
        let (v, r) = judge_target(cfg, probe, t);
        seen.extend(r);
        match (&worst, &v) {
            (_, Verdict::Block(_)) => return (v, seen),
            (Verdict::Pass, Verdict::LogOnly) => worst = v,
            _ => {}
        }
    }
    (worst, seen)
}

/// One call of a program of this check, as layer A reads it from the words of a piece.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    /// the base name (`ssh`, `git` …)
    pub prog: String,
    /// named by a path: layer B never sees it
    pub absolute: bool,
    pub args: Vec<String>,
    /// the variables set in front of it
    pub env: Vec<(String, String)>,
}

/// Layer A: one piece of a command (its words), wrappers (`env`, `timeout` …) and the variables
/// set in front of it taken off. None = not a call of this check.
pub fn piece_call(words_in: &[String]) -> Option<Call> {
    let mut w: Vec<String> = words_in.to_vec();
    let mut env = Vec::new();
    loop {
        let first = w.first()?.clone();
        if let Some((k, v)) = first.split_once('=') {
            if !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                env.push((k.to_owned(), v.to_owned()));
                w.remove(0);
                continue;
            }
        }
        let b = base(first.trim_start_matches('\\')).to_owned();
        match b.as_str() {
            "env" | "command" | "exec" | "nohup" | "nice" | "time" | "builtin" => {
                w.remove(0);
                while w.first().is_some_and(|x| x.starts_with('-')) {
                    w.remove(0);
                }
            }
            "timeout" => {
                w.remove(0);
                while w.first().is_some_and(|x| x.starts_with('-')) {
                    w.remove(0);
                }
                if !w.is_empty() {
                    w.remove(0);
                }
            }
            _ => break,
        }
    }
    let first = w.first()?.trim_start_matches('\\').to_owned();
    let b = base(&first).to_owned();
    if !matches!(b.as_str(), "ssh" | "scp" | "sftp" | "rsync" | "git") {
        return None;
    }
    let absolute = first.contains('/') || first.contains('\\');
    Some(Call {
        prog: b,
        absolute,
        args: w[1..].to_vec(),
        env,
    })
}

/// Layer A on git: an ssh program named by GIT_SSH / GIT_SSH_COMMAND / `-c core.sshCommand=`
/// by an absolute path is not seen by layer B: refused (the place is not in the words).
pub fn git_override(args: &[String], env: &[(String, String)]) -> Option<String> {
    let mut vals: Vec<String> = env
        .iter()
        .filter(|(k, _)| {
            k.eq_ignore_ascii_case("GIT_SSH") || k.eq_ignore_ascii_case("GIT_SSH_COMMAND")
        })
        .map(|(_, v)| v.clone())
        .collect();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "-c" {
            if let Some(v) = args.get(i + 1).and_then(|x| {
                x.split_once('=')
                    .filter(|(k, _)| k.eq_ignore_ascii_case("core.sshCommand"))
                    .map(|(_, v)| v.to_owned())
            }) {
                vals.push(v);
            }
            i += 1;
        }
        i += 1;
    }
    vals.into_iter().find(|v| {
        words(v)
            .ok()
            .and_then(|w| w.first().cloned())
            .is_none_or(|p| p.contains('/') || p.contains('\\'))
    })
}

/// The value's program is named by a path (or the value is not read): layer B never sees it.
fn by_path(v: &str) -> bool {
    words(v)
        .ok()
        .and_then(|w| w.first().cloned())
        .is_none_or(|p| p.contains('/') || p.contains('\\'))
}

/// afb95 L2: a setting that stays for later commands and names an ssh program by a path:
/// `git config [scope] core.sshCommand <v>`, `export` / `declare -x` / a bare assignment of
/// `GIT_SSH`, `GIT_SSH_COMMAND` or `RSYNC_RSH`. Some(the value) = refuse.
pub fn lasting_override(w: &[String]) -> Option<String> {
    const VARS: [&str; 3] = ["GIT_SSH", "GIT_SSH_COMMAND", "RSYNC_RSH"];
    let first = w.first()?.trim_start_matches('\\');
    if base(first) == "git" {
        let at = w.iter().position(|x| x == "config")?;
        let rest = &w[at + 1..];
        let k = rest
            .iter()
            .position(|x| x.eq_ignore_ascii_case("core.sshCommand"))?;
        // `--unset` / `--get` give no value after the key
        let v = rest.get(k + 1)?;
        return by_path(v).then(|| v.clone());
    }
    let declared = matches!(
        first,
        "export" | "typeset" | "declare" | "local" | "readonly"
    );
    // a bare assignment counts only in front (afb95 L5: `echo GIT_SSH=/x` sets nothing)
    let words: Vec<&String> = if declared {
        w[1..].iter().filter(|x| !x.starts_with('-')).collect()
    } else {
        w.iter().take_while(|x| x.contains('=')).collect()
    };
    words
        .into_iter()
        .filter_map(|x| x.split_once('='))
        .find(|(k, v)| VARS.iter().any(|n| n.eq_ignore_ascii_case(k)) && by_path(v))
        .map(|(_, v)| v.to_owned())
}

/// Hide what may be a secret before logging: values of `-o`, `sshpass -p`, `user:pass@`, long hex
/// or base64 runs, `token=` / `Authorization:` values (afb95 L3).
pub fn mask(cmd: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    // the next word only; or a header's whole value, up to the next option or URL
    let mut hide_next = false;
    let mut hide_header = false;
    for w in cmd.split(' ') {
        if hide_header && !(w.starts_with('-') || w.contains("://")) {
            out.push("***".into());
            continue;
        }
        hide_header = false;
        if hide_next {
            out.push("***".into());
            hide_next = false;
            continue;
        }
        let lw = w.to_ascii_lowercase();
        if w == "-o" || w == "-p" && out.last().is_some_and(|x| x.ends_with("sshpass")) {
            out.push(w.into());
            hide_next = true;
            continue;
        }
        if lw
            .trim_start_matches(['\'', '"'])
            .starts_with("authorization:")
        {
            out.push("Authorization:***".into());
            hide_header = true;
            continue;
        }
        let mut s = w.to_owned();
        if let Some(i) = lw.find("token=") {
            s = format!("{}token=***", &w[..i]);
        }
        if let Some((a, b)) = s.split_once("://") {
            if let Some((cred, rest)) = b.split_once('@') {
                if cred.contains(':') {
                    s = format!("{a}://***@{rest}");
                }
            }
        }
        let long = s
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '+' || c == '/' || c == '='))
            .any(|run| run.len() >= 40);
        if long {
            s = "***".into();
        }
        out.push(s);
    }
    out.join(" ")
}

/// L4: only a command that names one of these runs `ssh -G`; others pass with no delay.
pub fn mentions_call(cmd: &str) -> bool {
    // afb95 L7: the variable names in any case (Windows)
    let low = cmd.to_ascii_lowercase();
    ["ssh", "scp", "sftp", "rsync", "git", "git_ssh", "rsync_rsh"]
        .iter()
        .any(|w| low.contains(w))
}

/// A program of this check named by a path in the text (`/usr/bin/ssh`, `C:\…\ssh.exe`): layer B
/// never sees it.
pub fn names_absolute_call(cmd: &str) -> bool {
    let b = cmd.as_bytes();
    for prog in ["ssh", "scp", "sftp", "rsync"] {
        for (i, _) in cmd.match_indices(prog) {
            let before = i.checked_sub(1).map(|j| b[j]);
            let after = b.get(i + prog.len()).copied();
            let ends = after.is_none_or(|c| {
                c.is_ascii_whitespace()
                    || matches!(c, b'.' | b'\'' | b'"' | b';' | b'|' | b'&' | b')')
            });
            if matches!(before, Some(b'/' | b'\\')) && ends {
                return true;
            }
        }
    }
    false
}

/// The text names a setting that stays for later commands (any case).
pub fn names_lasting_setting(cmd: &str) -> bool {
    let l = cmd.to_ascii_lowercase();
    ["git_ssh", "rsync_rsh", "sshcommand"]
        .iter()
        .any(|w| l.contains(w))
}

/// Layer A on one command (its pieces as the sheetguard splitter gives them). None = nothing for
/// this check (no call, or every call left to layer B). `cfg` is the settings as read.
pub fn check_command(
    cfg: &Result<Config, String>,
    probe: &dyn Probe,
    cmd: &str,
    pieces: Result<Vec<Vec<String>>, String>,
) -> Option<(Verdict, Vec<Resolved>)> {
    if !mentions_call(cmd) {
        return None;
    }
    let pieces = match pieces {
        Ok(p) => p,
        // M6: a path to ssh the command cannot be split around is refused; a plain name goes to B
        Err(e) if names_absolute_call(cmd) => {
            return Some((
                Verdict::Block(format!(
                    "the command names ssh / scp / sftp / rsync by a path and cannot be read ({e}); layer B never sees a path"
                )),
                Vec::new(),
            ))
        }
        // afb95 M4: a lasting setting inside what cannot be split (`case`, a function body) is
        // never seen by layer B either
        Err(e) if names_lasting_setting(cmd) => {
            return Some((
                Verdict::Block(format!(
                    "the command names GIT_SSH / RSYNC_RSH / sshCommand and cannot be read ({e}); a setting that stays is never seen by layer B (even a mention like echo GIT_SSH=… is refused when the command cannot be read)"
                )),
                Vec::new(),
            ))
        }
        Err(_) => return None,
    };
    let mut worst: Option<(Verdict, Vec<Resolved>)> = None;
    for w in &pieces {
        // not a call of this check (`export …`, a bare `VAR=/path`) or git: a setting that stays
        if piece_call(w).is_none_or(|c| c.prog == "git") {
            if let Some(v) = lasting_override(w) {
                return Some((
                    Verdict::Block(format!(
                        "this sets an ssh program by a path for later commands ({}); layer B never sees it",
                        mask(&v)
                    )),
                    Vec::new(),
                ));
            }
        }
        let Some(Call {
            prog,
            absolute,
            args,
            env,
        }) = piece_call(w)
        else {
            continue;
        };
        if prog == "git" {
            if let Some(v) = git_override(&args, &env) {
                return Some((
                    Verdict::Block(format!(
                        "git is given its own ssh program by a path ({}); layer B never sees it",
                        mask(&v)
                    )),
                    Vec::new(),
                ));
            }
            continue;
        }
        let ts = match targets(&prog, &args, &env) {
            Ok(ts) => ts,
            Err(e) if absolute => {
                return Some((
                    Verdict::Block(format!("{prog} by a path, not read: {e}")),
                    Vec::new(),
                ))
            }
            Err(_) => continue,
        };
        if ts.is_empty() {
            continue;
        }
        let c = match cfg {
            Ok(c) => c,
            Err(e) => {
                return Some((
                    Verdict::Block(format!(
                        "keyguard cannot read ~/.ez2-aib/keyguard.toml: {e}"
                    )),
                    Vec::new(),
                ))
            }
        };
        let (v, seen) = judge_call(c, probe, &ts);
        match (&v, &worst) {
            (Verdict::Block(_), _) => return Some((v, seen)),
            (Verdict::LogOnly, _) | (Verdict::Pass, None) => worst = Some((v, seen)),
            _ => {}
        }
    }
    worst
}

/// Layer B: a stand-in was run as `prog` with `args` and the process's own variables; `depth` is
/// how many stand-ins ran before it in this chain.
pub fn check_standin(
    cfg: &Result<Config, String>,
    probe: &dyn Probe,
    prog: &str,
    args: &[String],
    env: &[(String, String)],
    depth: u32,
) -> (Verdict, Vec<Resolved>) {
    // M5: a stand-in reaches a stand-in once (rsync → ssh), never twice
    if depth >= 2 {
        return (
            Verdict::Block(format!(
                "{prog}: a stand-in ran a stand-in ran a stand-in; the real {prog} was not found"
            )),
            Vec::new(),
        );
    }
    let c = match cfg {
        Ok(c) => c,
        Err(e) => {
            return (
                Verdict::Block(format!(
                    "keyguard cannot read ~/.ez2-aib/keyguard.toml: {e}"
                )),
                Vec::new(),
            )
        }
    };
    match targets(prog, args, env) {
        Ok(ts) if ts.is_empty() => (Verdict::Pass, Vec::new()),
        Ok(ts) => judge_call(c, probe, &ts),
        Err(e) => (Verdict::Block(format!("{prog}: not read: {e}")), Vec::new()),
    }
}

/// `SHA256:…` of a public key line (`type base64 comment`), as `ssh-keygen -lf` prints it.
pub fn fingerprint_of_pub(line: &str) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    let blob = line
        .split_whitespace()
        .nth(1)
        .ok_or("not a public key line")?;
    let bytes = b64_decode(blob)?;
    let d = Sha256::digest(&bytes);
    Ok(format!("SHA256:{}", b64_encode_nopad(&d)))
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn b64_decode(s: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut acc = 0u32;
    let mut n = 0u32;
    for c in s.bytes() {
        if c == b'=' {
            break;
        }
        let v = B64.iter().position(|&x| x == c).ok_or("not base64")?;
        acc = (acc << 6) | u32::try_from(v).map_err(|_| "not base64")?;
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push(u8::try_from(acc >> n).map_err(|_| "not base64")?);
            acc &= (1 << n) - 1;
        }
    }
    if out.is_empty() {
        return Err("an empty key".into());
    }
    Ok(out)
}

fn b64_encode_nopad(b: &[u8]) -> String {
    let mut s = String::new();
    for ch in b.chunks(3) {
        let v = (u32::from(ch[0]) << 16)
            | (u32::from(*ch.get(1).unwrap_or(&0)) << 8)
            | u32::from(*ch.get(2).unwrap_or(&0));
        for k in 0..=ch.len() {
            s.push(char::from(B64[((v >> (18 - 6 * k)) & 63) as usize]));
        }
    }
    s
}

/// M5: the real program behind a stand-in: the first `prog` on PATH that is not in the stand-in
/// folder and not this very file (`same` compares two files: inode on unix, the canonical path on
/// Windows). Relative PATH entries (`.`, empty) are skipped. None = not found (refused).
pub fn find_real(
    prog: &str,
    path_dirs: &[std::path::PathBuf],
    standin_dir: Option<&std::path::Path>,
    me: &std::path::Path,
    same: &dyn Fn(&std::path::Path, &std::path::Path) -> bool,
) -> Option<std::path::PathBuf> {
    let file = format!("{prog}{}", std::env::consts::EXE_SUFFIX);
    let skip_dir = standin_dir.and_then(|d| std::fs::canonicalize(d).ok());
    for d in path_dirs {
        if !d.is_absolute() {
            continue;
        }
        if let (Some(s), Ok(c)) = (&skip_dir, std::fs::canonicalize(d)) {
            if *s == c {
                continue;
            }
        }
        let cand = d.join(&file);
        if !cand.is_file() || same(&cand, me) {
            continue;
        }
        return Some(cand);
    }
    None
}

/// One line of `~/.ez2-aib/seathook/events.jsonl` (design §4, M7: what was logged, not what
/// happened). The command and the reason are masked first.
pub fn event_line(
    at: u64,
    seat: &str,
    layer: &str,
    cmd: &str,
    v: &Verdict,
    seen: &[Resolved],
) -> String {
    let (result, why) = match v {
        Verdict::Pass => ("pass", String::new()),
        Verdict::LogOnly => ("log-only", String::new()),
        Verdict::Block(w) => ("block", w.clone()),
    };
    let head: String = mask(&cmd.replace('\n', " ")).chars().take(300).collect();
    serde_json::json!({
        "at": at, "check": "keyguard", "seat": seat, "layer": layer, "result": result,
        "why": mask(&why), "cmd": head,
        "hosts": seen.iter().map(|r| r.hostname.clone()).collect::<Vec<_>>(),
        "keys": seen.iter().flat_map(|r| r.identityfiles.clone()).collect::<Vec<_>>(),
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        g: BTreeMap<String, Result<String, String>>,
        fp: BTreeMap<String, Result<Option<String>, String>>,
    }

    impl Probe for Fake {
        fn ssh_g(&self, opts: &[String], dest: &str) -> Result<String, String> {
            let key = format!("{} {dest}", opts.join(" ")).trim().to_owned();
            self.g
                .get(&key)
                .cloned()
                .unwrap_or_else(|| Err(format!("no fake for {key:?}")))
        }
        fn fingerprint(&self, path: &str) -> Result<Option<String>, String> {
            self.fp.get(path).cloned().unwrap_or(Ok(None))
        }
        fn home(&self) -> String {
            "/h".into()
        }
    }

    fn g(host: &str, files: &[&str], only: bool) -> Result<String, String> {
        let mut s = format!(
            "hostname {host}\nidentitiesonly {}\nproxycommand none\n",
            if only { "yes" } else { "no" }
        );
        for f in files {
            s.push_str(&format!("identityfile {f}\n"));
        }
        Ok(s)
    }

    fn cfg() -> Config {
        parse_config(
            "test_host = \"192.0.2.1\"\ntest_host = \"192.0.2.2\"\nlog_only = \"github.com\"\nandy_key = \"SHA256:ANDY\"\nrename = \"host-a -> host-a-seat\"\n",
        )
        .unwrap()
    }

    fn fake() -> Fake {
        let mut g_ = BTreeMap::new();
        g_.insert("host-a".into(), g("192.0.2.1", &["~/.ssh/id_rsa"], true));
        g_.insert(
            "host-b-seat".into(),
            g("192.0.2.2", &["~/.ssh/ez2-host-b"], true),
        );
        g_.insert(
            "-i /h/.ssh/id_rsa host-b-seat".into(),
            g("192.0.2.2", &["/h/.ssh/id_rsa", "~/.ssh/ez2-host-b"], true),
        );
        g_.insert(
            "bare".into(),
            g("192.0.2.2", &["~/.ssh/id_rsa", "~/.ssh/id_ed25519"], true),
        );
        g_.insert(
            "loose".into(),
            g("192.0.2.2", &["~/.ssh/ez2-host-b"], false),
        );
        g_.insert(
            "192.0.2.9".into(),
            // a seat key, identitiesonly yes: only "not on the table" refuses it (K3)
            g("192.0.2.9", &["~/.ssh/ez2-host-b"], true),
        );
        g_.insert(
            "2001:db8::1".into(),
            g("2001:db8::1", &["~/.ssh/id_rsa"], false),
        );
        g_.insert(
            "-p 22 2001:db8::1".into(),
            g("2001:db8::1", &["~/.ssh/id_rsa"], false),
        );
        g_.insert(
            "github.com".into(),
            g("github.com", &["~/.ssh/id_rsa"], false),
        );
        g_.insert(
            "git@github.com".into(),
            g("github.com", &["~/.ssh/id_rsa"], false),
        );
        g_.insert("-J host-a host-b-seat".into(), Ok("hostname 192.0.2.2\nidentitiesonly yes\nproxyjump host-a\nidentityfile ~/.ssh/ez2-host-b\n".into()));
        g_.insert("slow".into(), Err("timed out after 5 s".into()));
        // afb95 L1: the same seat target, with and without a control socket
        let seat = |extra: &str| -> Result<String, String> {
            Ok(format!("hostname 192.0.2.2\nidentitiesonly yes\nproxycommand none\nidentityfile ~/.ssh/ez2-host-b\n{extra}"))
        };
        g_.insert(
            "-o ControlMaster=no host-b-seat".into(),
            seat("controlmaster false\n"),
        );
        g_.insert(
            "-S none host-b-seat".into(),
            seat("controlmaster false\ncontrolpath none\n"),
        );
        g_.insert(
            "-S /tmp/s host-b-seat".into(),
            seat("controlmaster false\ncontrolpath /tmp/s\n"),
        );
        g_.insert(
            "-o ControlPath=/tmp/s host-b-seat".into(),
            seat("controlmaster false\ncontrolpath /tmp/s\n"),
        );
        g_.insert(
            "-o ControlMaster=auto host-b-seat".into(),
            seat("controlmaster auto\n"),
        );
        let mut fp = BTreeMap::new();
        fp.insert("/h/.ssh/id_rsa".into(), Ok(Some("SHA256:ANDY".into())));
        fp.insert("/h/.ssh/ez2-host-b".into(), Ok(Some("SHA256:SEAT".into())));
        Fake { g: g_, fp }
    }

    fn sv(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| (*s).to_owned()).collect()
    }

    fn verdict(prog: &str, args: &[&str], env: &[(&str, &str)]) -> Verdict {
        let env: Vec<(String, String)> = env
            .iter()
            .map(|(a, b)| ((*a).into(), (*b).into()))
            .collect();
        match targets(prog, &sv(args), &env) {
            Ok(ts) => judge_call(&cfg(), &fake(), &ts).0,
            Err(e) => Verdict::Block(e),
        }
    }

    fn blocked(v: &Verdict) -> bool {
        matches!(v, Verdict::Block(_))
    }

    #[test]
    fn andys_key_to_a_test_machine_is_refused() {
        let v = verdict("ssh", &["host-a", "uptime"], &[]);
        assert!(
            matches!(&v, Verdict::Block(m) if m.contains("use host-a-seat")),
            "k1_alias: {v:?}"
        );
        assert!(
            blocked(&verdict(
                "ssh",
                &["-i", "/h/.ssh/id_rsa", "host-b-seat"],
                &[]
            )),
            "k2_dash_i"
        );
        assert!(
            blocked(&verdict("ssh", &["192.0.2.9"], &[])),
            "k3_not_on_table"
        );
        assert!(blocked(&verdict("ssh", &["bare"], &[])), "k13_default_keys");
        assert!(
            blocked(&verdict("ssh", &["loose"], &[])),
            "identitiesonly_no"
        );
        assert!(blocked(&verdict("ssh", &["slow"], &[])), "k6_ssh_g_failed");
        assert!(
            blocked(&verdict("ssh", &["-J", "host-a", "host-b-seat"], &[])),
            "k11_jump"
        );
        assert!(
            blocked(&verdict("scp", &["-P", "22", "[2001:db8::1]:x", "."], &[])),
            "k18_ipv6"
        );
        assert!(
            blocked(&verdict(
                "rsync",
                &["-e", "ssh -i /h/.ssh/id_rsa", "a", "host-b-seat:b"],
                &[]
            )),
            "k12_rsync_e"
        );
        assert!(
            blocked(&verdict("rsync", &["a", "host-a:b"], &[])),
            "rsync_alias"
        );
        assert!(
            blocked(&verdict("rsync", &["a", "host-b-seat::mod"], &[])),
            "rsync_daemon"
        );
        assert!(
            blocked(&verdict(
                "scp",
                &["-S", "/x/ssh", "a", "host-b-seat:b"],
                &[]
            )),
            "scp_dash_s"
        );
    }

    #[test]
    fn a_seat_key_passes_and_github_is_logged_only() {
        assert_eq!(
            verdict("ssh", &["host-b-seat", "uptime"], &[]),
            Verdict::Pass,
            "k4_seat"
        );
        assert_eq!(
            verdict("scp", &["a", "host-b-seat:b"], &[]),
            Verdict::Pass,
            "k4_scp"
        );
        assert_eq!(
            verdict("rsync", &["-a", "x/", "host-b-seat:y/"], &[]),
            Verdict::Pass,
            "k4_rsync"
        );
        assert_eq!(
            verdict("ssh", &["git@github.com"], &[]),
            Verdict::LogOnly,
            "k5_github"
        );
        assert_eq!(
            verdict("scp", &["a", "./b:c"], &[]),
            Verdict::Pass,
            "local_paths_only"
        );
    }

    #[test]
    fn a_key_whose_fingerprint_cannot_be_read_is_refused() {
        let mut f = fake();
        f.fp.insert(
            "/h/.ssh/ez2-host-b".into(),
            Err("needs a passphrase".into()),
        );
        let ts = targets("ssh", &sv(&["host-b-seat"]), &[]).unwrap();
        assert!(blocked(&judge_call(&cfg(), &f, &ts).0), "k14_fp_unread");
    }

    #[test]
    fn layer_a_reads_the_programs_and_leaves_the_rest() {
        let p = piece_call(&sv(&["GIT_SSH_COMMAND=/usr/bin/ssh -i k", "git", "push"])).unwrap();
        assert_eq!(p.prog, "git");
        assert!(
            git_override(&p.args, &p.env).is_some(),
            "k12_git_ssh_command"
        );
        let p = piece_call(&sv(&["git", "-c", "core.sshCommand=ssh -i k", "push"])).unwrap();
        assert!(
            git_override(&p.args, &p.env).is_none(),
            "plain_ssh_left_to_b"
        );
        assert!(piece_call(&sv(&["grep", "ssh", "x"])).is_none(), "k15_grep");
        assert!(piece_call(&sv(&["man", "scp"])).is_none(), "k15_man");
        let p = piece_call(&sv(&["timeout", "5", "/usr/bin/ssh", "host-a"])).unwrap();
        assert!(p.absolute, "absolute_seen");
        let p = piece_call(&sv(&["\\ssh", "host-a"])).unwrap();
        assert_eq!(p.prog, "ssh");
    }

    #[test]
    fn settings_not_read_are_said() {
        assert!(parse_config("").is_err(), "k10_empty");
        assert!(
            parse_config("test_host = \"a\"\n").is_err(),
            "k10_no_andy_key"
        );
        assert!(
            parse_config("test_host = 192.0.2.4\n").is_err(),
            "no_quotes"
        );
        assert!(
            parse_config("test_host = \"a\"\nandy_key = \"MD5:x\"\n").is_err(),
            "md5"
        );
        assert!(parse_config("tests = \"a\"\n").is_err(), "unknown_key");
    }

    fn cmd(c: &str) -> Option<Verdict> {
        let p = crate::sheetguard::pieces_of(c);
        check_command(&Ok(cfg()), &fake(), c, p).map(|x| x.0)
    }

    #[test]
    fn layer_a_on_whole_commands() {
        assert!(cmd("ls -la; echo hi").is_none(), "l4_no_call");
        assert!(
            matches!(cmd("cd x && ssh host-a uptime"), Some(Verdict::Block(_))),
            "k1_in_a_list"
        );
        assert!(
            matches!(cmd("bash -c 'ssh host-a uptime'"), Some(Verdict::Block(_))),
            "dash_c"
        );
        assert!(
            matches!(cmd("bash <<'E'\nssh host-a x\nE"), Some(Verdict::Block(_))),
            "heredoc_to_bash"
        );
        assert!(
            matches!(cmd("ssh host-a 'cat SIGN-x.sh'"), Some(Verdict::Block(_))),
            "k7_sheet_name_no_pass"
        );
        assert_eq!(cmd("ssh host-b-seat uptime"), Some(Verdict::Pass), "k4");
        assert!(cmd("grep -n ssh notes.txt").is_none(), "k15_grep");
        assert!(cmd("man scp").is_none(), "k15_man");
        assert!(
            matches!(
                cmd("echo 'x | /usr/bin/ssh host-a"),
                Some(Verdict::Block(_))
            ),
            "k17_path_unsplit"
        );
        assert!(cmd("echo 'x | ssh host-a").is_none(), "plain_unsplit_to_b");
        assert!(
            matches!(cmd("/usr/bin/ssh -o"), Some(Verdict::Block(_))),
            "k17_path_unread"
        );
        assert!(
            matches!(
                cmd("GIT_SSH_COMMAND='/usr/bin/ssh -i ~/.ssh/id_rsa' git push"),
                Some(Verdict::Block(_))
            ),
            "k12_git_path"
        );
        assert!(cmd("git push origin x").is_none(), "git_left_to_b");
        let no_cfg: Result<Config, String> = Err("not there".into());
        let c = "ssh host-b-seat uptime";
        let v = check_command(&no_cfg, &fake(), c, crate::sheetguard::pieces_of(c));
        assert!(
            matches!(&v, Some((Verdict::Block(m), _)) if m.contains("keyguard.toml")),
            "k10_no_settings: {v:?}"
        );
    }

    #[test]
    fn a_control_socket_to_a_test_machine_is_refused() {
        assert_eq!(
            cmd("ssh -o ControlMaster=no host-b-seat x"),
            Some(Verdict::Pass),
            "l1_no"
        );
        assert_eq!(
            cmd("ssh -S none host-b-seat x"),
            Some(Verdict::Pass),
            "l1_none"
        );
        assert!(
            matches!(cmd("ssh -S /tmp/s host-b-seat x"), Some(Verdict::Block(m)) if m.contains("control socket")),
            "l1_dash_s"
        );
        assert!(
            matches!(cmd("ssh -o ControlMaster=auto host-b-seat x"), Some(Verdict::Block(m)) if m.contains("control socket")),
            "l1_master_auto"
        );
    }

    #[test]
    fn a_control_socket_by_scp_or_rsync_is_refused() {
        // afb95 L6
        assert!(
            matches!(cmd("scp -o ControlPath=/tmp/s f host-b-seat:x"), Some(Verdict::Block(m)) if m.contains("control socket")),
            "l6_scp"
        );
        assert!(
            matches!(cmd("rsync -e 'ssh -S /tmp/s' f host-b-seat:x"), Some(Verdict::Block(m)) if m.contains("control socket")),
            "l6_rsync_e"
        );
        assert_eq!(
            cmd("scp f host-b-seat:x"),
            Some(Verdict::Pass),
            "l6_scp_plain"
        );
    }

    #[test]
    fn a_lasting_setting_in_what_cannot_be_split_is_refused() {
        // afb95 M4: the splitter gives Err on case / function bodies
        let not_read =
            |c: &str| check_command(&Ok(cfg()), &fake(), c, Err("not split".into())).map(|x| x.0);
        assert!(
            matches!(
                not_read("case a in a) export GIT_SSH_COMMAND=/opt/c;; esac"),
                Some(Verdict::Block(_))
            ),
            "m4_case"
        );
        assert!(
            matches!(
                not_read("f() { export RSYNC_RSH=/opt/c; }; f"),
                Some(Verdict::Block(_))
            ),
            "m4_function"
        );
        assert!(
            matches!(
                not_read("f() { git config core.SSHCommand /opt/c; }; f"),
                Some(Verdict::Block(_))
            ),
            "m4_sshcommand"
        );
        assert!(
            not_read("f() { ssh host-b-seat x; }; f").is_none(),
            "m4_plain_ssh_to_b"
        );
        // L5: a mention in a command that is read is not a setting
        assert!(cmd("echo GIT_SSH=/x").is_none(), "l5_echo");
    }

    #[test]
    fn variable_names_in_any_case_are_the_same_setting() {
        // afb95 L7: on Windows git reads git_ssh_command (run on Windows 12-18: PowerShell $env:git_ssh_command
        // and cmd's set git_ssh_command both made git spawn the program named)
        assert!(
            cmd("export git_ssh_command=/opt/c").is_some_and(|v| matches!(v, Verdict::Block(_))),
            "l7_export_lower"
        );
        assert!(
            cmd("Rsync_Rsh=/opt/c").is_some_and(|v| matches!(v, Verdict::Block(_))),
            "l7_bare_mixed"
        );
        assert!(
            cmd("git_ssh_command='/usr/bin/ssh -i ~/.ssh/id_rsa' git push")
                .is_some_and(|v| matches!(v, Verdict::Block(_))),
            "l7_git_lower"
        );
        assert!(
            cmd("export git_ssh_command=ssh").is_none(),
            "l7_plain_name_lower"
        );
        assert!(cmd("export GIT_SSHX=/opt/c").is_none(), "l7_other_name");
    }

    #[test]
    fn layer_b_and_git_read_a_variable_name_in_any_case() {
        // afb95 L1 (12-18): the two places that read the call's own variables, each on both sides
        let rsh = |k: &str, v: &str| verdict("rsync", &["-a", "x/", "host-b-seat:y/"], &[(k, v)]);
        assert!(blocked(&rsh("rsync_rsh", "rsh")), "l7_envv_lower");
        assert!(blocked(&rsh("RSYNC_RSH", "rsh")), "l7_envv_upper");
        assert_eq!(rsh("rsync_rsh", "ssh"), Verdict::Pass, "l7_envv_plain");
        assert_eq!(rsh("rsync_rshx", "rsh"), Verdict::Pass, "l7_envv_other");
        let git = |k: &str| {
            let set = format!("{k}=/usr/bin/ssh -i k");
            let p = piece_call(&sv(&[set.as_str(), "git", "push"])).unwrap();
            git_override(&p.args, &p.env).is_some()
        };
        assert!(git("git_ssh_command"), "l7_git_override_lower");
        assert!(git("Git_Ssh"), "l7_git_override_mixed");
        assert!(git("GIT_SSH_COMMAND"), "l7_git_override_upper");
        assert!(!git("git_ssh_commandx"), "l7_git_override_other");
    }

    #[test]
    fn settings_that_stay_are_refused_by_a_path_only() {
        let blocked =
            |c: &str| matches!(cmd(c), Some(Verdict::Block(m)) if m.contains("later commands"));
        assert!(
            blocked("git config core.sshCommand '/usr/bin/ssh -i ~/.ssh/id_rsa'"),
            "l2_git_config"
        );
        assert!(
            blocked("git config --global core.SSHCommand /opt/x/connect"),
            "l2_git_global"
        );
        assert!(
            blocked("export GIT_SSH_COMMAND='/usr/bin/ssh -i k'"),
            "l2_export_cmd"
        );
        assert!(blocked("export RSYNC_RSH=/usr/bin/ssh"), "l2_export_rsh");
        assert!(blocked("declare -x GIT_SSH=/opt/x/connect"), "l2_declare");
        assert!(blocked("cd x && GIT_SSH_COMMAND=/usr/bin/ssh"), "l2_bare");
        // the other side: a plain name (layer B sees it), reading it, other variables
        assert!(
            cmd("git config core.sshCommand 'ssh -i ~/.ssh/ez2-host-b'").is_none(),
            "l2_plain"
        );
        assert!(cmd("git config --get core.sshCommand").is_none(), "l2_get");
        assert!(cmd("export RSYNC_RSH=ssh").is_none(), "l2_export_plain");
        assert!(cmd("export GIT_DIR=/tmp/g").is_none(), "l2_other_var");
        assert!(
            cmd("export PATH=/usr/bin/ssh-tools:$PATH").is_none(),
            "l2_path_var"
        );
    }

    #[test]
    fn layer_b_judges_the_real_argv() {
        let env: Vec<(String, String)> = Vec::new();
        let b =
            |p: &str, a: &[&str], d: u32| check_standin(&Ok(cfg()), &fake(), p, &sv(a), &env, d).0;
        assert!(blocked(&b("ssh", &["host-a", "x"], 0)), "k8_script");
        assert_eq!(
            b("ssh", &["host-b-seat", "x"], 1),
            Verdict::Pass,
            "rsync_then_ssh"
        );
        assert!(blocked(&b("ssh", &["host-b-seat", "x"], 2)), "k16_loop");
        assert!(blocked(&b("ssh", &["-o"], 0)), "unread_refused");
        assert_eq!(b("scp", &["a", "b"], 0), Verdict::Pass, "local_copy");
        let v = check_standin(
            &Err("x".into()),
            &fake(),
            "ssh",
            &sv(&["host-b-seat"]),
            &env,
            0,
        )
        .0;
        assert!(blocked(&v), "k10_b");
    }

    #[test]
    fn fingerprints_are_ssh_keygens() {
        assert_eq!(b64_encode_nopad(b"abc"), "YWJj");
        assert_eq!(b64_encode_nopad(b"ab"), "YWI");
        assert_eq!(b64_decode("YWJjZA==").unwrap(), b"abcd");
        assert!(fingerprint_of_pub("ssh-ed25519").is_err());
        // the line and its print are taken from ssh-keygen in tests/keyguard.rs (a key made there)
        let fp = fingerprint_of_pub("ssh-ed25519 YWJj c").unwrap();
        assert!(fp.starts_with("SHA256:") && fp.len() == 50, "{fp}");
    }

    #[test]
    fn the_real_program_is_not_the_stand_in() {
        let t = tempfile::tempdir().unwrap();
        let kg = t.path().join("kg");
        let real = t.path().join("real");
        std::fs::create_dir_all(&kg).unwrap();
        std::fs::create_dir_all(&real).unwrap();
        let f = format!("ssh{}", std::env::consts::EXE_SUFFIX);
        std::fs::write(kg.join(&f), "me").unwrap();
        std::fs::write(real.join(&f), "real").unwrap();
        let me = kg.join(&f);
        let same = |a: &std::path::Path, b: &std::path::Path| {
            std::fs::canonicalize(a).ok() == std::fs::canonicalize(b).ok()
        };
        let dirs = vec![kg.clone(), std::path::PathBuf::from("."), real.clone()];
        assert_eq!(
            find_real("ssh", &dirs, Some(&kg), &me, &same),
            Some(real.join(&f)),
            "k16_found"
        );
        let only_me = vec![kg.clone(), kg.clone()];
        assert_eq!(
            find_real("ssh", &only_me, Some(&kg), &me, &same),
            None,
            "k16_none"
        );
        // the stand-in folder named another way is still the same file
        let dirs = vec![t.path().join("kg").join("..").join("kg"), real.clone()];
        assert_eq!(
            find_real("ssh", &dirs, None, &me, &same),
            Some(real.join(&f)),
            "k16_self_by_file"
        );
    }

    #[test]
    fn events_are_masked() {
        let l = event_line(
            1,
            "001c4",
            "cmd",
            "curl -H Authorization: Bearer abc https://x",
            &Verdict::Pass,
            &[],
        );
        assert!(
            !l.contains("abc") && l.contains("\"result\":\"pass\""),
            "{l}"
        );
    }

    #[test]
    fn tokens_and_secrets() {
        assert_eq!(expand("~/.ssh/id_rsa", "/h").unwrap(), "/h/.ssh/id_rsa");
        assert!(expand("~/.ssh/%u", "/h").is_err(), "token");
        let m =
            mask("curl -H Authorization: Bearer xyz https://u:p@h/x?token=abc -o ProxyCommand=x");
        assert!(
            !m.contains("xyz")
                && !m.contains("u:p@")
                && !m.contains("abc")
                && !m.contains("ProxyCommand"),
            "{m}"
        );
        assert!(words("ssh -i 'a b'").unwrap() == sv(&["ssh", "-i", "a b"]));
        assert!(words("ssh $X").is_err());
    }
}
