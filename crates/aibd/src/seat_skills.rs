//! A claude seat's own slash commands and skills, for the page's 「/」 (Andy 12-15 18:1x via
//! 9ad07; DESIGN-seat-skills-18992-1215; FACTS-claude-initialize-commands-18992-1215): when a
//! claude seat's stream-json session starts, aibd writes one `control_request` `initialize` to
//! it, before anything else; its `control_response` is read here and never kept as output (nor
//! heard as the seat's own words); the seat's first text waits for it at most
//! [`crate::timers::SEAT_SKILLS_WAIT`] and is written then all the same.
//!
//! - What is kept: each command's name, description, argument hint, aliases, and whether claude
//!   says it is its own (`builtin`) or not (`custom`: a user's or a project's, not told apart:
//!   claude does not say which). Names aibd's page leaves out: claude's internal ones (`__…`)
//!   and the ones a pipe does not run ([`TERMINAL_ONLY`]); and the ones aibd refuses to type
//!   ([`REFUSED`]).
//! - Who reads it: the page only ([`LIST`], a page act); never a seat's token (a description
//!   may name a project's path).
//! - The person's choice is typed to the seat as it is (`/name args`), through the usual input.

use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::Instant;

/// The page act that reads a seat's list: `seat_skills {seat_id}`.
pub const LIST: &str = "seat_skills";
/// The id of aibd's own request (a response with another id is not aibd's).
pub const REQUEST_ID: &str = "aibd_skills_1";
/// The commands a pipe answers 「not available」 to (r46, FACTS-claude-commands-act-18992-1218,
/// measured through stream-json one by one on claude 2.1.351: `/focus` "isn't available here
/// yet", `/fast` "unavailable … not available in the Agent SDK"). claude's own
/// `terminal_slash_commands` (doctor, color, focus, reload-plugins) is not what the pipe does:
/// doctor expands to the model, color and reload-plugins run, so those are listed (9ad07 12-15
/// table redone by measurement).
pub const TERMINAL_ONLY: [&str; 2] = ["focus", "fast"];
/// The commands aibd never types to a seat (r46, 9ad07 on FACTS-claude-commands-act §5):
/// `/heapdump` writes a heap snapshot and a diagnostics file of hundreds of MB onto the seat's
/// HOME desktop. Not listed, and refused when typed ([`refused_slash`]). This keeps a press in
/// AIB from running it by mistake; it is not a defense line (afb95 REVIEW-r46-gems-slash-reset
/// N3): the person typing in a terminal of their own still runs it.
pub const REFUSED: [&str; 1] = ["heapdump"];
/// The plugin name aibd's own skills come under (`--plugin-dir`, [`crate::seat_plugins`];
/// FACTS-claude-initialize-commands: a plugin's skills are named `<plugin>:<name>`). Only the
/// names in its table ([`crate::seat_plugins::aib_names`]) are said `aib`; a name that only
/// looks like one is `custom`.
pub const AIB_PLUGIN: &str = "aib";

/// Where a command comes from (9ad07 12-15, the page's 「AIB」 group): claude's own
/// (`builtin: true`), aibd's own plugin's, or anything else (a user's, a project's).
pub fn origin(name: &str, builtin: bool, aib: &[String]) -> &'static str {
    if builtin {
        "claude"
    } else if name.starts_with(AIB_PLUGIN) && aib.iter().any(|a| a == name) {
        "aib"
    } else {
        "custom"
    }
}

/// Most commands kept for a seat.
pub const MAX_COMMANDS: usize = 300;
/// Most characters of a description or hint kept.
pub const MAX_TEXT: usize = 300;

/// Is `argv` a claude seat aibd speaks stream-json to (the only kind asked)?
pub fn asks(argv: &[String]) -> bool {
    // claude's own launcher may be a versioned file (`…/claude/versions/2.1.347`): its path
    // names claude, not always its file
    let claude = argv
        .first()
        .is_some_and(|p| p.to_ascii_lowercase().contains("claude"));
    let stream = argv
        .windows(2)
        .any(|w| w[0] == "--input-format" && w[1] == "stream-json");
    claude && stream
}

/// The one line written first to such a seat.
pub fn request_line() -> Vec<u8> {
    let mut l = json!({"type": "control_request", "request_id": REQUEST_ID,
        "request": {"subtype": "initialize"}})
    .to_string()
    .into_bytes();
    l.push(b'\n');
    l
}

/// One session's wait for its answer.
#[derive(Default)]
pub struct Asked {
    /// Bumped once the answer came (the first text's wait wakes on it).
    answered: (Mutex<u64>, Condvar),
    /// The account the seat was opened on (r46 afb95 M1): its answer's list is that account's,
    /// whatever the book says when the answer comes.
    by: Option<String>,
}

impl Asked {
    fn answered(&self) -> bool {
        *self.answered.0.lock().unwrap_or_else(|e| e.into_inner()) > 0
    }

    /// Wait for the answer, at most [`crate::timers::SEAT_SKILLS_WAIT`] from `since` (the
    /// session's start): a seat that never answers keeps no text waiting longer.
    pub fn wait(&self, since: Instant) {
        let op = crate::timers::SEAT_SKILLS_WAIT
            .begin(Some(since + crate::timers::SEAT_SKILLS_WAIT.max_lifetime));
        let mut seen = 0u64;
        while !self.answered() {
            if !op.tick_or_wake(&self.answered.0, &self.answered.1, &mut seen) {
                return;
            }
        }
    }

    fn tell(&self) {
        let (m, cv) = &self.answered;
        *m.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        cv.notify_all();
    }
}

fn asked() -> &'static Mutex<HashMap<String, Arc<Asked>>> {
    static A: OnceLock<Mutex<HashMap<String, Arc<Asked>>>> = OnceLock::new();
    A.get_or_init(Default::default)
}

/// Session `session` was asked: its first text waits on what is returned.
pub fn begin(session: &str, by: Option<String>) -> Arc<Asked> {
    let a = Arc::new(Asked {
        by,
        ..Asked::default()
    });
    asked()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(session.to_owned(), a.clone());
    a
}

/// The account `session`'s seat was opened on, as kept when aibd asked it (afb95 M1).
fn opened_on(session: &str) -> Option<String> {
    asked()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(session)
        .and_then(|a| a.by.clone())
}

/// Each seat's list by seat: `(when, the session that said it, commands)` (afb95 N3: the page
/// tells which opening of the seat it is from).
type Kept = BTreeMap<String, (String, String, Vec<Value>)>;

/// Each seat's list: `(when, session, commands)`.
fn kept() -> &'static Mutex<Kept> {
    static K: OnceLock<Mutex<Kept>> = OnceLock::new();
    K.get_or_init(Default::default)
}

/// A stdout line of `session`: `true` when it is the answer to aibd's own request (then it is
/// read here and must not be kept or heard). Only a line that starts as one is parsed.
pub fn heard(session: &str, raw: &[u8]) -> bool {
    if raw.first() != Some(&b'{') || !raw.windows(16).any(|w| w == b"control_response") {
        return false;
    }
    let Ok(v) = serde_json::from_slice::<Value>(raw) else {
        return false;
    };
    // DESIGN-model-live r1: the answer to aibd's own set_model is read here too, never kept
    if crate::model_live::heard(&v) {
        return true;
    }
    let Some(list) = commands_of(&v) else {
        return false;
    };
    // the models the session said it takes, and what its default runs (DESIGN-model-live §2/§3)
    let models = models_of(&v);
    // 9ad07 pv8 (FACTS-pv8-real-model-list r3 (d)1): a row the filter leaves out is said, not
    // silent (its name only)
    crate::model_seen::rows_left_out("claude", &models_left_out(&v));
    if let Some(d) = models
        .iter()
        .find(|m| m["value"] == "default")
        .and_then(|m| m["resolvedModel"].as_str())
    {
        crate::model_seen::default_from_list("claude", d);
    }
    // r46 (9ad07 12-18): every name the list gives, with what it runs, so each row of the page's
    // catalogue shows its number as soon as one claude seat has started; the seat's account
    // with it (afb95 H2), and only from a logged-in answer (H4)
    let by = opened_on(session);
    crate::model_seen::list_from(
        "claude",
        by.as_deref(),
        login_of(&v),
        &listed_of(&models),
        &account_keys(&v),
    );
    let waiting = asked()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(session);
    if let Some(seat) = crate::usage::board().seat_of(session) {
        models_kept()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(seat.clone(), models);
        kept().lock().unwrap_or_else(|e| e.into_inner()).insert(
            seat,
            (crate::sessions::now_rfc3339(), session.to_owned(), list),
        );
    }
    if let Some(a) = waiting {
        a.tell();
    }
    true
}

/// Each seat's models as its session's `initialize` said them.
fn models_kept() -> &'static Mutex<BTreeMap<String, Vec<Value>>> {
    static M: OnceLock<Mutex<BTreeMap<String, Vec<Value>>>> = OnceLock::new();
    M.get_or_init(Default::default)
}

/// The models `seat`'s session said it takes (empty: not said).
pub fn models_of_seat(seat: &str) -> Vec<Value> {
    models_kept()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(seat)
        .cloned()
        .unwrap_or_default()
}

/// aibd's own `initialize` was answered with success by a logged-in program (afb95 H4): a
/// success answer whose `account` is an object that [`logged_in`] reads as logged in; else why
/// not: `error_answer` (not success), `no_account` (no account object) or [`logged_in`]'s why.
pub fn login_of(v: &Value) -> Result<(), &'static str> {
    let r = v.get("response");
    if r.and_then(|r| r.get("subtype")).and_then(Value::as_str) != Some("success") {
        return Err("error_answer");
    }
    match r
        .and_then(|r| r.pointer("/response/account"))
        .and_then(Value::as_object)
    {
        Some(account) => logged_in(account),
        None => Err("no_account"),
    }
}

/// Fields of a logged-in `account` that name it when `tokenSource` is absent ([`logged_in`];
/// afb95 REVIEW-H4-login-shape-pv8 C1: never `apiProvider`, which a logged-out one gives too).
const LOGIN_FIELDS: [&str; 4] = ["subscriptionType", "email", "apiKeySource", "organization"];

/// A [`LOGIN_FIELDS`] value that names the account (afb95 C1): a word, not empty, not `none`.
/// Only tested: never kept, journalled or traced (C2).
fn present(v: Option<&Value>) -> bool {
    v.and_then(Value::as_str)
        .is_some_and(|w| !w.is_empty() && w != "none")
}

/// The one place the logged-in shape of claude's `account` is read (18992 FACTS-pv8-real-model-
/// list 12-18: real logged-in seats of claude 2.1.351 gave no `tokenSource` string, all 11
/// refused). `tokenSource` `none` is logged out and wins (measured, fake key: `{"tokenSource":
/// "none", "apiProvider": "firstParty"}`); another word is logged in; `""` or not a string,
/// never guessed. Absent: logged in only when a [`LOGIN_FIELDS`] field is [`present`];
/// `apiProvider` never counts. Only a fixed word comes out, never a value of the account.
fn logged_in(account: &serde_json::Map<String, Value>) -> Result<(), &'static str> {
    match account.get("tokenSource") {
        Some(Value::String(t)) if t == "none" => Err("not_logged_in"),
        Some(Value::String(t)) if !t.is_empty() => Ok(()),
        Some(Value::String(_)) => Err("no_token_source"),
        Some(_) => Err("no_token_source"),
        None => {
            let named = LOGIN_FIELDS.iter().any(|f| present(account.get(*f)));
            if named {
                Ok(())
            } else {
                Err("no_token_source")
            }
        }
    }
}

/// The account field names a refused list may say were there (afb95 REVIEW-H4-login-shape-pv8
/// C3, 9ad07 12-18): this fixed list only, in this order.
const ACCOUNT_KEYS: [&str; 6] = [
    "tokenSource",
    "apiKeySource",
    "apiProvider",
    "subscriptionType",
    "email",
    "organization",
];

/// Which [`ACCOUNT_KEYS`] the answer's `account` has: names only, never a value, never a
/// name off the list (empty: no account object).
pub fn account_keys(v: &Value) -> Vec<&'static str> {
    let Some(account) = v
        .pointer("/response/response/account")
        .and_then(Value::as_object)
    else {
        return Vec::new();
    };
    ACCOUNT_KEYS
        .iter()
        .filter(|k| account.contains_key(**k))
        .copied()
        .collect()
}

/// The `(value, resolvedModel)` pairs of [`models_of`]'s rows (both already checked there).
pub fn listed_of(models: &[Value]) -> Vec<(String, String)> {
    models
        .iter()
        .filter_map(|m| {
            Some((
                m["value"].as_str()?.to_owned(),
                m["resolvedModel"].as_str()?.to_owned(),
            ))
        })
        .collect()
}

/// The models of aibd's own `initialize` answer: `{value, resolvedModel, displayName,
/// description}` each as said (afb95 N2: a description and its prices are passed through,
/// never read), plain values only, at most 20.
pub fn models_of(v: &Value) -> Vec<Value> {
    let Some(list) = v
        .pointer("/response/response/models")
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    list.iter()
        .filter(|m| model_row_ok(m))
        .take(MAX_MODELS)
        .map(|m| {
            json!({
                "value": m["value"],
                "resolvedModel": m["resolvedModel"],
                "displayName": text(m.get("displayName")),
                "description": text(m.get("description")),
            })
        })
        .collect()
}

/// Most rows of one answer's `models` kept ([`models_of`]).
const MAX_MODELS: usize = 20;

/// A row of the answer's `models` that [`models_of`] keeps: a plain `value` and a model-shaped
/// `resolvedModel`.
fn model_row_ok(m: &Value) -> bool {
    m["value"].as_str().is_some_and(crate::model_live::value_ok)
        && m["resolvedModel"]
            .as_str()
            .is_some_and(aib_seatopen::model_shape)
}

/// The `value`s (as said; "" when not a string) of the answer's `models` rows [`models_of`]
/// leaves out: of another shape, or past [`MAX_MODELS`] (9ad07 pv8: never silent). Only
/// [`crate::model_seen::rows_left_out`] reads them, and journals an alias name or "".
pub fn models_left_out(v: &Value) -> Vec<String> {
    let Some(list) = v
        .pointer("/response/response/models")
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    let mut kept = 0;
    let mut out = Vec::new();
    for m in list {
        if model_row_ok(m) && kept < MAX_MODELS {
            kept += 1;
        } else {
            out.push(m["value"].as_str().unwrap_or_default().to_owned());
        }
    }
    out
}

/// The commands of a `control_response` to aibd's own request; `None` for any other line.
pub fn commands_of(v: &Value) -> Option<Vec<Value>> {
    if v.get("type").and_then(Value::as_str) != Some("control_response") {
        return None;
    }
    let r = v.get("response")?;
    if r.get("request_id").and_then(Value::as_str) != Some(REQUEST_ID) {
        return None;
    }
    let cmds = r
        .get("response")
        .and_then(|x| x.get("commands"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    Some(cmds.iter().filter_map(shown).take(MAX_COMMANDS).collect())
}

fn text(v: Option<&Value>) -> Option<String> {
    let s = v?.as_str()?.trim();
    (!s.is_empty()).then(|| s.chars().take(MAX_TEXT).collect())
}

/// The name of a [`REFUSED`] command when `text` is one typed as a command (`/name`, alone or
/// with words after a space), `None` for any other text: a word inside a sentence, a longer
/// name, no slash. Letters in any case (afb95 N1: the page compares in lower case, and
/// whether claude does is not measured, so aibd refuses `/HeapDump` as well).
pub fn refused_slash(text: &str) -> Option<&'static str> {
    let cmd = text.trim_start().strip_prefix('/')?;
    let name = cmd.split(char::is_whitespace).next().unwrap_or("");
    REFUSED
        .iter()
        .find(|r| r.eq_ignore_ascii_case(name))
        .copied()
}

/// What the page is given of one command; `None` for one it does not list.
fn shown(c: &Value) -> Option<Value> {
    let name = c.get("name")?.as_str()?;
    let ok = !name.is_empty()
        && name.len() <= 64
        && !name.starts_with("__")
        && !TERMINAL_ONLY.contains(&name)
        && !REFUSED.contains(&name)
        && name
            .chars()
            .all(|ch| ch.is_alphanumeric() || matches!(ch, '-' | '_' | ':' | '.'));
    if !ok {
        return None;
    }
    let aliases: Vec<&str> = c
        .get("aliases")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).take(8).collect())
        .unwrap_or_default();
    let builtin = c.get("builtin").and_then(Value::as_bool) == Some(true);
    Some(json!({
        "name": name,
        "desc": text(c.get("description")),
        "hint": text(c.get("argumentHint")),
        "aliases": aliases,
        "kind": if builtin { "builtin" } else { "custom" },
        "origin": origin(name, builtin, crate::seat_plugins::aib_names()),
    }))
}

/// `seat_skills {seat_id}` for the page: `{seat_id, skills, at, session}` (`session`: the one that
/// said them, so a list from an earlier opening is told); `skills: null` with `why`
/// when the seat has not said them (not a claude seat, not started since, or no answer).
pub fn list_body(body: &Value) -> Value {
    let Some(seat) = body.get("seat_id").and_then(Value::as_str) else {
        return json!({"code": "bad_seat_skills"});
    };
    match kept().lock().unwrap_or_else(|e| e.into_inner()).get(seat) {
        Some((at, session, list)) => {
            json!({"seat_id": seat, "skills": list, "at": at, "session": session,
                "models": models_of_seat(seat),
                "current": crate::usage::board().seat_models().get(seat)})
        }
        None => json!({"seat_id": seat, "skills": null, "why": "not_said"}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// afb95 H4 as read from a real login (FACTS-pv8-real-model-list-18992-1218): an answer
    /// with no `tokenSource` but its account named is logged in; `none` wins over any field; an
    /// error answer, no account object, an empty or odd source, or only `apiProvider`, never.
    #[test]
    fn a_login_is_read_from_the_answers_account_and_a_logged_out_one_never_passes() {
        let with = |account: Value, sub: &str| {
            json!({"type": "control_response", "response": {"subtype": sub, "request_id": "x",
                "response": {"account": account}}})
        };
        for (account, what) in [
            (
                json!({"subscriptionType": "max", "apiProvider": "firstParty"}),
                "real_shape",
            ),
            (json!({"email": "x"}), "email_only"),
            (json!({"organization": "x"}), "organization_only"),
            (json!({"apiKeySource": "x"}), "key_source_only"),
            (json!({"tokenSource": "oauth"}), "old_shape"),
        ] {
            assert_eq!(
                login_of(&with(account, "success")),
                Ok(()),
                "reason: login_not_taken {what}"
            );
        }
        for (v, why) in [
            (
                with(
                    json!({"tokenSource": "none", "apiProvider": "firstParty"}),
                    "success",
                ),
                "not_logged_in",
            ),
            (
                with(
                    json!({"tokenSource": "none", "subscriptionType": "max"}),
                    "success",
                ),
                "not_logged_in",
            ),
            (
                with(json!({"tokenSource": "", "email": "x"}), "success"),
                "no_token_source",
            ),
            (
                with(json!({"tokenSource": null, "email": "x"}), "success"),
                "no_token_source",
            ),
            (
                with(json!({"apiProvider": "firstParty"}), "success"),
                "no_token_source",
            ),
            (
                with(json!({"subscriptionType": "", "email": 7}), "success"),
                "no_token_source",
            ),
            (
                with(
                    json!({"apiKeySource": "none", "subscriptionType": "none"}),
                    "success",
                ),
                "no_token_source",
            ),
            (
                with(json!({"tokenSource": 7, "email": "x"}), "success"),
                "no_token_source",
            ),
            (with(json!("max"), "success"), "no_account"),
            (
                json!({"type": "control_response", "response": {"subtype": "success",
                "request_id": "x", "response": {}}}),
                "no_account",
            ),
            (
                with(json!({"subscriptionType": "max"}), "error"),
                "error_answer",
            ),
        ] {
            assert_eq!(login_of(&v), Err(why), "reason: logged_out_taken {why}");
        }
    }

    fn answer(id: &str) -> Value {
        json!({"type": "control_response", "response": {"subtype": "success",
        "request_id": id, "response": {"account": {"email": "never-read"}, "commands": [
            {"name": "compact", "description": "Free up context", "argumentHint": "<x>",
             "aliases": [], "builtin": true},
            {"name": "clear", "description": "Start a new session", "aliases": ["reset", "new"],
             "builtin": true},
            {"name": "probe-skill", "description": "a user's skill"},
            {"name": "__remote-workflow", "description": "internal", "builtin": true},
            {"name": "doctor", "description": "terminal", "builtin": true},
            {"name": "focus", "description": "terminal", "builtin": true},
            {"name": "heapdump", "description": "dump", "builtin": true},
            {"name": "bad name;rm", "description": "x"}
        ]}}})
    }

    /// FACTS-claude-initialize-commands: what claude 2.1.347 answered; aibd's own request only,
    /// claude's own told apart from the others, the internal and terminal ones left out, the
    /// account never kept.
    #[test]
    fn a_seats_skills_are_read_from_aibds_own_request_only() {
        let got = commands_of(&answer(REQUEST_ID)).expect("reason: answer_not_read");
        let names: Vec<&str> = got.iter().filter_map(|c| c["name"].as_str()).collect();
        assert_eq!(
            names,
            ["compact", "clear", "probe-skill", "doctor"],
            "reason: listed_wrong"
        );
        assert_eq!(got[0]["kind"], "builtin");
        assert_eq!(got[2]["kind"], "custom", "reason: custom_said_builtin");
        assert_eq!(got[0]["origin"], "claude");
        assert_eq!(got[2]["origin"], "custom");
        // aib: only a name of aibd's own plugin, never one that only looks like it, never a
        // builtin; today aibd gives none
        let ours = ["aib:aib-handoff".to_owned()];
        assert_eq!(
            origin("aib:aib-handoff", false, &ours),
            "aib",
            "reason: aib_not_said"
        );
        assert_eq!(
            origin("aib:made-up", false, &ours),
            "custom",
            "reason: look_alike_said_aib"
        );
        assert_eq!(origin("aib:aib-handoff", true, &ours), "claude");
        // aibd's own table: its names are said aib, a look-alike not
        assert_eq!(
            origin("aib:aib-handoff", false, crate::seat_plugins::aib_names()),
            "aib",
            "reason: bundled_not_said_aib"
        );
        assert_eq!(
            origin("aib:aib-made-up", false, crate::seat_plugins::aib_names()),
            "custom"
        );
        assert_eq!(got[1]["aliases"], json!(["reset", "new"]));
        assert_eq!(got[0]["hint"], "<x>");
        assert!(
            !serde_json::to_string(&got).unwrap().contains("never-read"),
            "reason: account_kept"
        );
        assert_eq!(
            commands_of(&answer("someone_else")),
            None,
            "reason: another_request_read"
        );
        assert_eq!(
            commands_of(&json!({"type": "result", "response": {"request_id": REQUEST_ID}})),
            None
        );
        // a claude seat in stream-json is asked; any other program, or claude another way, not
        let a = |v: &[&str]| asks(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert!(a(&["/x/claude", "-p", "--input-format", "stream-json"]));
        assert!(a(&[
            "/h/.local/share/claude/versions/2.1.347",
            "-p",
            "--input-format",
            "stream-json"
        ]));
        assert!(
            !a(&["/x/codex", "--input-format", "stream-json"]),
            "reason: codex_asked"
        );
        assert!(!a(&["/x/claude", "-p"]), "reason: not_stream_asked");
        let l = request_line();
        assert!(l.ends_with(b"\n"));
        let v: Value = serde_json::from_slice(&l).unwrap();
        assert_eq!(v["request"]["subtype"], "initialize");
        assert_eq!(v["request_id"], REQUEST_ID);
    }

    /// afb95 REVIEW-r46-modelrows-acct R3 (M1): the list an answer gives is the account's the
    /// seat was opened on, as kept when aibd asked, never what the book says when it comes (a
    /// session not asked has none); and the answer is written to that one.
    #[test]
    fn an_answer_is_the_list_of_the_account_the_seat_was_opened_on() {
        crate::usage::board().bind("s_skills_by1", Some("seat_skills_by1"));
        let _asked = begin("s_skills_by1", Some("claude:ab12".to_owned()));
        assert_eq!(
            opened_on("s_skills_by1").as_deref(),
            Some("claude:ab12"),
            "reason: list_to_the_books_account"
        );
        assert_eq!(
            opened_on("s_skills_by_none"),
            None,
            "reason: list_to_the_books_account"
        );
        let src = include_str!("seat_skills.rs").replace("\r\n", "\n");
        assert!(
            src.contains(concat!(
                "    let by = opened_on",
                "(session);\n",
                "    crate::model_seen::list_from(\n        \"claude\",\n        by.as_deref(),\n"
            )),
            "reason: list_to_the_books_account"
        );
    }

    /// r46 (9ad07 on FACTS-claude-commands-act §5): `/heapdump` is never listed and never typed;
    /// only the command itself, not the word in a sentence or a longer name; the input refuses
    /// it before anything is written.
    #[test]
    fn heapdump_is_not_listed_and_not_typed() {
        for t in [
            "/heapdump",
            "  /heapdump",
            "/heapdump now",
            "/heapdump\tx",
            "/HEAPDUMP",
            "/HeapDump x",
        ] {
            assert_eq!(
                refused_slash(t),
                Some("heapdump"),
                "reason: heapdump_typed {t:?}"
            );
        }
        for t in [
            "/heapdumpx",
            "/heap",
            "heapdump",
            "please /heapdump",
            "/clear",
            "/",
            "",
            "/ heapdump",
        ] {
            assert_eq!(refused_slash(t), None, "reason: other_text_refused {t:?}");
        }
        let got = commands_of(&answer(REQUEST_ID)).unwrap();
        assert!(
            !got.iter().any(|c| c["name"] == "heapdump"),
            "reason: heapdump_listed"
        );
        let src = include_str!("seat_input.rs").replace("\r\n", "\n");
        assert!(
            src.contains(concat!(
                "    if let Some(n) = crate::seat_skills::refused_",
                "slash(text) {\n"
            )),
            "reason: heapdump_typed"
        );
    }

    /// The answer is never kept as output nor heard as the seat's words; the first text waits
    /// for it at most the timer's end, and no longer once it came.
    #[test]
    fn the_answer_is_not_output_and_the_first_text_waits_for_it_only_so_long() {
        let line = answer(REQUEST_ID).to_string();
        let w = begin("s_skills_t1", None);
        crate::usage::board().bind("s_skills_t1", Some("seat_skills_t1"));
        assert!(
            heard("s_skills_t1", line.as_bytes()),
            "reason: answer_kept_as_output"
        );
        let t = Instant::now();
        w.wait(t);
        assert!(
            t.elapsed() < std::time::Duration::from_secs(1),
            "reason: waited_after_answer"
        );
        let b = list_body(&json!({"seat_id": "seat_skills_t1"}));
        assert_eq!(
            b["skills"][0]["name"], "compact",
            "reason: not_kept_for_seat"
        );
        // afb95 N3: which opening of the seat said them
        assert_eq!(b["session"], "s_skills_t1", "reason: session_not_said");
        assert_eq!(
            list_body(&json!({"seat_id": "seat_none"}))["why"],
            "not_said"
        );
        assert!(!heard("s_skills_t1", br#"{"type":"assistant"}"#));
        // no answer: the wait ends at the timer's end, measured from the start
        let lone = begin("s_skills_t2", None);
        let past = Instant::now() - crate::timers::SEAT_SKILLS_WAIT.max_lifetime;
        let t = Instant::now();
        lone.wait(past);
        assert!(
            t.elapsed() < std::time::Duration::from_secs(1),
            "reason: waits_past_its_end"
        );
        // the session reader drops the answer before anything keeps or hears it
        let out = include_str!("session_output.rs");
        let at = out.find("fn line(&self").unwrap();
        let body = &out[at..at + out[at..].find("\n    }\n").unwrap()];
        let drop_at = body
            .find("if stream == \"stdout\" && crate::seat_skills::heard(&self.session, without_eol(raw)) {\n            return;")
            .expect("reason: answer_kept_as_output");
        assert!(drop_at < body.find("crate::usage::board().observe(").unwrap());
        // the page reads it; a seat's token never gets to the page acts
        let input = include_str!("seat_input.rs");
        assert!(input.contains("        Some(crate::seat_skills::LIST) => {"));
        assert!(input.contains("    crate::seat_skills::LIST,\n"));
    }

    /// afb95 REVIEW-seat-skills-3e013bea95 ②: a preview token reads no seat's skills: the act
    /// gate refuses a preview every act but the style's state, before the page acts are matched.
    #[test]
    fn a_preview_reads_no_seats_skills() {
        let input = include_str!("seat_input.rs").replace("\r\n", "\n");
        let gate = input
            .find(concat!(
                "    if page.preview && kind.as_deref() != Some(crate::web_custom::",
                "STATE) {\n        return refuse(\n            StatusCode::FORBIDDEN,\n            \"preview_read_only\","
            ))
            .expect("reason: preview_reads_skills");
        let arm = input
            .find(concat!("        Some(crate::seat_skills::", "LIST) => {"))
            .unwrap();
        assert!(gate < arm, "reason: preview_reads_skills");
        assert_ne!(super::LIST, crate::web_custom::STATE);
    }
}
