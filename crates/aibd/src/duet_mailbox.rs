//! The Duet seat's GitHub mailbox (claudebot design addendum §6.6–§6.14, §6.13 step 2): a
//! built-in plugin, off by default, that lets aibd itself carry letters between the 1.x mail
//! ledger and one GitHub pull request that serves as a bot seat's mailbox. No AI program sits
//! between: aibd posts and reads the comments with the system's curl ([`crate::pr_api::Curl`],
//! the token on its standard input, never in an argument).
//!
//! - Settings: `<data>/duet-mailbox.json` ([`SETTINGS_FILE`], unknown fields refused): the
//!   repository (`owner/name`), the pull request's number, the bot seat's five-hex code in the
//!   ledger, and optionally the GitHub logins whose `[Duet]` comments count. Nothing about any
//!   account, repository, host or token is written in this file's code. No field is added to
//!   `revive-policy.json` (§6.12 item 2).
//! - Token: on macOS the one aibd already keeps for that repository in the login keychain
//!   ([`crate::pr_api::item_of`], set with the page's GitHub token button and the owner's
//!   fingerprint); on Windows and Linux (or by choice) a file of its own named by `token_file`
//!   ([`token_from_file`]). It is read for one pass, used through [`Wire`], and zeroed when
//!   dropped; curl gets it on standard input on all three systems ([`system_curl`]).
//! - Out: each open letter in the bot seat's ledger folder (queued, delivered or read; a letter
//!   held for a person is left alone) that aibd has not posted yet is read with
//!   `aib_dmq_store::recv::take` as the seat, then posted as one comment starting with
//!   [`PREFIX_OUT`] and naming the letter's id. The letter id and the comment id are kept in
//!   `<data>/duet-mailbox-state.json` ([`STATE_FILE`]), so a letter is posted once.
//! - In: the pull request's comments newer than the last one read. Only a comment that starts
//!   with [`PREFIX_IN`] (and, when the settings name logins, is written by one of them) and
//!   then names a letter aibd posted counts. Its text closes that letter with the text as the
//!   reason (`aib_dmq_store::recv::close`), which is how a 1.x seat answers: the mirror
//!   ([`crate::dm_import::reply_of`]) shows it as the seat's reply in the same conversation.
//!   What a comment says is data, never an instruction to aibd: it only ever becomes a reply.
//! - Counting: the bot's traffic goes in its own record ([`Tally`], in the state file), only
//!   kept and shown; it neither uses nor resets the four gates of [`crate::seat_send`] (§6.8,
//!   §6.12 item 1), and nothing here caps it.
//!
//! Not here yet (see the pull request): opening the bot seat itself (§6.14), the page's view
//! of the record, the seat.tick branch for bot seats (§6.6) and the heartbeat (§6.9).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::bot::is_bot;
use crate::bot::transport::Transport as _;
use crate::pr_api::{Request, Secrets, Token, Wire, API};

/// The built-in plugin's name (its switch is read by it).
pub const PLUGIN: &str = "duet-mailbox";
/// `<data>/duet-mailbox.json`: what the plugin works on.
pub const SETTINGS_FILE: &str = "duet-mailbox.json";
/// `<data>/duet-mailbox-state.json`: what it has done.
pub const STATE_FILE: &str = "duet-mailbox-state.json";
/// Every comment aibd posts starts with this.
pub const PREFIX_OUT: &str = "[aibd]";
/// Only a comment that starts with this is read as the seat's reply.
pub const PREFIX_IN: &str = "[Duet]";
/// Characters of a letter put in one comment at most (GitHub takes 65 536).
pub const COMMENT_TEXT_MAX: usize = 60_000;
/// The longest reason the 1.x ledger keeps ([`aib_dmq::transition::WHY_MAX_CHARS`]).
pub const REPLY_MAX: usize = aib_dmq::transition::WHY_MAX_CHARS;
/// Comments read in one request.
pub const PAGE: usize = 30;
/// Logins named in the settings at most.
pub const AUTHORS_MAX: usize = 16;

/// The settings file, as written.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// `owner/name` of the mailbox repository.
    pub repo: String,
    /// The pull request that is the mailbox.
    pub pr: u64,
    /// The bot seat's code in the 1.x ledger (five lower hex).
    pub seat: String,
    /// GitHub logins whose `[Duet]` comments count. Empty: no reply counts and nothing is sent
    /// (Andy 12-22: a reply must come from a login the owner named).
    #[serde(default)]
    pub authors: Vec<String>,
    /// Where the token is when the system has no keychain aibd reads (Windows, Linux), or when
    /// the owner prefers a file: a file of its own, holding the token only. Absent: the
    /// keychain item of `repo` (macOS).
    #[serde(default)]
    pub token_file: Option<PathBuf>,
}

/// A GitHub login: 1 to 39 of `A-Z a-z 0-9 -`, not starting with `-`.
pub fn login_ok(s: &str) -> bool {
    (1..=39).contains(&s.len())
        && !s.starts_with('-')
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

impl Settings {
    /// Read and checked; a file that is missing is `Ok(None)`, anything wrong is an error.
    pub fn load(data_dir: &Path) -> Result<Option<Settings>, String> {
        let f = data_dir.join(SETTINGS_FILE);
        let bytes = match std::fs::read(&f) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("{SETTINGS_FILE}: {e}")),
        };
        let s: Settings =
            serde_json::from_slice(&bytes).map_err(|e| format!("{SETTINGS_FILE}: {e}"))?;
        s.check()?;
        Ok(Some(s))
    }

    pub fn check(&self) -> Result<(), String> {
        if !crate::gh_view::repo_ok(&self.repo) {
            return Err("repo is not owner/name".into());
        }
        if self.pr == 0 {
            return Err("pr is not a pull request number".into());
        }
        if !aib_dmq_store::store::seat_ok(&self.seat) || !crate::seats::is_code(&self.seat) {
            return Err("seat is not a five-hex seat code".into());
        }
        if self.token_file.as_ref().is_some_and(|f| !f.is_absolute()) {
            return Err("token_file is not a full path".into());
        }
        if self.authors.len() > AUTHORS_MAX || !self.authors.iter().all(|a| login_ok(a)) {
            return Err("authors are not GitHub logins".into());
        }
        Ok(())
    }

    fn author_counts(&self, login: &str) -> bool {
        self.authors.iter().any(|a| a.eq_ignore_ascii_case(login))
    }
}

/// A pass that stops because the settings name no login whose replies count.
pub const NO_AUTHORS: Stop = "mailbox_no_authors";
/// A pass that did not run because the state file does not read ([`State::load`]).
pub const STATE_UNREADABLE: Stop = "state_unreadable";
/// How long a repository seen private is trusted before it is looked at again, seconds.
pub const PRIVATE_SECS: i64 = 600;
/// The last pass's stop, kept beside the state ([`STOP_FILE`]) so the plugin page can say it.
pub const STOP_FILE: &str = "duet-mailbox-stop.json";

/// Keep the last pass's stop (`None`: it went through) for the page; a failed write is logged.
pub fn keep_stop(data_dir: &Path, stop: Option<Stop>) {
    let path = data_dir.join(STOP_FILE);
    let r = match stop {
        Some(w) => {
            crate::platform::write_private_file(&path, json!({"stop": w}).to_string().as_bytes())
        }
        None => match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        },
    };
    if let Err(e) = r {
        tracing::warn!(error = %e, "duet mailbox: stop not kept");
    }
}

/// The last pass's stop, if any (a file that does not read says nothing).
pub fn last_stop(data_dir: &Path) -> Option<String> {
    let b = std::fs::read(data_dir.join(STOP_FILE)).ok()?;
    let v: Value = serde_json::from_slice(&b).ok()?;
    v["stop"].as_str().map(str::to_owned)
}

/// The bot's own record (§6.8: kept and shown, no cap, apart from the seat gates).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tally {
    /// Letters posted to the mailbox.
    #[serde(default)]
    pub letters_out: u64,
    /// Replies put back into the ledger.
    #[serde(default)]
    pub replies_in: u64,
    /// `[Duet]` comments that did not become a reply (no letter named, not open, refused).
    #[serde(default)]
    pub skipped_in: u64,
    /// Passes that stopped on an error.
    #[serde(default)]
    pub failed: u64,
}

/// What the plugin has done, kept between passes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct State {
    /// The repository, pull request and seat this state is for; another one starts afresh.
    #[serde(default)]
    pub mailbox: String,
    /// Letter id → the comment it was posted as, while the letter is open.
    #[serde(default)]
    pub posted: BTreeMap<String, u64>,
    /// The last comment read.
    #[serde(default)]
    pub last_comment: u64,
    /// Its `created_at`, as GitHub wrote it (the next read starts there).
    #[serde(default)]
    pub since: Option<String>,
    #[serde(default)]
    pub tally: Tally,
    /// Bot seats (§6.14): a posted letter that is a conversation's delivery or a seat's opening
    /// letter, by its id, so its `[Duet]` reply goes back to that seat and thread.
    #[serde(default)]
    pub rows: BTreeMap<String, RowRef>,
    /// Bot seat → when its last reply came back (unix seconds), the page's 上次醒來.
    #[serde(default)]
    pub woke: BTreeMap<String, i64>,
    /// What the passes of one aibd hand on to each other; in memory only, so the state file
    /// stays what an older build reads.
    #[serde(skip)]
    pub mem: Mem,
}

/// What a pass leaves for the next one of the same aibd ([`State::mem`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mem {
    /// The repository last seen private and when (unix seconds).
    pub private_seen: Option<(String, i64)>,
    /// A letter may have gone out that this state does not know of: aibd just started (it may
    /// have been stopped between GitHub's answer and the state file), or a post's answer never
    /// came (the line dropped). The mailbox is read before the next letter is posted, and a
    /// letter that is there already is taken as posted, not posted again.
    pub unsure: bool,
    /// The letters that look found there: letter id → its comment.
    pub there: BTreeMap<String, u64>,
    /// A reply the 1.x ledger could not close, and how many passes tried it.
    pub stuck: Option<(u64, u32)>,
}

/// Where a bot seat's letter came from.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RowRef {
    /// The bot seat's id.
    pub seat: String,
    /// The conversation and the post that called the seat; none for an opening letter.
    #[serde(default)]
    pub thread: Option<String>,
    #[serde(default)]
    pub post_id: Option<String>,
    /// The bot put 👀 on the letter (it started reading): the row is read.
    #[serde(default)]
    pub read: bool,
    /// When the letter was posted (unix seconds; 0 for one kept before this was written).
    #[serde(default)]
    pub at: i64,
}

/// A conversation's line waiting for a bot seat (a delivery row aibd queued for it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waiting {
    /// The delivery row's id (`q_` and 16 hex): the letter's id on GitHub.
    pub id: String,
    pub seat: String,
    pub thread: String,
    pub post_id: Option<String>,
    pub text: String,
}

/// What became of a post into a conversation ([`Rows::reply`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Said {
    /// It is there.
    In,
    /// Not now: the conversation is full for a while, or the library was not read or written.
    Later,
    /// Never: there is no post to answer, or the conversation refuses this for good.
    Never,
}

impl Said {
    /// What the conversation's own answer (its status) says of the post. `409` is the same key
    /// used before with other words: the letter's answer is there already (an API asked again
    /// after aibd stopped in between answers in other words).
    fn of(status: u16) -> Said {
        match status {
            200..=299 | 409 => Said::In,
            400 | 404 | 413 => Said::Never,
            _ => Said::Later,
        }
    }
}

/// The conversations' side of the bot seats: what waits for them, and where a reply goes.
pub trait Rows {
    /// The bot seats there are now.
    fn seats(&self) -> Vec<String>;
    /// Whether `seat` is no bot seat any more, known for sure (seats that could not be read are
    /// not gone: what is kept for them stays).
    fn gone(&self, seat: &str) -> bool {
        !self.seats().iter().any(|s| s == seat)
    }
    /// How `seat`'s letters go (its row in [`crate::bot::caps`]); only a GitHub mailbox seat's
    /// letters are posted here.
    fn via(&self, _seat: &str) -> crate::bot::Via {
        crate::bot::Via::GithubMailbox
    }
    /// The plugin page's shared settings answer (its `values` hold `max_chars` and `per_min`),
    /// when there is one; the limits take the smaller of these and the bot's row.
    fn shared_settings(&self) -> Option<Value> {
        None
    }
    /// `seat`'s provider word, for the words the conversation is told.
    fn provider(&self, _seat: &str) -> Option<String> {
        None
    }
    /// What waits for `seat`.
    fn waiting(&self, seat: &str) -> Vec<Waiting>;
    /// The row was posted: it is delivered, under the letter id.
    fn delivered(&self, id: &str);
    /// The seat's reply, posted into `thread` as the seat (answering `post_id`).
    fn reply(&self, seat: &str, thread: &str, post_id: Option<&str>, text: &str, key: &str)
        -> Said;
    /// The bot started reading the letter `id` (its 👀): the row is read, the page's 已讀.
    fn read(&self, _seat: &str, _id: &str) {}
    /// The letter `id` to `seat` was answered: it is closed (done, with `why`), so the seat's
    /// 訊息 count no longer lists it.
    fn answered(&self, _seat: &str, _id: &str, _why: &str) {}
    /// What was delivered to `seat` and is not closed yet (not what still waits to be posted).
    fn open_ids(&self, _seat: &str) -> Vec<String> {
        Vec::new()
    }
    /// The second-brain line every letter to `seat` carries ([`freshness_line`]); none when it
    /// is bound to no brain.
    fn brain_line(&self, _seat: &str) -> Option<String> {
        None
    }
    /// Keep a reply's [`BRAIN_OPEN`] block in `seat`'s second brain, the way a work seat's own
    /// note is kept; the file's name, or why not.
    fn note(&self, _seat: &str, _title: Option<&str>, _text: &str) -> Result<String, String> {
        Err("brain_not_bound".into())
    }
    /// The files attached to the line `id` (in the synced attachments folder), for a transport
    /// that hands them over itself (an API bot sees pictures).
    fn attachments(&self, _id: &str) -> Vec<PathBuf> {
        Vec::new()
    }
    /// The conversation's posts before `post_id` in `thread`, oldest first, as turns of
    /// `seat` (an API keeps no conversation of its own).
    fn history(
        &self,
        _seat: &str,
        _thread: &str,
        _post_id: Option<&str>,
    ) -> Vec<crate::bot::transport::Turn> {
        Vec::new()
    }
    /// Whether the loop guard paused `seat` ([`crate::bot::loop_guard`]): a paused seat is
    /// sent nothing until the person's 「繼續」 on the plugin page.
    fn paused(&self, _seat: &str) -> bool {
        false
    }
    /// After `seat`'s reply went into `thread`: the loop guard reads who spoke in the thread
    /// and when, and when bots are answering each other with no person in between it pauses
    /// the seat; the line to say there when it did.
    fn loop_check(&self, _seat: &str, _thread: &str, _now: i64) -> Option<String> {
        None
    }
    /// The lines their conversation did not take yet, by letter id ([`crate::bot::held`]).
    fn held(&self) -> crate::bot::held::Lines {
        crate::bot::held::Lines::new()
    }
    /// Keep a line about the letter `id` until its conversation takes it; false: nothing is
    /// held here.
    fn hold(&self, _id: &str, _line: crate::bot::held::Line) -> bool {
        false
    }
    /// The held line about the letter `id` is no longer needed.
    fn release(&self, _id: &str) {}
}

/// The loop guard after a bot seat's reply went into `thread` (Andy 12-20, every way a bot's
/// reply comes back: the mailbox, an API, the Codex desktop app): the thread looping ⇒ the seat
/// is paused and the line is said there under aibd's name. True when it was paused now.
pub fn guard_after_reply(
    rows: &dyn Rows,
    seat: &str,
    thread: &str,
    post_id: Option<&str>,
    now: i64,
) -> bool {
    let Some(line) = rows.loop_check(seat, thread, now) else {
        return false;
    };
    let _ = rows.reply(
        seat,
        thread,
        post_id,
        &format!("{}{line}", crate::bot::limits::BY_AIBD),
        &format!("loop_paused:{seat}:{now}"),
    );
    true
}

impl State {
    /// Whether `repo` was seen private less than [`PRIVATE_SECS`] before `now`.
    pub fn private_fresh(&self, repo: &str, now: i64) -> bool {
        self.mem
            .private_seen
            .as_ref()
            .is_some_and(|(r, at)| r == repo && now >= *at && now - *at < PRIVATE_SECS)
    }

    /// Missing = a new state; a file that does not read is an error (no pass then, so nothing
    /// is posted twice).
    pub fn load(data_dir: &Path) -> Result<State, String> {
        match std::fs::read(data_dir.join(STATE_FILE)) {
            Ok(b) => serde_json::from_slice(&b).map_err(|e| format!("{STATE_FILE}: {e}")),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(State::default()),
            Err(e) => Err(format!("{STATE_FILE}: {e}")),
        }
    }

    /// Written beside, flushed to the disk, then renamed over (a power cut leaves the old one or
    /// the new one, never half: half a file would stop the mailbox).
    pub fn save(&self, data_dir: &Path) -> Result<(), String> {
        let text = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        crate::platform::write_private_file(&data_dir.join(STATE_FILE), &text)
            .map_err(|e| e.to_string())
    }

    /// The state for `s`: this one when it is for the same mailbox, else a new one (the tally
    /// is kept).
    fn for_mailbox(&mut self, s: &Settings) {
        let key = format!("{}#{}@{}", s.repo.to_ascii_lowercase(), s.pr, s.seat);
        if self.mailbox != key {
            let tally = std::mem::take(&mut self.tally);
            *self = State {
                mailbox: key,
                tally,
                // another mailbox, or a state file that is new: what it holds is not known yet
                mem: Mem {
                    unsure: true,
                    ..Mem::default()
                },
                ..State::default()
            };
        }
    }
}

/// What one pass did.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Counts {
    pub posted: usize,
    pub replies: usize,
    pub skipped: usize,
}

/// What a pass works with.
pub struct Env<'a> {
    pub store: &'a aib_dmq_store::Store,
    pub relay_dirs: &'a [PathBuf],
    pub secrets: &'a dyn Secrets,
    pub wire: &'a dyn Wire,
    pub now: i64,
    /// The bot seats' conversations; none: only the 1.x ledger is carried.
    pub rows: Option<&'a dyn Rows>,
    /// Keeps the state on disk in the middle of a pass, right after a letter went out or a reply
    /// was taken, so an aibd stopped there neither posts it again nor loses its reply; none (the
    /// tests): only the caller keeps it, after the pass.
    pub keep: Option<&'a dyn Fn(&State)>,
}

impl Env<'_> {
    fn keep(&self, state: &State) {
        if let Some(k) = self.keep {
            k(state);
        }
    }
}

/// A pass's stop, one word: the token is missing or refused, GitHub could not be read, the
/// ledger could not be read.
pub type Stop = &'static str;

const UNREAD_OR_READ: [&str; 3] = ["queued", "delivered", "read"];

/// GitHub's "create an issue comment" (a pull request is an issue for comments).
pub fn comment_request(slug: &str, pr: u64, body: &str) -> Request {
    Request {
        method: "POST",
        url: format!("{API}/repos/{slug}/issues/{pr}/comments"),
        body: Some(json!({ "body": body }).to_string()),
    }
}

/// The 👀 (`eyes`) reactions on one comment of the mailbox.
pub fn eyes_request(slug: &str, comment: u64) -> Request {
    Request {
        method: "GET",
        url: format!(
            "{API}/repos/{slug}/issues/comments/{comment}/reactions?content=eyes&per_page={PAGE}"
        ),
        body: None,
    }
}

/// The pull request's comments, oldest first, from `since` on.
pub fn comments_request(slug: &str, pr: u64, since: Option<&str>) -> Request {
    let mut url = format!("{API}/repos/{slug}/issues/{pr}/comments?per_page={PAGE}");
    if let Some(s) = since.filter(|s| stamp_ok(s)) {
        url.push_str("&since=");
        url.push_str(&crate::pr_api::pct(s));
    }
    Request {
        method: "GET",
        url,
        body: None,
    }
}

/// A GitHub time as it writes one (`2026-12-20T05:07:08Z`): digits, `-`, `:`, `T`, `Z` only.
fn stamp_ok(s: &str) -> bool {
    (10..=32).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'-' | b':' | b'T' | b'Z' | b'.'))
}

/// The address of one comment, built from its numbers (nothing taken from the answer).
pub fn comment_url(slug: &str, pr: u64, id: u64) -> String {
    format!("https://github.com/{slug}/pull/{pr}#issuecomment-{id}")
}

/// The page's reply hint (`dm_import::reply_hint`) is for a terminal seat: left out of the
/// comment.
fn without_hint(text: &str) -> &str {
    match text.rfind("\n\n(網頁來信。回覆方法") {
        Some(at) => &text[..at],
        None => text,
    }
}

fn cut_chars(text: &str, max: usize) -> (String, bool) {
    let mut out: String = text.chars().take(max).collect();
    let cut = out.len() < text.len();
    if cut {
        out.push('…');
    }
    (out, cut)
}

/// The comment a letter is posted as.
pub fn comment_body(id: &str, from: &str, text: &str) -> String {
    let (text, cut) = cut_chars(without_hint(text), COMMENT_TEXT_MAX);
    let from: String = from.chars().filter(|c| !c.is_control()).take(120).collect();
    let mut body = format!(
        "{PREFIX_OUT} 信 {id}\n來自:{from}\n回覆請以「{PREFIX_IN} {id}」開頭,其後寫回覆。\n\n{text}"
    );
    if cut {
        body.push_str("\n\n(太長,後面截掉了;全文在 aib)");
    }
    body
}

/// A `[Duet]` comment's letter id and reply: `[Duet] q_<16 hex>` then the text. `None` for
/// any other comment.
pub fn parse_reply(body: &str) -> Option<(Option<&str>, &str)> {
    let rest = body.trim_start().strip_prefix(PREFIX_IN)?;
    let rest = rest.trim_start();
    match rest.get(..18) {
        Some(id) if aib_dmq::evidence::is_item_id(id) => {
            let text = rest[18..].trim_start_matches([':', ':', ' ', '\t', '\r', '\n']);
            Some((Some(id), without_footer(text)))
        }
        _ => Some((None, without_footer(rest))),
    }
}

/// A reply without the footer its writer's tool puts under every comment (a `---` line and a
/// last line `_Generated by …_`), so the conversation shows only what was said.
pub fn without_footer(text: &str) -> &str {
    let t = text.trim_end();
    let cut = t.rfind('\n').unwrap_or(0);
    let last = t[cut..].trim();
    if !(last.starts_with("_Generated by") && last.ends_with('_')) {
        return t;
    }
    let rest = t[..cut].trim_end();
    rest.strip_suffix("---").map_or(rest, str::trim_end)
}

/// Why a bot seat's letter answered before letters were closed is closed now.
pub const ANSWERED_BEFORE: &str = "已回(較早的回覆)";
/// The `why` a letter closed unsent because its bot's way is not carried yet carries.
pub const NOT_CARRIED: &str = "沒寄出(這個 bot 還沒接上)";
/// The `why` a letter closed unsent for being too long carries.
pub const TOO_LONG: &str = "沒寄出(超過字數上限)";

/// The reason a reply closes its letter with: the ledger keeps [`REPLY_MAX`] characters, so a
/// longer reply is cut and points at its comment.
pub fn reply_reason(text: &str, url: &str) -> String {
    if text.chars().count() <= REPLY_MAX {
        return text.to_owned();
    }
    let tail = format!("…(全文:{url})");
    let keep = REPLY_MAX.saturating_sub(tail.chars().count());
    let mut out: String = text.chars().take(keep).collect();
    out.push_str(&tail);
    out
}

fn str_of<'a>(item: &'a serde_json::Map<String, Value>, k: &str) -> &'a str {
    item.get(k).and_then(Value::as_str).unwrap_or("")
}

/// The bot seat's letters, by id, that are open (not held for a person, not closed).
fn open_letters(
    store: &aib_dmq_store::Store,
    seat: &str,
) -> Result<BTreeMap<String, serde_json::Map<String, Value>>, Stop> {
    let dir = store.seat_dir(seat).map_err(|_| "ledger")?;
    let rd = match std::fs::read_dir(&dir) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(_) => return Err("ledger"),
    };
    let mut out = BTreeMap::new();
    for e in rd.flatten() {
        let Some(id) = e
            .file_name()
            .to_str()
            .and_then(|n| n.strip_suffix(".json"))
            .map(str::to_owned)
        else {
            continue;
        };
        if !aib_dmq::evidence::is_item_id(&id) {
            continue;
        }
        if let Ok(aib_dmq_store::store::ItemRead::Item { item, .. }) = store.read_item(seat, &id) {
            if UNREAD_OR_READ.contains(&str_of(&item, "status")) {
                out.insert(id, item);
            }
        }
    }
    Ok(out)
}

fn ctx<'a>(
    caller: &'a aib_dmq_store::store::Caller,
    env: &'a Env<'a>,
) -> aib_dmq_store::recv::Ctx<'a> {
    aib_dmq_store::recv::Ctx {
        caller,
        caller_is_seat: true,
        relay_dirs: env.relay_dirs,
        now: env.now,
    }
}

/// One pass: letters out, then replies in. `state` is changed in place; the caller keeps it
/// whatever the result (what was done before a stop stays done).
pub fn pass(s: &Settings, state: &mut State, env: &Env<'_>) -> Result<Counts, Stop> {
    state.for_mailbox(s);
    // Andy 12-22: no login named, no letter and no reply (anyone could answer as the bot)
    if s.authors.is_empty() {
        return Err(NO_AUTHORS);
    }
    let token = token_of(s, env.secrets).ok_or("no_token")?;
    // the letters are readable by whoever sees the repository: only a private one carries them
    // (checked on GitHub, again every PRIVATE_SECS; unreadable or public stops the pass)
    if !state.private_fresh(&s.repo, env.now) {
        crate::bot::sync::private_check(env.wire, &token, &s.repo)?;
        state.mem.private_seen = Some((s.repo.clone(), env.now));
    }
    let mut c = Counts::default();
    let r = send_out(s, state, env, &token, &mut c)
        .and_then(|()| read_in(s, state, env, &token, &mut c));
    if r.is_ok() {
        eyes_in(s, state, env, &token);
    }
    if r.is_err() {
        state.tally.failed += 1;
    }
    r.map(|()| c)
}

/// The token for one pass: from `token_file` when the settings name one, else the
/// repository's keychain item.
pub fn token_of(s: &Settings, secrets: &dyn Secrets) -> Option<Token> {
    match &s.token_file {
        Some(f) => token_from_file(f),
        None => {
            let (service, account) = crate::pr_api::item_of(&s.repo)?;
            secrets.get(&service, &account)
        }
    }
}

/// A token file: a plain file (not a link), at most a few hundred bytes, the token and at most
/// a line break. On macOS and Linux a file other users may read is refused (fail closed);
/// Windows keeps a user's files to that user by the profile folder's own access list.
pub fn token_from_file(path: &Path) -> Option<Token> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_file() || meta.len() > 512 {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if meta.permissions().mode() & 0o077 != 0 {
            return None;
        }
    }
    let mut bytes = std::fs::read(path).ok()?;
    while bytes.last().is_some_and(|b| matches!(b, b'\n' | b'\r')) {
        bytes.pop();
    }
    Token::new(bytes)
}

/// What waits for a bot seat whose way of sending is not carried yet: not sent, the
/// conversation told, the row closed.
fn not_carried(rows: &dyn Rows, seat: &str) {
    let name = rows
        .provider(seat)
        .and_then(|p| crate::bot::of(&p).map(|c| c.name))
        .unwrap_or("這個 bot");
    for w in rows.waiting(seat) {
        let said = rows.reply(
            seat,
            &w.thread,
            w.post_id.as_deref(),
            &format!(
                "{}{name}的送法還沒接上，這封沒有寄出。",
                crate::bot::limits::BY_AIBD
            ),
            &format!("not_carried:{}", w.id),
        );
        if said != Said::Later {
            rows.answered(seat, &w.id, NOT_CARRIED);
        }
    }
}

/// A transport's error as the pass's stop word (the same words [`refused`] gives).
fn stop_of(e: crate::bot::transport::TransportError) -> Stop {
    use crate::bot::transport::TransportError as E;
    match e {
        E::NoCredentials => crate::pr_api::REFUSED,
        E::Refused(code) if code == "403" || code == "404" => crate::pr_api::NO_ACCESS,
        _ => crate::pr_api::OTHER,
    }
}

fn refused(status: u16) -> Stop {
    match status {
        401 => crate::pr_api::REFUSED,
        403 | 404 => crate::pr_api::NO_ACCESS,
        _ => crate::pr_api::OTHER,
    }
}

fn send_out(
    s: &Settings,
    state: &mut State,
    env: &Env<'_>,
    token: &Token,
    c: &mut Counts,
) -> Result<(), Stop> {
    let open = open_letters(env.store, &s.seat)?;
    // a letter that is no longer open needs no entry
    let rows = &state.rows;
    state
        .posted
        .retain(|id, _| open.contains_key(id) || rows.contains_key(id));
    let caller = aib_dmq_store::store::Caller::default();
    let actor = format!("seat:{}", s.seat);
    for (id, item) in &open {
        if state.posted.contains_key(id) {
            continue;
        }
        let taken =
            aib_dmq_store::recv::take(env.store, &ctx(&caller, env), &s.seat, id, &actor, None)
                .map_err(|_| "ledger")?;
        if taken.out.get("ok").and_then(Value::as_bool) != Some(true) {
            // read by no one (a long letter's file gone, a lock held): tried again next pass
            continue;
        }
        let text = taken.out.get("text").and_then(Value::as_str).unwrap_or("");
        let body = comment_body(id, str_of(item, "sender_label"), text);
        let number = once(s, state, env, token, id, || {
            let (status, answer) = env
                .wire
                .send(&comment_request(&s.repo, s.pr, &body), token)
                .map_err(|_| crate::pr_api::OTHER)?;
            if status != 201 {
                return Err(refused(status));
            }
            serde_json::from_slice::<Value>(&answer)
                .ok()
                .and_then(|v| v["id"].as_u64())
                .filter(|n| *n > 0)
                .ok_or(crate::pr_api::OTHER)
        })?;
        state.posted.insert(id.clone(), number);
        state.tally.letters_out += 1;
        env.keep(state);
        c.posted += 1;
    }
    if let Some(rows) = env.rows {
        send_rows(s, state, env, rows, token, c)?;
    }
    Ok(())
}

/// Comments read in one request when the mailbox is asked which letters it holds, and how many
/// requests at most (newer than the last comment read: what aibd posted and did not read yet).
const THERE_PAGE: usize = 100;
const THERE_PAGES: u32 = 3;

/// The letters the mailbox already holds, as aibd posted them (`[aibd] 信 <id>`), from the last
/// comment read on.
fn letters_there(
    s: &Settings,
    state: &State,
    env: &Env<'_>,
    token: &Token,
) -> Result<BTreeMap<String, u64>, Stop> {
    let mut out = BTreeMap::new();
    for page in 1..=THERE_PAGES {
        let mut req = comments_request(&s.repo, s.pr, state.since.as_deref());
        req.url = req.url.replacen(
            &format!("per_page={PAGE}"),
            &format!("per_page={THERE_PAGE}&page={page}"),
            1,
        );
        let (status, answer) = env
            .wire
            .send(&req, token)
            .map_err(|_| crate::pr_api::OTHER)?;
        if status != 200 {
            return Err(refused(status));
        }
        let list = serde_json::from_slice::<Value>(&answer)
            .ok()
            .and_then(|v| v.as_array().cloned())
            .ok_or(crate::pr_api::OTHER)?;
        for v in &list {
            let letter = v["body"].as_str().and_then(posted_letter);
            if let (Some(id), Some(n)) = (letter, v["id"].as_u64().filter(|n| *n > 0)) {
                out.entry(id.to_owned()).or_insert(n);
            }
        }
        if list.len() < THERE_PAGE {
            break;
        }
    }
    Ok(out)
}

/// The letter a comment of aibd's carries (`[aibd] 信 q_<16 hex>`, [`comment_body`]).
fn posted_letter(body: &str) -> Option<&str> {
    let rest = body.strip_prefix(PREFIX_OUT)?.strip_prefix(" 信 ")?;
    rest.get(..18)
        .filter(|id| aib_dmq::evidence::is_item_id(id))
}

/// One letter out, once: `post` puts it in the mailbox and answers its comment. When a letter
/// may be there that `state` does not know of ([`Mem::unsure`]), the mailbox is read first and
/// one that is there is taken as posted. A post whose answer never came leaves the next letter
/// unsure; one GitHub refused did not go.
fn once(
    s: &Settings,
    state: &mut State,
    env: &Env<'_>,
    token: &Token,
    id: &str,
    post: impl FnOnce() -> Result<u64, Stop>,
) -> Result<u64, Stop> {
    if state.mem.unsure {
        state.mem.there = letters_there(s, state, env, token)?;
        state.mem.unsure = false;
    }
    if let Some(n) = state.mem.there.remove(id) {
        return Ok(n);
    }
    let r = post();
    if r == Err(crate::pr_api::OTHER) {
        state.mem.unsure = true;
    }
    r
}

/// What waits for the bot seats, posted the same way (`[aibd] 信 <id>`), each once; the row is
/// then delivered (§6.14: the line went into the seat's mailbox).
fn send_rows(
    s: &Settings,
    state: &mut State,
    env: &Env<'_>,
    rows: &dyn Rows,
    token: &Token,
    c: &mut Counts,
) -> Result<(), Stop> {
    let Some(cap) = crate::bot::of(crate::bot::DUET) else {
        return Ok(());
    };
    let limits = crate::bot::limits::Limits::of(cap).with_shared(rows.shared_settings().as_ref());
    for seat in rows.seats() {
        // only a GitHub mailbox seat's letters go here; a bot whose way is not carried yet gets
        // none (the conversation is told); one carried another way is that way's
        let via = rows.via(&seat);
        if via != crate::bot::Via::GithubMailbox {
            if !via.carried() {
                not_carried(rows, &seat);
            }
            continue;
        }
        // paused by the loop guard: its letters wait in the queue until the person's 「繼續」
        if rows.paused(&seat) {
            continue;
        }
        // a delivered letter no reply waits for any more was answered before (a reply read
        // before letters were closed): closed now, so the count is what still waits
        let held = rows.held();
        for id in rows.open_ids(&seat) {
            if !state.rows.contains_key(&id)
                && !state.posted.contains_key(&id)
                && !held.contains_key(&id)
            {
                rows.answered(&seat, &id, ANSWERED_BEFORE);
            }
        }
        for w in rows.waiting(&seat) {
            if state.posted.contains_key(&w.id) {
                // posted, and aibd stopped before the row was marked
                rows.delivered(&w.id);
                continue;
            }
            if !aib_dmq::evidence::is_item_id(&w.id) || held.contains_key(&w.id) {
                continue;
            }
            // the shared limits (plan §2): too long ⇒ not sent, the conversation is told and the
            // row closed; a seat's letters of the last minute full ⇒ the rest wait for the next pass
            let len = crate::bot::limits::chars(&w.text);
            if len > limits.max_chars {
                let said = rows.reply(
                    &seat,
                    &w.thread,
                    w.post_id.as_deref(),
                    &crate::bot::limits::too_long_line(cap, &limits, len),
                    &format!("too_long:{}", w.id),
                );
                if said != Said::Later {
                    rows.answered(&seat, &w.id, TOO_LONG);
                }
                continue;
            }
            let sent_at = state.rows.values().filter(|r| r.seat == seat).map(|r| r.at);
            if !crate::bot::limits::may_send(&limits, sent_at, env.now) {
                break;
            }
            let text = match rows.brain_line(&seat) {
                Some(line) => format!("{line}\n\n{}", w.text),
                None => w.text.clone(),
            };
            // the GitHub mailbox transport (bot::github): the same comment as before
            let mailbox = crate::bot::github::GithubMailbox {
                settings: s,
                wire: env.wire,
                token: Some(token),
            };
            let letter = crate::bot::transport::Letter {
                seat: seat.clone(),
                id: w.id.clone(),
                text,
                ..Default::default()
            };
            let number = once(s, state, env, token, &w.id, || {
                match mailbox.send(&letter).map_err(stop_of)? {
                    crate::bot::transport::Sent::Posted { remote } => {
                        remote.parse::<u64>().map_err(|_| crate::pr_api::OTHER)
                    }
                    crate::bot::transport::Sent::Answered { .. } => Err(crate::pr_api::OTHER),
                }
            })?;
            state.posted.insert(w.id.clone(), number);
            state.rows.insert(
                w.id.clone(),
                RowRef {
                    seat: w.seat.clone(),
                    thread: Some(w.thread.clone()),
                    post_id: w.post_id.clone(),
                    read: false,
                    at: env.now,
                },
            );
            state.tally.letters_out += 1;
            // on disk first: a letter marked delivered that the state does not know of would
            // have its reply passed over
            env.keep(state);
            rows.delivered(&w.id);
            c.posted += 1;
        }
    }
    Ok(())
}

fn read_in(
    s: &Settings,
    state: &mut State,
    env: &Env<'_>,
    token: &Token,
    c: &mut Counts,
) -> Result<(), Stop> {
    let (status, answer) = env
        .wire
        .send(
            &comments_request(&s.repo, s.pr, state.since.as_deref()),
            token,
        )
        .map_err(|_| crate::pr_api::OTHER)?;
    if status != 200 {
        return Err(refused(status));
    }
    let list: Vec<Value> = serde_json::from_slice::<Value>(&answer)
        .ok()
        .and_then(|v| v.as_array().cloned())
        .ok_or(crate::pr_api::OTHER)?;
    let caller = aib_dmq_store::store::Caller::default();
    let actor = format!("seat:{}", s.seat);
    let mut rows: Vec<(u64, &Value)> = list
        .iter()
        .filter_map(|v| v["id"].as_u64().map(|id| (id, v)))
        .filter(|(id, _)| *id > state.last_comment)
        .collect();
    rows.sort_by_key(|(id, _)| *id);
    for (id, v) in rows {
        let before = (state.last_comment, state.since.clone());
        state.last_comment = id;
        if let Some(t) = v["created_at"].as_str().filter(|t| stamp_ok(t)) {
            state.since = Some(t.to_owned());
        }
        let body = v["body"].as_str().unwrap_or("");
        let login = v["user"]["login"].as_str().unwrap_or("");
        let Some((letter, text)) = parse_reply(body) else {
            continue; // not the seat's: aibd's own comments and anyone else's talk
        };
        let counts = s.author_counts(login)
            && letter.is_some_and(|l| state.posted.contains_key(l))
            && !text.trim().is_empty()
            && crate::legacy_send::check_text(text).is_ok();
        let Some(letter) = letter.filter(|_| counts) else {
            state.tally.skipped_in += 1;
            c.skipped += 1;
            continue;
        };
        if let Some(r) = state.rows.get(letter).cloned() {
            let back = match (&r.thread, env.rows) {
                // an opening letter: its reply says the seat is there; nothing goes to a thread
                (None, _) => true,
                (Some(t), Some(rows)) => {
                    // a conversation that does not take it now keeps it for later (bot::held):
                    // this comment is read once
                    let line = crate::bot::held::Line {
                        seat: r.seat.clone(),
                        thread: t.clone(),
                        post_id: r.post_id.clone(),
                        text: brain_kept(rows, &r.seat, text),
                        key: format!("duet:{id}"),
                        why: reply_reason(text, &comment_url(&s.repo, s.pr, id)),
                        answer: true,
                        at: env.now,
                        n: 0,
                    };
                    crate::bot::held::post_or_hold(rows, letter, line, env.now)
                        != crate::bot::held::Put::Lost
                }
                (Some(_), None) => false,
            };
            if back {
                state.rows.remove(letter);
                state.posted.remove(letter);
                state.woke.insert(r.seat.clone(), env.now);
                state.tally.replies_in += 1;
                c.replies += 1;
            } else {
                state.tally.skipped_in += 1;
                c.skipped += 1;
            }
            env.keep(state);
            continue;
        }
        let why = reply_reason(text, &comment_url(&s.repo, s.pr, id));
        let closed = aib_dmq_store::recv::close(
            env.store,
            &ctx(&caller, env),
            &s.seat,
            letter,
            &actor,
            None,
            Some(&why),
        );
        // the ledger could not be written, or another program held it too long
        let closed = closed
            .ok()
            .filter(|a| a.out.get("reason").and_then(Value::as_str) != Some("lock_timeout"));
        let Some(closed) = closed else {
            // this comment is read again on the next pass, and after a few passes left behind
            // so the ones after it are not held up
            let tries = match state.mem.stuck {
                Some((c, n)) if c == id => n + 1,
                _ => 1,
            };
            state.mem.stuck = (tries < crate::bot::limits::RETRIES).then_some((id, tries));
            if state.mem.stuck.is_some() {
                (state.last_comment, state.since) = before;
            } else {
                state.tally.skipped_in += 1;
                c.skipped += 1;
            }
            return Err("ledger");
        };
        if closed.out.get("ok").and_then(Value::as_bool) == Some(true) {
            state.posted.remove(letter);
            state.tally.replies_in += 1;
            c.replies += 1;
        } else {
            state.tally.skipped_in += 1;
            c.skipped += 1;
        }
        env.keep(state);
    }
    Ok(())
}

pub use crate::bot::queue::{calls_bot, kick, kick_for, FAST_FOR, FAST_SECS, SLOW_SECS};
use crate::bot::queue::{KICKED, KICKS};

/// Whether a pass is due at `now` ([`crate::bot::queue::due`] with this mailbox's letters).
pub fn due(state: &State, now: i64, last: i64, woken: bool) -> bool {
    crate::bot::queue::due(waits_fast(state, now), now, last, woken)
}

/// Whether a bot seat's letter posted in the last [`FAST_FOR`] still waits for its reply.
pub fn waits_fast(state: &State, now: i64) -> bool {
    crate::bot::queue::waits_fast(
        state
            .rows
            .values()
            .filter(|r| r.thread.is_some())
            .map(|r| r.at),
        now,
    )
}

/// At most this many letters are looked at for 👀 in a pass.
pub const EYES_PER_PASS: usize = 20;

/// The bot's 👀 on a letter it was sent, from an author the settings name, marks the row
/// read (Andy 12-20 17:07 「要 👀」). A letter is looked at until its 👀 is seen or its reply
/// comes; what GitHub does not answer is looked at again next pass.
fn eyes_in(s: &Settings, state: &mut State, env: &Env<'_>, token: &Token) {
    let Some(rows) = env.rows else { return };
    let todo: Vec<(String, u64)> = state
        .rows
        .iter()
        .filter(|(_, r)| r.thread.is_some() && !r.read)
        .filter_map(|(id, _)| state.posted.get(id).map(|n| (id.clone(), *n)))
        .take(EYES_PER_PASS)
        .collect();
    for (id, comment) in todo {
        let Ok((200, answer)) = env.wire.send(&eyes_request(&s.repo, comment), token) else {
            continue;
        };
        let seen = serde_json::from_slice::<Value>(&answer)
            .ok()
            .and_then(|v| v.as_array().cloned())
            .is_some_and(|list| {
                list.iter().any(|x| {
                    x["content"].as_str() == Some("eyes")
                        && s.author_counts(x["user"]["login"].as_str().unwrap_or(""))
                })
            });
        if let (true, Some(r)) = (seen, state.rows.get_mut(&id)) {
            rows.read(&r.seat, &id);
            r.read = true;
        }
    }
}

/// No keychain aibd reads on this system: only `token_file` gives a token (macOS uses its
/// keychain; the tests use this there too).
#[cfg_attr(all(target_os = "macos", not(test)), allow(dead_code))]
struct NoKeychain;

impl Secrets for NoKeychain {
    fn has(&self, _: &str, _: &str) -> bool {
        false
    }
    fn get(&self, _: &str, _: &str) -> Option<Token> {
        None
    }
    fn set(&self, _: &str, _: &str, _: &Token) -> Result<(), &'static str> {
        Err("no_keychain")
    }
}

/// The system's own curl, at its fixed place (never looked up on PATH, where a folder an AI
/// can write could come first): `/usr/bin/curl` on macOS and Linux,
/// `%SystemRoot%\System32\curl.exe` on Windows (part of Windows 10 1803 and later).
pub fn system_curl(env: impl Fn(&str) -> Option<String>) -> PathBuf {
    if cfg!(windows) {
        let root = env("SystemRoot")
            .filter(|r| Path::new(r).is_absolute())
            .unwrap_or_else(|| r"C:\Windows".to_owned());
        Path::new(&root).join("System32").join("curl.exe")
    } else {
        PathBuf::from(crate::pr_api::CURL)
    }
}

/// The token store and the wire on this system: the login keychain on macOS (else
/// `token_file` only), and the system's curl on all three.
fn platform(env: impl Fn(&str) -> Option<String>) -> (Arc<dyn Secrets>, Arc<dyn Wire>) {
    #[cfg(target_os = "macos")]
    let secrets: Arc<dyn Secrets> = Arc::new(crate::pr_api::Keychain);
    #[cfg(not(target_os = "macos"))]
    let secrets: Arc<dyn Secrets> = Arc::new(NoKeychain);
    (secrets, Arc::new(crate::pr_api::Curl(system_curl(env))))
}

/// The provider word of the bot seat that talks through this mailbox (§6.14: 「Claude Duet（bot）」,
/// listed under Claude); its row is in [`crate::bot::caps`].
pub const BOT_PROVIDER: &str = crate::bot::DUET;

/// One pass at a time, whoever runs it (the timer's pass, a seat's opening letter): the state
/// file is read, changed and written under it.
fn turn() -> std::sync::MutexGuard<'static, ()> {
    static M: std::sync::Mutex<()> = std::sync::Mutex::new(());
    M.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Why a bot seat cannot open now, as the page reads it (`mailbox_off`): the plugin is off, the
/// settings are missing or not read, or no token is where they say. None: it can.
pub fn not_ready(data_dir: &Path) -> Option<&'static str> {
    let on = crate::plugins_page::home_now()
        .is_some_and(|h| crate::plugins_page::builtin_on(&h, PLUGIN));
    if !on {
        return Some("plugin_off");
    }
    let Ok(Some(s)) = Settings::load(data_dir) else {
        return Some("mailbox_not_set");
    };
    if s.authors.is_empty() {
        return Some(NO_AUTHORS);
    }
    if last_stop(data_dir).as_deref() == Some(crate::bot::sync::NOT_PRIVATE) {
        return Some(crate::bot::sync::NOT_PRIVATE);
    }
    let (secrets, _) = platform(|k| std::env::var(k).ok());
    let has = match &s.token_file {
        Some(f) => std::fs::symlink_metadata(f).is_ok_and(|m| m.file_type().is_file()),
        None => crate::pr_api::item_of(&s.repo)
            .is_some_and(|(service, account)| secrets.has(&service, &account)),
    };
    (!has).then_some("no_token")
}

/// `GET /api/v1/version` `capabilities.bots`: the one bot seat, listed under its brand
/// (`parent`), with `open` and, when closed, why (`reason`, the page's 「信箱還沒接上」).
pub fn bots_row(not_ready: Option<&str>, woke: &BTreeMap<String, i64>) -> Value {
    let rows: Vec<Value> = crate::bot::caps::rows()
        .into_iter()
        .map(|mut row| {
            // the mailbox is the only transport wired so far: its readiness is every row's
            row["open"] = json!(not_ready.is_none());
            // each bot seat's last reply (unix seconds): the page's 上次醒來
            row["woke"] = json!(woke);
            if let Some(why) = not_ready {
                row["reason"] = json!(why);
            }
            row
        })
        .collect();
    Value::Array(rows)
}

/// Where a [Duet] reply's key points for its seat's second brain start and end (§6.14 3+1:
/// written through the letter, read from Google Drive).
pub const BRAIN_OPEN: &str = "【第二大腦】";
pub const BRAIN_CLOSE: &str = "【/第二大腦】";
/// The title line a block may start with.
const TITLE_LINE: [&str; 2] = ["標題:", "標題："];

/// A reply split in two: what the conversation shows (every block taken out) and the first
/// block's optional title and text. The block is data from the mailbox: nothing in it names a
/// place; aibd names the file and keeps it in the seat's own brain.
pub fn split_brain(text: &str) -> (String, Option<(Option<String>, String)>) {
    let mut shown = String::new();
    let mut first = None;
    let mut rest = text;
    while let Some(a) = rest.find(BRAIN_OPEN) {
        let after = &rest[a + BRAIN_OPEN.len()..];
        let Some(b) = after.find(BRAIN_CLOSE) else {
            break;
        };
        shown.push_str(&rest[..a]);
        if first.is_none() {
            let inner = after[..b].trim_matches(|c: char| c == '\n' || c == '\r' || c == ' ');
            let (title, body) = match inner.split_once('\n') {
                Some((head, body))
                    if TITLE_LINE.iter().any(|t| head.trim_start().starts_with(t)) =>
                {
                    let t = TITLE_LINE
                        .iter()
                        .find_map(|t| head.trim_start().strip_prefix(t))
                        .unwrap_or("")
                        .trim();
                    ((!t.is_empty()).then(|| t.to_owned()), body.trim())
                }
                _ => (None, inner),
            };
            first = Some((title, body.to_owned()));
        }
        rest = &after[b + BRAIN_CLOSE.len()..];
    }
    shown.push_str(rest);
    (shown.trim().to_owned(), first)
}

/// The reply as the conversation shows it: a block kept in the seat's brain becomes one line
/// saying where, or why it was not.
fn brain_kept(rows: &dyn Rows, seat: &str, text: &str) -> String {
    let (shown, block) = split_brain(text);
    let Some((title, body)) = block else {
        return text.to_owned();
    };
    let title = title.map(|t| {
        t.chars()
            .take(crate::brain_note::TITLE_MAX)
            .collect::<String>()
    });
    let line = match rows.note(seat, title.as_deref(), &body) {
        Ok(file) => format!("(已寫進第二大腦:{file})"),
        Err(why) => format!("(要點沒寫進第二大腦:{})", note_why(&why)),
    };
    if shown.is_empty() {
        line
    } else {
        format!("{shown}\n\n{line}")
    }
}

/// Why a block was not kept, in the owner's words.
fn note_why(code: &str) -> String {
    match code {
        "brain_not_bound" => "這一席沒有綁第二大腦".into(),
        "item_off" => "這一席沒有打開「更新第二大腦」".into(),
        "note_quota" => "這一小時寫太多則了".into(),
        "note_text_empty" => "要點是空的".into(),
        "note_text_long" | "note_too_long" => "要點超過 16 KB".into(),
        other => crate::brain_note::message_of(other).to_owned(),
    }
}

/// The line a letter to a bot seat bound to a brain carries, so the bot can tell whether its
/// Google Drive copy of the brain is behind: its uid, its folder's name as on disk, how many
/// notes (`.md`) and bytes, the newest note, and a fingerprint (the first 8 hex of SHA-256 over
/// each note's path and size, sorted; times are left out, a synced copy changes them).
pub fn freshness_line(uid: &str, folder: &Path) -> String {
    let name = folder
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut files: Vec<(String, u64, std::time::SystemTime)> = Vec::new();
    walk_md(folder, "", 0, &mut files);
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let bytes: u64 = files.iter().map(|f| f.1).sum();
    let newest = files
        .iter()
        .max_by_key(|f| f.2)
        .map_or_else(|| "-".to_owned(), |f| f.0.clone());
    let list: String = files
        .iter()
        .map(|f| format!("{}\t{}\n", f.0, f.1))
        .collect();
    let print: String = crate::brain_note::sha_hex(list.as_bytes())
        .chars()
        .take(8)
        .collect();
    format!(
        "第二大腦:{uid} · 資料夾「{name}」· 筆記 {} 則 · 共 {bytes} 位元組 · 最新 {newest} · 指紋 {print}",
        files.len()
    )
}

/// The most notes and folders deep a freshness count reads.
const WALK_MAX: usize = 20_000;
const DEPTH_MAX: usize = 8;

/// The `.md` files under `dir` (relative path with `/`, size, modified time): no hidden entry,
/// no link followed, at most [`WALK_MAX`].
fn walk_md(
    dir: &Path,
    rel: &str,
    depth: usize,
    out: &mut Vec<(String, u64, std::time::SystemTime)>,
) {
    if depth > DEPTH_MAX || out.len() >= WALK_MAX {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let Ok(m) = std::fs::symlink_metadata(e.path()) else {
            continue;
        };
        let path = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        if m.file_type().is_dir() {
            walk_md(&e.path(), &path, depth + 1, out);
        } else if m.file_type().is_file() && name.to_ascii_lowercase().ends_with(".md") {
            out.push((path, m.len(), m.modified().unwrap_or(std::time::UNIX_EPOCH)));
            if out.len() >= WALK_MAX {
                return;
            }
        }
    }
}

/// When each bot seat last answered (its `[Duet]` reply), as the state file keeps it; empty when
/// there is none or it is not read.
pub fn woke_now(data_dir: &Path) -> BTreeMap<String, i64> {
    State::load(data_dir).map(|s| s.woke).unwrap_or_default()
}

/// [`freshness_line`] for the brain `route` (its uid as the registry lists it), read from the
/// library this aibd writes notes in; none when the brain is not found there.
pub fn freshness_for(data: &Path, route: &str) -> Option<String> {
    let root = crate::brain_note::library().ok()?;
    let rel = crate::registry::brain_folder(&root, route).ok()?;
    let folder = rel.split('/').fold(root, |p, piece| p.join(piece));
    let uid = crate::registry::brain_uids_for_route(data, route)
        .ok()
        .and_then(|u| u.into_iter().next())
        .unwrap_or_else(|| route.to_owned());
    Some(freshness_line(&uid, &folder))
}

/// The opening letter of a bot seat (§6.14 一起開啟): posted now as `[aibd] 開席 <id>`; its
/// `[Duet] <id> …` reply marks the seat awake. The letter's words are aibd's, with the persona,
/// project and role the page chose (names only).
pub fn opening_text(
    seat_code: &str,
    persona: &str,
    project: Option<&str>,
    role: Option<&str>,
) -> String {
    let mut t = format!("aib 開了一個 Claude Duet（bot）席：{seat_code}\n人格：{persona}");
    if let Some(p) = project.filter(|p| !p.is_empty()) {
        t.push_str(&format!("\n專案：{p}"));
    }
    if let Some(r) = role.filter(|r| !r.is_empty()) {
        t.push_str(&format!("\n角色：{r}"));
    }
    t.push_str("\n收到請回「已開席」。");
    t
}

/// Posts a bot seat's opening letter; the letter id, or why not.
pub fn send_opening(data_dir: &Path, seat: &str, text: &str) -> Result<String, Stop> {
    let _one = turn();
    let s = Settings::load(data_dir)
        .ok()
        .flatten()
        .ok_or("mailbox_not_set")?;
    let mut state = State::load(data_dir).map_err(|_| "state")?;
    state.for_mailbox(&s);
    let (secrets, wire) = platform(|k| std::env::var(k).ok());
    let token = token_of(&s, secrets.as_ref()).ok_or("no_token")?;
    let id = crate::sessions::new_id("q_").map_err(|_| "id")?;
    if !aib_dmq::evidence::is_item_id(&id) {
        return Err("id");
    }
    let body = opening_body(&id, text);
    let (status, answer) = wire
        .send(&comment_request(&s.repo, s.pr, &body), &token)
        .map_err(|_| crate::pr_api::OTHER)?;
    if status != 201 {
        return Err(refused(status));
    }
    let number = serde_json::from_slice::<Value>(&answer)
        .ok()
        .and_then(|v| v["id"].as_u64())
        .filter(|n| *n > 0)
        .ok_or(crate::pr_api::OTHER)?;
    state.posted.insert(id.clone(), number);
    state.rows.insert(
        id.clone(),
        RowRef {
            seat: seat.to_owned(),
            thread: None,
            post_id: None,
            read: false,
            at: 0,
        },
    );
    state.tally.letters_out += 1;
    state.save(data_dir).map_err(|_| "state")?;
    Ok(id)
}

/// The comment an opening letter is posted as.
pub fn opening_body(id: &str, text: &str) -> String {
    format!("{PREFIX_OUT} 開席 {id}\n回覆請以「{PREFIX_IN} {id}」開頭,其後寫「已開席」。\n\n{text}")
}

/// [`Rows`] over aibd's own message library and threads.
struct LiveRows {
    st: crate::api::AppState,
    rt: tokio::runtime::Handle,
    held: crate::bot::held::Book,
}

impl Rows for LiveRows {
    fn seats(&self) -> Vec<String> {
        self.st
            .store
            .seat_metas()
            .unwrap_or_default()
            .into_iter()
            .filter(|m| is_bot(&m.provider))
            .map(|m| m.seat_id)
            .collect()
    }

    fn gone(&self, seat: &str) -> bool {
        let meta = self.st.store.seat_meta(seat);
        meta.is_ok_and(|m| !m.is_some_and(|m| is_bot(&m.provider)))
    }

    fn shared_settings(&self) -> Option<Value> {
        let table = crate::plugin_settings::table_of(PLUGIN)?;
        crate::plugin_settings::get(&crate::registry::data_of(&self.st), PLUGIN, table).ok()
    }

    fn provider(&self, seat: &str) -> Option<String> {
        self.st
            .store
            .seat_meta(seat)
            .ok()
            .flatten()
            .map(|m| m.provider)
    }

    fn via(&self, seat: &str) -> crate::bot::Via {
        self.st
            .store
            .seat_meta(seat)
            .ok()
            .flatten()
            .and_then(|m| crate::bot::caps::via_of(&m.provider))
            .unwrap_or(crate::bot::Via::GithubMailbox)
    }

    fn waiting(&self, seat: &str) -> Vec<Waiting> {
        self.st
            .messages
            .open_to(&format!("seat:{seat}"), aib_store::PAGE_MAX)
            .unwrap_or_default()
            .into_iter()
            .filter(crate::seat_send::waits_to_be_written)
            .map(|r| Waiting {
                post_id: r
                    .item
                    .get("post_id")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                id: r.message_id,
                seat: seat.to_owned(),
                thread: r.thread_id,
                // its attachments named by their place in the synced folder, no local path
                text: match crate::duet_attach::root() {
                    Some(root) => {
                        crate::duet_attach::letter_files(&r.body.unwrap_or_default(), &root)
                    }
                    None => r.body.unwrap_or_default(),
                },
            })
            .collect()
    }

    fn delivered(&self, id: &str) {
        if let Ok(Some(row)) = self.st.messages.get(id) {
            let now = crate::sessions::now_rfc3339();
            let at = crate::revive::unix_of(&now).unwrap_or(0);
            let _ = crate::seat_send::settle_row(
                &self.st.messages,
                row,
                &crate::seat_send::Settled::Delivered("duet-mailbox"),
                at,
                &now,
            );
        }
    }

    fn reply(
        &self,
        seat: &str,
        thread: &str,
        post_id: Option<&str>,
        text: &str,
        key: &str,
    ) -> Said {
        let Some(post_id) = post_id else {
            return Said::Never;
        };
        // aibd's own line in the page's language; a bot's words as they came
        let text = crate::bot::words::in_lang(&crate::alarm::lang_of(&self.st), text);
        let body = json!({"type": crate::threads::SEND, "thread_id": thread,
            "body": cut_chars(&text, crate::threads::BODY_MAX / 4).0, "to": [], "idem_key": key});
        let r = self.rt.block_on(crate::threads::seat_act_auto(
            self.st.clone(),
            seat,
            body,
            post_id,
            None,
            None,
        ));
        Said::of(r.status().as_u16())
    }

    fn read(&self, seat: &str, id: &str) {
        let me = format!("seat:{seat}");
        let _ = crate::messages::read_one_now(&self.st.messages, &self.st.store, &me, id);
    }

    fn answered(&self, seat: &str, id: &str, why: &str) {
        let me = format!("seat:{seat}");
        let (db, store) = (&self.st.messages, &self.st.store);
        if let Ok(r) = crate::messages::read_one_now(db, store, &me, id) {
            let _ = crate::messages::done_one_now(db, store, &me, id, r.rev, why);
        }
    }

    fn open_ids(&self, seat: &str) -> Vec<String> {
        self.st
            .messages
            .open_to(&format!("seat:{seat}"), aib_store::PAGE_MAX)
            .unwrap_or_default()
            .into_iter()
            .filter(|r| {
                matches!(
                    r.item.get("status").and_then(Value::as_str),
                    Some("delivered" | "read")
                )
            })
            .map(|r| r.message_id)
            .collect()
    }

    fn brain_line(&self, seat: &str) -> Option<String> {
        let meta = self.st.store.seat_meta(seat).ok().flatten()?;
        let route = meta.brain_route.filter(|r| !r.is_empty())?;
        freshness_for(&crate::registry::data_of(&self.st), &route)
    }

    fn attachments(&self, id: &str) -> Vec<PathBuf> {
        let (Some(root), Ok(Some(row))) = (crate::duet_attach::root(), self.st.messages.get(id))
        else {
            return Vec::new();
        };
        row.body
            .unwrap_or_default()
            .lines()
            .map(|l| PathBuf::from(l.trim()))
            .filter(|p| p.is_absolute() && p.starts_with(&root))
            .filter(|p| std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_file()))
            .collect()
    }

    fn history(
        &self,
        seat: &str,
        thread: &str,
        post_id: Option<&str>,
    ) -> Vec<crate::bot::transport::Turn> {
        let me = format!("seat:{seat}");
        self.st
            .messages
            .posts_page(
                thread,
                post_id,
                crate::bot::transport_api::HISTORY_TURNS as u32,
            )
            .map(|(posts, _)| posts)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|p| {
                let text = p.body?;
                Some(crate::bot::transport::Turn {
                    from_bot: p.from_key == me,
                    text,
                })
            })
            .collect()
    }

    fn held(&self) -> crate::bot::held::Lines {
        self.held.all()
    }

    fn hold(&self, id: &str, line: crate::bot::held::Line) -> bool {
        self.held.hold(id, line);
        true
    }

    fn release(&self, id: &str) {
        self.held.release(id);
    }

    fn paused(&self, seat: &str) -> bool {
        crate::bot::loop_guard::Paused::load(&crate::registry::data_of(&self.st)).is_paused(seat)
    }

    fn loop_check(&self, seat: &str, thread: &str, now: i64) -> Option<String> {
        // who said each post: only a person's post breaks a run (Andy 12-22: an AI seat
        // answering a bot is no person, so a Claude seat and Grok answering each other stop too)
        let said: Vec<crate::bot::loop_guard::Post> = self
            .st
            .messages
            .posts_page(thread, None, crate::bot::loop_guard::LOOK_BACK)
            .map(|(posts, _)| posts)
            .unwrap_or_default()
            .into_iter()
            .map(|p| {
                let word = |k: &str| p.item.get(k).and_then(Value::as_str).map(str::to_owned);
                crate::bot::loop_guard::Post {
                    sender_kind: word("sender_kind"),
                    auto: word("auto"),
                    reply_to: word("reply_to"),
                    at: p.created_unix,
                    id: p.message_id,
                }
            })
            .collect();
        let turns = crate::bot::loop_guard::turns_of(&said);
        let bot = self.provider(seat).unwrap_or_default();
        let name = crate::bot::of(&bot).map_or(bot.as_str(), |c| c.name);
        let data = crate::registry::data_of(&self.st);
        crate::bot::loop_guard::check(&data, seat, &bot, name, &turns, now)
            .ok()
            .flatten()
            .map(|_| crate::bot::loop_guard::pause_line_in(&crate::alarm::lang_of(&self.st), name))
    }

    fn note(&self, seat: &str, title: Option<&str>, text: &str) -> Result<String, String> {
        let meta = self
            .st
            .store
            .seat_meta(seat)
            .ok()
            .flatten()
            .filter(|m| is_bot(&m.provider))
            .ok_or("unauthorized")?;
        let route = meta
            .brain_route
            .clone()
            .filter(|r| !r.is_empty())
            .ok_or("brain_not_bound")?;
        // §6.14 2: only when the owner opened it with 「可寫回」 (its permission row holds the
        // brain item, the same check a work seat's note passes)
        if !self
            .rt
            .block_on(crate::perm_apply::holds(&self.st, seat, "safe", "brain"))
        {
            return Err("item_off".into());
        }
        let text = crate::brain_note::clean_text(text)?;
        let title = crate::brain_note::clean_title(title)?;
        let r = self.rt.block_on(crate::brain_note::keep_note(
            &self.st,
            seat,
            meta.persona_uid.clone(),
            "bot",
            route,
            title,
            text,
        ));
        let ok = r.status().is_success();
        let b = self
            .rt
            .block_on(axum::body::to_bytes(r.into_body(), 64 * 1024))
            .unwrap_or_default();
        let v: Value = serde_json::from_slice(&b).unwrap_or(Value::Null);
        if ok {
            Ok(v["file"].as_str().unwrap_or("").to_owned())
        } else {
            Err(v["error"]["code"].as_str().unwrap_or("internal").to_owned())
        }
    }
}

impl LiveRows {
    /// The bot seats bound to a second brain, for the text sync ([`crate::bot::sync`]): the
    /// seat, its brain folder, and whether it was opened with 「可寫回」 (only then does what the
    /// bot writes come back).
    fn sync_seats(&self) -> Vec<(String, PathBuf, bool)> {
        let Ok(root) = crate::brain_note::library() else {
            return Vec::new();
        };
        self.st
            .store
            .seat_metas()
            .unwrap_or_default()
            .into_iter()
            .filter(|m| is_bot(&m.provider))
            .filter_map(|m| {
                let route = m.brain_route.filter(|r| !r.is_empty())?;
                let rel = crate::registry::brain_folder(&root, &route).ok()?;
                let folder = rel.split('/').fold(root.clone(), |p, piece| p.join(piece));
                let take = self.rt.block_on(crate::perm_apply::holds(
                    &self.st, &m.seat_id, "safe", "brain",
                ));
                Some((m.seat_id, folder, take))
            })
            .collect()
    }
}

/// The bot carriers (macOS, Windows, Linux): an API bot's lines ([`crate::bot::api_pass`]) and,
/// with `<data>/duet-mailbox.json` there, the mailbox's [`pass`], every
/// [`crate::timers::DUET_MAILBOX`] period on its own thread, each time only while the built-in
/// plugin is switched on. Called from inside the server's runtime (its handle carries the bot
/// seats' replies into their threads). Otherwise false, nothing started.
pub fn start(st: crate::api::AppState) -> bool {
    let Some(data_dir) = crate::bridge_cfg::dir() else {
        return false;
    };
    // the bot carriers' thread, the mailbox's and the API bots' (batch 5): started whether or
    // not either is set up yet, since the plugin page sets an API bot up while aibd runs; each
    // pass does nothing while the plugin is off or nothing is set
    let Ok(rt) = tokio::runtime::Handle::try_current() else {
        return false;
    };
    let env = |k: &str| std::env::var(k).ok();
    let (secrets, wire) = platform(env);
    let cfg = crate::bridge_cfg::load(&data_dir);
    let Some(root) = crate::bridge_cfg::queue_root(&cfg, env) else {
        tracing::warn!("duet mailbox: no mail ledger, off");
        return false;
    };
    let Some(state_root) = root.parent().and_then(Path::parent).map(Path::to_path_buf) else {
        return false;
    };
    let relay_dirs = aib_dmq_store::recv::relay_dirs(env);
    let live = std::sync::Arc::new(LiveRows {
        st,
        rt,
        held: crate::bot::held::Book::open(&data_dir),
    });
    let carry = std::sync::Arc::new(std::sync::Mutex::new(crate::bot::api_pass::Carry::kept_in(
        &data_dir,
    )));
    let beside = std::sync::Arc::new(crate::bot::beside::Beside::default());
    let codex_carry = std::sync::Mutex::new(crate::bot::codex_pass::Carry::default());
    let spawned = std::thread::Builder::new()
        .name("aibd-duet-mailbox".into())
        .spawn(move || {
            let last_sync = std::cell::Cell::new(0i64);
            // carried from pass to pass (the state is read again every pass and does not keep
            // it); what the last aibd posted at its very end may not be in the state file
            let mem = std::cell::RefCell::new(Mem {
                unsure: true,
                ..Mem::default()
            });
            // one pass when due; whether a recent bot letter still waits (look fast)
            let one = |last: &mut i64, woken: bool| -> bool {
                let on = crate::plugins_page::home_now()
                    .is_some_and(|h| crate::plugins_page::builtin_on(&h, PLUGIN));
                if !on {
                    return false;
                }
                let unix_now = || {
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
                };
                // the lines held before, and the API bots' letters beside this thread
                let (c, dir) = (carry.clone(), data_dir.clone());
                crate::bot::beside::turn(
                    &live,
                    &beside,
                    (crate::bot::api_pass::any_set(&data_dir), woken),
                    unix_now,
                    move |rows, now| {
                        let of = |cap| crate::bot::api_pass::live_transport(&dir, cap);
                        let mut c = c.lock().unwrap_or_else(|e| e.into_inner());
                        crate::bot::api_pass::pass(rows, &of, &mut c, now)
                    },
                );
                // the Codex desktop bots' lines (Dots, batch 8): queued, then their turns read
                if crate::bot::codex_pass::any_set(&data_dir) {
                    let now = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
                    let mut c = codex_carry.lock().unwrap_or_else(|e| e.into_inner());
                    crate::bot::codex_pass::tick(live.as_ref(), &data_dir, &mut c, now);
                }
                // the text sync (bot::sync, plan §10) and the attachment sweep, whatever carries the
                // letters: woken or once a minute
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
                if woken || now - last_sync.get() >= SLOW_SECS {
                    last_sync.set(now);
                    let shared = live.shared_settings();
                    let shared_u = |k: &str| shared.as_ref().and_then(|v| v["values"][k].as_u64());
                    crate::duet_attach::sweep(now, shared_u("keep_days"));
                    let seats = live.sync_seats();
                    let page_repo = shared
                        .as_ref()
                        .and_then(|v| v["values"]["sync_repo"].as_str());
                    match crate::bot::sync::pass(
                        &data_dir,
                        &seats,
                        page_repo,
                        secrets.as_ref(),
                        wire.as_ref(),
                        now,
                    ) {
                        Ok(d) if d.sent + d.taken > 0 => {
                            tracing::info!(sent = d.sent, taken = d.taken, "bot sync: pass");
                        }
                        Ok(_) => {}
                        Err(why) => tracing::warn!(why, "bot sync: pass stopped"),
                    }
                }
                let settings = match Settings::load(&data_dir) {
                    Ok(Some(s)) => s,
                    Ok(None) => return false,
                    Err(e) => {
                        tracing::warn!(error = %e, "duet mailbox: settings not read");
                        return false;
                    }
                };
                let _one = turn();
                let mut state = match State::load(&data_dir) {
                    Ok(st) => st,
                    Err(e) => {
                        tracing::warn!(error = %e, "duet mailbox: state not read, nothing sent");
                        // said on the plugin page, not only in the log
                        keep_stop(&data_dir, Some(STATE_UNREADABLE));
                        return false;
                    }
                };
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
                if !due(&state, now, *last, woken) {
                    return waits_fast(&state, now);
                }
                state.mem = mem.borrow().clone();
                *last = now;
                let store = aib_dmq_store::Store::new(&state_root, &state_root).without_git();
                let e = Env {
                    store: &store,
                    relay_dirs: &relay_dirs,
                    secrets: secrets.as_ref(),
                    wire: wire.as_ref(),
                    now,
                    rows: Some(live.as_ref()),
                    keep: Some(&|st: &State| {
                        if let Err(e) = st.save(&data_dir) {
                            tracing::warn!(error = %e, "duet mailbox: state not kept");
                        }
                    }),
                };
                let r = pass(&settings, &mut state, &e);
                *mem.borrow_mut() = state.mem.clone();
                keep_stop(&data_dir, r.err());
                match r {
                    Ok(c) if c.posted + c.replies + c.skipped > 0 => tracing::info!(
                        posted = c.posted,
                        replies = c.replies,
                        skipped = c.skipped,
                        "duet mailbox: pass"
                    ),
                    Ok(_) => {}
                    Err(why) => tracing::warn!(why, "duet mailbox: pass stopped"),
                }
                if let Err(e) = state.save(&data_dir) {
                    tracing::warn!(error = %e, "duet mailbox: state not kept");
                }
                waits_fast(&state, now)
            };
            let op = crate::timers::DUET_MAILBOX.begin(None);
            let (mut seen, mut last) = (0u64, 0i64);
            loop {
                let before = seen;
                if !op.tick_or_wake(&KICKS, &KICKED, &mut seen) {
                    break;
                }
                if !one(&mut last, seen != before) {
                    continue;
                }
                // a bot letter waits: every few seconds, for at most FAST_FOR
                let end = std::time::Instant::now()
                    + std::time::Duration::from_secs(FAST_FOR.unsigned_abs());
                let fast = crate::timers::DUET_MAILBOX_FAST.begin(Some(end));
                loop {
                    let before = seen;
                    if !fast.tick_or_wake(&KICKS, &KICKED, &mut seen) {
                        break;
                    }
                    if !one(&mut last, seen != before) {
                        break;
                    }
                }
            }
        });
    spawned.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    const SEAT: &str = "d0e7a";
    const SLUG: &str = "someone/mailbox";

    struct Store1;
    impl Secrets for Store1 {
        fn has(&self, service: &str, account: &str) -> bool {
            Some((service.to_owned(), account.to_owned())) == crate::pr_api::item_of(SLUG)
        }
        fn get(&self, service: &str, account: &str) -> Option<Token> {
            self.has(service, account)
                .then(|| Token::new(b"tok_test".to_vec()).unwrap())
        }
        fn set(&self, _: &str, _: &str, _: &Token) -> Result<(), &'static str> {
            Err("read_only")
        }
    }

    struct NoToken;
    impl Secrets for NoToken {
        fn has(&self, _: &str, _: &str) -> bool {
            false
        }
        fn get(&self, _: &str, _: &str) -> Option<Token> {
            None
        }
        fn set(&self, _: &str, _: &str, _: &Token) -> Result<(), &'static str> {
            Err("read_only")
        }
    }

    type Answer = Result<(u16, Vec<u8>), &'static str>;

    /// The wire with GitHub played: comments posted get ids from 1000 on; the list answer is
    /// what the test puts in.
    #[derive(Default)]
    struct Fake {
        sent: Mutex<Vec<(Request, Vec<u8>)>>,
        list: Mutex<Vec<Value>>,
        post_status: Mutex<Option<u16>>,
        /// what a comment's 👀 list answers
        eyes: Mutex<Vec<Value>>,
        /// the repository answers that it is public
        public: Mutex<bool>,
        /// how many times the repository was asked whether it is private (not kept in `sent`)
        repo_asked: Mutex<u32>,
        /// the comments the mailbox already holds, and how many times they were asked for
        there: Mutex<Vec<Value>>,
        there_asked: Mutex<u32>,
        /// the next post is taken but its answer is lost
        post_lost: Mutex<bool>,
    }
    impl Wire for Fake {
        fn send(&self, req: &Request, token: &Token) -> Answer {
            if req.method == "GET" && req.url == format!("{API}/repos/{SLUG}") {
                *self.repo_asked.lock().unwrap() += 1;
                let private = !*self.public.lock().unwrap();
                return Ok((200, json!({"private": private}).to_string().into_bytes()));
            }
            // which letters are there already (`letters_there`)
            if req.method == "GET" && req.url.contains("per_page=100&page=") {
                *self.there_asked.lock().unwrap() += 1;
                let l = self.there.lock().unwrap().clone();
                return Ok((200, Value::Array(l).to_string().into_bytes()));
            }
            let mut sent = self.sent.lock().unwrap();
            if req.method == "POST" && std::mem::take(&mut *self.post_lost.lock().unwrap()) {
                // GitHub has the comment, its answer never arrives
                let v: Value = serde_json::from_str(req.body.as_deref().unwrap()).unwrap();
                self.there.lock().unwrap().push(comment(
                    700,
                    "aibd-login",
                    v["body"].as_str().unwrap(),
                ));
                return Err("timeout");
            }
            sent.push((req.clone(), token.expose().to_vec()));
            if req.method == "POST" {
                let status = self.post_status.lock().unwrap().unwrap_or(201);
                let id = 1000 + sent.len() as u64;
                return Ok((status, json!({"id": id}).to_string().into_bytes()));
            }
            if req.url.contains("/reactions?") {
                let l = self.eyes.lock().unwrap().clone();
                return Ok((200, Value::Array(l).to_string().into_bytes()));
            }
            Ok((
                200,
                Value::Array(self.list.lock().unwrap().clone())
                    .to_string()
                    .into_bytes(),
            ))
        }
    }

    fn settings(authors: &[&str]) -> Settings {
        Settings {
            repo: SLUG.into(),
            pr: 1,
            seat: SEAT.into(),
            authors: authors.iter().map(|a| (*a).to_owned()).collect(),
            token_file: None,
        }
    }

    fn ledger() -> (tempfile::TempDir, aib_dmq_store::Store) {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("state/dm-queue").join(SEAT)).unwrap();
        let store = aib_dmq_store::Store::new(d.path(), d.path()).without_git();
        (d, store)
    }

    fn put(store: &aib_dmq_store::Store, id: &str, status: &str, msg: &str) {
        let mut item = crate::legacy_send::letter(
            id,
            SEAT,
            msg,
            "某人(網頁)",
            "page:1234abcd",
            "",
            1_700_000_000,
        );
        item.insert("status".into(), json!(status));
        store.write_item(SEAT, &item).unwrap();
        store.order_append(SEAT, id).unwrap();
    }

    fn item(store: &aib_dmq_store::Store, id: &str) -> serde_json::Map<String, Value> {
        match store.read_item(SEAT, id).unwrap() {
            aib_dmq_store::store::ItemRead::Item { item, .. } => item,
            other => panic!("no item: {other:?}"),
        }
    }

    fn env<'a>(
        store: &'a aib_dmq_store::Store,
        secrets: &'a dyn Secrets,
        wire: &'a dyn Wire,
    ) -> Env<'a> {
        Env {
            store,
            relay_dirs: &[],
            secrets,
            wire,
            now: 1_700_000_100,
            rows: None,
            keep: None,
        }
    }

    fn comment(id: u64, login: &str, body: &str) -> Value {
        json!({"id": id, "body": body, "user": {"login": login}, "created_at": "2026-12-20T05:07:08Z"})
    }

    /// The bot seats' rows played: what waits, what was delivered, what was posted back.
    #[derive(Default)]
    struct FakeRows {
        waiting: Mutex<Vec<Waiting>>,
        delivered: Mutex<Vec<String>>,
        replies: Mutex<Vec<Reply>>,
        /// rows marked read (the bot's 👀)
        read: Mutex<Vec<String>>,
        /// closed letters: seat, id, why
        closed: Mutex<Vec<(String, String, String)>>,
        /// how the seat's letters go (none: the GitHub mailbox)
        via: Mutex<Option<crate::bot::Via>>,
        /// the loop guard paused the seat
        paused: Mutex<bool>,
        /// the loop guard finds the thread looping after a reply
        loops: Mutex<bool>,
        /// the conversation takes no post now
        full: Mutex<bool>,
        held: crate::bot::held::Book,
    }
    /// A reply posted back: seat, thread, the line it answers, its text, its key.
    type Reply = (String, String, Option<String>, String, String);
    impl Rows for FakeRows {
        fn seats(&self) -> Vec<String> {
            vec!["seat_bot1".into()]
        }
        fn via(&self, _seat: &str) -> crate::bot::Via {
            self.via
                .lock()
                .unwrap()
                .unwrap_or(crate::bot::Via::GithubMailbox)
        }
        fn waiting(&self, seat: &str) -> Vec<Waiting> {
            let done = self.delivered.lock().unwrap().clone();
            self.waiting
                .lock()
                .unwrap()
                .iter()
                .filter(|w| w.seat == seat && !done.contains(&w.id))
                .cloned()
                .collect()
        }
        fn delivered(&self, id: &str) {
            self.delivered.lock().unwrap().push(id.to_owned());
        }
        fn reply(
            &self,
            seat: &str,
            thread: &str,
            post: Option<&str>,
            text: &str,
            key: &str,
        ) -> Said {
            if *self.full.lock().unwrap() {
                return Said::Later;
            }
            self.replies.lock().unwrap().push((
                seat.into(),
                thread.into(),
                post.map(str::to_owned),
                text.into(),
                key.into(),
            ));
            Said::In
        }
        fn held(&self) -> crate::bot::held::Lines {
            self.held.all()
        }
        fn hold(&self, id: &str, l: crate::bot::held::Line) -> bool {
            self.held.hold(id, l);
            true
        }
        fn release(&self, id: &str) {
            self.held.release(id);
        }
        fn read(&self, _seat: &str, id: &str) {
            self.read.lock().unwrap().push(id.to_owned());
        }
        fn answered(&self, seat: &str, id: &str, why: &str) {
            self.closed
                .lock()
                .unwrap()
                .push((seat.into(), id.into(), why.into()));
        }
        fn paused(&self, _seat: &str) -> bool {
            *self.paused.lock().unwrap()
        }
        fn loop_check(&self, _seat: &str, _thread: &str, _now: i64) -> Option<String> {
            self.loops
                .lock()
                .unwrap()
                .then(|| "迴圈，已暫停".to_owned())
        }
        fn open_ids(&self, _seat: &str) -> Vec<String> {
            let shut: Vec<String> = self
                .closed
                .lock()
                .unwrap()
                .iter()
                .map(|c| c.1.clone())
                .collect();
            self.delivered
                .lock()
                .unwrap()
                .iter()
                .filter(|id| !shut.contains(id))
                .cloned()
                .collect()
        }
    }

    #[test]
    fn what_a_conversation_answers_is_in_later_or_never() {
        for (status, said) in [
            (200, Said::In),
            (201, Said::In),
            // the letter's answer is there already, in other words
            (409, Said::In),
            (429, Said::Later),
            (500, Said::Later),
            (403, Said::Later),
            (400, Said::Never),
            (404, Said::Never),
            (413, Said::Never),
        ] {
            assert_eq!(Said::of(status), said, "{status}");
        }
    }

    #[test]
    fn a_line_to_a_bot_seat_goes_out_once_and_its_reply_comes_back_into_the_thread() {
        let (d, store) = ledger();
        let rows = FakeRows::default();
        rows.waiting.lock().unwrap().push(Waiting {
            id: L2.into(),
            seat: "seat_bot1".into(),
            thread: "th_1".into(),
            post_id: Some("q_00000000000000b1".into()),
            text: "幫我看一下這段".into(),
        });
        let wire = Fake::default();
        let mut state = State::default();
        let mut e = env(&store, &Store1, &wire);
        e.rows = Some(&rows);
        let s = settings(&["owner-login"]);
        let c = pass(&s, &mut state, &e).unwrap();
        assert_eq!(c.posted, 1, "reason: row_not_posted");
        assert_eq!(
            *rows.delivered.lock().unwrap(),
            vec![L2.to_owned()],
            "reason: not_settled"
        );
        let body = wire.sent.lock().unwrap()[0].0.body.clone().unwrap();
        let text = serde_json::from_str::<Value>(&body).unwrap()["body"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(
            text.starts_with("[aibd] 信 q_00000000000000a2") && text.contains("幫我看一下這段"),
            "{text}"
        );
        // posted once only
        assert_eq!(
            pass(&s, &mut state, &e).unwrap().posted,
            0,
            "reason: row_posted_twice"
        );
        // its reply goes into the thread as the seat, answering the line; the row is forgotten
        *wire.list.lock().unwrap() = vec![comment(
            21,
            "owner-login",
            "[Duet] q_00000000000000a2 看完了",
        )];
        pass(&s, &mut state, &e).unwrap();
        let got = rows.replies.lock().unwrap().clone();
        assert_eq!(got.len(), 1, "reason: reply_not_posted");
        assert_eq!(got[0].0, "seat_bot1");
        assert_eq!(got[0].1, "th_1");
        assert_eq!(got[0].2.as_deref(), Some("q_00000000000000b1"));
        assert!(got[0].3.contains("看完了"), "{:?}", got[0]);
        assert!(!state.rows.contains_key(L2), "reason: row_kept");
        assert_eq!(
            state.woke.get("seat_bot1"),
            Some(&1_700_000_100),
            "reason: woke_not_kept"
        );
        // the answered row is closed, so the seat's 訊息 no longer counts it
        assert_eq!(
            *rows.closed.lock().unwrap(),
            vec![("seat_bot1".to_owned(), L2.to_owned(), "看完了".to_owned())],
            "reason: answered_not_closed"
        );
        pass(&s, &mut state, &e).unwrap();
        assert_eq!(rows.closed.lock().unwrap().len(), 1, "reason: closed_twice");
        drop(d);
    }

    fn one_line(rows: &FakeRows) {
        rows.waiting.lock().unwrap().push(Waiting {
            id: L2.into(),
            seat: "seat_bot1".into(),
            thread: "th_1".into(),
            post_id: Some("q_00000000000000b1".into()),
            text: "幫我看一下這段".into(),
        });
    }

    /// The line dropped after GitHub took the comment: the letter is not posted a second time;
    /// the next pass finds it there and waits for its reply.
    #[test]
    fn a_letter_whose_answer_was_lost_on_the_line_is_not_posted_again() {
        let (_d, store) = ledger();
        let rows = FakeRows::default();
        one_line(&rows);
        let wire = Fake::default();
        *wire.post_lost.lock().unwrap() = true;
        let mut e = env(&store, &Store1, &wire);
        e.rows = Some(&rows);
        let s = settings(&["owner-login"]);
        let mut state = State::default();
        assert_eq!(pass(&s, &mut state, &e), Err(crate::pr_api::OTHER));
        assert!(rows.delivered.lock().unwrap().is_empty() && state.posted.is_empty());
        assert!(state.mem.unsure, "reason: lost_answer_forgotten");
        // back on the line
        let c = pass(&s, &mut state, &e).unwrap();
        assert_eq!(c.posted, 1);
        assert_eq!(posts(&wire).len(), 0, "reason: letter_posted_twice");
        assert_eq!(state.posted.get(L2), Some(&700));
        assert_eq!(*rows.delivered.lock().unwrap(), [L2]);
        // sure again: the mailbox is not read for it any more
        let asked = *wire.there_asked.lock().unwrap();
        pass(&s, &mut state, &e).unwrap();
        assert_eq!(*wire.there_asked.lock().unwrap(), asked);
    }

    /// aibd stopped right after a post: before the state was kept (the mailbox itself says the
    /// letter is there), or after it and before the row was marked. Neither posts it again.
    #[test]
    fn an_aibd_stopped_after_a_post_does_not_post_the_letter_again() {
        let (_d, store) = ledger();
        let s = settings(&["owner-login"]);
        // the state never got to the disk
        let rows = FakeRows::default();
        one_line(&rows);
        let wire = Fake::default();
        *wire.there.lock().unwrap() = vec![
            comment(41, "someone", "[aibd] 信 q_00000000000000ff\n別封"),
            comment(
                42,
                "aibd-login",
                &comment_body(L2, "aib 對話", "幫我看一下這段"),
            ),
        ];
        let mut e = env(&store, &Store1, &wire);
        e.rows = Some(&rows);
        let mut state = State::default();
        pass(&s, &mut state, &e).unwrap();
        assert_eq!(posts(&wire).len(), 0, "reason: posted_again_after_restart");
        assert_eq!(state.posted.get(L2), Some(&42));
        // the state got there, the row did not
        let rows = FakeRows::default();
        one_line(&rows);
        e.rows = Some(&rows);
        pass(&s, &mut state, &e).unwrap();
        assert_eq!(posts(&wire).len(), 0);
        assert_eq!(
            *rows.delivered.lock().unwrap(),
            [L2],
            "reason: posted_row_left_queued"
        );
    }

    /// The state is kept right after each letter, before its row is marked delivered: the other
    /// way round, an aibd stopped in between would pass over the letter's reply.
    #[test]
    fn a_posted_letter_is_on_disk_before_its_row_is_marked() {
        let (d, store) = ledger();
        let rows = FakeRows::default();
        one_line(&rows);
        let wire = Fake::default();
        let seen = Mutex::new(Vec::new());
        let keep = |st: &State| {
            st.save(d.path()).unwrap();
            let on_disk = State::load(d.path()).unwrap();
            seen.lock().unwrap().push((
                on_disk.rows.contains_key(L2),
                rows.delivered.lock().unwrap().len(),
            ));
        };
        let mut e = env(&store, &Store1, &wire);
        e.rows = Some(&rows);
        e.keep = Some(&keep);
        pass(&settings(&["owner-login"]), &mut State::default(), &e).unwrap();
        assert_eq!(
            *seen.lock().unwrap(),
            [(true, 0)],
            "reason: marked_before_it_was_on_disk"
        );
    }

    /// A reply its conversation does not take now (twenty seat posts in a row, the library
    /// busy) is not lost: it is kept, the letter stays open, and it is posted later, once.
    #[test]
    fn a_reply_the_conversation_does_not_take_is_kept_and_posted_later() {
        let (_d, store) = ledger();
        let rows = FakeRows::default();
        one_line(&rows);
        let wire = Fake::default();
        let mut e = env(&store, &Store1, &wire);
        e.rows = Some(&rows);
        let s = settings(&["owner-login"]);
        let mut state = State::default();
        pass(&s, &mut state, &e).unwrap();
        *wire.list.lock().unwrap() =
            vec![comment(21, "owner-login", &format!("[Duet] {L2} 看完了"))];
        *rows.full.lock().unwrap() = true;
        pass(&s, &mut state, &e).unwrap();
        pass(&s, &mut state, &e).unwrap();
        assert_eq!(rows.held.all().len(), 1, "reason: reply_lost");
        assert!(
            rows.closed.lock().unwrap().is_empty(),
            "reason: closed_without_its_reply"
        );
        *rows.full.lock().unwrap() = false;
        assert_eq!(crate::bot::held::retry(&rows, 1_700_000_200, &|_| true), 1);
        let got = rows.replies.lock().unwrap().clone();
        assert_eq!(got.len(), 1);
        assert_eq!(
            (got[0].3.as_str(), got[0].4.as_str()),
            ("看完了", "duet:21")
        );
        assert_eq!(rows.closed.lock().unwrap()[0].2, "看完了");
        pass(&s, &mut state, &e).unwrap();
        assert_eq!(rows.replies.lock().unwrap().len(), 1);
    }

    /// The 1.x ledger could not be written when a reply came: the comment is read again on the
    /// next pass (its reply was lost before), a few times at most.
    #[test]
    fn a_reply_the_ledger_could_not_take_is_read_again() {
        /// Breaks the ledger's lock when the comments are read, while `on`.
        struct Breaks<'a>(&'a Fake, PathBuf, Mutex<bool>);
        impl Wire for Breaks<'_> {
            fn send(&self, req: &Request, token: &Token) -> Answer {
                if *self.2.lock().unwrap() && req.url.contains("/comments?per_page=30") {
                    let away = self.1.with_extension("away");
                    std::fs::rename(&self.1, away).unwrap();
                    std::fs::create_dir(&self.1).unwrap();
                }
                self.0.send(req, token)
            }
        }
        let mend = |lock: &Path| {
            std::fs::remove_dir(lock).unwrap();
            std::fs::rename(lock.with_extension("away"), lock).unwrap();
        };
        let (d, store) = ledger();
        let dir = d
            .path()
            .join("state/dm-queue")
            .join(SEAT)
            .join(aib_dmq::lock::TRANSITION_LOCK);
        put(&store, L1, "queued", "第一封");
        let fake = Fake::default();
        let wire = Breaks(&fake, dir.clone(), Mutex::new(false));
        let e = env(&store, &Store1, &wire);
        let s = settings(&["owner-login"]);
        let mut state = State::default();
        pass(&s, &mut state, &e).unwrap();
        *fake.list.lock().unwrap() = vec![comment(31, "owner-login", &format!("[Duet] {L1} 好"))];
        *wire.2.lock().unwrap() = true;
        assert_eq!(pass(&s, &mut state, &e), Err("ledger"));
        mend(&dir);
        assert_eq!(state.last_comment, 0, "reason: reply_passed_over");
        *wire.2.lock().unwrap() = false;
        let c = pass(&s, &mut state, &e).unwrap();
        assert_eq!(c.replies, 1);
        assert_eq!(item(&store, L1)["status"], "done");
        // a ledger that stays broken holds the later comments up for a few passes only
        put(&store, L2, "queued", "第二封");
        pass(&s, &mut state, &e).unwrap();
        fake.list
            .lock()
            .unwrap()
            .push(comment(32, "owner-login", &format!("[Duet] {L2} 好")));
        *wire.2.lock().unwrap() = true;
        for n in 1..=crate::bot::limits::RETRIES {
            assert_eq!(pass(&s, &mut state, &e), Err("ledger"));
            mend(&dir);
            let past = state.last_comment == 32;
            assert_eq!(past, n == crate::bot::limits::RETRIES, "try {n}");
        }
    }

    /// A state file cut in half: no pass (nothing posted twice), the page is told, and the file
    /// is left as it is. What a pass writes is what an older build reads.
    #[test]
    fn a_broken_state_file_is_an_error_and_a_written_one_has_only_the_known_fields() {
        let d = tempfile::tempdir().unwrap();
        let mut st = State {
            last_comment: 7,
            ..State::default()
        };
        st.mem.unsure = true;
        st.save(d.path()).unwrap();
        let f = d.path().join(STATE_FILE);
        let v: Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
        let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "last_comment",
                "mailbox",
                "posted",
                "rows",
                "since",
                "tally",
                "woke"
            ],
            "reason: a_field_an_older_build_refuses"
        );
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 1);
        let whole = std::fs::read(&f).unwrap();
        std::fs::write(&f, &whole[..whole.len() / 2]).unwrap();
        assert!(
            State::load(d.path()).is_err(),
            "reason: half_a_state_taken_as_new"
        );
    }

    /// The loop guard (Andy 12-20): a seat it paused is sent nothing; its line waits for the
    /// person's 「繼續」 and goes out after it.
    #[test]
    fn a_paused_bot_seat_is_sent_nothing_by_the_mailbox() {
        let (d, store) = ledger();
        let rows = FakeRows::default();
        one_line(&rows);
        *rows.paused.lock().unwrap() = true;
        let wire = Fake::default();
        let mut state = State::default();
        let mut e = env(&store, &Store1, &wire);
        e.rows = Some(&rows);
        let s = settings(&["owner-login"]);
        assert_eq!(
            pass(&s, &mut state, &e).unwrap().posted,
            0,
            "reason: paused_seat_sent_to"
        );
        assert!(rows.delivered.lock().unwrap().is_empty());
        *rows.paused.lock().unwrap() = false;
        assert_eq!(pass(&s, &mut state, &e).unwrap().posted, 1);
        drop(d);
    }

    /// The loop guard after a reply that came back by the mailbox: the thread looping ⇒ the line
    /// is said under aibd's name right after the reply.
    #[test]
    fn a_looping_reply_by_the_mailbox_pauses_the_seat() {
        let (d, store) = ledger();
        let rows = FakeRows::default();
        one_line(&rows);
        let wire = Fake::default();
        let mut state = State::default();
        let mut e = env(&store, &Store1, &wire);
        e.rows = Some(&rows);
        let s = settings(&["owner-login"]);
        assert_eq!(pass(&s, &mut state, &e).unwrap().posted, 1);
        *rows.loops.lock().unwrap() = true;
        *wire.list.lock().unwrap() = vec![comment(
            21,
            "owner-login",
            "[Duet] q_00000000000000a2 看完了",
        )];
        pass(&s, &mut state, &e).unwrap();
        let got = rows.replies.lock().unwrap().clone();
        assert_eq!(got.len(), 2, "reason: loop_not_checked_after_mailbox_reply");
        assert!(got[1].3.starts_with(crate::bot::limits::BY_AIBD) && got[1].3.contains("迴圈"));
        assert!(got[1].4.starts_with("loop_paused:seat_bot1:"));
        drop(d);
    }

    /// Andy 12-20 17:25 「回應太慢了」: a pass once a minute; every 8 seconds while a bot seat's
    /// letter posted in the last 10 minutes waits; at once when woken.
    #[test]
    fn a_pass_is_due_fast_while_a_recent_bot_letter_waits() {
        let mut st = State::default();
        let t = 1_700_000_000;
        assert!(due(&st, t, 0, false), "reason: first_pass");
        assert!(!due(&st, t + 10, t, false), "reason: idle_fast");
        assert!(due(&st, t + 60, t, false), "reason: minute_missed");
        assert!(due(&st, t + 1, t, true), "reason: kick_missed");
        st.rows.insert(
            L2.into(),
            RowRef {
                seat: "seat_bot1".into(),
                thread: Some("th_1".into()),
                post_id: None,
                read: false,
                at: t,
            },
        );
        assert!(!due(&st, t + 5, t, false), "reason: faster_than_fast");
        assert!(due(&st, t + 8, t, false), "reason: fast_missed");
        assert!(
            !due(&st, t + 700, t + 695, false),
            "reason: fast_after_ten_minutes"
        );
        // an opening letter and an old row (no time) are not looked for fast
        st.rows.get_mut(L2).unwrap().at = 0;
        assert!(!due(&st, t + 8, t, false), "reason: old_row_fast");
    }

    #[test]
    fn a_line_to_a_bot_seat_wakes_the_mailbox() {
        let seats = [("seat_bot1", "claudebot"), ("seat_cli", "claude")];
        assert!(calls_bot(["seat:seat_cli", "seat:seat_bot1"], &seats));
        assert!(
            !calls_bot(["seat:seat_cli"], &seats),
            "reason: woken_for_a_cli_seat"
        );
        assert!(
            !calls_bot(["seat_bot1"], &seats),
            "reason: key_without_seat_prefix"
        );
        let before = *KICKS.lock().unwrap();
        kick();
        assert_ne!(*KICKS.lock().unwrap(), before);
    }

    /// Andy 12-20 17:07 「要 👀」: the bot's 👀 on a letter, from an author the settings name,
    /// marks the row read once; anyone else's, or none, does not.
    #[test]
    fn a_bots_eyes_on_its_letter_mark_the_row_read_once() {
        let (d, store) = ledger();
        let rows = FakeRows::default();
        rows.waiting.lock().unwrap().push(Waiting {
            id: L2.into(),
            seat: "seat_bot1".into(),
            thread: "th_1".into(),
            post_id: None,
            text: "看一下".into(),
        });
        let wire = Fake::default();
        let mut state = State::default();
        let mut e = env(&store, &Store1, &wire);
        e.rows = Some(&rows);
        let s = settings(&["owner-login"]);
        pass(&s, &mut state, &e).unwrap();
        assert!(
            rows.read.lock().unwrap().is_empty(),
            "reason: read_without_eyes"
        );
        let asked = wire.sent.lock().unwrap().iter().any(|(r, _)| {
            r.url
                .ends_with(&format!("/reactions?content=eyes&per_page={PAGE}"))
                && r.url.contains("/issues/comments/")
        });
        assert!(asked, "reason: eyes_not_asked");
        *wire.eyes.lock().unwrap() =
            vec![json!({"content": "eyes", "user": {"login": "someone-else"}})];
        pass(&s, &mut state, &e).unwrap();
        assert!(
            rows.read.lock().unwrap().is_empty(),
            "reason: other_eyes_counted"
        );
        *wire.eyes.lock().unwrap() =
            vec![json!({"content": "eyes", "user": {"login": "Owner-Login"}})];
        pass(&s, &mut state, &e).unwrap();
        pass(&s, &mut state, &e).unwrap();
        assert_eq!(
            *rows.read.lock().unwrap(),
            vec![L2.to_owned()],
            "reason: not_read_once"
        );
        assert!(state.rows[L2].read);
        drop(d);
    }

    /// A delivered row whose reply came back before rows were closed (nothing waits for it in
    /// the state) is closed on the next pass; a row still waiting for its reply is not.
    #[test]
    fn a_bot_seats_letter_answered_before_is_closed_and_a_waiting_one_is_not() {
        let (d, store) = ledger();
        let rows = FakeRows::default();
        rows.delivered.lock().unwrap().push(L1.into());
        rows.waiting.lock().unwrap().push(Waiting {
            id: L2.into(),
            seat: "seat_bot1".into(),
            thread: "th_1".into(),
            post_id: None,
            text: "還在等".into(),
        });
        let wire = Fake::default();
        let mut state = State::default();
        let mut e = env(&store, &Store1, &wire);
        e.rows = Some(&rows);
        let s = settings(&["owner-login"]);
        pass(&s, &mut state, &e).unwrap();
        assert_eq!(
            *rows.closed.lock().unwrap(),
            vec![(
                "seat_bot1".to_owned(),
                L1.to_owned(),
                ANSWERED_BEFORE.to_owned()
            )],
            "reason: old_answer_not_closed"
        );
        pass(&s, &mut state, &e).unwrap();
        assert_eq!(
            rows.closed.lock().unwrap().len(),
            1,
            "reason: waiting_closed"
        );
        drop(d);
    }

    fn waiting(rows: &FakeRows, id: &str, text: &str) {
        rows.waiting.lock().unwrap().push(Waiting {
            id: id.into(),
            seat: "seat_bot1".into(),
            thread: "th_1".into(),
            post_id: Some("q_00000000000000b1".into()),
            text: text.into(),
        });
    }

    fn posts(wire: &Fake) -> Vec<String> {
        wire.sent
            .lock()
            .unwrap()
            .iter()
            .filter(|(r, _)| r.method == "POST")
            .map(|(r, _)| r.body.clone().unwrap_or_default())
            .collect()
    }

    /// Batch 2 (shared bot core): the comment a bot seat's letter goes as is the one it went as
    /// before, word for word, so the bot's side needs no change.
    #[test]
    fn a_letters_comment_is_word_for_word_what_it_was() {
        assert_eq!(
            comment_body(L2, "aib 對話", "幫我看一下這段"),
            format!("[aibd] 信 {L2}\n來自:aib 對話\n回覆請以「[Duet] {L2}」開頭,其後寫回覆。\n\n幫我看一下這段")
        );
        let (d, store) = ledger();
        let rows = FakeRows::default();
        waiting(&rows, L2, "幫我看一下這段");
        let wire = Fake::default();
        let mut state = State::default();
        let mut e = env(&store, &Store1, &wire);
        e.rows = Some(&rows);
        pass(&settings(&["owner-login"]), &mut state, &e).unwrap();
        let want = comment_request(SLUG, 1, &comment_body(L2, "aib 對話", "幫我看一下這段"));
        assert_eq!(posts(&wire), vec![want.body.unwrap()]);
        drop(d);
    }

    /// A state file written before the shared core reads back as it was.
    #[test]
    fn a_state_file_from_before_reads_back() {
        let d = tempfile::tempdir().unwrap();
        let old = format!(
            r#"{{"mailbox":"o/r#1@ab12c","posted":{{"{L2}":1001}},"last_comment":7,"since":"2026-12-20T05:07:08Z","tally":{{"letters_out":3,"replies_in":2,"skipped_in":0,"failed":1}},"rows":{{"{L2}":{{"seat":"seat_bot1","thread":"th_1","post_id":null,"read":true,"at":1700000000}}}},"woke":{{"seat_bot1":1700000050}}}}"#
        );
        std::fs::write(d.path().join(STATE_FILE), old).unwrap();
        let st = State::load(d.path()).unwrap();
        assert_eq!(st.posted.get(L2), Some(&1001));
        assert_eq!(st.tally.letters_out, 3);
        assert!(st.rows[L2].read && st.rows[L2].at == 1_700_000_000);
        assert_eq!(st.woke["seat_bot1"], 1_700_000_050);
    }

    /// Plan §2: a letter over the bot's limit is not posted; the conversation is told (as aibd)
    /// and the row closed.
    #[test]
    fn a_too_long_letter_is_not_posted_and_the_thread_is_told() {
        let (d, store) = ledger();
        let rows = FakeRows::default();
        let cap = crate::bot::of(crate::bot::DUET).unwrap();
        waiting(&rows, L2, &"字".repeat(cap.max_chars + 1));
        let wire = Fake::default();
        let mut state = State::default();
        let mut e = env(&store, &Store1, &wire);
        e.rows = Some(&rows);
        pass(&settings(&["owner-login"]), &mut state, &e).unwrap();
        assert!(posts(&wire).is_empty(), "reason: too_long_posted");
        let said = rows.replies.lock().unwrap().clone();
        assert!(said.len() == 1 && said[0].3.starts_with(crate::bot::limits::BY_AIBD));
        assert_eq!(rows.closed.lock().unwrap()[0].2, TOO_LONG);
        drop(d);
    }

    /// Plan §2: a seat sends at most `per_min` letters a minute; the rest wait.
    #[test]
    fn a_seat_posts_at_most_per_min_letters_a_minute() {
        let (d, store) = ledger();
        let rows = FakeRows::default();
        let cap = crate::bot::of(crate::bot::DUET).unwrap();
        let ids: Vec<String> = (0..cap.per_min + 2)
            .map(|i| format!("q_{:016x}", 0xc0 + i))
            .collect();
        for id in &ids {
            waiting(&rows, id, "一句");
        }
        let wire = Fake::default();
        let mut state = State::default();
        let mut e = env(&store, &Store1, &wire);
        e.rows = Some(&rows);
        pass(&settings(&["owner-login"]), &mut state, &e).unwrap();
        assert_eq!(
            posts(&wire).len(),
            cap.per_min as usize,
            "reason: over_per_min"
        );
        e.now += 60;
        pass(&settings(&["owner-login"]), &mut state, &e).unwrap();
        assert_eq!(posts(&wire).len(), ids.len(), "reason: rest_not_sent_later");
        drop(d);
    }

    /// A bot whose way of sending is not the mailbox gets no comment; one whose way is not
    /// carried yet is told so in its thread.
    #[test]
    fn only_a_mailbox_seats_letters_go_to_the_mailbox() {
        let (d, store) = ledger();
        let rows = FakeRows::default();
        // batch 5: an API seat's line is the API carrier's (bot::api_pass): no comment, no word
        *rows.via.lock().unwrap() = Some(crate::bot::Via::Api);
        waiting(&rows, L2, "嗨");
        let wire = Fake::default();
        let mut state = State::default();
        let mut e = env(&store, &Store1, &wire);
        e.rows = Some(&rows);
        pass(&settings(&["owner-login"]), &mut state, &e).unwrap();
        assert!(posts(&wire).is_empty(), "reason: api_seat_in_mailbox");
        assert!(state.rows.is_empty() && rows.replies.lock().unwrap().is_empty());
        // the Codex desktop app's seat (batch 8) is its own carrier's (bot::codex_pass): no
        // comment, no word here either
        *rows.via.lock().unwrap() = Some(crate::bot::Via::CodexDesktop);
        pass(&settings(&["owner-login"]), &mut state, &e).unwrap();
        assert!(posts(&wire).is_empty(), "reason: codex_seat_in_mailbox");
        assert!(rows.replies.lock().unwrap().is_empty() && rows.closed.lock().unwrap().is_empty());
        drop(d);
    }

    /// §6.14 3+1: a reply's second-brain block is kept through the seat's brain and taken out
    /// of what the conversation shows; a second block is dropped; no block, the reply as is.
    #[test]
    fn a_replys_second_brain_block_is_kept_and_not_shown() {
        let (shown, b) = split_brain("看完了。\n【第二大腦】\n標題:採購流程\n- 要點一\n- 要點二\n【/第二大腦】\n就這樣。【第二大腦】別的【/第二大腦】");
        assert_eq!(shown, "看完了。\n\n就這樣。");
        assert_eq!(
            b,
            Some((Some("採購流程".to_owned()), "- 要點一\n- 要點二".to_owned()))
        );
        let (shown, b) = split_brain("沒有要點");
        assert_eq!((shown.as_str(), b), ("沒有要點", None));
        let (shown, b) = split_brain("【第二大腦】只有開頭");
        assert_eq!(
            (shown.as_str(), b),
            ("【第二大腦】只有開頭", None),
            "reason: unclosed_taken"
        );

        struct Keep(
            Mutex<Vec<(String, Option<String>, String)>>,
            Result<String, String>,
        );
        impl Rows for Keep {
            fn seats(&self) -> Vec<String> {
                Vec::new()
            }
            fn waiting(&self, _: &str) -> Vec<Waiting> {
                Vec::new()
            }
            fn delivered(&self, _: &str) {}
            fn reply(&self, _: &str, _: &str, _: Option<&str>, _: &str, _: &str) -> Said {
                Said::In
            }
            fn note(&self, seat: &str, title: Option<&str>, text: &str) -> Result<String, String> {
                self.0
                    .lock()
                    .unwrap()
                    .push((seat.into(), title.map(str::to_owned), text.into()));
                self.1.clone()
            }
        }
        let k = Keep(
            Mutex::new(Vec::new()),
            Ok("20261220-081500-bot01-abc123.md".into()),
        );
        let out = brain_kept(&k, "seat_bot1", "好的\n【第二大腦】\n要點\n【/第二大腦】");
        assert_eq!(
            out,
            "好的\n\n(已寫進第二大腦:20261220-081500-bot01-abc123.md)"
        );
        assert_eq!(
            k.0.lock().unwrap()[0],
            ("seat_bot1".into(), None, "要點".into())
        );
        let off = Keep(Mutex::new(Vec::new()), Err("item_off".into()));
        let out = brain_kept(&off, "seat_bot1", "【第二大腦】要點【/第二大腦】");
        assert_eq!(out, "(要點沒寫進第二大腦:這一席沒有打開「更新第二大腦」)");
        assert_eq!(brain_kept(&off, "seat_bot1", "平常的話"), "平常的話");
        // a seat with no brain: the default says so
        let none = FakeRows::default();
        assert!(brain_kept(&none, "s", "【第二大腦】x【/第二大腦】").contains("沒有綁第二大腦"));
    }

    /// The freshness line: notes and bytes counted, newest named, a fingerprint over paths and
    /// sizes only (times left out), no hidden file or link read.
    #[test]
    fn the_freshness_line_counts_notes_and_fingerprints_paths_and_sizes() {
        let d = tempfile::tempdir().unwrap();
        let b = d.path().join("我的大腦");
        std::fs::create_dir_all(b.join("AIB-notes/2026-12")).unwrap();
        std::fs::create_dir_all(b.join(".obsidian")).unwrap();
        std::fs::write(b.join("a.md"), "12345").unwrap();
        std::fs::write(b.join("AIB-notes/2026-12/n1.md"), "abc").unwrap();
        std::fs::write(b.join(".obsidian/x.md"), "hidden").unwrap();
        std::fs::write(b.join("pic.png"), "png").unwrap();
        let one = freshness_line("brn_1", &b);
        assert!(
            one.starts_with("第二大腦:brn_1 · 資料夾「我的大腦」· 筆記 2 則 · 共 8 位元組 · 最新 "),
            "{one}"
        );
        assert!(
            one.contains("指紋 ") && one.rsplit("指紋 ").next().unwrap().len() == 8,
            "{one}"
        );
        // the same files touched again: the same fingerprint
        std::fs::write(b.join("a.md"), "54321").unwrap();
        let again = freshness_line("brn_1", &b);
        assert_eq!(
            one.rsplit("指紋 ").next(),
            again.rsplit("指紋 ").next(),
            "reason: time_in_print"
        );
        std::fs::write(b.join("AIB-notes/2026-12/n2.md"), "x").unwrap();
        let more = freshness_line("brn_1", &b);
        assert!(
            more.contains("筆記 3 則") && more.rsplit("指紋 ").next() != one.rsplit("指紋 ").next(),
            "{more}"
        );
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(d.path(), b.join("loop")).unwrap();
            assert!(
                freshness_line("brn_1", &b).contains("筆記 3 則"),
                "reason: link_followed"
            );
        }
    }

    #[test]
    fn a_bot_seat_opening_letter_names_seat_persona_project_and_role() {
        let t = opening_text("seat_x", "審稿員", Some("新官網"), Some("reviewer"));
        assert!(
            t.starts_with("aib 開了一個 Claude Duet（bot）席：seat_x"),
            "{t}"
        );
        assert!(
            t.contains("人格：審稿員")
                && t.contains("專案：新官網")
                && t.contains("角色：reviewer"),
            "{t}"
        );
        let t = opening_text("seat_x", "審稿員", None, Some(""));
        assert!(!t.contains("專案") && !t.contains("角色"), "{t}");
        let b = opening_body("q_00000000000000c1", "hi");
        assert!(b.starts_with("[aibd] 開席 q_00000000000000c1"), "{b}");
        let row = bots_row(Some("plugin_off"), &BTreeMap::new());
        assert_eq!(row[0]["id"], BOT_PROVIDER);
        assert_eq!(row[0]["parent"], "claude");
        assert_eq!(row[0]["open"], false);
        assert_eq!(row[0]["reason"], "plugin_off");
        let row = bots_row(None, &BTreeMap::from([("seat_x".to_owned(), 5)]));
        assert_eq!(row[0]["open"], true);
        assert!(row[0].get("reason").is_none());
        assert_eq!(row[0]["woke"]["seat_x"], 5);
        assert!(is_bot("claudebot") && !is_bot("claude"));
    }

    const L1: &str = "q_00000000000000a1";
    const L2: &str = "q_00000000000000a2";
    const L3: &str = "q_00000000000000a3";

    #[test]
    fn settings_refuse_unknown_fields_and_bad_values() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(
            Settings::load(d.path()),
            Ok(None),
            "reason: missing_is_none"
        );
        let w = |v: Value| std::fs::write(d.path().join(SETTINGS_FILE), v.to_string()).unwrap();
        w(json!({"repo": SLUG, "pr": 1, "seat": SEAT}));
        assert_eq!(Settings::load(d.path()).unwrap(), Some(settings(&[])));
        w(json!({"repo": SLUG, "pr": 1, "seat": SEAT, "token": "x"}));
        assert!(
            Settings::load(d.path()).is_err(),
            "reason: unknown_field_taken"
        );
        w(json!({"repo": "nope", "pr": 1, "seat": SEAT}));
        assert!(Settings::load(d.path()).is_err(), "reason: bad_repo_taken");
        w(json!({"repo": SLUG, "pr": 0, "seat": SEAT}));
        assert!(Settings::load(d.path()).is_err(), "reason: pr_zero_taken");
        w(json!({"repo": SLUG, "pr": 1, "seat": "../x"}));
        assert!(Settings::load(d.path()).is_err(), "reason: bad_seat_taken");
        w(json!({"repo": SLUG, "pr": 1, "seat": SEAT, "authors": ["a b"]}));
        assert!(Settings::load(d.path()).is_err(), "reason: bad_login_taken");
    }

    #[test]
    fn open_letters_are_posted_once_each_with_the_token_never_in_the_address() {
        let (_d, store) = ledger();
        put(
            &store,
            L1,
            "queued",
            "第一封\n\n(網頁來信。回覆方法:aib dm ...)",
        );
        put(&store, L2, "delivered", "第二封");
        put(&store, L3, "hold_human", "等人看");
        let wire = Fake::default();
        let mut state = State::default();
        let c = pass(
            &settings(&["owner-login"]),
            &mut state,
            &env(&store, &Store1, &wire),
        )
        .unwrap();
        assert_eq!(c.posted, 2, "reason: posted_count");
        let sent = wire.sent.lock().unwrap().clone();
        let posts: Vec<_> = sent.iter().filter(|(r, _)| r.method == "POST").collect();
        assert_eq!(posts.len(), 2);
        for (r, tok) in &sent {
            assert_eq!(tok, b"tok_test");
            assert!(!r.url.contains("tok_test"), "reason: token_in_url");
            assert!(
                !r.body.as_deref().unwrap_or("").contains("tok_test"),
                "reason: token_in_body"
            );
        }
        let first: Value = serde_json::from_str(posts[0].0.body.as_deref().unwrap()).unwrap();
        let text = first["body"].as_str().unwrap();
        assert!(text.starts_with("[aibd] 信 q_00000000000000a1"), "{text}");
        assert!(
            text.contains("第一封") && !text.contains("網頁來信"),
            "reason: hint_kept {text}"
        );
        assert_eq!(
            posts[0].0.url,
            format!("{API}/repos/{SLUG}/issues/1/comments")
        );
        assert_eq!(item(&store, L1)["status"], "read", "reason: not_taken");
        assert_eq!(
            item(&store, L3)["status"],
            "hold_human",
            "reason: held_letter_touched"
        );
        assert_eq!(state.tally.letters_out, 2);
        // a second pass posts nothing again
        let c = pass(
            &settings(&["owner-login"]),
            &mut state,
            &env(&store, &Store1, &wire),
        )
        .unwrap();
        assert_eq!(c.posted, 0, "reason: posted_twice");
    }

    #[test]
    fn a_duet_comment_naming_a_posted_letter_closes_it_with_the_reply() {
        let (_d, store) = ledger();
        put(&store, L1, "queued", "你好");
        let wire = Fake::default();
        let mut state = State::default();
        pass(
            &settings(&["owner-login"]),
            &mut state,
            &env(&store, &Store1, &wire),
        )
        .unwrap();
        *wire.list.lock().unwrap() = vec![
            comment(5, "owner-login", "[aibd] 信 q_00000000000000a1 ..."),
            comment(6, "owner-login", "隨口說一句"),
            comment(7, "someone-else", "[Duet] q_00000000000000a1 冒名"),
            comment(8, "owner-login", "[Duet] 沒寫是哪一封"),
            comment(9, "owner-login", "[Duet] q_00000000000000ff 不是寄出的信"),
            comment(10, "Owner-Login", "[Duet] q_00000000000000a1:收到,這是回覆"),
        ];
        let c = pass(
            &settings(&["owner-login"]),
            &mut state,
            &env(&store, &Store1, &wire),
        )
        .unwrap();
        assert_eq!((c.replies, c.skipped), (1, 3), "reason: counts {c:?}");
        let it = item(&store, L1);
        assert_eq!(it["status"], "done", "reason: not_closed");
        assert_eq!(it["done_why"], "收到,這是回覆", "reason: reply_text");
        assert_eq!(state.last_comment, 10);
        assert!(state.posted.is_empty(), "reason: closed_kept");
        // the same comments again are read once, from the last one's time on
        let c = pass(
            &settings(&["owner-login"]),
            &mut state,
            &env(&store, &Store1, &wire),
        )
        .unwrap();
        assert_eq!(c, Counts::default(), "reason: read_twice");
        let gets: Vec<_> = wire
            .sent
            .lock()
            .unwrap()
            .iter()
            .filter(|(r, _)| r.method == "GET")
            .map(|(r, _)| r.url.clone())
            .collect();
        assert!(
            gets.last()
                .unwrap()
                .contains("since=2026-12-20T05%3A07%3A08Z"),
            "{gets:?}"
        );
        assert_eq!(state.tally.replies_in, 1);
    }

    #[test]
    fn with_no_login_named_nothing_goes_and_no_reply_counts() {
        let (_d, store) = ledger();
        put(&store, L1, "queued", "x");
        let wire = Fake::default();
        let mut state = State::default();
        assert_eq!(
            pass(&settings(&[]), &mut state, &env(&store, &Store1, &wire)),
            Err(NO_AUTHORS)
        );
        assert!(
            wire.sent.lock().unwrap().is_empty(),
            "reason: sent_without_authors"
        );
        assert_eq!(
            item(&store, L1)["status"],
            "queued",
            "reason: letter_touched"
        );
        assert!(
            !settings(&[]).author_counts("anyone"),
            "reason: empty_list_lets_anyone"
        );
        assert!(settings(&["Owner-Login"]).author_counts("owner-login"));
    }

    #[test]
    fn a_public_mailbox_is_neither_written_nor_read() {
        let (_d, store) = ledger();
        put(&store, L1, "queued", "x");
        let wire = Fake::default();
        *wire.public.lock().unwrap() = true;
        let mut state = State::default();
        let s = settings(&["owner-login"]);
        assert_eq!(
            pass(&s, &mut state, &env(&store, &Store1, &wire)),
            Err(crate::bot::sync::NOT_PRIVATE)
        );
        assert!(
            wire.sent.lock().unwrap().is_empty(),
            "reason: public_repo_used"
        );
        assert_eq!(
            item(&store, L1)["status"],
            "queued",
            "reason: letter_touched"
        );
        assert!(state.posted.is_empty());
        // private again: one look serves PRIVATE_SECS, then it is looked at again
        *wire.public.lock().unwrap() = false;
        let mut e = env(&store, &Store1, &wire);
        pass(&s, &mut state, &e).unwrap();
        pass(&s, &mut state, &e).unwrap();
        assert_eq!(
            *wire.repo_asked.lock().unwrap(),
            2,
            "reason: asked_every_pass"
        );
        e.now += PRIVATE_SECS;
        *wire.public.lock().unwrap() = true;
        assert_eq!(pass(&s, &mut state, &e), Err(crate::bot::sync::NOT_PRIVATE));
        assert_eq!(
            *wire.repo_asked.lock().unwrap(),
            3,
            "reason: not_looked_again"
        );
    }

    #[test]
    fn the_last_stop_is_kept_for_the_page_and_cleared_when_a_pass_goes_through() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(last_stop(d.path()), None);
        keep_stop(d.path(), Some(crate::bot::sync::NOT_PRIVATE));
        assert_eq!(
            last_stop(d.path()).as_deref(),
            Some(crate::bot::sync::NOT_PRIVATE)
        );
        keep_stop(d.path(), None);
        assert_eq!(last_stop(d.path()), None, "reason: stop_not_cleared");
        keep_stop(d.path(), None);
    }

    #[test]
    fn no_token_or_a_refused_post_stops_the_pass_and_is_counted() {
        let (_d, store) = ledger();
        put(&store, L1, "queued", "x");
        let wire = Fake::default();
        let mut state = State::default();
        assert_eq!(
            pass(
                &settings(&["owner-login"]),
                &mut state,
                &env(&store, &NoToken, &wire)
            ),
            Err("no_token")
        );
        assert!(
            wire.sent.lock().unwrap().is_empty(),
            "reason: sent_without_token"
        );
        *wire.post_status.lock().unwrap() = Some(401);
        assert_eq!(
            pass(
                &settings(&["owner-login"]),
                &mut state,
                &env(&store, &Store1, &wire)
            ),
            Err(crate::pr_api::REFUSED)
        );
        assert!(state.posted.is_empty(), "reason: refused_counted_as_posted");
        assert_eq!(state.tally.failed, 1);
    }

    #[test]
    fn a_token_file_is_read_only_when_it_is_plain_and_private() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("tok");
        std::fs::write(&f, b"ghp_abc123\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o644)).unwrap();
            assert!(token_from_file(&f).is_none(), "reason: shared_file_taken");
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        assert_eq!(token_from_file(&f).unwrap().expose(), b"ghp_abc123");
        std::fs::write(&f, b"two words").unwrap();
        assert!(token_from_file(&f).is_none(), "reason: not_a_token_taken");
        assert!(token_from_file(d.path()).is_none(), "reason: folder_taken");
        let mut s = settings(&[]);
        s.token_file = Some(PathBuf::from("relative/tok"));
        assert!(s.check().is_err(), "reason: relative_path_taken");
        s.token_file = Some(f.clone());
        std::fs::write(&f, b"ghp_fromfile").unwrap();
        assert_eq!(token_of(&s, &NoKeychain).unwrap().expose(), b"ghp_fromfile");
        assert!(
            token_of(&settings(&[]), &NoKeychain).is_none(),
            "reason: keychain_invented"
        );
    }

    #[test]
    fn curl_is_the_systems_own_on_each_system() {
        let p = system_curl(|k| (k == "SystemRoot").then(|| r"D:\Win".to_owned()));
        if cfg!(windows) {
            assert_eq!(p, Path::new(r"D:\Win").join("System32").join("curl.exe"));
            let p = system_curl(|k| (k == "SystemRoot").then(|| "rel".to_owned()));
            assert_eq!(
                p,
                Path::new(r"C:\Windows").join("System32").join("curl.exe")
            );
        } else {
            assert_eq!(p, PathBuf::from("/usr/bin/curl"));
        }
    }

    #[test]
    fn replies_and_comments_are_shaped_and_cut() {
        // the footer its writer's tool adds under every comment is not part of the reply
        let footer = "[Duet] q_00000000000000a1 阿彌陀佛\n\n---\n_Generated by [Claude Code](https://claude.ai/code)_\n";
        assert_eq!(
            parse_reply(footer),
            Some((Some("q_00000000000000a1"), "阿彌陀佛"))
        );
        assert_eq!(without_footer("只有一行\n_Generated by x_"), "只有一行");
        assert_eq!(
            without_footer("a\n---\nb"),
            "a\n---\nb",
            "reason: a rule in the reply kept"
        );
        assert_eq!(without_footer("_斜體_"), "_斜體_");
        assert_eq!(
            parse_reply("[Duet] q_00000000000000a1 好"),
            Some((Some(L1), "好"))
        );
        assert_eq!(
            parse_reply("  [Duet]q_00000000000000a1\n\n好\n"),
            Some((Some(L1), "好"))
        );
        assert_eq!(parse_reply("[Duet] 好"), Some((None, "好")));
        assert_eq!(parse_reply("[aibd] 信"), None);
        assert_eq!(parse_reply("Duet 好"), None);
        let long = "字".repeat(REPLY_MAX + 10);
        let r = reply_reason(&long, "https://github.com/a/b/pull/1#issuecomment-2");
        assert_eq!(r.chars().count(), REPLY_MAX, "reason: reply_too_long");
        assert!(r.ends_with("#issuecomment-2)"));
        assert_eq!(reply_reason("短", "u"), "短");
        let body = comment_body(L1, "x\u{7}y", &"a".repeat(COMMENT_TEXT_MAX + 5));
        assert!(body.contains("來自:xy") && body.ends_with("全文在 aib)"));
    }

    #[test]
    fn a_state_for_another_mailbox_starts_afresh_but_keeps_the_tally() {
        let mut st = State {
            mailbox: "old/one#1@d0e7a".into(),
            last_comment: 99,
            tally: Tally {
                letters_out: 3,
                ..Tally::default()
            },
            ..State::default()
        };
        st.posted.insert(L1.into(), 5);
        st.for_mailbox(&settings(&[]));
        assert_eq!(st.last_comment, 0);
        assert!(st.posted.is_empty());
        assert_eq!(st.tally.letters_out, 3);
        assert!(st.mem.unsure, "a new mailbox is read before the first post");
        // what the passes hand on to each other is not in the file
        st.mem = Mem::default();
        let d = tempfile::tempdir().unwrap();
        st.save(d.path()).unwrap();
        assert_eq!(State::load(d.path()).unwrap(), st);
        std::fs::write(d.path().join(STATE_FILE), b"{bad").unwrap();
        assert!(State::load(d.path()).is_err(), "reason: bad_state_taken");
    }
}
