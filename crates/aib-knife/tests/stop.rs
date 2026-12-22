//! Asked to stop with a knife in the tree (afb95 12-12 M2): the real `aib-knife` is started, its
//! knife's command waits, the stop is sent. The file is as it was, no note is left, the whole tree
//! of the command is gone and the exit is not 0. The same for one knife from the command line
//! (`aib-knife scripts/knife.py ...`).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const OWN: &str = "one\ntwo\n";

/// A tree with one file and a knife file whose command is green on the file as it is, and else
/// says it is there and waits.
fn tree(command: &str) -> tempfile::TempDir {
    let t = tempfile::tempdir().expect("tempdir");
    std::fs::write(t.path().join("f.txt"), OWN).expect("f.txt");
    let sh = format!(
        "set -eu\npython3 -I scripts/knife.py f.txt 'one' 'KNIFE' --expect-fail t -- {command}\n"
    );
    std::fs::write(t.path().join("k.sh"), sh).expect("k.sh");
    t
}

/// The words of `command` (its last one in single quotes) as a knife of its own on the tree of
/// [`tree`].
fn one_knife(command: &str) -> Vec<String> {
    let (shell, line) = command.split_once(" '").expect("a quoted word");
    let line = line.strip_suffix('\'').expect("quoted to the end");
    let knife = "scripts/knife.py f.txt one KNIFE --expect-fail t --";
    let words = knife.split(' ').chain(shell.split(' ')).chain([line]);
    words.map(str::to_owned).collect()
}

/// The two ways a knife is run in the caller's tree.
fn both_ways(command: &str) -> [Vec<String>; 2] {
    [
        ["--in-place", "k.sh"].map(str::to_owned).to_vec(),
        one_knife(command),
    ]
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

#[cfg(unix)]
mod unix {
    use super::*;
    use std::process::{Command, Stdio};

    fn kill(how: &str, pid: &str) -> bool {
        Command::new("kill")
            .args([how, pid])
            .stderr(Stdio::null())
            .status()
            .expect("kill")
            .success()
    }

    /// The command puts something away when it is asked to end, as a control does; its own child
    /// does not listen, so the whole tree has to be ended.
    const WAITS: &str = r#"sh -c 'grep -q one f.txt && exit 0; trap "echo > ended; exit 1" TERM; (trap "" TERM; exec sleep 300) & echo $! > child; mv child pid; wait'"#;

    fn started(root: &Path) -> std::process::Child {
        started_as(root, &["--in-place", "k.sh"].map(str::to_owned))
    }

    fn started_as(root: &Path, args: &[String]) -> std::process::Child {
        let c = Command::new(env!("CARGO_BIN_EXE_aib-knife"))
            .current_dir(root)
            .args(args)
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("aib-knife");
        until("the knife is in", || root.join("pid").exists());
        assert_eq!(text(root, "f.txt"), "KNIFE\ntwo\n", "no_knife_in");
        c
    }

    /// What this test was started by ignores SIGHUP (`nohup`), and so does all it starts:
    /// aib-knife leaves that as it is ([`aib_sys::stop`]), there is no stop to wait for.
    fn hup_is_ignored() -> bool {
        Command::new("sh")
            .args(["-c", "kill -HUP $$; exit 7"])
            .status()
            .expect("sh")
            .code()
            == Some(7)
    }

    #[test]
    fn a_stop_puts_the_file_back_and_ends_the_tree() {
        for signal in ["-INT", "-TERM", "-HUP"] {
            if signal == "-HUP" && hup_is_ignored() {
                eprintln!("SKIP -HUP: ignored by what started this test (nohup)");
                continue;
            }
            for args in both_ways(WAITS) {
                let t = tree(WAITS);
                let mut c = started_as(t.path(), &args);
                let pid = text(t.path(), "pid").trim().to_owned();
                assert!(kill("-0", &pid), "child_not_there {signal}");
                assert!(kill(signal, &c.id().to_string()), "not_sent {signal}");
                // what does not listen would hold its output open for 300 s
                until("aib-knife has ended", || {
                    c.try_wait().expect("wait").is_some()
                });
                let out = c.wait_with_output().expect("output");
                let said = String::from_utf8_lossy(&out.stderr).into_owned();
                assert_eq!(out.status.code(), Some(2), "exit {signal}: {said}");
                assert!(said.contains("asked to stop"), "not_said {signal}: {said}");
                assert!(t.path().join("ended").exists(), "no_time_to_end {signal}");
                assert_eq!(text(t.path(), "f.txt"), OWN, "knife_left_in {signal}");
                assert!(!note(t.path()).exists(), "note_left {signal}");
                until("the command's child is gone", || !kill("-0", &pid));
            }
        }
    }

    /// afb95 12-12 5330ea214e L1: the command has ended, and a child in a group of its own holds
    /// its output open. A stop is still heard.
    #[allow(clippy::disallowed_methods)] // a test's own short wait
    #[test]
    fn a_stop_is_heard_while_a_left_child_holds_the_output() {
        let t = tree(
            "bash -c 'grep -q one f.txt && exit 0; set -m; sleep 90 & echo $! > child; mv child pid; exit 1'",
        );
        let mut c = started(t.path());
        let pid = text(t.path(), "pid").trim().to_owned();
        // the command itself ends right after its word; the program is at the output then
        std::thread::sleep(Duration::from_secs(1));
        let t0 = Instant::now();
        assert!(kill("-INT", &c.id().to_string()), "not_sent");
        until("aib-knife has ended", || {
            c.try_wait().expect("wait").is_some()
        });
        kill("-KILL", &pid);
        assert!(t0.elapsed() < Duration::from_secs(30), "stop_not_heard");
        assert_eq!(c.wait().expect("wait").code(), Some(2), "exit");
        assert_eq!(text(t.path(), "f.txt"), OWN, "knife_left_in");
        assert!(!note(t.path()).exists(), "note_left");
    }

    /// DESIGN-knife-count r3: the count is there once the run has ended, and never of one that was
    /// stopped.
    #[test]
    fn a_count_is_left_only_by_a_run_that_ended() {
        let bites =
            "sh -c 'grep -q one f.txt && exit 0; ls out/* > seen; echo \"test t ... FAILED\"; exit 1'";
        for (command, stops, code) in [(bites, false, 0), (WAITS, true, 2)] {
            let (t, out) = (tree(command), tempfile::tempdir().expect("out"));
            let at = out.path().join("count");
            std::os::unix::fs::symlink(out.path(), t.path().join("out")).expect("link");
            let mut c = Command::new(env!("CARGO_BIN_EXE_aib-knife"))
                .current_dir(t.path())
                .args(["--in-place", "--count-file"])
                .arg(&at)
                .arg("k.sh")
                .stdout(Stdio::null())
                .spawn()
                .expect("aib-knife");
            if stops {
                until("the knife is in", || t.path().join("pid").exists());
                assert!(kill("-TERM", &c.id().to_string()), "not_sent");
            }
            assert_eq!(c.wait().expect("wait").code(), Some(code), "exit");
            assert_eq!(text(t.path(), "f.txt"), OWN, "knife_left_in");
            assert_eq!(text(t.path(), "seen"), "", "reason: before_the_end");
            let want = if stops {
                ""
            } else {
                "aib-knife count 1\tk.sh\t1\t1\t0\there\n"
            };
            assert_eq!(text(out.path(), "count"), want, "reason: stopped={stops}");
            assert_eq!(at.exists(), !stops, "reason: file stopped={stops}");
        }
    }

    /// aeb5c 12-12 L4: a command runs under 022 whatever `aib-knife` was started under.
    #[test]
    fn a_knifes_command_runs_under_umask_022() {
        let t = tree("sh -c 'umask > mask; grep -q one f.txt'");
        let o = Command::new("sh")
            .current_dir(t.path())
            .args(["-c", "umask 077; exec \"$0\" --in-place k.sh"])
            .arg(env!("CARGO_BIN_EXE_aib-knife"))
            .output()
            .expect("aib-knife");
        let mask = text(t.path(), "mask");
        assert_eq!(mask.trim().trim_start_matches('0'), "22", "{o:?}");
    }

    /// A hard kill leaves the knife and the note; `--restore` alone puts the file back.
    #[test]
    fn a_hard_kill_is_put_back_by_restore_alone() {
        let t = tree(WAITS);
        let mut c = started(t.path());
        let pid = text(t.path(), "pid").trim().to_owned();
        assert!(kill("-KILL", &c.id().to_string()), "not_sent");
        c.wait().expect("wait");
        assert!(note(t.path()).exists(), "no_note");
        let o = Command::new(env!("CARGO_BIN_EXE_aib-knife"))
            .current_dir(t.path())
            .arg("--restore")
            .output()
            .expect("restore");
        kill("-KILL", &pid);
        assert_eq!(o.status.code(), Some(0), "{o:?}");
        assert!(String::from_utf8_lossy(&o.stdout).contains("RESTORED f.txt"));
        assert_eq!(text(t.path(), "f.txt"), OWN, "knife_left_in");
        assert!(!note(t.path()).exists(), "note_left");
    }
}

/// Ctrl-Break to the program's own group, as a console sends it. The closed window (the same
/// handler, its other branch) is tried by hand on a real machine.
#[cfg(windows)]
mod windows {
    use super::*;
    use aib_sys::job::Job;
    use aib_sys::job::Member;
    use std::process::{Child, Command, Stdio};

    const WAITS: &str = "cmd /C 'findstr one f.txt >nul && exit 0 || (echo in> in.txt & ping -n 300 127.0.0.1 >nul)'";

    /// `aib-knife` in a Job of ours, its knife in and its command waiting.
    fn started(root_dir: &Path, job: &Job, args: &[String]) -> (Child, Member) {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_aib-knife"));
        cmd.current_dir(root_dir)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut root = None;
        let c = job
            .spawn_recorded(&mut cmd, |m| {
                root = Some(m);
                Ok(())
            })
            .expect("aib-knife");
        let root = root.expect("member");
        until("the knife is in", || root_dir.join("in.txt").exists());
        assert_eq!(text(root_dir, "f.txt"), "KNIFE\ntwo\n", "no_knife_in");
        (c, root)
    }

    #[test]
    fn a_stop_puts_the_file_back_and_ends_the_tree() {
        for args in both_ways(WAITS) {
            let t = tree(WAITS);
            let job = Job::new().expect("job");
            let (mut c, root) = started(t.path(), &job, &args);
            job.ctrl_break(root).expect("not_sent");
            until("aib-knife has ended", || {
                c.try_wait().expect("wait").is_some()
            });
            let code = c.wait().expect("wait").code();
            assert_eq!(code, Some(2), "exit");
            assert_eq!(text(t.path(), "f.txt"), OWN, "knife_left_in");
            assert!(!note(t.path()).exists(), "note_left");
            assert!(
                job.wait_empty(Duration::from_secs(10)).expect("job"),
                "the_commands_tree_runs_on"
            );
        }
    }

    /// Ended from outside (Task Manager's End task): the knife and the note stay, the command's
    /// tree goes with the program, and `--restore` alone puts the file back.
    #[test]
    fn a_hard_kill_is_put_back_by_restore_alone() {
        let t = tree(WAITS);
        let job = Job::new().expect("job");
        let args = ["--in-place", "k.sh"].map(str::to_owned);
        let (mut c, _) = started(t.path(), &job, &args);
        c.kill().expect("not_sent");
        c.wait().expect("wait");
        assert!(note(t.path()).exists(), "no_note");
        assert_eq!(text(t.path(), "f.txt"), "KNIFE\ntwo\n", "not_killed_hard");
        assert!(
            job.wait_empty(Duration::from_secs(10)).expect("job"),
            "the_commands_tree_runs_on"
        );
        let o = Command::new(env!("CARGO_BIN_EXE_aib-knife"))
            .current_dir(t.path())
            .arg("--restore")
            .output()
            .expect("restore");
        assert_eq!(o.status.code(), Some(0), "{o:?}");
        assert!(String::from_utf8_lossy(&o.stdout).contains("RESTORED f.txt"));
        assert_eq!(text(t.path(), "f.txt"), OWN, "knife_left_in");
        assert!(!note(t.path()).exists(), "note_left");
    }
}
