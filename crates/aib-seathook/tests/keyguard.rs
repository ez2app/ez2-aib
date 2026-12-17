// SPDX-License-Identifier: Apache-2.0
//! keyguard on the real programs (DESIGN-r45-keyguard-001c4-1217 §5): a fake home with keys made
//! here, a settings file naming one of them as Andy's, the real `ssh -G` (never a connection: the
//! "real ssh" behind the stand-in is a script that runs `/usr/bin/ssh -G` and only prints anything
//! else). Unix only; on Windows: not_yet_windows_verified.
#![cfg(unix)]
#![allow(clippy::unwrap_used)] // test code: a panic is the failure report

use std::io::Write;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_aib-seathook");

struct Home {
    _t: tempfile::TempDir,
    root: PathBuf,
}

fn keygen(path: &Path) {
    let st = Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-C", "t", "-f"])
        .arg(path)
        .status()
        .unwrap();
    assert!(st.success(), "ssh-keygen");
}

fn fp_by_keygen(pubf: &Path) -> String {
    let o = Command::new("ssh-keygen")
        .arg("-lf")
        .arg(pubf)
        .output()
        .unwrap();
    String::from_utf8_lossy(&o.stdout)
        .split_whitespace()
        .nth(1)
        .unwrap()
        .to_owned()
}

fn home() -> Home {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().canonicalize().unwrap();
    let k = root.join("k");
    std::fs::create_dir_all(&k).unwrap();
    keygen(&k.join("andy"));
    keygen(&k.join("seat"));
    let cfg = format!(
        "Host andymini\n  HostName 100.64.0.1\n  IdentityFile {k}/andy\n\nHost pro13-seat\n  HostName 100.64.0.2\n  IdentityFile {k}/seat\n  IdentitiesOnly yes\n\nHost bare\n  HostName 100.64.0.2\n  IdentitiesOnly yes\n\nHost jump\n  HostName 100.64.0.2\n  IdentityFile {k}/seat\n  IdentitiesOnly yes\n  ProxyJump andymini\n",
        k = k.display()
    );
    std::fs::write(root.join("ssh_config"), cfg).unwrap();
    let state = root.join(".ez2-aib");
    std::fs::create_dir_all(&state).unwrap();
    let andy = fp_by_keygen(&k.join("andy.pub"));
    std::fs::write(
        state.join("keyguard.toml"),
        format!(
            "test_host = \"100.64.0.2\"\ntest_host = \"100.64.0.1\"\nlog_only = \"github.com\"\nandy_key = \"{andy}\"\nrename = \"andymini -> andymini-seat\"\n"
        ),
    )
    .unwrap();
    // the stand-in folder and a "real" ssh that only resolves
    let sd = state.join("keyguard").join("bin");
    std::fs::create_dir_all(&sd).unwrap();
    symlink(BIN, sd.join("ssh")).unwrap();
    let real = root.join("real");
    std::fs::create_dir_all(&real).unwrap();
    let fake = real.join("ssh");
    std::fs::write(
        &fake,
        "#!/bin/sh\n[ \"$1\" = -G ] && exec /usr/bin/ssh \"$@\"\necho \"REAL $*\"\n",
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    Home { _t: t, root }
}

impl Home {
    fn path(&self) -> String {
        format!(
            "{}:{}:/usr/bin:/bin",
            self.root.join(".ez2-aib/keyguard/bin").display(),
            self.root.join("real").display()
        )
    }
    fn cmd(&self, prog: &str) -> Command {
        let mut c = Command::new(prog);
        c.env_clear()
            .env("HOME", &self.root)
            .env("PATH", self.path())
            .env("AIB_SEATHOOK_HOME", self.root.join(".ez2-aib"))
            .env("AIB_SEAT_CODE", "test1");
        c
    }
    fn hook(&self, command: &str) -> Output {
        let mut c = self.cmd(BIN);
        c.arg("keyguard")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut ch = c.spawn().unwrap();
        let input = serde_json::json!({"tool_name": "Bash", "tool_input": {"command": command}});
        ch.stdin
            .take()
            .unwrap()
            .write_all(input.to_string().as_bytes())
            .unwrap();
        ch.wait_with_output().unwrap()
    }
    fn standin(&self, args: &[&str]) -> Output {
        self.cmd(
            self.root
                .join(".ez2-aib/keyguard/bin/ssh")
                .to_str()
                .unwrap(),
        )
        .args(args)
        .output()
        .unwrap()
    }
    fn f(&self) -> String {
        self.root.join("ssh_config").display().to_string()
    }
    fn events(&self) -> String {
        std::fs::read_to_string(self.root.join(".ez2-aib/seathook/events.jsonl"))
            .unwrap_or_default()
    }
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn fingerprints_match_ssh_keygen() {
    let h = home();
    let pubf = h.root.join("k/andy.pub");
    let line = std::fs::read_to_string(&pubf).unwrap();
    assert_eq!(
        aib_seathook::keyguard::fingerprint_of_pub(&line).unwrap(),
        fp_by_keygen(&pubf),
        "reason: fp_differs"
    );
}

#[test]
fn layer_a_on_the_real_ssh_g() {
    let h = home();
    let f = h.f();
    let o = h.hook(&format!("ssh -F {f} andymini uptime"));
    assert_eq!(o.status.code(), Some(2), "k1: {}", err(&o));
    assert!(err(&o).contains("andymini-seat"), "k1_hint: {}", err(&o));
    let o = h.hook(&format!(
        "ssh -F {f} -i {}/k/andy pro13-seat uptime",
        h.root.display()
    ));
    assert_eq!(o.status.code(), Some(2), "k2: {}", err(&o));
    let o = h.hook(&format!("ssh -F {f} 100.64.9.9 uptime"));
    assert_eq!(o.status.code(), Some(2), "k3: {}", err(&o));
    let o = h.hook(&format!("ssh -F {f} pro13-seat uptime"));
    assert_eq!(o.status.code(), Some(0), "k4: {}", err(&o));
    let o = h.hook(&format!("ssh -F {f} jump uptime"));
    assert_eq!(o.status.code(), Some(2), "k11: {}", err(&o));
    let o = h.hook(&format!("ssh -F {f} -o ProxyCommand=nc pro13-seat uptime"));
    assert_eq!(o.status.code(), Some(2), "k11_o: {}", err(&o));
    let o = h.hook("grep -n ssh notes.txt");
    assert_eq!(o.status.code(), Some(0), "k15");
    let ev = h.events();
    assert!(
        ev.contains("\"result\":\"block\"") && ev.contains("\"result\":\"pass\""),
        "events: {ev}"
    );
    assert!(!ev.contains("ProxyCommand=nc"), "l3_masked: {ev}");
}

#[test]
fn default_keys_and_a_key_with_no_pub() {
    let h = home();
    let f = h.f();
    // K13: no IdentityFile ⇒ ssh -G lists the default keys; ~/.ssh/id_ed25519 here is Andy's
    let dot = h.root.join(".ssh");
    std::fs::create_dir_all(&dot).unwrap();
    std::fs::copy(h.root.join("k/andy"), dot.join("id_ed25519")).unwrap();
    std::fs::set_permissions(
        dot.join("id_ed25519"),
        std::fs::Permissions::from_mode(0o600),
    )
    .unwrap();
    let o = h.hook(&format!("ssh -F {f} bare uptime"));
    assert_eq!(
        o.status.code(),
        Some(2),
        "k13+k14 (no .pub, -y): {}",
        err(&o)
    );
}

#[test]
fn layer_b_refuses_in_a_script_and_runs_the_real_one_otherwise() {
    let h = home();
    let f = h.f();
    let o = h.standin(&["-F", &f, "andymini", "true"]);
    assert_eq!(o.status.code(), Some(255), "k8: {}", err(&o));
    assert!(
        !String::from_utf8_lossy(&o.stdout).contains("REAL"),
        "k8_not_run"
    );
    let o = h.standin(&["-F", &f, "pro13-seat", "true"]);
    assert_eq!(o.status.code(), Some(0), "k4_b: {}", err(&o));
    assert!(
        String::from_utf8_lossy(&o.stdout).contains("REAL -F"),
        "k4_b_real_run: {}",
        String::from_utf8_lossy(&o.stdout)
    );
    // K10: no settings ⇒ refused, and said
    std::fs::remove_file(h.root.join(".ez2-aib/keyguard.toml")).unwrap();
    let o = h.standin(&["-F", &f, "pro13-seat", "true"]);
    assert_eq!(o.status.code(), Some(255), "k10");
    assert!(err(&o).contains("keyguard.toml"), "k10_said: {}", err(&o));
}

#[test]
fn layer_b_with_no_real_program_is_refused() {
    let h = home();
    let f = h.f();
    // K16: PATH is only the stand-in folder (twice, and through a link): no real ssh, no loop
    let link = h.root.join("kglink");
    symlink(h.root.join(".ez2-aib/keyguard/bin"), &link).unwrap();
    let o = Command::new(h.root.join(".ez2-aib/keyguard/bin/ssh"))
        .env_clear()
        .env("HOME", &h.root)
        .env("AIB_SEATHOOK_HOME", h.root.join(".ez2-aib"))
        .env(
            "PATH",
            format!(
                "{}:{}:{}",
                h.root.join(".ez2-aib/keyguard/bin").display(),
                link.display(),
                h.root.join(".ez2-aib/keyguard/bin").display()
            ),
        )
        .args(["-F", &f, "pro13-seat", "true"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(255), "k16: {}", err(&o));
}
