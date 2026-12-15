//! FLOW 2.1.5 這一條不算 (做法 打錯的測試指令由人放行): `dev_flow_run_put_aside`, the built-in
//! page's only: the person sets one run of a test command aside, and why. A command mistyped ends
//! red for good, or is never heard: run again it is as before, and put right it is another command.
//!
//! - It is of one run: the same command run again is judged anew.
//! - It makes nothing green: one test that is green is asked for as before ([`crate::dev_flow_tickets::short_but`]).
//! - Only a red one or one not heard; one that goes on is waited for.
//! - The page's only is no fingerprint: as 「這次不跑」, with the review, the person's own try and
//!   合回 after it.

use crate::dev_flow::{body_sha, not_finished, read_failed, Refused};
use crate::dev_flow_api::{bad, check_idem, kept, kept_text, key_of, parse, wrote, Said};
use crate::dev_flow_custom::{new_id, stopped, tell_run_aside, words_ok};
use crate::dev_flow_steps::{Steps, Stop};
use aib_store::flow::run_asides::RunAsideRow;
use aib_store::flow::{FlowDb, FlowRefused, Wrote};
use aib_store::Store;
use axum::http::StatusCode;
use serde::Deserialize;
use serde_json::{json, Value};

/// The page sets a run aside.
pub const PUT_ASIDE: &str = "dev_flow_run_put_aside";
/// A row's id is this and 16 hex digits.
const ROW_PREFIX: &str = "ras_";
const WHY_MAX: usize = 300;
const RUN_MAX: usize = 200;

const TAKES: &str = "type, item, run, why, idem_key";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct In {
    #[serde(rename = "type")]
    _kind: String,
    item: String,
    /// The run as `test_runs` and `heard` name it.
    run: String,
    why: String,
    idem_key: String,
}

/// `dev_flow_run_put_aside` (the page's only): see the module text. Whether the run is the
/// task's, the last of its command and short is read of what AIB heard, now.
pub(crate) fn answer(
    db: &FlowDb,
    store: &Store,
    steps: Option<&Steps>,
    who: &str,
    body: &Value,
    now: &str,
) -> Said {
    let b: In = parse(body, TAKES)?;
    check_idem(&b.idem_key)?;
    if !crate::dev_flow_api::id_ok(&b.item) || b.run.is_empty() || b.run.len() > RUN_MAX {
        return Err(bad("invalid_request", "item is an id, run a run's name"));
    }
    if !words_ok(&b.why, WHY_MAX, false) {
        return Err(bad("why", "why is 1 to 300 characters, said by the person"));
    }
    let key = key_of(who, b.idem_key, body_sha(body), now);
    if let Some((sha, first)) = db.request(who, &key.req_key).map_err(read_failed)? {
        if sha != key.body_sha {
            return Err(crate::dev_flow_api::idem_conflict());
        }
        return crate::dev_flow_api::replayed(&first);
    }
    let Some(item) = db.item(&b.item).map_err(read_failed)? else {
        return stopped(Stop::Flow(FlowRefused::ItemMissing));
    };
    crate::dev_flow_four::not_rolling_back(db, &b.item)?;
    let Some(steps) = steps else {
        return Err(not_finished());
    };
    let run = match steps.run_to_put_aside(&b.item, &b.run, now) {
        Ok(r) => r,
        Err(stop) => return stopped(stop),
    };
    let row = RunAsideRow {
        id: new_id(ROW_PREFIX),
        item: b.item,
        run: b.run,
        command: run.command,
        result: run.seen.as_str().to_owned(),
        why: b.why,
        by: who.to_owned(),
        at: now.to_owned(),
    };
    let said = json!({ "item": row.item, "aside": aside_json(&row) });
    let text = kept_text(StatusCode::OK, &said);
    let w = db.run_aside(row, key, kept, move |_| text);
    let w = w.map_err(read_failed)?;
    if let Wrote::New(r) = &w {
        tell_run_aside(store, &r.id, &r.item, &item.project, now);
    }
    wrote(w, |_| said)
}

/// One run set aside, for a page or a seat: the command and the person's words are data.
fn aside_json(r: &RunAsideRow) -> Value {
    json!({
        "run": r.run,
        "command": r.command,
        "result": r.result,
        "why": r.why,
        "at": r.at,
    })
}

/// The runs of `item` the person set aside.
pub(crate) fn asides_json(db: &FlowDb, item: &str) -> Result<Vec<Value>, Refused> {
    let all = db.run_asides(item).map_err(read_failed)?;
    Ok(all.iter().map(aside_json).collect())
}
