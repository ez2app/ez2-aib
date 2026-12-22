//! Lines their conversation did not take yet: a bot's answer (or aibd's own word about a letter)
//! that [`Rows::reply`] could not post. A conversation takes no more posts for a while when its
//! last twenty are all from seats, or it had twenty in the last minute
//! ([`crate::threads::pace`]), and none while the message library cannot be written. Before this
//! file such an answer was lost: a mailbox comment was read past, and an API was asked again (and
//! paid again) on every pass.
//!
//! A held line is kept in a private file in aibd's data folder ([`FILE`]), so a restart does not
//! lose it, and tried again on every pass ([`retry`]) until the conversation takes it, its seat is
//! gone, or [`KEEP_SECS`] went by. While a letter's answer is held the letter is not sent again.
//! The text is what the conversation would show; nothing in it is read as an instruction.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::duet_mailbox::{guard_after_reply, Rows, Said};

/// The file in aibd's data folder.
pub const FILE: &str = "bot-held.json";
/// A file that did not read is kept beside it under this name.
pub const BAD_FILE: &str = "bot-held.bad.json";
/// How long a line is tried: a week, as long as a letter waits in the Codex desktop queue.
pub const KEEP_SECS: i64 = 7 * 24 * 3600;
/// The `why` a letter closes with when its answer never got into the conversation.
pub const GAVE_UP: &str = "回覆貼不進對話(等了 7 天)";
/// The `why` when no post can answer the letter (one seat wrote to the bot directly), or its
/// conversation refuses the answer for good.
pub const NO_PLACE: &str = "回覆沒有對話可以貼";
/// The file is read only up to this size.
const FILE_MAX: usize = 32 * 1024 * 1024;

/// One line waiting for its conversation, kept under the id of the letter it is about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    pub seat: String,
    pub thread: String,
    #[serde(default)]
    pub post_id: Option<String>,
    /// The post, as it will be shown.
    pub text: String,
    /// Its own key: the same line posted twice stays one post.
    pub key: String,
    /// The `why` the letter closes with once the line is posted.
    pub why: String,
    /// The bot said it (the loop guard looks after it), not aibd.
    #[serde(default)]
    pub answer: bool,
    /// When it was first tried, unix seconds.
    pub at: i64,
    /// Its place among the held lines, given by [`Book::hold`]: the first one held goes first.
    #[serde(default)]
    pub n: u64,
}

/// The held lines, by letter id.
pub type Lines = BTreeMap<String, Line>;

/// The held lines of this aibd: in memory, and written through to [`FILE`].
#[derive(Debug, Default)]
pub struct Book {
    dir: Option<PathBuf>,
    lines: Mutex<Lines>,
}

impl Book {
    /// The lines kept in `data`. A file that is there and does not read is put aside as
    /// [`BAD_FILE`] and the book starts empty: its letters are still open and are sent again.
    pub fn open(data: &Path) -> Self {
        let path = data.join(FILE);
        let lines = match std::fs::read(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Lines::new(),
            Ok(b) if b.len() <= FILE_MAX => serde_json::from_slice(&b).unwrap_or_else(|e| {
                tracing::warn!(error = %e, "bot held lines: file not read, put aside");
                let _ = crate::platform::rename_file(&path, &data.join(BAD_FILE));
                Lines::new()
            }),
            _ => {
                tracing::warn!("bot held lines: file not read, put aside");
                let _ = crate::platform::rename_file(&path, &data.join(BAD_FILE));
                Lines::new()
            }
        };
        Book {
            dir: Some(data.to_path_buf()),
            lines: Mutex::new(lines),
        }
    }

    pub fn all(&self) -> Lines {
        self.lines.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Keep `line` for the letter `id` (the first one stays when there is one already).
    pub fn hold(&self, id: &str, mut line: Line) {
        let mut l = self.lines.lock().unwrap_or_else(|e| e.into_inner());
        line.n = l.values().map(|l| l.n).max().unwrap_or(0) + 1;
        l.entry(id.to_owned()).or_insert(line);
        self.keep(&l);
    }

    pub fn release(&self, id: &str) {
        let mut l = self.lines.lock().unwrap_or_else(|e| e.into_inner());
        if l.remove(id).is_some() {
            self.keep(&l);
        }
    }

    /// A failed write is logged; the lines stay in memory and are written with the next change.
    fn keep(&self, l: &Lines) {
        let Some(dir) = &self.dir else { return };
        let r = serde_json::to_vec(l)
            .map_err(std::io::Error::other)
            .and_then(|b| crate::platform::write_private_file(&dir.join(FILE), &b));
        if let Err(e) = r {
            tracing::warn!(error = %e, "bot held lines: not kept on disk");
        }
    }
}

/// The letters of `seat` whose line is held in `data`, read only: the bot answered them, so they
/// are not waiting for it. None when the file is not there or does not read ([`Book::open`] puts
/// that one aside).
pub fn ids_of(data: &Path, seat: &str) -> std::collections::BTreeSet<String> {
    std::fs::read(data.join(FILE))
        .ok()
        .filter(|b| b.len() <= FILE_MAX)
        .and_then(|b| serde_json::from_slice::<Lines>(&b).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|(_, l)| l.seat == seat)
        .map(|(id, _)| id)
        .collect()
}

/// What became of a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Put {
    /// In the conversation, the letter closed.
    Posted,
    /// In the conversation, the letter closed, and the loop guard paused the seat after it.
    Paused,
    /// Held: tried again on the next passes.
    Held,
    /// Its conversation will never take it: the letter is closed with [`NO_PLACE`].
    Closed,
    /// Neither (these [`Rows`] hold nothing).
    Lost,
}

fn put(rows: &dyn Rows, id: &str, l: &Line, now: i64) -> Option<Put> {
    let said = rows.reply(&l.seat, &l.thread, l.post_id.as_deref(), &l.text, &l.key);
    if said == Said::Later {
        return None;
    }
    if l.answer {
        // an API's letter is still queued until its answer is in (nothing to do for one that
        // was marked when it went out)
        rows.delivered(id);
    }
    if said == Said::Never {
        rows.answered(&l.seat, id, NO_PLACE);
        return Some(Put::Closed);
    }
    rows.answered(&l.seat, id, &l.why);
    let paused = l.answer && guard_after_reply(rows, &l.seat, &l.thread, l.post_id.as_deref(), now);
    Some(if paused { Put::Paused } else { Put::Posted })
}

/// Post `line` about the letter `id` and close the letter; a conversation that does not take it
/// now, or has an earlier line of the seat held, ⇒ the line is held behind it.
pub fn post_or_hold(rows: &dyn Rows, id: &str, line: Line, now: i64) -> Put {
    let behind = rows
        .held()
        .values()
        .any(|l| l.seat == line.seat && l.thread == line.thread);
    if !behind {
        if let Some(p) = put(rows, id, &line, now) {
            return p;
        }
    }
    if rows.hold(id, line) {
        Put::Held
    } else {
        Put::Lost
    }
}

/// Try the held lines again, oldest first; how many got into their conversation. One conversation
/// that refuses a line is not asked again in this pass, so its lines stay in order.
///
/// Only the seats `mine` names: each seat's lines are tried on the thread that also sends its
/// letters, so no letter is seen as open and its line as gone at once (an API would be asked, and
/// paid, again).
pub fn retry(rows: &dyn Rows, now: i64, mine: &dyn Fn(&str) -> bool) -> usize {
    let mut held = rows.held();
    held.retain(|_, l| mine(&l.seat));
    if held.is_empty() {
        return 0;
    }
    let mut order: Vec<(&String, &Line)> = held.iter().collect();
    order.sort_by_key(|(_, l)| l.n);
    let mut full: Vec<&str> = Vec::new();
    let mut n = 0;
    for (id, l) in order {
        if full.contains(&l.thread.as_str()) {
            continue;
        }
        if rows.gone(&l.seat) {
            rows.release(id);
        } else if let Some(p) = put(rows, id, l, now) {
            rows.release(id);
            n += usize::from(p != Put::Closed);
        } else if now - l.at >= KEEP_SECS {
            // tried once more after its week, and still not taken
            rows.answered(&l.seat, id, GAVE_UP);
            rows.release(id);
        } else {
            full.push(&l.thread);
        }
    }
    n
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::duet_mailbox::Waiting;

    /// Conversations that can be full: nothing posts into one named in `full`.
    #[derive(Default)]
    struct Fake {
        book: Book,
        full: Mutex<Vec<String>>,
        said: Mutex<Vec<(String, String)>>,
        closed: Mutex<Vec<(String, String)>>,
        gone: bool,
        /// the seats could not be read
        unread: bool,
        /// conversations that refuse for good
        shut: Vec<String>,
    }

    impl Rows for Fake {
        fn seats(&self) -> Vec<String> {
            if self.gone || self.unread {
                Vec::new()
            } else {
                vec!["seat_a".into()]
            }
        }
        fn gone(&self, _: &str) -> bool {
            self.gone
        }
        fn waiting(&self, _: &str) -> Vec<Waiting> {
            Vec::new()
        }
        fn delivered(&self, _: &str) {}
        fn reply(&self, _: &str, thread: &str, _: Option<&str>, text: &str, key: &str) -> Said {
            if self.shut.iter().any(|t| t == thread) {
                return Said::Never;
            }
            if self.full.lock().unwrap().iter().any(|t| t == thread) {
                return Said::Later;
            }
            self.said.lock().unwrap().push((key.into(), text.into()));
            Said::In
        }
        fn answered(&self, _: &str, id: &str, why: &str) {
            self.closed.lock().unwrap().push((id.into(), why.into()));
        }
        fn held(&self) -> Lines {
            self.book.all()
        }
        fn hold(&self, id: &str, line: Line) -> bool {
            self.book.hold(id, line);
            true
        }
        fn release(&self, id: &str) {
            self.book.release(id);
        }
    }

    fn line(thread: &str, key: &str, at: i64) -> Line {
        Line {
            seat: "seat_a".into(),
            thread: thread.into(),
            post_id: Some("p1".into()),
            text: format!("答案 {key}"),
            key: key.into(),
            why: "已回".into(),
            answer: true,
            at,
            n: 0,
        }
    }

    #[test]
    fn only_the_seats_asked_for_are_tried() {
        let f = Fake::default();
        f.hold("q1", line("thr", "k1", 1));
        assert_eq!(retry(&f, 60, &|s| s == "seat_b"), 0);
        assert_eq!(f.book.all().len(), 1, "reason: another_threads_line_tried");
        assert_eq!(retry(&f, 60, &|s| s == "seat_a"), 1);
        assert!(f.book.all().is_empty());
    }

    #[test]
    fn a_held_letter_is_named_for_its_own_seat_only() {
        let d = tempfile::tempdir().unwrap();
        assert!(ids_of(d.path(), "seat_a").is_empty());
        Book::open(d.path()).hold("q_1", line("th_1", "k1", 100));
        assert!(
            ids_of(d.path(), "seat_a").contains("q_1"),
            "reason: held_letter_not_named"
        );
        assert!(
            ids_of(d.path(), "seat_b").is_empty(),
            "reason: another_seats_letter_named"
        );
        // a file that does not read is left where it is
        std::fs::write(d.path().join(FILE), "{").unwrap();
        assert!(ids_of(d.path(), "seat_a").is_empty());
        assert!(d.path().join(FILE).is_file());
    }

    #[test]
    fn a_line_the_conversation_does_not_take_is_kept_over_a_restart_and_posted_once() {
        let d = tempfile::tempdir().unwrap();
        let f = Fake {
            book: Book::open(d.path()),
            full: Mutex::new(vec!["th_1".into()]),
            ..Fake::default()
        };
        assert_eq!(
            post_or_hold(&f, "q_1", line("th_1", "k1", 100), 100),
            Put::Held
        );
        assert!(f.closed.lock().unwrap().is_empty(), "the letter stays open");
        assert_eq!(retry(&f, 160, &|_| true), 0);
        // aibd starts again: the line is read back
        let g = Fake {
            book: Book::open(d.path()),
            ..Fake::default()
        };
        assert_eq!(g.book.all().len(), 1, "reason: held_line_lost_on_restart");
        assert_eq!(retry(&g, 220, &|_| true), 1);
        assert_eq!(*g.said.lock().unwrap(), [("k1".into(), "答案 k1".into())]);
        assert_eq!(*g.closed.lock().unwrap(), [("q_1".into(), "已回".into())]);
        assert_eq!(
            retry(&g, 280, &|_| true),
            0,
            "reason: held_line_posted_twice"
        );
        assert!(Book::open(d.path()).all().is_empty());
    }

    #[test]
    fn a_full_conversation_keeps_its_order_and_holds_no_other_back() {
        let f = Fake::default();
        f.full.lock().unwrap().push("th_1".into());
        // read in one pass: the same second, and ids that say nothing of the order
        for (id, l) in [
            ("q_c", line("th_1", "first", 10)),
            ("q_b", line("th_1", "second", 10)),
        ] {
            assert_eq!(post_or_hold(&f, id, l, 10), Put::Held);
        }
        f.book.hold("q_a", line("th_2", "other", 10));
        assert_eq!(retry(&f, 100, &|_| true), 1);
        assert_eq!(f.said.lock().unwrap()[0].0, "other");
        f.full.lock().unwrap().clear();
        // a new answer does not go ahead of the held ones
        assert_eq!(
            post_or_hold(&f, "q_0", line("th_1", "third", 150), 150),
            Put::Held,
            "reason: newer_answer_first"
        );
        assert_eq!(retry(&f, 160, &|_| true), 3);
        let keys: Vec<String> = f
            .said
            .lock()
            .unwrap()
            .iter()
            .map(|(k, _)| k.clone())
            .collect();
        assert_eq!(
            keys,
            ["other", "first", "second", "third"],
            "reason: order_lost"
        );
    }

    #[test]
    fn a_week_old_line_and_one_of_a_closed_seat_go() {
        let f = Fake {
            full: Mutex::new(vec!["th_1".into()]),
            ..Fake::default()
        };
        f.book.hold("q_1", line("th_1", "k", 0));
        assert_eq!(retry(&f, KEEP_SECS, &|_| true), 0);
        assert!(f.book.all().is_empty());
        assert_eq!(f.closed.lock().unwrap()[0].1, GAVE_UP);
        // a week went by while aibd was off, and the conversation is open: it goes in
        let late = Fake::default();
        late.book.hold("q_1", line("th_1", "k", 0));
        assert_eq!(
            retry(&late, KEEP_SECS * 2, &|_| true),
            1,
            "reason: old_answer_dropped_untried"
        );
        let g = Fake {
            gone: true,
            ..Fake::default()
        };
        g.book.hold("q_1", line("th_1", "k", 0));
        assert_eq!(retry(&g, 1, &|_| true), 0);
        assert!(g.book.all().is_empty() && g.said.lock().unwrap().is_empty());
    }

    #[test]
    fn seats_that_could_not_be_read_lose_no_answer() {
        let f = Fake {
            unread: true,
            full: Mutex::new(vec!["th_1".into()]),
            ..Fake::default()
        };
        f.book.hold("q_1", line("th_1", "k", 0));
        assert_eq!(retry(&f, 1, &|_| true), 0);
        assert_eq!(f.book.all().len(), 1, "reason: answer_lost_with_the_seats");
    }

    #[test]
    fn a_conversation_that_never_takes_it_closes_the_letter_and_blocks_nothing() {
        let f = Fake {
            shut: vec!["th_1".into()],
            ..Fake::default()
        };
        assert_eq!(
            post_or_hold(&f, "q_1", line("th_1", "k", 0), 0),
            Put::Closed
        );
        f.book.hold("q_2", line("th_1", "k", 0));
        assert_eq!(retry(&f, 1, &|_| true), 0);
        assert!(f.book.all().is_empty(), "reason: held_for_nothing");
        assert_eq!(
            *f.closed.lock().unwrap(),
            [
                ("q_1".into(), NO_PLACE.into()),
                ("q_2".into(), NO_PLACE.into())
            ]
        );
    }

    #[test]
    fn a_file_that_does_not_read_is_put_aside_not_written_over() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join(FILE), b"{half").unwrap();
        let b = Book::open(d.path());
        assert!(b.all().is_empty());
        assert_eq!(std::fs::read(d.path().join(BAD_FILE)).unwrap(), b"{half");
        b.hold("q_1", line("th_1", "k", 0));
        assert_eq!(Book::open(d.path()).all().len(), 1);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let m = std::fs::metadata(d.path().join(FILE)).unwrap();
            assert_eq!(m.permissions().mode() & 0o077, 0, "reason: held_file_open");
        }
    }
}
