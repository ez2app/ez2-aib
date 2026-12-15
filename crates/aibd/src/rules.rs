//! AI 資源規矩 (DESIGN-resource-budget-001c4-1215 r4 §12–§15; Andy 12-15 「讓 AI 絕對守規矩」,
//! 「功能要有開關、設定數值,而AI們要即時的以最新設定為遵守依據」), first part: L1, a seat's
//! whole tree below the person's own programs.
//!
//! - The rules live in `<data>/rules.json` (0600), written only by aibd and only for the
//!   built-in page in this pairing (`{"type":"rules_set",…}` on `POST /api/v1/act`; a seat's
//!   token has no way to write them). `{"type":"rules_get"}` reads them.
//! - **Read fresh**: every use calls [`current`], which reads the file again once its copy is
//!   older than [`FRESH`]; a seat started after a change follows the new rules.
//! - A file that is not what aibd last wrote (a seat of the same account can write it; §0.1:
//!   this is housekeeping, not a defence) is not used: aibd keeps the rules it last wrote and
//!   says `tampered`. Right after aibd starts there is nothing to compare with: the file is
//!   taken as it is. A value that is not understood falls back to its default.
//! - L1 `nice` (default, on): a new seat starts at nice 10 with throttled disk IO, the network
//!   left alone; `background`: the darwin background tier (network throttled too). Seats
//!   already running are lowered at once when L1 is switched on (the session tree's identity
//!   check, as perf-thermal). macOS cannot raise them back (a user cannot lower a nice value):
//!   switching off reaches seats started later, and the answer says how many stay low; Windows
//!   drops the Job's limit (not_yet_windows_verified).

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::api::AppState;

pub const GET: &str = "rules_get";
pub const SET: &str = "rules_set";
/// The file under the data directory.
pub const FILE: &str = "rules.json";
/// A copy older than this is read again (r4 §14: at most 5 s).
pub const FRESH: Duration = Duration::from_secs(5);

/// How low L1 starts a seat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Nice,
    Background,
}

impl Level {
    pub fn word(self) -> &'static str {
        match self {
            Level::Nice => "nice",
            Level::Background => "background",
        }
    }

    fn from_word(w: &str) -> Option<Level> {
        match w {
            "nice" => Some(Level::Nice),
            "background" => Some(Level::Background),
            _ => None,
        }
    }

    #[cfg(target_os = "macos")]
    pub fn sys(self) -> aib_sys::background::Low {
        match self {
            Level::Nice => aib_sys::background::Low::Nice,
            Level::Background => aib_sys::background::Low::Background,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rules {
    pub l1_on: bool,
    pub l1_level: Level,
}

impl Default for Rules {
    fn default() -> Self {
        Rules {
            l1_on: true,
            l1_level: Level::Nice,
        }
    }
}

impl Rules {
    pub fn to_json(&self) -> Value {
        json!({"l1": {"on": self.l1_on, "level": self.l1_level.word()}})
    }
}

/// The rules in `text`, and the names whose value was not understood (each at its default).
/// A text that is not a JSON object is all defaults, with `file` named.
pub fn parse(text: &str) -> (Rules, Vec<&'static str>) {
    let mut r = Rules::default();
    let mut bad = Vec::new();
    let Ok(Value::Object(v)) = serde_json::from_str::<Value>(text) else {
        return (r, vec!["file"]);
    };
    let l1 = v.get("l1");
    match l1.and_then(|x| x.get("on")) {
        None => {}
        Some(Value::Bool(b)) => r.l1_on = *b,
        Some(_) => bad.push("l1.on"),
    }
    match l1.and_then(|x| x.get("level")) {
        None => {}
        Some(x) => match x.as_str().and_then(Level::from_word) {
            Some(l) => r.l1_level = l,
            None => bad.push("l1.level"),
        },
    }
    (r, bad)
}

/// What `{"type":"rules_set",…}` asks for, on top of `old`: only `l1.on` (a bool) and
/// `l1.level` (`nice` / `background`); any other name, or a value of the wrong kind, is
/// refused with its name and nothing changes.
pub fn asked(old: &Rules, body: &Value) -> Result<Rules, String> {
    let Some(obj) = body.as_object() else {
        return Err("body".into());
    };
    let mut r = old.clone();
    for (k, v) in obj {
        match k.as_str() {
            "type" => {}
            "l1" => {
                let Some(l1) = v.as_object() else {
                    return Err("l1".into());
                };
                for (k1, v1) in l1 {
                    match (k1.as_str(), v1) {
                        ("on", Value::Bool(b)) => r.l1_on = *b,
                        ("level", Value::String(w)) => {
                            r.l1_level =
                                Level::from_word(w).ok_or_else(|| "l1.level".to_string())?;
                        }
                        _ => return Err(format!("l1.{k1}")),
                    }
                }
            }
            other => return Err(other.to_string()),
        }
    }
    Ok(r)
}

/// The names that differ between `a` and `b`, as `{name, from, to}`.
pub fn diff(a: &Rules, b: &Rules) -> Vec<Value> {
    let mut out = Vec::new();
    if a.l1_on != b.l1_on {
        out.push(json!({"name": "l1.on", "from": a.l1_on, "to": b.l1_on}));
    }
    if a.l1_level != b.l1_level {
        out.push(json!({"name": "l1.level", "from": a.l1_level.word(), "to": b.l1_level.word()}));
    }
    out
}

struct Held {
    /// When `rules` was read.
    at: Option<Instant>,
    rules: Rules,
    /// The bytes aibd last wrote (None: nothing written by this aibd yet).
    written: Option<Vec<u8>>,
    tampered: bool,
    bad: Vec<&'static str>,
}

static DIR: OnceLock<PathBuf> = OnceLock::new();
static HELD: Mutex<Held> = Mutex::new(Held {
    at: None,
    rules: Rules {
        l1_on: true,
        l1_level: Level::Nice,
    },
    written: None,
    tampered: false,
    bad: Vec::new(),
});

/// Where the rules are (aibd's start, once). Before it, no seat is lowered ([`l1_spawn`]).
pub fn set_dir(data: &Path) {
    let _ = DIR.set(data.to_path_buf());
}

fn held() -> std::sync::MutexGuard<'static, Held> {
    HELD.lock().unwrap_or_else(|e| e.into_inner())
}

/// One read of the file into `h` (`now` = when).
fn refresh(h: &mut Held, file: &Path, now: Instant) {
    let bytes = match std::fs::read(file) {
        Ok(b) => Some(b),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        // unreadable this time: keep what is held, read again next time
        Err(_) => return,
    };
    h.at = Some(now);
    match (&h.written, bytes) {
        // what aibd wrote, or nothing written yet: the file is the rules
        (None, None) => {
            h.rules = Rules::default();
            h.bad.clear();
            h.tampered = false;
        }
        (w, Some(b)) if w.is_none() || w.as_deref() == Some(&b[..]) => {
            let (r, bad) = parse(&String::from_utf8_lossy(&b));
            h.rules = r;
            h.bad = bad;
            h.tampered = false;
        }
        // changed or removed behind aibd: keep what aibd last wrote
        _ => h.tampered = true,
    }
}

/// The rules now, read again when the held copy is older than [`FRESH`]. Before
/// [`set_dir`]: the defaults.
pub fn current() -> Rules {
    let Some(dir) = DIR.get() else {
        return Rules::default();
    };
    let mut h = held();
    let now = Instant::now();
    if h.at.is_none_or(|at| now.duration_since(at) >= FRESH) {
        refresh(&mut h, &dir.join(FILE), now);
    }
    h.rules.clone()
}

/// How a seat starting now is lowered (`None`: not at all, or aibd has no rules yet).
pub fn l1_spawn() -> Option<Level> {
    DIR.get()?;
    let r = current();
    r.l1_on.then_some(r.l1_level)
}

/// Write `r` as the rules (0600, beside and renamed) and hold it at once.
pub fn save(r: &Rules) -> std::io::Result<()> {
    let dir = DIR
        .get()
        .ok_or_else(|| std::io::Error::other("no_data_dir"))?;
    let bytes = serde_json::to_vec_pretty(&r.to_json()).map_err(std::io::Error::other)?;
    let mut h = held();
    crate::platform::write_private_file(&dir.join(FILE), &bytes)?;
    h.written = Some(bytes);
    h.rules = r.clone();
    h.at = Some(Instant::now());
    h.tampered = false;
    h.bad.clear();
    Ok(())
}

fn state_json() -> Value {
    let r = current();
    let h = held();
    let mut v = r.to_json();
    v["tampered"] = json!(h.tampered);
    v["bad"] = json!(h.bad);
    v["fresh_secs"] = json!(FRESH.as_secs());
    v["undo"] = json!(undo_word());
    v
}

/// Whether a lowered seat comes back up when L1 is switched off.
pub fn undo_word() -> &'static str {
    if cfg!(windows) {
        "given_back"
    } else {
        "seats_started_later"
    }
}

fn refuse(code: StatusCode, reason: &str) -> Response {
    let mut v = json!({"ok": false, "reason": reason});
    v["request_id"] = json!(crate::guard::request_id());
    (code, Json(v)).into_response()
}

/// `rules_get` / `rules_set` (the caller has checked `rules_set` comes from the built-in page
/// in this pairing).
pub async fn page_act(st: AppState, kind: &str, body: Value, by: String) -> Response {
    if kind == GET {
        let v = tokio::task::spawn_blocking(state_json)
            .await
            .unwrap_or_else(|_| json!({"ok": false}));
        return Json(v).into_response();
    }
    if kind != SET {
        return refuse(StatusCode::BAD_REQUEST, "type");
    }
    let old = tokio::task::spawn_blocking(current)
        .await
        .unwrap_or_default();
    let new = match asked(&old, &body) {
        Ok(r) => r,
        Err(name) => {
            let mut v = json!({"ok": false, "reason": "bad_value", "name": name});
            v["request_id"] = json!(crate::guard::request_id());
            return (StatusCode::BAD_REQUEST, Json(v)).into_response();
        }
    };
    let changed = diff(&old, &new);
    if crate::dryrun::on() {
        return Json(json!({"ok": true, "dry": true, "would": changed})).into_response();
    }
    if changed.is_empty() {
        return Json(json!({"ok": true, "changed": [], "rules": new.to_json()})).into_response();
    }
    let n2 = new.clone();
    if !matches!(
        tokio::task::spawn_blocking(move || save(&n2)).await,
        Ok(Ok(()))
    ) {
        return refuse(StatusCode::INTERNAL_SERVER_ERROR, "not_written");
    }
    // r4 §14: seats already running follow at once, not at the next round
    let applied = apply_running(&st, &old, &new).await;
    crate::seat_send::journal_event(
        &st,
        "rules.changed",
        json!({"by": by, "diff": changed, "applied": applied}),
    )
    .await;
    let told = tell_seats(&st, &changed).await;
    Json(json!({"ok": true, "changed": changed, "rules": new.to_json(),
        "applied": applied, "told": told, "undo": undo_word()}))
    .into_response()
}

/// What switching L1 means for the seats running now: lowered (on), given back (off, where the
/// platform can), or left low (off, macOS).
pub fn running_step(old: &Rules, new: &Rules) -> Option<bool> {
    match (old.l1_on, new.l1_on) {
        (false, true) => Some(true),
        (true, false) => Some(false),
        _ => None,
    }
}

async fn apply_running(st: &AppState, old: &Rules, new: &Rules) -> Value {
    let Some(low) = running_step(old, new) else {
        return json!({"sessions": 0});
    };
    let ids: Vec<String> = st
        .sessions
        .list()
        .into_iter()
        .filter(|s| s.state == "running")
        .map(|s| s.id)
        .collect();
    let ss = st.sessions.clone();
    let out = tokio::task::spawn_blocking(move || {
        let (mut done, mut left, mut processes) = (0usize, 0usize, 0usize);
        for id in &ids {
            match ss.set_low(id, low) {
                Ok(l) => {
                    done += 1;
                    processes += l.done;
                }
                Err(_) => left += 1,
            }
        }
        (done, left, processes)
    })
    .await
    .unwrap_or((0, 0, 0));
    json!({"what": if low { "lower" } else { "give_back" },
        "sessions": out.0, "processes": out.2, "stay_low": if low { 0 } else { out.1 }})
}

/// The line each running seat is told (r4 §14: 「規矩改了:…」).
pub fn told_text(changed: &[Value]) -> String {
    let parts: Vec<String> = changed
        .iter()
        .map(|c| {
            format!(
                "{} {} → {}",
                c["name"].as_str().unwrap_or("?"),
                c["from"],
                c["to"]
            )
        })
        .collect();
    format!("規矩改了(AI 資源規矩):{}", parts.join(";"))
}

/// Tell every running seat between its turns; a seat in a turn now is not told (counted).
async fn tell_seats(st: &AppState, changed: &[Value]) -> Value {
    let Ok(line) = crate::seat_send::reminder_line(&told_text(changed)) else {
        return json!({"told": 0, "not_now": 0});
    };
    let seats: Vec<String> = st
        .sessions
        .list()
        .into_iter()
        .filter(|s| s.state == "running")
        .filter_map(|s| s.seat_id)
        .collect();
    let ss = st.sessions.clone();
    let (told, not_now) = tokio::task::spawn_blocking(move || {
        let mut told = 0usize;
        for s in &seats {
            if ss.write_input_between_turns(s, &line).is_ok() {
                told += 1;
            }
        }
        (told, seats.len() - told)
    })
    .await
    .unwrap_or((0, 0));
    json!({"told": told, "not_now": not_now})
}

#[cfg(test)]
mod tests {
    use super::*;

    /// L1b: the defaults are on / nice; a value that is not understood falls back and is named.
    #[test]
    fn rules_read_with_defaults_and_name_what_is_not_understood() {
        assert_eq!(parse("{}").0, Rules::default());
        let (r, bad) = parse(r#"{"l1":{"on":false,"level":"background"}}"#);
        assert_eq!(
            r,
            Rules {
                l1_on: false,
                l1_level: Level::Background
            }
        );
        assert!(bad.is_empty());
        let (r, bad) = parse(r#"{"l1":{"on":"no","level":"low"}}"#);
        assert_eq!(r, Rules::default());
        assert_eq!(bad, vec!["l1.on", "l1.level"]);
        assert_eq!(parse("not json").1, vec!["file"]);
    }

    /// L1c: a change asks only for the two names; anything else is refused by name.
    #[test]
    fn a_change_takes_only_l1_on_and_level() {
        let old = Rules::default();
        let r = asked(
            &old,
            &json!({"type":"rules_set","l1":{"on":false,"level":"background"}}),
        )
        .unwrap();
        assert!(!r.l1_on);
        assert_eq!(r.l1_level, Level::Background);
        assert_eq!(
            asked(&old, &json!({"type":"rules_set","l1":{"on":"yes"}})),
            Err("l1.on".into())
        );
        assert_eq!(
            asked(&old, &json!({"type":"rules_set","l1":{"level":"low"}})),
            Err("l1.level".into())
        );
        assert_eq!(
            asked(&old, &json!({"type":"rules_set","l2":{"on":false}})),
            Err("l2".into())
        );
        assert_eq!(
            diff(&old, &r),
            vec![
                json!({"name":"l1.on","from":true,"to":false}),
                json!({"name":"l1.level","from":"nice","to":"background"})
            ]
        );
    }

    /// L1d: switching on lowers the running seats, off gives back, no switch moves nothing.
    #[test]
    fn only_moving_the_switch_reaches_running_seats() {
        let on = Rules::default();
        let off = Rules {
            l1_on: false,
            ..Rules::default()
        };
        let bg = Rules {
            l1_level: Level::Background,
            ..Rules::default()
        };
        assert_eq!(running_step(&off, &on), Some(true));
        assert_eq!(running_step(&on, &off), Some(false));
        assert_eq!(running_step(&on, &bg), None);
        assert_eq!(running_step(&on, &on), None);
    }

    /// L1e: a file aibd did not write is not used (what aibd wrote stays); a file aibd wrote is.
    #[test]
    fn a_file_changed_behind_aibd_is_not_used() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join(FILE);
        let off = br#"{"l1":{"on":false,"level":"nice"}}"#.to_vec();
        std::fs::write(&f, &off).unwrap();
        let mut h = Held {
            at: None,
            rules: Rules::default(),
            written: Some(off.clone()),
            tampered: false,
            bad: Vec::new(),
        };
        refresh(&mut h, &f, Instant::now());
        assert!(!h.rules.l1_on);
        assert!(!h.tampered);
        std::fs::write(&f, br#"{"l1":{"on":true,"level":"nice"}}"#).unwrap();
        refresh(&mut h, &f, Instant::now());
        assert!(!h.rules.l1_on, "a seat's own edit is not taken");
        assert!(h.tampered);
        // nothing written by this aibd yet: the file is taken as it is
        let mut fresh = Held {
            written: None,
            ..h
        };
        refresh(&mut fresh, &f, Instant::now());
        assert!(fresh.rules.l1_on);
        assert!(!fresh.tampered);
    }
}
