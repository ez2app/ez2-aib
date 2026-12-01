//! DESIGN-hostmode-3e53b-1123 §5 W4 (GAP-hostmode-windows-c2f0b-1129 item 1): on Windows a
//! stopped host run ends with everything it started. `child.kill()` alone ends ssh.exe only;
//! the second ssh a ProxyJump starts would keep its connection through the jump host after a
//! take-back. `host_exec::run` starts the run inside its own Job Object, so the stop ends the
//! whole tree.
//!
//! The program run here is this test binary again (`helper --exact role=...`): `mid` stands
//! for ssh.exe, `leaf` for the ssh it starts for the jump. The role is an argument, not a
//! variable: `run` clears the environment.
#![cfg(windows)]
#![allow(clippy::unwrap_used)] // test code: a panic is the failure report

use aib_sys::job::Process;
use aibd::host_exec::{run, stop_host, Registered};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const MID: &str = "role=mid=";
const LEAF: &str = "role=leaf=";
/// A helper left alone ends by itself after this long (a red run leaves nothing for good).
const PARK: Duration = Duration::from_secs(60);

fn helper_args(role: &str, dir: &Path) -> Vec<String> {
    vec![
        "helper".into(),
        "--exact".into(),
        "--nocapture".into(),
        "--test-threads".into(),
        "1".into(),
        format!("{role}{}", dir.display()),
    ]
}

/// The helper entry point; a no-op in a normal test run (no `role=` argument).
#[test]
#[allow(clippy::disallowed_methods)] // ADR 0005 named exception: a test helper parks in sleep
fn helper() {
    let Some(arg) = std::env::args().find(|a| a.starts_with("role=")) else {
        return;
    };
    if let Some(dir) = arg.strip_prefix(MID) {
        let dir = PathBuf::from(dir);
        // left running on purpose: it is the grandchild under test
        #[allow(clippy::zombie_processes)]
        let leaf = Command::new(std::env::current_exe().unwrap())
            .args(helper_args(LEAF, &dir))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        // written whole, then renamed: the reader never sees half a line
        let tmp = dir.join("pids.tmp");
        std::fs::write(&tmp, format!("{} {}", std::process::id(), leaf.id())).unwrap();
        std::fs::rename(&tmp, dir.join("pids")).unwrap();
    } else if arg.strip_prefix(LEAF).is_none() {
        return;
    }
    std::thread::sleep(PARK);
}

/// A take-back while the run is going: the program and the program it started are both gone
/// when `run` answers.
#[test]
fn a_stop_kills_the_whole_tree() {
    let d = tempfile::tempdir().unwrap();
    let reg = Registered::try_new("seat_w4").unwrap();
    reg.set_host("h_w4");
    let pids = d.path().join("pids");
    // a bounded wait: a tree that never shows is a red test, not a hung one
    let watcher = std::thread::spawn(move || {
        let until = Instant::now() + Duration::from_secs(30);
        let (mid, leaf) = loop {
            let read = std::fs::read_to_string(&pids).ok().and_then(|s| {
                let mut it = s.split_whitespace().map(str::parse::<u32>);
                Some((it.next()?.ok()?, it.next()?.ok()?))
            });
            if let Some(p) = read {
                break p;
            }
            if Instant::now() > until {
                return None;
            }
            std::thread::yield_now();
        };
        // the handles are opened while both run, so "gone" below is about these two processes
        let (mid, leaf) = (Process::open(mid).ok()?, Process::open(leaf).ok()?);
        if !matches!(mid.wait(Duration::ZERO), Ok(false))
            || !matches!(leaf.wait(Duration::ZERO), Ok(false))
        {
            return None;
        }
        Some((mid, leaf, stop_host("h_w4")))
    });
    let t0 = Instant::now();
    let exe = std::env::current_exe().unwrap();
    let o = run(&exe, &helper_args(MID, d.path()), 45, reg.stop());
    let (mid, leaf, stopped) = watcher
        .join()
        .unwrap()
        .expect("reason: tree_not_seen_running");
    assert_eq!(stopped, 1, "reason: run_not_registered");
    assert_eq!(o.stopped, Some("taken_back"), "reason: not_stopped");
    assert!(o.started);
    assert!(
        t0.elapsed() < Duration::from_secs(40),
        "reason: not_stopped"
    );
    let mid_gone = matches!(mid.wait(Duration::from_secs(5)), Ok(true));
    let leaf_gone = matches!(leaf.wait(Duration::from_secs(5)), Ok(true));
    if !leaf_gone {
        // a red run does not leave the helper behind
        if let Ok(p) = Process::open_terminable(leaf.pid()) {
            let _ = p.terminate(1);
        }
    }
    assert!(mid_gone, "reason: stopped_run_left_running");
    assert!(leaf_gone, "reason: jump_child_left_running");
}

/// `run` gives the program `ProgramData` and `SystemRoot` and nothing else
/// ([`aibd::host_ssh::system_env`]). Windows' own ssh.exe, started that way inside the run's
/// Job, opens a connection: to a port nobody listens on, it says the connection was refused.
/// Without `ProgramData` it ends at once and says nothing; without `SystemRoot` it cannot
/// resolve even 127.0.0.1 (andywin 11-29, the probe below): knives HW2 and HW5 put each back.
#[test]
fn the_system_ssh_reaches_the_network_with_the_two_names_it_needs() {
    let ssh = aibd::host_ssh::system_ssh().expect("reason: ssh_missing");
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let args: Vec<String> = [
        "-F",
        "none",
        "-T",
        "-o",
        "BatchMode=yes",
        "-o",
        "ConnectTimeout=5",
        "-o",
        "IdentityAgent=none",
        "-o",
        "ForwardAgent=no",
        "-o",
        "ClearAllForwardings=yes",
        "-o",
        "StrictHostKeyChecking=yes",
        "-o",
        "UserKnownHostsFile=NUL",
        "-o",
        "GlobalKnownHostsFile=NUL",
        "-p",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .chain([port.to_string(), "nobody@127.0.0.1".into(), "true".into()])
    .collect();
    let reg = Registered::try_new("seat_w5").unwrap();
    let o = run(&ssh, &args, 30, reg.stop());
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(
        o.started && o.stopped.is_none(),
        "reason: ssh_not_run {err}"
    );
    assert_eq!(o.rc, Some(255), "reason: ssh_not_run {err}");
    assert!(
        // as Windows' ssh says it ("banner exchange: Connection to UNKNOWN port -1: Connection
        // refused", andywin 11-29), not the Unix wording with the port in it
        err.contains("Connection refused"),
        "reason: ssh_has_no_network rc={:?} {err}",
        o.rc
    );
}

/// A measurement, not a check (run with `-- --ignored --nocapture`): which names of the
/// environment Windows' own ssh.exe and ssh-keygen.exe need. andywin 11-29: with nothing, and
/// with `SystemRoot` alone, both end at once and print nothing. Each row starts the program
/// with one set of names (values copied from this process, for the measurement only) and prints
/// its exit code and the first lines it said: `none`, each name alone, the usual system names
/// together, all the candidates, all but one, and the whole environment.
#[test]
#[ignore = "a measurement for a Windows computer: prints a table, asserts nothing"]
#[allow(clippy::disallowed_methods)] // ADR 0005 named exception: a test's own bounded wait
fn probe_which_environment_the_system_ssh_needs() {
    const NAMES: [&str; 14] = [
        "SystemRoot",
        "SystemDrive",
        "WINDIR",
        "ProgramData",
        "ALLUSERSPROFILE",
        "USERPROFILE",
        "HOMEDRIVE",
        "HOMEPATH",
        "USERNAME",
        "USERDOMAIN",
        "APPDATA",
        "LOCALAPPDATA",
        "TEMP",
        "PATH",
    ];
    let ssh = aibd::host_ssh::system_ssh().expect("reason: ssh_missing");
    let keygen = ssh.with_file_name("ssh-keygen.exe");
    let d = tempfile::tempdir().unwrap();
    let mut n = 0u32;
    let mut row = |label: &str, names: Option<&[&str]>| {
        n += 1;
        let key = d.path().join(format!("k{n}"));
        let runs: [(&str, &Path, Vec<String>); 3] = [
            (
                "ssh -G",
                ssh.as_path(),
                vec![
                    "-G".into(),
                    "-F".into(),
                    "none".into(),
                    "probe.invalid".into(),
                ],
            ),
            (
                "ssh -p 1",
                ssh.as_path(),
                [
                    "-F",
                    "none",
                    "-T",
                    "-o",
                    "BatchMode=yes",
                    "-o",
                    "ConnectTimeout=5",
                    "-o",
                    "UserKnownHostsFile=NUL",
                    "-o",
                    "GlobalKnownHostsFile=NUL",
                    "-p",
                    "1",
                    "nobody@127.0.0.1",
                    "true",
                ]
                .iter()
                .map(|s| (*s).to_owned())
                .collect(),
            ),
            (
                "ssh-keygen",
                keygen.as_path(),
                vec![
                    "-q".into(),
                    "-t".into(),
                    "ed25519".into(),
                    "-N".into(),
                    String::new(),
                    "-C".into(),
                    "probe".into(),
                    "-f".into(),
                    key.display().to_string(),
                ],
            ),
        ];
        for (what, prog, args) in runs {
            // each child's output goes to files (no pipe a stuck child keeps open) and each
            // child has 15 s: on andywin two ssh.exe never ended and held the whole run
            let (out_f, err_f) = (
                d.path().join(format!("o{n}")),
                d.path().join(format!("e{n}")),
            );
            let mut c = Command::new(prog);
            c.args(&args)
                .stdin(Stdio::null())
                .stdout(std::fs::File::create(&out_f).unwrap())
                .stderr(std::fs::File::create(&err_f).unwrap());
            if let Some(names) = names {
                c.env_clear();
                for k in names {
                    if let Some(v) = std::env::var_os(k) {
                        c.env(k, v);
                    }
                }
            }
            let line = match c.spawn() {
                Ok(mut child) => {
                    let until = Instant::now() + Duration::from_secs(15);
                    let ended = loop {
                        match child.try_wait() {
                            Ok(Some(st)) => break format!("rc={:?}", st.code()),
                            Ok(None) if Instant::now() > until => {
                                let _ = child.kill();
                                let _ = child.wait();
                                break "TIMED-OUT-15s (killed by the probe)".to_owned();
                            }
                            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
                            Err(e) => break format!("wait failed: {:?}", e.kind()),
                        }
                    };
                    let said = |p: &Path| {
                        String::from_utf8_lossy(&std::fs::read(p).unwrap_or_default())
                            .lines()
                            .take(2)
                            .collect::<Vec<_>>()
                            .join(" / ")
                            .chars()
                            .take(160)
                            .collect::<String>()
                    };
                    format!("{ended} out=[{}] err=[{}]", said(&out_f), said(&err_f))
                }
                Err(e) => format!("not started: {:?}", e.kind()),
            };
            println!("PROBE {label:<28} | {what:<10} | {line}");
            let _ = std::io::Write::flush(&mut std::io::stdout());
        }
    };
    println!(
        "PROBE names set in this process: {:?}",
        NAMES
            .iter()
            .filter(|k| std::env::var_os(**k).is_some())
            .collect::<Vec<_>>()
    );
    row("none", Some(&[][..]));
    for k in NAMES {
        row(&format!("only {k}"), Some(&[k][..]));
    }
    row("SystemRoot+SystemDrive+WINDIR", Some(&NAMES[..3]));
    row(
        "ProgramData+SystemRoot",
        Some(&["ProgramData", "SystemRoot"][..]),
    );
    row("all 14", Some(&NAMES[..]));
    for k in NAMES {
        let rest: Vec<&str> = NAMES.iter().copied().filter(|x| *x != k).collect();
        row(&format!("all but {k}"), Some(rest.as_slice()));
    }
    row("whole environment", None);
}

/// A measurement, not a check (run with `-- --ignored --nocapture`): why a folder or a key just
/// made is not "the owner's alone" on this computer. andywin 11-29 (87005d9e48): run_dir and
/// the two key tests ended with run_dir / key_unsafe, and the code keeps no error text. Prints
/// who the OS says we are, the access list before, every icacls step with its exit code and
/// words, the access list after, and what aibd's own restrict / verify answer.
#[test]
#[ignore = "a measurement for a Windows computer: prints, asserts nothing"]
fn probe_why_a_new_folder_or_key_is_not_the_owners_alone() {
    use aibd::platform::windows as w;
    let say = |s: String| {
        println!("ACLPROBE {s}");
        let _ = std::io::Write::flush(&mut std::io::stdout());
    };
    let icacls = w::acl_entries_tool();
    let show = |what: &str, p: &Path, args: &[&str]| {
        let o = Command::new(&icacls).arg(p).args(args).output();
        match o {
            Ok(o) => say(format!(
                "{what}: icacls {args:?} rc={:?} out=[{}] err=[{}]",
                o.status.code(),
                String::from_utf8_lossy(&o.stdout)
                    .trim()
                    .replace('\n', " / ")
                    .replace('\r', ""),
                String::from_utf8_lossy(&o.stderr)
                    .trim()
                    .replace('\n', " / ")
                    .replace('\r', "")
            )),
            Err(e) => say(format!("{what}: icacls not started {:?}", e.kind())),
        }
    };
    say(format!(
        "TEMP={:?} TMP={:?} USERNAME={:?}",
        std::env::var_os("TEMP"),
        std::env::var_os("TMP"),
        std::env::var_os("USERNAME")
    ));
    say(format!(
        "current_user = {:?}",
        w::current_user().map_err(|e| e.to_string())
    ));
    let d = tempfile::tempdir().unwrap();
    for (kind, p) in [
        ("dir", d.path().join("Application Support").join("run dir")),
        (
            "file",
            d.path().join("Application Support").join("key file"),
        ),
    ] {
        if kind == "dir" {
            std::fs::create_dir_all(&p).unwrap();
        } else {
            std::fs::write(&p, b"x").unwrap();
        }
        say(format!("{kind}: path {}", p.display()));
        show(&format!("{kind} before"), &p, &[]);
        say(format!(
            "{kind}: entries before = {:?}",
            w::acl_entries(&p).map_err(|e| e.to_string())
        ));
        let r = if kind == "dir" {
            w::restrict_dir(&p)
        } else {
            w::restrict_file(&p)
        };
        say(format!(
            "{kind}: aibd restrict = {:?}",
            r.map_err(|e| e.to_string())
        ));
        show(&format!("{kind} after"), &p, &[]);
        say(format!(
            "{kind}: entries after = {:?}",
            w::acl_entries(&p).map_err(|e| e.to_string())
        ));
        say(format!(
            "{kind}: aibd verify_owner_only = {:?}",
            w::verify_owner_only(&p).map_err(|e| e.to_string())
        ));
    }
}
