//! The page's own settings kept by aibd, not by the browser (9ad07 DESIGN-r40-pick-recent-9ad07-1216
//! §資料; plugin spec r4 §3.4 and §4: a page writes no browser storage). This version keeps the two
//! pin lists of the pick pages: `pins_ai` (persona uids, in the person's order) and
//! `pins_project` (project ids).
//!
//! - Read with `GET /api/v1/prefs/{name}` and written with act `prefs_set`, the same route and
//!   act as `contacts_fx` (one shape: `{name, value, revision}`).
//! - Written by the built-in page in this pairing only: a user folder page (an AI can write it)
//!   and a pairing carried over an update are refused (`page_only`).
//! - **One private file**, `<data>/page_prefs.json` (0600, written by
//!   [`crate::platform::write_private_file`]); a broken file answers 503 `store_unreadable` and
//!   is never overwritten. A name this version does not know is kept as it is on every write
//!   (a later aibd's setting survives going back to this one).
//! - **Every write names the revision it read** (`expected_revision`); another is 409
//!   `revision_conflict`. One lock around read-change-write.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::contacts::{BookError, Refused};

/// The file, in aibd's data folder.
pub const FILE: &str = "page_prefs.json";
/// The pick-an-AI page's pins (persona uids).
pub const PINS_AI: &str = "pins_ai";
/// The pick-a-project page's pins (project ids).
pub const PINS_PROJECT: &str = "pins_project";
/// The chat box's tool row (b58db 12-16): `{fix, line, open}`.
pub const CHATBAR: &str = "chatbar";
/// The weather's city codes (b58db 12-16): `{place, auto}`; never a position.
pub const WX: &str = "wx";
/// The input box's host row (b58db 12-16): `{open, fix, order, style}`.
pub const HOSTBAR: &str = "hostbar";
/// The custom slots of 「AI 在做什麼」 (DESIGN-r40-ai-slots, 9ad07 / 39ac5 12-16):
/// `{slots, order, home}`.
pub const AI_SLOTS: &str = "ai_slots";
/// Each seat's colour (9ad07 / b58db 12-16, ledger #1 "seat colours never collide"):
/// `{"<seat code>": 0..=11}`, at most [`HOMES_MAX`] seats.
pub const SEAT_COLORS: &str = "seat_colors";
/// The page's language (39ac5 / 9ad07 r41: the picker sets `<html lang>` of every frame, kept
/// here, not in the browser): `{v, add}`; `v` one of [`LANGS`] or `x:<a language's name>`,
/// `add` the AI-translated languages `[{n, st, by?}]` ([`lang_ok`]).
pub const LANG: &str = "lang";
/// 問答's board (39ac5 / 9ad07 r6 §4 / §0.6): `{pin, tab, per}`; pinned or not, the tab last
/// chosen (`seat` / `all`), cards a page (5, 10 or 20).
pub const QA_BOARD: &str = "qa_board";
/// The left column's folds (b58db 12-17, Andy 18:1x): `{shared, stopped, quiet}`; the shared
/// and stopped groups `open` or `fold`, and the seats folded quiet (short codes, at most
/// [`HOMES_MAX`], each once).
pub const LEFTCOL: &str = "leftcol";
/// Where the screenshot window's floating note bar sits (b58db / 9ad07 12-17): `{x, y}`, whole
/// pixels from the picture's box, each 0 to [`ANNBAR_MAX`].
pub const ANNBAR: &str = "annbar";
/// `annbar`'s x / y at most.
pub const ANNBAR_MAX: u64 = 10_000;
/// 問答's own hiding after a while (9ad07 / 39ac5 12-18): `{sec}`, a whole number of seconds,
/// 0 (never) or [`QA_AUTOHIDE_MIN`] to [`QA_AUTOHIDE_MAX`]; with nothing kept the page's own
/// default (10) holds. Its own name, not a key of [`QA_BOARD`]: an older page sends `qa_board`
/// back whole and an older aibd refuses a key it does not know, so a rollback keeps working.
pub const QA_AUTOHIDE: &str = "qa_autohide";
/// `qa_autohide`'s fewest seconds besides 0.
pub const QA_AUTOHIDE_MIN: u64 = 3;
/// `qa_autohide`'s most seconds.
pub const QA_AUTOHIDE_MAX: u64 = 300;
/// The ghost-seats box's "stop reminding" (r46 DESIGN-ghost-seats-9ad07-1218 §3; 18992 to
/// 39ac5 q_1456fb1c): `{seats: {"<seat id>": ["<kind>", …]}, outside: ["<program name>", …]}`,
/// both keys there ([`ghost_mute_ok`]). Set by the `ghost_mute` act, undone in the settings.
pub const GHOST_MUTE: &str = "ghost_mute";
/// `ghost_mute.seats` entries at most.
pub const GHOST_MUTE_SEATS_MAX: usize = 256;
/// `ghost_mute.outside` names at most, and one name's bytes at most.
pub const GHOST_MUTE_OUTSIDE_MAX: usize = 64;
pub const GHOST_MUTE_NAME_MAX: usize = 64;
/// The host row's look (9ad07 SPEC-hostbar-look-9ad07-1217, Andy approved 12-17): `{size,
/// zoom, gap, pos, lean, deg, sofa, thick, color, speed}`, every key there ([`hostbar_look_ok`]).
/// Its own name, not a key of [`HOSTBAR`]: an older page sends `hostbar` back whole and an older
/// aibd takes only its four keys, so going back a version keeps the row's order (18992 12-17).
pub const HOSTBAR_LOOK: &str = "hostbar_look";
/// `hostbar_look`'s whole-number keys and their bounds (the page's defaults: size 100, zoom 160,
/// gap 12, deg 4, thick 2, speed 180 ms).
pub const LOOK_INTS: [(&str, u64, u64); 6] = [
    ("size", 80, 150),
    ("zoom", 100, 320),
    ("gap", 6, 28),
    ("deg", 1, 10),
    ("thick", 1, 3),
    ("speed", 60, 800),
];
/// The languages the page itself speaks, and `auto` (the browser's).
pub const LANGS: [&str; 5] = ["auto", "zh-TW", "en", "ja", "ko"];
/// `lang.v` at most, in bytes.
pub const LANG_V_MAX: usize = 64;
/// `lang.add` entries at most.
pub const LANG_ADD_MAX: usize = 32;
/// A language's name at most, in characters (code points).
pub const LANG_NAME_MAX: usize = 40;
/// `lang.add[].by` at most, in bytes.
pub const LANG_BY_MAX: usize = 16;
/// 待決收齊: whether a claude seat that only says in its words that it waits for the person is
/// asked to put a card up ([`crate::needs::ask_card`]): `{on}`. Nothing kept: off.
pub const ASK_CARD: &str = "ask_card";
/// The names this version keeps.
pub const NAMES: [&str; 15] = [
    ASK_CARD,
    PINS_AI,
    PINS_PROJECT,
    CHATBAR,
    WX,
    HOSTBAR,
    AI_SLOTS,
    SEAT_COLORS,
    LANG,
    QA_BOARD,
    LEFTCOL,
    ANNBAR,
    HOSTBAR_LOOK,
    QA_AUTOHIDE,
    GHOST_MUTE,
];
/// The colours a seat may take: `0..=COLORS_LAST`.
pub const COLORS_LAST: u64 = 11;
/// Custom slots at most (§1).
pub const SLOTS_MAX: usize = 12;
/// A slot's name at most, in characters (§1).
pub const SLOT_NAME_MAX: usize = 8;
/// A slot's description at most, in characters (39ac5 12-17: shown on hover).
pub const SLOT_DESC_MAX: usize = 60;
/// `home`'s value for a seat taken out by hand: never put in a slot on its own.
pub const HOME_OUT: &str = "-";
/// Seats with a home at most.
pub const HOMES_MAX: usize = 200;
/// The state slots' keys (chat-room40's R), `you` (等你決定) always first in `order`.
pub const STATES: [&str; 8] = [
    "you", "code", "run", "review", "look", "think", "wait", "idle",
];
/// When a slot's icon moves (§9): on hover, while its AI works, always.
pub const ANIMS: [&str; 3] = ["hover", "busy", "always"];
/// The ids in a row (chatbar's fix and line together; hostbar's fix, its order) at most.
pub const ROW_MAX: usize = 64;
/// One city code at most, in bytes.
pub const CITY_MAX: usize = 64;
/// Pins in one list at most.
pub const PINS_MAX: usize = 200;
/// One pin's id at most, in bytes.
pub const PIN_MAX: usize = 64;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Entry {
    value: Value,
    revision: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Doc {
    version: u32,
    #[serde(default)]
    prefs: BTreeMap<String, Entry>,
}

static LOCK: Mutex<()> = Mutex::new(());

fn path_of(data: &Path) -> PathBuf {
    data.join(FILE)
}

fn load(path: &Path) -> Result<Doc, BookError> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Doc {
                version: 1,
                prefs: BTreeMap::new(),
            })
        }
        Err(e) => return Err(BookError::Io(e)),
    };
    let doc: Doc = serde_json::from_slice(&bytes)
        .map_err(|e| BookError::Unreadable(format!("{FILE}: {e}")))?;
    if doc.version != 1 {
        return Err(BookError::Unreadable(format!(
            "{FILE}: version {} is not 1",
            doc.version
        )));
    }
    Ok(doc)
}

/// The empty value of `name` (before the person set it): `[]` for a pin list, `{}` for the
/// others (the page then moves its browser's copy in once).
fn empty(name: &str) -> Value {
    debug_assert!(NAMES.contains(&name));
    if name == PINS_AI || name == PINS_PROJECT {
        json!([])
    } else {
        json!({})
    }
}

/// `name`'s value and revision (its empty value at revision 0 when never set).
pub fn get(data: &Path, name: &str) -> Result<(Value, u64), BookError> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let doc = load(&path_of(data))?;
    Ok(doc
        .prefs
        .get(name)
        .map_or_else(|| (empty(name), 0), |e| (e.value.clone(), e.revision)))
}

/// Write `value` as `name` if `expected` is its revision now; the new revision.
pub fn set(
    data: &Path,
    name: &str,
    expected: u64,
    value: Value,
) -> Result<Result<u64, Refused>, BookError> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = path_of(data);
    let mut doc = load(&path)?;
    let now = doc.prefs.get(name).map_or(0, |e| e.revision);
    if now != expected {
        return Ok(Err(Refused(
            409,
            "revision_conflict",
            format!("the preference is at revision {now}"),
        )));
    }
    let revision = now + 1;
    doc.prefs.insert(name.to_owned(), Entry { value, revision });
    let bytes =
        serde_json::to_vec_pretty(&doc).map_err(|e| BookError::Io(std::io::Error::other(e)))?;
    crate::platform::write_private_file(&path, &bytes).map_err(BookError::Io)?;
    Ok(Ok(revision))
}

fn bad(message: impl Into<String>) -> Refused {
    Refused(400, "invalid_request", message.into())
}

/// One pin's id: 1 to [`PIN_MAX`] bytes of ASCII letters, digits, `_ . : -`.
pub fn pin_ok(s: &str) -> bool {
    (1..=PIN_MAX).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b':' | b'-'))
}

/// `{"type":"prefs_set","name":<pins name>,"expected_revision":n,"value":[id …]}`: the name,
/// the revision and the list (in the person's order: 0 to [`PINS_MAX`] ids, each [`pin_ok`],
/// none twice).
pub fn parse_set(body: &Value) -> Result<(&'static str, u64, Value), Refused> {
    let obj = body
        .as_object()
        .ok_or_else(|| bad("body must be an object"))?;
    for k in obj.keys() {
        if !matches!(k.as_str(), "type" | "name" | "expected_revision" | "value") {
            return Err(bad(format!("unknown field {k}")));
        }
    }
    let name = obj
        .get("name")
        .and_then(Value::as_str)
        .and_then(|n| NAMES.iter().find(|x| **x == n).copied())
        .ok_or_else(|| Refused(404, "pref_not_found", "no such preference".into()))?;
    let expected = obj
        .get("expected_revision")
        .and_then(Value::as_u64)
        .ok_or_else(|| bad("expected_revision is required"))?;
    let value = obj.get("value").ok_or_else(|| bad("value is required"))?;
    let checked = match name {
        CHATBAR => chatbar_ok(value),
        WX => wx_ok(value),
        HOSTBAR => hostbar_ok(value),
        HOSTBAR_LOOK => hostbar_look_ok(value),
        AI_SLOTS => ai_slots_ok(value),
        SEAT_COLORS => seat_colors_ok(value),
        LANG => lang_ok(value),
        QA_BOARD => qa_board_ok(value),
        QA_AUTOHIDE => qa_autohide_ok(value),
        ASK_CARD => ask_card_ok(value),
        GHOST_MUTE => ghost_mute_ok(value),
        LEFTCOL => leftcol_ok(value),
        ANNBAR => annbar_ok(value),
        PINS_AI | PINS_PROJECT => pins_ok(value),
        _ => Err(bad("no such preference")),
    };
    checked.map(|()| (name, expected, value.clone()))
}

/// The keys of `v`, exactly `keys` (each there, no other).
fn exactly<'a>(v: &'a Value, keys: &[&str]) -> Result<&'a serde_json::Map<String, Value>, Refused> {
    let o = v
        .as_object()
        .ok_or_else(|| bad(format!("value is {{{}}}", keys.join(", "))))?;
    if o.len() != keys.len() || !keys.iter().all(|k| o.contains_key(*k)) {
        return Err(bad(format!("value has exactly {}", keys.join(", "))));
    }
    Ok(o)
}

/// A list of ids, each `ok`, none twice in `seen` (shared across lists when one is given).
fn ids_in<'a>(
    v: &'a Value,
    ok: fn(&str) -> bool,
    seen: &mut std::collections::HashSet<&'a str>,
    what: &str,
) -> Result<usize, Refused> {
    let list = v
        .as_array()
        .ok_or_else(|| bad(format!("{what} is a list")))?;
    for x in list {
        let one = x
            .as_str()
            .filter(|s| ok(s))
            .ok_or_else(|| bad(format!("an id in {what} is not one")))?;
        if !seen.insert(one) {
            return Err(bad("an id is listed once"));
        }
    }
    Ok(list.len())
}

/// A host's name (as `/api/v1/hosts`): 1 to 64 bytes of ASCII letters, digits, `_ . -`.
pub fn host_ok(s: &str) -> bool {
    (1..=PIN_MAX).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

/// `chatbar`: `{fix, line, open}`; fix and line lists of ids ([`pin_ok`]), [`ROW_MAX`] in all,
/// none twice across both; open a bool.
fn chatbar_ok(v: &Value) -> Result<(), Refused> {
    let o = exactly(v, &["fix", "line", "open"])?;
    let mut seen = std::collections::HashSet::new();
    let n = ids_in(&o["fix"], pin_ok, &mut seen, "fix")?
        + ids_in(&o["line"], pin_ok, &mut seen, "line")?;
    if n > ROW_MAX {
        return Err(bad(format!("at most {ROW_MAX} in fix and line")));
    }
    if !o["open"].is_boolean() {
        return Err(bad("open is true or false"));
    }
    Ok(())
}

/// `wx`: `{place, auto}`, each a city code (1 to [`CITY_MAX`] bytes, no control character) or
/// null.
fn wx_ok(v: &Value) -> Result<(), Refused> {
    let o = exactly(v, &["place", "auto"])?;
    for k in ["place", "auto"] {
        let ok = match &o[k] {
            Value::Null => true,
            Value::String(c) => {
                (1..=CITY_MAX).contains(&c.len()) && !c.chars().any(char::is_control)
            }
            _ => false,
        };
        if !ok {
            return Err(bad(format!("{k} is a city code or null")));
        }
    }
    Ok(())
}

/// `annbar`: `{x, y}`, each a whole number 0 to [`ANNBAR_MAX`].
fn annbar_ok(v: &Value) -> Result<(), Refused> {
    let o = exactly(v, &["x", "y"])?;
    for k in ["x", "y"] {
        if !o[k].as_u64().is_some_and(|n| n <= ANNBAR_MAX) {
            return Err(bad(format!("{k} is a whole number 0 to {ANNBAR_MAX}")));
        }
    }
    Ok(())
}

/// `leftcol`: `{shared, stopped, quiet}`: shared and stopped `open` or `fold`; quiet a list of
/// 5-character `[0-9a-z]` seat codes, at most [`HOMES_MAX`], none twice.
fn leftcol_ok(v: &Value) -> Result<(), Refused> {
    let o = exactly(v, &["shared", "stopped", "quiet"])?;
    for k in ["shared", "stopped"] {
        if !matches!(o[k].as_str(), Some("open" | "fold")) {
            return Err(bad(format!("{k} is open or fold")));
        }
    }
    let quiet = o["quiet"]
        .as_array()
        .ok_or_else(|| bad("quiet is a list"))?;
    if quiet.len() > HOMES_MAX {
        return Err(bad(format!("at most {HOMES_MAX} in quiet")));
    }
    let mut seen = std::collections::HashSet::new();
    for c in quiet {
        let code = c.as_str().filter(|c| {
            c.len() == 5
                && c.bytes()
                    .all(|b| b.is_ascii_digit() || b.is_ascii_lowercase())
        });
        let Some(code) = code else {
            return Err(bad("a quiet entry is 5 of 0-9 a-z"));
        };
        if !seen.insert(code) {
            return Err(bad("a quiet entry is listed once"));
        }
    }
    Ok(())
}

/// `ask_card`: `{on}`, true or false.
fn ask_card_ok(v: &Value) -> Result<(), Refused> {
    let o = exactly(v, &["on"])?;
    match o["on"].is_boolean() {
        true => Ok(()),
        false => Err(bad("on is true or false")),
    }
}

/// `qa_autohide`: `{sec}`: 0 (never), or a whole number [`QA_AUTOHIDE_MIN`] to
/// [`QA_AUTOHIDE_MAX`].
fn qa_autohide_ok(v: &Value) -> Result<(), Refused> {
    let o = exactly(v, &["sec"])?;
    let sec = o["sec"].as_u64();
    let never = sec == Some(0);
    let within = sec.is_some_and(|n| (QA_AUTOHIDE_MIN..=QA_AUTOHIDE_MAX).contains(&n));
    if !(never || within) {
        return Err(bad(format!(
            "sec is 0 (never) or a whole number {QA_AUTOHIDE_MIN} to {QA_AUTOHIDE_MAX}"
        )));
    }
    Ok(())
}

/// `ghost_mute`: `{seats, outside}`. `seats` maps a 2.0 seat id (`seat_` and 16 lowercase hex)
/// to the kinds muted for it, each one of [`crate::ghost::KIND_WORDS`], none twice; `outside`
/// lists bare program names (no `/`, `\`, control character), none twice.
pub(crate) fn ghost_mute_ok(v: &Value) -> Result<(), Refused> {
    let o = exactly(v, &["seats", "outside"])?;
    let seats = o["seats"]
        .as_object()
        .ok_or_else(|| bad("seats is {seat id: [kind]}"))?;
    if seats.len() > GHOST_MUTE_SEATS_MAX {
        return Err(bad(format!(
            "seats has at most {GHOST_MUTE_SEATS_MAX} entries"
        )));
    }
    for (id, kinds) in seats {
        let hex = id.strip_prefix("seat_").unwrap_or_default();
        let id_ok = hex.len() == 16
            && hex
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if !id_ok {
            return Err(bad("a seats key is a seat id"));
        }
        let list = kinds
            .as_array()
            .ok_or_else(|| bad("a seat's kinds are a list"))?;
        let mut seen = std::collections::HashSet::new();
        for k in list {
            let k = k
                .as_str()
                .filter(|k| crate::ghost::KIND_WORDS.contains(k))
                .ok_or_else(|| {
                    bad("a kind is stuck, stuck_says_wait, no_reach, no_wake or idle")
                })?;
            if !seen.insert(k) {
                return Err(bad("a kind is there once"));
            }
        }
    }
    let outside = o["outside"]
        .as_array()
        .ok_or_else(|| bad("outside is a list of program names"))?;
    if outside.len() > GHOST_MUTE_OUTSIDE_MAX {
        return Err(bad(format!(
            "outside has at most {GHOST_MUTE_OUTSIDE_MAX} names"
        )));
    }
    let mut names = std::collections::HashSet::new();
    for n in outside {
        let n = n
            .as_str()
            .filter(|n| {
                !n.is_empty()
                    && n.len() <= GHOST_MUTE_NAME_MAX
                    && !n.chars().any(|c| c == '/' || c == '\\' || c.is_control())
            })
            .ok_or_else(|| bad("an outside name is a bare program name"))?;
        if !names.insert(n) {
            return Err(bad("an outside name is there once"));
        }
    }
    Ok(())
}

/// `qa_board`: `{pin, tab, per}`: pin true or false, tab `seat` or `all`, per 5, 10 or 20.
fn qa_board_ok(v: &Value) -> Result<(), Refused> {
    let o = exactly(v, &["pin", "tab", "per"])?;
    if !o["pin"].is_boolean() {
        return Err(bad("pin is true or false"));
    }
    if !matches!(o["tab"].as_str(), Some("seat" | "all")) {
        return Err(bad("tab is seat or all"));
    }
    if !matches!(o["per"].as_u64(), Some(5 | 10 | 20)) {
        return Err(bad("per is 5, 10 or 20"));
    }
    Ok(())
}

/// `hostbar`: `{open, fix, order, style}`; fix null (never arranged) or a list of host names,
/// order a list of them, each at most [`ROW_MAX`] and none twice; style `v` or `h`.
fn hostbar_ok(v: &Value) -> Result<(), Refused> {
    let o = exactly(v, &["open", "fix", "order", "style"])?;
    if !o["open"].is_boolean() {
        return Err(bad("open is true or false"));
    }
    if !o["fix"].is_null() && ids_in(&o["fix"], host_ok, &mut Default::default(), "fix")? > ROW_MAX
    {
        return Err(bad(format!("at most {ROW_MAX} in fix")));
    }
    if ids_in(&o["order"], host_ok, &mut Default::default(), "order")? > ROW_MAX {
        return Err(bad(format!("at most {ROW_MAX} in order")));
    }
    if !matches!(o["style"].as_str(), Some("v" | "h")) {
        return Err(bad("style is v or h"));
    }
    Ok(())
}

/// `hostbar_look`: each of [`LOOK_INTS`] a whole number in its bounds; `pos` `l` / `c` / `r`,
/// `lean` `l` / `n` / `r`; `sofa` true or false; `color` `""` (the theme's) or `#rrggbb`.
fn hostbar_look_ok(v: &Value) -> Result<(), Refused> {
    let o = exactly(
        v,
        &[
            "size", "zoom", "gap", "pos", "lean", "deg", "sofa", "thick", "color", "speed",
        ],
    )?;
    for (k, lo, hi) in LOOK_INTS {
        if !o[k].as_u64().is_some_and(|n| (lo..=hi).contains(&n)) {
            return Err(bad(format!("{k} is a whole number {lo} to {hi}")));
        }
    }
    if !matches!(o["pos"].as_str(), Some("l" | "c" | "r")) {
        return Err(bad("pos is l, c or r"));
    }
    if !matches!(o["lean"].as_str(), Some("l" | "n" | "r")) {
        return Err(bad("lean is l, n or r"));
    }
    if !o["sofa"].is_boolean() {
        return Err(bad("sofa is true or false"));
    }
    if !o["color"].as_str().is_some_and(look_color_ok) {
        return Err(bad("color is \"\" or #rrggbb"));
    }
    Ok(())
}

/// `""`, or `#` and six of `0-9 a-f` (lower case, as the page's colour picker gives).
fn look_color_ok(c: &str) -> bool {
    c.is_empty()
        || (c.len() == 7
            && c.starts_with('#')
            && c.bytes()
                .skip(1)
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}

/// A seat's code as the page shows it (`@9ad07`, without the `@`): 5 of `0-9 a-f`.
fn seat_code_ok(s: &str) -> bool {
    s.len() == 5
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// `seat_colors`: `{"<seat code>": 0..=11}`, at most [`HOMES_MAX`] seats.
fn seat_colors_ok(v: &Value) -> Result<(), Refused> {
    let o = v
        .as_object()
        .ok_or_else(|| bad("value is {\"<seat code>\": 0..11}"))?;
    if o.len() > HOMES_MAX {
        return Err(bad(format!("at most {HOMES_MAX} seats")));
    }
    for (k, c) in o {
        if !seat_code_ok(k) {
            return Err(bad("a key is a seat's 5-character code (0-9 a-f)"));
        }
        if !c.as_u64().is_some_and(|c| c <= COLORS_LAST) {
            return Err(bad(format!("a colour is a whole number 0..{COLORS_LAST}")));
        }
    }
    Ok(())
}

/// A language's name: 1 to [`LANG_NAME_MAX`] characters, trimmed already, none a character
/// a page or window would drop or hide ([`aib_approve::text::is_bad_char`]).
fn lang_name_ok(n: &str) -> bool {
    (1..=LANG_NAME_MAX).contains(&n.chars().count())
        && n.trim() == n
        && !n.chars().any(aib_approve::text::is_bad_char)
}

/// `lang`: `{v, add}`. `v`: one of [`LANGS`], or `x:` and a language's name
/// ([`lang_name_ok`]), at most [`LANG_V_MAX`] bytes. `add`: at most [`LANG_ADD_MAX`] of
/// `{n, st, by?}`, `n` a language's name (none twice), `st` `none` / `draft` / `on`, `by` 1 to
/// [`LANG_BY_MAX`] of `0-9 a-z` when there.
fn lang_ok(v: &Value) -> Result<(), Refused> {
    let o = exactly(v, &["v", "add"])?;
    let lang = o["v"].as_str().unwrap_or_default();
    let named = lang.strip_prefix("x:").is_some_and(lang_name_ok);
    if lang.len() > LANG_V_MAX || !(LANGS.contains(&lang) || named) {
        return Err(bad(format!(
            "v is one of {} or x:<a language's name>",
            LANGS.join(" ")
        )));
    }
    let list = o["add"].as_array().ok_or_else(|| bad("add is a list"))?;
    if list.len() > LANG_ADD_MAX {
        return Err(bad(format!("at most {LANG_ADD_MAX} in add")));
    }
    let mut seen = std::collections::HashSet::new();
    for a in list {
        let e = a
            .as_object()
            .ok_or_else(|| bad("an entry of add is {n, st, by?}"))?;
        if !e.keys().all(|k| matches!(k.as_str(), "n" | "st" | "by")) {
            return Err(bad("an entry of add has n, st and by only"));
        }
        let n = e
            .get("n")
            .and_then(Value::as_str)
            .filter(|n| lang_name_ok(n));
        let Some(n) = n else {
            return Err(bad(format!(
                "n is a language's name, 1-{LANG_NAME_MAX} characters"
            )));
        };
        if !seen.insert(n) {
            return Err(bad("a language is listed once"));
        }
        if !matches!(
            e.get("st").and_then(Value::as_str),
            Some("none" | "draft" | "on")
        ) {
            return Err(bad("st is none, draft or on"));
        }
        let by_ok = match e.get("by") {
            None => true,
            Some(b) => b.as_str().is_some_and(|b| {
                (1..=LANG_BY_MAX).contains(&b.len())
                    && b.bytes()
                        .all(|c| c.is_ascii_digit() || c.is_ascii_lowercase())
            }),
        };
        if !by_ok {
            return Err(bad(format!("by is 1-{LANG_BY_MAX} of 0-9 a-z")));
        }
    }
    Ok(())
}

/// A slot's id as the page makes it: `s` and 6 of `a-z 0-9`.
fn slot_id_ok(s: &str) -> bool {
    s.len() == 7
        && s.starts_with('s')
        && s.bytes()
            .skip(1)
            .all(|b| b.is_ascii_digit() || b.is_ascii_lowercase())
}

/// A slot's icon: none (`""`), a built-in one's id (1 to 32 of `a-z 0-9 _ -`, a letter first) or
/// a kept one's (`h:` and its SHA-256, [`crate::slot_icons`]).
fn icon_ok(s: &str) -> bool {
    s.is_empty()
        || s.strip_prefix("h:").is_some_and(crate::slot_icons::sha_ok)
        || ((1..=32).contains(&s.len())
            && s.starts_with(|c: char| c.is_ascii_lowercase())
            && s.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-')))
}

/// A slot's color: one of the ten (0 to 9) or its own `#rrggbb`.
fn color_ok(v: &Value) -> bool {
    v.as_u64().is_some_and(|n| n <= 9)
        || v.as_str().is_some_and(|s| {
            s.len() == 7 && s.starts_with('#') && s.bytes().skip(1).all(|b| b.is_ascii_hexdigit())
        })
}

/// `ai_slots`: `{slots, order, home}`. slots at most [`SLOTS_MAX`], each `{id, name, icon, color,
/// stay, anim}` (an id once, a name 1 to [`SLOT_NAME_MAX`] characters with no control character,
/// [`icon_ok`], [`color_ok`], stay a bool, anim one of [`ANIMS`]); order `you` first, then states
/// and slots' ids, each once; home a seat's short code (5 lowercase hex) to a slot's id, at most
/// [`HOMES_MAX`].
/// A slot's keys: the six it always has, and `desc` / `auto` when written (no other).
fn slot_keys(v: &Value) -> Result<&serde_json::Map<String, Value>, Refused> {
    const MUST: [&str; 6] = ["id", "name", "icon", "color", "stay", "anim"];
    const MAY: [&str; 2] = ["desc", "auto"];
    let o = v
        .as_object()
        .ok_or_else(|| bad("a slot is {id, name, icon, color, stay, anim, desc?, auto?}"))?;
    if !MUST.iter().all(|k| o.contains_key(*k))
        || !o
            .keys()
            .all(|k| MUST.contains(&k.as_str()) || MAY.contains(&k.as_str()))
    {
        return Err(bad(
            "a slot has id, name, icon, color, stay, anim, and desc / auto only",
        ));
    }
    Ok(o)
}

fn ai_slots_ok(v: &Value) -> Result<(), Refused> {
    let o = exactly(v, &["slots", "order", "home"])?;
    let slots = o["slots"]
        .as_array()
        .ok_or_else(|| bad("slots is a list"))?;
    if slots.len() > SLOTS_MAX {
        return Err(bad(format!("at most {SLOTS_MAX} slots")));
    }
    let mut ids = std::collections::HashSet::new();
    for one in slots {
        // 39ac5 12-17 (Andy 18:1x): desc and auto are optional; a slot written before has
        // neither and is taken as it is
        let s = slot_keys(one)?;
        let id = s["id"]
            .as_str()
            .filter(|x| slot_id_ok(x))
            .ok_or_else(|| bad("a slot's id is s and 6 of a-z 0-9"))?;
        if !ids.insert(id) {
            return Err(bad("a slot's id is listed once"));
        }
        let named = s["name"].as_str().is_some_and(|n| {
            (1..=SLOT_NAME_MAX).contains(&n.chars().count()) && !n.chars().any(char::is_control)
        });
        if !named {
            return Err(bad(format!(
                "a slot's name is 1 to {SLOT_NAME_MAX} characters"
            )));
        }
        if !s["icon"].as_str().is_some_and(icon_ok) {
            return Err(bad(
                "a slot's icon is \"\", a built-in one's id or h: and its SHA-256",
            ));
        }
        if !color_ok(&s["color"]) {
            return Err(bad("a slot's color is 0 to 9 or #rrggbb"));
        }
        if !s["stay"].is_boolean() {
            return Err(bad("stay is true or false"));
        }
        if !s["anim"].as_str().is_some_and(|a| ANIMS.contains(&a)) {
            return Err(bad("anim is hover, busy or always"));
        }
        let desc_ok = match s.get("desc") {
            None => true,
            Some(d) => d.as_str().is_some_and(|d| {
                d.chars().count() <= SLOT_DESC_MAX && !d.chars().any(char::is_control)
            }),
        };
        if !desc_ok {
            return Err(bad(format!(
                "a slot's desc is 0 to {SLOT_DESC_MAX} characters, no control character"
            )));
        }
        if s.get("auto").is_some_and(|a| !a.is_boolean()) {
            return Err(bad("auto is true or false"));
        }
    }
    let order = o["order"]
        .as_array()
        .ok_or_else(|| bad("order is a list"))?;
    if order.first().and_then(Value::as_str) != Some("you") {
        return Err(bad("order starts with you"));
    }
    let mut seen = std::collections::HashSet::new();
    for x in order {
        let k = x
            .as_str()
            .filter(|k| STATES.contains(k) || ids.contains(k))
            .ok_or_else(|| bad("an entry of order is a state or a slot's id"))?;
        if !seen.insert(k) {
            return Err(bad("an entry of order is listed once"));
        }
    }
    let home = o["home"]
        .as_object()
        .ok_or_else(|| bad("home is {seat: slot}"))?;
    if home.len() > HOMES_MAX {
        return Err(bad(format!("at most {HOMES_MAX} homes")));
    }
    for (seat, slot) in home {
        let short = seat.len() == 5
            && seat
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        // "-": taken out by hand, never put in a slot on its own (39ac5 12-17)
        if !short
            || !slot
                .as_str()
                .is_some_and(|x| x == HOME_OUT || ids.contains(x))
        {
            return Err(bad("home maps a seat's short code to a slot's id or -"));
        }
    }
    Ok(())
}

/// A pin list: 0 to [`PINS_MAX`] ids, each [`pin_ok`], none twice.
fn pins_ok(v: &Value) -> Result<(), Refused> {
    let list = v
        .as_array()
        .ok_or_else(|| bad("value must be a list of ids"))?;
    if list.len() > PINS_MAX {
        return Err(bad(format!("at most {PINS_MAX} pins")));
    }
    let mut seen = std::collections::HashSet::new();
    for v in list {
        let id = v
            .as_str()
            .filter(|s| pin_ok(s))
            .ok_or_else(|| bad("a pin is 1-64 of A-Z a-z 0-9 _ . : -"))?;
        if !seen.insert(id) {
            return Err(bad("a pin is listed once"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;

    fn ask(name: &str, rev: u64, value: Value) -> Value {
        json!({"type": "prefs_set", "name": name, "expected_revision": rev, "value": value})
    }

    fn look() -> Value {
        json!({"size": 100, "zoom": 160, "gap": 12, "pos": "r", "lean": "l", "deg": 4,
            "sofa": true, "thick": 2, "color": "", "speed": 180})
    }

    /// SPEC-hostbar-look-9ad07-1217: the host row's look, every key, each in its bounds.
    #[test]
    fn the_host_row_look_takes_its_own_shape_only() {
        // The spec's bounds, written out here rather than read from LOOK_INTS, so a bound
        // changed in the code turns this red (HL2 survived when the test read LOOK_INTS).
        let spec: [(&str, u64, u64); 6] = [
            ("size", 80, 150),
            ("zoom", 100, 320),
            ("gap", 6, 28),
            ("deg", 1, 10),
            ("thick", 1, 3),
            ("speed", 60, 800),
        ];
        let mut goods = vec![look()];
        for (k, lo, hi) in spec {
            for n in [lo, hi] {
                let mut g = look();
                g[k] = json!(n);
                goods.push(g);
            }
        }
        for (k, v) in [
            ("pos", json!("l")),
            ("pos", json!("c")),
            ("lean", json!("n")),
            ("lean", json!("r")),
            ("sofa", json!(false)),
            ("color", json!("#0a1b2c")),
        ] {
            let mut g = look();
            g[k] = v;
            goods.push(g);
        }
        for good in goods {
            assert!(
                parse_set(&ask(HOSTBAR_LOOK, 0, good.clone())).is_ok(),
                "reason: look_refused {good}"
            );
        }
        let mut bads = Vec::new();
        for (k, lo, hi) in spec {
            for v in [json!(lo - 1), json!(hi + 1), json!(2.5), json!("100")] {
                let mut b = look();
                b[k] = v;
                bads.push(b);
            }
            let mut b = look();
            b.as_object_mut().unwrap().remove(k);
            bads.push(b);
        }
        for (k, v) in [
            ("pos", json!("x")),
            ("lean", json!("c")),
            ("sofa", json!("yes")),
            ("color", json!("#0A1B2C")),
            ("color", json!("#0a1b2")),
            ("color", json!("0a1b2c0")),
            ("color", json!("red")),
            ("color", Value::Null),
        ] {
            let mut b = look();
            b[k] = v;
            bads.push(b);
        }
        let mut extra = look();
        extra["x"] = json!(1);
        bads.push(extra);
        for bad in bads {
            assert!(
                parse_set(&ask(HOSTBAR_LOOK, 0, bad.clone())).is_err(),
                "reason: look_taken {bad}"
            );
        }
    }

    /// 18992 12-17 (going back a version): the look is its own name; `hostbar` keeps its four
    /// keys, and a look written beside it is kept on the older names' writes.
    #[test]
    fn the_look_is_its_own_name_so_an_older_hostbar_still_saves() {
        let row = json!({"open": true, "fix": null, "order": ["h1"], "style": "h"});
        let mut with_look = row.clone();
        with_look["look"] = look();
        assert!(
            parse_set(&ask(HOSTBAR, 0, with_look)).is_err(),
            "reason: look_inside_hostbar"
        );
        let d = tempfile::tempdir().unwrap();
        let data = d.path();
        assert_eq!(get(data, HOSTBAR_LOOK).unwrap(), (json!({}), 0));
        assert_eq!(set(data, HOSTBAR_LOOK, 0, look()).unwrap(), Ok(1));
        assert_eq!(set(data, HOSTBAR, 0, row.clone()).unwrap(), Ok(1));
        assert_eq!(get(data, HOSTBAR_LOOK).unwrap(), (look(), 1));
        assert_eq!(get(data, HOSTBAR).unwrap(), (row, 1));
    }

    /// b58db / 9ad07 12-17: the note bar's place, whole pixels 0 to 10000, nothing else.
    #[test]
    fn the_note_bar_place_takes_its_own_shape_only() {
        for good in [json!({"x": 0, "y": 0}), json!({"x": 10000, "y": 37})] {
            assert!(
                parse_set(&ask(ANNBAR, 0, good.clone())).is_ok(),
                "reason: place_refused {good}"
            );
        }
        for bad in [
            json!({"x": 10001, "y": 0}),
            json!({"x": -1, "y": 0}),
            json!({"x": 1.5, "y": 0}),
            json!({"x": 1}),
            json!({"x": 1, "y": 2, "z": 3}),
        ] {
            assert!(
                parse_set(&ask(ANNBAR, 0, bad.clone())).is_err(),
                "reason: place_taken {bad}"
            );
        }
    }

    /// 9ad07 / 39ac5 12-18: 問答's hiding, 0 or 3 to 300 whole seconds, both ends, nothing
    /// else; its own name, so qa_board stays as it was.
    #[test]
    fn ghost_mute_takes_seat_ids_with_known_kinds_and_bare_program_names() {
        let id = "seat_0123456789abcdef";
        let ok = |v: Value| ghost_mute_ok(&v).is_ok();
        assert!(ok(
            json!({"seats": {id: ["idle", "no_wake"]}, "outside": ["claude"]})
        ));
        assert!(ok(json!({"seats": {}, "outside": []})));
        assert!(!ok(json!({"seats": {}})), "reason: outside_missing_taken");
        assert!(
            !ok(json!({"seats": {"seat_x": ["idle"]}, "outside": []})),
            "reason: bad_id_taken"
        );
        assert!(
            !ok(json!({"seats": {id: ["sleepy"]}, "outside": []})),
            "reason: unknown_kind_taken"
        );
        assert!(
            !ok(json!({"seats": {id: ["idle", "idle"]}, "outside": []})),
            "reason: kind_twice_taken"
        );
        for bad_name in ["/usr/bin/claude", "C:\\x\\codex.exe", "", "a\nb"] {
            assert!(
                !ok(json!({"seats": {}, "outside": [bad_name]})),
                "reason: path_taken {bad_name:?}"
            );
        }
        assert!(
            !ok(json!({"seats": {}, "outside": ["claude", "claude"]})),
            "reason: name_twice_taken"
        );
        let many: Vec<String> = (0..=GHOST_MUTE_OUTSIDE_MAX)
            .map(|n| format!("p{n}"))
            .collect();
        assert!(
            !ok(json!({"seats": {}, "outside": many})),
            "reason: too_many_taken"
        );
        assert!(NAMES.contains(&GHOST_MUTE));
    }

    #[test]
    fn the_qa_autohide_takes_0_or_3_to_300_seconds_only() {
        for good in [0, 3, 10, 300] {
            assert!(
                parse_set(&ask(QA_AUTOHIDE, 0, json!({"sec": good}))).is_ok(),
                "reason: autohide_refused {good}"
            );
        }
        for bad in [
            json!({"sec": 1}),
            json!({"sec": 2}),
            json!({"sec": 301}),
            json!({"sec": -1}),
            json!({"sec": 1.5}),
            json!({"sec": "10"}),
            json!({"sec": null}),
            json!({}),
            json!({"sec": 10, "on": true}),
            json!(10),
        ] {
            assert!(
                parse_set(&ask(QA_AUTOHIDE, 0, bad.clone())).is_err(),
                "reason: autohide_taken {bad}"
            );
        }
        assert!(
            parse_set(&ask(
                QA_BOARD,
                0,
                json!({"pin": true, "tab": "seat", "per": 10, "sec": 10})
            ))
            .is_err(),
            "reason: autohide_inside_qa_board"
        );
        let d = tempfile::tempdir().unwrap();
        assert_eq!(
            set(d.path(), QA_AUTOHIDE, 0, json!({"sec": 30})).unwrap(),
            Ok(1)
        );
        assert_eq!(
            get(d.path(), QA_AUTOHIDE).unwrap(),
            (json!({"sec": 30}), 1),
            "reason: autohide_not_kept"
        );
    }

    /// b58db 12-17 (Andy 18:1x): the left column's folds, their own shape only.
    #[test]
    fn the_left_column_folds_take_their_own_shape_only() {
        let many: Vec<String> = (0..=HOMES_MAX).map(|i| format!("{i:05}")).collect();
        let fine: Vec<String> = (0..HOMES_MAX).map(|i| format!("{i:05}")).collect();
        for good in [
            json!({"shared": "open", "stopped": "fold", "quiet": ["18992", "9ad07"]}),
            json!({"shared": "fold", "stopped": "open", "quiet": []}),
            json!({"shared": "fold", "stopped": "open", "quiet": fine}),
        ] {
            assert!(
                parse_set(&ask(LEFTCOL, 0, good.clone())).is_ok(),
                "reason: folds_refused {good}"
            );
        }
        for bad in [
            json!({"shared": "open", "stopped": "fold"}),
            json!({"shared": "shut", "stopped": "fold", "quiet": []}),
            json!({"shared": "open", "stopped": true, "quiet": []}),
            json!({"shared": "open", "stopped": "fold", "quiet": ["18992", "18992"]}),
            json!({"shared": "open", "stopped": "fold", "quiet": ["1899"]}),
            json!({"shared": "open", "stopped": "fold", "quiet": ["9AD07"]}),
            json!({"shared": "open", "stopped": "fold", "quiet": many}),
            json!({"shared": "open", "stopped": "fold", "quiet": [], "x": 1}),
        ] {
            assert!(
                parse_set(&ask(LEFTCOL, 0, bad.clone())).is_err(),
                "reason: folds_taken {bad}"
            );
        }
    }

    /// 39ac5 12-17 (問答 r44): the board's pin, tab and page size, its own shape only.
    #[test]
    fn the_qa_board_takes_its_own_shape_only() {
        let ok = json!({"pin": true, "tab": "all", "per": 10});
        assert!(
            parse_set(&ask(QA_BOARD, 0, ok)).is_ok(),
            "reason: board_refused"
        );
        for bad in [
            json!({"pin": true, "tab": "all"}),
            json!({"pin": "yes", "tab": "all", "per": 10}),
            json!({"pin": true, "tab": "mine", "per": 10}),
            json!({"pin": true, "tab": "seat", "per": 7}),
            json!({"pin": true, "tab": "seat", "per": 10, "x": 1}),
        ] {
            assert!(
                parse_set(&ask(QA_BOARD, 0, bad.clone())).is_err(),
                "reason: board_taken {bad}"
            );
        }
    }

    /// afb95 REVIEW-batch-1216 2②: the act's gate reads NAMES, so every name kept here (one
    /// added later too) is set by the built-in page in this pairing only.
    #[test]
    fn every_name_kept_here_is_set_by_the_built_in_page_only() {
        let src = include_str!("seat_input.rs").replace("\r\n", "\n");
        let at = src
            .find(concat!("Some(crate::contacts_api::", "PREFS_SET) => {"))
            .unwrap();
        let arm = &src[at..at + src[at..].find("\n        }\n").unwrap()];
        assert!(
            arm.contains(concat!(
                ".is_some_and(|n| crate::page_prefs::",
                "NAMES.contains(&n));"
            )),
            "reason: gate_not_by_names"
        );
        assert!(
            arm.contains(concat!(
                "if page.carried || held_as_user_page(",
                "&page).await {"
            )),
            "reason: gate_lets_pages_write"
        );
    }

    /// A pin list is kept in the person's order, by revision; a stale revision is 409 and
    /// changes nothing; the two lists are apart; a broken file is never overwritten.
    #[test]
    fn the_pins_are_kept_in_order_by_revision_and_a_broken_file_is_left() {
        let d = tempfile::tempdir().unwrap();
        let data = d.path();
        assert_eq!(
            get(data, PINS_AI).unwrap(),
            (json!([]), 0),
            "reason: not_empty_at_0"
        );
        let (n, rev, v) = parse_set(&ask(PINS_AI, 0, json!(["un0eba", "p-2"]))).unwrap();
        assert_eq!(set(data, n, rev, v).unwrap().unwrap(), 1);
        assert_eq!(
            get(data, PINS_AI).unwrap(),
            (json!(["un0eba", "p-2"]), 1),
            "reason: order_or_revision"
        );
        // the other order is another value
        let (n, rev, v) = parse_set(&ask(PINS_AI, 1, json!(["p-2", "un0eba"]))).unwrap();
        assert_eq!(set(data, n, rev, v).unwrap().unwrap(), 2);
        assert_eq!(get(data, PINS_AI).unwrap().0, json!(["p-2", "un0eba"]));
        // a stale revision: 409, nothing changed
        let r = set(data, PINS_AI, 1, json!([])).unwrap();
        assert!(
            matches!(&r, Err(Refused(409, "revision_conflict", _))),
            "reason: stale_written {r:?}"
        );
        assert_eq!(get(data, PINS_AI).unwrap().1, 2, "reason: stale_changed");
        // the project list is its own
        assert_eq!(
            get(data, PINS_PROJECT).unwrap(),
            (json!([]), 0),
            "reason: lists_shared"
        );
        // a name of a later aibd is kept on a write
        let raw = std::fs::read_to_string(data.join(FILE)).unwrap();
        let mut doc: Value = serde_json::from_str(&raw).unwrap();
        doc["prefs"]["later_name"] = json!({"value": {"x": 1}, "revision": 3});
        std::fs::write(data.join(FILE), doc.to_string()).unwrap();
        set(data, PINS_PROJECT, 0, json!(["proj.a"]))
            .unwrap()
            .unwrap();
        let after: Value =
            serde_json::from_str(&std::fs::read_to_string(data.join(FILE)).unwrap()).unwrap();
        assert_eq!(
            after["prefs"]["later_name"]["revision"], 3,
            "reason: later_name_lost"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(data.join(FILE))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o077, 0, "reason: readable_by_others {mode:o}");
        }
        // broken: 503 kind, left as it is
        std::fs::write(data.join(FILE), "{not json").unwrap();
        assert!(matches!(get(data, PINS_AI), Err(BookError::Unreadable(_))));
        assert!(matches!(
            set(data, PINS_AI, 2, json!([])),
            Err(BookError::Unreadable(_))
        ));
        assert_eq!(
            std::fs::read_to_string(data.join(FILE)).unwrap(),
            "{not json",
            "reason: broken_overwritten"
        );
    }

    /// b58db 12-16: chatbar, wx and hostbar take their own shape only: every key, no other, ids
    /// of their kind each once, the row's limit.
    #[test]
    fn the_page_rows_take_their_shape_only() {
        let bar =
            |fix: Value, line: Value, open: Value| json!({"fix": fix, "line": line, "open": open});
        let host = |fix: Value, order: Value, style: &str| json!({"open": true, "fix": fix, "order": order, "style": style});
        let ids = |n: usize| (0..n).map(|i| format!("g:{i}")).collect::<Vec<_>>();
        let names = |n: usize| (0..n).map(|i| format!("h-{i}")).collect::<Vec<_>>();
        for (name, value) in [
            (
                CHATBAR,
                bar(json!(["g:mem"]), json!(["calendar"]), json!(true)),
            ),
            (
                CHATBAR,
                bar(json!(ids(40)), json!(ids(64)[40..].to_vec()), json!(false)),
            ),
            (WX, json!({"place": "臺北市", "auto": null})),
            (WX, json!({"place": null, "auto": null})),
            (HOSTBAR, host(json!(null), json!(["h-a", "h.b_c"]), "v")),
            (HOSTBAR, host(json!(names(64)), json!(names(64)), "h")),
        ] {
            assert!(
                parse_set(&ask(name, 0, value.clone())).is_ok(),
                "reason: good_refused {name} {value}"
            );
        }
        for (name, value) in [
            // chatbar: a key missing or more, an id twice (across both), over the row, not a bool
            (CHATBAR, json!({"fix": [], "line": []})),
            (
                CHATBAR,
                json!({"fix": [], "line": [], "open": true, "v": 2}),
            ),
            (
                CHATBAR,
                bar(json!(["g:mem"]), json!(["g:mem"]), json!(true)),
            ),
            (
                CHATBAR,
                bar(json!(ids(40)), json!(ids(65)[40..].to_vec()), json!(true)),
            ),
            (CHATBAR, bar(json!(["a b"]), json!([]), json!(true))),
            (CHATBAR, bar(json!([]), json!([]), json!(1))),
            (CHATBAR, json!({})),
            // wx: a position, a control character, too long, a number
            (WX, json!({"place": "臺北市", "auto": null, "lat": 25.03})),
            (WX, json!({"place": "臺北\n市", "auto": null})),
            (WX, json!({"place": "x".repeat(CITY_MAX + 1), "auto": null})),
            (WX, json!({"place": 7, "auto": null})),
            (WX, json!({"place": "", "auto": null})),
            // hostbar: a ':' in a name, twice, over, another style, open missing
            (HOSTBAR, host(json!(["h:a"]), json!([]), "v")),
            (HOSTBAR, host(json!(null), json!(["a", "a"]), "v")),
            (HOSTBAR, host(json!(null), json!(names(65)), "v")),
            (HOSTBAR, host(json!(null), json!([]), "grid")),
            (HOSTBAR, json!({"fix": null, "order": [], "style": "v"})),
        ] {
            let r = parse_set(&ask(name, 0, value.clone()));
            assert!(
                matches!(&r, Err(Refused(400, "invalid_request", _))),
                "reason: bad_shape_taken {name} {value} {r:?}"
            );
        }
    }

    /// 9ad07 / b58db 12-16 (ledger #1): seat_colors is `{"<5 of 0-9 a-f>": 0..=11}`, at most
    /// HOMES_MAX seats; nothing else. Never set: `{}` at revision 0.
    #[test]
    fn the_seat_colours_take_their_shape_only() {
        let many = |n: usize| -> Value {
            (0..n)
                .map(|i| (format!("{i:05x}"), json!(i % 12)))
                .collect::<serde_json::Map<_, _>>()
                .into()
        };
        for value in [
            json!({}),
            json!({"9ad07": 0, "18992": 11, "afb95": 5}),
            many(HOMES_MAX),
        ] {
            assert!(
                parse_set(&ask(SEAT_COLORS, 0, value.clone())).is_ok(),
                "reason: good_refused {value}"
            );
        }
        for (why, value) in [
            ("six", json!({"9ad07a": 1})),
            ("four", json!({"9ad0": 1})),
            ("upper", json!({"9AD07": 1})),
            ("not_hex", json!({"9ag07": 1})),
            ("twelve", json!({"9ad07": 12})),
            ("negative", json!({"9ad07": -1})),
            ("fraction", json!({"9ad07": 1.5})),
            ("text", json!({"9ad07": "1"})),
            ("null", json!({"9ad07": null})),
            ("list", json!([1, 2])),
            ("over", many(HOMES_MAX + 1)),
        ] {
            let r = parse_set(&ask(SEAT_COLORS, 0, value));
            assert!(
                matches!(&r, Err(Refused(400, "invalid_request", _))),
                "reason: bad_colours_taken {why} {r:?}"
            );
        }
        let d = tempfile::tempdir().unwrap();
        assert_eq!(get(d.path(), SEAT_COLORS).unwrap(), (json!({}), 0));
    }

    /// 39ac5 / 9ad07 r41: lang is `{v, add}` only, in the limits sent to the page. Never set:
    /// `{}` at revision 0 (the page moves its browser's old choice in once).
    #[test]
    fn the_page_language_takes_its_shape_only() {
        let lang = |v: &str, add: Value| json!({"v": v, "add": add});
        let one = |n: &str, st: &str| json!({"n": n, "st": st});
        let full: Vec<Value> = (0..LANG_ADD_MAX)
            .map(|i| one(&format!("語{i}"), "on"))
            .collect();
        let over: Vec<Value> = (0..=LANG_ADD_MAX)
            .map(|i| one(&format!("語{i}"), "on"))
            .collect();
        for value in [
            lang("auto", json!([])),
            lang("zh-TW", json!([])),
            lang("ko", json!([one("Français", "draft")])),
            lang(
                "x:Tiếng Việt",
                json!([{"n": "Tiếng Việt", "st": "on", "by": "18992"}]),
            ),
            lang(&format!("x:{}", "a".repeat(LANG_NAME_MAX)), json!([])),
            lang(&format!("x:{}", "語".repeat(20)), json!([])),
            lang("en", json!(full)),
        ] {
            assert!(
                parse_set(&ask(LANG, 0, value.clone())).is_ok(),
                "reason: good_refused {value}"
            );
        }
        for (why, value) in [
            ("unknown_v", lang("fr", json!([]))),
            ("case", lang("zh-tw", json!([]))),
            ("empty_x", lang("x:", json!([]))),
            (
                "long_x",
                lang(&format!("x:{}", "語".repeat(LANG_NAME_MAX + 1)), json!([])),
            ),
            ("bidi_x", lang("x:a\u{202e}b", json!([]))),
            // 21 characters (a name), 65 bytes: over v's bytes
            (
                "v_bytes",
                lang(&format!("x:{}", "語".repeat(21)), json!([])),
            ),
            ("v_number", json!({"v": 1, "add": []})),
            ("no_add", json!({"v": "en"})),
            ("more", json!({"v": "en", "add": [], "x": 1})),
            ("add_text", lang("en", json!("fr"))),
            ("over", lang("en", json!(over))),
            (
                "twice",
                lang(
                    "en",
                    json!([one("Français", "on"), one("Français", "draft")]),
                ),
            ),
            ("st", lang("en", json!([one("Français", "done")]))),
            ("blank_n", lang("en", json!([one("", "on")]))),
            ("spaced_n", lang("en", json!([one(" Français", "on")]))),
            ("ctrl_n", lang("en", json!([one("Fr\u{7}", "on")]))),
            (
                "long_n",
                lang("en", json!([one(&"語".repeat(LANG_NAME_MAX + 1), "on")])),
            ),
            (
                "by_upper",
                lang("en", json!([{"n": "Français", "st": "on", "by": "AB"}])),
            ),
            (
                "by_long",
                lang(
                    "en",
                    json!([{"n": "Français", "st": "on", "by": "a".repeat(LANG_BY_MAX + 1)}]),
                ),
            ),
            (
                "entry_more",
                lang("en", json!([{"n": "Français", "st": "on", "at": 1}])),
            ),
        ] {
            let r = parse_set(&ask(LANG, 0, value));
            assert!(
                matches!(&r, Err(Refused(400, "invalid_request", _))),
                "reason: bad_lang_taken {why} {r:?}"
            );
        }
        let d = tempfile::tempdir().unwrap();
        assert_eq!(get(d.path(), LANG).unwrap(), (json!({}), 0));
    }

    /// 39ac5 / 9ad07 12-16: ai_slots takes its shape only.
    #[test]
    fn the_ai_slots_take_their_shape_only() {
        let slot = |id: &str, name: &str, icon: &str, color: Value, anim: &str| json!({"id": id, "name": name, "icon": icon, "color": color, "stay": false, "anim": anim});
        let h = format!("h:{}", "a".repeat(64));
        let two = json!([
            slot("s3k9x0a", "總經理", "chief", json!(0), "hover"),
            slot("sb00000", "跑腿", &h, json!("#1A2b3c"), "busy")
        ]);
        let all = |slots: Value, order: Value, home: Value| json!({"slots": slots, "order": order, "home": home});
        let twelve: Vec<Value> = (0..12)
            .map(|i| slot(&format!("s{i:06}"), "x", "", json!(9), "always"))
            .collect();
        let thirteen: Vec<Value> = (0..13)
            .map(|i| slot(&format!("s{i:06}"), "x", "", json!(9), "always"))
            .collect();
        for value in [
            all(
                two.clone(),
                json!(["you", "sb00000", "code", "s3k9x0a"]),
                json!({"18992": "s3k9x0a", "9ad07": "sb00000"}),
            ),
            all(json!([]), json!(["you"]), json!({})),
            all(json!(twelve), json!(["you"]), json!({})),
            all(
                json!([slot("s000000", "十二三四五六七八", "", json!(1), "hover")]),
                json!(["you", "idle"]),
                json!({}),
            ),
        ] {
            assert!(
                parse_set(&ask(AI_SLOTS, 0, value.clone())).is_ok(),
                "reason: good_refused {value}"
            );
        }
        let one = |s: Value| all(json!([s]), json!(["you"]), json!({}));
        for value in [
            all(json!(thirteen), json!(["you"]), json!({})),
            all(two.clone(), json!(["code", "you"]), json!({})),
            all(two.clone(), json!([]), json!({})),
            all(two.clone(), json!(["you", "code", "code"]), json!({})),
            all(two.clone(), json!(["you", "s9zzzzz"]), json!({})),
            all(two.clone(), json!(["you", "sleep"]), json!({})),
            all(two.clone(), json!(["you"]), json!({"18992": "s9zzzzz"})),
            all(two.clone(), json!(["you"]), json!({"seat_1": "s3k9x0a"})),
            all(
                json!([
                    slot("s000000", "a", "", json!(0), "hover"),
                    slot("s000000", "b", "", json!(0), "hover")
                ]),
                json!(["you"]),
                json!({}),
            ),
            one(slot("S000000", "a", "", json!(0), "hover")),
            one(slot("s00000", "a", "", json!(0), "hover")),
            one(slot("s000000", "", "", json!(0), "hover")),
            one(slot("s000000", "一二三四五六七八九", "", json!(0), "hover")),
            one(slot("s000000", "a\tb", "", json!(0), "hover")),
            one(slot("s000000", "a", "h:abc", json!(0), "hover")),
            one(slot("s000000", "a", "https://x", json!(0), "hover")),
            one(slot("s000000", "a", "", json!(10), "hover")),
            one(slot("s000000", "a", "", json!("#12345"), "hover")),
            one(slot("s000000", "a", "", json!("red"), "hover")),
            one(slot("s000000", "a", "", json!(0), "work")),
            one(
                json!({"id": "s000000", "name": "a", "icon": "", "color": 0, "stay": "no", "anim": "hover"}),
            ),
            one(
                json!({"id": "s000000", "name": "a", "icon": "", "color": 0, "stay": true, "anim": "hover", "x": 1}),
            ),
            json!({"slots": [], "order": ["you"]}),
        ] {
            let r = parse_set(&ask(AI_SLOTS, 0, value.clone()));
            assert!(
                matches!(&r, Err(Refused(400, "invalid_request", _))),
                "reason: bad_shape_taken {value} {r:?}"
            );
        }
    }

    /// 39ac5 12-17 (Andy 18:1x): a slot may say what it is for (`desc`, hover) and whether AIB
    /// puts seats in it by its name and words (`auto`); a seat taken out by hand is `-`.
    /// Slots written before (neither field) are taken as they are.
    #[test]
    fn a_slot_may_say_its_words_and_auto_and_a_seat_may_be_kept_out() {
        let with = |extra: Value| {
            let mut s = json!({"id": "s000000", "name": "a", "icon": "", "color": 0,
                "stay": false, "anim": "hover"});
            for (k, v) in extra.as_object().unwrap() {
                s[k] = v.clone();
            }
            json!({"slots": [s], "order": ["you"], "home": {"18992": "-"}})
        };
        for extra in [
            json!({}),
            json!({"desc": "", "auto": false}),
            json!({"desc": "審查、驗收的席", "auto": true}),
            json!({"desc": "字".repeat(SLOT_DESC_MAX)}),
        ] {
            let v = with(extra.clone());
            assert!(
                parse_set(&ask(AI_SLOTS, 0, v)).is_ok(),
                "reason: slot_words_refused {extra}"
            );
        }
        for extra in [
            json!({"desc": "字".repeat(SLOT_DESC_MAX + 1)}),
            json!({"desc": "a\nb"}),
            json!({"desc": 3}),
            json!({"auto": "yes"}),
            json!({"auto": true, "why": 1}),
        ] {
            let v = with(extra.clone());
            assert!(
                parse_set(&ask(AI_SLOTS, 0, v)).is_err(),
                "reason: slot_words_taken {extra}"
            );
        }
        let v = json!({"slots": [], "order": ["you"], "home": {"18992": "+"}});
        assert!(
            parse_set(&ask(AI_SLOTS, 0, v)).is_err(),
            "reason: home_mark_taken"
        );
    }

    /// Only a list of aibd-shaped ids, each once, at most 200; only the names it keeps; only
    /// the four fields.
    #[test]
    fn a_pin_list_is_ids_each_once() {
        for (body, code) in [
            (ask(PINS_AI, 0, json!("un0eba")), "invalid_request"),
            (ask(PINS_AI, 0, json!(["a", "a"])), "invalid_request"),
            (ask(PINS_AI, 0, json!([""])), "invalid_request"),
            (ask(PINS_AI, 0, json!(["a b"])), "invalid_request"),
            (ask(PINS_AI, 0, json!(["<img>"])), "invalid_request"),
            (
                ask(PINS_AI, 0, json!(["x".repeat(PIN_MAX + 1)])),
                "invalid_request",
            ),
            (ask(PINS_AI, 0, json!([1])), "invalid_request"),
            (ask("pins_other", 0, json!([])), "pref_not_found"),
            (
                json!({"type": "prefs_set", "name": PINS_AI, "value": []}),
                "invalid_request",
            ),
            (
                json!({"type": "prefs_set", "name": PINS_AI, "expected_revision": 0,
                       "value": [], "more": 1}),
                "invalid_request",
            ),
        ] {
            let r = parse_set(&body);
            assert!(
                matches!(&r, Err(Refused(_, c, _)) if *c == code),
                "reason: taken {body} {r:?}"
            );
        }
        let max: Vec<String> = (0..PINS_MAX).map(|i| format!("p{i}")).collect();
        assert!(
            parse_set(&ask(PINS_PROJECT, 0, json!(max))).is_ok(),
            "reason: max_refused"
        );
        let over: Vec<String> = (0..=PINS_MAX).map(|i| format!("p{i}")).collect();
        assert!(
            parse_set(&ask(PINS_PROJECT, 0, json!(over))).is_err(),
            "reason: over_taken"
        );
        assert!(
            parse_set(&ask(
                PINS_AI,
                0,
                json!(["x".repeat(PIN_MAX), "un0eba", "proj.a:b_c-d"])
            ))
            .is_ok(),
            "reason: good_ids_refused"
        );
    }
}
