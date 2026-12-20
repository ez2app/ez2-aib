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
    /// GitHub logins whose `[Duet]` comments count; empty = any commenter of the repository.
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
        self.authors.is_empty() || self.authors.iter().any(|a| a.eq_ignore_ascii_case(login))
    }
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
}

impl State {
    /// Missing = a new state; a file that does not read is an error (no pass then, so nothing
    /// is posted twice).
    pub fn load(data_dir: &Path) -> Result<State, String> {
        match std::fs::read(data_dir.join(STATE_FILE)) {
            Ok(b) => serde_json::from_slice(&b).map_err(|e| format!("{STATE_FILE}: {e}")),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(State::default()),
            Err(e) => Err(format!("{STATE_FILE}: {e}")),
        }
    }

    /// Written beside, then renamed over.
    pub fn save(&self, data_dir: &Path) -> Result<(), String> {
        let f = data_dir.join(STATE_FILE);
        let tmp = data_dir.join(format!("{STATE_FILE}.tmp"));
        let text = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &f).map_err(|e| e.to_string())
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
            Some((Some(id), text.trim_end()))
        }
        _ => Some((None, rest.trim_end())),
    }
}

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
    let token = token_of(s, env.secrets).ok_or("no_token")?;
    let mut c = Counts::default();
    let r = send_out(s, state, env, &token, &mut c)
        .and_then(|()| read_in(s, state, env, &token, &mut c));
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
    state.posted.retain(|id, _| open.contains_key(id));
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
        let (status, answer) = env
            .wire
            .send(&comment_request(&s.repo, s.pr, &body), token)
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
        state.tally.letters_out += 1;
        c.posted += 1;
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
        let why = reply_reason(text, &comment_url(&s.repo, s.pr, id));
        let closed = aib_dmq_store::recv::close(
            env.store,
            &ctx(&caller, env),
            &s.seat,
            letter,
            &actor,
            None,
            Some(&why),
        )
        .map_err(|_| "ledger")?;
        if closed.out.get("ok").and_then(Value::as_bool) == Some(true) {
            state.posted.remove(letter);
            state.tally.replies_in += 1;
            c.replies += 1;
        } else {
            state.tally.skipped_in += 1;
            c.skipped += 1;
        }
    }
    Ok(())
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

/// With `<data>/duet-mailbox.json` there at start (macOS, Windows, Linux): run
/// [`pass`] every [`crate::timers::DUET_MAILBOX`] period on its own thread, each time only
/// while the built-in plugin is switched on. Otherwise false, nothing started.
pub fn start(env: impl Fn(&str) -> Option<String>, data_dir: PathBuf) -> bool {
    if !data_dir.join(SETTINGS_FILE).is_file() {
        return false;
    }
    let (secrets, wire) = platform(&env);
    let cfg = crate::bridge_cfg::load(&data_dir);
    let Some(root) = crate::bridge_cfg::queue_root(&cfg, &env) else {
        tracing::warn!("duet mailbox: no mail ledger, off");
        return false;
    };
    let Some(state_root) = root.parent().and_then(Path::parent).map(Path::to_path_buf) else {
        return false;
    };
    let relay_dirs = aib_dmq_store::recv::relay_dirs(&env);
    let spawned = std::thread::Builder::new()
        .name("aibd-duet-mailbox".into())
        .spawn(move || {
            let op = crate::timers::DUET_MAILBOX.begin(None);
            while op.tick() {
                let on = crate::plugins_page::home_now()
                    .is_some_and(|h| crate::plugins_page::builtin_on(&h, PLUGIN));
                if !on {
                    continue;
                }
                let settings = match Settings::load(&data_dir) {
                    Ok(Some(s)) => s,
                    Ok(None) => continue,
                    Err(e) => {
                        tracing::warn!(error = %e, "duet mailbox: settings not read");
                        continue;
                    }
                };
                let mut state = match State::load(&data_dir) {
                    Ok(st) => st,
                    Err(e) => {
                        tracing::warn!(error = %e, "duet mailbox: state not read, nothing sent");
                        continue;
                    }
                };
                let store = aib_dmq_store::Store::new(&state_root, &state_root).without_git();
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
                let e = Env {
                    store: &store,
                    relay_dirs: &relay_dirs,
                    secrets: secrets.as_ref(),
                    wire: wire.as_ref(),
                    now,
                };
                match pass(&settings, &mut state, &e) {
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
    }
    impl Wire for Fake {
        fn send(&self, req: &Request, token: &Token) -> Answer {
            let mut sent = self.sent.lock().unwrap();
            sent.push((req.clone(), token.expose().to_vec()));
            if req.method == "POST" {
                let status = self.post_status.lock().unwrap().unwrap_or(201);
                let id = 1000 + sent.len() as u64;
                return Ok((status, json!({"id": id}).to_string().into_bytes()));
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
        }
    }

    fn comment(id: u64, login: &str, body: &str) -> Value {
        json!({"id": id, "body": body, "user": {"login": login}, "created_at": "2026-12-20T05:07:08Z"})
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
        let c = pass(&settings(&[]), &mut state, &env(&store, &Store1, &wire)).unwrap();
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
        let c = pass(&settings(&[]), &mut state, &env(&store, &Store1, &wire)).unwrap();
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
    fn no_token_or_a_refused_post_stops_the_pass_and_is_counted() {
        let (_d, store) = ledger();
        put(&store, L1, "queued", "x");
        let wire = Fake::default();
        let mut state = State::default();
        assert_eq!(
            pass(&settings(&[]), &mut state, &env(&store, &NoToken, &wire)),
            Err("no_token")
        );
        assert!(
            wire.sent.lock().unwrap().is_empty(),
            "reason: sent_without_token"
        );
        *wire.post_status.lock().unwrap() = Some(401);
        assert_eq!(
            pass(&settings(&[]), &mut state, &env(&store, &Store1, &wire)),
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
        let d = tempfile::tempdir().unwrap();
        st.save(d.path()).unwrap();
        assert_eq!(State::load(d.path()).unwrap(), st);
        std::fs::write(d.path().join(STATE_FILE), b"{bad").unwrap();
        assert!(State::load(d.path()).is_err(), "reason: bad_state_taken");
    }
}
