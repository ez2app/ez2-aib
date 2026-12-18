//! A session's stdout / stderr as events (preview.3 C): one `session.output`
//! event per line, on its own aggregate `<session id>/output`, so it is on
//! the global cursor, stored, and read back after a restart
//! (`GET /api/v1/sessions/{id}/output`).
//!
//! - A line is what the program wrote up to `\n`. With Claude Code
//!   `--output-format stream-json` that is one whole JSON event per line
//!   (message, tool use, result), not a token delta, so storing it does not
//!   break ADR 0005's "streaming deltas are not persisted" (partial-message
//!   output is not turned on by aibd).
//! - Where (001c4 12-11, DECISION-seat-output-no-cap-5b560-1211): every line goes to the
//!   session's segment files ([`crate::output_seg`]), with no total cap; a new session writes no
//!   `session.output` event per line. Only while an older aibd may be gone back to, what the
//!   seat says (its texts and the end of each turn, [`says`]) is also kept as `session.output`
//!   events, up to [`MAX_TALK`] bytes, then one `session.output_truncated` (`what: all`) and
//!   no more of them; the segments are not bound by it.
//! - Bounds: a picture or file in a tool's result (a long base64 value of `data` or
//!   `base64`) is left out as the line is read, its size said in its place ([`NoBase64`]);
//!   a line still over [`MAX_LINE`] bytes is cut (`cut: true`). Below 10 GiB free on the disk
//!   nothing more is stored ([`crate::output_seg::PAUSE_BELOW`]). What is not stored is still
//!   read (the program never blocks on a full pipe).
//! - What a person writes to a seat is not stored here and no bound here reaches it.
//! - Each stream ends with `session.output_closed {stream, why}` (`eof` or
//!   `read_error`), in the segments and as an event; when both have, the segment is closed. A detached child that keeps the pipe open keeps its
//!   reader waiting; the session's own end does not wait for the output.
//! - The output is the program's own text and may hold anything it printed.
//!   Known key formats are masked before it is stored ([`crate::secret_mask`],
//!   T80; best effort). It is never written to aibd's log; it lives in the
//!   owner-only data directory like the rest of the store.
//! - Windows: the root's stdout / stderr pipes, the same readers (`\r\n` lines
//!   lose both bytes; a last line without a newline is kept at end of stream).

use crate::sessions::now_rfc3339;
use aib_store::{NewEvent, Store};
use std::io::{BufRead, BufReader, Read};
use std::sync::{Arc, Mutex};

/// Longest stored line, in bytes (a Claude tool result can be large).
pub const MAX_LINE: usize = 256 * 1024;
/// Most of what the seat says kept as events too (for an older aibd gone back to), in bytes (an
/// answer and the end of its turn take about 5 KB together: well over a thousand turns).
pub const MAX_TALK: u64 = 8 * 1024 * 1024;
/// The longest base64 value kept as it came, in bytes.
pub const MAX_BASE64: usize = 4096;
/// The aggregate type of output events.
pub const AGGREGATE: &str = "session_output";
/// The event type of one stored line (the new-user guide asks only whether there is one).
pub const LINE: &str = "session.output";

/// The output aggregate of a session.
pub fn aggregate_id(session_id: &str) -> String {
    format!("{session_id}/output")
}

#[derive(Default)]
struct State {
    seq: i64,
    /// Kept as events of what the seat says.
    talk: u64,
    /// [`MAX_TALK`] was reached: no more of it is kept as events (the segments go on).
    silent: bool,
    write_failed: bool,
    /// The session's segments (`None`: its id cannot name a folder; nothing goes to segments).
    seg: Option<crate::output_seg::Writer>,
    /// Streams closed so far.
    closed: u8,
}

/// Told every stdout line as it is read (without its pictures, [`NoBase64`], and whether it was
/// cut at [`MAX_LINE`]), before the total cap, off the async runtime; it must not block (N-workspace: the end of a turn).
pub type OnLine = Box<dyn Fn(&[u8], bool) + Send + Sync>;

/// Lines to keep right after a stdout line, as stdout lines of their own: a brand whose own
/// lines the page does not draw, said again in the shape it does
/// ([`crate::codex_wire::Shown`]). Given the line as [`OnLine`] is; it must not block. What it
/// makes is kept only: [`OnLine`] and the usage board hear the program's own lines, never these
/// (a turn is not ended twice).
pub type More = Box<dyn Fn(&[u8], bool) -> Vec<String> + Send + Sync>;

struct Sink {
    store: Arc<Store>,
    session: String,
    agg: String,
    st: Mutex<State>,
    on_stdout: Option<OnLine>,
    more: Option<More>,
    /// Whether every stdout line is one aibd's own wire made (`crate::turn_wire`). When not,
    /// the program's own lines are kept, and a `result` among them says no `why`
    /// ([`crate::turn_wire::result_without_why`]).
    wired: bool,
}

impl Sink {
    /// Write one event under the lock, so both streams share one gap-free
    /// sequence. A failed write does not use up the sequence number.
    fn write(&self, st: &mut State, kind: &str, payload: serde_json::Value) {
        let seq = st.seq + 1;
        let ev = NewEvent {
            event_id: crate::sessions::new_id("ev_")
                .unwrap_or_else(|_| format!("ev_{}_{seq}", self.agg)),
            aggregate_type: AGGREGATE.into(),
            aggregate_id: self.agg.clone(),
            sequence: seq,
            event_type: kind.into(),
            correlation_id: None,
            occurred_at: now_rfc3339(),
            payload,
        };
        match self.store.append(vec![ev]) {
            Ok(_) => st.seq = seq,
            Err(e) => {
                if !st.write_failed {
                    // the text itself is never logged
                    tracing::error!(session = %self.session, error = %e, "session output write failed");
                }
                st.write_failed = true;
            }
        }
    }

    fn line(&self, stream: &'static str, raw: &[u8], cut: bool) {
        // r46 afb95 R4 / R5: a line of the program's naming itself aibd's own is dropped before
        // anything hears, stores or shows it (aibd's own lines are added after this)
        if crate::clear_seen::forged(without_eol(raw)) {
            tracing::warn!(session = %self.session, stream, "a line naming itself aibd's was dropped");
            return;
        }
        if stream == "stderr" && says_session_in_use(without_eol(raw)) {
            heard_session_in_use(&self.session);
        }
        // DESIGN-seat-skills: the answer to aibd's own request is read there, never kept as
        // output nor heard as the seat's words
        if stream == "stdout" && crate::seat_skills::heard(&self.session, without_eol(raw)) {
            return;
        }
        if stream == "stdout" {
            // N-workspace usage: the numbers only, and even past the stored cap
            crate::usage::board().observe(&self.session, without_eol(raw), &now_rfc3339());
            // DESIGN-ai-rooms: the kind of what the seat does, never the tool or its input
            if let Some(seat) = crate::usage::board().seat_of(&self.session) {
                crate::rooms::board().heard(&seat, without_eol(raw), crate::rooms::now_unix());
            }
        }
        if let (Some(f), "stdout") = (&self.on_stdout, stream) {
            f(without_eol(raw), cut);
        }
        let mut more = match (&self.more, stream) {
            (Some(f), "stdout") => f(without_eol(raw), cut),
            _ => Vec::new(),
        };
        // r46 DESIGN-conversation-reset r3: claude's reset after aibd's own /clear is said once
        // with aibd's note (no id read, nothing swapped); any other reset is journaled only
        if stream == "stdout" && crate::clear_seen::is_reset(without_eol(raw), cut) {
            let seat = crate::usage::board().seat_of(&self.session);
            let seen = seat
                .as_deref()
                .is_some_and(|s| crate::clear_seen::reset_heard(s, std::time::Instant::now()));
            if let Some(s) = &seat {
                crate::clear_seen::journal(&self.store, s, seen);
            }
            if seen {
                more.push(crate::clear_seen::NOTE.to_owned());
            }
        }
        // 3e53b 11-29 06:10: `why` on a result is aibd's word; a program's own result line is
        // kept without one (the hearers above heard the line as it came)
        let own = (stream == "stdout" && !self.wired && !cut)
            .then(|| {
                crate::turn_wire::result_without_why(&String::from_utf8_lossy(without_eol(raw)))
            })
            .flatten();
        // DESIGN-turn-usage: a turn's use, beside the segments under its result line's `n`
        // (the program's own line); made before the output lock, written as the line's record
        // is, just before it (b58db 12-15: a page reading on from the line finds it there)
        let turn = (stream == "stdout" && !cut && !self.wired)
            .then(|| {
                let dir = crate::output_seg::root(&self.store).join(&self.session);
                crate::turn_usage::pending(&dir, &self.session, without_eol(raw)).or_else(|| {
                    crate::turn_usage::pending_codex(&dir, &self.session, without_eol(raw))
                })
            })
            .flatten();
        // a codex turn's goes under aibd's own result line for it (the page reads it there)
        let (own_turn, shown_turn) = match turn {
            Some(t) if t.after_shown() => (None, Some(t)),
            t => (t, None),
        };
        let mut st = self.st.lock().unwrap_or_else(|e| e.into_inner());
        let _ = match &own {
            Some(l) => self.keep(&mut st, stream, l.as_bytes(), cut, own_turn.as_ref()),
            None => self.keep(&mut st, stream, raw, cut, own_turn.as_ref()),
        };
        for l in &more {
            // counted against the session's cap as a line of its own
            let result = l.contains("\"type\":\"result\"");
            let t = shown_turn.as_ref().filter(|_| result);
            let _ = self.keep(&mut st, stream, l.as_bytes(), false, t);
        }
        drop(st);
    }

    /// One line under the lock: into the segments, and, when it is what the seat says, as an
    /// event too while [`MAX_TALK`] lasts (its end counts as one byte).
    /// The record's `n` in the segments, when it went there.
    /// `turn`: the line's turn, written beside it just before it.
    fn keep(
        &self,
        st: &mut State,
        stream: &'static str,
        raw: &[u8],
        cut: bool,
        turn: Option<&crate::turn_usage::Pending>,
    ) -> Option<i64> {
        let b = without_eol(raw);
        // T80: known key formats never reach the store or a segment
        let text = crate::secret_mask::mask(&String::from_utf8_lossy(b)).into_owned();
        let at_n = st.seg.as_mut().and_then(|w| {
            w.append_then(
                LINE,
                serde_json::json!({"stream": stream, "line": text, "cut": cut}),
                |n| {
                    if let Some(t) = turn {
                        t.write(n);
                    }
                },
            )
        });
        if st.silent || !(stream == "stdout" && says(b, cut)) {
            return at_n;
        }
        let n = u64::try_from(text.len())
            .unwrap_or(u64::MAX)
            .saturating_add(1);
        if st.talk.saturating_add(n) > MAX_TALK {
            st.silent = true;
            let kept = st.talk;
            self.full(st, stream, "all", kept, MAX_TALK);
            return at_n;
        }
        st.talk += n;
        self.store_line(st, stream, &text, cut);
        at_n
    }

    fn store_line(&self, st: &mut State, stream: &'static str, text: &str, cut: bool) {
        self.write(
            st,
            LINE,
            serde_json::json!({"stream": stream, "line": text, "cut": cut}),
        );
    }

    /// What is no longer kept as events from here on (`all`; an older aibd also wrote `details`).
    fn full(&self, st: &mut State, stream: &'static str, what: &str, kept: u64, max: u64) {
        self.write(
            st,
            "session.output_truncated",
            serde_json::json!({"id": self.session, "stream": stream, "what": what,
                "kept_bytes": kept, "max_bytes": max}),
        );
    }

    fn closed(&self, stream: &'static str, why: &str) {
        let mut st = self.st.lock().unwrap_or_else(|e| e.into_inner());
        let p = serde_json::json!({"id": self.session, "stream": stream, "why": why});
        if let Some(w) = st.seg.as_mut() {
            w.append("session.output_closed", p.clone());
        }
        self.write(&mut st, "session.output_closed", p);
        st.closed = st.closed.saturating_add(1);
        if st.closed >= 2 {
            if let Some(w) = st.seg.as_mut() {
                w.close();
            }
        }
    }
}

/// Whether a stdout line is what the seat says: an `assistant` line with a text of its own, or
/// the `result` that ends a turn. A tool's use, its result, a thought and the program's own lines
/// are not. A line cut at [`MAX_LINE`] cannot be parsed and is read by its start.
fn says(line: &[u8], cut: bool) -> bool {
    if cut {
        const TEXT: &[u8] = b"\"content\":[{\"type\":\"text\"";
        return crate::turns::ends_turn(line, true)
            || (line.starts_with(b"{\"type\":\"assistant\"")
                && line[..line.len().min(MAX_BASE64)]
                    .windows(TEXT.len())
                    .any(|w| w == TEXT));
    }
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(line) else {
        return false;
    };
    match v.get("type").and_then(serde_json::Value::as_str) {
        Some("result") => true,
        Some("assistant") => v
            .pointer("/message/content")
            .and_then(serde_json::Value::as_array)
            .is_some_and(|c| {
                c.iter().any(|b| {
                    b.get("type").and_then(serde_json::Value::as_str) == Some("text")
                        && b.get("text")
                            .and_then(serde_json::Value::as_str)
                            .is_some_and(|t| !t.trim().is_empty())
                })
            }),
        _ => false,
    }
}

/// Takes the pictures and files out of a line as it is read (Andy 12-10: a seat that looked at
/// pictures filled its store with them, and its answers were no longer stored). A tool's result
/// holds them as base64 under `data` or `base64`, often twice; a value there longer than
/// [`MAX_BASE64`] becomes `left out: <n> bytes`, the kind beside it (`media_type`) stays, the line
/// stays JSON, and however long the value is it is never held. The same words inside a string
/// (`\"data\":\"`, text a tool printed) are not a key and stay. An `assistant` line is not touched.
#[derive(Default)]
struct NoBase64 {
    /// Where in the line kept so far the value now read starts, and its bytes so far.
    run: Option<(usize, usize)>,
    /// The byte before was a backslash, in a value already too long.
    escaped: bool,
}

impl NoBase64 {
    /// One byte of the line into `out`; `false`: there is no room for it within `cap`. The first
    /// [`MAX_BASE64`] bytes of a value are held past `cap` until it is known to be short.
    fn push(&mut self, out: &mut Vec<u8>, b: u8, cap: usize) -> bool {
        if let Some((at, n)) = self.run {
            // a value too long goes whole, to its closing quote: what is left of one could be a
            // key without the start the mask knows it by (afb95 12-11 L1)
            let long = n > MAX_BASE64;
            let inside = if long {
                b != b'\n' && (b != b'"' || self.escaped)
            } else {
                b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=')
            };
            self.escaped = long && b == b'\\' && !self.escaped;
            if inside {
                self.run = Some((at, n.saturating_add(1)));
                if n < MAX_BASE64 {
                    out.push(b);
                }
                return true;
            }
            if !self.end(out, cap) {
                return false;
            }
        }
        if out.len() >= cap {
            return false;
        }
        out.push(b);
        if b == b'"'
            && (out.ends_with(b"\"data\":\"") || out.ends_with(b"\"base64\":\""))
            && !out.starts_with(b"{\"type\":\"assistant\"")
        {
            self.run = Some((out.len(), 0));
        }
        true
    }

    /// The value being read has ended: a long one is said by its size. `false`: what is there now
    /// did not fit in `cap` and was cut to it.
    fn end(&mut self, out: &mut Vec<u8>, cap: usize) -> bool {
        if let Some((at, n)) = self.run.take() {
            if n > MAX_BASE64 {
                out.truncate(at);
                out.extend_from_slice(format!("left out: {} bytes", n / 4 * 3).as_bytes());
            }
        }
        let fits = out.len() <= cap;
        out.truncate(cap);
        fits
    }
}

/// A line without its end: `\n`, or `\r\n` (Windows programs), never more.
/// 39ac5 12-16 (「接受了又死掉」): `why` of a session whose program said, on stderr, that the
/// conversation it was started for is still held (`Error: Session ID <id> is already in use.`,
/// claude 2.1.347 / 2.1.348 and grok, measured by Andy's Claude Code 12-16).
pub const SESSION_IN_USE: &str = "session_in_use";

/// Sessions whose stderr said [`SESSION_IN_USE`], until their end takes it ([`take_why`]).
static IN_USE: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Most sessions kept in [`IN_USE`] at once (each is taken at its end; a bound all the same).
const IN_USE_MAX: usize = 64;

/// Whether one stderr line is the program saying the conversation is still held: the whole
/// line, so a line that only quotes it is not.
fn says_session_in_use(line: &[u8]) -> bool {
    let l = String::from_utf8_lossy(line);
    let l = l.trim();
    l.strip_prefix("Error: Session ID ")
        .and_then(|r| r.strip_suffix('.').or(Some(r)))
        .and_then(|r| r.strip_suffix(" is already in use"))
        .is_some_and(|id| !id.is_empty() && !id.contains(char::is_whitespace))
}

fn heard_session_in_use(session: &str) {
    let mut v = IN_USE.lock().unwrap_or_else(|e| e.into_inner());
    if !v.iter().any(|s| s == session) {
        if v.len() >= IN_USE_MAX {
            v.remove(0);
        }
        v.push(session.to_owned());
    }
}

/// At a session's end: its `why` heard on its output, if any, taken (asked once per end).
pub fn take_why(session: &str) -> Option<&'static str> {
    let mut v = IN_USE.lock().unwrap_or_else(|e| e.into_inner());
    let at = v.iter().position(|s| s == session)?;
    v.remove(at);
    Some(SESSION_IN_USE)
}

fn without_eol(raw: &[u8]) -> &[u8] {
    let mut b = raw;
    if let Some(x) = b.strip_suffix(b"\n") {
        b = x;
    }
    if let Some(x) = b.strip_suffix(b"\r") {
        b = x;
    }
    b
}

/// Read up to and including the next `\n`, without its pictures ([`NoBase64`]),
/// keeping at most `cap` bytes in `out` (empty when called); the rest of an
/// over-long line is read and dropped. Returns the bytes consumed (0 = end of
/// stream) and whether the line was cut.
pub fn read_line_capped<R: BufRead>(
    r: &mut R,
    out: &mut Vec<u8>,
    cap: usize,
) -> std::io::Result<(usize, bool)> {
    let mut total = 0usize;
    let mut cut = false;
    let mut pictures = NoBase64::default();
    loop {
        let (used, done) = {
            let avail = match r.fill_buf() {
                Ok(b) => b,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            };
            if avail.is_empty() {
                return Ok((total, !pictures.end(out, cap) || cut));
            }
            let (chunk, done) = match avail.iter().position(|b| *b == b'\n') {
                Some(i) => (&avail[..=i], true),
                None => (avail, false),
            };
            for b in chunk {
                if cut || !pictures.push(out, *b, cap) {
                    cut = true;
                    break;
                }
            }
            (chunk.len(), done)
        };
        r.consume(used);
        total += used;
        if done {
            return Ok((total, cut));
        }
    }
}

fn pump(sink: &Sink, stream: &'static str, r: Box<dyn Read + Send>) {
    let mut r = BufReader::with_capacity(64 * 1024, r);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match read_line_capped(&mut r, &mut buf, MAX_LINE) {
            Ok((0, _)) => return sink.closed(stream, "eof"),
            Ok((_, cut)) => sink.line(stream, &buf, cut),
            Err(_) => return sink.closed(stream, "read_error"),
        }
    }
}

/// Start one reader thread per stream. If a thread cannot be started its
/// stream is closed at once with `why: reader_not_started` (the program then
/// gets EPIPE on that stream rather than blocking).
pub fn start(store: Arc<Store>, session_id: &str, out: crate::platform::session::Output) {
    start_with(store, session_id, out, None, None, false);
}

/// [`start`], telling `on_stdout` each stdout line and keeping after it what `more` makes of it.
pub fn start_with(
    store: Arc<Store>,
    session_id: &str,
    out: crate::platform::session::Output,
    on_stdout: Option<OnLine>,
    more: Option<More>,
    wired: bool,
) {
    let seg = crate::output_seg::session_dir(&store, session_id)
        .map(|_| crate::output_seg::Writer::new(store.clone(), session_id));
    if seg.is_none() {
        tracing::error!(session = %session_id, "session id names no output folder: output not stored");
    }
    let sink = Arc::new(Sink {
        store,
        session: session_id.to_owned(),
        agg: aggregate_id(session_id),
        st: Mutex::new(State {
            seg,
            ..State::default()
        }),
        on_stdout,
        more,
        wired,
    });
    for (stream, r) in [("stdout", out.stdout), ("stderr", out.stderr)] {
        let s = sink.clone();
        let spawned = std::thread::Builder::new()
            .name(format!("aibd-session-{stream}"))
            .spawn(move || pump(&s, stream, r));
        if spawned.is_err() {
            sink.closed(stream, "reader_not_started");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SID: &str = "s_0123456789abcdef";

    /// A sink's state whose segments are beside `store` on a disk with room.
    fn state(store: &Arc<Store>) -> Mutex<State> {
        Mutex::new(State {
            seg: Some(crate::output_seg::Writer::with_free(
                store.clone(),
                SID,
                crate::output_seg::root(store).join(SID),
                Box::new(|_: &std::path::Path| Some(100 * 1024 * 1024 * 1024)),
            )),
            ..State::default()
        })
    }

    /// The records in the session's segments, in order: (type, stream, line).
    fn in_segments(store: &Store) -> Vec<(String, String, String)> {
        let dir = crate::output_seg::session_dir(store, SID).unwrap();
        let Some(told) = crate::output_seg::told(store, SID).unwrap() else {
            return Vec::new();
        };
        let segs = crate::output_seg::segments(&dir, &told, true);
        let hi = crate::output_seg::last_n(&segs);
        crate::output_seg::records(&dir, &segs, 1, hi)
            .iter()
            .map(|v| {
                (
                    v["type"].as_str().unwrap_or_default().to_owned(),
                    v["payload"]["stream"]
                        .as_str()
                        .unwrap_or_default()
                        .to_owned(),
                    v["payload"]["line"].as_str().unwrap_or_default().to_owned(),
                )
            })
            .collect()
    }

    /// The stdout and stderr lines in the segments, in order.
    fn seg_lines(store: &Store) -> Vec<String> {
        in_segments(store)
            .into_iter()
            .filter(|(t, _, _)| t == LINE)
            .map(|(_, _, l)| l)
            .collect()
    }

    fn lines(input: &[u8], cap: usize) -> Vec<(Vec<u8>, usize, bool)> {
        let mut r = BufReader::with_capacity(4, input);
        let mut out = Vec::new();
        loop {
            let mut b = Vec::new();
            let (n, cut) = read_line_capped(&mut r, &mut b, cap).unwrap_or((0, false));
            if n == 0 {
                return out;
            }
            out.push((b, n, cut));
        }
    }

    /// ebab8 11-29 04:53 (甲): what `more` makes of a stdout line is kept right after it, a
    /// stdout line of the same sequence; a line it makes nothing of and a stderr line get none;
    /// the hearer of stdout hears the program's own lines only.
    #[test]
    fn what_more_makes_of_a_stdout_line_is_kept_right_after_it() {
        let d = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(&d.path().join("db.sqlite")).unwrap());
        let heard = Arc::new(Mutex::new(Vec::<String>::new()));
        let h = heard.clone();
        let sink = Sink {
            store: store.clone(),
            session: SID.into(),
            agg: aggregate_id(SID),
            st: state(&store),
            on_stdout: Some(Box::new(move |l: &[u8], _: bool| {
                h.lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(l).into_owned());
            })),
            more: Some(Box::new(|l: &[u8], _: bool| {
                if l == b"own" {
                    vec!["again".to_owned()]
                } else {
                    Vec::new()
                }
            })),
            wired: false,
        };
        sink.line("stdout", b"own\n", false);
        sink.line("stdout", b"other\n", false);
        sink.line("stderr", b"own\n", false);
        let kept: Vec<String> = in_segments(&store)
            .iter()
            .enumerate()
            .map(|(i, (_, stream, line))| format!("{} {stream} {line}", i + 1))
            .collect();
        assert_eq!(
            kept,
            [
                "1 stdout own",
                "2 stdout again",
                "3 stdout other",
                "4 stderr own"
            ],
            "reason: made_line_not_kept_after_its_own"
        );
        assert_eq!(
            *heard.lock().unwrap(),
            ["own", "other"],
            "reason: made_line_heard_as_the_programs"
        );
    }

    /// The stdout lines kept of `lines` given to a sink of a seat whose stdout is its program's
    /// own (`wired` false) or aibd's wire's (`wired` true), and what the hearer heard.
    fn kept_and_heard(wired: bool, lines: &[(&str, bool)]) -> (Vec<String>, Vec<String>) {
        let d = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(&d.path().join("db.sqlite")).unwrap());
        let heard = Arc::new(Mutex::new(Vec::<String>::new()));
        let h = heard.clone();
        let sink = Sink {
            store: store.clone(),
            session: SID.into(),
            agg: aggregate_id(SID),
            st: state(&store),
            on_stdout: Some(Box::new(move |l: &[u8], _: bool| {
                h.lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(l).into_owned());
            })),
            more: None,
            wired,
        };
        for (l, cut) in lines {
            let raw = format!("{l}\r\n");
            sink.line("stdout", raw.as_bytes(), *cut);
        }
        let kept = seg_lines(&store);
        let heard = heard.lock().unwrap().clone();
        (kept, heard)
    }

    /// 3e53b 11-29 06:10: a seat whose stdout is its program's own (a Claude seat) has a
    /// result line kept without `why`, whatever the word, so nothing printed in the seat reads
    /// to the page as aibd's 「額度用完」; the hearers hear the line as it came, every other line
    /// is kept as it came, and a seat of aibd's own wire keeps the word its wire said.
    #[test]
    fn a_programs_own_result_line_is_kept_without_why() {
        let said = r#"{"type":"result","is_error":true,"result":"x","why":"provider_quota"}"#;
        let plain = r#"{"type":"result","is_error":false,"result":"why not"}"#;
        let talk = r#"{"type":"assistant","why":"provider_quota"}"#;
        let (kept, heard) = kept_and_heard(false, &[(said, false), (plain, false), (talk, false)]);
        assert_eq!(kept.len(), 3, "{kept:?}");
        let v: serde_json::Value = serde_json::from_str(&kept[0]).unwrap();
        assert!(v.get("why").is_none(), "reason: programs_why_kept {v}");
        assert_eq!(v["result"], "x", "reason: result_changed {v}");
        assert_eq!(v["is_error"], true, "reason: result_changed {v}");
        assert_eq!(kept[1..], [plain, talk], "reason: other_line_changed");
        assert_eq!(heard, [said, plain, talk], "reason: hearer_heard_changed");
        // aibd's own wire said it: kept as said
        let (kept, _) = kept_and_heard(true, &[(said, false)]);
        assert_eq!(kept, [said], "reason: wires_why_lost");
        // a line cut at the cap is not a whole line: kept as the rest of it is
        let (kept, _) = kept_and_heard(false, &[(said, true)]);
        assert_eq!(kept, [said], "reason: cut_line_changed");
    }

    /// The store and a sink of a seat whose stdout is its program's own.
    fn a_seat() -> (tempfile::TempDir, Arc<Store>, Sink) {
        let d = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(&d.path().join("db.sqlite")).unwrap());
        let sink = Sink {
            store: store.clone(),
            session: SID.into(),
            agg: aggregate_id(SID),
            st: state(&store),
            on_stdout: None,
            more: None,
            wired: false,
        };
        (d, store, sink)
    }

    /// What was stored, in order: a line's text, or `full: <what> <kept>/<max>`.
    fn stored(store: &Store) -> Vec<String> {
        store
            .events_of(&aggregate_id("s_0123456789abcdef"), 0, 1000)
            .unwrap()
            .iter()
            .map(|e| match e.event_type.as_str() {
                "session.output_truncated" => format!(
                    "full: {} {}/{}",
                    e.payload["what"].as_str().unwrap_or_default(),
                    e.payload["kept_bytes"],
                    e.payload["max_bytes"]
                ),
                _ => e.payload["line"].as_str().unwrap_or_default().to_owned(),
            })
            .collect()
    }

    const TOOL: &str = r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t","content":"x"}]}}"#;
    const USE: &str = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t","name":"Read","input":{}}]}}"#;
    const THOUGHT: &str =
        r#"{"type":"assistant","message":{"content":[{"type":"thinking","thinking":"x"}]}}"#;
    const ANSWER: &str =
        r#"{"type":"assistant","message":{"content":[{"type":"text","text":"the answer"}]}}"#;
    const DONE: &str = r#"{"type":"result","is_error":false,"result":"the answer"}"#;

    /// 001c4 12-11 (DECISION-seat-output-no-cap): 32 MB is no longer a bound. Every line goes to
    /// the segments; the events keep only what the seat says, for an older aibd.
    #[test]
    fn every_line_is_kept_and_the_events_keep_what_the_seat_says() {
        let (_d, store, sink) = a_seat();
        for l in [TOOL, USE, THOUGHT, "plain", ANSWER, TOOL, DONE] {
            sink.line("stdout", l.as_bytes(), false);
        }
        sink.line("stderr", ANSWER.as_bytes(), false);
        assert_eq!(
            seg_lines(&store),
            [TOOL, USE, THOUGHT, "plain", ANSWER, TOOL, DONE, ANSWER],
            "reason: line_not_in_segment"
        );
        assert_eq!(stored(&store), [ANSWER, DONE], "reason: talk_copy_wrong");
    }

    /// r46 (afb95 REVIEW-r46-gems-slash-reset R4 / R5, DESIGN-conversation-reset r3): a line of
    /// the program's naming itself aibd's never reaches a segment or the store, on either
    /// stream; aibd's own note follows claude's reset only after aibd's own /clear, once.
    #[test]
    fn a_seats_aibd_line_is_never_kept_and_aibds_note_follows_its_own_clear_only() {
        let (_d, store, mut sink) = a_seat();
        // a session of its own on the shared board (the segments stay SID's)
        sink.session = "s_out_reset_r46".into();
        crate::usage::board().bind(&sink.session, Some("seat_out_reset"));
        let note = crate::clear_seen::NOTE;
        sink.line("stdout", note.as_bytes(), false);
        sink.line("stderr", note.as_bytes(), false);
        sink.line(
            "stdout",
            br#"{"type":"aibd_note","note":"clear_seen","x":"cut"#,
            true,
        );
        assert!(seg_lines(&store).is_empty(), "reason: forged_stored");
        let reset = r#"{"type":"conversation_reset","trigger":"clear","session_id":"x"}"#;
        sink.line("stdout", reset.as_bytes(), false);
        assert_eq!(seg_lines(&store), [reset], "reason: note_not_caused");
        crate::clear_seen::typed("seat_out_reset", std::time::Instant::now());
        sink.line("stdout", reset.as_bytes(), false);
        sink.line("stdout", reset.as_bytes(), false);
        assert_eq!(
            seg_lines(&store),
            [reset, reset, note, reset],
            "reason: note_wrong"
        );
    }

    /// Andy 12-10 (5b560): 34 MB of tool output stopped the store and the answer after it was
    /// lost. Through the readers a session has, read back from the store opened again: every tool
    /// line, the answer after them, both streams' ends, and the segments closed and whole.
    #[test]
    fn thirty_four_mb_and_the_answer_after_it_read_back() {
        let d = tempfile::tempdir().unwrap();
        let db = d.path().join("db.sqlite");
        let store = Arc::new(Store::open(&db).unwrap());
        let long = TOOL.replace('x', &"b ".repeat(120 * 1024));
        let mut out = format!("{long}\n").repeat(144);
        out += &format!("{ANSWER}\n{DONE}\n");
        let out = crate::platform::session::Output {
            stdout: Box::new(std::io::Cursor::new(out)),
            stderr: Box::new(std::io::empty()),
        };
        start(store.clone(), SID, out);
        // each reader lets go of the store when its stream has ended
        while Arc::strong_count(&store) > 1 {
            std::thread::yield_now();
        }
        drop(store);
        let store = Store::open(&db).unwrap();
        let got = seg_lines(&store);
        assert_eq!(
            got.iter().filter(|l| **l == long).count(),
            144,
            "reason: tool_lines_lost"
        );
        assert_eq!(got[144..], [ANSWER, DONE], "reason: answer_lost");
        let closed = in_segments(&store)
            .iter()
            .filter(|(t, _, _)| t == "session.output_closed")
            .count();
        assert_eq!(closed, 2, "reason: stream_end_not_kept");
        let dir = crate::output_seg::session_dir(&store, SID).unwrap();
        let told = crate::output_seg::told(&store, SID).unwrap().unwrap();
        let segs = crate::output_seg::segments(&dir, &told, false);
        assert!(
            segs.len() >= 4,
            "reason: not_cut_in_segments {}",
            segs.len()
        );
        assert!(
            segs.iter()
                .all(|s| s.state == crate::output_seg::State::Closed),
            "reason: segment_not_closed"
        );
        // the events: what the seat said, and each stream's end (in the order the streams ended)
        let said: Vec<String> = stored(&store)
            .into_iter()
            .filter(|l| !l.is_empty())
            .collect();
        assert_eq!(said, [ANSWER, DONE], "reason: talk_copy_wrong");
    }

    /// What the seat says has a bound of its own: reached, one more event says so, and nothing
    /// is stored after it.
    #[test]
    fn what_the_seat_says_stops_at_its_own_bound() {
        let (_d, store, sink) = a_seat();
        let room = u64::try_from(ANSWER.len() + 1).unwrap();
        sink.st.lock().unwrap().talk = MAX_TALK - room;
        for _ in 0..3 {
            sink.line("stdout", ANSWER.as_bytes(), false);
        }
        sink.line("stdout", DONE.as_bytes(), false);
        assert_eq!(
            stored(&store),
            [
                ANSWER.to_owned(),
                format!("full: all {MAX_TALK}/{MAX_TALK}")
            ],
            "reason: talk_not_bounded"
        );
        assert_eq!(
            seg_lines(&store),
            [ANSWER, ANSWER, ANSWER, DONE],
            "reason: segments_bound_by_talk"
        );
    }

    /// An answer or a result over the line's cap is still what the seat says; a long tool use is
    /// not, though its text says the words.
    #[test]
    fn a_cut_line_is_told_by_its_start() {
        let text = br#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"aaa"#;
        let tool = br#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","input":{"x":"\"content\":[{\"type\":\"text\""#;
        assert!(says(text, true), "reason: long_answer_lost");
        assert!(
            says(br#"{"type":"result","result":"aaa"#, true),
            "reason: long_result_lost"
        );
        assert!(!says(tool, true), "reason: long_tool_use_kept");
        assert!(
            !says(
                br#"{"type":"user","message":{"content":[{"type":"text""#,
                true
            ),
            "reason: tool_text_kept"
        );
        // an empty text says nothing
        assert!(
            !says(
                br#"{"type":"assistant","message":{"content":[{"type":"text","text":" "}]}}"#,
                false
            ),
            "reason: empty_text_kept"
        );
    }

    /// 5b560 12-10: one line with a 1 MB picture, twice as Claude's Read prints it. Neither is
    /// stored, its kind and size are, and the line is whole JSON.
    #[test]
    fn a_picture_in_a_tool_result_is_left_out() {
        let pic = "iVBORw0KGgo+/A==".repeat(64 * 1024);
        let raw = format!(
            r#"{{"type":"user","message":{{"content":[{{"tool_use_id":"t","type":"tool_result","content":[{{"type":"image","source":{{"type":"base64","data":"{pic}","media_type":"image/png"}}}}]}}]}},"tool_use_result":{{"type":"image","file":{{"base64":"{pic}","type":"image/png"}}}}}}"#
        );
        let (_d, store, sink) = a_seat();
        pump(
            &sink,
            "stdout",
            Box::new(std::io::Cursor::new(format!("{raw}\nnext\n"))),
        );
        let kept = seg_lines(&store);
        let v: serde_json::Value = serde_json::from_str(&kept[0]).expect("reason: line_not_json");
        let size = format!("left out: {} bytes", pic.len() / 4 * 3);
        let block = &v["message"]["content"][0];
        assert_eq!(block["tool_use_id"], "t");
        assert_eq!(
            block["content"][0]["type"], "image",
            "the page says [圖片] by this"
        );
        assert_eq!(
            block["content"][0]["source"]["data"], size,
            "reason: picture_stored"
        );
        assert_eq!(block["content"][0]["source"]["media_type"], "image/png");
        assert_eq!(
            v["tool_use_result"]["file"]["base64"], size,
            "reason: second_copy_stored"
        );
        assert_eq!(kept[1], "next");
    }

    /// Only a long value of the two keys goes: a short one, the words inside a text a tool
    /// printed, another key and an assistant's line are as they came, and no value makes a line
    /// longer than the cap, wherever the cap falls.
    #[test]
    fn only_a_long_base64_value_is_left_out() {
        let long = "A".repeat(MAX_BASE64 + 1);
        let short = "A".repeat(MAX_BASE64);
        for (l, why) in [
            (
                format!(r#"{{"type":"user","data":"{short}"}}"#),
                "short_value_lost",
            ),
            (
                format!(r#"{{"type":"user","text":"\"data\":\"{long}\""}}"#),
                "printed_text_lost",
            ),
            (
                format!(r#"{{"type":"user","text":"{long}"}}"#),
                "other_key_lost",
            ),
            (
                format!(r#"{{"type":"assistant","data":"{long}"}}"#),
                "assistant_line_changed",
            ),
        ] {
            assert_eq!(
                lines(l.as_bytes(), MAX_LINE),
                [(l.clone().into_bytes(), l.len(), false)],
                "reason: {why}"
            );
        }
        let l = format!(r#"{{"type":"user","data":"{long}","z":1}}"#);
        let want = br#"{"type":"user","data":"left out: 3072 bytes","z":1}"#;
        for cap in [want.len(), want.len() - 1, 30, 23, 22] {
            let got = lines(l.as_bytes(), cap);
            let fits = cap >= want.len();
            assert_eq!(
                got,
                [(want[..cap.min(want.len())].to_vec(), l.len(), !fits)],
                "reason: cap_not_held at {cap}"
            );
        }
        let s = format!(r#"{{"type":"user","data":"{short}"}}"#);
        assert_eq!(
            lines(s.as_bytes(), 100),
            [(s.as_bytes()[..100].to_vec(), s.len(), true)],
            "reason: short_value_past_the_cap"
        );
        // what is not base64 after a long run of it goes too, to the value's own end: a key there
        // (its start read as base64, the mask blind to the rest), an escaped quote, a backslash
        for rest in [
            "/ghp_0123456789abcdefghijABCDEFGHIJ012345",
            r#"-a\"b"#,
            r"-\\",
        ] {
            let l = format!(r#"{{"type":"user","data":"{long}{rest}","z":1}}"#);
            let got = lines(l.as_bytes(), MAX_LINE);
            let v: serde_json::Value =
                serde_json::from_slice(&got[0].0).expect("reason: line_not_json");
            let d = v["data"].as_str().unwrap();
            assert!(
                d.starts_with("left out: ") && d.ends_with(" bytes"),
                "reason: rest_of_the_value_kept {d}"
            );
            assert_eq!(v["z"], 1, "reason: more_than_the_value_lost");
        }
        // a line that ends inside one ends there: the next line is whole
        let two = format!("{{\"data\":\"{long}-\nnext");
        assert_eq!(
            lines(two.as_bytes(), MAX_LINE)[1].0,
            b"next",
            "reason: next_line_lost"
        );
        // the stream ends inside a long value
        let e = format!(r#"{{"type":"user","data":"{long}"#);
        assert_eq!(
            lines(e.as_bytes(), MAX_LINE),
            [(
                br#"{"type":"user","data":"left out: 3072 bytes"#.to_vec(),
                e.len(),
                false
            )],
            "reason: value_at_the_end_kept"
        );
    }

    #[test]
    fn lines_are_split_on_newline_across_small_buffers() {
        let got = lines(b"one\ntwo\r\nlast", 100);
        assert_eq!(
            got,
            vec![
                (b"one\n".to_vec(), 4, false),
                (b"two\r\n".to_vec(), 5, false),
                (b"last".to_vec(), 4, false),
            ]
        );
    }

    #[test]
    fn an_over_long_line_is_cut_and_the_rest_dropped_not_split() {
        let got = lines(b"abcdefghij\nnext\n", 4);
        assert_eq!(
            got,
            vec![(b"abcd".to_vec(), 11, true), (b"next".to_vec(), 5, true)]
        );
        // "next\n" is 5 bytes: cut at 4, the newline is dropped too
    }

    /// 1ced7 Windows run 11-15: Windows programs end lines with `\r\n`; the
    /// stored line has neither byte, and a last line without one is kept.
    #[test]
    fn windows_line_ends_are_dropped_from_the_stored_line() {
        let got: Vec<Vec<u8>> = lines(b"PING 127.0.0.1\r\n\r\nlast", 100)
            .into_iter()
            .map(|(b, _, _)| without_eol(&b).to_vec())
            .collect();
        assert_eq!(
            got,
            vec![b"PING 127.0.0.1".to_vec(), b"".to_vec(), b"last".to_vec()]
        );
        // only one line end comes off: a lone \r inside the text stays
        assert_eq!(without_eol(b"a\rb\n"), b"a\rb");
    }

    #[test]
    fn empty_input_is_end_of_stream() {
        assert!(lines(b"", 10).is_empty());
    }

    #[test]
    fn the_output_aggregate_is_per_session() {
        assert_eq!(aggregate_id("s_1"), "s_1/output");
    }

    /// 39ac5 12-16: only the program's whole line says it; a line that quotes it, another
    /// error, or the line without an id does not.
    #[test]
    fn a_held_conversation_is_heard_only_from_the_whole_line() {
        for yes in [
            "Error: Session ID 0b1c2d3e-0000-4000-8000-000000000001 is already in use.",
            "Error: Session ID 0b1c2d3e-0000-4000-8000-000000000001 is already in use",
            "  Error: Session ID abc is already in use.\r",
        ] {
            assert!(
                says_session_in_use(yes.as_bytes()),
                "reason: not_heard {yes}"
            );
        }
        for no in [
            "Error: Session ID  is already in use.",
            "Error: Session ID a b is already in use.",
            "Error: Session ID abc is not in use.",
            "Error: Session ID abc",
            "Error: Session abc is already in use.",
            "said: Error: Session ID abc is already in use.",
            "Error: Session ID abc is already in use. Try again",
            "Error: something else went wrong.",
        ] {
            assert!(!says_session_in_use(no.as_bytes()), "reason: heard {no}");
        }
    }

    /// The why heard for a session is its end's once, and another session's is not taken.
    #[test]
    fn a_heard_why_is_taken_once_by_its_own_session() {
        heard_session_in_use("s_why_a");
        heard_session_in_use("s_why_a");
        assert_eq!(take_why("s_why_b"), None, "reason: another_sessions_why");
        assert_eq!(
            take_why("s_why_a"),
            Some(SESSION_IN_USE),
            "reason: not_taken"
        );
        assert_eq!(take_why("s_why_a"), None, "reason: taken_twice");
    }
}
