//! The root side's last step, without any network: an operation every owner of NOW was sent moves from
//! `ready` to `sent`; what is in `sent` for 90 days goes. The sender's records are another account's
//! word: read only (no link, no pipe, its own plain small files), and no file is made in its folder.
//! What this cannot see: a sender that was broken into can say "sent" without sending. The operations
//! page shows every operation whatever the mail did.
use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use crate::files::{self, Read1};
use crate::notice::{self, Notice};
use crate::round::Places;
use crate::tried::{self, State, Tried};

const KEEP: i64 = 90 * 24 * 3600;

fn all_sent(p: &Places, op: &str, now: i64) -> bool {
    let Read1::Bytes(b) = files::read(
        &p.ready.join(format!("{op}.json")),
        p.root,
        0o027,
        notice::MAX_BYTES,
    ) else {
        return false;
    };
    let Ok(n) = Notice::read(&b, op) else {
        return false;
    };
    let Ok(to) = files::owners(&p.owners, &n.tenant, p.root) else {
        return false;
    };
    to.iter().all(|a| {
        let f = p.own.join("tried").join(tried::name(op, a));
        matches!(files::read(&f, p.me, 0o077, tried::MAX_BYTES), Read1::Bytes(b)
            if Tried::read(&b, now).is_some_and(|t| t.state == State::Sent))
    })
}

/// How many moved.
pub fn done(p: &Places, sent: &Path, now: i64) -> io::Result<usize> {
    let mut moved = 0;
    for op in files::waiting(&p.ready)?.0 {
        if all_sent(p, &op, now) {
            let f = format!("{op}.json");
            fs::rename(p.ready.join(&f), sent.join(&f))?;
            files::sync_dir(sent)?;
            files::sync_dir(&p.ready)?;
            moved += 1;
        }
    }
    for e in fs::read_dir(sent)? {
        let e = e?;
        let m = e.metadata()?;
        let ours = e
            .file_name()
            .to_str()
            .and_then(|n| n.strip_suffix(".json"))
            .is_some_and(notice::op_ok);
        // ctime: when it was moved here
        if ours && m.is_file() && now - m.ctime() > KEEP {
            fs::remove_file(e.path())?;
        }
    }
    Ok(moved)
}
