//! AI Dev Flow 組隊 「同意，開始做」 (`dev_flow_team_open`): AIB opens each of the team's plan that is
//! not opened yet and names it for its tasks. The page asks once and may be closed after it: the
//! act goes on to its end all the same ([`crate::dev_flow_desk::followed`]), so nobody is left
//! open with no task because a page was closed between the two.
//!
//! - `dev_flow_team_open {project, version}`: the built-in page's only. `version` is the plan the
//!   person saw; another one by now is 409 `team_changed` and nobody is opened.
//! - **Nothing new may be done by it**: each open and each naming is the page's own act
//!   (`seat_open`, `dev_flow_item_assign`), sent through `POST /api/v1/act`'s own way as that
//!   page, with every check of it. It is no way round one of them.
//! - Who is missing is read when it runs ([`crate::dev_flow_crew`]) and one runs at a time, each
//!   place with a key of its own: two pages that ask at once open a place once, and asked again
//!   it does only what is left. So it takes no key.
//! - One that does not open, or is refused a task, does not hold the others: each is said, with
//!   the code it was refused with. The page has the words (R22).

use crate::api::AppState;
use crate::dev_flow::{gate, not_finished, opened, plugin_on, read_failed, Refused};
use crate::dev_flow_api::{bad, id_ok, parse, said};
use crate::dev_flow_crew::REVIEWERS;
use crate::guard::Caller;
use aib_store::flow::Role;
use axum::http::StatusCode;
use axum::response::Response;
use serde::Deserialize;
use serde_json::{json, Value};
use std::future::Future;
use std::pin::Pin;

/// The person agreed to the team: AIB opens it.
pub const TEAM_OPEN: &str = "dev_flow_team_open";
const TAKES: &str = "type, project, version";

/// A writer of the plan has no folder to have its copy from: the person says whose it is first.
const NO_FOLDER: &str = "folder_not_chosen";
/// Its persona is one the plan only names, not made yet.
const NOT_MADE: &str = "persona_not_made";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct In {
    #[serde(rename = "type")]
    _kind: String,
    project: String,
    version: i64,
}

/// The status and the body of an answer.
type Told = (u16, Value);

/// One of the plan with something left to do for it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Todo {
    who: String,
    role: Role,
    /// Who it is, opened already; none: `open` opens it.
    seat: Option<String>,
    /// The act that opens it; none and no seat: why it cannot be asked for.
    open: Result<Option<Value>, &'static str>,
    /// The tasks to name it for.
    left: Vec<String>,
}

/// Who of `view` (the read of the team) is missing or lacks a task, in the plan's order.
/// `folder`: the seat whose folder the project is worked in.
fn todo(view: &Value, project: &str, folder: Option<&str>) -> Result<Vec<Todo>, Refused> {
    let plan = &view["team"]["plan"];
    let Some(rows) = view["opened"].as_array() else {
        return Err(changed("the team is of an older breakdown; make it again"));
    };
    let mut out = Vec::new();
    for r in rows {
        let who = r["who"].as_str().unwrap_or_default();
        let (role, s) = if REVIEWERS.contains(&who) {
            (Role::Review, &plan[who])
        } else {
            let n = who.parse::<usize>().ok();
            (Role::Write, n.map_or(&Value::Null, |n| &plan["seats"][n]))
        };
        let left = r["left"].as_array().into_iter().flatten();
        let left: Vec<String> = left.filter_map(|t| Some(t.as_str()?.to_owned())).collect();
        let seat = r["seat"].as_str().map(str::to_owned);
        let open = match (seat.is_none(), r["key"].as_str()) {
            (true, Some(key)) => open_of(s, role, project, folder, key)?,
            // nobody is there and nobody is to be: no task of its own, or another has them all
            (true, None) => continue,
            (false, _) => Ok(None),
        };
        if seat.is_some() && left.is_empty() {
            continue;
        }
        out.push(Todo {
            who: who.to_owned(),
            role,
            seat,
            open,
            left,
        });
    }
    Ok(out)
}

/// The act that opens `s` of the plan: a writer in a copy of its own off `folder`.
fn open_of(
    s: &Value,
    role: Role,
    project: &str,
    folder: Option<&str>,
    key: &str,
) -> Result<Result<Option<Value>, &'static str>, Refused> {
    let persona = s["persona"].as_str().unwrap_or_default();
    if persona.starts_with(crate::dev_flow_team::NEW_PREFIX) {
        return Ok(Err(NOT_MADE));
    }
    let mut v = json!({
        "type": crate::seats::PAGE_OPEN, "provider": s["brand"], "mode": "work",
        "persona_uid": persona, "project_uid": project, "idem_key": key,
    });
    if let Some(m) = s["model"].as_str().filter(|m| !m.is_empty()) {
        v["model"] = json!(m);
    }
    if role == Role::Write {
        let Some(folder) = folder else {
            let msg = "whose folder the project is worked in is not chosen yet";
            return Err(Refused::new(StatusCode::CONFLICT, NO_FOLDER, msg));
        };
        v["with_seat"] = json!(folder);
        v["own_tree"] = json!(true);
    }
    Ok(Ok(Some(v)))
}

fn changed(message: &'static str) -> Refused {
    Refused::new(StatusCode::CONFLICT, "team_changed", message)
}

/// Do `all`, each act through `send` (its status and answer): one after another, so the first of
/// the plan has the first free place. What became of each: `{who, seat, opened, named, code,
/// status}`; `code` of the first act refused, null with none.
async fn run<S, F>(all: Vec<Todo>, send: S) -> Vec<Value>
where
    S: Fn(Value) -> F,
    F: Future<Output = Told>,
{
    let mut out = Vec::new();
    for t in all {
        let mut why: Option<(String, u16)> = None;
        let refused = |status: u16, v: &Value| {
            let code = v["code"].as_str().unwrap_or("internal");
            (code.to_owned(), status)
        };
        let (mut seat, mut made) = (t.seat, false);
        match t.open {
            Err(code) => why = Some((code.to_owned(), 409)),
            Ok(None) => {}
            Ok(Some(act)) => {
                let (status, v) = send(act).await;
                let is = v["seat"]["seat_id"].as_str().filter(|_| status < 300);
                // 202: it waits for a fingerprint, and there is no seat
                seat = is.map(str::to_owned);
                made = seat.is_some();
                if !made {
                    why = Some(refused(status, &v));
                }
            }
        }
        let mut named = 0;
        for item in t.left.iter().filter(|_| seat.is_some()) {
            let (status, v) = send(json!({
                "type": crate::dev_flow_api::ITEM_ASSIGN, "item": item, "role": t.role.as_str(),
                "seat": seat, "idem_key": format!("{TEAM_OPEN}-{}", crate::guard::request_id()),
            }))
            .await;
            if status < 300 {
                named += 1;
            } else if why.is_none() {
                why = Some(refused(status, &v));
            }
        }
        let (code, status) = why.map_or((None, None), |(c, s)| (Some(c), Some(s)));
        out.push(json!({
            "who": t.who, "seat": seat, "opened": made, "named": named,
            "left": t.left.len() - named, "code": code, "status": status,
        }));
    }
    out
}

/// The roles the plan adds and that are not there yet, each as the act that makes it.
fn roles_to_add(view: &Value) -> Vec<Value> {
    let there: Vec<&Value> = view["roles"].as_array().into_iter().flatten().collect();
    let adds = view["team"]["plan"]["adds"]["roles"].as_array();
    let missing = |a: &&Value| !there.iter().any(|r| r["name"] == a["name"]);
    let adds = adds.into_iter().flatten().filter(missing);
    let what = |a: &Value| a["what"].as_str().unwrap_or_default().to_owned();
    adds.map(|a| {
        json!({ "type": "role_add", "name": a["name"], "what": what(a),
                "idem_key": format!("{TEAM_OPEN}-{}", crate::guard::request_id()) })
    })
    .collect()
}

/// `body` sent as `page` sends it: every check of the act is in there. On the heap and of a named
/// type, for the way in is this act's own too.
fn sent(st: AppState, page: Caller, body: Value) -> Pin<Box<dyn Future<Output = Told> + Send>> {
    Box::pin(async move {
        let (st, page) = (axum::extract::State(st), axum::Extension(page));
        let r = crate::seat_input::act(st, page, Some(axum::Json(body))).await;
        let status = r.status().as_u16();
        let bytes = axum::body::to_bytes(r.into_body(), usize::MAX).await;
        let v = bytes.ok().and_then(|b| serde_json::from_slice(&b).ok());
        (status, v.unwrap_or(Value::Null))
    })
}

/// The page's act (seat_input let only the built-in page in this pairing through).
pub async fn page_act(st: AppState, page: Caller, body: Value) -> Response {
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let b: In = match parse(&body, TAKES) {
        Ok(b) => b,
        Err(r) => return r.into_response(),
    };
    if !id_ok(&b.project) {
        return bad("invalid_request", "project is an id").into_response();
    }
    let _one = ONE.lock().await;
    let view = match crate::dev_flow_team::read_now(&st, &b.project).await {
        Ok((StatusCode::OK, v)) => v,
        other => return said(other),
    };
    if view["team"]["version"].as_i64() != Some(b.version) {
        let msg = "the team was planned anew since the page read it; look at it again";
        return changed(msg).into_response();
    }
    let project = b.project.clone();
    let folder = tokio::task::spawn_blocking(move || {
        let db = gate(plugin_on(), opened())?;
        db.project_folder(&project).map_err(read_failed)
    });
    let folder = match folder.await {
        Ok(Ok(f)) => f.map(|f| f.owner),
        Ok(Err(r)) => return r.into_response(),
        Err(_) => return not_finished().into_response(),
    };
    let all = match todo(&view, &b.project, folder.as_deref()) {
        Ok(all) => all,
        Err(r) => return r.into_response(),
    };
    // switched off while it runs: nobody more is opened, and that is said of each
    let send = |body| {
        let one = plugin_on().then(|| sent(st.clone(), page, body));
        async move {
            match one {
                Some(f) => f.await,
                None => (409, json!({ "code": "plugin_off" })),
            }
        }
    };
    for a in roles_to_add(&view) {
        // one not made holds nobody: a role is words, and the read of the team says it is missing
        send(a).await;
    }
    let done = run(all, send).await;
    // as it stands after: who waits for a place is not at work
    let now = crate::dev_flow_team::read_now(&st, &b.project).await;
    let now = now.map_or(Value::Null, |(_, v)| v);
    said(Ok((
        StatusCode::OK,
        json!({ "done": done, "opened": now["opened"], "places": now["places"] }),
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn view() -> Value {
        let s = |name: &str| json!({"name": name, "brand": "claude", "persona": "p1", "model": ""});
        let mut b = s("審一");
        b["model"] = json!("m1");
        json!({
            "roles": [{"name": "舊的"}],
            "team": {"version": 2, "plan": {
                "seats": [s("寫一"), s("寫二")], "reviewer": b, "reviewer2": s("審二"),
                "adds": {"roles": [{"name": "舊的"}, {"name": "新的", "what": "w"}]},
            }},
            "opened": [
                {"who": "0", "state": "running", "seat": "seat_w", "left": ["t2"]},
                {"who": "1", "state": "no_task", "seat": null, "left": []},
                {"who": "reviewer", "state": "not_opened", "seat": null, "key": "k3", "left": ["t1", "t2"]},
                {"who": "reviewer2", "state": "running", "seat": "seat_r", "left": []},
            ],
        })
    }

    fn acts_of(sent: &[Value]) -> Vec<String> {
        let t = |v: &Value, k: &str| v[k].as_str().unwrap_or("-").to_owned();
        let one = |v: &Value| match v["type"].as_str() {
            Some(crate::seats::PAGE_OPEN) => format!("open {}", t(v, "idem_key")),
            _ => format!("{} {} {}", t(v, "seat"), t(v, "role"), t(v, "item")),
        };
        sent.iter().map(one).collect()
    }

    fn done(all: Vec<Todo>, say: &dyn Fn(&Value) -> (u16, Value)) -> (Vec<String>, Vec<Value>) {
        let sent = RefCell::new(Vec::new());
        let send = |v: Value| {
            let r = say(&v);
            sent.borrow_mut().push(v);
            std::future::ready(r)
        };
        let mut rt = tokio::runtime::Builder::new_current_thread();
        let rt = rt.enable_all().build();
        let rows = rt.expect("rt").block_on(run(all, send));
        (acts_of(&sent.into_inner()), rows)
    }

    fn good(v: &Value) -> (u16, Value) {
        match v["type"].as_str() {
            Some(crate::seats::PAGE_OPEN) => (201, json!({"seat": {"seat_id": "seat_n"}})),
            _ => (200, json!({})),
        }
    }

    fn plain(r: Result<Vec<Todo>, Refused>) -> Vec<Todo> {
        r.unwrap_or_else(|r| panic!("refused {}", r.code))
    }

    // TO1 (DNW81) the one missing is opened and named for all of its tasks, the one that lacks a
    // task is given that alone, and nobody else is touched
    #[test]
    fn who_is_missing_is_opened_and_given_its_tasks() {
        let all = plain(todo(&view(), "dfp_1", None));
        let (acts, rows) = done(all.clone(), &good);
        let want = [
            "seat_w write t2",
            "open k3",
            "seat_n review t1",
            "seat_n review t2",
        ];
        assert_eq!(acts, want, "reason: not_what_is_missing");
        assert_eq!(rows[0]["opened"], false, "reason: said_opened_anew");
        assert_eq!(
            rows[1],
            json!({"who": "reviewer", "seat": "seat_n", "opened": true, "named": 2, "left": 0,
                   "code": null, "status": null})
        );
        let open = all[1].open.clone().expect("may").expect("reason: no_open");
        assert_eq!(open["mode"], "work", "reason: opened_with_no_tools");
        assert_eq!(open["model"], "m1");
        assert_eq!(open["project_uid"], "dfp_1");
        assert!(open.get("own_tree").is_none(), "reason: a_reviewers_copy");
        assert_eq!(roles_to_add(&view()).len(), 1, "reason: a_role_twice");
    }

    // TO2 (DNW81) a writer works in a copy off the project's folder; none chosen: nobody is opened
    #[test]
    fn a_writer_has_a_copy_of_its_own_or_nobody_is_opened() {
        let mut v = view();
        v["opened"][1] = json!({"who": "1", "state": "not_opened", "key": "k2", "left": ["t3"]});
        let no = todo(&v, "dfp_1", None).expect_err("reason: opened_with_no_folder");
        assert_eq!(no.code, NO_FOLDER);
        let all = plain(todo(&v, "dfp_1", Some("seat_home")));
        let open = all[1].open.clone().expect("may").expect("open");
        assert_eq!(
            (&open["with_seat"], &open["own_tree"]),
            (&json!("seat_home"), &json!(true))
        );
        v["opened"] = Value::Null;
        let old = todo(&v, "dfp_1", None).expect_err("reason: an_old_plan_opened");
        assert_eq!(old.code, "team_changed");
    }

    // TO3 (DNW81) one that does not open is given nothing and is said, and the others go on; a
    // task refused is said with how many are left; a fingerprint waited for is no seat
    #[test]
    fn one_that_fails_is_said_and_holds_nobody() {
        let mut v = view();
        v["opened"][3] = json!({"who": "reviewer2", "state": "not_opened", "key": "k4",
                                "left": ["t1"]});
        let all = plain(todo(&v, "dfp_1", None));
        let (acts, rows) = done(all.clone(), &|a| match a["idem_key"].as_str() {
            Some("k3") => (409, json!({"code": "not_enough_places"})),
            _ if a["item"] == "t2" => (409, json!({"code": "no_flow_tool"})),
            _ => good(a),
        });
        assert_eq!(acts[1..], ["open k3", "open k4", "seat_n review t1"]);
        assert_eq!(
            (&rows[0]["code"], &rows[0]["left"]),
            (&json!("no_flow_tool"), &json!(1))
        );
        assert_eq!(rows[1]["code"], "not_enough_places", "reason: why_unsaid");
        assert_eq!(rows[1]["seat"], Value::Null);
        assert_eq!(rows[2]["code"], Value::Null, "reason: held_by_another");
        let (acts, rows) = done(all[1..2].to_vec(), &|_| (202, json!({"ticket": "x"})));
        assert_eq!(acts, ["open k3"], "reason: named_with_no_seat");
        assert_eq!(rows[0]["status"], 202);
        let mut new = view();
        new["team"]["plan"]["reviewer"]["persona"] = json!("new:甲");
        let (acts, rows) = done(plain(todo(&new, "dfp_1", None)), &good);
        assert_eq!(acts, ["seat_w write t2"], "reason: opened_as_nobody");
        assert_eq!(rows[1]["code"], NOT_MADE);
    }
}
