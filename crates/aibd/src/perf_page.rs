//! 外掛「效能與溫度」(`perf-thermal`; Andy 11-27 22:26 + 22:3x; DESIGN-plugins-perf-clean-ebab8-1127
//! r1 §B, 3e53b PRE-READ-plugins-perf-clean r1 B1 B2), first part: lowering the priority of the
//! processes aibd started. Collecting idle seats is the second part (not here yet).
//!
//! - **Automatic**, while the plugin is switched on: the thermal sampler ([`crate::thermal`])
//!   reads the switch each round. When it would reap (too hot, held), every running session aibd
//!   started is lowered instead, once each ([`auto_round`]); when it would refuse new sessions
//!   (`nogo`), new sessions are refused for real. A machine whose temperature cannot be read is
//!   never refused (that is only an inconvenience). Nothing is stopped or killed, and no process
//!   aibd did not start is touched.
//! - **The 優化 button**: `{"type":"perf_plan"}` lists what can be done; `{"type":"perf_apply",
//!   "items":[{"kind":"lower","id":<session id>}]}` asks the owner (fingerprint), then lowers
//!   only the listed sessions that still run now ([`apply`]); the page's ids are only a choice
//!   among aibd's own running sessions, never a process.
//! - **Switched off**: Windows gives the lowered sessions their normal priority back (the Job
//!   limit is dropped); macOS cannot (a user cannot raise a process back without root), so
//!   only sessions started later are no longer lowered, and the plan says so (`restore`).
//!
//! Which process is "ours" is never a pid alone (3e53b r1 B1): macOS checks each recorded pid's
//! start time and unique id right before the call (the session tree's signal check); Windows
//! acts on the session's held Job handle. Events `perf.applied {what, count, auto, by?}`: no
//! command line, no argv.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::api::AppState;
use crate::owner_ok::{Ask, Asked};
use crate::platform::session::Lowered;

pub const PLAN: &str = "perf_plan";
pub const APPLY: &str = "perf_apply";
/// The operation the owner approves.
pub const OP_APPLY: &str = "perf.apply";
/// The plugin's name in the plugin area.
pub const PLUGIN: &str = crate::plugins_page::PERF_THERMAL;
/// The most items one apply takes.
pub const MAX_ITEMS: usize = 32;
/// The most seats the window names (the rest are counted).
pub const SEATS_SHOWN: usize = 6;

type Fail = (StatusCode, &'static str);

/// The switch as the sampler last read it.
static ON: AtomicBool = AtomicBool::new(false);
/// Sessions lowered (by the sampler or an apply), until they end or (Windows) are given back.
static LOWERED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

pub(crate) fn lowered() -> std::sync::MutexGuard<'static, BTreeSet<String>> {
    LOWERED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Whether the built-in `perf-thermal` is switched on under `home` (6770f IFACE-disk-clean r1b:
/// built into aibd, default off). A switches file that cannot be read is off.
pub fn plugin_on_at(home: &Path) -> bool {
    crate::plugins_page::builtin_on(home, PLUGIN)
}

fn home_now() -> Option<PathBuf> {
    aib_plugin::home(
        std::env::var("EZ2_AIB_HOME").ok().as_deref(),
        std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)
            .as_deref(),
    )
}

/// Read the switch now (a file read) and remember it for [`on`].
pub fn read_switch() -> bool {
    let on = home_now().is_some_and(|h| plugin_on_at(&h));
    ON.store(on, Ordering::SeqCst);
    on
}

/// The switch as last read (no file read; for paths under a lock).
pub fn on() -> bool {
    ON.load(Ordering::SeqCst)
}

/// What the macOS / Windows switch-off does to lowered sessions, for the plan.
pub fn restore_word() -> &'static str {
    if cfg!(windows) {
        "given_back"
    } else {
        "new_sessions_only"
    }
}

/// What one sampler round did.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Round {
    pub lowered_sessions: usize,
    pub processes: usize,
    pub given_back: usize,
}

/// One sampler round (the switch is read by the caller): `hot` = the guard would reap now.
/// `running` = the ids of aibd's running sessions; `set_low(id, low)` acts on one of them.
pub fn auto_round(
    low: &mut BTreeSet<String>,
    was_on: bool,
    now_on: bool,
    hot: bool,
    running: &[String],
    mut set_low: impl FnMut(&str, bool) -> Result<Lowered, &'static str>,
) -> Round {
    let mut out = Round::default();
    // ended sessions leave the set
    low.retain(|id| running.contains(id));
    if was_on && !now_on {
        // switched off: Windows gives back; macOS cannot (only new sessions are not lowered)
        if cfg!(windows) {
            for id in std::mem::take(low) {
                if set_low(&id, false).is_ok() {
                    out.given_back += 1;
                }
            }
        }
        return out;
    }
    if !(now_on && hot) {
        return out;
    }
    for id in running {
        if low.contains(id) {
            continue;
        }
        if let Ok(l) = set_low(id, true) {
            low.insert(id.clone());
            out.lowered_sessions += 1;
            out.processes += l.done;
        }
    }
    out
}

/// A running session as the plan lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proc {
    pub id: String,
    pub seat: Option<String>,
    pub started_at: String,
    /// aibd lowered it already (AUDIT-empty-finger-f163c-1128 #8: not asked for again).
    pub lowered: bool,
}

/// The running sessions of `list`.
pub fn running_of(list: &[crate::sessions::Session]) -> Vec<Proc> {
    let low = lowered().clone();
    list.iter()
        .filter(|s| s.state == "running" && s.pid != 0)
        .map(|s| Proc {
            id: s.id.clone(),
            seat: s.seat_id.clone(),
            started_at: s.started_at.clone(),
            lowered: low.contains(&s.id),
        })
        .collect()
}

/// `perf_plan`.
pub fn plan(on: bool, running: &[Proc], thermal: Option<Value>) -> Value {
    let low = lowered();
    let processes: Vec<Value> = running
        .iter()
        .map(|p| {
            json!({"id": p.id, "seat": p.seat, "started_at": p.started_at,
                "lowered": low.contains(&p.id)})
        })
        .collect();
    json!({
        "plugin_on": on,
        "mode": if on { "auto" } else { "off" },
        "thermal": thermal,
        "restore": restore_word(),
        "processes": processes,
        // collecting idle seats: the second part
        "seats": [],
    })
}

/// The sessions an apply names, checked: at most [`MAX_ITEMS`], kind `lower`, each once.
pub fn items_of(body: &Value) -> Result<Vec<String>, Fail> {
    let items = body["items"]
        .as_array()
        .filter(|a| !a.is_empty() && a.len() <= MAX_ITEMS)
        .ok_or((StatusCode::BAD_REQUEST, "items"))?;
    let mut ids = BTreeSet::new();
    for it in items {
        if it["kind"].as_str() != Some("lower") {
            return Err((StatusCode::BAD_REQUEST, "kind"));
        }
        let id = it["id"]
            .as_str()
            .filter(|i| {
                (1..=64).contains(&i.len())
                    && i.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            })
            .ok_or((StatusCode::BAD_REQUEST, "id"))?;
        ids.insert(id.to_owned());
    }
    Ok(ids.into_iter().collect())
}

/// The seats the window names: the first [`SEATS_SHOWN`], then how many more.
fn seats_line(chosen: &[&Proc]) -> String {
    let mut seats: Vec<String> = chosen
        .iter()
        .map(|p| {
            p.seat.as_deref().map_or_else(
                || "(無席)".to_owned(),
                |s| s.trim_start_matches("seat_").chars().take(8).collect(),
            )
        })
        .collect();
    seats.dedup();
    let more = seats.len().saturating_sub(SEATS_SHOWN);
    seats.truncate(SEATS_SHOWN);
    let mut line = seats.join(" ");
    if more > 0 {
        line.push_str(&format!(" 另 {more} 席"));
    }
    line
}

/// What `perf_apply` lowers, decided before anything is lowered (預覽試跑, 3e53b M2): the ids the
/// page named, and those of them aibd runs now.
#[derive(Debug)]
pub struct Lower<'a> {
    pub ids: Vec<String>,
    pub chosen: Vec<&'a Proc>,
    /// Asked for, running, but lowered by aibd already (AUDIT-empty-finger #8): not asked again.
    pub already: Vec<&'a str>,
}

/// [`apply`]'s checks, read only: the switch on, the items well formed, at least one running.
pub fn plan_lower<'a>(on: bool, running: &'a [Proc], body: &Value) -> Result<Lower<'a>, Fail> {
    if !on {
        return Err((StatusCode::CONFLICT, "plugin_off"));
    }
    let ids = items_of(body)?;
    let chosen: Vec<&Proc> = running.iter().filter(|p| ids.contains(&p.id)).collect();
    if chosen.is_empty() {
        return Err((StatusCode::CONFLICT, "not_running"));
    }
    let already: Vec<&str> = chosen
        .iter()
        .filter(|p| p.lowered)
        .map(|p| p.id.as_str())
        .collect();
    let chosen: Vec<&Proc> = chosen.into_iter().filter(|p| !p.lowered).collect();
    Ok(Lower {
        ids,
        chosen,
        already,
    })
}

/// The owner's window for lowering `chosen`.
pub fn lower_ask(chosen: &[&Proc], by: &str) -> Ask {
    let chosen_ids: Vec<&str> = chosen.iter().map(|p| p.id.as_str()).collect();
    Ask {
        category: aib_approve::category::Category::Command,
        operation: OP_APPLY,
        resource: format!("降優先級 {} 個 · {}", chosen.len(), seats_line(chosen)),
        params: serde_json::to_vec(&json!({"kind": "lower", "ids": chosen_ids,
            "n": chosen.len()}))
        .unwrap_or_default(),
        by: by.to_owned(),
    }
}

/// 預覽試跑: what [`apply`] would lower (each session aibd runs now) and skip.
pub fn lower_would(l: &Lower) -> Value {
    let lower: Vec<Value> = l
        .chosen
        .iter()
        .map(|p| json!({"id": p.id, "seat": p.seat}))
        .collect();
    let skip: Vec<Value> = l
        .ids
        .iter()
        .filter(|i| !l.chosen.iter().any(|p| &p.id == *i))
        .map(|i| {
            let why = if l.already.contains(&i.as_str()) {
                "already_lowered"
            } else {
                "not_running"
            };
            json!({"id": i, "why": why})
        })
        .collect();
    json!({"lower": lower, "skip": skip})
}

/// The confirm card's lines for lowering `count` sessions.
pub fn lower_shown(count: usize) -> Value {
    json!([{"k": "行程", "v": format!("{count} 個(AIB 自己開的)")},
        {"k": "", "v": "只降優先級,不關、不殺"}])
}

/// 預覽試跑 (3e53b M1 M2): `perf_apply` while dry: the plan the run takes, nothing lowered.
pub fn dry_act(on: bool, running: &[Proc], body: &Value, by: &str) -> Response {
    let l = match plan_lower(on, running, body) {
        Ok(l) => l,
        Err((s, w)) => return refuse(s, w),
    };
    // all lowered already: the same answer the run gives, no window (AUDIT-empty-finger #8)
    if l.chosen.is_empty() {
        return Json(json!({"done": true, "nothing": true, "reason": "already_lowered"}))
            .into_response();
    }
    let a = lower_ask(&l.chosen, by);
    let shown = lower_shown(l.chosen.len());
    let Some(ticket) = body["ticket"].as_str() else {
        return crate::dryrun::asked(&a, shown);
    };
    if !crate::owner_ok::dry_for(ticket, &a) {
        return crate::repos::not_approved();
    }
    let sha = crate::owner_ok::params_sha256(&a.params);
    crate::dryrun::would(OP_APPLY, &sha, shown, lower_would(&l))
}

/// What an apply did.
#[derive(Debug)]
pub enum Done {
    Asked {
        asked: Asked,
        count: usize,
    },
    Applied {
        lowered: Vec<String>,
        skipped: Vec<(String, &'static str)>,
        processes: usize,
    },
    /// Nothing to do: no fingerprint asked (AUDIT-empty-finger §五 1).
    Nothing {
        reason: &'static str,
    },
}

const NOT_APPROVED: &str = "owner_check_not_approved";

/// `perf_apply`: only sessions in `running` (aibd's own, running now) are asked for and lowered;
/// any other id is skipped, never looked up as a process.
pub fn apply(
    on: bool,
    running: &[Proc],
    body: &Value,
    by: &str,
    ask: impl FnOnce(&Ask) -> Asked,
    approved: impl FnOnce(&str, &Ask) -> bool,
    mut set_low: impl FnMut(&str) -> Result<Lowered, &'static str>,
) -> Result<Done, Fail> {
    let Lower {
        ids,
        chosen,
        already,
    } = plan_lower(on, running, body)?;
    // AUDIT-empty-finger-f163c-1128 #8: those aibd lowered already are not asked for again;
    // none left ⇒ nothing to do, and no fingerprint (the dry plan says the same)
    if chosen.is_empty() {
        return Ok(Done::Nothing {
            reason: "already_lowered",
        });
    }
    let chosen_ids: Vec<&str> = chosen.iter().map(|p| p.id.as_str()).collect();
    let a = lower_ask(&chosen, by);
    let Some(ticket) = body["ticket"].as_str() else {
        return Ok(Done::Asked {
            asked: ask(&a),
            count: chosen.len(),
        });
    };
    if !approved(ticket, &a) {
        return Err((StatusCode::FORBIDDEN, NOT_APPROVED));
    }
    let mut lowered_now = Vec::new();
    let mut skipped: Vec<(String, &'static str)> = ids
        .iter()
        .filter(|i| !chosen_ids.contains(&i.as_str()))
        .map(|i| {
            let why = if already.contains(&i.as_str()) {
                "already_lowered"
            } else {
                "not_running"
            };
            (i.clone(), why)
        })
        .collect();
    let mut processes = 0;
    for id in chosen_ids {
        match set_low(id) {
            Ok(l) => {
                lowered().insert(id.to_owned());
                processes += l.done;
                lowered_now.push(id.to_owned());
            }
            Err(w) => skipped.push((id.to_owned(), w)),
        }
    }
    Ok(Done::Applied {
        lowered: lowered_now,
        skipped,
        processes,
    })
}

/// A perf act from the built-in page `by` (the gate is in seat_input).
pub async fn page_act(st: AppState, kind: &str, body: Value, by: String) -> Response {
    let on = tokio::task::spawn_blocking(read_switch)
        .await
        .unwrap_or(false);
    let running = running_of(&st.sessions.list());
    if kind == PLAN {
        let thermal = st.thermal.as_ref().map(|g| g.summary());
        return Json(plan(on, &running, thermal)).into_response();
    }
    if kind != APPLY {
        return refuse(StatusCode::BAD_REQUEST, "type");
    }
    if crate::dryrun::on() {
        return dry_act(on, &running, &body, &by);
    }
    // the ask is made here, not on a blocking thread: a batch of asks is collected per task
    let ss = st.sessions.clone();
    let done = apply(
        on,
        &running,
        &body,
        &by,
        crate::owner_ok::ask,
        crate::owner_ok::approved_for,
        |id| ss.set_low(id, true),
    );
    match done {
        Ok(Done::Asked { asked, count }) => match asked {
            Asked::Ticket(t) => (
                StatusCode::ACCEPTED,
                Json(
                    json!({"done": false, "ticket": t, "reason": "owner_check_pending",
                    "count": count, "words": "降低 AIB 自己開的行程的優先級",
                    "shown": lower_shown(count)}),
                ),
            )
                .into_response(),
            Asked::Unavailable(why) => {
                let mut v = crate::owner_ok::refusal(why);
                v["request_id"] = json!(crate::guard::request_id());
                (StatusCode::FORBIDDEN, Json(v)).into_response()
            }
        },
        Ok(Done::Applied {
            lowered,
            skipped,
            processes,
        }) => {
            crate::seats::side_event(
                &st,
                "perf",
                "perf.applied",
                json!({"what": "lower", "count": processes, "sessions": lowered.len(),
                    "auto": false, "by": by}),
            )
            .await;
            let skipped: Vec<Value> = skipped
                .into_iter()
                .map(|(id, why)| json!({"id": id, "why": why}))
                .collect();
            Json(json!({"done": true, "lowered": lowered, "skipped": skipped,
                "processes": processes, "restore": restore_word()}))
            .into_response()
        }
        Ok(Done::Nothing { reason }) => {
            Json(json!({"done": true, "nothing": true, "reason": reason})).into_response()
        }
        Err((_, NOT_APPROVED)) => crate::repos::not_approved(),
        Err((s, w)) => refuse(s, w),
    }
}

fn refuse(status: StatusCode, reason: &str) -> Response {
    let code = match status {
        StatusCode::BAD_REQUEST => "invalid_request",
        StatusCode::CONFLICT => "conflict",
        _ => "forbidden",
    };
    (
        status,
        Json(json!({"code": code, "reason": reason, "request_id": crate::guard::request_id()})),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    const BY: &str = "page:0011223344556677";

    fn procs(ids: &[&str]) -> Vec<Proc> {
        ids.iter()
            .enumerate()
            .map(|(i, id)| Proc {
                id: (*id).to_owned(),
                seat: Some(format!("seat_s{i}abc")),
                started_at: "2026-11-27T14:00:00Z".into(),
                lowered: false,
            })
            .collect()
    }

    /// AUDIT-empty-finger #8: every chosen one lowered already ⇒ nothing to do, nothing asked;
    /// some lowered ⇒ only the others are asked for.
    #[test]
    fn those_lowered_already_are_not_asked_for_again() {
        let mut running = procs(&["s_a", "s_b"]);
        running[0].lowered = true;
        let only_a = json!({"items": [{"kind": "lower", "id": "s_a"}]});
        let d = apply(
            true,
            &running,
            &only_a,
            BY,
            |_| panic!("reason: asked_for_nothing"),
            |_, _| unreachable!(),
            |_| unreachable!(),
        )
        .unwrap();
        assert!(
            matches!(
                d,
                Done::Nothing {
                    reason: "already_lowered"
                }
            ),
            "{d:?}"
        );
        let both =
            json!({"items": [{"kind": "lower", "id": "s_a"}, {"kind": "lower", "id": "s_b"}]});
        let seen = Mutex::new(Vec::new());
        let d = apply(
            true,
            &running,
            &both,
            BY,
            |a| {
                seen.lock().unwrap().push(a.clone());
                Asked::Ticket("t_1".into())
            },
            |_, _| unreachable!(),
            |_| unreachable!(),
        )
        .unwrap();
        assert!(matches!(d, Done::Asked { count: 1, .. }), "{d:?}");
        let p: Value = serde_json::from_slice(&seen.lock().unwrap()[0].params).unwrap();
        assert_eq!(p["ids"], json!(["s_b"]));
    }

    fn one() -> Result<Lowered, &'static str> {
        Ok(Lowered {
            done: 2,
            skipped: 0,
        })
    }

    /// S-P2 (3e53b r1 共通 / C1 for this act): the page's ids are only a choice among aibd's own
    /// running sessions; an id that does not run is never lowered, and none is asked for alone.
    #[test]
    fn only_running_sessions_of_aibd_are_asked_for_and_lowered() {
        let running = procs(&["s_a", "s_b"]);
        let body =
            json!({"items": [{"kind": "lower", "id": "s_a"}, {"kind": "lower", "id": "s_x"}]});
        let seen = Mutex::new(Vec::new());
        let d = apply(
            true,
            &running,
            &body,
            BY,
            |a| {
                seen.lock().unwrap().push(a.clone());
                Asked::Ticket("t_1".into())
            },
            |_, _| unreachable!(),
            |_| unreachable!(),
        )
        .unwrap();
        assert!(matches!(d, Done::Asked { count: 1, .. }), "{d:?}");
        let a = seen.lock().unwrap()[0].clone();
        let p: Value = serde_json::from_slice(&a.params).unwrap();
        assert_eq!(
            p["ids"],
            json!(["s_a"]),
            "reason: asked_for_a_session_not_running"
        );
        assert!(a.resource.contains("s0abc"), "{}", a.resource);
        let mut b2 = body.clone();
        b2["ticket"] = json!("t_1");
        let mut called = Vec::new();
        let d = apply(
            true,
            &running,
            &b2,
            BY,
            |_| unreachable!(),
            |t, x| t == "t_1" && x.params == a.params,
            |id| {
                called.push(id.to_owned());
                one()
            },
        )
        .unwrap();
        assert_eq!(called, ["s_a"], "reason: lowered_what_the_page_named");
        let Done::Applied {
            lowered,
            skipped,
            processes,
        } = d
        else {
            panic!("reason: not_applied")
        };
        assert_eq!(lowered, ["s_a"]);
        assert_eq!(skipped, [("s_x".to_owned(), "not_running")]);
        assert_eq!(processes, 2);
        let none = apply(
            true,
            &running,
            &json!({"items": [{"kind": "lower", "id": "s_x"}]}),
            BY,
            |_| unreachable!(),
            |_, _| unreachable!(),
            |_| unreachable!(),
        );
        assert_eq!(none.unwrap_err(), (StatusCode::CONFLICT, "not_running"));
    }

    /// Off, or no approval: nothing is lowered.
    #[test]
    fn off_or_unapproved_lowers_nothing() {
        let running = procs(&["s_a"]);
        let body = json!({"items": [{"kind": "lower", "id": "s_a"}], "ticket": "t"});
        let off = apply(
            false,
            &running,
            &body,
            BY,
            |_| unreachable!(),
            |_, _| true,
            |_| unreachable!(),
        );
        assert_eq!(off.unwrap_err(), (StatusCode::CONFLICT, "plugin_off"));
        let no = apply(
            true,
            &running,
            &body,
            BY,
            |_| unreachable!(),
            |_, _| false,
            |_| unreachable!(),
        );
        assert_eq!(no.unwrap_err(), (StatusCode::FORBIDDEN, NOT_APPROVED));
        for bad in [
            json!({}),
            json!({"items": []}),
            json!({"items": [{"kind": "kill", "id": "s_a"}]}),
            json!({"items": [{"kind": "lower", "id": "../x"}]}),
        ] {
            assert!(
                apply(
                    true,
                    &running,
                    &bad,
                    BY,
                    |_| unreachable!(),
                    |_, _| true,
                    |_| unreachable!()
                )
                .is_err(),
                "{bad}"
            );
        }
    }

    /// Automatic: only while on and hot, each running session once; switched off gives back on
    /// Windows only; ended sessions leave the set.
    #[test]
    fn the_sampler_lowers_each_once_while_on_and_hot() {
        let mut low = BTreeSet::new();
        let running = vec!["s_1".to_owned(), "s_2".to_owned()];
        let mut calls = Vec::new();
        let mut f = |id: &str, low: bool| {
            calls.push((id.to_owned(), low));
            one()
        };
        assert_eq!(
            auto_round(&mut low, true, true, false, &running, &mut f),
            Round::default()
        );
        assert_eq!(
            auto_round(&mut low, false, false, true, &running, &mut f),
            Round::default()
        );
        let r = auto_round(&mut low, true, true, true, &running, &mut f);
        assert_eq!((r.lowered_sessions, r.processes), (2, 4));
        let again = auto_round(&mut low, true, true, true, &running, &mut f);
        assert_eq!(again.lowered_sessions, 0, "reason: lowered_twice");
        let off = auto_round(&mut low, true, false, true, &running, &mut f);
        assert_eq!(off.given_back, if cfg!(windows) { 2 } else { 0 });
        assert!(calls.iter().all(|(_, l)| *l || cfg!(windows)), "{calls:?}");
        // an ended session leaves the set
        let mut low = BTreeSet::from(["s_gone".to_owned()]);
        let _ = auto_round(&mut low, true, true, false, &running, |_, _| one());
        assert!(low.is_empty(), "{low:?}");
    }

    /// The switch: the built-in plugin, default off; on only when the switches file says so; a
    /// switches file that does not read is off.
    #[test]
    fn the_switch_is_the_built_in_plugins() {
        let h = tempfile::tempdir().unwrap();
        assert!(!plugin_on_at(h.path()), "reason: default_off_read_as_on");
        let sw = aib_plugin::switches_file(h.path());
        std::fs::create_dir_all(sw.parent().unwrap()).unwrap();
        std::fs::write(&sw, "{}").unwrap();
        assert!(!plugin_on_at(h.path()), "reason: default_off_read_as_on");
        std::fs::write(&sw, format!("{{\"{PLUGIN}\": \"on\"}}")).unwrap();
        assert!(plugin_on_at(h.path()));
        std::fs::write(&sw, "{").unwrap();
        assert!(
            !plugin_on_at(h.path()),
            "reason: unreadable_switches_read_as_on"
        );
    }

    #[test]
    fn the_window_names_at_most_six_seats() {
        let ps = procs(&["a", "b", "c", "d", "e", "f", "g", "h"]);
        let refs: Vec<&Proc> = ps.iter().collect();
        let line = seats_line(&refs);
        assert!(line.ends_with(" 另 2 席"), "{line}");
    }

    /// 預覽試跑 DR8 (3e53b M2): what a dry perf_apply says it would lower is what the run lowers.
    #[test]
    fn the_dry_plan_is_what_the_run_lowers() {
        let running = procs(&["s_a", "s_b"]);
        let body = json!({"items": [{"kind": "lower", "id": "s_b"}, {"kind": "lower", "id": "s_x"}],
            "ticket": "t_1"});
        let l = plan_lower(true, &running, &body).unwrap();
        let would = lower_would(&l);
        assert_eq!(would["lower"][0]["id"], "s_b");
        assert_eq!(would["skip"], json!([{"id": "s_x", "why": "not_running"}]));
        let a = lower_ask(&l.chosen, BY);
        let mut called = Vec::new();
        apply(
            true,
            &running,
            &body,
            BY,
            |_| unreachable!(),
            |t, x| t == "t_1" && x.params == a.params,
            |id| {
                called.push(id.to_owned());
                one()
            },
        )
        .unwrap();
        let said: Vec<&str> = would["lower"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|v| v["id"].as_str())
            .collect();
        assert_eq!(called, said, "reason: run_is_not_the_plan");
        assert_eq!(
            plan_lower(false, &running, &body).map(|_| ()),
            Err((StatusCode::CONFLICT, "plugin_off"))
        );
    }
}
