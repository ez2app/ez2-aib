//! act `session_policy_add`「補登新找到的 AI」(DESIGN-session-policy-add-08de5-1128 r1; 3e53b
//! PRE-READ-session-policy-add-3e53b-1128 0/0/1/3): a session policy file that is already there
//! gets the programs a fresh look finds and it does not name yet, appended at the end of its
//! `programs`. Nothing already in the file changes: every program, the env, any other key, the
//! bytes themselves except at the one insertion point.
//!
//! - Why: W-10 `session_policy_init` never replaces a file (r3), so a computer set up before
//!   grok / agy / copilot joined could never open them without the file deleted by hand.
//! - The request is `type`, and `ticket` on the resend (as init). The owner approves the old
//!   file's sha256 and the whole merged text together (A); a file that changed in between is not
//!   written (`policy_changed`). The window lists each program added, with its signer (a Team
//!   ID on macOS, a company name on Windows) or 「只認
//!   位置」, and says the ones there stay as they are (B).
//! - Two checks before any window (L1): the merged text parses as aibd's policy, and with the
//!   added programs taken off again it is the old file's value, the old bytes being the merged
//!   text's prefix and suffix around the insertion; either failing is `policy_merge_failed`.
//! - The write: a temporary file beside it, synced, renamed over, the folder synced (N1); read
//!   back it must be the approved text and load as aibd loads it at start, else the old bytes go
//!   back the same way and the policy in force stays the old one.
//! - A name already in the file is never changed, even when this look finds it elsewhere (N2),
//!   but for one case, in this same window and approval: an entry whose program is not the
//!   version AIB starts that brand at, when a fixed folder holds the measured one, has its
//!   `path` changed to it, listed old → new ([`crate::session_policy_swap`]; Andy's n=60 try
//!   11-29, 3e53b 04:51).
//!
//! Same-user file, as init: the owner check stops the AI on the page from pressing the button,
//! not a local program from editing the file.

use crate::allowlist::{self, SessionPolicy};
use crate::api::AppState;
use crate::session_policy_setup::{
    look_all, placed_verified, policy_path, policy_text, search_dirs, showing, writes_here,
    writing, Look, Step,
};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// The page act.
pub const KIND: &str = "session_policy_add";
/// The owner-check operation.
pub const OP: &str = "session_policy.add";

/// Why nothing was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddRefused {
    /// No file: the page uses `session_policy_init`.
    Missing,
    /// A file aibd does not load: never mended here.
    Invalid,
    /// Every program found is in the file already: no window, the page hides the button.
    NothingNew,
    /// The merged text failed a check (L1).
    MergeFailed,
    /// The file is not the one the owner approved.
    Changed,
    WriteFailed,
    /// This computer's policy is written by `aibd ctl policy init`.
    NotHere,
}

impl AddRefused {
    pub fn code(self) -> &'static str {
        match self {
            AddRefused::Missing => "policy_missing",
            AddRefused::Invalid => "policy_invalid",
            AddRefused::NothingNew => "policy_nothing_new",
            AddRefused::MergeFailed => "policy_merge_failed",
            AddRefused::Changed => "policy_changed",
            AddRefused::WriteFailed => "policy_write_failed",
            AddRefused::NotHere => "policy_not_here",
        }
    }
    fn status(self) -> StatusCode {
        match self {
            AddRefused::MergeFailed | AddRefused::WriteFailed => StatusCode::INTERNAL_SERVER_ERROR,
            _ => StatusCode::CONFLICT,
        }
    }
    fn message(self) -> &'static str {
        match self {
            AddRefused::Missing => "no session policy file yet; set it up first",
            AddRefused::Invalid => "the session policy file is not one aibd loads; nothing changed",
            AddRefused::NothingNew => "every program found is in the policy already",
            AddRefused::MergeFailed => "the programs could not be added safely; nothing changed",
            AddRefused::Changed => "the policy file changed; nothing written",
            AddRefused::WriteFailed => {
                "the policy could not be written and read back; the old one stays"
            }
            AddRefused::NotHere => "this computer's policy is written by `aibd ctl policy init`",
        }
    }
}

fn refused(r: AddRefused) -> Response {
    (
        r.status(),
        Json(
            json!({"code": r.code(), "reason": r.code(), "message": r.message(),
                    "request_id": crate::guard::request_id()}),
        ),
    )
        .into_response()
}

/// Where the root object's `programs` array of `text` closes: the byte index of its `]`, and
/// whether it holds anything. Strings (and their escapes) are skipped; only a key of the root
/// object counts. `None` when there is no such array.
pub fn programs_end(text: &str) -> Option<(usize, bool)> {
    let b = text.as_bytes();
    let mut i = 0;
    let mut depth = 0usize;
    // the end of a string starting at `b[at] == '"'`: the index after its closing quote
    let string_end = |at: usize| -> Option<usize> {
        let mut j = at + 1;
        while j < b.len() {
            match b[j] {
                b'\\' => j += 2,
                b'"' => return Some(j + 1),
                _ => j += 1,
            }
        }
        None
    };
    let skip_ws = |mut j: usize| {
        while j < b.len() && b[j].is_ascii_whitespace() {
            j += 1;
        }
        j
    };
    while i < b.len() {
        match b[i] {
            b'"' => {
                let end = string_end(i)?;
                let after = skip_ws(end);
                if depth == 1 && b.get(after) == Some(&b':') && &text[i..end] == "\"programs\"" {
                    let open = skip_ws(after + 1);
                    if b.get(open) != Some(&b'[') {
                        return None;
                    }
                    // the matching `]`, strings skipped
                    let mut d = 0usize;
                    let mut j = open;
                    let mut has = false;
                    while j < b.len() {
                        match b[j] {
                            b'"' => {
                                has = true;
                                j = string_end(j)?;
                                continue;
                            }
                            b'[' | b'{' => d += 1,
                            b']' | b'}' => {
                                d -= 1;
                                if d == 0 {
                                    return Some((j, has));
                                }
                            }
                            c if !c.is_ascii_whitespace() && j != open => has = true,
                            _ => {}
                        }
                        j += 1;
                    }
                    return None;
                }
                i = end;
                continue;
            }
            b'{' | b'[' => depth += 1,
            b'}' | b']' => depth = depth.checked_sub(1)?,
            _ => {}
        }
        i += 1;
    }
    None
}

/// The file's text with `found` (a [`policy_text`]) added: the programs whose name the file
/// does not have, appended at the end of its `programs`, in the found order. `Ok(None)` when
/// there is none. Checked (L1) before it is returned.
pub fn merged(old: &str, found: &str) -> Result<Option<(String, Vec<Value>)>, AddRefused> {
    let old_v: Value = serde_json::from_str(old).map_err(|_| AddRefused::Invalid)?;
    let names: Vec<&str> = old_v["programs"]
        .as_array()
        .ok_or(AddRefused::Invalid)?
        .iter()
        .filter_map(|p| p["name"].as_str())
        .collect();
    let found_v: Value = serde_json::from_str(found).map_err(|_| AddRefused::MergeFailed)?;
    let added: Vec<Value> = found_v["programs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["name"].as_str().is_some_and(|n| !names.contains(&n)))
        .cloned()
        .collect();
    if added.is_empty() {
        return Ok(None);
    }
    let (end, has) = programs_end(old).ok_or(AddRefused::MergeFailed)?;
    let mut ins = String::new();
    for (i, p) in added.iter().enumerate() {
        if has || i > 0 {
            ins.push(',');
        }
        ins.push_str(&p.to_string());
    }
    let text = format!("{}{ins}{}", &old[..end], &old[end..]);
    if !merge_ok(old, &old_v, &text, &added, end) {
        return Err(AddRefused::MergeFailed);
    }
    Ok(Some((text, added)))
}

/// L1: `text` loads as aibd's policy, is `old` with something put in at `at` only, and with
/// the `added` programs taken off its end again is the old file's value.
fn merge_ok(old: &str, old_v: &Value, text: &str, added: &[Value], at: usize) -> bool {
    if allowlist::parse(text).is_err() {
        return false;
    }
    let tail = &old[at..];
    if text.len() <= old.len() || !text.starts_with(&old[..at]) || !text.ends_with(tail) {
        return false;
    }
    let Ok(mut v) = serde_json::from_str::<Value>(text) else {
        return false;
    };
    let Some(list) = v["programs"].as_array_mut() else {
        return false;
    };
    let n = added.len();
    if list.len() < n || list[list.len() - n..] != *added {
        return false;
    }
    list.truncate(list.len() - n);
    v == *old_v
}

static SEQ: AtomicU64 = AtomicU64::new(0);

/// `bytes` put in place of `path`'s file: a fresh temporary file beside it (0600 on POSIX; on
/// Windows the folder's ACL), synced, renamed over the file, then the folder synced (N1).
pub fn replace_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let bad = |m: &str| std::io::Error::new(std::io::ErrorKind::InvalidInput, m.to_owned());
    let parent = path.parent().ok_or_else(|| bad("policy has no parent"))?;
    let name = path
        .file_name()
        .ok_or_else(|| bad("policy has no file name"))?
        .to_string_lossy();
    let tmp = parent.join(format!(
        ".{name}.add.{}.{}.tmp",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let written = options.open(&tmp).and_then(|mut f| {
        f.write_all(bytes)?;
        f.sync_all()
    });
    let renamed = written.and_then(|()| std::fs::rename(&tmp, path));
    if let Err(e) = renamed {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    #[cfg(unix)]
    std::fs::File::open(parent)?.sync_all()?;
    Ok(())
}

/// The approved `text` written over the file that still is `old`, read back the way aibd reads
/// it at start; otherwise the old bytes are put back and the old policy stays in force.
pub fn replace_and_load(path: &Path, old: &[u8], text: &str) -> Result<SessionPolicy, AddRefused> {
    if !path.is_absolute() {
        return Err(AddRefused::WriteFailed);
    }
    if std::fs::read(path).map_err(|_| AddRefused::Changed)? != old {
        return Err(AddRefused::Changed);
    }
    replace_file(path, text.as_bytes()).map_err(|_| AddRefused::WriteFailed)?;
    let same = std::fs::read(path).is_ok_and(|b| b == text.as_bytes());
    match (same, allowlist::from_file(path), allowlist::parse(text)) {
        (true, Ok(_), Ok(p)) => Ok(p),
        _ => {
            let _ = replace_file(path, old);
            Err(AddRefused::WriteFailed)
        }
    }
}

/// [`window_words`] with the entries changed first, each old → new
/// ([`crate::session_policy_swap::words`]); with none changed it is [`window_words`]' own line.
pub fn window_words_with(added: &[Value], swaps: &[crate::session_policy_swap::Swap]) -> String {
    if swaps.is_empty() {
        return window_words(added);
    }
    let changed = crate::session_policy_swap::words(swaps);
    if added.is_empty() {
        format!("{changed};其餘不動")
    } else {
        format!("{changed};{}", window_words(added))
    }
}

/// The window's object line: each program added with its signer, and that the rest stays.
pub fn window_words(added: &[Value]) -> String {
    let each: Vec<String> = added
        .iter()
        .map(|p| {
            let who = p["signer"]
                .as_str()
                .map_or_else(|| "只認位置".to_owned(), |t| format!("簽章 {t}"));
            format!("加上:{}({who})", p["path"].as_str().unwrap_or(""))
        })
        .collect();
    format!("{};現有的不動", each.join("、"))
}

/// What a 補登 would do: the file's bytes as they are, the text to write, the programs added
/// and the entries changed.
pub type Adds = (
    Vec<u8>,
    String,
    Vec<Value>,
    Vec<crate::session_policy_swap::Swap>,
);

/// The file as it is and what a look adds to it or changes in it (`Missing` / `Invalid` /
/// `NothingNew` otherwise), with this computer's fixed folders and checks
/// ([`crate::session_policy_swap::fixed_dirs_here`], [`crate::session_policy_swap::ask_here`]).
pub fn what_adds(path: &Path, found: &[Look]) -> Result<Adds, AddRefused> {
    let fixed = crate::session_policy_swap::fixed_dirs_here();
    crate::session_policy_swap::ask_here(|ask| what_adds_with(path, found, &fixed, ask))
}

/// [`what_adds`] with the fixed folders and the checks given: first the entries of an
/// unmeasured version changed to the measured one of `fixed`, then the programs the look
/// found that the file does not name (each the measured one of `fixed` when the look met an
/// older one first), appended.
pub fn what_adds_with(
    path: &Path,
    found: &[Look],
    fixed: &[std::path::PathBuf],
    ask: &crate::session_policy_swap::Ask<'_>,
) -> Result<Adds, AddRefused> {
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(AddRefused::Missing),
        Err(_) => return Err(AddRefused::Invalid),
        Ok(_) => {}
    }
    let old = std::fs::read(path).map_err(|_| AddRefused::Invalid)?;
    allowlist::from_file(path).map_err(|_| AddRefused::Invalid)?;
    let old_text = std::str::from_utf8(&old).map_err(|_| AddRefused::Invalid)?;
    let swaps = crate::session_policy_swap::find(old_text, fixed, cfg!(windows), ask);
    let base = if swaps.is_empty() {
        old_text.to_owned()
    } else {
        crate::session_policy_swap::swapped(old_text, &swaps).ok_or(AddRefused::MergeFailed)?
    };
    let found = crate::session_policy_swap::prefer(found, fixed, cfg!(windows), ask);
    // env is the file's own: only programs are taken from the look
    let added = match policy_text(&found, |_| false) {
        Some(found_text) => merged(&base, &found_text)?,
        None => None,
    };
    match added {
        Some((text, added)) => Ok((old, text, added, swaps)),
        None if !swaps.is_empty() => Ok((old, base, Vec::new(), swaps)),
        None => Err(AddRefused::NothingNew),
    }
}

/// `GET /api/v1/session-policy`'s two fields for the 「補登」 button (B): `can_add`, and each
/// program it would add (`name`, `path`, `signer`), then each entry it would change (the same,
/// with `replaces`, `version`, `was_version`: [`crate::session_policy_swap::row`]); computed by
/// aibd, never by the page.
pub fn state_fields(path: &Path, found: &[Look]) -> (bool, Value) {
    match what_adds(path, found) {
        Ok((_, _, added, swaps)) if writes_here() => {
            let rows: Vec<Value> = added
                .iter()
                .map(|p| json!({"name": p["name"], "path": p["path"], "signer": p["signer"]}))
                .chain(swaps.iter().map(crate::session_policy_swap::row))
                .collect();
            (true, Value::Array(rows))
        }
        _ => (false, json!([])),
    }
}

/// What the owner approves (A): the old file's sha256 and the whole merged text, together.
pub fn ask_params(old: &[u8], text: &str) -> Vec<u8> {
    json!({"old_sha256": crate::brain_note::sha_hex(old), "text": text})
        .to_string()
        .into_bytes()
}

/// The event a 補登's look journals at each provider's start and end, so the page can say which
/// signature it is checking (ebab8 21:05; IFACE-spadd-progress-08de5-1128): `payload` is
/// `{"name": <one of the five providers>, "now": "checking" | "checked"}`, fixed words only.
pub const CHECKING_EVENT: &str = "session_policy.checking";

/// The [`CHECKING_EVENT`] of `name` at `s`.
pub fn checking_event(name: &'static str, s: Step) -> Option<aib_store::NewEvent> {
    let id = crate::sessions::new_id("ev_").ok()?;
    Some(aib_store::NewEvent {
        event_id: id.clone(),
        aggregate_type: "session_policy".into(),
        aggregate_id: id,
        sequence: 1,
        event_type: CHECKING_EVENT.into(),
        correlation_id: None,
        occurred_at: crate::sessions::now_rfc3339(),
        payload: json!({"name": name, "now": s.word()}),
    })
}

/// Journal [`checking_event`] in `store` (the store wakes every open event stream). Blocking.
fn checking_said(store: &aib_store::Store, name: &'static str, s: Step) {
    let Some(ev) = checking_event(name, s) else {
        return;
    };
    if store.append(vec![ev]).is_err() {
        tracing::warn!(name, "session_policy_add: a step is not journalled");
    }
}

/// The looks a 補登 words its window from, or writes from (08de5 11-28; 3e53b
/// PRE-READ-spadd-speed 第 2 點): the first trip only words the window, so it takes kept
/// answers ([`showing`]; a provider with none kept is checked as before); the resend with a
/// ticket checks every signature now ([`writing`]), and only that text, the very text the owner
/// approved, is written (a kept answer that differs is another ask: `not_approved`). Every
/// provider side by side ([`look_all`]); `step` hears each one's start and end.
pub fn add_looks(
    dirs: &[std::path::PathBuf],
    resend: bool,
    step: &(dyn Fn(&'static str, Step) + Sync),
) -> Vec<Look> {
    if resend {
        writing(|| look_all(dirs, step))
    } else {
        showing(|| look_all(dirs, step)).0
    }
}

/// act `session_policy_add`: the caller checked it is the built-in page.
pub async fn add(st: &AppState, body: Value, by: String) -> Response {
    let bad = |m: &str| {
        (
            StatusCode::BAD_REQUEST,
            Json(
                json!({"code": "policy_bad_request", "reason": "policy_bad_request",
                        "message": m, "request_id": crate::guard::request_id()}),
            ),
        )
            .into_response()
    };
    let Some(o) = body.as_object() else {
        return bad("body must be an object");
    };
    if o.keys().any(|k| k != "type" && k != "ticket") {
        return bad("only type, and ticket on the resend");
    }
    let ticket = match o.get("ticket") {
        None => None,
        Some(Value::String(t)) => Some(t.clone()),
        Some(_) => return bad("ticket is a string"),
    };
    if !writes_here() {
        return refused(AddRefused::NotHere);
    }
    let data = crate::registry::data_of(st);
    let path = policy_path(&data);
    let p2 = path.clone();
    let resend = ticket.is_some();
    let store = st.store.clone();
    let looked = tokio::task::spawn_blocking(move || {
        let dirs = search_dirs(&data);
        let step = move |n: &'static str, s: Step| checking_said(&store, n, s);
        let found = add_looks(&dirs, resend, &step);
        let found = placed_verified(found, &data, aib_seatopen::measured::this_platform(), true);
        what_adds(&p2, &found)
    })
    .await;
    let (old, text, added, swaps) = match looked {
        Ok(Ok(x)) => x,
        Ok(Err(r)) => return refused(r),
        Err(_) => return refused(AddRefused::WriteFailed),
    };
    // A: the owner approves from which file to which text
    let ask = crate::owner_ok::Ask {
        category: aib_approve::category::Category::Command,
        operation: OP,
        resource: window_words_with(&added, &swaps),
        params: ask_params(&old, &text),
        by,
    };
    match ticket {
        None => return crate::repos::asked(&ask),
        Some(t) => {
            if !crate::owner_ok::approved_for(&t, &ask) {
                return crate::repos::not_approved();
            }
        }
    }
    let written = tokio::task::spawn_blocking(move || replace_and_load(&path, &old, &text)).await;
    match written {
        Ok(Ok(policy)) => {
            let policy = Arc::new(policy);
            st.sessions.set_policy(policy.clone());
            crate::preview::replace_parent_policy(policy.clone());
            let programs: Vec<String> = policy.programs.iter().map(|p| p.name.clone()).collect();
            let names: Vec<&str> = added.iter().filter_map(|p| p["name"].as_str()).collect();
            let changed: Vec<&str> = swaps.iter().map(|s| s.name.as_str()).collect();
            (
                StatusCode::OK,
                Json(
                    json!({"done": true, "policy": "loaded", "programs": programs,
                            "added": names, "changed": changed}),
                ),
            )
                .into_response()
        }
        Ok(Err(r)) => refused(r),
        Err(_) => refused(AddRefused::WriteFailed),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// An absolute path on the platform the test runs on (Windows needs a drive; andywin
    /// n=55: "/usr/local/bin/claude" is not absolute there, so the policy did not parse).
    fn abs(p: &str) -> String {
        format!("{}{p}", if cfg!(windows) { "C:" } else { "" })
    }

    /// The policy file before the add, as a page-written one looks.
    fn old_file() -> String {
        format!(
            "{{\"programs\": [\n  {{\"name\": \"claude\", \"path\": \"{}\"}}\n ],\n \"env\": [\"HTTPS_PROXY\", \"ANTHROPIC_API_KEY\"]}}\n",
            abs("/usr/local/bin/claude")
        )
    }

    fn found(names: &[(&str, &str)]) -> String {
        let programs: Vec<Value> = names
            .iter()
            .map(|(n, p)| json!({"name": n, "path": p}))
            .collect();
        json!({"programs": programs, "env": ["HOME"]}).to_string()
    }

    #[test]
    fn the_programs_array_end_is_found_past_strings_and_nesting() {
        let o = old_file();
        let old = o.as_str();
        let (at, has) = programs_end(old).unwrap();
        assert_eq!(&old[at..=at], "]");
        assert!(has);
        let empty = r#"{"env":[],"programs":[ ]}"#;
        let (at, has) = programs_end(empty).unwrap();
        assert_eq!(at, empty.len() - 2);
        assert!(!has);
        // a "programs" inside a string or a nested object is not the root's
        let tricky =
            r#"{"note":"\"programs\":[x]","x":{"programs":[1]},"programs":[{"name":"a]"}]}"#;
        let (at, has) = programs_end(tricky).unwrap();
        assert_eq!(at, tricky.len() - 2, "reason: wrong_programs_array");
        assert!(has);
        assert_eq!(programs_end(r#"{"env":[]}"#), None);
        assert_eq!(programs_end(r#"{"programs":{}}"#), None);
    }

    /// A (3e53b PRE-READ): only the new names are added, at the end; everything else in the
    /// file, the hand-added key name in env included, stays byte for byte.
    #[test]
    fn only_new_names_are_added_and_the_rest_stays_byte_for_byte() {
        let o = old_file();
        let old = o.as_str();
        let agy = abs("/opt/homebrew/bin/agy");
        let f = found(&[
            ("claude", abs("/elsewhere/claude").as_str()),
            ("agy", agy.as_str()),
        ]);
        let (text, added) = merged(old, &f).unwrap().unwrap();
        assert_eq!(added.len(), 1);
        assert_eq!(added[0]["name"], "agy");
        let (at, _) = programs_end(old).unwrap();
        assert!(text.starts_with(&old[..at]) && text.ends_with(&old[at..]));
        assert_eq!(
            &text[at..text.len() - (old.len() - at)],
            format!(r#",{{"name":"agy","path":"{agy}"}}"#)
        );
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            v["programs"][0]["path"],
            abs("/usr/local/bin/claude"),
            "reason: path_changed"
        );
        assert_eq!(
            v["env"],
            json!(["HTTPS_PROXY", "ANTHROPIC_API_KEY"]),
            "reason: env_changed"
        );
        // nothing new: no text at all
        assert_eq!(
            merged(old, &found(&[("claude", abs("/x/claude").as_str())])).unwrap(),
            None
        );
        // into an empty list: no leading comma
        let a = abs("/a");
        let (t, _) = merged(
            r#"{"programs":[],"env":[]}"#,
            &found(&[("agy", a.as_str())]),
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            t,
            format!(r#"{{"programs":[{{"name":"agy","path":"{a}"}}],"env":[]}}"#)
        );
    }

    /// L1: a merge that would land anywhere but the root's programs is refused.
    #[test]
    fn a_merge_that_does_not_come_back_to_the_old_file_is_refused() {
        let o = old_file();
        let old = o.as_str();
        let old_v: Value = serde_json::from_str(old).unwrap();
        let added = vec![json!({"name": "agy", "path": abs("/a")})];
        let (at, _) = programs_end(old).unwrap();
        let good = format!("{},{}{}", &old[..at], added[0], &old[at..]);
        assert!(merge_ok(old, &old_v, &good, &added, at));
        // one place off: inside the last program object
        let off = format!("{},\"x\":1{}", &old[..at - 3], &old[at - 3..]);
        assert!(
            !merge_ok(old, &old_v, &off, &added, at - 3),
            "reason: off_by_one_taken"
        );
        // something else changed too
        let also = good.replace("HTTPS_PROXY", "HTTPS_PROXX");
        assert!(!merge_ok(old, &old_v, &also, &added, at));
        // a second root "programs" key: the first is where it would go, the second is what
        // a reader keeps; refused either way
        let dup = r#"{"programs":[],"programs":[{"name":"claude","path":"/c"}]}"#;
        assert_eq!(
            merged(dup, &found(&[("agy", "/a")])).err(),
            Some(AddRefused::MergeFailed)
        );
    }

    /// A: an approval of one old file is not one of another, nor of another text.
    #[test]
    fn the_approval_binds_the_old_file_and_the_text() {
        let o = old_file();
        let old = o.as_str();
        let a = ask_params(old.as_bytes(), "T");
        assert_ne!(a, ask_params(b"other", "T"), "reason: old_not_bound");
        assert_ne!(a, ask_params(old.as_bytes(), "U"), "reason: text_not_bound");
        let v: Value = serde_json::from_slice(&a).unwrap();
        assert_eq!(v["old_sha256"].as_str().unwrap().len(), 64);
    }

    #[test]
    fn the_window_lists_each_added_program_and_says_the_rest_stays() {
        let w = window_words(&[
            json!({"name": "agy", "path": "/opt/homebrew/bin/agy", "signer": "EQHXZ8M8AV"}),
            // Windows: the signer is the maker's name, not a Team ID (3e53b N2)
            json!({"name": "copilot", "path": r"C:\x\copilot.exe", "signer": "GitHub, Inc."}),
            json!({"name": "grok", "path": "/x/grok"}),
        ]);
        assert_eq!(
            w,
            "加上:/opt/homebrew/bin/agy(簽章 EQHXZ8M8AV)、加上:C:\\x\\copilot.exe(簽章 GitHub, Inc.)、加上:/x/grok(只認位置);現有的不動"
        );
    }

    #[cfg(unix)]
    fn policy_file(d: &Path, text: &str) -> std::path::PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let p = d.join("session-policy.json");
        std::fs::write(&p, text).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600)).unwrap();
        p
    }

    /// Andy 11-29 (n=60; 3e53b 04:51): an entry whose program is not the measured version is
    /// changed to the measured one of a fixed folder in the same add, alone or with what the
    /// look adds; a program the look met as an older one is added as the measured one; with no
    /// fixed folder an add is what it was.
    #[cfg(unix)]
    #[test]
    fn an_entry_of_an_unmeasured_version_is_changed_in_the_same_add() {
        let d = tempfile::tempdir().unwrap();
        let put = |dir: &str, name: &str, says: &str| {
            let f = d.path().join(dir).join(name);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(&f, says).unwrap();
            f
        };
        let (old_agy, new_agy) = (
            put("local", "agy", "1.2.17\n"),
            put("brew", "agy", "1.5.19\n"),
        );
        let (old_grok, new_grok) = (
            put("local", "grok", "grok 0.9.0\n"),
            put("brew", "grok", "grok 1.0.70 (x)\n"),
        );
        let fixed = vec![d.path().join("local"), d.path().join("brew")];
        let text = json!({"programs": [
            {"name": "claude", "path": "/usr/local/bin/claude", "signer": "TEAM123456"},
            {"name": "agy", "path": old_agy.to_str().unwrap(), "signer": "TEAM123456"}],
            "env": ["SSH_AUTH_SOCK"]})
        .to_string();
        let p = policy_file(d.path(), &text);
        let signed = |_: &str, _: &Path| Ok::<_, String>(Some("TEAM123456".to_owned()));
        let version = |real: &Path| std::fs::read_to_string(real).unwrap_or_default();
        let sha256 = |_: &Path| "ef".repeat(32);
        let ask = crate::session_policy_swap::Ask {
            signed: &signed,
            version: &version,
            sha256: &sha256,
        };
        // nothing new found: the change alone is an add
        let (was, now, added, swaps) =
            what_adds_with(&p, &[], &fixed, &ask).expect("reason: change_alone_not_offered");
        assert_eq!(was, text.as_bytes());
        assert!(added.is_empty());
        assert_eq!(swaps.len(), 1, "reason: entry_not_listed {swaps:?}");
        let loaded = allowlist::parse(&now).unwrap();
        assert_eq!(
            loaded.programs[1].path, new_agy,
            "reason: entry_not_changed"
        );
        assert_eq!(
            loaded.programs[0].path,
            Path::new("/usr/local/bin/claude"),
            "reason: another_entry_changed"
        );
        let w = window_words_with(&added, &swaps);
        assert!(
            w.starts_with("換掉 agy:") && w.ends_with(";其餘不動"),
            "reason: window_does_not_say_the_change {w}"
        );
        // a program the look met as an older one is added as the measured one, with the change
        let look = Look {
            name: "grok".into(),
            kind: crate::session_policy_setup::LookKind::Native,
            path: Some(old_grok),
            why: String::new(),
            signer: Some("TEAM123456".into()),
        };
        let (_, now, added, swaps) = what_adds_with(&p, &[look], &fixed, &ask).unwrap();
        assert_eq!((added.len(), swaps.len()), (1, 1));
        assert_eq!(
            added[0]["path"],
            new_grok.to_str().unwrap(),
            "reason: older_one_added"
        );
        assert_eq!(allowlist::parse(&now).unwrap().programs.len(), 3);
        let w = window_words_with(&added, &swaps);
        assert!(
            w.starts_with("換掉 agy:") && w.contains(";加上:") && w.ends_with(";現有的不動"),
            "reason: window_leaves_one_out {w}"
        );
        // no fixed folder: an add is what it was
        assert_eq!(
            what_adds_with(&p, &[], &[], &ask).err(),
            Some(AddRefused::NothingNew),
            "reason: change_without_a_fixed_folder"
        );
    }

    /// A file changed after the approval is not written; a written one is read back as aibd
    /// reads it; a text aibd would not load puts the old bytes back.
    #[cfg(unix)]
    #[test]
    fn the_write_takes_only_the_approved_file_and_puts_the_old_one_back() {
        let o = old_file();
        let old = o.as_str();
        let d = tempfile::tempdir().unwrap();
        let p = policy_file(d.path(), old);
        let (text, _) = merged(old, &found(&[("agy", "/opt/homebrew/bin/agy")]))
            .unwrap()
            .unwrap();
        assert_eq!(
            replace_and_load(&p, b"{\"other\":1}", &text).err(),
            Some(AddRefused::Changed),
            "reason: changed_file_written"
        );
        assert_eq!(std::fs::read_to_string(&p).unwrap(), old);
        let pol = replace_and_load(&p, old.as_bytes(), &text).unwrap();
        assert!(pol.programs.iter().any(|x| x.name == "agy"));
        assert_eq!(std::fs::read_to_string(&p).unwrap(), text);
        let left: Vec<_> = std::fs::read_dir(d.path())
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(left.is_empty(), "reason: temporary_left");
        // a text aibd does not load: the old bytes are back
        let p2 = policy_file(d.path(), old);
        assert_eq!(
            replace_and_load(&p2, old.as_bytes(), "{not json").err(),
            Some(AddRefused::WriteFailed)
        );
        assert_eq!(
            std::fs::read_to_string(&p2).unwrap(),
            old,
            "reason: old_not_put_back"
        );
    }

    /// The button's fields: no file, or nothing new, is no button.
    #[cfg(unix)]
    #[test]
    fn no_file_or_nothing_new_is_no_button() {
        let o = old_file();
        let old = o.as_str();
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("session-policy.json");
        assert_eq!(what_adds(&p, &[]).err(), Some(AddRefused::Missing));
        let p = policy_file(d.path(), old);
        assert_eq!(what_adds(&p, &[]).err(), Some(AddRefused::NothingNew));
        assert_eq!(state_fields(&p, &[]), (false, json!([])));
    }
}
