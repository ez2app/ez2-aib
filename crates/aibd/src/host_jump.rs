//! The ssh configuration aibd writes for one `host_exec` on a test container reached through
//! the host it runs on (B3 slice 4; 3e53b 11-28 21:52 on PRE-READ-host-b2b4 r1, N1 (b) with its
//! condition): never `-J` on the command line with `-F none` (the jump's own ssh would take
//! none of the command line's `-o` and fall back to `~/.ssh/known_hosts`, the default keys and
//! the agent). Instead one file of aibd's own, written for this one run:
//!
//! - two `Host` blocks, the jump (`aib-hop`) and the container (`aib-target`), each with every
//!   pinned option written out: its own address, port, user and key, a host key alias held by
//!   a known-hosts file of the same run, `StrictHostKeyChecking yes`, no agent, no forwarding,
//!   no local command, `IdentitiesOnly yes`;
//! - the container's block `ProxyJump aib-hop`, the jump's `ProxyJump none` / `ProxyCommand
//!   none`; ssh hands `-F <file>` to the jump's ssh, so both read only this file;
//! - the command line is `-F <name> -T -e none -- aib-target <command>`, ssh started in the run
//!   folder and `<name>` the file's own name (`cf-` and hex): OpenSSH turns `ProxyJump` into a
//!   ProxyCommand `ssh -F <file> -W '[%h]:%p' aib-hop` for the shell with the `-F` value as given
//!   and unquoted, so a folder with a blank (`Application Support`, a Windows user name) cut it
//!   (ebab8 11-29 10:36, host_exec rc 255 "Can't open user config file
//!   /Users/someone/Library/Application"); a bare name has no blank to cut;
//! - both files under `<data>/run/hk/` with a random name, made new (never an existing file),
//!   owner-only, removed when the run ends ([`RunFiles`]) and at start-up ([`clear_stale`]).
//!
//! What is written is checked shape by shape (no blank, quote, `%`, `~` or control character
//! in a value ssh would read), not quoted.
use crate::host_ssh::{Os, Target};
use crate::trusted_hosts::{config_path_ok, ssh_quoted, user_ok};
use std::path::{Path, PathBuf};

/// The jump's alias in the file.
pub const HOP: &str = "aib-hop";
/// The container's alias in the file.
pub const TARGET: &str = "aib-target";
/// Where the run files are, under aibd's data folder.
pub const RUN_DIR: [&str; 2] = ["run", "hk"];

/// A host key alias: the managed host id with `_` written `-` (`h_0a…` → `h-0a…`).
pub fn alias(id: &str) -> Option<String> {
    let a = id.replace('_', "-");
    ((1..=40).contains(&a.len())
        && a.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !a.starts_with('-'))
    .then_some(a)
}

/// A host key line value: `ssh-ed25519 <base64>`, nothing else.
fn hostkey_ok(k: &str) -> bool {
    let mut w = k.split(' ');
    matches!(
        (w.next(), w.next(), w.next()),
        (Some("ssh-ed25519"), Some(b), None)
            if (16..=120).contains(&b.len())
                && b.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/' | b'='))
    )
}

/// The known-hosts text of one run: the jump's (when there is one) and the container's keys
/// under their aliases.
pub fn known_hosts_text(
    hop: Option<(&str, &str)>,
    target: (&str, &str),
) -> Result<String, &'static str> {
    let mut s = String::new();
    for (id, key) in hop.into_iter().chain([target]) {
        let a = alias(id).ok_or("id")?;
        if !hostkey_ok(key) {
            return Err("hostkey");
        }
        s.push_str(&format!("{a} {key}\n"));
    }
    Ok(s)
}

fn block(
    os: Os,
    name: &str,
    t: &Target<'_>,
    known_hosts: &Path,
    jump: Option<&str>,
) -> Result<String, &'static str> {
    let a = alias(t.id).ok_or("id")?;
    if t.port == 0 {
        return Err("port");
    }
    if !user_ok(t.user) {
        return Err("user");
    }
    if !config_path_ok(t.key) {
        return Err("key_path");
    }
    let null = if os == Os::Windows {
        "NUL"
    } else {
        "/dev/null"
    };
    let mut o: Vec<String> = vec![
        format!("HostName {}", t.ip),
        format!("Port {}", t.port),
        format!("User {}", t.user),
        format!("IdentityFile {}", ssh_quoted(t.key)),
        "IdentitiesOnly yes".into(),
        "IdentityAgent none".into(),
        format!("HostKeyAlias {a}"),
        format!("UserKnownHostsFile {}", ssh_quoted(known_hosts)),
        format!("GlobalKnownHostsFile {null}"),
        "StrictHostKeyChecking yes".into(),
        "UpdateHostKeys no".into(),
        "CheckHostIP no".into(),
        "BatchMode yes".into(),
        "ForwardAgent no".into(),
        "ForwardX11 no".into(),
        "ClearAllForwardings yes".into(),
        "PermitLocalCommand no".into(),
        "ConnectTimeout 20".into(),
        "ServerAliveInterval 15".into(),
        "ServerAliveCountMax 4".into(),
    ];
    match jump {
        Some(j) => o.push(format!("ProxyJump {j}")),
        None => {
            o.push("ProxyJump none".into());
            o.push("ProxyCommand none".into());
        }
    }
    if os == Os::Mac {
        o.push("ControlMaster no".into());
        o.push("ControlPath none".into());
    }
    let mut s = format!("Host {name}\n");
    for line in o {
        s.push_str("    ");
        s.push_str(&line);
        s.push('\n');
    }
    Ok(s)
}

/// The whole file: the jump's block, then the container's, which jumps through it; with no
/// jump, the container's block alone, reached straight (`ProxyJump none`).
pub fn config_text(
    os: Os,
    hop: Option<&Target<'_>>,
    target: &Target<'_>,
    known_hosts: &Path,
) -> Result<String, &'static str> {
    if !config_path_ok(known_hosts) {
        return Err("known_hosts_path");
    }
    Ok(match hop {
        Some(h) => format!(
            "{}{}",
            block(os, HOP, h, known_hosts, None)?,
            block(os, TARGET, target, known_hosts, Some(HOP))?
        ),
        None => block(os, TARGET, target, known_hosts, None)?,
    })
}

/// The arguments after the program: this run's file and nothing else of ssh's configuration.
/// `-F` is given the file's own name, never its path (see the top of this file): ssh is started
/// in the file's folder ([`RunFiles::dir`]), and the jump's ssh it starts through the shell is
/// handed the same blank-free word.
pub fn argv(
    config: &Path,
    command: &str,
    remote_user: Option<&str>,
) -> Result<Vec<String>, &'static str> {
    if !config_path_ok(config) {
        return Err("config_path");
    }
    let name = config
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| run_name_ok(n, "cf"))
        .ok_or("config_path")?;
    if command.is_empty() || command.len() > crate::host_ssh::MAX_COMMAND || command.contains('\0')
    {
        return Err("command");
    }
    // The partner account's home and SSH keys are root-owned. Leave the SSH login
    // directory alone, but point tools at the account's writable working directory.
    let remote_command = match remote_user {
        Some("aibpartner") => format!(
            "if [ -d /home/aibpartner/work ] && [ -w /home/aibpartner/work ]; then export HOME=/home/aibpartner/work; fi\n{command}"
        ),
        _ => command.to_owned(),
    };
    Ok(vec![
        "-F".into(),
        name.into(),
        "-T".into(),
        "-e".into(),
        "none".into(),
        "--".into(),
        TARGET.into(),
        remote_command,
    ])
}

/// A run file's name as [`random_name`] makes it: `<prefix>-` and 24 lowercase hex digits.
fn run_name_ok(n: &str, prefix: &str) -> bool {
    n.strip_prefix(prefix)
        .and_then(|r| r.strip_prefix('-'))
        .is_some_and(|h| h.len() == 24 && h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
}

/// The two files of one run, removed when it is dropped.
pub struct RunFiles {
    pub config: PathBuf,
    pub known_hosts: PathBuf,
}

impl RunFiles {
    /// The folder ssh is started in, so `-F` names the file alone ([`argv`]).
    pub fn dir(&self) -> Option<&Path> {
        self.config.parent()
    }
}

impl Drop for RunFiles {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.config);
        let _ = std::fs::remove_file(&self.known_hosts);
    }
}

fn random_name(prefix: &str) -> Result<String, &'static str> {
    let mut b = [0u8; 12];
    getrandom::fill(&mut b).map_err(|_| "random")?;
    Ok(format!(
        "{prefix}-{}",
        b.iter().map(|x| format!("{x:02x}")).collect::<String>()
    ))
}

/// `text` into a new owner-only file in `dir` (never one that is there).
fn write_new_private(dir: &Path, name: &str, text: &str) -> Result<PathBuf, &'static str> {
    use std::io::Write;
    let p = dir.join(name);
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let mut f = o.open(&p).map_err(|_| "run_file")?;
    // made here: a failure from now on removes it, never leaves half a file (3e53b N1)
    #[cfg(windows)]
    let restricted = crate::platform::windows::restrict_file(&p).is_ok();
    #[cfg(not(windows))]
    let restricted = true;
    let ok = restricted && f.write_all(text.as_bytes()).is_ok();
    if !ok {
        drop(f);
        let _ = std::fs::remove_file(&p);
        return Err("run_file");
    }
    Ok(p)
}

/// Where the run files are (not made).
pub fn run_files_dir(data: &Path) -> PathBuf {
    data.join(RUN_DIR[0]).join(RUN_DIR[1])
}

/// The run folder, made owner-only when missing.
pub fn run_dir(data: &Path) -> Result<PathBuf, &'static str> {
    let d = run_files_dir(data);
    std::fs::create_dir_all(&d).map_err(|_| "run_dir")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o700))
            .map_err(|_| "run_dir")?;
    }
    // andywin 11-29: run_dir came back now and then with no words; the log keeps which step
    // and what Windows said (HANDIN-hostwin4 r10)
    #[cfg(windows)]
    crate::platform::windows::restrict_dir(&d).map_err(|e| {
        tracing::warn!(step = "restrict_dir", error = %e, "run_dir");
        "run_dir"
    })?;
    Ok(d)
}

/// Write one run's two files in `dir`.
pub fn write_run(
    dir: &Path,
    os: Os,
    hop: Option<(&Target<'_>, &str)>,
    target: (&Target<'_>, &str),
) -> Result<RunFiles, &'static str> {
    let kh_text = known_hosts_text(hop.map(|h| (h.0.id, h.1)), (target.0.id, target.1))?;
    let known_hosts = write_new_private(dir, &random_name("kh")?, &kh_text)?;
    // from here on a failure removes what was written (the drop)
    let mut files = RunFiles {
        config: PathBuf::new(),
        known_hosts,
    };
    let text = config_text(os, hop.map(|h| h.0), target.0, &files.known_hosts)?;
    files.config = write_new_private(dir, &random_name("cf")?, &text)?;
    Ok(files)
}

/// Files a run left behind (aibd stopped mid-run): removed at start-up.
pub fn clear_stale(dir: &Path) -> usize {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut n = 0;
    for e in rd.flatten() {
        let name = e.file_name();
        let s = name.to_string_lossy();
        if (s.starts_with("kh-") || s.starts_with("cf-")) && std::fs::remove_file(e.path()).is_ok()
        {
            n += 1;
        }
    }
    n
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;

    const KEY: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIExampleExampleExampleExampleExampleExam";

    fn t<'a>(id: &'a str, ip: &str, user: &'a str, key: &'a Path) -> Target<'a> {
        Target {
            id,
            ip: ip.parse().unwrap(),
            port: 22,
            user,
            key,
        }
    }

    /// Every option `host_ssh::args` pins for a direct connection is written in both blocks
    /// (the jump's too), and the container's block jumps through the jump only.
    #[test]
    fn both_blocks_pin_what_a_direct_connection_pins() {
        // Path::is_absolute is this platform's rule: on Windows the same places get a drive
        // (andywin 030a5ffbf1: "/d/…" is relative there); the folder holds a blank like a
        // Mac's Application Support
        let r = |s: &str| PathBuf::from(format!("{}{s}", if cfg!(windows) { "C:" } else { "" }));
        let (key, kh) = (
            r("/Users/First Last/Application Support/AIB/trusted/partner_test_ed25519"),
            r("/Users/First Last/Application Support/AIB/run/hk/kh-01"),
        );
        let (key, kh) = (key.as_path(), kh.as_path());
        assert!(text_has_quoted(key, kh), "reason: blank_path_not_quoted");
        let hop = t("h_hop", "192.0.2.1", "aibhop", key);
        let box1 = t("h_box", "10.0.3.7", "partner", key);
        let text = config_text(Os::Mac, Some(&hop), &box1, kh).unwrap();
        let (a, b) = text.split_once(&format!("Host {TARGET}\n")).unwrap();
        let direct =
            crate::host_ssh::args(Os::Mac, &t("h-box", "10.0.3.7", "partner", key), kh, "true")
                .unwrap();
        for (i, w) in direct.iter().enumerate() {
            if i == 0 || direct[i - 1] != "-o" {
                continue;
            }
            let (k, v) = w.split_once('=').unwrap();
            if matches!(k, "HostKeyAlias" | "ProxyJump" | "ProxyCommand") {
                continue;
            }
            let line = format!("    {k} {v}\n");
            assert!(a.contains(&line), "reason: jump_block_misses {line}");
            assert!(b.contains(&line), "reason: target_block_misses {line}");
        }
        assert!(a.contains("    ProxyJump none\n") && a.contains("    ProxyCommand none\n"));
        // no jump: the container's block alone, reached straight, its key alone known
        let direct_text = config_text(Os::Mac, None, &box1, kh).unwrap();
        assert!(
            direct_text.starts_with(&format!("Host {TARGET}\n")) && !direct_text.contains(HOP),
            "reason: a_jump_without_one"
        );
        assert!(
            direct_text.contains("    ProxyJump none\n")
                && direct_text.contains("    ProxyCommand none\n")
        );
        assert_eq!(
            known_hosts_text(None, ("h_box", KEY)).unwrap(),
            format!("h-box {KEY}\n")
        );
        assert!(
            b.contains(&format!("    ProxyJump {HOP}\n")),
            "reason: target_not_through_the_jump"
        );
        assert!(
            !b.contains("ProxyCommand"),
            "reason: proxy_command_overrides_the_jump"
        );
        assert!(a.contains("    HostKeyAlias h-hop\n") && b.contains("    HostKeyAlias h-box\n"));
        assert!(a.contains("    User aibhop\n") && b.contains("    User partner\n"));
        // a value ssh would expand, or that would break the quotes, is refused
        let (q, p) = (r("/d/a\"b"), r("/d/%h"));
        for bad in [q.as_path(), Path::new("~/k"), p.as_path()] {
            assert!(
                config_text(
                    Os::Mac,
                    Some(&t("h_hop", "192.0.2.1", "aibhop", bad)),
                    &box1,
                    kh
                )
                .is_err(),
                "reason: key_path_written {bad:?}"
            );
        }
        assert!(
            config_text(
                Os::Mac,
                Some(&t("h_HOP", "192.0.2.1", "aibhop", key)),
                &box1,
                kh
            )
            .is_err(),
            "reason: alias_written"
        );
        let cf = r("/Users/First Last/Application Support/AIB/run/hk/cf-0123456789abcdef01234567");
        assert_eq!(
            argv(&cf, "uptime", None).unwrap(),
            [
                "-F",
                "cf-0123456789abcdef01234567",
                "-T",
                "-e",
                "none",
                "--",
                TARGET,
                "uptime"
            ]
        );
        assert!(argv(&cf, "", None).is_err());
        // only a run file's own name goes to -F: never a path, never another file
        for bad in [
            "/x/cf-01",
            "/x/kh-0123456789abcdef01234567",
            "/x/cf-0123456789ABCDEF01234567",
            "/x/cf-0123456789abcdef0123456 ",
            "/x/cf 0123456789abcdef01234567",
        ] {
            assert!(
                argv(&r(bad), "uptime", None).is_err(),
                "reason: config_name {bad:?}"
            );
        }
    }

    /// Both path lines of a block are written in double quotes.
    fn text_has_quoted(key: &Path, kh: &Path) -> bool {
        let box1 = t("h_box", "10.0.3.7", "partner", key);
        let text = config_text(Os::Mac, None, &box1, kh).unwrap();
        text.contains(&format!("    IdentityFile \"{}\"\n", key.display()))
            && text.contains(&format!("    UserKnownHostsFile \"{}\"\n", kh.display()))
    }

    /// 3e53b REVIEW-hostexec L3: aibd clears a stopped run's files at start-up, before it
    /// serves anything.
    #[test]
    fn aibd_clears_left_run_files_at_start_up() {
        let src = include_str!("server.rs");
        let call = "match crate::host_jump::clear_stale(&crate::host_jump::run_files_dir(&dirs.data_dir())) {";
        assert_eq!(src.matches(call).count(), 1, "reason: left_run_files_kept");
        assert!(
            src.find(call) < src.find("RevivePolicy::load"),
            "reason: cleared_after_start"
        );
    }

    /// The files are new, owner-only, hold what ssh reads, and go when the run ends; ssh reads
    /// both blocks back from this file alone (`ssh -G`, nothing connects).
    #[cfg(unix)]
    #[test]
    fn a_run_writes_private_files_ssh_reads_alone_and_removes_them() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        // Andy's Mac: the aibd folder is under "Application Support" (3e53b / ebab8 11-28)
        let data = d.path().join("Application Support").join("app.Ez2.AIB");
        let dir = run_dir(&data).unwrap();
        let key = data.join("partner test_ed25519");
        let hop = t("h_hop", "192.0.2.1", "aibhop", &key);
        let box1 = t("h_box", "10.0.3.7", "partner", &key);
        let files = write_run(&dir, Os::Mac, Some((&hop, KEY)), (&box1, KEY)).unwrap();
        for p in [&files.config, &files.known_hosts] {
            let mode = std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "reason: run_file_open {p:?}");
        }
        assert_eq!(
            std::fs::read_to_string(&files.known_hosts).unwrap(),
            format!("h-hop {KEY}\nh-box {KEY}\n")
        );
        if Path::new("/usr/bin/ssh").is_file() {
            let g = |host: &str| {
                let o = std::process::Command::new("/usr/bin/ssh")
                    .arg("-G")
                    .arg("-F")
                    .arg(&files.config)
                    .arg(host)
                    .env_clear()
                    .env("HOME", d.path())
                    .output()
                    .unwrap();
                String::from_utf8_lossy(&o.stdout).to_lowercase()
            };
            let (h, b) = (g(HOP), g(TARGET));
            for (out, ip, user, al) in [
                (&h, "192.0.2.1", "aibhop", "h-hop"),
                (&b, "10.0.3.7", "partner", "h-box"),
            ] {
                for want in [
                    format!("hostname {ip}\n"),
                    format!("user {user}\n"),
                    format!("hostkeyalias {al}\n"),
                    "forwardagent no\n".to_owned(),
                    "identityagent none\n".to_owned(),
                    "identitiesonly yes\n".to_owned(),
                    "batchmode yes\n".to_owned(),
                    "clearallforwardings yes\n".to_owned(),
                    // one path each, blank and all (unquoted, ssh refuses the key line)
                    format!("identityfile {}\n", key.display()).to_lowercase(),
                    format!("userknownhostsfile {}\n", files.known_hosts.display()).to_lowercase(),
                ] {
                    assert!(
                        out.contains(&want),
                        "reason: ssh_reads_other {want} in {out}"
                    );
                }
            }
            assert!(
                b.contains(&format!("proxyjump {HOP}\n")),
                "reason: target_not_through_the_jump"
            );
            assert!(!h.contains("proxyjump aib"), "reason: jump_jumps");
        }
        // a name that is there is never written over
        assert!(write_new_private(&dir, "cf-taken", "a").is_ok());
        assert!(
            write_new_private(&dir, "cf-taken", "b").is_err(),
            "reason: run_file_overwritten"
        );
        std::fs::remove_file(dir.join("cf-taken")).unwrap();
        // a file left by a stopped run is cleared; an unrelated one is kept
        std::fs::write(dir.join("kh-stale"), "x").unwrap();
        std::fs::write(dir.join("keep.txt"), "x").unwrap();
        let (c, k) = (files.config.clone(), files.known_hosts.clone());
        drop(files);
        assert!(!c.exists() && !k.exists(), "reason: run_files_kept");
        assert_eq!(clear_stale(&dir), 1);
        assert!(dir.join("keep.txt").exists());
    }

    /// GAP-hostmode-windows-c2f0b-1129 item 4(a) (DESIGN-hostmode §5 W5): Windows' own ssh.exe
    /// takes this run's file whole (every pinned option, `NUL`, both blocks, the jump) and
    /// reads both paths back, blanks and backslashes kept (`ssh -G`, nothing connects). The
    /// two files are the owner's alone.
    #[cfg(windows)]
    #[test]
    fn windows_ssh_reads_the_whole_run_file_alone() {
        let d = tempfile::tempdir().unwrap();
        let data = d.path().join("Application Support").join("app.Ez2.AIB");
        let dir = run_dir(&data).unwrap();
        let key = data.join("partner test_ed25519");
        let hop = t("h_hop", "192.0.2.1", "aibhop", &key);
        let box1 = t("h_box", "10.0.3.7", "partner", &key);
        let files = write_run(&dir, Os::Windows, Some((&hop, KEY)), (&box1, KEY)).unwrap();
        for p in [&files.config, &files.known_hosts] {
            assert!(
                crate::platform::windows::verify_owner_only(p).is_ok(),
                "reason: run_file_open {p:?}"
            );
        }
        let ssh = crate::host_ssh::system_ssh().expect("reason: ssh_missing");
        // as ssh.exe prints a path: compared in lower case, either slash
        let same = |s: &str| s.to_lowercase().replace('\\', "/");
        let g = |host: &str| {
            let o = crate::host_ssh::system_env(&mut std::process::Command::new(&ssh))
                .arg("-G")
                .arg("-F")
                .arg(&files.config)
                .arg(host)
                .stdin(std::process::Stdio::null())
                .output()
                .unwrap();
            assert!(
                o.status.success(),
                "reason: ssh_refuses_the_run_file {host} {}",
                String::from_utf8_lossy(&o.stderr)
            );
            same(&String::from_utf8_lossy(&o.stdout)).replace("\r\n", "\n")
        };
        let (h, b) = (g(HOP), g(TARGET));
        for (out, ip, user, al) in [
            (&h, "192.0.2.1", "aibhop", "h-hop"),
            (&b, "10.0.3.7", "partner", "h-box"),
        ] {
            for want in [
                format!("hostname {ip}\n"),
                format!("user {user}\n"),
                format!("hostkeyalias {al}\n"),
                "forwardagent no\n".to_owned(),
                "identityagent none\n".to_owned(),
                "identitiesonly yes\n".to_owned(),
                "batchmode yes\n".to_owned(),
                "clearallforwardings yes\n".to_owned(),
                // ssh -G prints this option as true / false (andywin 11-29), not yes / no
                "stricthostkeychecking true\n".to_owned(),
                "globalknownhostsfile nul\n".to_owned(),
                same(&format!("identityfile {}\n", key.display())),
                same(&format!(
                    "userknownhostsfile {}\n",
                    files.known_hosts.display()
                )),
            ] {
                assert!(
                    out.contains(&want),
                    "reason: ssh_reads_other {want} in {out}"
                );
            }
        }
        assert!(
            b.contains(&format!("proxyjump {}\n", HOP.to_lowercase())),
            "reason: target_not_through_the_jump {b}"
        );
        assert!(!h.contains("proxyjump aib"), "reason: jump_jumps");
    }

    /// A measurement inside the library's own test program (run with `-- --ignored --nocapture`):
    /// on andywin (87005d9e48) run_dir and the two key tests failed here with the error text
    /// swallowed, while the same steps passed in the integration test program. Every step with
    /// its own error: the run folder, a key made by the system's ssh-keygen, its access list
    /// before and after aibd narrows it.
    #[cfg(windows)]
    #[test]
    #[ignore = "a measurement for a Windows computer: prints, asserts nothing"]
    fn probe_the_run_folder_and_a_key_step_by_step() {
        use crate::platform::windows as w;
        let say = |s: String| {
            println!("LIBPROBE {s}");
            let _ = std::io::Write::flush(&mut std::io::stdout());
        };
        let e = |r: std::io::Result<()>| r.map_err(|x| format!("{:?}: {x}", x.kind()));
        say(format!("temp_dir = {:?}", std::env::temp_dir()));
        say(format!(
            "current_user = {:?}",
            w::current_user().map_err(|x| x.to_string())
        ));
        let d = tempfile::tempdir().unwrap();
        let data = d.path().join("Application Support").join("app.Ez2.AIB");
        let run = run_files_dir(&data);
        say(format!("run folder {}", run.display()));
        say(format!(
            "create_dir_all = {:?}",
            e(std::fs::create_dir_all(&run))
        ));
        say(format!(
            "entries before = {:?}",
            w::acl_entries(&run).map_err(|x| x.to_string())
        ));
        say(format!("restrict_dir = {:?}", e(w::restrict_dir(&run))));
        say(format!(
            "entries after = {:?}",
            w::acl_entries(&run).map_err(|x| x.to_string())
        ));
        say(format!("run_dir() = {:?}", run_dir(&data)));
        let keygen =
            aib_sys::sysdir::system_dir().map(|s| s.join("OpenSSH").join("ssh-keygen.exe"));
        say(format!("keygen = {keygen:?}"));
        let Some(keygen) = keygen else { return };
        let dir = data.join("trusted");
        say(format!(
            "create trusted = {:?}",
            e(std::fs::create_dir_all(&dir))
        ));
        let key = dir.join("probe_ed25519");
        let o = crate::host_ssh::system_env(&mut std::process::Command::new(&keygen))
            .args(["-q", "-t", "ed25519", "-N", "", "-C", "probe", "-f"])
            .arg(&key)
            .stdin(std::process::Stdio::null())
            .output();
        match o {
            Ok(o) => say(format!(
                "keygen rc={:?} out=[{}] err=[{}]",
                o.status.code(),
                String::from_utf8_lossy(&o.stdout).trim(),
                String::from_utf8_lossy(&o.stderr).trim()
            )),
            Err(x) => say(format!("keygen not started {:?}", x.kind())),
        }
        say(format!("key is a file = {}", key.is_file()));
        say(format!(
            "key entries before = {:?}",
            w::acl_entries(&key).map_err(|x| x.to_string())
        ));
        say(format!("restrict_file = {:?}", e(w::restrict_file(&key))));
        say(format!(
            "key entries after = {:?}",
            w::acl_entries(&key).map_err(|x| x.to_string())
        ));
        say(format!(
            "verify_owner_only = {:?}",
            e(w::verify_owner_only(&key))
        ));
        // the same three steps twenty times: on andywin they failed in some runs and passed in
        // others with no code changed; every failure with its own words
        let mut bad = 0u32;
        for i in 0..20u32 {
            let k = dir.join(format!("loop_{i}_ed25519"));
            let made = crate::host_ssh::system_env(&mut std::process::Command::new(&keygen))
                .args(["-q", "-t", "ed25519", "-N", "", "-C", "probe", "-f"])
                .arg(&k)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .map(|x| x.code());
            let r = e(w::restrict_file(&k));
            let v = e(w::verify_owner_only(&k));
            if !matches!(made, Ok(Some(0))) || r.is_err() || v.is_err() {
                bad += 1;
                say(format!(
                    "loop {i}: keygen={made:?} restrict={r:?} verify={v:?} entries={:?}",
                    w::acl_entries(&k).map_err(|x| x.to_string())
                ));
            }
        }
        say(format!("loop: {bad} of 20 not the owner's alone"));
    }

    /// ebab8 11-29 10:36 (Andy's first host_exec: rc 255, "Can't open user config file
    /// /Users/someone/Library/Application"): a real ssh, started the way host_exec starts it,
    /// in a run folder under "Application Support", through the jump. Nothing listens on the
    /// jump's port, so the run ends at the jump; what it says shows the jump's ssh read this
    /// run's file (its address and port are written nowhere else) and was not cut at the blank.
    #[cfg(unix)]
    #[test]
    fn the_jump_reads_the_run_file_from_a_folder_with_a_blank() {
        let ssh = Path::new("/usr/bin/ssh");
        if !ssh.is_file() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let data = d.path().join("Application Support").join("app.Ez2.AIB");
        let dir = run_dir(&data).unwrap();
        let key = data.join("partner test_ed25519");
        // port 1 on loopback: refused at once, no network, and never this machine's own sshd
        // (t() writes port 22; f163c REVIEW-hostjump: with 22 the test knocked on the local
        // sshd and never said "port 1")
        let mut hop = t("h_hop", "127.0.0.1", "aibhop", &key);
        hop.port = 1;
        let mut box1 = t("h_box", "127.0.0.2", "partner", &key);
        box1.port = 1;
        let files = write_run(&dir, Os::here(), Some((&hop, KEY)), (&box1, KEY)).unwrap();
        let args = argv(&files.config, "true", None).unwrap();
        assert!(
            !args[1].contains(' '),
            "reason: config_path_with_blank {args:?}"
        );
        let o = crate::host_exec::run_in(
            ssh,
            &args,
            files.dir(),
            30,
            &crate::host_exec::Stop::default(),
        );
        let err = String::from_utf8_lossy(&o.stderr);
        assert!(o.started, "reason: ssh_not_started");
        assert!(
            !err.contains("Can't open user config file"),
            "reason: config_path_cut {err}"
        );
        assert!(
            err.contains("127.0.0.1 port 1:"),
            "reason: jump_did_not_read_run_file {err}"
        );
    }
}
