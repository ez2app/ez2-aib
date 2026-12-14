//! One round of the sender, started once a minute.
use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;

use serde::Serialize;

use crate::files::{self, Read1};
use crate::letter;
use crate::notice::{self, Notice};
use crate::ses::Answer;
use crate::tried::{self, State, Tried};

/// mails in one round, and the second of the round after which no new one is begun: with one call of at
/// most 20 s the round ends inside a minute or so, and `last-ok` stays fresh
pub const MAX_MAILS: usize = 20;
pub const LAST_START: i64 = 40;
const KEEP: i64 = 100 * 24 * 3600;

pub struct Places {
    pub ready: PathBuf,
    pub owners: PathBuf,
    /// the sender's own folder: `tried/`, `last-ok`, `lock`
    pub own: PathBuf,
    /// who owns `ready` and the owner lists (root)
    pub root: u32,
    /// the sender's account
    pub me: u32,
}

pub trait World {
    /// seconds since 1970
    fn now(&self) -> i64;
    /// between two mails: at most 2 a second
    fn pause(&mut self);
    fn send(&mut self, to: &str, subject: &str, text: &str) -> Answer;
    /// never an address, a name or a key
    fn log(&mut self, line: &str);
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Alert {
    pub op: String,
    pub why: String,
}

/// `last-ok`: the host's health check reads it. The alerts are those that hold NOW, worked out again each round.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Report {
    pub v: u8,
    pub at: i64,
    pub waiting: usize,
    pub sent: usize,
    pub alerts: Vec<Alert>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Ended {
    Done(Report),
    /// another one is still at it
    Busy,
}

fn lock(p: &Places) -> io::Result<Option<File>> {
    let f = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(p.own.join("lock"))?;
    match f.try_lock() {
        Ok(()) => Ok(Some(f)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

/// An error = the round itself could not be done; `last-ok` is then not written and goes stale.
pub fn round(p: &Places, w: &mut dyn World) -> io::Result<Ended> {
    let Some(_lock) = lock(p)? else {
        return Ok(Ended::Busy);
    };
    let start = w.now();
    let dir = p.own.join("tried");
    files::private_dir(&dir)?;
    let (ops, odd) = files::waiting(&p.ready)?;
    let mut r = Report {
        v: 1,
        at: 0,
        waiting: ops.len(),
        sent: 0,
        alerts: Vec::new(),
    };
    if odd {
        r.alerts.push(Alert {
            op: "-".into(),
            why: "unknown-file-in-ready".into(),
        });
    }
    let mut keep = std::collections::HashSet::new();
    // not one record may be dropped in a round that could not read what it belongs to
    let mut all_read = true;
    let (mut begun, mut stop) = (0usize, false);
    for op in &ops {
        let mut alert = |why: &str| {
            let a = Alert {
                op: op.clone(),
                why: why.into(),
            };
            if !r.alerts.contains(&a) {
                r.alerts.push(a);
            }
        };
        let n = match files::read(
            &p.ready.join(format!("{op}.json")),
            p.root,
            0o027,
            notice::MAX_BYTES,
        ) {
            Read1::Bytes(b) => Notice::read(&b, op),
            Read1::Absent => {
                all_read = false;
                continue;
            }
            Read1::Bad => Err("notice-not-read"),
        };
        let to = n.and_then(|n| files::owners(&p.owners, &n.tenant, p.root).map(|l| (n, l)));
        let (n, to) = match to {
            Ok(x) => x,
            Err(why) => {
                all_read = false;
                alert(why);
                continue;
            }
        };
        let text = letter::body(&n);
        for a in &to {
            let name = tried::name(op, a);
            keep.insert(name.clone());
            let put = |t: &Tried| -> io::Result<()> {
                files::replace(&dir, &name, &serde_json::to_vec(t)?, 0o600)
            };
            let before = match files::read(&dir.join(&name), p.me, 0o077, tried::MAX_BYTES) {
                Read1::Absent => None,
                Read1::Bytes(b) => Some(Tried::read(&b, w.now())),
                Read1::Bad => Some(None),
            };
            let before = match before {
                None => None,
                Some(Some(t)) => Some(t),
                // not readable: say so and wait an hour, then it counts as never sent
                Some(None) => {
                    alert("record-not-read");
                    if put(&Tried::lost(w.now())).is_err() {
                        alert("record-not-written");
                    }
                    continue;
                }
            };
            if let Some(t) = &before {
                if t.alerts() {
                    alert(&t.why);
                }
                if !t.due(w.now()) {
                    continue;
                }
            }
            if stop || begun >= MAX_MAILS || w.now() - start >= LAST_START {
                continue;
            }
            let mut t = Tried::next(before.as_ref(), w.now());
            // on the disk first: no record, no mail
            if put(&t).is_err() {
                alert("record-not-written");
                continue;
            }
            if begun > 0 {
                w.pause();
            }
            begun += 1;
            let answer = w.send(a, letter::SUBJECT, &text);
            t.at = w.now();
            (t.state, t.why) = match answer {
                Answer::Sent(id) => {
                    r.sent += 1;
                    (State::Sent, id)
                }
                Answer::Retry(why) => {
                    // the line or the service: the others wait for the next round too
                    stop = true;
                    (State::Retry, why)
                }
                Answer::Hold { why, all } => {
                    stop |= all;
                    alert(&why);
                    (State::Hold, why)
                }
            };
            w.log(&format!("{op} {} {:?} {}", &name[..8], t.state, t.why));
            if put(&t).is_err() {
                // it stays "sending": sent again after the gap, at worst twice
                alert("record-not-written");
                stop = true;
            }
        }
    }
    if all_read {
        tidy(p, &dir, &keep, w.now());
    }
    r.at = w.now();
    files::replace(&p.own, "last-ok", &serde_json::to_vec(&r)?, 0o644)?;
    Ok(Ended::Done(r))
}

/// Records nobody waits for any more, after the root side's 90 days. What does not go stays: no harm.
fn tidy(p: &Places, dir: &std::path::Path, keep: &std::collections::HashSet<String>, now: i64) {
    let Ok(l) = std::fs::read_dir(dir) else {
        return;
    };
    for e in l.flatten() {
        let Ok(name) = e.file_name().into_string() else {
            continue;
        };
        if keep.contains(&name) {
            continue;
        }
        if let Read1::Bytes(b) = files::read(&e.path(), p.me, 0o077, tried::MAX_BYTES) {
            if Tried::read(&b, now).is_some_and(|t| now - t.at > KEEP) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}
