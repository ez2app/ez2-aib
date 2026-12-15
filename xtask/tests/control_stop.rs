//! `knife-control` asked to stop half way (afb95, 18992 12-12): the real `aib-xtask` is started, a
//! control's command waits, the stop is sent. The file is as it was, no note is left, the command's
//! whole tree is gone, the next command never started, and nothing is called GREEN or RED.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const OWN: &str = "// the mark\nfn a() {}\n";
const CHANGED: &str = "// the mark (control)\nfn a() {}\n";

fn tree() -> tempfile::TempDir {
    let t = tempfile::tempdir().expect("tempdir");
    std::fs::write(t.path().join("a.rs"), OWN).expect("a.rs");
    t
}

/// The control of `a.rs` on `first`, then on a command that leaves a file `second`.
fn control(root: &Path, first: &[&str], second: &[&str]) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_aib-xtask"));
    c.current_dir(root)
        .args(["knife-control", "--name", "X0"])
        .args(["--mark", "a.rs", "// the mark"])
        .args(["--run", "test a=1", "--"])
        .args(first)
        .args(["--then", "--run", "test b=1", "--"])
        .args(second)
        .stdin(Stdio::null());
    c
}

#[allow(clippy::disallowed_methods)] // a test's own short wait
fn until(what: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(60);
    while !done() {
        assert!(Instant::now() < end, "never: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn note(root: &Path) -> PathBuf {
    root.join("target").join("aib-knife").join("restore")
}

fn text(root: &Path, name: &str) -> String {
    std::fs::read_to_string(root.join(name)).unwrap_or_default()
}

/// The tree as it is to be after a stop.
fn as_it_was(root: &Path) {
    assert_eq!(text(root, "a.rs"), OWN, "change_left_in");
    assert!(!note(root).exists(), "note_left");
    assert!(!root.join("second").exists(), "next_command_started");
}

#[cfg(unix)]
mod unix {
    use super::*;

    fn kill(how: &str, pid: &str) -> bool {
        Command::new("kill")
            .args([how, pid])
            .stderr(Stdio::null())
            .status()
            .expect("kill")
            .success()
    }

    /// It prints a passing line and exits 0 when it is asked to end; its own child does not
    /// listen, so the whole tree has to be ended.
    const WAITS: &str = r#"echo "test a ... ok"; trap "exit 0" TERM; (trap "" TERM; exec sleep 90) & echo $! > child; mv child pid; wait"#;

    /// What this test was started by ignores SIGINT (a shell's `&`), and so may all it starts:
    /// such a stop proves nothing here (18992 79358520d N3).
    fn int_is_ignored() -> bool {
        Command::new("sh")
            .args(["-c", "kill -INT $$; exit 7"])
            .status()
            .expect("sh")
            .code()
            == Some(7)
    }

    #[test]
    fn a_stop_puts_the_file_back_and_says_no_verdict() {
        for signal in ["-INT", "-TERM"] {
            if signal == "-INT" && int_is_ignored() {
                eprintln!("SKIP -INT: ignored by what started this test (a shell's &)");
                continue;
            }
            let t = tree();
            let second = ["sh", "-c", "echo > second; echo 'test b ... ok'"];
            let mut c = control(t.path(), &["sh", "-c", WAITS], &second)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .expect("aib-xtask");
            until("the command waits", || t.path().join("pid").exists());
            assert_eq!(text(t.path(), "a.rs"), CHANGED, "no_change_in");
            let pid = text(t.path(), "pid").trim().to_owned();
            assert!(kill("-0", &pid), "child_not_there {signal}");
            assert!(kill(signal, &c.id().to_string()), "not_sent {signal}");
            until("knife-control has ended", || {
                c.try_wait().expect("wait").is_some()
            });
            let out = c.wait_with_output().expect("output");
            let said = String::from_utf8_lossy(&out.stderr).into_owned();
            assert_eq!(out.status.code(), Some(2), "exit {signal}: {said}");
            assert!(said.contains("asked to stop"), "not_said {signal}: {said}");
            let verdict = String::from_utf8_lossy(&out.stdout).into_owned();
            assert!(!verdict.contains("KNIFE"), "verdict {signal}: {verdict}");
            as_it_was(t.path());
            until("the command's child is gone", || !kill("-0", &pid));
        }
    }
}

/// Ctrl-Break to the program's own group, as a console sends it.
#[cfg(windows)]
mod windows {
    use super::*;
    use aib_knife::job::Job;

    #[test]
    fn a_stop_puts_the_file_back_and_says_no_verdict() {
        let t = tree();
        let job = Job::new().expect("job");
        let first = "echo in> in.txt & ping -n 90 127.0.0.1 >nul";
        let second = ["cmd", "/C", "echo in> second"];
        let mut cmd = control(t.path(), &["cmd", "/C", first], &second);
        // files, not pipes: nothing here reads while the program waits
        let said = tempfile::tempdir().expect("said");
        let file = |name: &str| std::fs::File::create(said.path().join(name)).expect("said");
        cmd.stdout(file("out")).stderr(file("err"));
        let mut root = None;
        let mut c = job
            .spawn_recorded(&mut cmd, |m| {
                root = Some(m);
                Ok(())
            })
            .expect("aib-xtask");
        let root = root.expect("member");
        until("the command waits", || t.path().join("in.txt").exists());
        assert_eq!(text(t.path(), "a.rs"), CHANGED, "no_change_in");
        job.ctrl_break(root).expect("not_sent");
        until("knife-control has ended", || {
            c.try_wait().expect("wait").is_some()
        });
        let (out, err) = (text(said.path(), "out"), text(said.path(), "err"));
        assert_eq!(c.wait().expect("wait").code(), Some(2), "exit: {err}");
        assert!(err.contains("asked to stop"), "not_said: {err}");
        assert!(!out.contains("KNIFE"), "verdict: {out}");
        as_it_was(t.path());
        assert!(
            job.wait_empty(Duration::from_secs(10)).expect("job"),
            "the_commands_tree_runs_on"
        );
    }
}
