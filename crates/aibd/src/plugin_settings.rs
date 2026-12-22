//! A plugin's own settings kept by aibd (plugin spec r5 §2 `settings`, §3 `ctx.settings`; 9ad07
//! 12-16: the stuck alert's thresholds and every plugin's settings after it;
//! DESIGN-plugin-settings-18992-1216-r1).
//!
//! - **First-party only in v1**: each plugin's fields are a table in this file ([`table_of`]);
//!   an id with no table is 404 `plugin_settings_unknown`, never "takes anything". A third
//!   party's manifest `settings` is read into the same [`Field`] later.
//! - Read with act `plugin_settings_get {id}` and written with act `plugin_settings_set {id,
//!   patch, expected_revision}`, by the built-in page in this pairing only (seat_input checks).
//!   A patch's `null` sets that field back to its default. Every field is checked against the
//!   table and one bad field writes none (400 `bad_plugin_setting` naming it).
//! - **A field whose `owner_when` a patch hits is refused** (409 `owner_check_not_built`): the
//!   owner's check is built with the first setting that needs it (9ad07 12-16).
//! - **One private file per plugin**, `<data>/plugin-settings/<id>/settings.json` (0600, at most
//!   [`FILE_MAX`]; this aibd's own data folder, so a preview aibd and a test keep theirs apart):
//!   only the values set are kept; a broken file answers 503 `store_unreadable` and is never
//!   overwritten; a key the table no longer has is kept and not answered.
//! - **Every write names the revision it read**; another is 409 `revision_conflict`. One lock.
//! - `aib-host` here is the host cards' display only. Its low-disk limits (`low_free_gb`,
//!   `on_low`) stay in [`crate::host_limits`]' own file (`<home>/state/aib-plugin/data/aib-host/
//!   settings.json`): `auto_clean` asks the owner's fingerprint, which no field here does, so the
//!   two share no file and no key.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::api::AppState;

use crate::contacts::{BookError, Refused};

/// The read act.
pub const GET: &str = "plugin_settings_get";
/// The write act.
pub const SET: &str = "plugin_settings_set";
/// The folder in aibd's data folder.
pub const DIR: &str = "plugin-settings";
/// One plugin's settings file at most, in bytes (spec r5 §3: 64 KB).
pub const FILE_MAX: usize = 64 * 1024;
/// A string field's longest value, in bytes.
pub const STR_MAX: usize = 256;

/// A field's kind and its bounds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Bool,
    Int { min: i64, max: i64 },
    Number { min: f64, max: f64 },
    Str { max_len: usize },
    Enum(&'static [&'static str]),
}

/// When changing a field asks the owner (spec r5 §2 `owner_when`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OwnerWhen {
    Never,
    Always,
    /// Only setting it to this value.
    Value(&'static str),
}

/// One setting a plugin has.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Field {
    pub key: &'static str,
    pub kind: Kind,
    /// Its value before the person set it (JSON text, read by [`Field::default_value`]).
    pub default: &'static str,
    pub owner_when: OwnerWhen,
}

impl Field {
    pub fn default_value(&self) -> Value {
        serde_json::from_str(self.default).unwrap_or(Value::Null)
    }

    /// Whether `v` is a value this field takes.
    pub fn takes(&self, v: &Value) -> bool {
        match self.kind {
            Kind::Bool => v.is_boolean(),
            Kind::Int { min, max } => v.as_i64().is_some_and(|n| (min..=max).contains(&n)),
            Kind::Number { min, max } => v
                .as_f64()
                .is_some_and(|n| n.is_finite() && (min..=max).contains(&n)),
            Kind::Str { max_len } => v.as_str().is_some_and(|s| s.len() <= max_len.min(STR_MAX)),
            Kind::Enum(names) => v.as_str().is_some_and(|s| names.contains(&s)),
        }
    }

    /// Whether setting it to `v` asks the owner.
    pub fn asks_owner(&self, v: &Value) -> bool {
        match self.owner_when {
            OwnerWhen::Never => false,
            OwnerWhen::Always => true,
            OwnerWhen::Value(w) => v.as_str() == Some(w),
        }
    }

    /// The field as the page reads it.
    pub fn shown(&self) -> Value {
        let mut o = json!({"key": self.key, "default": self.default_value()});
        match self.kind {
            Kind::Bool => o["type"] = json!("bool"),
            Kind::Int { min, max } => {
                o["type"] = json!("int");
                o["min"] = json!(min);
                o["max"] = json!(max);
            }
            Kind::Number { min, max } => {
                o["type"] = json!("number");
                o["min"] = json!(min);
                o["max"] = json!(max);
            }
            Kind::Str { max_len } => {
                o["type"] = json!("string");
                o["max_len"] = json!(max_len.min(STR_MAX));
            }
            Kind::Enum(names) => {
                o["type"] = json!("enum");
                o["enum"] = json!(names);
            }
        }
        match self.owner_when {
            OwnerWhen::Never => {}
            OwnerWhen::Always => o["owner_when"] = json!(true),
            OwnerWhen::Value(w) => o["owner_when"] = json!(w),
        }
        o
    }
}

/// The stuck alert (b58db 12-16, widgets/stuck-alert): after how many quiet minutes a working
/// seat is said stuck; and (batch 7, plan §13, Andy 12-20) whether aibd then sends the owner's
/// own reminder ([`crate::seat_remind`]), its words, and how many times for one stuck spell.
pub const STUCK_ALERT: &str = "stuck-alert";
const STUCK_ALERT_FIELDS: &[Field] = &[
    Field {
        key: "minutes",
        kind: Kind::Int { min: 5, max: 240 },
        default: "20",
        owner_when: OwnerWhen::Never,
    },
    Field {
        key: crate::seat_remind::AUTO,
        kind: Kind::Bool,
        default: "false",
        owner_when: OwnerWhen::Never,
    },
    Field {
        key: crate::seat_remind::TEXT,
        kind: Kind::Str { max_len: STR_MAX },
        default: "\"\"",
        owner_when: OwnerWhen::Never,
    },
    Field {
        key: crate::seat_remind::TIMES,
        kind: Kind::Int {
            min: 1,
            max: crate::seat_remind::TIMES_MAX,
        },
        default: "1",
        owner_when: OwnerWhen::Never,
    },
];

/// The host cards (39ac5 widgets/aib-host; 9ad07 SPEC-hostbar-look-9ad07-1217, Andy approved
/// 12-17): how a card looks and which readings it shows. Display only: the low-disk limits
/// (`low_free_gb`, `on_low`) stay in [`crate::host_limits`]' own file and are never fields here.
pub const AIB_HOST: &str = crate::host_plugin::PLUGIN;
const fn display_bool(key: &'static str) -> Field {
    Field {
        key,
        kind: Kind::Bool,
        default: "true",
        owner_when: OwnerWhen::Never,
    }
}
const AIB_HOST_FIELDS: &[Field] = &[
    Field {
        key: "badge",
        kind: Kind::Enum(&["off", "small", "normal"]),
        default: "\"normal\"",
        owner_when: OwnerWhen::Never,
    },
    Field {
        key: "badge_light",
        kind: Kind::Enum(&["off", "breathe", "orbit"]),
        default: "\"orbit\"",
        owner_when: OwnerWhen::Never,
    },
    Field {
        key: "label",
        kind: Kind::Enum(&["none", "name", "cpu"]),
        // 9ad07 12-17 (FINAL-hostsofa): the approved design shows no text under the cards
        default: "\"none\"",
        owner_when: OwnerWhen::Never,
    },
    display_bool("busy_lamp"),
    display_bool("offline_look"),
    display_bool("show_mem"),
    display_bool("show_disk"),
    display_bool("show_temp"),
    display_bool("show_user"),
    display_bool("show_age"),
];

/// 「BOT 串接」's shared settings (shared bot core plan §12, batch 4; Andy 12-20): the private
/// sync repository, the safety limits every bot shares, how long attachments are kept and the
/// wake times a new bot seat starts with. The mailbox repository and its pull request stay in
/// `duet-mailbox.json` ([`crate::duet_mailbox::Settings`]); no token or key is ever a field.
pub const BOT_CONNECT: &str = crate::duet_mailbox::PLUGIN;
const BOT_CONNECT_FIELDS: &[Field] = &[
    Field {
        key: "sync_repo",
        kind: Kind::Str { max_len: 140 },
        default: "\"\"",
        owner_when: OwnerWhen::Never,
    },
    Field {
        key: "max_chars",
        kind: Kind::Int {
            min: 1000,
            max: 8000,
        },
        default: "8000",
        owner_when: OwnerWhen::Never,
    },
    Field {
        key: "per_min",
        kind: Kind::Int { min: 1, max: 6 },
        default: "6",
        owner_when: OwnerWhen::Never,
    },
    Field {
        key: "keep_days",
        kind: Kind::Int { min: 1, max: 30 },
        default: "14",
        owner_when: OwnerWhen::Never,
    },
    Field {
        key: "wake_times",
        kind: Kind::Str { max_len: 64 },
        default: "\"\"",
        owner_when: OwnerWhen::Never,
    },
    // batch 9 (Andy 12-20): the Email way's sender address only; its account and password are
    // never a field ([`crate::bot::email`])
    Field {
        key: crate::bot::email::FIELD,
        kind: Kind::Str {
            max_len: crate::bot::email::ADDR_MAX,
        },
        default: "\"\"",
        owner_when: OwnerWhen::Never,
    },
    // batch 9 (Andy 12-20 「預設讀取第二大腦外掛指定的資料夾」): another folder than the second
    // brain's for 「本機資料夾」, empty by default ([`crate::bot::local_folder::root_from`])
    Field {
        key: crate::bot::local_folder::PATH_FIELD,
        kind: Kind::Str { max_len: STR_MAX },
        default: "\"\"",
        owner_when: OwnerWhen::Never,
    },
    // batch 9: the Muse seat's code and its letters an hour ([`crate::bot::local_folder`])
    Field {
        key: crate::bot::local_folder::SEAT_FIELD,
        kind: Kind::Str {
            max_len: crate::bot::local_folder::SEAT_MAX,
        },
        default: "\"\"",
        owner_when: OwnerWhen::Never,
    },
    Field {
        key: crate::bot::local_folder::PER_HOUR_FIELD,
        kind: Kind::Int {
            min: 1,
            max: crate::bot::local_folder::PER_HOUR_MAX,
        },
        default: "30",
        owner_when: OwnerWhen::Never,
    },
    // Andy 12-22: each API bot's letters in 24 hours ([`crate::bot::day_cap`])
    Field {
        key: crate::bot::day_cap::FIELD,
        kind: Kind::Int {
            min: 1,
            max: crate::bot::day_cap::MAX as i64,
        },
        default: "100",
        owner_when: OwnerWhen::Never,
    },
    // Andy 12-20 「長時間不限制」: the bots past the hourly cap, comma separated, none by
    // default ([`crate::bot::long_run`])
    Field {
        key: crate::bot::long_run::FIELD,
        kind: Kind::Str {
            max_len: crate::bot::long_run::FIELD_MAX,
        },
        default: "\"\"",
        owner_when: OwnerWhen::Never,
    },
];

/// The first-party plugins' tables.
const TABLES: &[(&str, &[Field])] = &[
    (STUCK_ALERT, STUCK_ALERT_FIELDS),
    (AIB_HOST, AIB_HOST_FIELDS),
    (BOT_CONNECT, BOT_CONNECT_FIELDS),
];

/// `id`'s fields, when it has a table.
pub fn table_of(id: &str) -> Option<&'static [Field]> {
    TABLES.iter().find(|(i, _)| *i == id).map(|(_, t)| *t)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Doc {
    version: u32,
    revision: u64,
    #[serde(default)]
    values: BTreeMap<String, Value>,
}

static LOCK: Mutex<()> = Mutex::new(());

fn path_of(data: &Path, id: &str) -> PathBuf {
    data.join(DIR).join(id).join("settings.json")
}

fn load(path: &Path) -> Result<Doc, BookError> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Doc {
                version: 1,
                revision: 0,
                values: BTreeMap::new(),
            })
        }
        Err(e) => return Err(BookError::Io(e)),
    };
    let doc: Doc = serde_json::from_slice(&bytes)
        .map_err(|e| BookError::Unreadable(format!("plugin settings: {e}")))?;
    if doc.version != 1 {
        return Err(BookError::Unreadable(format!(
            "plugin settings: version {} is not 1",
            doc.version
        )));
    }
    Ok(doc)
}

/// The values the page reads: each field's (its default when not set or no longer taken).
fn values_of(table: &[Field], doc: &Doc) -> Value {
    let mut o = serde_json::Map::new();
    for f in table {
        let v = doc
            .values
            .get(f.key)
            .filter(|v| f.takes(v))
            .cloned()
            .unwrap_or_else(|| f.default_value());
        o.insert(f.key.to_owned(), v);
    }
    Value::Object(o)
}

/// `id`'s answer: `{id, revision, values, fields}`.
pub fn get(data: &Path, id: &str, table: &[Field]) -> Result<Value, BookError> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let doc = load(&path_of(data, id))?;
    Ok(json!({
        "id": id,
        "revision": doc.revision,
        "values": values_of(table, &doc),
        "fields": table.iter().map(Field::shown).collect::<Vec<_>>(),
    }))
}

fn bad_setting(key: &str, why: &str) -> Refused {
    Refused(400, "bad_plugin_setting", format!("{key}: {why}"))
}

/// Check a whole patch against `table`; one bad field refuses it all.
pub fn check_patch(table: &[Field], patch: &serde_json::Map<String, Value>) -> Result<(), Refused> {
    for (k, v) in patch {
        let Some(f) = table.iter().find(|f| f.key == k) else {
            return Err(bad_setting(k, "not a setting of this plugin"));
        };
        if v.is_null() {
            continue;
        }
        if !f.takes(v) {
            return Err(bad_setting(k, "not a value this setting takes"));
        }
        if f.asks_owner(v) {
            return Err(Refused(
                409,
                "owner_check_not_built",
                format!("{k}: this value asks the owner, which this version does not do yet"),
            ));
        }
    }
    Ok(())
}

/// Write `patch` (checked by [`check_patch`]) if `expected` is the revision now; the answer.
pub fn set(
    data: &Path,
    id: &str,
    table: &[Field],
    expected: u64,
    patch: &serde_json::Map<String, Value>,
) -> Result<Result<Value, Refused>, BookError> {
    if let Err(r) = check_patch(table, patch) {
        return Ok(Err(r));
    }
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = path_of(data, id);
    let mut doc = load(&path)?;
    if doc.revision != expected {
        return Ok(Err(Refused(
            409,
            "revision_conflict",
            format!("the settings are at revision {}", doc.revision),
        )));
    }
    for (k, v) in patch {
        if v.is_null() {
            doc.values.remove(k);
        } else {
            doc.values.insert(k.clone(), v.clone());
        }
    }
    doc.revision += 1;
    let bytes =
        serde_json::to_vec_pretty(&doc).map_err(|e| BookError::Io(std::io::Error::other(e)))?;
    if bytes.len() > FILE_MAX {
        return Ok(Err(Refused(
            413,
            "plugin_settings_too_big",
            format!("a plugin's settings are at most {FILE_MAX} bytes"),
        )));
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(BookError::Io)?;
    }
    crate::platform::write_private_file(&path, &bytes).map_err(BookError::Io)?;
    Ok(Ok(json!({
        "done": true,
        "id": id,
        "revision": doc.revision,
        "values": values_of(table, &doc),
    })))
}

fn bad(message: impl Into<String>) -> Refused {
    Refused(400, "invalid_request", message.into())
}

/// An act's `id`: a plugin with a table (so never a path of anyone's choosing).
fn id_of(obj: &serde_json::Map<String, Value>) -> Result<(String, &'static [Field]), Refused> {
    let id = obj
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| bad("id is required"))?;
    let table = table_of(id).ok_or_else(|| {
        Refused(
            404,
            "plugin_settings_unknown",
            "no settings for this plugin".into(),
        )
    })?;
    Ok((id.to_owned(), table))
}

/// `{"type":"plugin_settings_get","id":…}`.
pub fn parse_get(body: &Value) -> Result<(String, &'static [Field]), Refused> {
    let obj = body
        .as_object()
        .ok_or_else(|| bad("body must be an object"))?;
    if let Some(k) = obj.keys().find(|k| !matches!(k.as_str(), "type" | "id")) {
        return Err(bad(format!("unknown field {k}")));
    }
    id_of(obj)
}

/// A set's id, table, expected revision and patch.
pub type SetAsk = (
    String,
    &'static [Field],
    u64,
    serde_json::Map<String, Value>,
);

/// `{"type":"plugin_settings_set","id":…,"expected_revision":n,"patch":{key: value|null}}`.
pub fn parse_set(body: &Value) -> Result<SetAsk, Refused> {
    let obj = body
        .as_object()
        .ok_or_else(|| bad("body must be an object"))?;
    if let Some(k) = obj
        .keys()
        .find(|k| !matches!(k.as_str(), "type" | "id" | "expected_revision" | "patch"))
    {
        return Err(bad(format!("unknown field {k}")));
    }
    let (id, table) = id_of(obj)?;
    let expected = obj
        .get("expected_revision")
        .and_then(Value::as_u64)
        .ok_or_else(|| bad("expected_revision is required"))?;
    let patch = obj
        .get("patch")
        .and_then(Value::as_object)
        .filter(|p| !p.is_empty())
        .ok_or_else(|| bad("patch is an object of at least one setting"))?
        .clone();
    Ok((id, table, expected, patch))
}

fn refuse(status: u16, code: &str, message: &str) -> Response {
    (
        StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_REQUEST),
        Json(json!({"code": code, "message": message, "request_id": crate::guard::request_id()})),
    )
        .into_response()
}

fn refused(r: Refused) -> Response {
    refuse(r.0, r.1, &r.2)
}

fn store_error(e: &BookError) -> Response {
    match e {
        BookError::Unreadable(why) => {
            tracing::error!(%why, "plugin settings file unreadable; left as it is");
            refuse(
                503,
                "store_unreadable",
                "the plugin's settings file cannot be read; it was left as it is",
            )
        }
        BookError::Io(e) => {
            tracing::error!(error = %e, "plugin settings file io");
            refuse(500, "internal", "internal error")
        }
    }
}

/// act `plugin_settings_get` (the caller checked it is the built-in page in this pairing).
pub async fn get_act(st: AppState, body: Value) -> Response {
    let (id, table) = match parse_get(&body) {
        Ok(a) => a,
        Err(r) => return refused(r),
    };
    let data = crate::registry::data_of(&st);
    match tokio::task::spawn_blocking(move || get(&data, &id, table)).await {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(e)) => store_error(&e),
        Err(_) => refuse(500, "internal", "internal error"),
    }
}

/// act `plugin_settings_set` (the caller checked it is the built-in page in this pairing).
pub async fn set_act(st: AppState, body: Value) -> Response {
    let (id, table, expected, patch) = match parse_set(&body) {
        Ok(a) => a,
        Err(r) => return refused(r),
    };
    let data = crate::registry::data_of(&st);
    let changed = id.clone();
    match tokio::task::spawn_blocking(move || set(&data, &id, table, expected, &patch)).await {
        Ok(Ok(Ok(v))) => {
            // batch 7: the stuck reminder and the wake times start their pass when set
            if changed == STUCK_ALERT || changed == BOT_CONNECT {
                crate::seat_remind::ensure_started(st);
            }
            Json(v).into_response()
        }
        Ok(Ok(Err(r))) => refused(r),
        Ok(Err(e)) => store_error(&e),
        Err(_) => refuse(500, "internal", "internal error"),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;

    const T: &[Field] = &[
        Field {
            key: "quiet_min",
            kind: Kind::Int { min: 5, max: 120 },
            default: "15",
            owner_when: OwnerWhen::Never,
        },
        Field {
            key: "ratio",
            kind: Kind::Number { min: 0.0, max: 1.0 },
            default: "0.5",
            owner_when: OwnerWhen::Never,
        },
        Field {
            key: "on",
            kind: Kind::Bool,
            default: "true",
            owner_when: OwnerWhen::Never,
        },
        Field {
            key: "name",
            kind: Kind::Str { max_len: 8 },
            default: "\"\"",
            owner_when: OwnerWhen::Never,
        },
        Field {
            key: "on_low",
            kind: Kind::Enum(&["warn", "auto_clean"]),
            default: "\"warn\"",
            owner_when: OwnerWhen::Value("auto_clean"),
        },
        Field {
            key: "wipe",
            kind: Kind::Bool,
            default: "false",
            owner_when: OwnerWhen::Always,
        },
    ];

    fn patch(v: Value) -> serde_json::Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    /// Each kind takes the values on its side of its bound and none past it.
    #[test]
    fn each_setting_takes_only_its_own_values() {
        let f = |k: &str| *T.iter().find(|f| f.key == k).unwrap();
        let q = f("quiet_min");
        assert!(
            q.takes(&json!(5)) && q.takes(&json!(120)),
            "reason: bound_refused"
        );
        assert!(
            !q.takes(&json!(4)) && !q.takes(&json!(121)),
            "reason: past_bound_taken"
        );
        assert!(
            !q.takes(&json!(6.5)) && !q.takes(&json!("6")),
            "reason: other_type_taken"
        );
        let r = f("ratio");
        assert!(
            r.takes(&json!(0.0)) && r.takes(&json!(1)),
            "reason: bound_refused"
        );
        assert!(
            !r.takes(&json!(1.01)) && !r.takes(&json!(-0.01)),
            "reason: past_bound_taken"
        );
        assert!(f("on").takes(&json!(false)) && !f("on").takes(&json!(0)));
        let n = f("name");
        assert!(n.takes(&json!("12345678")), "reason: bound_refused");
        assert!(!n.takes(&json!("123456789")), "reason: past_bound_taken");
        let e = f("on_low");
        assert!(
            e.takes(&json!("warn")) && !e.takes(&json!("WARN")),
            "reason: enum"
        );
        assert!(e.asks_owner(&json!("auto_clean")) && !e.asks_owner(&json!("warn")));
        assert!(
            f("wipe").asks_owner(&json!(false)),
            "reason: always_not_asked"
        );
        assert!(!q.asks_owner(&json!(5)));
        // what the page reads
        assert_eq!(
            q.shown(),
            json!({"key": "quiet_min", "type": "int", "min": 5, "max": 120, "default": 15})
        );
        assert_eq!(e.shown()["owner_when"], "auto_clean");
        assert_eq!(f("wipe").shown()["owner_when"], true);
        for g in T {
            assert!(g.takes(&g.default_value()), "{}: default not taken", g.key);
        }
    }

    /// SPEC-hostbar-look-9ad07-1217: the host cards' display fields, nothing of the low-disk
    /// limits (host_limits keeps those in its own file).
    #[test]
    fn the_host_cards_have_their_display_fields_only() {
        let t = table_of(AIB_HOST).unwrap();
        let keys: Vec<&str> = t.iter().map(|f| f.key).collect();
        assert_eq!(
            keys,
            [
                "badge",
                "badge_light",
                "label",
                "busy_lamp",
                "offline_look",
                "show_mem",
                "show_disk",
                "show_temp",
                "show_user",
                "show_age"
            ],
            "reason: host_fields"
        );
        let got = values_of(
            t,
            &Doc {
                version: 1,
                revision: 0,
                values: BTreeMap::new(),
            },
        );
        assert_eq!(
            got,
            json!({"badge": "normal", "badge_light": "orbit", "label": "none", "busy_lamp": true,
                "offline_look": true, "show_mem": true, "show_disk": true, "show_temp": true,
                "show_user": true, "show_age": true}),
            "reason: host_defaults"
        );
        assert!(t.iter().all(|f| f.owner_when == OwnerWhen::Never));
        assert!(check_patch(
            t,
            &patch(
                json!({"badge": "small", "badge_light": "breathe", "label": "cpu",
                "show_temp": false})
            )
        )
        .is_ok());
        for bad in [
            json!({"low_free_gb": 5}),
            json!({"on_low": "warn"}),
            json!({"badge": "big"}),
            json!({"badge_light": "spin"}),
            json!({"label": "ip"}),
            json!({"show_mem": "no"}),
        ] {
            assert!(
                check_patch(t, &patch(bad.clone())).is_err(),
                "reason: host_field_taken {bad}"
            );
        }
    }

    /// Defaults until set; a set is kept by revision; one bad field writes none; null is the
    /// default again; owner_when is 409; a stale revision is 409; a broken file is left.
    #[test]
    fn settings_are_kept_by_revision_and_a_bad_patch_writes_nothing() {
        let d = tempfile::tempdir().unwrap();
        let data = d.path();
        let a = get(data, "p-a", T).unwrap();
        assert_eq!(a["revision"], 0);
        assert_eq!(a["values"]["quiet_min"], 15, "reason: default_not_given");
        assert_eq!(a["fields"].as_array().unwrap().len(), T.len());

        let r = set(
            data,
            "p-a",
            T,
            0,
            &patch(json!({"quiet_min": 30, "on": false})),
        );
        let r = r.unwrap().unwrap();
        assert_eq!(r["revision"], 1);
        let a = get(data, "p-a", T).unwrap();
        assert_eq!(
            (
                &a["values"]["quiet_min"],
                &a["values"]["on"],
                &a["revision"]
            ),
            (&json!(30), &json!(false), &json!(1)),
            "reason: set_not_kept"
        );
        // another plugin's are its own
        assert_eq!(get(data, "p-b", T).unwrap()["values"]["quiet_min"], 15);

        // one bad field: nothing written, the field named
        let r = set(
            data,
            "p-a",
            T,
            1,
            &patch(json!({"on": true, "quiet_min": 4})),
        );
        let r = r.unwrap().unwrap_err();
        assert_eq!((r.0, r.1), (400, "bad_plugin_setting"));
        assert!(r.2.starts_with("quiet_min"), "{}", r.2);
        let r = set(data, "p-a", T, 1, &patch(json!({"nope": 1})))
            .unwrap()
            .unwrap_err();
        assert_eq!(r.1, "bad_plugin_setting", "reason: unknown_key_taken");
        let a = get(data, "p-a", T).unwrap();
        assert_eq!(
            (&a["values"]["on"], &a["revision"]),
            (&json!(false), &json!(1)),
            "reason: bad_patch_wrote"
        );

        // owner_when: refused, not written
        for p in [json!({"on_low": "auto_clean"}), json!({"wipe": true})] {
            let r = set(data, "p-a", T, 1, &patch(p)).unwrap().unwrap_err();
            assert_eq!(
                (r.0, r.1),
                (409, "owner_check_not_built"),
                "reason: owner_when_taken"
            );
        }
        let r = set(data, "p-a", T, 1, &patch(json!({"on_low": "warn"})));
        assert_eq!(
            r.unwrap().unwrap()["revision"],
            2,
            "reason: owner_when_too_wide"
        );

        // a stale revision
        let r = set(data, "p-a", T, 1, &patch(json!({"on": true})))
            .unwrap()
            .unwrap_err();
        assert_eq!(
            (r.0, r.1),
            (409, "revision_conflict"),
            "reason: stale_written"
        );

        // null: the default again
        let r = set(data, "p-a", T, 2, &patch(json!({"quiet_min": null})));
        assert_eq!(
            r.unwrap().unwrap()["values"]["quiet_min"],
            15,
            "reason: null_not_default"
        );
        let kept: Value =
            serde_json::from_slice(&std::fs::read(path_of(data, "p-a")).unwrap()).unwrap();
        assert!(
            kept["values"].get("quiet_min").is_none(),
            "reason: null_kept_in_file"
        );

        // a value the table no longer takes reads as the default; a key it no longer has is kept
        let mut doc: Doc = serde_json::from_value(kept).unwrap();
        doc.values.insert("quiet_min".into(), json!(999));
        doc.values.insert("old_key".into(), json!(1));
        std::fs::write(path_of(data, "p-a"), serde_json::to_vec(&doc).unwrap()).unwrap();
        let a = get(data, "p-a", T).unwrap();
        assert_eq!(a["values"]["quiet_min"], 15, "reason: untaken_value_given");
        assert!(a["values"].get("old_key").is_none());
        set(data, "p-a", T, 3, &patch(json!({"on": true})))
            .unwrap()
            .unwrap();
        let kept: Value =
            serde_json::from_slice(&std::fs::read(path_of(data, "p-a")).unwrap()).unwrap();
        assert_eq!(kept["values"]["old_key"], 1, "reason: old_key_dropped");

        // a broken file: unreadable, never overwritten
        std::fs::write(path_of(data, "p-a"), b"{not json").unwrap();
        assert!(matches!(get(data, "p-a", T), Err(BookError::Unreadable(_))));
        assert!(matches!(
            set(data, "p-a", T, 4, &patch(json!({"on": true}))),
            Err(BookError::Unreadable(_))
        ));
        assert_eq!(
            std::fs::read(path_of(data, "p-a")).unwrap(),
            b"{not json",
            "reason: broken_file_overwritten"
        );
    }

    /// An act names a plugin with a table, only the fields it has, a non-empty patch.
    #[test]
    fn an_act_names_a_plugin_with_settings_and_its_fields_only() {
        // the stuck alert's threshold (b58db 12-16) and the reminder's three (batch 7, plan §13)
        let t = table_of(STUCK_ALERT).unwrap();
        assert_eq!(t.len(), 4);
        assert_eq!(
            t[0].shown(),
            json!({"key": "minutes", "type": "int", "min": 5, "max": 240, "default": 20}),
            "reason: stuck_alert_table"
        );
        assert_eq!(
            t[1..].iter().map(Field::shown).collect::<Vec<_>>(),
            vec![
                json!({"key": "auto_remind", "type": "bool", "default": false}),
                json!({"key": "remind_text", "type": "string", "max_len": STR_MAX, "default": ""}),
                json!({"key": "remind_times", "type": "int", "min": 1, "max": 5, "default": 1}),
            ],
            "reason: reminder_fields"
        );
        assert!(t.iter().all(|f| f.owner_when == OwnerWhen::Never));
        // 9ad07 12-16: while a preview runs dry the read runs, the write does not
        assert!(
            !crate::dryrun::refused_unlisted(Some(GET), true),
            "reason: dry_read_refused"
        );
        assert!(
            crate::dryrun::refused_unlisted(Some(SET), true),
            "reason: dry_write_runs"
        );
        let g = |b: Value| parse_get(&b).err().map(|r| (r.0, r.1));
        assert_eq!(
            g(json!({"type": GET, "id": "no-such"})),
            Some((404, "plugin_settings_unknown")),
            "reason: unknown_plugin_taken"
        );
        assert_eq!(g(json!({"type": GET})), Some((400, "invalid_request")));
        assert_eq!(
            g(json!({"type": GET, "id": "x", "more": 1})),
            Some((400, "invalid_request"))
        );
        let s = |b: Value| parse_set(&b).err().map(|r| (r.0, r.1));
        assert_eq!(
            s(json!({"type": SET, "id": "no-such", "expected_revision": 0, "patch": {"a": 1}})),
            Some((404, "plugin_settings_unknown"))
        );
        // a string at its bound is written
        let d = tempfile::tempdir().unwrap();
        const BIG: &[Field] = &[Field {
            key: "s",
            kind: Kind::Str { max_len: STR_MAX },
            default: "\"\"",
            owner_when: OwnerWhen::Never,
        }];
        assert!(BIG[0].takes(&json!("x".repeat(STR_MAX))));
        assert!(
            !BIG[0].takes(&json!("x".repeat(STR_MAX + 1))),
            "reason: str_max"
        );
        let r = set(
            d.path(),
            "p",
            BIG,
            0,
            &patch(json!({"s": "x".repeat(STR_MAX)})),
        );
        assert_eq!(r.unwrap().unwrap()["revision"], 1);
    }
}
