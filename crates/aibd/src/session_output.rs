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
//! - Bounds: a line over [`MAX_LINE`] bytes is cut (`cut: true`); after
//!   [`MAX_TOTAL`] bytes per session one `session.output_truncated` event is
//!   written and the rest is read and dropped (the program never blocks on a
//!   full pipe).
//! - Each stream ends with `session.output_closed {stream, why}` (`eof` or
//!   `read_error`). A detached child that keeps the pipe open keeps its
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
/// Most output stored per session, in bytes.
pub const MAX_TOTAL: u64 = 32 * 1024 * 1024;
/// The aggregate type of output events.
pub const AGGREGATE: &str = "session_output";
/// The event type of one stored line (the new-user guide asks only whether there is one).
pub const LINE: &str = "session.output";

/// The output aggregate of a session.
pub fn aggregate_id(session_id: &str) -> String {
    format!("{session_id}/output")
}

struct State {
    seq: i64,
    bytes: u64,
    truncated: bool,
    write_failed: bool,
}

/// Told every stdout line as it is read (and whether it was cut at [`MAX_LINE`]), before the
/// total cap, off the async runtime; it must not block (N-workspace: the end of a turn).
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

    fn line(&self, stream: &'static str, raw: &[u8], consumed: usize, cut: bool) {
        if stream == "stdout" {
            // N-workspace usage: the numbers only, and even past the stored cap
            crate::usage::board().observe(&self.session, without_eol(raw), &now_rfc3339());
        }
        if let (Some(f), "stdout") = (&self.on_stdout, stream) {
            f(without_eol(raw), cut);
        }
        let more = match (&self.more, stream) {
            (Some(f), "stdout") => f(without_eol(raw), cut),
            _ => Vec::new(),
        };
        // 3e53b 11-29 06:10: `why` on a result is aibd's word; a program's own result line is
        // kept without one (the hearers above heard the line as it came)
        let own = (stream == "stdout" && !self.wired && !cut)
            .then(|| {
                crate::turn_wire::result_without_why(&String::from_utf8_lossy(without_eol(raw)))
            })
            .flatten();
        let mut st = self.st.lock().unwrap_or_else(|e| e.into_inner());
        match &own {
            Some(l) => self.keep(&mut st, stream, l.as_bytes(), consumed, cut),
            None => self.keep(&mut st, stream, raw, consumed, cut),
        }
        for l in &more {
            // counted against the session's cap as a line of its own, with its end
            self.keep(&mut st, stream, l.as_bytes(), l.len() + 1, false);
        }
    }

    /// One line into the store under the lock, within the session's total cap.
    fn keep(&self, st: &mut State, stream: &'static str, raw: &[u8], consumed: usize, cut: bool) {
        if st.truncated {
            return;
        }
        let n = u64::try_from(consumed).unwrap_or(u64::MAX);
        if st.bytes.saturating_add(n) > MAX_TOTAL {
            st.truncated = true;
            let at = st.bytes;
            self.write(
                st,
                "session.output_truncated",
                serde_json::json!({"id": self.session, "stream": stream, "kept_bytes": at,
                    "max_bytes": MAX_TOTAL}),
            );
            return;
        }
        st.bytes += n;
        let b = without_eol(raw);
        // T80: known key formats never reach the store
        let text = crate::secret_mask::mask(&String::from_utf8_lossy(b)).into_owned();
        self.write(
            st,
            LINE,
            serde_json::json!({"stream": stream, "line": text, "cut": cut}),
        );
    }

    fn closed(&self, stream: &'static str, why: &str) {
        let mut st = self.st.lock().unwrap_or_else(|e| e.into_inner());
        self.write(
            &mut st,
            "session.output_closed",
            serde_json::json!({"id": self.session, "stream": stream, "why": why}),
        );
    }
}

/// A line without its end: `\n`, or `\r\n` (Windows programs), never more.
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

/// Read up to and including the next `\n`, keeping at most `cap` bytes in
/// `out`; the rest of an over-long line is read and dropped. Returns the
/// bytes consumed (0 = end of stream) and whether the line was cut.
pub fn read_line_capped<R: BufRead>(
    r: &mut R,
    out: &mut Vec<u8>,
    cap: usize,
) -> std::io::Result<(usize, bool)> {
    let mut total = 0usize;
    let mut cut = false;
    loop {
        let (used, done) = {
            let avail = match r.fill_buf() {
                Ok(b) => b,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            };
            if avail.is_empty() {
                return Ok((total, cut));
            }
            let (chunk, done) = match avail.iter().position(|b| *b == b'\n') {
                Some(i) => (&avail[..=i], true),
                None => (avail, false),
            };
            let room = cap.saturating_sub(out.len());
            if chunk.len() > room {
                out.extend_from_slice(&chunk[..room]);
                cut = true;
            } else {
                out.extend_from_slice(chunk);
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
            Ok((n, cut)) => sink.line(stream, &buf, n, cut),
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
    let sink = Arc::new(Sink {
        store,
        session: session_id.to_owned(),
        agg: aggregate_id(session_id),
        st: Mutex::new(State {
            seq: 0,
            bytes: 0,
            truncated: false,
            write_failed: false,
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
            session: "s_0123456789abcdef".into(),
            agg: aggregate_id("s_0123456789abcdef"),
            st: Mutex::new(State {
                seq: 0,
                bytes: 0,
                truncated: false,
                write_failed: false,
            }),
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
        sink.line("stdout", b"own\n", 4, false);
        sink.line("stdout", b"other\n", 6, false);
        sink.line("stderr", b"own\n", 4, false);
        let kept: Vec<String> = store
            .events_of(&aggregate_id("s_0123456789abcdef"), 0, 10)
            .unwrap()
            .iter()
            .map(|e| {
                format!(
                    "{} {} {}",
                    e.sequence,
                    e.payload["stream"].as_str().unwrap_or_default(),
                    e.payload["line"].as_str().unwrap_or_default()
                )
            })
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
            session: "s_0123456789abcdef".into(),
            agg: aggregate_id("s_0123456789abcdef"),
            st: Mutex::new(State {
                seq: 0,
                bytes: 0,
                truncated: false,
                write_failed: false,
            }),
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
            sink.line("stdout", raw.as_bytes(), raw.len(), *cut);
        }
        let kept = store
            .events_of(&aggregate_id("s_0123456789abcdef"), 0, 10)
            .unwrap()
            .iter()
            .map(|e| e.payload["line"].as_str().unwrap_or_default().to_owned())
            .collect();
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
}
