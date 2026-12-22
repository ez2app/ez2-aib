//! One program as a filter: bytes in on stdin, an answer out on stdout, inside one time limit and
//! one size limit, and nothing of it left running (the time-saving plugins,
//! DESIGN-four-plugins-delta-1222-r3 §2, §5; ADR 0004: OS process calls stay in `aib-sys`).
//!
//! [`crate::run_group::run_with_timeout`] is for a command whose words a person reads: no stdin,
//! stdout and stderr in one text, cut at its cap without a word. An answer another program reads
//! needs the opposite of each:
//! - the input is written on a thread of its own, so a program that answers before it has read
//!   everything (or never reads) cannot hold the caller; a program that closes its stdin early is
//!   no error, its answer says whether it was enough;
//! - stdout alone is the answer; a little of stderr is kept for a log line;
//! - an answer over the cap is [`Ended::TooMuch`], never a cut one that looks whole;
//! - the clock starts before the first byte is written and covers everything;
//! - an answer counts only when the program ended **and** let go of its stdout. A program it left
//!   behind in a session of its own can hold that open; it is not in our group, so it is not
//!   killed, and that is said ([`Ended::HeldOpen`]) instead of waited for.

use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long the output has to close once the program is gone.
pub const CLOSING: Duration = Duration::from_millis(500);
/// How much of stderr is kept.
pub const ERR_CAP: usize = 4 * 1024;

/// What to run, and its limits.
#[derive(Debug, Clone)]
pub struct Filter<'a> {
    pub program: &'a Path,
    pub args: &'a [OsString],
    pub cwd: &'a Path,
    /// The whole environment of the program: nothing of ours goes with it.
    pub env: &'a [(OsString, OsString)],
    pub limit: Duration,
    /// The most bytes of stdout taken.
    pub out_cap: usize,
}

/// How it ended. Only `Exit` has an answer to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// It ended by itself with this code (none: a signal) and its stdout closed.
    Exit(Option<i32>),
    /// Not done at the limit: its tree was killed.
    Late,
    /// More than the cap on stdout: its tree was killed.
    TooMuch,
    /// It ended, and something outside its tree still holds its stdout.
    HeldOpen,
    /// We were asked to stop ([`crate::stop`]): its tree was killed.
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filtered {
    pub ended: Ended,
    /// The answer; empty unless `ended` is `Exit`.
    pub out: Vec<u8>,
    /// The first [`ERR_CAP`] bytes of stderr.
    pub err: Vec<u8>,
    pub took: Duration,
}

struct Pipe {
    got: Arc<Mutex<Vec<u8>>>,
    over: Arc<AtomicBool>,
    reader: std::thread::JoinHandle<()>,
}

/// Reads `r` to its end, keeping `cap` bytes; `over` once there was more. It ends as well with the
/// first piece it gets after `done`: one that writes for ever outside its tree would keep this
/// thread for ever.
fn drain(mut r: impl Read + Send + 'static, cap: usize, done: &Arc<AtomicBool>) -> Pipe {
    let got = Arc::new(Mutex::new(Vec::new()));
    let over = Arc::new(AtomicBool::new(false));
    let (into, flag, done) = (got.clone(), over.clone(), done.clone());
    let reader = std::thread::spawn(move || {
        let mut part = vec![0_u8; 64 * 1024];
        loop {
            let n = match r.read(&mut part) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            };
            let mut b = into.lock().unwrap_or_else(|e| e.into_inner());
            let room = cap.saturating_sub(b.len());
            b.extend_from_slice(&part[..n.min(room)]);
            if n > room {
                flag.store(true, Ordering::SeqCst);
            }
            if done.load(Ordering::SeqCst) {
                break;
            }
        }
    });
    Pipe { got, over, reader }
}

impl Pipe {
    fn take(&self) -> Vec<u8> {
        std::mem::take(&mut *self.got.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

/// The program's side of one platform.
trait Tree {
    /// Its exit code once it has ended (`Some(None)`: ended without one). Not reaped yet.
    fn ended(&mut self) -> std::io::Result<Option<Option<i32>>>;
    /// Everything in its tree is killed, and it is reaped.
    fn end(&mut self);
}

/// Between two looks: short at first (most answers take a few milliseconds), then as run_group.
fn pause(since: Instant) -> Duration {
    Duration::from_millis(if since.elapsed() < Duration::from_millis(200) {
        2
    } else {
        20
    })
}

#[allow(clippy::disallowed_methods)] // aib-sys is below aibd::timers; a short poll, bounded by `limit`
fn watch(
    tree: &mut dyn Tree,
    out: &Pipe,
    err: &Pipe,
    start: Instant,
    limit: Duration,
    asked: &dyn Fn() -> bool,
) -> std::io::Result<Filtered> {
    let deadline = start + limit;
    let mut ended = loop {
        if out.over.load(Ordering::SeqCst) {
            break Ended::TooMuch;
        }
        match tree.ended() {
            Ok(Some(code)) => break Ended::Exit(code),
            Ok(None) => {}
            Err(e) => {
                tree.end();
                return Err(e);
            }
        }
        if asked() {
            break Ended::Stopped;
        }
        if Instant::now() >= deadline {
            break Ended::Late;
        }
        std::thread::sleep(pause(start));
    };
    // also after a clean exit: what it left in its tree goes with it
    tree.end();
    if matches!(ended, Ended::Exit(_)) {
        let close = Instant::now() + CLOSING;
        while !out.reader.is_finished() {
            if Instant::now() >= close {
                ended = Ended::HeldOpen;
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        // what it said on stderr is still on its way at times; held open, it is taken as it is
        while !err.reader.is_finished() && Instant::now() < close {
            std::thread::sleep(Duration::from_millis(2));
        }
        // the last bytes may have been the ones too many
        if out.over.load(Ordering::SeqCst) {
            ended = Ended::TooMuch;
        }
    }
    let answer = out.take();
    Ok(Filtered {
        ended,
        out: if matches!(ended, Ended::Exit(_)) {
            answer
        } else {
            Vec::new()
        },
        err: err.take(),
        took: start.elapsed(),
    })
}

/// The input on a thread of its own; never joined: it ends when the pipe does.
fn feed(mut w: impl Write + Send + 'static, input: Vec<u8>) {
    std::thread::spawn(move || {
        // a program that stopped reading has closed the pipe: no error of ours
        let _ = w.write_all(&input);
    });
}

/// Run the program once with `input` on its stdin. `Err` = it could not be started (or looked at).
pub fn run_filter(f: &Filter<'_>, input: Vec<u8>) -> std::io::Result<Filtered> {
    run_filter_asked(f, input, &crate::stop::asked)
}

#[cfg(unix)]
fn run_filter_asked(
    f: &Filter<'_>,
    input: Vec<u8>,
    asked: &dyn Fn() -> bool,
) -> std::io::Result<Filtered> {
    use std::os::unix::process::CommandExt;
    use std::process::{Child, Command, Stdio};

    struct Group(Child, bool);
    impl Tree for Group {
        fn ended(&mut self) -> std::io::Result<Option<Option<i32>>> {
            // looked at without reaping, so its number still names its group in `end`
            match crate::run_group::exited(self.0.id()) {
                Ok(true) => {}
                Ok(false) => return Ok(None),
                Err(e) => {
                    // no child of ours any more: its number may be somebody else's by now, so
                    // nothing is sent to it (as run_group)
                    self.1 = true;
                    return Err(e);
                }
            }
            crate::run_group::kill_group(self.0.id());
            self.1 = true;
            Ok(Some(self.0.wait()?.code()))
        }
        fn end(&mut self) {
            if !self.1 {
                self.1 = true;
                crate::run_group::kill_group(self.0.id());
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
    }

    let start = Instant::now();
    let mut child = Command::new(f.program)
        .args(f.args)
        .current_dir(f.cwd)
        .env_clear()
        .envs(f.env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()?;
    let pipes = (child.stdin.take(), child.stdout.take(), child.stderr.take());
    let mut tree = Group(child, false);
    let (Some(i), Some(o), Some(e)) = pipes else {
        tree.end();
        return Err(std::io::Error::other("no pipes"));
    };
    let done = Arc::new(AtomicBool::new(false));
    let (out, err) = (drain(o, f.out_cap, &done), drain(e, ERR_CAP, &done));
    feed(i, input);
    let r = watch(&mut tree, &out, &err, start, f.limit, asked);
    done.store(true, Ordering::SeqCst);
    r
}

/// Windows: the program in a Job of its own ([`crate::session::SessionTree`]).
#[cfg(windows)]
fn run_filter_asked(
    f: &Filter<'_>,
    input: Vec<u8>,
    asked: &dyn Fn() -> bool,
) -> std::io::Result<Filtered> {
    use crate::session::{SessionTree, Spec};

    struct InJob(SessionTree, bool);
    impl Tree for InJob {
        fn ended(&mut self) -> std::io::Result<Option<Option<i32>>> {
            Ok(self.0.try_exit()?.map(Some))
        }
        fn end(&mut self) {
            if !self.1 {
                self.1 = true;
                let _ = self.0.kill(CLOSING);
            }
        }
    }

    let start = Instant::now();
    let mut argv = vec![f.program.to_string_lossy().into_owned()];
    argv.extend(f.args.iter().map(|a| a.to_string_lossy().into_owned()));
    let tree = SessionTree::spawn(&Spec {
        argv,
        cwd: Some(f.cwd.to_path_buf()),
        env: f.env.to_vec(),
        clear_env: true,
        stdin: true,
    })
    .map_err(|e| std::io::Error::other(e.tag()))?;
    let mut tree = InJob(tree, false);
    let (Some(i), Some((o, e))) = (tree.0.take_input(), tree.0.take_output()) else {
        tree.end();
        return Err(std::io::Error::other("no pipes"));
    };
    let done = Arc::new(AtomicBool::new(false));
    let (out, err) = (drain(o, f.out_cap, &done), drain(e, ERR_CAP, &done));
    feed(i, input);
    let r = watch(&mut tree, &out, &err, start, f.limit, asked);
    done.store(true, Ordering::SeqCst);
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[cfg(unix)]
    fn shell(script: &str) -> (PathBuf, Vec<OsString>) {
        ("/bin/sh".into(), vec!["-c".into(), script.into()])
    }
    #[cfg(windows)]
    fn shell(script: &str) -> (PathBuf, Vec<OsString>) {
        let cmd = crate::sysdir::system_dir().unwrap().join("cmd.exe");
        (cmd, vec!["/C".into(), script.into()])
    }

    fn env() -> Vec<(OsString, OsString)> {
        ["PATH", "SystemRoot", "ComSpec"]
            .iter()
            .filter_map(|k| std::env::var_os(k).map(|v| (OsString::from(k), v)))
            .collect()
    }

    fn go(script: &str, input: Vec<u8>, ms: u64, cap: usize) -> Filtered {
        let (program, args) = shell(script);
        let env = env();
        run_filter_asked(
            &Filter {
                program: &program,
                args: &args,
                cwd: &std::env::temp_dir(),
                env: &env,
                limit: Duration::from_millis(ms),
                out_cap: cap,
            },
            input,
            &|| false,
        )
        .unwrap()
    }

    /// Echoes its stdin while it reads it.
    const ECHO: &str = if cfg!(windows) {
        "findstr \"^\""
    } else {
        "cat"
    };
    /// Reads nothing and stays.
    const STUCK: &str = if cfg!(windows) {
        "ping -n 60 localhost >NUL"
    } else {
        "sleep 60"
    };
    /// Writes for ever.
    const FLOOD: &str = if cfg!(windows) {
        "for /L %i in (0,0,1) do @echo aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
    } else {
        "yes aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
    };

    /// Both pipes full at once: a caller that wrote everything before it read would wait for ever.
    /// Something writes for ever, outside of what we can end: when the answer is given, the
    /// reading ends too.
    #[test]
    fn no_reader_stays_behind() {
        struct ForEver;
        impl Read for ForEver {
            fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
                b.fill(b'x');
                Ok(b.len())
            }
        }
        let done = Arc::new(AtomicBool::new(false));
        let p = drain(ForEver, 1024, &done);
        while !p.over.load(Ordering::SeqCst) {
            std::thread::yield_now();
        }
        assert!(!p.reader.is_finished());
        done.store(true, Ordering::SeqCst);
        let t = Instant::now();
        while !p.reader.is_finished() && t.elapsed() < Duration::from_secs(10) {
            std::thread::yield_now();
        }
        assert!(p.reader.is_finished(), "reason: reader_left");
        assert_eq!(p.got.lock().unwrap().len(), 1024);
    }

    #[test]
    fn a_large_input_echoed_back_is_read_while_it_is_written() {
        let line = b"0123456789abcdef0123456789abcdef\n";
        let input: Vec<u8> = line.repeat(120_000); // about 4 MB
        let r = go(ECHO, input.clone(), 30_000, 16 << 20);
        assert_eq!(r.ended, Ended::Exit(Some(0)));
        let same = r.out.iter().filter(|b| **b != b'\r').eq(input.iter());
        assert!(same, "{} bytes back of {}", r.out.len(), input.len());
    }

    #[test]
    fn one_that_never_reads_is_killed_at_the_limit_and_has_no_answer() {
        let r = go(STUCK, vec![b'x'; 4 << 20], 300, 1024);
        assert_eq!(r.ended, Ended::Late);
        assert!(r.out.is_empty());
        assert!(r.took < Duration::from_secs(5), "{:?}", r.took);
    }

    #[test]
    fn an_answer_over_the_cap_is_too_much_and_never_a_cut_one() {
        let r = go(FLOOD, Vec::new(), 20_000, 100_000);
        assert_eq!(r.ended, Ended::TooMuch);
        assert!(r.out.is_empty());
        // one byte over, from a program that ended well
        let r = go(ECHO, b"12345\n".to_vec(), 20_000, 5);
        assert_eq!(r.ended, Ended::TooMuch);
        let whole = go(ECHO, b"12345\n".to_vec(), 20_000, 16);
        assert_eq!(whole.ended, Ended::Exit(Some(0)));
    }

    #[test]
    fn stderr_is_kept_apart_from_the_answer_and_the_code_comes_back() {
        let script = if cfg!(windows) {
            "echo warn 1>&2& echo ok& exit 3"
        } else {
            "echo warn >&2; echo ok; exit 3"
        };
        let r = go(script, Vec::new(), 20_000, 1024);
        assert_eq!(r.ended, Ended::Exit(Some(3)));
        assert_eq!(String::from_utf8_lossy(&r.out).trim(), "ok");
        assert_eq!(String::from_utf8_lossy(&r.err).trim(), "warn");
    }

    #[test]
    fn nothing_of_our_environment_goes_with_it() {
        let (program, args) = shell(if cfg!(windows) { "set" } else { "env" });
        let env = vec![(OsString::from("ONLY_THIS"), OsString::from("1"))];
        let f = Filter {
            program: &program,
            args: &args,
            cwd: &std::env::temp_dir(),
            env: &env,
            limit: Duration::from_secs(20),
            out_cap: 64 * 1024,
        };
        let r = run_filter_asked(&f, Vec::new(), &|| false).unwrap();
        let text = String::from_utf8_lossy(&r.out).into_owned();
        assert!(text.contains("ONLY_THIS=1"), "{text}");
        assert!(!text.contains("CARGO"), "{text}");
    }

    #[test]
    fn asked_to_stop_ends_it() {
        let (program, args) = shell(STUCK);
        let env = env();
        let f = Filter {
            program: &program,
            args: &args,
            cwd: &std::env::temp_dir(),
            env: &env,
            limit: Duration::from_secs(60),
            out_cap: 1024,
        };
        let r = run_filter_asked(&f, Vec::new(), &|| true).unwrap();
        assert_eq!(r.ended, Ended::Stopped);
    }

    /// What it leaves in its own tree goes with it, and the answer still counts.
    #[test]
    fn a_child_left_in_its_tree_is_ended_and_the_answer_stands() {
        let script = if cfg!(windows) {
            "echo done& start /B ping -n 60 localhost"
        } else {
            "echo done; sleep 60 &"
        };
        let r = go(script, Vec::new(), 20_000, 64 * 1024);
        assert_eq!(r.ended, Ended::Exit(Some(0)));
        assert!(String::from_utf8_lossy(&r.out).contains("done"));
        assert!(r.took < Duration::from_secs(10), "{:?}", r.took);
    }

    /// One that went to a session of its own is not ours to kill; its hold on the pipe is said.
    #[cfg(unix)]
    #[test]
    fn a_child_that_left_the_tree_and_holds_the_output_is_said() {
        // perl is on macOS and Linux; setsid(1) is not on macOS
        let r = go(
            "perl -MPOSIX -e 'exit 0 if fork; POSIX::setsid(); sleep 4'; echo done",
            Vec::new(),
            20_000,
            1024,
        );
        assert_eq!(r.ended, Ended::HeldOpen);
        assert!(r.out.is_empty());
        assert!(r.took < Duration::from_secs(3), "{:?}", r.took);
    }
}
