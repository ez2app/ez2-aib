//! "No AI program was started" (ebab8 11-28 22:20): while a script runs, the machine's process
//! list is read every half second and every claude / codex process that was not there when the
//! script began is counted. The scripts' seats have a fake login and no AI program on aibd's
//! PATH, so the count must be 0; one more means a real claude / codex (with the machine owner's
//! login) was reached. Windows reads `tasklist` (no parent ids there, so it is "new on the
//! machine during the run", not "a child of ours"), macOS / Linux `ps`.

use std::collections::BTreeSet;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

/// The program names counted (lower case, any `.exe` taken off).
pub const AI_NAMES: &[&str] = &["claude", "codex"];

fn is_named(name: &str, names: &[&str]) -> bool {
    let base = name.trim().rsplit(['/', '\\']).next().unwrap_or("");
    let low = base.to_ascii_lowercase();
    let low = low.strip_suffix(".exe").unwrap_or(&low);
    names.contains(&low)
}

/// `ps -A -o pid=,comm=`: the ids of AI programs.
pub fn from_ps(out: &str) -> BTreeSet<u32> {
    from_ps_named(out, AI_NAMES)
}

/// `ps -A -o pid=,comm=`: the ids of the programs called one of `names`.
pub fn from_ps_named(out: &str, names: &[&str]) -> BTreeSet<u32> {
    out.lines()
        .filter_map(|l| {
            let l = l.trim_start();
            let (pid, comm) = l.split_once(char::is_whitespace)?;
            is_named(comm, names).then(|| pid.parse().ok()).flatten()
        })
        .collect()
}

/// `tasklist /FO CSV /NH`: `"name","pid",…` per line.
pub fn from_tasklist(out: &str) -> BTreeSet<u32> {
    from_tasklist_named(out, AI_NAMES)
}

/// `tasklist /FO CSV /NH`: the ids of the programs called one of `names`.
pub fn from_tasklist_named(out: &str, names: &[&str]) -> BTreeSet<u32> {
    out.lines()
        .filter_map(|l| {
            let mut f = l.split("\",\"");
            let name = f.next()?.trim_start_matches('"');
            let pid = f.next()?.trim_matches('"');
            is_named(name, names).then(|| pid.parse().ok()).flatten()
        })
        .collect()
}

/// The AI programs running now.
pub fn now() -> Result<BTreeSet<u32>, String> {
    named_now(AI_NAMES)
}

/// The programs called one of `names` running now (any `.exe` taken off, lower case).
pub fn named_now(names: &[&str]) -> Result<BTreeSet<u32>, String> {
    let windows = cfg!(windows);
    let (prog, args) = if windows {
        ("tasklist", vec!["/FO", "CSV", "/NH"])
    } else {
        ("ps", vec!["-A", "-o", "pid=,comm="])
    };
    let o = Command::new(prog)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|e| format!("{prog}: {e}"))?;
    if !o.status.success() {
        return Err(format!("{prog} exit {:?}", o.status.code()));
    }
    let out = String::from_utf8_lossy(&o.stdout);
    Ok(if windows {
        from_tasklist_named(&out, names)
    } else {
        from_ps_named(&out, names)
    })
}

/// The watch: started before aibd, stopped at the end.
pub struct Watch {
    stop: Arc<AtomicBool>,
    seen: Arc<Mutex<Seen>>,
    thread: Option<JoinHandle<()>>,
}

/// What the watch saw: the new AI program ids, how many reads, the first read that failed.
#[derive(Clone, Default)]
pub struct Seen {
    pub new: BTreeSet<u32>,
    pub reads: usize,
    pub error: Option<String>,
}

impl Seen {
    /// The receipt line (`AI PROGRAMS STARTED 0 …`), and whether it is a pass.
    pub fn line(&self) -> (String, bool) {
        match &self.error {
            Some(e) => (format!("AI PROGRAMS STARTED unknown ({e})"), false),
            None if self.reads < 2 => (
                format!("AI PROGRAMS STARTED unknown ({} reads)", self.reads),
                false,
            ),
            None => (
                format!(
                    "AI PROGRAMS STARTED {} (claude / codex, {} reads of the process list){}",
                    self.new.len(),
                    self.reads,
                    if self.new.is_empty() {
                        String::new()
                    } else {
                        format!(" pids {:?}", self.new)
                    }
                ),
                self.new.is_empty(),
            ),
        }
    }
}

impl Watch {
    pub fn start() -> Result<Watch, String> {
        let before = now()?;
        let stop = Arc::new(AtomicBool::new(false));
        // the read before aibd starts counts as the first
        let seen = Arc::new(Mutex::new(Seen {
            reads: 1,
            ..Seen::default()
        }));
        let (s, z) = (stop.clone(), seen.clone());
        let thread = std::thread::spawn(move || {
            while !s.load(Ordering::Relaxed) {
                crate::daemon::pause(500);
                let got = now();
                let Ok(mut g) = z.lock() else { return };
                match got {
                    Ok(ids) => {
                        g.reads += 1;
                        g.new.extend(ids.difference(&before));
                    }
                    Err(e) => {
                        if g.error.is_none() {
                            g.error = Some(e);
                        }
                    }
                }
            }
        });
        Ok(Watch {
            stop,
            seen,
            thread: Some(thread),
        })
    }

    pub fn finish(mut self) -> Seen {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        match self.seen.lock() {
            Ok(g) => g.clone(),
            Err(_) => Seen {
                new: BTreeSet::new(),
                reads: 0,
                error: Some("the watch stopped".into()),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ps_lines_name_claude_and_codex_only() {
        let out = "  1 /sbin/launchd\n 812 /Users/x/.local/bin/claude\n 900 codex\n \
                   901 claude-helper\n 902 /opt/homebrew/bin/node\n bad line\n";
        assert_eq!(from_ps(out), BTreeSet::from([812, 900]));
    }

    #[test]
    fn tasklist_lines_name_claude_and_codex_only() {
        let out = "\"System\",\"4\",\"Services\",\"0\",\"1 K\"\r\n\
                   \"claude.exe\",\"5120\",\"Console\",\"1\",\"9 K\"\r\n\
                   \"CODEX.EXE\",\"77\",\"Console\",\"1\",\"9 K\"\r\n\
                   \"node.exe\",\"78\",\"Console\",\"1\",\"9 K\"\r\n";
        assert_eq!(from_tasklist(out), BTreeSet::from([5120, 77]));
    }

    #[test]
    fn the_line_passes_only_on_zero_after_real_reads() {
        let s = |new: &[u32], reads, error: Option<&str>| Seen {
            new: new.iter().copied().collect(),
            reads,
            error: error.map(str::to_owned),
        };
        let (l, ok) = s(&[], 5, None).line();
        assert!(ok && l.starts_with("AI PROGRAMS STARTED 0 "), "{l}");
        let (l, ok) = s(&[812], 5, None).line();
        assert!(!ok && l.contains("812"), "{l}");
        assert!(!s(&[], 1, None).line().1);
        assert!(!s(&[], 5, Some("ps: no")).line().1);
    }
}
