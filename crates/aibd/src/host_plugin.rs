//! 「AIB 主機」, a first-party plugin (SPEC-host-plugin-seat-source B, Andy 12-15; its interface
//! is the public one, DRAFT-aib-plugin-spec-v1 r2 §3 / §8, 9ad07 agreed 12-15).
//!
//! This part is its shell: the plugin's switch (`default: "auto"`: on when this computer has a
//! host other than itself, decided once while the user has not set it), the page's heartbeat
//! (`plugin_watch`: who looks and at which host; nobody within [`WATCH_TTL`] ⇒ no sampling) and
//! the data route `GET /api/v1/plugins/{id}/data/{stream}` the page's `ctx.read` /
//! `ctx.subscribe` read. The hosts are the aib-lease hosts file's (its own working machine,
//! `"ssh": "local"`, left out: this computer's numbers are on the chat bar) and the managed hosts;
//! named by nickname only, never where they are. The samples come from [`crate::host_sampler`]
//! (the hosts file's machines; the managed ones are their own commit); until a host has one its
//! state is `"waiting"`.

use crate::guard::{request_id, Caller};
use axum::extract::{Path as UrlPath, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::{Duration, Instant};

use crate::api::AppState;

/// The plugin's name (its id in the switches file and the routes).
pub const PLUGIN: &str = "aib-host";
/// Its one data stream (spec r2 §3.1: a stream's name carries its major version).
pub const STREAM: &str = "host.samples@1";
/// The page's heartbeat act (spec r2 §3.2).
pub const WATCH: &str = "plugin_watch";
/// A heartbeat older than this is nobody looking (spec r2 §3.2: 45 s).
pub const WATCH_TTL: Duration = Duration::from_secs(45);
/// The longest host name a heartbeat's `focus` may carry.
pub const NAME_MAX: usize = 64;
/// A host's state before its first sample.
pub const WAITING: &str = "waiting";

/// One page's heartbeat for one plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Watch {
    pub at: Instant,
    pub visible: bool,
    /// The host whose panel is open (sampled faster), if any.
    pub focus: Option<String>,
}

type Watches = BTreeMap<(String, String), Watch>;

fn watches() -> std::sync::MutexGuard<'static, Watches> {
    static W: std::sync::Mutex<Watches> = std::sync::Mutex::new(BTreeMap::new());
    W.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// `plugin_watch`'s body: `(id, visible, focus)`; nothing else is read.
pub fn asked_watch(body: &Value) -> Option<(String, bool, Option<String>)> {
    let o = body.as_object()?;
    if o.keys()
        .any(|k| !matches!(k.as_str(), "type" | "id" | "visible" | "focus"))
    {
        return None;
    }
    let id = o.get("id")?.as_str()?.to_owned();
    let visible = o.get("visible")?.as_bool()?;
    let focus = match o.get("focus") {
        None | Some(Value::Null) => None,
        Some(Value::String(f)) if !f.is_empty() && f.chars().count() <= NAME_MAX => Some(f.clone()),
        Some(_) => return None,
    };
    Some((id, visible, focus))
}

/// Keeps `page`'s heartbeat for `id` (a newer one replaces the older).
pub fn note_watch(w: &mut Watches, page: &str, id: &str, watch: Watch) {
    w.insert((page.to_owned(), id.to_owned()), watch);
}

/// Who looks at `id` now: `None` = no page in front within [`WATCH_TTL`] (the sampler stops);
/// else the hosts whose panel is open. Stale heartbeats are dropped.
pub fn looking(w: &mut Watches, id: &str, now: Instant) -> Option<BTreeSet<String>> {
    w.retain(|_, v| now.saturating_duration_since(v.at) < WATCH_TTL);
    let mut seen = false;
    let mut focus = BTreeSet::new();
    for ((_, of), v) in w.iter() {
        if of == id && v.visible {
            seen = true;
            if let Some(f) = &v.focus {
                focus.insert(f.clone());
            }
        }
    }
    seen.then_some(focus)
}

/// [`looking`] on the process's own heartbeats.
pub fn looking_now(id: &str) -> Option<BTreeSet<String>> {
    looking(&mut watches(), id, Instant::now())
}

/// `default: "auto"` for this plugin (9ad07 12-15): on when this computer has a host other
/// than itself (a hosts-file machine that is not `"ssh": "local"`, or a managed host).
pub fn auto_on(lease_others: usize, managed: usize) -> bool {
    lease_others + managed > 0
}

/// The switch decided once (spec r2 §1.1 `"auto"`): only when the switches file reads and has
/// no word for this plugin; then written, and from then on the user's switch. What was written.
pub fn settle_in(home: &Path, other_hosts: bool) -> Option<bool> {
    let file = aib_plugin::switches_file(home);
    let set = aib_plugin::read_switches(&file).ok()?;
    if set.contains_key(PLUGIN) {
        return None;
    }
    aib_plugin::set_switch(&file, PLUGIN, other_hosts).ok()?;
    Some(other_hosts)
}

/// One host the plugin shows: its nickname and where it is listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub name: String,
    /// `"local"` (this machine, always first), `"lease"` (the aib-lease hosts file) or
    /// `"managed"` (the host page's list).
    pub kind: &'static str,
}

/// The hosts shown: this machine first (the hosts file's `"local"` one by its name, else
/// [`crate::host_sampler::LOCAL`]; 9ad07 12-18, Andy 「主機至少要有本機」), then the hosts file's
/// others, then the managed hosts; a name listed twice is shown once (the first). A preview
/// shows this machine only: it samples no other host (r41 #8).
pub fn rows(lease: &[(String, bool)], managed: &[String], preview: bool) -> Vec<Row> {
    let here = lease
        .iter()
        .find(|(_, local)| *local)
        .map_or(crate::host_sampler::LOCAL, |(name, _)| name.as_str());
    let mut out: Vec<Row> = vec![Row {
        name: here.to_owned(),
        kind: crate::host_sampler::LOCAL_KIND,
    }];
    if preview {
        return out;
    }
    for (name, local) in lease {
        if !local && !out.iter().any(|r| r.name == *name) {
            out.push(Row {
                name: name.clone(),
                kind: "lease",
            });
        }
    }
    for name in managed {
        if !out.iter().any(|r| r.name == *name) {
            out.push(Row {
                name: name.clone(),
                kind: "managed",
            });
        }
    }
    out
}

/// The samples the sampler keeps, by host name.
pub fn samples() -> std::sync::MutexGuard<'static, BTreeMap<String, Value>> {
    static S: std::sync::Mutex<BTreeMap<String, Value>> = std::sync::Mutex::new(BTreeMap::new());
    S.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The stream's answer: each host by name and kind, with its last sample's fields when it has
/// one (else `state: "waiting"`). Only the sample's own fields are copied, never a name or kind
/// of its own.
pub fn body(on: bool, rows: &[Row], kept: &BTreeMap<String, Value>, asof: &str) -> Value {
    if !on {
        return json!({"plugin_on": false, "stream": STREAM});
    }
    let hosts: Vec<Value> = rows
        .iter()
        .map(|r| {
            let mut h = json!({"name": r.name, "kind": r.kind, "state": WAITING});
            if let (Some(Value::Object(s)), Some(o)) = (kept.get(&r.name), h.as_object_mut()) {
                for (k, v) in s {
                    if k != "name" && k != "kind" {
                        o.insert(k.clone(), v.clone());
                    }
                }
            }
            h
        })
        .collect();
    json!({"plugin_on": true, "stream": STREAM, "asof": asof, "hosts": hosts})
}

/// The hosts files' names and the managed hosts' names now (blocking: a file and the store).
fn host_names(db: &aib_store::MessageDb) -> (Vec<(String, bool)>, Vec<String>) {
    let lease = aib_lease::hosts::load_config()
        .map(|(_, cfg)| {
            cfg.into_iter()
                .map(|h| (h.name, h.ssh == "local"))
                .collect()
        })
        .unwrap_or_default();
    let managed = db
        .managed_host_list()
        .map(|hs| hs.into_iter().map(|h| h.name).collect())
        .unwrap_or_default();
    (lease, managed)
}

/// The plugin's switch now, decided once first if it is `"auto"` and unset.
pub async fn on(st: &AppState) -> bool {
    let Some(home) = crate::plugins_page::home_now() else {
        return false;
    };
    // 預覽試跑 writes nothing: the "auto" switch is decided on a real run only
    if !crate::dryrun::on() {
        let db = st.messages.clone();
        let h = home.clone();
        let _ = tokio::task::spawn_blocking(move || {
            let (lease, managed) = host_names(&db);
            let others = lease.iter().filter(|(_, local)| !local).count();
            settle_in(&h, auto_on(others, managed.len()))
        })
        .await;
    }
    crate::plugins_page::builtin_on(&home, PLUGIN)
}

fn refuse(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(json!({ "code": code, "message": message, "request_id": request_id() })),
    )
        .into_response()
}

/// `act plugin_watch {id, visible, focus?}` from this pairing's built-in page (the caller,
/// [`crate::seat_input`], checks the page): kept [`WATCH_TTL`]. Only a plugin with a stream.
pub async fn watch_act(st: AppState, body: Value, page: String) -> Response {
    let Some((id, visible, focus)) = asked_watch(&body) else {
        return refuse(
            StatusCode::BAD_REQUEST,
            "bad_plugin_watch",
            "id, visible, focus?",
        );
    };
    if id != PLUGIN {
        return refuse(
            StatusCode::NOT_FOUND,
            "no_such_stream",
            "no plugin stream by that id",
        );
    }
    if !on(&st).await {
        return Json(json!({"done": true, "plugin_on": false})).into_response();
    }
    let watch = Watch {
        at: Instant::now(),
        visible,
        focus,
    };
    note_watch(&mut watches(), &page, &id, watch);
    // the sampler runs only while a page in front looks (spec r3 §5); a heartbeat wakes it
    crate::host_sampler::nudge();
    if visible {
        crate::host_sampler::ensure();
    }
    Json(json!({"done": true, "plugin_on": true, "ttl_s": WATCH_TTL.as_secs()})).into_response()
}

/// `GET /api/v1/plugins/{id}/data/{stream}` (spec r2 §3.2): the built-in page only; a seat, an
/// AI window or a user folder page is refused.
pub async fn data(
    State(st): State<AppState>,
    Extension(c): Extension<Caller>,
    UrlPath((id, stream)): UrlPath<(String, String)>,
) -> Response {
    let built_in = match &c {
        Caller::StartupToken => true,
        Caller::Page(p) => !crate::seat_input::held_as_user_page(p).await,
        Caller::Anonymous | Caller::Seat(_) => false,
    };
    if !built_in {
        return refuse(
            StatusCode::FORBIDDEN,
            "plugin_data_built_in_page_only",
            "a plugin's data is read by the built-in page only",
        );
    }
    if id != PLUGIN || stream != STREAM {
        return refuse(
            StatusCode::NOT_FOUND,
            "no_such_stream",
            "no such plugin stream",
        );
    }
    // read only: the "auto" switch is decided by the heartbeat act, never by a read
    let on = crate::plugins_page::home_now()
        .is_some_and(|h| crate::plugins_page::builtin_on(&h, PLUGIN));
    let db = st.messages.clone();
    let names = tokio::task::spawn_blocking(move || host_names(&db)).await;
    let Ok((lease, managed)) = names else {
        return refuse(
            StatusCode::INTERNAL_SERVER_ERROR,
            "hosts_not_read",
            "hosts not read",
        );
    };
    let mut kept = samples().clone();
    let epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);
    crate::host_sampler::aged(&mut kept, epoch);
    let now = crate::sessions::now_rfc3339();
    let preview = crate::preview::is_preview();
    Json(body(on, &rows(&lease, &managed, preview), &kept, &now)).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spec r2 §3.2 / §8 (9ad07 12-15): the page's heartbeat says who looks and at which host;
    /// a hidden page or one past 45 s is nobody (the sampler stops); the switch `"auto"` is
    /// decided once, from whether this computer has another host, and the user's word stays;
    /// the stream names hosts by nickname and kind, `waiting` until sampled.
    #[test]
    fn the_host_plugin_samples_only_while_a_page_looks_and_lists_hosts_by_name() {
        // the heartbeat's body: nothing else read
        assert_eq!(
            asked_watch(&json!({"type": "plugin_watch", "id": "aib-host", "visible": true})),
            Some(("aib-host".into(), true, None))
        );
        assert_eq!(
            asked_watch(&json!({"id": "aib-host", "visible": true, "focus": "andymini"})),
            Some(("aib-host".into(), true, Some("andymini".into())))
        );
        for bad in [
            json!({"id": "aib-host"}),
            json!({"id": "aib-host", "visible": "yes"}),
            json!({"id": "aib-host", "visible": true, "focus": 3}),
            json!({"id": "aib-host", "visible": true, "focus": ""}),
            json!({"id": "aib-host", "visible": true, "focus": "x".repeat(NAME_MAX + 1)}),
            json!({"id": "aib-host", "visible": true, "host": "andymini"}),
        ] {
            assert_eq!(asked_watch(&bad), None, "reason: bad_watch_read {bad}");
        }
        // who looks: a visible page within 45 s; its focus; a hidden one is nobody
        let t0 = Instant::now();
        let mut w = Watches::new();
        assert_eq!(looking(&mut w, PLUGIN, t0), None, "reason: nobody_looked");
        let at = |visible, focus: Option<&str>| Watch {
            at: t0,
            visible,
            focus: focus.map(str::to_owned),
        };
        note_watch(&mut w, "p1", PLUGIN, at(false, None));
        assert_eq!(
            looking(&mut w, PLUGIN, t0),
            None,
            "reason: hidden_page_looked"
        );
        note_watch(&mut w, "p2", PLUGIN, at(true, Some("andymini")));
        note_watch(&mut w, "p3", PLUGIN, at(true, None));
        note_watch(&mut w, "p4", "other", at(true, Some("linmini")));
        let seen = looking(&mut w, PLUGIN, t0 + Duration::from_secs(44));
        assert_eq!(
            seen,
            Some(BTreeSet::from(["andymini".to_owned()])),
            "reason: focus_not_read"
        );
        // past 45 s: nobody, and the stale ones are gone
        assert_eq!(
            looking(&mut w, PLUGIN, t0 + WATCH_TTL),
            None,
            "reason: stale_watch_kept"
        );
        assert!(w.is_empty(), "reason: stale_watch_kept");
        // "auto": another host ⇒ on, none ⇒ off; decided once, the user's word kept
        assert!(auto_on(1, 0) && auto_on(0, 1));
        assert!(!auto_on(0, 0), "reason: auto_on_without_hosts");
        let h = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(aib_plugin::switches_file(h.path()).parent().unwrap()).unwrap();
        aib_plugin::set_switch(&aib_plugin::switches_file(h.path()), "disk-clean", false).unwrap();
        assert_eq!(
            settle_in(h.path(), true),
            Some(true),
            "reason: auto_not_decided"
        );
        assert_eq!(
            settle_in(h.path(), false),
            None,
            "reason: auto_decided_again"
        );
        let set = aib_plugin::read_switches(&aib_plugin::switches_file(h.path())).unwrap();
        assert_eq!(set.get(PLUGIN), Some(&true));
        aib_plugin::set_switch(&aib_plugin::switches_file(h.path()), PLUGIN, false).unwrap();
        assert_eq!(
            settle_in(h.path(), true),
            None,
            "reason: user_switch_overwritten"
        );
        // the rows: the hosts file's without its local one, then the managed; once each
        let lease = vec![
            ("andymini".to_owned(), false),
            ("me".to_owned(), true),
            // a second name for this machine: it is on the first row already
            ("me-too".to_owned(), true),
            ("linmini".to_owned(), false),
        ];
        let managed = vec!["linmini".to_owned(), "t-box".to_owned()];
        let r = rows(&lease, &managed, false);
        let got: Vec<(&str, &str)> = r.iter().map(|x| (x.name.as_str(), x.kind)).collect();
        assert_eq!(
            got,
            vec![
                ("me", "local"),
                ("andymini", "lease"),
                ("linmini", "lease"),
                ("t-box", "managed")
            ],
            "reason: rows_wrong"
        );
        // the stream: waiting until sampled; a sample's own name / kind never taken
        let mut kept = BTreeMap::new();
        kept.insert(
            "andymini".to_owned(),
            json!({"state": "ok", "cpu": {"used_pct": 12.5}, "name": "evil", "kind": "x"}),
        );
        let b = body(true, &r, &kept, "2026-12-15T00:00:00Z");
        assert_eq!(b["stream"], STREAM);
        assert_eq!(b["hosts"][1]["state"], "ok");
        assert_eq!(b["hosts"][1]["cpu"]["used_pct"], 12.5);
        assert_eq!(
            b["hosts"][1]["name"], "andymini",
            "reason: sample_named_host"
        );
        assert_eq!(b["hosts"][1]["kind"], "lease", "reason: sample_named_host");
        assert_eq!(
            b["hosts"][2]["state"], WAITING,
            "reason: unsampled_not_waiting"
        );
        assert_eq!(
            body(false, &r, &kept, "x"),
            json!({"plugin_on": false, "stream": STREAM}),
            "reason: off_plugin_said_hosts"
        );
        // 9ad07 12-18: this machine is always first, by its own name or `local`; a preview
        // lists it alone
        let only: Vec<(String, &str)> = rows(&lease, &managed, true)
            .into_iter()
            .map(|x| (x.name, x.kind))
            .collect();
        assert_eq!(
            only,
            vec![("me".to_owned(), "local")],
            "reason: preview_rows_others"
        );
        let none = rows(&lease[..1], &[], false);
        assert_eq!(
            (none[0].name.as_str(), none[0].kind, none.len()),
            (crate::host_sampler::LOCAL, "local", 2),
            "reason: local_row_missing"
        );
    }
}
