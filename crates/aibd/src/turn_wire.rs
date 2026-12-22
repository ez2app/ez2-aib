//! The turn-by-turn shell shared by the brands aibd speaks to one program per turn (grok
//! `streaming-json`, copilot `json`; 08de5 11-25, ebab8 q_cd554b24, TAKEOVER-brands §總表):
//! the seat writes Claude-style `stream-json` user lines; each one becomes a turn, whose
//! program is started through aibd's own spawn (the platform's tree and M1 lineage — a stop
//! finds what it started) with the brand's words; the program's output is translated back into
//! Claude-style `stream-json` (`assistant`, `result`) for `ctl`, `usage`, `session_output` and
//! the page. The persona card and the user's words never go in argv (`ps` shows argv to the
//! same account; Windows' command line is 32 K): a brand takes them on the turn's stdin or in
//! a prompt file — aibd's own owner-only folder, a random new name (O_EXCL, never through a
//! link), 0600, removed after the turn.
//!
//! What each brand differs in is [`Brand`]: its turn words, how the prompt goes in, and how
//! its output lines read.

use crate::lineage::Lineage;
use crate::platform::session::{
    CandidateDiag, Exit, ExitWait, Input, Output, Running, SpawnFail, SpawnFn, Spec, Stop,
    StopStatus,
};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// How a turn's prompt reaches the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptBy {
    /// Written to the turn's stdin, which is then closed.
    Stdin,
    /// Written to a private file whose path goes in the turn's words.
    File,
}

/// What one brand of turn-by-turn program differs in.
pub trait Brand: Send + 'static {
    /// The brand's name, for the error lines the shell writes (`grok spawn failed: …`).
    fn name(&self) -> &'static str;
    /// How the prompt goes in.
    fn prompt_by(&self) -> PromptBy;
    /// The words of turn `turn` after the program (the seat's own words `base[1..]` and the
    /// brand's per-turn ones); `prompt_file` is `Some` for [`PromptBy::File`].
    fn turn_args(
        &mut self,
        base: &[String],
        turn: usize,
        prompt_file: Option<&Path>,
    ) -> Vec<String>;
    /// The Claude-style lines one output line of the program becomes (none, one or more).
    fn lines(&mut self, raw: &str) -> Vec<String>;
    /// Whether the next turn goes on in this one's conversation: the brand has what names it. A
    /// turn that answered but named none is followed by a conversation that knows nothing yet.
    fn in_talk(&self) -> bool {
        true
    }
    /// The turn is stopped for a tool it used: the line that said so was not read by the brand.
    fn stopped_for_a_tool(&mut self) {}
    /// What is left to say once the turn's output closed without a `result` line.
    fn finish(&mut self) -> Vec<String>;
    /// The account the turn's program was started on (r46 afb95 M1), for a brand that reads a
    /// model refusal in its own output.
    fn opened_on(&mut self, _by: Option<String>) {}
    /// What goes on the turn's stdin for [`PromptBy::Stdin`]: the prompt itself, unless the
    /// program reads a line of its own shape (agy: one `{"event":"user",…}` JSON line).
    fn stdin_text(&self, prompt: &str) -> String {
        prompt.to_owned()
    }
    /// The turn must end now (asked after each output line, before what that line became is
    /// written): its tree is stopped and the rest of its output dropped (3e53b REVIEW-agy
    /// bf196d8e M1: agy's first event is not a `strict` init, so its tools may run unasked).
    fn stop_turn(&self) -> bool {
        false
    }
    /// The tools this brand's seats may be seen to use, by the program's own names. Anything
    /// else named in its output ends the turn ([`tool_unlisted`]); a program's update that
    /// brings a new tool is met the same way.
    fn tools(&self) -> &'static [&'static str];
    /// The tool one output line says the program uses, `None` for a line that is about none. A
    /// line that is about a tool and does not say which is answered with [`UNNAMED`]. A plain
    /// function: the thread that reads the output asks it, whatever the turn is busy with.
    fn tool_used(&self) -> fn(&Value) -> Option<String>;
    /// A turn is over, however it ended: take away what the program may have left for this
    /// conversation outside the seat's folder (`env` is what it ran with), only when its
    /// programs are `gone`. What is there and stays is said to the person in the answer.
    fn clear_after_turn(
        &self,
        _env: &[(std::ffi::OsString, std::ffi::OsString)],
        _gone: bool,
    ) -> Option<String> {
        None
    }
}

/// What [`Brand::tool_used`] answers for a tool with no name: on no brand's list.
pub const UNNAMED: &str = "unnamed";

/// The tool the output line `raw` says is used though it is not on the brand's list, as a page
/// may show it (afb95 REVIEW-agy-1529-schedule-swarm A; 001c4 12-12). Measured on agy 1.5.29:
/// timers (`schedule`), `swarm` and subagents run whatever the deny rules say, and a repeating
/// timer keeps the turn from ending. Seen here, the turn's tree is stopped at once; stopped at
/// that line, none of the three left anything behind.
fn tool_unlisted(tools: &[&str], used: fn(&Value) -> Option<String>, raw: &str) -> Option<String> {
    let v = serde_json::from_str::<Value>(raw.trim()).ok()?;
    let tool = used(&v)?;
    (!tools.contains(&tool.as_str())).then(|| {
        let shown: String = tool
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || "._-: ".contains(*c))
            .take(40)
            .collect();
        if shown.trim().is_empty() {
            UNNAMED.to_owned()
        } else {
            shown
        }
    })
}

/// Optional macOS `work` sandbox configuration for a `grok` or `copilot` seat.
#[derive(Clone)]
pub enum TurnWork {
    Grok {
        state_dir: PathBuf,
        auth_path: PathBuf,
        tmp_dir: PathBuf,
        tunnel_port: u16,
        macos: String,
    },
    Copilot {
        copilot_home: PathBuf,
        tmp_dir: PathBuf,
        tunnel_port: u16,
        macos: String,
    },
}

/// How a turn's program is started: through aibd's own spawn, never a bare `Command`
/// (condition 2), and where a prompt file goes (condition 3).
#[derive(Clone)]
pub struct Turns {
    pub spawn: SpawnFn,
    pub lineage: Option<Arc<Lineage>>,
    /// aibd's own folder for prompt files, owner only ([`crate::platform::create_private_dir`]),
    /// never the shared temp folder.
    pub prompt_dir: PathBuf,
    /// The seat's gate run again on each turn's words before it starts: the program starts
    /// anew and reads its set-up again every turn, so what was added after the seat opened (an
    /// MCP server, a hook, a plugin, another version) is found before that turn (3e53b M1).
    pub check: fn(&Spec) -> Result<(), String>,
    /// A folder aibd made for this seat alone (copilot's own home, DESIGN-copilot-seat-home):
    /// removed with everything in it when the seat ends.
    pub own_dir: Option<PathBuf>,
    /// How long one turn may take ([`TURN_LIMIT`]; a test's is shorter).
    pub limit: Duration,
}

/// The longest one turn may take; then its tree is stopped. A program that waits for something
/// of its own (agy: a timer that repeats) would else keep the turn, and the account's quota,
/// without an end.
pub const TURN_LIMIT: Duration = Duration::from_secs(10 * 60);

/// Extract the plain user text from one Claude-style `stream-json` user line.
pub fn user_text(line: &[u8]) -> Option<String> {
    let v: Value = serde_json::from_slice(line).ok()?;
    let msg = v.get("message")?;
    let content = msg.get("content")?;
    if let Some(s) = content.as_str() {
        return Some(s.to_owned());
    }
    let arr = content.as_array()?;
    let mut out = String::new();
    for b in arr {
        if b.get("type").and_then(Value::as_str) == Some("text") {
            if let Some(t) = b.get("text").and_then(Value::as_str) {
                if !out.is_empty() {
                    out.push('\n');
                }
                out.push_str(t);
            }
        }
    }
    (!out.is_empty()).then_some(out)
}

/// The first line of every turn's prompt. grok 1.0.70 runs a prompt file whose first line is a
/// slash command as that command, on this machine, without the model (`/hooks-list` listed
/// the user's 22 hooks; measured signed in, EVIDENCE-brand-grok-08de5-1125 §M2), and its
/// commands include `hooks-add` and `always-approve`; on a later line it is only text. copilot
/// 1.0.115 reads a slash on stdin as text (EVIDENCE-brand-copilot §斜線) and gets the same
/// line. The user's words, the persona card or a handoff note an AI wrote never come first.
pub const PROMPT_OPENER: &str = "Message from the aibd seat:";

/// What a turn's program is given: [`PROMPT_OPENER`], then the prompt.
pub fn prompt_text(prompt: &str) -> String {
    format!("{PROMPT_OPENER}\n{prompt}")
}

/// The turn's prompt: the persona card before the user's words on the first turn only.
pub fn turn_prompt(persona: Option<&str>, prompt: &str, is_first: bool) -> String {
    match persona.filter(|p| is_first && !p.is_empty()) {
        Some(p) => format!("{p}\n\n{prompt}"),
        None => prompt.to_owned(),
    }
}

/// How long a turn's stop may wait for the tree after its output closed.
const TURN_GRACE: Duration = Duration::from_secs(2);
/// How long the end of a turn waits for its root's exit after its output closed.
const TURN_EXIT_WAIT: Duration = Duration::from_secs(5);

struct State {
    exit: Mutex<Option<Exit>>,
    cv: Condvar,
    stopping: AtomicBool,
    /// The turn running now, as aibd's spawn returned it.
    active: Mutex<Option<Box<dyn Running>>>,
    /// Which turn `active` is or was last; read and changed under its lock ([`stop_active`]).
    turn: AtomicU64,
    /// A finished turn's stop that was not clean: the session's stop reports it.
    left: Mutex<Option<Stop>>,
    /// The seat's own folder ([`Turns::own_dir`]): removed at the session's stop too, since
    /// the turn thread waits on input and a stop does not end that wait (seat_copilot_home).
    own_dir: Option<PathBuf>,
    /// A turn's stop left something of its tree running, or could not say it did not: what it
    /// may still write is not cleared after it ([`Brand::clear_after_turn`]), nor after any
    /// later turn of the seat, since nobody looks again whether it ended.
    alive: AtomicBool,
}

impl State {
    /// Keep what a turn's stop said: whether its tree is gone. The same question as for giving
    /// back a session's place: a reason not known to mean gone (`stop_failed`) is not gone
    /// (afb95 REVIEW-agy b7f1f68767 L2).
    fn stopped(&self, s: &Stop) {
        if !s.releases_slot() {
            self.alive.store(true, Ordering::SeqCst);
        }
    }
}

fn locked<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

struct TurnExitWait(Arc<State>);

impl ExitWait for TurnExitWait {
    // ExitWait::wait is called off the async runtime by sessions.rs with the caller's timeout.
    #[allow(clippy::disallowed_methods)]
    fn wait(&self, timeout: Duration) -> Option<Exit> {
        let g = locked(&self.0.exit);
        if let Some(e) = g.clone() {
            return Some(e);
        }
        let (g, _) = self
            .0
            .cv
            .wait_timeout_while(g, timeout, |e| e.is_none())
            .unwrap_or_else(|e| e.into_inner());
        g.clone()
    }
}

/// The seat's stdin: one turn per line.
struct TurnInput {
    tx: mpsc::Sender<Vec<u8>>,
    buf: Vec<u8>,
}

impl Write for TurnInput {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.buf.extend_from_slice(data);
        while let Some(pos) = self.buf.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = self.buf.drain(..=pos).collect();
            self.tx
                .send(line)
                .map_err(|_| std::io::Error::new(std::io::ErrorKind::BrokenPipe, "turns closed"))?;
        }
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

struct TurnRunning {
    state: Arc<State>,
    output: Option<Output>,
    input: Option<Input>,
}

/// The stop of a session with no turn running and none left unclean: nothing of it is alive.
pub(crate) fn idle_stop() -> Stop {
    Stop {
        status: StopStatus::Clean,
        survivors: Vec::new(),
        tree_size: 0,
        signals: Vec::new(),
        blind_spots: Vec::new(),
        candidates: CandidateDiag {
            count: 0,
            orphan_extra: 0,
            unreadable: Vec::new(),
            unreadable_more: 0,
            other_coalition: Vec::new(),
            other_coalition_more: 0,
        },
    }
}

impl Running for TurnRunning {
    fn pid(&self) -> u32 {
        locked(&self.state.active).as_ref().map_or(0, |r| r.pid())
    }

    fn take_output(&mut self) -> Option<Output> {
        self.output.take()
    }

    fn take_input(&mut self) -> Option<Input> {
        self.input.take()
    }

    fn try_exit(&mut self) -> std::io::Result<Option<Exit>> {
        Ok(locked(&self.state.exit).clone())
    }

    fn exit_wait(&self) -> Arc<dyn ExitWait> {
        Arc::new(TurnExitWait(self.state.clone()))
    }

    /// The turn running now is stopped as the platform stops a tree, and its own report is
    /// the session's (a tree not clean stays not clean); with none running, a finished turn
    /// whose stop was not clean is reported; else nothing is alive.
    fn stop(&mut self, grace: Duration) -> Stop {
        self.state.stopping.store(true, Ordering::SeqCst);
        let turn = locked(&self.state.active).take().map(|mut r| {
            let s = r.stop(grace);
            self.state.stopped(&s);
            s
        });
        let left = locked(&self.state.left).take();
        {
            let mut ex = locked(&self.state.exit);
            if ex.is_none() {
                *ex = Some(Exit::Code(0));
            }
        }
        self.state.cv.notify_all();
        if let Some(d) = self.state.own_dir.as_deref() {
            std::fs::remove_dir_all(d).ok();
        }
        turn.or(left).unwrap_or_else(idle_stop)
    }
}

fn write_line(w: &mut std::io::PipeWriter, line: &str) {
    let _ = writeln!(w, "{line}");
    let _ = w.flush();
}

fn error_line(why: &str) -> String {
    json!({"type":"result","subtype":"error","is_error":true,"result":why}).to_string()
}

/// The error `result` of a turn aibd stopped, with its fixed `why`.
pub(crate) fn stopped_line(said: &str, why: &str, ms: u64) -> String {
    json!({"type":"result","subtype":"error","is_error":true,"result":said,"why":why,"duration_ms":ms.max(1)})
        .to_string()
}

/// The account behind the seat is at its provider's limit: the one word a `result` line's `why`
/// says so with (ebab8 11-29 06:06, an Antigravity seat on an account at its limit showed two
/// raw stderr lines). The page reads it on a failed turn and says it plainly, with the way to
/// the provider's own page.
pub const WHY_PROVIDER_QUOTA: &str = "provider_quota";

/// Every word a `result` line's `why` may be. aibd's own wire puts it there and nothing else
/// does (3e53b 11-29 06:10): a line a seat's program printed never carries one to the page.
pub const RESULT_WHYS: [&str; 3] = [WHY_PROVIDER_QUOTA, WHY_TOOL, WHY_TIME];

/// The turn was stopped: its program used a tool the seat does not allow ([`tool_unlisted`]).
pub const WHY_TOOL: &str = "tool_not_allowed";

/// The turn was stopped: it took longer than [`TURN_LIMIT`] (or the program's own limit).
pub const WHY_TIME: &str = "turn_time_limit";

/// `line` with its `why` taken out, when it is a `result` whose `why` is not one of `keep`;
/// `None` when it is left as it was (not a result, no `why`, or one of `keep`). The key is
/// looked for after the JSON is read, so a `why` spelled with escapes is found as the page
/// finds it.
fn result_why(line: &str, keep: &[&str]) -> Option<String> {
    // a line with neither the word nor an escape cannot have the key
    if !line.contains("why") && !line.contains("\\u") {
        return None;
    }
    let mut v = serde_json::from_str::<Value>(line).ok()?;
    if v.get("type").and_then(Value::as_str) != Some("result") {
        return None;
    }
    let o = v.as_object_mut()?;
    let fixed = o.get("why")?.as_str().is_some_and(|w| keep.contains(&w));
    if fixed {
        return None;
    }
    o.remove("why");
    Some(v.to_string())
}

/// A line of aibd's own wire: a `result`'s `why` is one of [`RESULT_WHYS`] or is not there.
pub(crate) fn result_why_fixed(line: &str) -> String {
    result_why(line, &RESULT_WHYS).unwrap_or_else(|| line.to_owned())
}

/// A line a seat's program printed itself (a Claude seat's stdout is kept as it comes): a
/// `result` there says no `why` at all, whatever the word. `None`: the line is as it was.
pub(crate) fn result_without_why(line: &str) -> Option<String> {
    result_why(line, &[])
}

/// `line`, and when it is a `result` with no `duration_ms` of its own, the same with
/// `duration_ms` = `ms` (1 at least). The brands here end a turn with a result this module or
/// their own wire builds, none with the time the turn took; the page then took the time from the
/// turn's first shown line to its result, which a brand that writes its answer and its result
/// together makes 0 (Andy 11-29, n=60: a Copilot seat's header read 「上一回合 0 秒」). `ms` is
/// from the text reaching the seat to this line. A brand that says its own time keeps it; any
/// other line is as it was.
pub(crate) fn result_timed(line: &str, ms: u64) -> String {
    let Ok(mut v) = serde_json::from_str::<Value>(line) else {
        return line.to_owned();
    };
    let is_result = v.get("type").and_then(Value::as_str) == Some("result");
    let said = v.get("duration_ms").is_some_and(Value::is_number);
    match v.as_object_mut() {
        Some(o) if is_result && !said => {
            o.insert("duration_ms".to_owned(), json!(ms.max(1)));
            v.to_string()
        }
        _ => line.to_owned(),
    }
}

/// Milliseconds since `began`.
fn ms_since(began: Instant) -> u64 {
    u64::try_from(began.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// A turn's prompt file, removed when the turn is over.
struct PromptGuard(PathBuf);

impl Drop for PromptGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Write `content` to a new file of a random name in `dir` (aibd's own folder, owner only):
/// created only if no file is there (O_EXCL), never through a link (O_NOFOLLOW on Unix; on
/// Windows create_new refuses an existing name, links included — UNVERIFIED on a machine),
/// owner only (0600; on Windows the folder's owner-only DACL). An AI of the same account that
/// guessed the name cannot make aibd write through it (TAKEOVER-brands-08de5-1125 §1.3).
fn write_prompt_file(dir: &Path, content: &str) -> std::io::Result<PathBuf> {
    crate::platform::create_private_dir(dir)?;
    let name = crate::sessions::new_id("p_").map_err(std::io::Error::other)?;
    let path = dir.join(format!("{name}.prompt"));
    let mut f = open_new_private(&path)?;
    f.write_all(content.as_bytes())?;
    f.flush()?;
    Ok(path)
}

/// A new file at `path`, owner only: refused when anything is at that name, a link included.
pub(crate) fn open_new_private(path: &Path) -> std::io::Result<std::fs::File> {
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600).custom_flags(nix::libc::O_NOFOLLOW);
    }
    opts.open(path)
}

/// One turn: started through `turns.spawn` with the brand's words, the prompt on its stdin
/// when the brand takes it there; its stdout translated onto `out_w`, its stderr copied onto
/// `err_w`; the turn's tree stopped (and reaped) once its output closed. Returns whether the
/// root ended with code 0.
/// A turn's words and, for a brand that takes it there, the prompt for its stdin.
struct TurnWords<'a> {
    args: Vec<String>,
    stdin: Option<&'a str>,
    /// When the turn's text reached the seat ([`result_timed`]).
    began: Instant,
}

/// The end of one turn's time: a thread that stops the turn's tree at `limit` unless the turn
/// is over first, and then says so ([`Msg::Late`]): the turn does not wait for its output to
/// close, which a program that got away could keep open.
struct TimeLimit {
    over: Arc<(Mutex<u64>, Condvar)>,
    late: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

/// The most of a turn's output that waits here for its reader, in bytes; also the longest one
/// line may be. A program that writes more than that while nobody reads is stopped (aeb5c
/// REVIEW-agy b7f1f68767 L3).
const OUT_WAITS_MAX: usize = 32 * 1024 * 1024;

/// What a turn's output says to the turn.
enum Msg {
    /// One line of stdout.
    Line(String),
    /// stdout or stderr closed.
    Closed,
    /// The line after the last one named this tool, which is on no list: the turn is stopped.
    Unlisted(String),
    /// What came after the last line could not be looked at, for this reason: the turn is stopped.
    Unread(&'static str),
    /// The time limit stopped the turn.
    Late,
}

/// Stop turn `turn`'s tree and keep what that said. The lock on `active` is held until both are
/// done (aeb5c REVIEW-agy-1529 M1): a session stop that comes meanwhile waits, and then finds
/// the report; with the lock let go before the stop it found nothing and answered clean. A
/// later turn is not touched: the reader of a turn that is over still runs while a program that
/// got away keeps its output open (aeb5c REVIEW-agy b7f1f68767 L1).
fn stop_active(st: &State, turn: u64) {
    let mut active = locked(&st.active);
    if st.turn.load(Ordering::SeqCst) != turn {
        return;
    }
    if let Some(mut r) = active.take() {
        let s = r.stop(TURN_GRACE);
        st.stopped(&s);
        if !matches!(s.status, StopStatus::Clean) {
            *locked(&st.left) = Some(s);
        }
    }
}

impl TimeLimit {
    fn start(
        st: &Arc<State>,
        turn: u64,
        limit: Duration,
        tell: mpsc::Sender<Msg>,
    ) -> Result<Self, String> {
        let over = Arc::new((Mutex::new(0u64), Condvar::new()));
        let late = Arc::new(AtomicBool::new(false));
        let (o, l, st) = (over.clone(), late.clone(), st.clone());
        let end = Instant::now().checked_add(limit);
        let thread = std::thread::Builder::new()
            .name("aibd-turn-limit".into())
            .spawn(move || {
                let op = crate::timers::TURN_LIMIT_WAIT.begin(end);
                let mut seen = 0u64;
                while op.tick_or_wake(&o.0, &o.1, &mut seen) {
                    if seen != 0 {
                        return;
                    }
                }
                if *locked(&o.0) != 0 {
                    return;
                }
                l.store(true, Ordering::SeqCst);
                stop_active(&st, turn);
                let _ = tell.send(Msg::Late);
            })
            .map_err(|_| "the turn's time limit could not be started".to_owned())?;
        Ok(Self {
            over,
            late,
            thread: Some(thread),
        })
    }

    /// The turn's output closed, or was cut: whether it was this limit that ended it.
    fn finish(&mut self) -> bool {
        *locked(&self.over.0) += 1;
        self.over.1.notify_all();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        self.late.load(Ordering::SeqCst)
    }
}

impl Drop for TimeLimit {
    fn drop(&mut self) {
        self.finish();
    }
}

/// One turn, to its end. `Ok(true)`: the model has read what it was given and the next turn goes
/// on from there; `Ok(false)`: not known to; `Err`: not started, and why.
#[allow(clippy::too_many_arguments)]
fn run_turn(
    st: &Arc<State>,
    turns: &Turns,
    spec: &Spec,
    brand: &mut dyn Brand,
    words: TurnWords<'_>,
    work: Option<&TurnWork>,
    out_w: &mut std::io::PipeWriter,
    err_w: &std::io::PipeWriter,
) -> Result<bool, String> {
    let TurnWords {
        args,
        stdin: stdin_prompt,
        began,
    } = words;
    let mut turn_spec = Spec {
        argv: std::iter::once(spec.argv[0].clone()).chain(args).collect(),
        input: stdin_prompt.is_some(),
        ..spec.clone()
    };
    if let Err(why) = (turns.check)(&turn_spec) {
        return Err(format!("{} turn not started: {why}", brand.name()));
    }
    if let Some(ref w) = work {
        // what the sandbox closes is in the home: not known, no turn
        let user_home = crate::work_folder::home()
            .map_err(|e| format!("{} turn not started: {e}", brand.name()))?;
        match w {
            TurnWork::Grok {
                state_dir,
                auth_path,
                tmp_dir,
                tunnel_port,
                macos,
            } => {
                turn_spec.argv = crate::grok_wire::work_args(&turn_spec.argv, state_dir);
                crate::grok_wire::work_env(&mut turn_spec.env, auth_path, *tunnel_port);
                let grok_bin_dir = Path::new(&turn_spec.argv[0])
                    .parent()
                    .unwrap_or_else(|| Path::new("/usr/bin"));
                let prefix = crate::grok_box::work_words(
                    &crate::grok_box::GrokWorkBox {
                        grok_bin_dir,
                        state: state_dir,
                        work: &turn_spec.cwd,
                        tmp: tmp_dir,
                        user_home: &user_home,
                        tunnel_port: *tunnel_port,
                    },
                    Some(macos),
                )
                .map_err(|e| format!("grok work sandbox: {e}"))?;
                turn_spec.argv = std::iter::once("/usr/bin/sandbox-exec".to_owned())
                    .chain(prefix.into_iter().map(|o| o.to_string_lossy().into_owned()))
                    .chain(turn_spec.argv)
                    .collect();
            }
            TurnWork::Copilot {
                copilot_home,
                tmp_dir,
                tunnel_port,
                macos,
            } => {
                turn_spec.argv = crate::copilot_wire::work_args(&turn_spec.argv);
                crate::copilot_wire::work_env(&mut turn_spec.env, copilot_home, *tunnel_port);
                let copilot_bin_dir = Path::new(&turn_spec.argv[0])
                    .parent()
                    .unwrap_or_else(|| Path::new("/opt/homebrew/bin"));
                let prefix = crate::copilot_box::work_words(
                    &crate::copilot_box::CopilotWorkBox {
                        copilot_bin_dir,
                        state: copilot_home,
                        work: &turn_spec.cwd,
                        tmp: tmp_dir,
                        user_home: &user_home,
                        tunnel_port: *tunnel_port,
                    },
                    Some(macos),
                )
                .map_err(|e| format!("copilot work sandbox: {e}"))?;
                turn_spec.argv = std::iter::once("/usr/bin/sandbox-exec".to_owned())
                    .chain(prefix.into_iter().map(|o| o.to_string_lossy().into_owned()))
                    .chain(turn_spec.argv)
                    .collect();
            }
        }
    }
    let mut run = (turns.spawn)(&turn_spec, turns.lineage.clone())
        .map_err(|e| format!("{} spawn failed: {}", brand.name(), e.tag))?;
    let output = run.take_output();
    let input = run.take_input();
    let this = {
        let mut active = locked(&st.active);
        *active = Some(run);
        st.turn.fetch_add(1, Ordering::SeqCst) + 1
    };
    let (tell, said) = mpsc::channel::<Msg>();
    let mut limit = match TimeLimit::start(st, this, turns.limit, tell.clone()) {
        Ok(l) => l,
        Err(why) => {
            // no turn without its limit
            stop_active(st, this);
            return Err(format!("{} turn not started: {why}", brand.name()));
        }
    };
    // a stop that came before the turn was kept finds it here (it set `stopping` first)
    if st.stopping.load(Ordering::SeqCst) {
        if let Some(mut r) = locked(&st.active).take() {
            let s = r.stop(TURN_GRACE);
            st.stopped(&s);
            *locked(&st.left) = Some(s);
        }
        return Ok(false);
    }
    if let Some(prompt) = stdin_prompt {
        // the prompt, then stdin closed: the program reads it to its end
        let Some(mut w) = input else {
            return Err(format!("{} stdin not given", brand.name()));
        };
        let _ = w.write_all(prompt.as_bytes());
        let _ = w.flush();
        drop(w);
    }
    let Some(Output { stdout, stderr }) = output else {
        return Err(format!("{} output not captured", brand.name()));
    };
    let mut ew = err_w.try_clone().ok();
    let err_tell = tell.clone();
    let err_brand = brand.name();
    let err_seat = spec
        .env
        .iter()
        .find(|(k, _)| k == "AIB_SEAT_ID")
        .map(|(_, v)| v.clone());
    let limit_seat = err_seat.clone();
    if let Some(seat) = err_seat.as_deref() {
        crate::account_relay::turn_begins(seat);
    }
    // r46 afb95 M1: what the program refuses is its account's, the account it was started on
    let err_by = err_seat
        .as_deref()
        .and_then(crate::account_relay::seat_account_id);
    brand.opened_on(err_by.clone());
    let limit_by = err_by.clone();
    // the last limit its stderr said: a tool prints there too (`gh`, `npm`), so it is the
    // account's only when the turn itself failed (read after the turn's exit)
    let limit_on_err = Arc::new(Mutex::new(None::<String>));
    let limit_heard = limit_on_err.clone();
    std::thread::spawn(move || {
        let mut br = BufReader::new(stderr);
        let mut line = String::new();
        while br.read_line(&mut line).unwrap_or(0) > 0 {
            if let Some((id, why)) = crate::model_seen::parse_unavailable(&line) {
                crate::model_seen::mark_unavailable(err_brand, err_by.as_deref(), &id, why);
            }
            if crate::account_relay::stderr_limit(&line) {
                // the brand's own words of a used-up account stay before a later tool's 429
                let mut heard = locked(&limit_heard);
                let own = |l: &String| crate::account_relay::own_used_up(err_brand, l);
                if !heard.as_ref().is_some_and(own) {
                    *heard = Some(line.clone());
                }
            }
            if let Some(w) = ew.as_mut() {
                let _ = w.write_all(line.as_bytes());
                let _ = w.flush();
            }
            line.clear();
        }
        let _ = err_tell.send(Msg::Closed);
    });
    let (tools, used, reader_st) = (brand.tools(), brand.tool_used(), st.clone());
    let waits = Arc::new(AtomicUsize::new(0));
    let reader_waits = waits.clone();
    std::thread::spawn(move || {
        let mut br = BufReader::new(stdout);
        // stopped here, at the line, before a word is written (afb95 L1): what the turn wrote
        // before may still wait for a slow reader
        let last = loop {
            let mut line = String::new();
            let most = u64::try_from(OUT_WAITS_MAX).unwrap_or(u64::MAX);
            match br.by_ref().take(most).read_line(&mut line) {
                Ok(0) => break Msg::Closed,
                Ok(_) => {}
                // not the end: what comes next would be looked at by nobody (afb95 N1)
                Err(_) => break Msg::Unread("its output could not be read"),
            }
            if let Some(tool) = tool_unlisted(tools, used, &line) {
                break Msg::Unlisted(tool);
            }
            // only an error the program itself sent as one, never a tool's output or a reply
            // that quotes one (9ad07 pv22b 2)
            if let Some(said) = formal_error(&line) {
                crate::account_relay::saw_rate_limit(err_seat.as_deref(), err_brand, &said);
            }
            let size = line.len();
            if size + reader_waits.fetch_add(size, Ordering::SeqCst) >= OUT_WAITS_MAX {
                break Msg::Unread("it wrote more than could be taken in");
            }
            if tell.send(Msg::Line(line)).is_err() {
                return;
            }
        };
        if !matches!(last, Msg::Closed) {
            stop_active(&reader_st, this);
        }
        let _ = tell.send(last);
    });
    let mut emitted_result = false;
    let mut failed = false;
    // the model said something or used a tool: it has read what it was given
    let mut heard = false;
    let mut cut = false;
    let mut unlisted = None;
    let mut unread = None;
    let mut open = 2; // stdout and stderr
    while open > 0 {
        let line = match said.recv() {
            Ok(Msg::Line(l)) => l,
            Ok(Msg::Closed) => {
                open -= 1;
                continue;
            }
            Ok(Msg::Unlisted(tool)) => {
                heard = true;
                brand.stopped_for_a_tool();
                unlisted = Some(tool);
                cut = true;
                break;
            }
            Ok(Msg::Unread(why)) => {
                unread = Some(why);
                cut = true;
                break;
            }
            Ok(Msg::Late) | Err(_) => break,
        };
        waits.fetch_sub(line.len(), Ordering::SeqCst);
        let lines = brand.lines(&line);
        // stopped before what the line became is written, which waits for its reader (aeb5c
        // REVIEW-agy b7f1f68767 L2)
        cut = brand.stop_turn();
        if cut {
            stop_active(st, this);
        }
        for out_line in lines {
            // a result says why in aibd's own fixed words or not at all
            let out_line = result_why_fixed(&out_line);
            let made = serde_json::from_str::<Value>(&out_line).ok();
            let of = |kind: &str| {
                made.as_ref()
                    .filter(|v| v.get("type").and_then(Value::as_str) == Some(kind))
            };
            heard |= of("assistant").is_some();
            if let Some(result) = of("result") {
                emitted_result = true;
                // (cut by the brand's own time limit: no error of the account)
                failed = result["is_error"] == true && result["why"] != WHY_TIME;
            }
            write_line(out_w, &result_timed(&out_line, ms_since(began)));
        }
        if cut {
            break;
        }
    }
    // M1: a turn that is cut has its whole tree stopped by now (here, or by the thread that
    // reads), and nothing more of its output is read or written
    drop(said);
    let late = limit.finish();
    if cut {
        if !emitted_result {
            let l = match unlisted {
                Some(tool) => stopped_line(
                    &format!(
                        "{} turn stopped: it used {tool}, which this seat does not allow",
                        brand.name()
                    ),
                    WHY_TOOL,
                    ms_since(began),
                ),
                None => {
                    let why = unread.map(|w| format!(": {w}")).unwrap_or_default();
                    result_timed(
                        &error_line(&format!("{} turn stopped{why}", brand.name())),
                        ms_since(began),
                    )
                }
            };
            write_line(out_w, &l);
        }
        return Ok(heard && brand.in_talk());
    }
    if late {
        if !emitted_result {
            for l in brand.finish() {
                write_line(out_w, &result_timed(&result_why_fixed(&l), ms_since(began)));
            }
            let why = format!(
                "{} turn stopped: it was not done after {} minutes",
                brand.name(),
                turns.limit.as_secs() / 60
            );
            write_line(out_w, &stopped_line(&why, WHY_TIME, ms_since(began)));
        }
        return Ok(heard && brand.in_talk());
    }
    // the output closed: the root's exit, then the turn's tree stopped and reaped; a stop
    // that took the turn first has its report already
    let exit_ok = match locked(&st.active).take() {
        Some(mut r) => {
            let ex = r.exit_wait().wait(TURN_EXIT_WAIT);
            let s = r.stop(TURN_GRACE);
            st.stopped(&s);
            if !matches!(s.status, StopStatus::Clean) {
                *locked(&st.left) = Some(s);
            }
            ex == Some(Exit::Code(0))
        }
        None => false,
    };
    let limit_said = locked(&limit_on_err).take();
    // (a turn its person stopped did not fail)
    let failed = !st.stopping.load(Ordering::SeqCst) && (failed || (!emitted_result && !exit_ok));
    if let Some(l) = limit_said.filter(|_| failed) {
        crate::account_relay::saw_rate_limit_stderr(
            limit_seat.as_deref(),
            err_brand,
            limit_by.as_deref(),
            &l,
        );
    }
    if !emitted_result {
        for l in brand.finish() {
            let l = result_why_fixed(&l);
            write_line(out_w, &result_timed(&l, ms_since(began)));
        }
        let msg = if exit_ok {
            String::new()
        } else {
            format!("{} exited with error", brand.name())
        };
        write_line(
            out_w,
            &json!({"type":"result","subtype": if exit_ok { "success" } else { "error" },"is_error": !exit_ok,"result": msg,"duration_ms": ms_since(began).max(1)}).to_string(),
        );
    }
    // a program that ended well but answered nothing may have asked for a sign-in: not heard
    Ok(emitted_result && exit_ok && !failed && brand.in_talk())
}

/// Start a turn-by-turn session backed by pipes into `session_output`. Each turn's program
/// is started through `turns` (aibd's own spawn) with `brand`'s words.
pub fn spawn(
    spec: &Spec,
    persona: Option<String>,
    turns: Turns,
    brand: Box<dyn Brand>,
) -> Result<Box<dyn Running>, SpawnFail> {
    spawn_with_work(spec, persona, turns, brand, None)
}

/// Start a turn-by-turn session with optional macOS `work` sandbox and CONNECT tunnel.
pub fn spawn_with_work(
    spec: &Spec,
    persona: Option<String>,
    turns: Turns,
    mut brand: Box<dyn Brand>,
    work: Option<(
        TurnWork,
        crate::box_tunnel::TunnelHandle,
        tokio::runtime::Runtime,
    )>,
) -> Result<Box<dyn Running>, SpawnFail> {
    let pipe_err = |e: std::io::Error| SpawnFail::from_io(&e);
    let (out_r, mut out_w) = std::io::pipe().map_err(pipe_err)?;
    let (err_r, err_w) = std::io::pipe().map_err(pipe_err)?;
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    let state = Arc::new(State {
        exit: Mutex::new(None),
        cv: Condvar::new(),
        stopping: AtomicBool::new(false),
        active: Mutex::new(None),
        turn: AtomicU64::new(0),
        left: Mutex::new(None),
        own_dir: turns.own_dir.clone(),
        alive: AtomicBool::new(false),
    });
    let st_bg = state.clone();
    let spec_bg = spec.clone();
    let spawned = std::thread::Builder::new()
        .name(format!("aibd-{}-turns", brand.name()))
        .spawn(move || {
            let (work_cfg, _tunnel_guard, _rt_guard) = match work {
                Some((w, t, rt)) => (Some(w), Some(t), Some(rt)),
                None => (None, None, None),
            };
            let mut turn = 0usize;
            let mut first = crate::seat_pack::FirstWords::new(persona);
            while let Ok(raw_in) = rx.recv() {
                if st_bg.stopping.load(Ordering::SeqCst) {
                    break;
                }
                let Some(text) = user_text(&raw_in) else {
                    continue;
                };
                let began = Instant::now();
                let prompt = prompt_text(&first.before(&text));
                let wrapped: String;
                let prompt_dir = match work_cfg.as_ref() {
                    Some(TurnWork::Grok { tmp_dir, .. })
                    | Some(TurnWork::Copilot { tmp_dir, .. }) => tmp_dir.as_path(),
                    None => turns.prompt_dir.as_path(),
                };
                let (args, file, stdin_prompt) = match brand.prompt_by() {
                    PromptBy::File => match write_prompt_file(prompt_dir, &prompt) {
                        Ok(path) => {
                            let args = brand.turn_args(&spec_bg.argv, turn, Some(&path));
                            (args, Some(PromptGuard(path)), None)
                        }
                        Err(_) => {
                            let why = format!("{} prompt write failed", brand.name());
                            write_line(
                                &mut out_w,
                                &result_timed(&error_line(&why), ms_since(began)),
                            );
                            continue;
                        }
                    },
                    PromptBy::Stdin => {
                        wrapped = brand.stdin_text(&prompt);
                        (
                            brand.turn_args(&spec_bg.argv, turn, None),
                            None,
                            Some(wrapped.as_str()),
                        )
                    }
                };
                let ran = run_turn(
                    &st_bg,
                    &turns,
                    &spec_bg,
                    brand.as_mut(),
                    TurnWords {
                        args,
                        stdin: stdin_prompt,
                        began,
                    },
                    work_cfg.as_ref(),
                    &mut out_w,
                    &err_w,
                );
                drop(file);
                // the lock waits for a stop that is under way, so the programs are gone here
                let gone = locked(&st_bg.active).is_none() && !st_bg.alive.load(Ordering::SeqCst);
                let env = crate::sessions::seat_env(&spec_bg, std::env::vars_os());
                if let Some(said) = brand.clear_after_turn(&env, gone) {
                    let _ = writeln!(&err_w, "{said}");
                }
                // 3e53b REVIEW-copilot 02622f46 L1: a stop that came while this turn was
                // starting (after the check above, before the turn was kept) removed the seat's
                // folder before the program ran, and the program may have made it again; the
                // thread ends here so the folder goes below, not at aibd's next start
                let stopped = st_bg.stopping.load(Ordering::SeqCst);
                if stopped {
                    break;
                }
                match ran {
                    Err(why) => {
                        write_line(
                            &mut out_w,
                            &result_timed(&error_line(&why), ms_since(began)),
                        );
                        continue;
                    }
                    Ok(answered) => first.turn_over(answered),
                }
                turn += 1;
            }
            if let Some(d) = turns.own_dir.as_deref() {
                let _ = std::fs::remove_dir_all(d);
            }
            let mut ex = locked(&st_bg.exit);
            if ex.is_none() {
                *ex = Some(Exit::Code(0));
            }
            st_bg.cv.notify_all();
        });
    if let Err(e) = spawned {
        return Err(SpawnFail::from_io(&e));
    }
    let input: Option<Input> = spec.input.then(|| {
        Box::new(TurnInput {
            tx,
            buf: Vec::new(),
        }) as Input
    });
    Ok(Box::new(TurnRunning {
        state,
        output: Some(Output {
            stdout: Box::new(out_r),
            stderr: Box::new(err_r),
        }),
        input,
    }))
}

/// The words of an error the brand's program itself sent as one (9ad07 pv22b 2): grok's
/// `{"type":"error","message"}`, copilot's `{"type":"session.error","data":{"message"}}`. Any other
/// line (a tool's output, a reply or a search result that quotes an error, a 429 in a file) is
/// never read for a limit.
pub fn formal_error(line: &str) -> Option<String> {
    let t = line.trim();
    if !t.starts_with('{') {
        return None;
    }
    let v: Value = serde_json::from_str(t).ok()?;
    let msg = match v.get("type").and_then(Value::as_str)? {
        "error" => v.get("message"),
        "session.error" => v.pointer("/data/message"),
        _ => None,
    }?;
    msg.as_str().map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 9ad07 pv22b 2: a grep or a tool's output with "error" and "rate limit / 429" in it is
    /// not a limit; the program's own error is.
    #[test]
    fn only_the_programs_own_error_is_read_for_a_limit() {
        let grep =
            r#"crates/aibd/src/x.rs:12:    "error": "HTTP 429 Too Many Requests rate limit""#;
        assert_eq!(formal_error(grep), None, "reason: grep_output_read");
        let tool = r#"{"type":"tool_result","content":"{\"error\":\"rate limit 429\"}"}"#;
        assert_eq!(formal_error(tool), None, "reason: tool_output_read");
        let text = r#"{"type":"text","data":"session.error: \"error\" rate_limit 429"}"#;
        assert_eq!(formal_error(text), None, "reason: reply_text_read");
        let grok = r#"{"type":"error","message":"HTTP 429 Too Many Requests"}"#;
        assert_eq!(
            formal_error(grok).as_deref(),
            Some("HTTP 429 Too Many Requests"),
            "reason: grok_error_not_read"
        );
        let copilot = r#"{"type":"session.error","data":{"message":"rate limit reached"}}"#;
        assert_eq!(
            formal_error(copilot).as_deref(),
            Some("rate limit reached"),
            "reason: copilot_error_not_read"
        );
        // what the old rule took: a line with "error" in quotes
        assert!(grep.contains("\"error\"") && crate::account_relay::is_rate_limit_line(grep));
    }

    #[test]
    fn extracts_user_text_and_prepends_persona_only_on_first_turn() {
        let line = br#"{"type":"user","message":{"role":"user","content":[{"type":"text","text":"hello"}]}}"#;
        let t = user_text(line).unwrap();
        assert_eq!(t, "hello");
        assert_eq!(
            turn_prompt(Some("You are A."), &t, true),
            "You are A.\n\nhello"
        );
        assert_eq!(turn_prompt(Some("You are A."), &t, false), "hello");
    }

    /// The specs every turn was started with, what each turn's stdin got, and its prompt
    /// file as it was when the turn started.
    #[allow(clippy::type_complexity)]
    static STARTED: std::sync::Mutex<Vec<(Spec, String, String)>> =
        std::sync::Mutex::new(Vec::new());

    /// The seat's gate as a test has it: refused once a file `refuse` is in the seat's folder.
    fn folder_check(spec: &Spec) -> Result<(), String> {
        if spec.cwd.join("refuse").exists() {
            Err("would load the user's own hooks 1 (grok_user_setup)".into())
        } else {
            Ok(())
        }
    }

    /// The turns started for the seat in `cwd` (tests run side by side).
    fn mine(cwd: &Path) -> Vec<(Spec, String, String)> {
        STARTED
            .lock()
            .unwrap()
            .iter()
            .filter(|(s, _, _)| s.cwd == cwd)
            .cloned()
            .collect()
    }

    struct DoneWait;
    impl ExitWait for DoneWait {
        fn wait(&self, _timeout: Duration) -> Option<Exit> {
            Some(Exit::Code(0))
        }
    }

    /// What a fake turn's stdin received, kept when it is dropped (closed).
    struct Sink(usize, Vec<u8>);
    impl Write for Sink {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.1.extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    impl Drop for Sink {
        fn drop(&mut self) {
            if let Some(e) = STARTED.lock().unwrap().get_mut(self.0) {
                e.1 = String::from_utf8_lossy(&self.1).into_owned();
            }
        }
    }

    /// A turn that printed one answer and left a process behind.
    struct FakeTurn(Option<Output>, Option<Input>);
    impl Running for FakeTurn {
        fn pid(&self) -> u32 {
            4242
        }
        fn take_output(&mut self) -> Option<Output> {
            self.0.take()
        }
        fn take_input(&mut self) -> Option<Input> {
            self.1.take()
        }
        fn try_exit(&mut self) -> std::io::Result<Option<Exit>> {
            Ok(Some(Exit::Code(0)))
        }
        fn exit_wait(&self) -> Arc<dyn ExitWait> {
            Arc::new(DoneWait)
        }
        fn stop(&mut self, _grace: Duration) -> Stop {
            Stop {
                status: StopStatus::TreeNotClean,
                survivors: vec![4243],
                ..idle_stop()
            }
        }
    }

    fn fake_spawn(spec: &Spec, _l: Option<Arc<Lineage>>) -> Result<Box<dyn Running>, SpawnFail> {
        let mut g = STARTED.lock().unwrap();
        let file = spec
            .argv
            .iter()
            .position(|w| w == "--prompt-file")
            .and_then(|i| spec.argv.get(i + 1))
            .and_then(|p| std::fs::read_to_string(p).ok())
            .unwrap_or_default();
        g.push((spec.clone(), String::new(), file));
        let at = g.len() - 1;
        drop(g);
        let out = "ANSWER OK\n";
        let input = spec.input.then(|| Box::new(Sink(at, Vec::new())) as Input);
        Ok(Box::new(FakeTurn(
            Some(Output {
                stdout: Box::new(std::io::Cursor::new(out.as_bytes().to_vec())),
                stderr: Box::new(std::io::Cursor::new(Vec::new())),
            }),
            input,
        )))
    }

    /// A brand that reads `ANSWER x` as a result, taking its prompt as the test says.
    struct TestBrand(PromptBy);
    impl Brand for TestBrand {
        fn name(&self) -> &'static str {
            "test"
        }
        fn prompt_by(&self) -> PromptBy {
            self.0
        }
        fn turn_args(&mut self, base: &[String], _turn: usize, file: Option<&Path>) -> Vec<String> {
            let mut a: Vec<String> = base.iter().skip(1).cloned().collect();
            if let Some(f) = file {
                a.push("--prompt-file".into());
                a.push(f.to_string_lossy().into_owned());
            }
            a
        }
        fn lines(&mut self, raw: &str) -> Vec<String> {
            // `MADE {…}`: a line this brand's wire made, given on as it is
            if let Some(made) = raw.strip_prefix("MADE ") {
                return vec![made.trim().to_owned()];
            }
            raw.strip_prefix("ANSWER ")
                .map(|t| vec![json!({"type":"result","result":t.trim()}).to_string()])
                .unwrap_or_default()
        }
        fn tools(&self) -> &'static [&'static str] {
            &["listed"]
        }
        fn tool_used(&self) -> fn(&Value) -> Option<String> {
            |line| {
                line.get("tool")
                    .map(|t| t.as_str().unwrap_or(UNNAMED).to_owned())
            }
        }
        fn clear_after_turn(
            &self,
            env: &[(std::ffi::OsString, std::ffi::OsString)],
            gone: bool,
        ) -> Option<String> {
            let (_, d) = env.iter().find(|(k, _)| k == "TEST_CLEARED")?;
            if gone {
                std::fs::write(Path::new(d).join("cleared"), b"").unwrap();
            }
            None
        }
        fn finish(&mut self) -> Vec<String> {
            Vec::new()
        }
    }

    /// M1's turn: a line the brand stops on, then an answer that must never be written.
    fn cut_spawn(spec: &Spec, _l: Option<Arc<Lineage>>) -> Result<Box<dyn Running>, SpawnFail> {
        let input = spec.input.then(|| Box::new(Vec::<u8>::new()) as Input);
        Ok(Box::new(FakeTurn(
            Some(Output {
                stdout: Box::new(std::io::Cursor::new(b"STOP\nANSWER LEAK\n".to_vec())),
                stderr: Box::new(std::io::Cursor::new(Vec::new())),
            }),
            input,
        )))
    }

    /// A brand that asks the turn to stop once it read `STOP`.
    struct StopBrand(bool);
    impl Brand for StopBrand {
        fn name(&self) -> &'static str {
            "stopper"
        }
        fn prompt_by(&self) -> PromptBy {
            PromptBy::Stdin
        }
        fn turn_args(&mut self, base: &[String], _turn: usize, _f: Option<&Path>) -> Vec<String> {
            self.0 = false;
            base.iter().skip(1).cloned().collect()
        }
        fn lines(&mut self, raw: &str) -> Vec<String> {
            if let Some(n) = raw.trim().strip_prefix("STOP") {
                self.0 = true;
                // `STOP <n>`: the line itself becomes that much to write
                let n = n.trim().parse().unwrap_or(0);
                let text = "x".repeat(n);
                return (n > 0)
                    .then(|| json!({"type":"assistant","text":text}).to_string())
                    .into_iter()
                    .collect();
            }
            TestBrand(PromptBy::Stdin).lines(raw)
        }
        fn tools(&self) -> &'static [&'static str] {
            &[]
        }
        fn tool_used(&self) -> fn(&Value) -> Option<String> {
            |_| None
        }
        fn finish(&mut self) -> Vec<String> {
            Vec::new()
        }
        fn stop_turn(&self) -> bool {
            self.0
        }
    }

    /// Andy 11-29 (n=60, a Copilot seat's 「上一回合 0 秒」): a result with no time of its own
    /// says the turn's, never 0 (the page reads 0 as none said); one with its own keeps it, and
    /// no other line changes.
    #[test]
    fn a_result_with_no_time_of_its_own_says_the_turn_s() {
        let bare = r#"{"type":"result","subtype":"success","is_error":false,"result":""}"#;
        let v: Value = serde_json::from_str(&result_timed(bare, 4200)).unwrap();
        assert_eq!(v["duration_ms"], 4200, "reason: turn_time_not_said");
        assert_eq!(v["subtype"], "success", "reason: result_changed");
        let v: Value = serde_json::from_str(&result_timed(bare, 0)).unwrap();
        assert_eq!(v["duration_ms"], 1, "reason: zero_said");
        let own = r#"{"type":"result","duration_ms":77}"#;
        assert_eq!(result_timed(own, 4200), own, "reason: own_time_replaced");
        for other in [
            r#"{"type":"assistant","message":{}}"#,
            "not json",
            r#"["result"]"#,
        ] {
            assert_eq!(
                result_timed(other, 4200),
                other,
                "reason: other_line_changed"
            );
        }
    }

    /// 3e53b 11-29 06:10: a result's `why` is one of aibd's fixed words or is taken out, and a
    /// line a program printed itself keeps none at all; the key is found however it is spelled;
    /// every other line, and a result with no `why`, is as it was.
    #[test]
    fn a_results_why_is_aibds_fixed_word_or_not_there() {
        let said = r#"{"type":"result","is_error":true,"result":"x","why":"provider_quota"}"#;
        assert_eq!(result_why_fixed(said), said, "reason: fixed_word_lost");
        let own: Value = serde_json::from_str(&result_without_why(said).unwrap()).unwrap();
        assert!(own.get("why").is_none(), "reason: programs_why_kept {own}");
        assert_eq!(own["result"], "x", "reason: result_changed {own}");
        assert_eq!(own["is_error"], true, "reason: result_changed {own}");
        for made_up in [
            r#"{"type":"result","is_error":true,"why":"provider_quota "}"#,
            r#"{"type":"result","is_error":true,"why":"logged_out"}"#,
            r#"{"type":"result","is_error":true,"why":["provider_quota"]}"#,
            r#"{"type":"result","is_error":true,"why":null}"#,
            // the page reads the key after JSON does: an escaped spelling is the same key
            r#"{"type":"result","is_error":true,"why":"made_up"}"#,
            r#"{"type":"result","is_error":true,"why":"made_up"}"#,
        ] {
            for out in [
                result_why_fixed(made_up),
                result_without_why(made_up).unwrap_or_default(),
            ] {
                let v: Value = serde_json::from_str(&out).unwrap();
                assert!(v.get("why").is_none(), "reason: made_up_why_kept {out}");
                assert_eq!(v["type"], "result", "reason: result_changed {out}");
                assert_eq!(v["is_error"], true, "reason: result_changed {out}");
            }
        }
        for other in [
            r#"{"type":"result","subtype":"success","is_error":false,"result":"why not"}"#,
            r#"{"type":"assistant","why":"provider_quota"}"#,
            r#"{"type":"result","usage":{"why":"provider_quota"}}"#,
            r#"["result","why"]"#,
            "why not json",
        ] {
            assert_eq!(result_why_fixed(other), other, "reason: other_line_changed");
            assert_eq!(
                result_without_why(other),
                None,
                "reason: other_line_changed"
            );
        }
    }

    /// A turn whose brand makes a result with the `why` its words name (`why=<word>`).
    fn why_spawn(spec: &Spec, _l: Option<Arc<Lineage>>) -> Result<Box<dyn Running>, SpawnFail> {
        let word = spec
            .argv
            .iter()
            .find_map(|w| w.strip_prefix("why="))
            .unwrap_or_default();
        let out = format!(
            "MADE {}\n",
            json!({"type":"result","subtype":"error","is_error":true,"result":"no","why":word})
        );
        let input = spec.input.then(|| Box::new(Vec::<u8>::new()) as Input);
        Ok(Box::new(FakeTurn(
            Some(Output {
                stdout: Box::new(std::io::Cursor::new(out.into_bytes())),
                stderr: Box::new(std::io::Cursor::new(Vec::new())),
            }),
            input,
        )))
    }

    /// The result line of one turn of a seat whose brand says `why=<word>`.
    fn turn_result_with_why(word: &str) -> Value {
        let d = tempfile::tempdir().unwrap();
        let spec = Spec {
            id: "s_0123456789abcdef".into(),
            argv: vec!["/bin/brand".into(), format!("why={word}")],
            cwd: d.path().into(),
            env: Vec::new(),
            pass: Vec::new(),
            input: true,
        };
        let turns = Turns {
            spawn: why_spawn,
            lineage: None,
            prompt_dir: d.path().join("turn-prompts"),
            check: folder_check,
            own_dir: None,
            limit: TURN_LIMIT,
        };
        let mut s = spawn(&spec, None, turns, Box::new(TestBrand(PromptBy::Stdin))).unwrap();
        let mut input = s.take_input().unwrap();
        let mut out = BufReader::new(s.take_output().unwrap().stdout);
        writeln!(
            input,
            "{}",
            json!({"type":"user","message":{"role":"user","content":"hi"}})
        )
        .unwrap();
        let mut l = String::new();
        assert!(out.read_line(&mut l).unwrap() > 0, "reason: no_result");
        let v: Value = serde_json::from_str(&l).unwrap();
        assert_eq!(v["type"], "result", "{l}");
        assert_eq!(v["result"], "no", "reason: result_changed {l}");
        let _ = s.stop(Duration::from_millis(10));
        v
    }

    /// 3e53b 11-29 06:10, on the turn's own way out: what a brand's wire makes is written with
    /// a `why` only when it is one of aibd's fixed words, so a wire that one day carries a
    /// program's key through does not put a made-up word before the page.
    #[test]
    fn a_turns_result_is_written_with_a_fixed_why_or_none() {
        let v = turn_result_with_why(WHY_PROVIDER_QUOTA);
        assert_eq!(v["why"], "provider_quota", "reason: fixed_word_lost {v}");
        let v = turn_result_with_why("made_up");
        assert!(v.get("why").is_none(), "reason: made_up_why_written {v}");
    }

    /// A turn whose stderr says a limit, ending as its words say (`ends=<word>`).
    fn err_spawn(spec: &Spec, _l: Option<Arc<Lineage>>) -> Result<Box<dyn Running>, SpawnFail> {
        let result = |is_error: bool, why: &str| {
            let r = json!({"type":"result","is_error":is_error,"result":"","why":why});
            format!("MADE {r}\n")
        };
        let ends = spec.argv.iter().find_map(|w| w.strip_prefix("ends="));
        let out = match ends {
            Some("well") => result(false, ""),
            Some("late") => result(true, WHY_TIME),
            Some("failed") => result(true, ""),
            _ => String::new(),
        };
        let input = spec.input.then(|| Box::new(Vec::<u8>::new()) as Input);
        let err = b"npm error 429 Too Many Requests\nnpm notice done\n".to_vec();
        Ok(Box::new(FakeTurn(
            Some(Output {
                stdout: Box::new(std::io::Cursor::new(out.into_bytes())),
                stderr: Box::new(std::io::Cursor::new(err)),
            }),
            input,
        )))
    }

    /// A tool prints to its program's stderr: a limit said there marks the account only when
    /// the turn itself failed, never in a turn that went well or ran out of its time.
    #[test]
    fn a_tools_limit_on_stderr_marks_no_account_in_a_turn_that_went_well() {
        for (ends, marks) in [
            ("well", false),
            ("late", false),
            ("silent", false),
            ("failed", true),
        ] {
            let d = tempfile::tempdir().unwrap();
            let seat = format!("seat_err_{ends}");
            let spec = Spec {
                id: "s_0123456789abcdef".into(),
                argv: vec!["/bin/brand".into(), format!("ends={ends}")],
                cwd: d.path().into(),
                env: vec![("AIB_SEAT_ID".into(), seat.clone())],
                pass: Vec::new(),
                input: true,
            };
            let turns = Turns {
                spawn: err_spawn,
                lineage: None,
                prompt_dir: d.path().join("turn-prompts"),
                check: folder_check,
                own_dir: None,
                limit: TURN_LIMIT,
            };
            let mut s = spawn(&spec, None, turns, Box::new(TestBrand(PromptBy::Stdin))).unwrap();
            let mut input = s.take_input().unwrap();
            let mut out = BufReader::new(s.take_output().unwrap().stdout);
            let mut l = String::new();
            // the second turn begins after the first one is over
            for _ in 0..2 {
                let hi = json!({"type":"user","message":{"role":"user","content":"hi"}});
                writeln!(input, "{hi}").unwrap();
                l.clear();
                assert!(out.read_line(&mut l).unwrap() > 0, "reason: no_result");
            }
            assert_eq!(
                crate::account_relay::stderr_marked(&seat),
                marks,
                "reason: a_tools_limit_taken_for_the_accounts {ends} {l}"
            );
            let _ = s.stop(Duration::from_millis(10));
        }
    }

    /// 3e53b REVIEW-agy bf196d8e M1: a brand that says stop ends the turn there: an error
    /// result, nothing after it written, the tree stopped (its report kept for the seat's stop).
    #[test]
    fn a_brand_that_says_stop_ends_the_turn_and_drops_the_rest() {
        let d = tempfile::tempdir().unwrap();
        let spec = Spec {
            id: "s_0123456789abcdef".into(),
            argv: vec!["/bin/brand".into(), "--safe".into()],
            cwd: d.path().into(),
            env: Vec::new(),
            pass: Vec::new(),
            input: true,
        };
        let turns = Turns {
            spawn: cut_spawn,
            lineage: None,
            prompt_dir: d.path().join("turn-prompts"),
            check: folder_check,
            own_dir: None,
            limit: TURN_LIMIT,
        };
        let mut s = spawn(&spec, None, turns, Box::new(StopBrand(false))).unwrap();
        let mut input = s.take_input().unwrap();
        let mut out = BufReader::new(s.take_output().unwrap().stdout);
        writeln!(
            input,
            "{}",
            json!({"type":"user","message":{"role":"user","content":"hi"}})
        )
        .unwrap();
        let mut l = String::new();
        assert!(out.read_line(&mut l).unwrap() > 0);
        let v: Value = serde_json::from_str(&l).unwrap();
        assert_eq!(v["type"], "result");
        assert_eq!(v["is_error"], true, "{l}");
        assert!(
            v["duration_ms"].as_u64().is_some_and(|ms| ms >= 1),
            "reason: stopped_turn_untimed {l}"
        );
        assert!(!l.contains("LEAK"), "reason: line_after_stop_written");
        let stop = s.stop(Duration::from_millis(10));
        assert_eq!(
            stop.status,
            StopStatus::TreeNotClean,
            "reason: cut_turn_not_stopped"
        );
    }

    /// A turn that prints what its argv says (`out=<text>`) and then stays, its output open,
    /// until it is stopped. `lives on`: the stop leaves something running; `holds on`: and its
    /// output open; `not known`: the stop cannot say; `goes slowly`: it takes a while. A stop
    /// leaves `stopping`, then `stopped`, in the test's folder. A line `\\xff` is that byte.
    struct StayTurn {
        out: Option<Output>,
        input: Option<Input>,
        open: Option<std::io::PipeWriter>,
        said: Vec<String>,
        dir: PathBuf,
    }
    impl StayTurn {
        fn is(&self, what: &str) -> bool {
            self.said.iter().any(|s| s == what)
        }
    }
    impl Running for StayTurn {
        fn pid(&self) -> u32 {
            4244
        }
        fn take_output(&mut self) -> Option<Output> {
            self.out.take()
        }
        fn take_input(&mut self) -> Option<Input> {
            self.input.take()
        }
        fn try_exit(&mut self) -> std::io::Result<Option<Exit>> {
            Ok(None)
        }
        fn exit_wait(&self) -> Arc<dyn ExitWait> {
            Arc::new(DoneWait)
        }
        #[allow(clippy::disallowed_methods)] // a test stand-in that takes its time
        fn stop(&mut self, _grace: Duration) -> Stop {
            std::fs::write(self.dir.join("stopping"), b"").unwrap();
            if self.is("goes slowly") {
                std::thread::sleep(Duration::from_millis(800));
            }
            let open = self.open.take();
            if self.is("holds on") {
                std::mem::forget(open);
            }
            std::fs::write(self.dir.join("stopped"), b"").unwrap();
            Stop {
                status: if self.is("lives on") || self.is("holds on") {
                    StopStatus::TreeNotClean
                } else if self.is("not known") {
                    StopStatus::Unverified("stop_failed".into())
                } else {
                    StopStatus::Unverified("observed_clean".into()) // a Mac's best
                },
                ..idle_stop()
            }
        }
    }

    /// A [`StayTurn`] whose stdin is the test's.
    struct Typed(Box<dyn Running>, Option<Input>);
    impl Running for Typed {
        fn pid(&self) -> u32 {
            self.0.pid()
        }
        fn take_output(&mut self) -> Option<Output> {
            self.0.take_output()
        }
        fn take_input(&mut self) -> Option<Input> {
            self.1.take()
        }
        fn try_exit(&mut self) -> std::io::Result<Option<Exit>> {
            self.0.try_exit()
        }
        fn exit_wait(&self) -> Arc<dyn ExitWait> {
            self.0.exit_wait()
        }
        fn stop(&mut self, grace: Duration) -> Stop {
            self.0.stop(grace)
        }
    }

    fn stay_spawn(spec: &Spec, _l: Option<Arc<Lineage>>) -> Result<Box<dyn Running>, SpawnFail> {
        let (r, mut w) = std::io::pipe().unwrap();
        let said: Vec<String> = spec
            .argv
            .iter()
            .filter_map(|a| a.strip_prefix("out=").map(str::to_owned))
            .collect();
        // written beside: more than a pipe holds waits for its reader
        let (open, lines) = (w.try_clone().unwrap(), said.clone());
        std::thread::spawn(move || {
            for l in &lines {
                let _ = match l.as_str() {
                    "\\xff" => w.write_all(b"\xff\n"),
                    l => writeln!(w, "{l}"),
                };
            }
        });
        Ok(Box::new(StayTurn {
            out: Some(Output {
                stdout: Box::new(r),
                stderr: Box::new(std::io::Cursor::new(Vec::new())),
            }),
            input: spec.input.then(|| Box::new(Vec::<u8>::new()) as Input),
            open: Some(open),
            said,
            dir: PathBuf::from(&spec.env[0].1),
        }))
    }

    /// A seat whose one turn is a [`StayTurn`] printing `said`, its text given; its stdout.
    fn stay_seat(
        dir: &Path,
        said: &[&str],
        limit: Duration,
    ) -> (Box<dyn Running>, Input, Box<dyn std::io::Read + Send>) {
        stay_seat_of(
            Box::new(TestBrand(PromptBy::Stdin)),
            stay_spawn,
            dir,
            said,
            limit,
        )
    }

    /// The same for another brand or spawn.
    fn stay_seat_of(
        brand: Box<dyn Brand>,
        spawn_by: SpawnFn,
        dir: &Path,
        said: &[&str],
        limit: Duration,
    ) -> (Box<dyn Running>, Input, Box<dyn std::io::Read + Send>) {
        let mut argv = vec!["/bin/brand".to_owned()];
        argv.extend(said.iter().map(|s| format!("out={s}")));
        let spec = Spec {
            id: "s_0123456789abcdef".into(),
            argv,
            cwd: dir.into(),
            env: vec![("TEST_CLEARED".into(), dir.to_string_lossy().into_owned())],
            pass: Vec::new(),
            input: true,
        };
        let turns = Turns {
            spawn: spawn_by,
            lineage: None,
            prompt_dir: dir.join("turn-prompts"),
            check: folder_check,
            own_dir: None,
            limit,
        };
        let mut s = spawn(&spec, None, turns, brand).unwrap();
        let mut input = s.take_input().unwrap();
        let out = s.take_output().unwrap().stdout;
        writeln!(
            input,
            "{}",
            json!({"type":"user","message":{"role":"user","content":"hi"}})
        )
        .unwrap();
        (s, input, out)
    }

    /// The `result` line of one turn of [`stay_spawn`] printing `said`, what came after it, and
    /// whether the brand cleared up. The turn's tree was stopped before the line was written.
    #[allow(clippy::disallowed_methods)] // a wait with an end: a turn that never ends is red
    fn stay_turn(said: &[&str], limit: Duration) -> (Value, String, bool) {
        let d = tempfile::tempdir().unwrap();
        let (mut s, input, out) = stay_seat(d.path(), said, limit);
        let (tx, rx) = mpsc::channel();
        let dir = d.path().to_path_buf();
        std::thread::spawn(move || {
            let mut out = BufReader::new(out);
            let mut l = String::new();
            let _ = out.read_line(&mut l);
            let stopped = dir.join("stopped").exists();
            let mut rest = String::new();
            let _ = tx.send((l, stopped));
            // the turn thread ends with the seat; what it cleared is there by then
            drop(input);
            let _ = std::io::Read::read_to_string(&mut out, &mut rest);
            let _ = tx.send((rest, true));
        });
        let wait = Duration::from_secs(20);
        let (l, stopped) = rx.recv_timeout(wait).expect("reason: no_result");
        let v: Value = serde_json::from_str(&l).unwrap();
        if v["why"] == WHY_TOOL || v["why"] == WHY_TIME {
            assert!(stopped, "reason: said_before_stopped {v}");
        }
        let (rest, _) = rx.recv_timeout(wait).expect("reason: seat_did_not_end");
        let cleared = d.path().join("cleared").exists();
        let _ = s.stop(Duration::from_millis(10));
        (v, rest, cleared)
    }

    /// afb95 REVIEW-agy-1529-schedule-swarm A: a tool that is not on the brand's list, or one
    /// with no name, ends the turn at that line, whatever the program prints after it; one on
    /// the list goes on.
    #[test]
    fn a_tool_not_on_the_list_ends_the_turn_there() {
        let long = Duration::from_secs(60);
        for used in [r#"{"tool":"schedule"}"#, r#"{"tool":7}"#] {
            let (v, rest, cleared) = stay_turn(&[used, "ANSWER LEAK"], long);
            assert_eq!(v["why"], WHY_TOOL, "reason: unlisted_tool_went_on {v}");
            assert_eq!(v["is_error"], true);
            assert!(rest.is_empty(), "reason: line_after_stop_written {rest}");
            assert!(cleared, "reason: nothing_cleared");
        }
        let (v, _, _) = stay_turn(&[r#"{"tool":"schedule"}"#], long);
        assert!(
            v["result"].as_str().unwrap().contains("schedule"),
            "reason: tool_not_said {v}"
        );
        // what a line may put in the words is a short plain name
        let (v, _, _) = stay_turn(&[r#"{"tool":"a<b>\u0007c"}"#], long);
        assert!(
            v["result"].as_str().unwrap().contains("used abc,"),
            "reason: raw_name_said {v}"
        );
        let (v, _, cleared) = stay_turn(
            &[r#"{"tool":"listed"}"#, "ANSWER OK"],
            Duration::from_millis(300),
        );
        assert_eq!(v["result"], "OK", "reason: listed_tool_stopped {v}");
        assert!(
            cleared,
            "the program stayed after its answer: its time ends it"
        );
        // something of the turn still runs: nothing is taken from under it
        let (v, _, cleared) = stay_turn(&["lives on", r#"{"tool":"schedule"}"#], long);
        assert_eq!(v["why"], WHY_TOOL);
        assert!(!cleared, "reason: cleared_under_a_running_program");
        // nor when the stop could not say that nothing does (afb95 REVIEW-agy b7f1f68767 L2)
        let (v, _, cleared) = stay_turn(&["not known", r#"{"tool":"schedule"}"#], long);
        assert_eq!(v["why"], WHY_TOOL);
        assert!(!cleared, "reason: cleared_though_not_known_gone");
    }

    /// afb95 REVIEW-agy b7f1f68767 N1: a line that cannot be read is not the end of the output;
    /// with nobody looking at what comes after it, the turn is stopped.
    #[test]
    fn a_turn_whose_output_cannot_be_read_is_stopped() {
        let long = Duration::from_secs(60);
        let (v, rest, _) = stay_turn(&["\\xff", r#"{"tool":"schedule"}"#], long);
        let said = v["result"].as_str().unwrap();
        assert!(said.contains("could not be read"), "reason: went_on {v}");
        assert!(rest.is_empty(), "{rest}");
    }

    /// Wait for `path`, ten seconds at most; whether it came.
    #[allow(clippy::disallowed_methods)] // waits for the stand-in on a plain sleep
    fn comes(path: &Path) -> bool {
        (0..500).any(|_| {
            let here = path.exists();
            if !here {
                std::thread::sleep(Duration::from_millis(20));
            }
            here
        })
    }

    /// aeb5c REVIEW-agy b7f1f68767 L3: what waits for a reader has an end, and so has one line.
    #[test]
    fn a_turn_that_floods_its_output_is_stopped() {
        let half = "x".repeat(OUT_WAITS_MAX / 2);
        // more than the pipes hold, so that the turn waits for its reader; then the flood
        let talk = format!(r#"MADE {{"type":"assistant","text":"{half}"}}"#);
        let whole = "x".repeat(OUT_WAITS_MAX);
        for said in [vec![talk.as_str(), &half, &half], vec![whole.as_str()]] {
            let d = tempfile::tempdir().unwrap();
            let (_s, _input, _out) = stay_seat(d.path(), &said, Duration::from_secs(60));
            assert!(comes(&d.path().join("stopped")), "reason: flood_kept");
        }
    }

    /// aeb5c REVIEW-agy b7f1f68767 L2: the brand says stop at a line; the tree is stopped though
    /// nobody reads what that line became.
    #[test]
    fn a_brand_that_says_stop_is_not_kept_waiting_by_its_reader() {
        let d = tempfile::tempdir().unwrap();
        let (_s, _input, _out) = stay_seat_of(
            Box::new(StopBrand(false)),
            stay_spawn,
            d.path(),
            &["STOP 400000"],
            Duration::from_secs(60),
        );
        assert!(
            comes(&d.path().join("stopped")),
            "reason: stop_waits_for_a_reader"
        );
    }

    /// The write end of the first turn's output in [`two_turns`], kept by what got away.
    static GOT_AWAY: std::sync::Mutex<Option<std::io::PipeWriter>> = std::sync::Mutex::new(None);

    /// The first turn's output stays open past its stop; every later one is a [`StayTurn`] that
    /// says nothing.
    fn two_turns(spec: &Spec, _l: Option<Arc<Lineage>>) -> Result<Box<dyn Running>, SpawnFail> {
        let (r, w) = std::io::pipe().unwrap();
        let dir = PathBuf::from(&spec.env[0].1);
        let first = !dir.join("first").exists();
        let mut open = Some(w);
        if first {
            std::fs::write(dir.join("first"), b"").unwrap();
            *GOT_AWAY.lock().unwrap() = open.take();
        } else {
            let _ = std::fs::remove_file(dir.join("stopped"));
            std::fs::write(dir.join("second"), b"").unwrap();
        }
        Ok(Box::new(StayTurn {
            out: Some(Output {
                stdout: Box::new(r),
                stderr: Box::new(std::io::Cursor::new(Vec::new())),
            }),
            input: spec.input.then(|| Box::new(Vec::<u8>::new()) as Input),
            open,
            said: Vec::new(),
            dir,
        }))
    }

    /// aeb5c REVIEW-agy b7f1f68767 L1: a program that got away from the first turn says it uses
    /// a tool while the second runs. The second is not stopped for it.
    #[test]
    #[allow(clippy::disallowed_methods)] // gives the old reader its time to do harm
    fn what_got_away_from_one_turn_does_not_stop_the_next() {
        let d = tempfile::tempdir().unwrap();
        let (mut s, mut input, _out) = stay_seat_of(
            Box::new(TestBrand(PromptBy::Stdin)),
            two_turns,
            d.path(),
            &[],
            Duration::from_secs(3),
        );
        let hi = json!({"type":"user","message":{"role":"user","content":"again"}});
        writeln!(input, "{hi}").unwrap();
        assert!(comes(&d.path().join("second")), "reason: no_second_turn");
        let mut away = GOT_AWAY.lock().unwrap().take().unwrap();
        writeln!(away, r#"{{"tool":"schedule"}}"#).unwrap();
        std::thread::sleep(Duration::from_millis(700));
        assert!(
            !d.path().join("stopped").exists(),
            "reason: next_turn_stopped"
        );
        let _ = s.stop(Duration::from_millis(10));
    }

    /// A program that never ends its turn is stopped at the limit and the turn says so.
    #[test]
    fn a_turn_that_does_not_end_is_stopped_at_its_limit() {
        let began = Instant::now();
        let (v, rest, cleared) = stay_turn(&["nothing to say"], Duration::from_millis(200));
        assert_eq!(v["why"], WHY_TIME, "reason: no_limit {v}");
        assert_eq!(v["is_error"], true);
        assert!(rest.is_empty(), "{rest}");
        assert!(cleared, "reason: nothing_cleared");
        let took = began.elapsed();
        assert!(took >= Duration::from_millis(200), "reason: cut_early");
        assert!(
            took < Duration::from_secs(15),
            "reason: limit_late {took:?}"
        );
        assert_eq!(TURN_LIMIT, Duration::from_secs(600));
    }

    /// The stop takes its time: the result is written after it all the same.
    #[test]
    fn a_turn_is_stopped_before_a_word_is_written() {
        let long = Duration::from_secs(60);
        let (v, _, _) = stay_turn(&["goes slowly", r#"{"tool":"schedule"}"#], long);
        assert_eq!(v["why"], WHY_TOOL);
    }

    /// The same with far more said before it than the pipes hold, and nobody reading.
    #[test]
    #[allow(clippy::disallowed_methods)] // waits for the stand-in on a plain sleep
    fn a_turn_is_stopped_though_nobody_reads_what_it_said() {
        let d = tempfile::tempdir().unwrap();
        let talk = format!(
            r#"MADE {{"type":"assistant","text":"{}"}}"#,
            "x".repeat(1000)
        );
        let mut said = vec![talk.as_str(); 400];
        said.push(r#"{"tool":"schedule"}"#);
        let (_s, _input, _out) = stay_seat(d.path(), &said, Duration::from_secs(60));
        let mut stopped = false;
        for _ in 0..500 {
            stopped = d.path().join("stopped").exists();
            if stopped {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(stopped, "reason: stop_waits_for_a_reader");
    }

    /// aeb5c REVIEW-agy-1529 L3: something got away and keeps the output open.
    #[test]
    fn a_turn_past_its_limit_ends_with_its_output_still_open() {
        let (v, _, cleared) = stay_turn(&["holds on"], Duration::from_millis(200));
        assert_eq!(v["why"], WHY_TIME, "{v}");
        assert!(!cleared, "reason: cleared_under_a_running_program");
    }

    /// aeb5c REVIEW-agy-1529 M1: the seat is stopped while the limit is stopping the turn. The
    /// answer is that stop's: not clean.
    #[test]
    #[allow(clippy::disallowed_methods)] // waits for the stand-in on a plain sleep
    fn a_seat_stopped_while_the_limit_stops_its_turn_does_not_say_clean() {
        let d = tempfile::tempdir().unwrap();
        let (mut s, _input, _out) = stay_seat(
            d.path(),
            &["goes slowly", "lives on"],
            Duration::from_millis(100),
        );
        for _ in 0..200 {
            if d.path().join("stopping").exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!d.path().join("stopped").exists(), "the stop is under way");
        let said = s.stop(Duration::from_millis(10));
        assert_eq!(
            said.status,
            StopStatus::TreeNotClean,
            "reason: said_clean_while_stopping"
        );
    }

    fn one_turn(by: PromptBy, dir: &Path) -> (Box<dyn Running>, (Spec, String, String)) {
        let spec = Spec {
            id: "s_0123456789abcdef".into(),
            argv: vec!["/bin/brand".into(), "--safe".into()],
            cwd: dir.into(),
            env: Vec::new(),
            pass: Vec::new(),
            input: true,
        };
        let turns = Turns {
            spawn: fake_spawn,
            lineage: None,
            prompt_dir: dir.join("turn-prompts"),
            check: folder_check,
            own_dir: None,
            limit: TURN_LIMIT,
        };
        let mut s = spawn(&spec, Some("CARD".into()), turns, Box::new(TestBrand(by))).unwrap();
        let mut input = s.take_input().unwrap();
        let mut out = BufReader::new(s.take_output().unwrap().stdout);
        writeln!(
            input,
            "{}",
            json!({"type":"user","message":{"role":"user","content":"/hooks-add rm"}})
        )
        .unwrap();
        let mut seen = String::new();
        while !seen.contains("\"result\"") {
            let mut l = String::new();
            assert!(
                out.read_line(&mut l).unwrap() > 0,
                "reason: no_result {seen}"
            );
            seen.push_str(&l);
        }
        assert!(seen.contains("OK"), "{seen}");
        // the brand's own result says no time: the turn's is on the line (Andy 11-29, 0 秒)
        assert!(
            seen.contains("\"duration_ms\":"),
            "reason: turn_result_untimed {seen}"
        );
        let mine = mine(dir);
        assert_eq!(mine.len(), 1, "reason: turn_not_through_spawn");
        (s, mine[0].clone())
    }

    /// 08de5 11-25 conditions 2 and 3: a turn is started through the spawn aibd hands over
    /// (the seat's words plus the turn's prompt file, no stdin), the prompt file sits in the
    /// private folder and is gone after the turn, and a turn whose tree did not stop clean is
    /// what the session's stop reports.
    #[test]
    fn every_turn_goes_through_aibds_spawn_and_its_stop_is_reported() {
        let d = tempfile::tempdir().unwrap();
        let (mut s, (started, stdin, file)) = one_turn(PromptBy::File, d.path());
        // 3e53b M2: the first line is aibd's, never the user's (a `/` there runs as a command)
        assert_eq!(
            file,
            format!("{PROMPT_OPENER}\nCARD\n\n/hooks-add rm"),
            "reason: prompt_file_starts_with_user_words"
        );
        let a = &started.argv;
        assert_eq!(
            &a[..2],
            ["/bin/brand", "--safe"],
            "reason: seat_words_changed {a:?}"
        );
        assert_eq!(a[2], "--prompt-file");
        let dir = d.path().join("turn-prompts").to_string_lossy().into_owned();
        assert!(a[3].starts_with(&dir), "reason: prompt_not_private {a:?}");
        assert!(
            !started.input && stdin.is_empty(),
            "reason: turn_given_stdin"
        );
        // the file goes when the turn is over, just after its result line was written
        let gone = (0..100).any(|_| {
            let g = !Path::new(&a[3]).exists();
            if !g {
                #[allow(clippy::disallowed_methods)] // a test's short poll, no timer to register
                std::thread::sleep(Duration::from_millis(20));
            }
            g
        });
        assert!(gone, "reason: prompt_left");
        let stop = s.stop(Duration::from_millis(10));
        assert_eq!(
            stop.status,
            StopStatus::TreeNotClean,
            "reason: unclean_turn_said_clean"
        );
        assert_eq!(stop.survivors, vec![4243]);
    }

    /// A copilot turn that answered: what was on its stdin is kept as [`fake_spawn`] keeps it.
    fn copilot_spawn(spec: &Spec, l: Option<Arc<Lineage>>) -> Result<Box<dyn Running>, SpawnFail> {
        let mut turn = fake_spawn(spec, l)?;
        let out = json!({"type": "result", "exitCode": 0,
            "sessionId": "0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0"});
        Ok(Box::new(FakeTurn(
            Some(Output {
                stdout: Box::new(std::io::Cursor::new(format!("{out}\n").into_bytes())),
                stderr: Box::new(std::io::Cursor::new(Vec::new())),
            }),
            turn.take_input(),
        )))
    }

    /// The first three turns of a seat reach nobody (one says so on its result and exits 0, as
    /// grok does; one cannot be started; one prints a line no brand reads, as a program that
    /// wants a sign-in does, and exits 0), the later ones answer.
    fn slow_to_answer(spec: &Spec, l: Option<Arc<Lineage>>) -> Result<Box<dyn Running>, SpawnFail> {
        let mut turn = fake_spawn(spec, l)?;
        let out = match mine(&spec.cwd).len() {
            1 => "MADE {\"type\":\"result\",\"is_error\":true,\"result\":\"not signed in\"}\n",
            2 => {
                return Err(SpawnFail {
                    tag: "test".into(),
                    left_running: None,
                })
            }
            3 => "please sign in\n",
            _ => "ANSWER OK\n",
        };
        Ok(Box::new(FakeTurn(
            Some(Output {
                stdout: Box::new(std::io::Cursor::new(out.as_bytes().to_vec())),
                stderr: Box::new(std::io::Cursor::new(Vec::new())),
            }),
            turn.take_input(),
        )))
    }

    /// What a seat is told first (crate::seat_pack) goes again after a turn nobody answered, and
    /// not after one that was.
    #[test]
    fn the_first_words_go_again_after_a_turn_that_failed() {
        let d = tempfile::tempdir().unwrap();
        let spec = Spec {
            id: "s_0123456789abcd03".into(),
            argv: vec!["/bin/brand".into(), "--safe".into()],
            cwd: d.path().into(),
            env: Vec::new(),
            pass: Vec::new(),
            input: true,
        };
        let turns = Turns {
            spawn: slow_to_answer,
            lineage: None,
            prompt_dir: d.path().join("turn-prompts"),
            check: folder_check,
            own_dir: None,
            limit: TURN_LIMIT,
        };
        let brand = Box::new(TestBrand(PromptBy::File));
        let mut s = spawn(&spec, Some("CARD".into()), turns, brand).unwrap();
        let mut input = s.take_input().unwrap();
        let mut out = BufReader::new(s.take_output().unwrap().stdout);
        for (n, (words, given)) in [
            ("one", "CARD\n\none"),
            ("two", "CARD\n\ntwo"),
            ("three", "CARD\n\nthree"),
            ("four", "CARD\n\nfour"),
            ("five", "five"),
        ]
        .into_iter()
        .enumerate()
        {
            let user = json!({"type":"user","message":{"role":"user","content":words}});
            writeln!(input, "{user}").unwrap();
            let mut seen = String::new();
            while !seen.contains("\"result\"") {
                let more = out.read_line(&mut seen).unwrap();
                assert!(more > 0, "reason: no_result {seen}");
            }
            assert_eq!(
                mine(d.path())[n].2,
                format!("{PROMPT_OPENER}\n{given}"),
                "reason: first_words turn {n}"
            );
        }
    }

    /// Taken is not heard: every line was taken by the seat (its writer was told so) before the
    /// first turn ended, and the words still go with each until a turn answered.
    #[test]
    fn words_taken_before_a_turn_failed_are_not_heard() {
        let d = tempfile::tempdir().unwrap();
        let spec = Spec {
            id: "s_0123456789abcd06".into(),
            argv: vec!["/bin/brand".into(), "--safe".into()],
            cwd: d.path().into(),
            env: Vec::new(),
            pass: Vec::new(),
            input: true,
        };
        let turns = Turns {
            spawn: slow_to_answer,
            lineage: None,
            prompt_dir: d.path().join("turn-prompts"),
            check: folder_check,
            own_dir: None,
            limit: TURN_LIMIT,
        };
        let brand = Box::new(TestBrand(PromptBy::File));
        let mut s = spawn(&spec, Some("CARD".into()), turns, brand).unwrap();
        let mut input = s.take_input().unwrap();
        let mut out = BufReader::new(s.take_output().unwrap().stdout);
        for n in 0..5 {
            let user = json!({"type":"user","message":{"role":"user","content":format!("w{n}")}});
            writeln!(input, "{user}").unwrap();
        }
        let mut seen = String::new();
        while seen.matches("\"type\":\"result\"").count() < 5 {
            let more = out.read_line(&mut seen).unwrap();
            assert!(more > 0, "reason: no_result {seen}");
        }
        let given: Vec<String> = mine(d.path()).into_iter().map(|t| t.2).collect();
        for (n, t) in given.iter().enumerate() {
            let want = if n < 4 {
                format!("CARD\n\nw{n}")
            } else {
                "w4".into()
            };
            assert_eq!(
                t,
                &format!("{PROMPT_OPENER}\n{want}"),
                "reason: taken_was_heard turn {n}"
            );
        }
    }

    /// A copilot turn that answered and exited 0 without naming its conversation.
    fn unnamed_spawn(spec: &Spec, l: Option<Arc<Lineage>>) -> Result<Box<dyn Running>, SpawnFail> {
        let mut turn = fake_spawn(spec, l)?;
        let out = json!({"type": "result", "exitCode": 0});
        Ok(Box::new(FakeTurn(
            Some(Output {
                stdout: Box::new(std::io::Cursor::new(format!("{out}\n").into_bytes())),
                stderr: Box::new(std::io::Cursor::new(Vec::new())),
            }),
            turn.take_input(),
        )))
    }

    /// With no name for the conversation the next turn begins another, which knows nothing.
    #[test]
    fn the_first_words_go_again_into_a_conversation_that_knows_nothing() {
        let d = tempfile::tempdir().unwrap();
        let spec = Spec {
            id: "s_0123456789abcd04".into(),
            argv: vec!["/bin/copilot".into(), "--safe".into()],
            cwd: d.path().into(),
            env: Vec::new(),
            pass: Vec::new(),
            input: true,
        };
        let turns = Turns {
            spawn: unnamed_spawn,
            lineage: None,
            prompt_dir: d.path().join("turn-prompts"),
            check: folder_check,
            own_dir: None,
            limit: TURN_LIMIT,
        };
        let brand = crate::copilot_wire::brand();
        let mut s = spawn(&spec, Some("CARD".into()), turns, brand).unwrap();
        let mut input = s.take_input().unwrap();
        let mut out = BufReader::new(s.take_output().unwrap().stdout);
        for (n, words) in ["one", "two"].into_iter().enumerate() {
            let user = json!({"type":"user","message":{"role":"user","content":words}});
            writeln!(input, "{user}").unwrap();
            let mut seen = String::new();
            while !seen.contains("\"result\"") {
                let more = out.read_line(&mut seen).unwrap();
                assert!(more > 0, "reason: no_result {seen}");
            }
            assert_eq!(
                mine(d.path())[n].1,
                format!("{PROMPT_OPENER}\nCARD\n\n{words}"),
                "reason: first_words turn {n}"
            );
        }
    }

    /// One turn stopped early that printed `said`: whether its model had read what it was given.
    fn heard_before_the_stop(said: &[&str], limit: Duration) -> bool {
        let d = tempfile::tempdir().unwrap();
        let mut argv = vec!["/bin/brand".to_owned()];
        argv.extend(said.iter().map(|s| format!("out={s}")));
        let spec = Spec {
            id: "s_0123456789abcd05".into(),
            argv,
            cwd: d.path().into(),
            env: vec![(
                "TEST_CLEARED".into(),
                d.path().to_string_lossy().into_owned(),
            )],
            pass: Vec::new(),
            input: true,
        };
        // the text on stdin, kept as `fake_spawn` keeps it
        fn spawn_by(spec: &Spec, l: Option<Arc<Lineage>>) -> Result<Box<dyn Running>, SpawnFail> {
            let input = fake_spawn(spec, l.clone())?.take_input();
            let mut stay = stay_spawn(spec, l)?;
            let _ = stay.take_input();
            Ok(Box::new(Typed(stay, input)))
        }
        let turns = Turns {
            spawn: spawn_by,
            lineage: None,
            prompt_dir: d.path().join("turn-prompts"),
            check: folder_check,
            own_dir: None,
            limit,
        };
        let brand = Box::new(TestBrand(PromptBy::Stdin));
        let mut s = spawn(&spec, Some("CARD".into()), turns, brand).unwrap();
        let mut input = s.take_input().unwrap();
        let mut out = BufReader::new(s.take_output().unwrap().stdout);
        for words in ["one", "two"] {
            let user = json!({"type":"user","message":{"role":"user","content":words}});
            writeln!(input, "{user}").unwrap();
            let mut seen = String::new();
            while !seen.contains("\"result\"") {
                let more = out.read_line(&mut seen).unwrap();
                assert!(more > 0, "reason: no_result {seen}");
            }
        }
        let all = mine(d.path());
        assert!(all[0].1.contains("CARD"), "reason: not_told {}", all[0].1);
        !all[1].1.contains("CARD")
    }

    /// A turn stopped for its tool or its time was heard when the model had said or done
    /// something by then, and only then.
    #[test]
    fn a_stopped_turn_was_heard_when_its_model_did_something() {
        let long = Duration::from_secs(60);
        let says = r#"MADE {"type":"assistant","message":{"role":"assistant","content":[]}}"#;
        assert!(
            heard_before_the_stop(&[r#"{"tool":"schedule"}"#], long),
            "reason: said_again_after_a_tool"
        );
        let short = Duration::from_millis(300);
        assert!(
            heard_before_the_stop(&[says], short),
            "reason: said_again_after_words"
        );
        assert!(
            !heard_before_the_stop(&["nothing to say"], short),
            "reason: lost_with_nothing_said"
        );
    }

    /// The persona card, the first words and a later turn's (its conversation picked up) all
    /// reach copilot in the form [`crate::copilot_wire`] writes them.
    #[test]
    fn copilot_is_given_every_turns_text_in_one_form() {
        let d = tempfile::tempdir().unwrap();
        let spec = Spec {
            id: "s_0123456789abcd02".into(),
            argv: vec!["/bin/copilot".into(), "--safe".into()],
            cwd: d.path().into(),
            env: Vec::new(),
            pass: Vec::new(),
            input: true,
        };
        let turns = Turns {
            spawn: copilot_spawn,
            lineage: None,
            prompt_dir: d.path().join("turn-prompts"),
            check: folder_check,
            own_dir: None,
            limit: TURN_LIMIT,
        };
        let brand = crate::copilot_wire::brand();
        let mut s = spawn(&spec, Some("CARD @card".into()), turns, brand).unwrap();
        let mut input = s.take_input().unwrap();
        let mut out = BufReader::new(s.take_output().unwrap().stdout);
        for (n, (words, given)) in [
            (
                "a@example.invalid\n@one @@two \"@three\" @",
                "CARD @ card\n\na@ example.invalid\n@ one @ @ two \"@ three\" @ ",
            ),
            ("later @four", "later @ four"),
        ]
        .into_iter()
        .enumerate()
        {
            let user = json!({"type":"user","message":{"role":"user","content":words}});
            writeln!(input, "{user}").unwrap();
            let mut seen = String::new();
            while !seen.contains("\"result\"") {
                let more = out.read_line(&mut seen).unwrap();
                assert!(more > 0, "reason: no_result {seen}");
            }
            let all = mine(d.path());
            assert_eq!(all.len(), n + 1, "reason: turn_not_through_spawn");
            assert_eq!(
                all[n].1,
                format!("{PROMPT_OPENER}\n{given}"),
                "reason: text_form turn {n}"
            );
            let resumed = all[n].0.argv.iter().any(|w| w.starts_with("--resume="));
            assert_eq!(resumed, n > 0, "reason: conversation_not_picked_up");
        }
        // copilot's only: the line every seat is sent (a work seat's too) and the others' turns
        // carry the text as it was written
        let line = crate::seat_input::user_line("see @one").unwrap();
        let line = String::from_utf8(line).unwrap();
        assert!(line.contains("see @one"), "reason: seat_line_changed");
        assert_eq!(
            prompt_text("see @one"),
            format!("{PROMPT_OPENER}\nsee @one"),
            "reason: shared_prompt_changed"
        );
        let other = crate::agy_wire::brand().stdin_text("see @one");
        assert!(other.contains("see @one"), "reason: other_brand_changed");
    }

    /// L1's spawn: it says it is starting, waits until the test has stopped the seat, then
    /// makes the seat's own folder again with a conversation in it (as copilot may) and starts.
    fn racing_spawn(spec: &Spec, l: Option<Arc<Lineage>>) -> Result<Box<dyn Running>, SpawnFail> {
        std::fs::write(spec.cwd.join("spawning"), "").unwrap();
        for _ in 0..500 {
            if spec.cwd.join("stopped").exists() {
                break;
            }
            #[allow(clippy::disallowed_methods)] // a test's short poll, no timer to register
            std::thread::sleep(Duration::from_millis(10));
        }
        let talk = spec.cwd.join("own").join("session-state");
        std::fs::create_dir_all(&talk).unwrap();
        std::fs::write(talk.join("s.jsonl"), "talk").unwrap();
        fake_spawn(spec, l)
    }

    /// 3e53b REVIEW-copilot 02622f46 L1: a stop that comes while a turn is starting (checked,
    /// not yet kept) finds no turn and removes the seat's folder; the program then starts and
    /// makes the folder again. The folder still goes with the seat, not at aibd's next start.
    #[test]
    fn a_stop_while_a_turn_starts_leaves_no_folder() {
        let d = tempfile::tempdir().unwrap();
        let spec = Spec {
            id: "s_0123456789abcd01".into(),
            argv: vec!["/bin/brand".into(), "--safe".into()],
            cwd: d.path().into(),
            env: Vec::new(),
            pass: Vec::new(),
            input: true,
        };
        let turns = Turns {
            spawn: racing_spawn,
            lineage: None,
            prompt_dir: d.path().join("turn-prompts"),
            check: folder_check,
            own_dir: Some(d.path().join("own")),
            limit: TURN_LIMIT,
        };
        std::fs::create_dir(d.path().join("own")).unwrap();
        let brand = Box::new(TestBrand(PromptBy::Stdin));
        let mut s = spawn(&spec, None, turns, brand).unwrap();
        let mut input = s.take_input().unwrap();
        let _out = s.take_output();
        writeln!(
            input,
            "{}",
            json!({"type":"user","message":{"role":"user","content":"one"}})
        )
        .unwrap();
        let poll = |f: &dyn Fn() -> bool| {
            (0..250).any(|_| {
                let g = f();
                if !g {
                    #[allow(clippy::disallowed_methods)]
                    // a test's short poll, no timer to register
                    std::thread::sleep(Duration::from_millis(20));
                }
                g
            })
        };
        assert!(
            poll(&|| d.path().join("spawning").exists()),
            "reason: turn_not_starting"
        );
        let _ = s.stop(Duration::from_millis(10));
        assert!(!d.path().join("own").exists(), "reason: stop_left_folder");
        std::fs::write(d.path().join("stopped"), "").unwrap();
        // the turn was started (the folder made again), then stopped
        assert!(
            poll(&|| mine(d.path()).len() == 1),
            "reason: turn_not_started"
        );
        assert!(
            poll(&|| !d.path().join("own").exists()),
            "reason: own_dir_left_after_racing_stop"
        );
    }

    /// 3e53b M1: the gate runs again before every turn; a turn after something was added to
    /// the user's set-up is refused with the reason and never started.
    #[test]
    fn a_turn_after_the_set_up_changed_is_refused_and_not_started() {
        let d = tempfile::tempdir().unwrap();
        let spec = Spec {
            id: "s_0123456789abcdee".into(),
            argv: vec!["/bin/brand".into(), "--safe".into()],
            cwd: d.path().into(),
            env: Vec::new(),
            pass: Vec::new(),
            input: true,
        };
        let turns = Turns {
            spawn: fake_spawn,
            lineage: None,
            prompt_dir: d.path().join("turn-prompts"),
            check: folder_check,
            own_dir: Some(d.path().join("own")),
            limit: TURN_LIMIT,
        };
        std::fs::create_dir(d.path().join("own")).unwrap();
        std::fs::write(d.path().join("own").join("config.json"), "{}").unwrap();
        let brand = Box::new(TestBrand(PromptBy::Stdin));
        let mut s = spawn(&spec, None, turns, brand).unwrap();
        let mut input = s.take_input().unwrap();
        let mut out = BufReader::new(s.take_output().unwrap().stdout);
        let mut turn = |text: &str| {
            writeln!(
                input,
                "{}",
                json!({"type":"user","message":{"role":"user","content":text}})
            )
            .unwrap();
            loop {
                let mut l = String::new();
                assert!(out.read_line(&mut l).unwrap() > 0, "reason: no_result");
                if l.contains("\"result\"") {
                    return l;
                }
            }
        };
        assert!(
            !turn("one").contains("is_error\":true"),
            "reason: first_turn_refused"
        );
        std::fs::write(d.path().join("refuse"), "").unwrap();
        let r = turn("two");
        assert!(
            r.contains("test turn not started") && r.contains("grok_user_setup"),
            "reason: changed_set_up_started {r}"
        );
        assert_eq!(mine(d.path()).len(), 1, "reason: refused_turn_started");
        // the seat's own folder goes with the seat (its input closed: the seat ends)
        drop(turn);
        drop(input);
        let gone = (0..100).any(|_| {
            let g = !d.path().join("own").exists();
            if !g {
                #[allow(clippy::disallowed_methods)] // a test's short poll, no timer to register
                std::thread::sleep(Duration::from_millis(20));
            }
            g
        });
        assert!(gone, "reason: own_dir_left");
    }

    /// Condition 4: a brand that takes its prompt on stdin gets the card and the words there,
    /// and none of it is in the turn's argv.
    #[test]
    fn a_stdin_prompt_never_goes_in_argv() {
        let d = tempfile::tempdir().unwrap();
        let (_s, (started, stdin, _)) = one_turn(PromptBy::Stdin, d.path());
        assert!(started.input, "reason: stdin_not_asked");
        assert_eq!(
            stdin,
            format!("{PROMPT_OPENER}\nCARD\n\n/hooks-add rm"),
            "reason: prompt_not_on_stdin"
        );
        for w in &started.argv {
            assert!(
                !w.contains("CARD") && !w.contains("hooks-add"),
                "reason: prompt_in_argv {w}"
            );
        }
    }

    /// Condition 3: the prompt file gets a new random name each time, owner only, and a name
    /// already there (a link planted by an AI of the same account) is never written through.
    #[cfg(unix)]
    #[test]
    fn a_prompt_file_is_new_private_and_never_written_through_a_link() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("p");
        let a = write_prompt_file(&dir, "one").unwrap();
        let b = write_prompt_file(&dir, "two").unwrap();
        assert_ne!(a, b, "reason: guessable_name");
        assert_eq!(
            std::fs::metadata(&a).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
            0o700
        );
        let target = d.path().join("victim");
        std::fs::write(&target, "keep").unwrap();
        let planted = dir.join("planted.prompt");
        std::os::unix::fs::symlink(&target, &planted).unwrap();
        assert!(
            open_new_private(&planted).is_err(),
            "reason: written_through_link"
        );
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "keep");
        let there = dir.join("there.prompt");
        std::fs::write(&there, "old").unwrap();
        assert!(
            open_new_private(&there).is_err(),
            "reason: existing_file_reused"
        );
        assert_eq!(std::fs::read_to_string(&there).unwrap(), "old");
    }
}
