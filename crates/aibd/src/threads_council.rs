//! r40 遇事不決 (DESIGN-r40-chat-backend-18992-1215 §4, D1 甲 by 9ad07 12-15; afb95 REVIEW §4):
//! a shared conversation's 遇事不決 is a dev_flow council, not a second kind of meeting.
//!
//! - `thread_council {thread_id, item?, question, members, summarizer, wait_min?, idem_key}`: the
//!   person's built-in page only (as `dev_flow_council_start`); a user folder page or a carried
//!   pairing is 403 `page_only`, a seat has no such act. The item is the page's to choose (the
//!   tree's, the thread's node, or the menu); none named, the thread's 「對話討論」
//!   ([`crate::council_chat_item`], 9ad07 12-15). Members are seats only and,
//!   like the summarizer, members of this thread (400 `not_a_member`). The council is opened by
//!   `dev_flow_council_start`'s own body and checks (settings, host / site seats, authors).
//! - The thread gets an asking post (`system:aibd`, `auto: council`, `kind: ask`), and the link
//!   council → (thread, ask post) is kept ([`aib_store::MessageDb::council_link`]).
//! - Then [`wrote`], called by the council after each of its writes, puts back what happened,
//!   read from the council's own rows only (never words from outside): each member's answer as
//!   that seat (`kind: answer`), the conclusion as its summarizer (`kind: sum`), a council that
//!   stopped (too few answers, the summary failed) as `system:aibd` (`kind: sum`, `failed`), and
//!   at the end the meeting card (`kind: meeting`). All `auto: council`, `to: []`, no delivery
//!   (the council calls its members itself), each written once (an idempotency key of its own),
//!   longer than a post can be cut at a character with 「(全文在會議記錄)」 (afb95 N2). A council
//!   not opened from a thread puts nothing anywhere.
//! - The pace of a thread does not count `auto: council` posts (afb95 §7-6).

use crate::api::AppState;
use crate::threads::{blocking, load, Sender, BODY_MAX, SYSTEM_KEY};
use aib_store::flow::{
    CouncilRows, CouncilWrite, CN_SUMMARIZER_FAILED, CN_TOO_FEW, CN_YOU_BACK, CN_YOU_OK,
    MEMBER_SEAT,
};
use aib_store::{Inserted, MessageDb, MessageRow};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

/// The page's act.
pub const ACT: &str = "thread_council";
/// What a post put back by a council says it is (`auto`).
pub const AUTO: &str = "council";
/// The longest question, in characters.
pub const QUESTION_MAX: usize = 4_000;
/// What a cut answer ends with.
pub const CUT_NOTE: &str = "\n(全文在會議記錄)";

fn refuse(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(json!({"code": code, "message": message, "request_id": crate::guard::request_id()})),
    )
        .into_response()
}

fn bad(message: &str) -> Response {
    refuse(StatusCode::BAD_REQUEST, "invalid_request", message)
}

/// `seat:<id>` or `<id>` ⇒ `<id>` (a council names seats bare, a thread as `seat:`).
fn bare(s: &str) -> &str {
    s.strip_prefix("seat:").unwrap_or(s)
}

/// `text` as a post takes it: at most [`BODY_MAX`] bytes, cut at a character with
/// [`CUT_NOTE`] after it.
pub fn fit(text: &str) -> String {
    if text.len() <= BODY_MAX {
        return text.to_owned();
    }
    let mut end = BODY_MAX - CUT_NOTE.len();
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{CUT_NOTE}", &text[..end])
}

/// The asked council's members and summarizer, each a member seat of this thread (`members`:
/// the thread's keys); `Err` names the first that is not.
pub fn all_members(
    thread_members: &[String],
    members: &[String],
    summarizer: &str,
) -> Result<(), String> {
    for m in members.iter().map(String::as_str).chain([summarizer]) {
        let key = format!("seat:{}", bare(m));
        if !thread_members.contains(&key) {
            return Err(bare(m).to_owned());
        }
    }
    Ok(())
}

/// `thread_council` from a page.
pub async fn act(st: AppState, page: crate::pairing::PageAccess, body: Value) -> Response {
    let s: Sender = crate::threads::page_sender(&page).await;
    // the built-in page in this pairing only, as dev_flow_council_start
    if s.safe || !s.is_person() {
        return refuse(
            StatusCode::FORBIDDEN,
            "page_only",
            "遇事不決 is started from the built-in page in this pairing only",
        );
    }
    let str_of = |k: &str| body.get(k).and_then(Value::as_str);
    let (Some(thread_id), Some(question), Some(summarizer), Some(idem)) = (
        str_of("thread_id"),
        str_of("question"),
        str_of("summarizer"),
        str_of("idem_key"),
    ) else {
        return bad("body must be {type, thread_id, item?, question, members, summarizer, wait_min?, idem_key}");
    };
    // DESIGN-r40-council-autoitem r4: the item is the page's to name, else the thread's
    // 「對話討論」 (found or made after every check below)
    let named = match body.get("item") {
        None | Some(Value::Null) => None,
        Some(Value::String(i)) => Some(i.clone()),
        Some(_) => return bad("item is an item id"),
    };
    let n = question.chars().count();
    if n == 0 || n > QUESTION_MAX || question.trim().is_empty() {
        return bad("question is 1–4000 characters");
    }
    let Some(members) = body.get("members").and_then(Value::as_array).and_then(|a| {
        a.iter()
            .map(|m| m.as_str().map(str::to_owned))
            .collect::<Option<Vec<_>>>()
    }) else {
        return bad("members is a list of the thread's seats (no outside brand here)");
    };
    let wait = match body.get("wait_min") {
        None | Some(Value::Null) => None,
        Some(v) => match v.as_u64().and_then(|n| u32::try_from(n).ok()) {
            Some(n) => Some(n),
            None => return bad("wait_min is a number of minutes"),
        },
    };
    let (t, thread_members) = match load(&st, &s, thread_id).await {
        Ok(x) => x,
        Err(r) => return *r,
    };
    let keys: Vec<String> = thread_members.iter().map(|m| m.member.clone()).collect();
    if let Err(who) = all_members(&keys, &members, summarizer) {
        return refuse(
            StatusCode::BAD_REQUEST,
            "not_a_member",
            &format!("{who} is not a member of this thread"),
        );
    }
    let mut settings = json!({
        "question": question,
        "members": members.iter().map(|m| json!({"seat": bare(m)})).collect::<Vec<_>>(),
        "summarizer": bare(summarizer),
        "you_review": true,
    });
    if let Some(w) = wait {
        settings["wait_min"] = json!(w);
    }
    let (item, project, item_made) = match named {
        Some(i) => (i, None, false),
        None => {
            let Some(who) = crate::contacts_api::page_key(&crate::guard::Caller::Page(page)) else {
                return refuse(
                    StatusCode::FORBIDDEN,
                    "act_needs_a_paired_page",
                    "only a confirmed paired page may act",
                );
            };
            let (store, node) = (st.store.clone(), t.node.clone());
            let found = tokio::task::spawn_blocking(move || {
                let now = crate::sessions::now_rfc3339();
                crate::council_chat_item::chat_item_for(&store, &who, node.as_deref(), &now)
            })
            .await;
            match found {
                Ok(Ok(c)) => (c.item, Some(c.project), c.made),
                Ok(Err(r)) => return r.into_response(),
                Err(_) => {
                    return refuse(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "internal",
                        "the 對話討論 item was not found",
                    )
                }
            }
        }
    };
    let item = item.as_str();
    let start = json!({
        "type": crate::dev_flow_council::START,
        "item": item,
        "settings": settings,
        "idem_key": idem,
    });
    let opened = crate::dev_flow_council::start_from_thread(&st, &page, start).await;
    let (status, v) = match opened {
        Ok(x) => x,
        Err(r) => return r.into_response(),
    };
    let Some(council) = v.get("council").and_then(Value::as_str).map(str::to_owned) else {
        return (status, Json(v)).into_response();
    };
    // the asking post, once per council (a resend of the same idem_key gives the same council,
    // and this post's own key gives the first post back)
    let Some(ask) = post_row(
        &t.thread_id,
        SYSTEM_KEY,
        "system",
        question,
        &[
            ("kind", json!("ask")),
            ("council", json!(council)),
            ("item_id", json!(item)),
            (
                "members",
                json!(members
                    .iter()
                    .map(|m| bare(m).to_owned())
                    .collect::<Vec<_>>()),
            ),
        ],
        None,
        &format!("council:{council}"),
    ) else {
        return refuse(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "ask not made",
        );
    };
    let (db, made) = (st.messages.clone(), ask.message_id.clone());
    let ask_id = match blocking(move || db.post_insert(ask, Vec::new())).await {
        Some(Inserted::New) => made,
        Some(Inserted::Existing(r)) => r.message_id,
        None => {
            return refuse(
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal",
                "ask not written",
            )
        }
    };
    let (db, c, tid, a) = (
        st.messages.clone(),
        council.clone(),
        t.thread_id.clone(),
        ask_id.clone(),
    );
    let at = crate::sessions::now_rfc3339();
    if blocking(move || db.council_link(&c, &tid, &a, &at))
        .await
        .is_none()
    {
        return refuse(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "link not written",
        );
    }
    let mut v = v;
    if let Some(m) = v.as_object_mut() {
        m.insert("thread_id".into(), json!(t.thread_id));
        m.insert("ask_post".into(), json!(ask_id));
        // r4: the item it hangs on, its project (when aibd found it), and whether made now
        m.insert("item".into(), json!(item));
        m.insert("project".into(), json!(project));
        m.insert("item_made".into(), json!(item_made));
    }
    (status, Json(v)).into_response()
}

/// A post of a council in `thread_id` from `from` (`seat:<id>` or `system:aibd`), `auto:
/// council`, calling no one; `idem` keeps it to one.
#[allow(clippy::too_many_arguments)]
fn post_row(
    thread_id: &str,
    from: &str,
    sender_kind: &str,
    text: &str,
    extra: &[(&str, Value)],
    reply_to: Option<&str>,
    idem: &str,
) -> Option<MessageRow> {
    let id = crate::sessions::new_id("q_").ok()?;
    let now = crate::sessions::now_rfc3339();
    let at = crate::threads::now_unix();
    let text = fit(text);
    let mut item = aib_dmq::norm::v2_defaults();
    for (k, v) in [
        ("id", json!(id)),
        ("status", json!("delivered")),
        ("talk_kind", json!("say")),
        ("sender_seat", json!(from)),
        ("sender_kind", json!(sender_kind)),
        ("thread", json!(thread_id)),
        ("sent_at", json!(at)),
        ("to", json!([])),
        ("cc", json!([])),
        ("auto", json!(AUTO)),
    ] {
        item.insert(k.into(), v);
    }
    if let Some(r) = reply_to {
        item.insert("reply_to".into(), json!(r));
    }
    for (k, v) in extra {
        item.insert((*k).into(), v.clone());
    }
    Some(MessageRow {
        message_id: id,
        thread_id: thread_id.to_owned(),
        from_key: from.to_owned(),
        to_key: thread_id.to_owned(),
        created: now.clone(),
        created_unix: at,
        updated: now,
        rev: 1,
        item,
        body_sha256: crate::threads::digest(&text),
        len: i64::try_from(text.len()).unwrap_or(i64::MAX),
        body: Some(text),
        idem_owner: Some(SYSTEM_KEY.to_owned()),
        idem_key: Some(idem.to_owned()),
        journaled: false,
    })
}

/// The conclusion's words for the thread: the verdict, what was agreed and what changes.
fn sum_text(body_json: &str, verdict: &str) -> String {
    let v: Value = serde_json::from_str(body_json).unwrap_or(Value::Null);
    let mut out = format!("結論:{verdict}");
    for k in ["agreed", "changes"] {
        if let Some(s) = v.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()) {
            out.push('\n');
            out.push_str(s);
        }
    }
    out
}

/// The person's call on a conclusion, for the thread: `you_back` asks again, `you_ok` goes the
/// conclusion's way.
fn review_text(choice: &str, verdict: Option<&str>) -> &'static str {
    if choice != CN_YOU_OK {
        return "你決定:再討論";
    }
    match verdict {
        Some("go") => "你決定:照結論開工",
        Some("revise") => "你決定:照結論修改",
        Some("stop") => "你決定:照結論停下",
        _ => "你決定:照結論走",
    }
}

/// What one write of a council puts back in the thread it was opened from (none: nothing).
/// Read from `rows` and `w` only; called by the council after its write (a blocking thread).
pub fn wrote(db: &MessageDb, rows: &CouncilRows, w: &CouncilWrite) {
    let council = rows.council.id.as_str();
    let Ok(Some((thread, ask))) = db.council_thread(council) else {
        return;
    };
    let mut posts = Vec::new();
    for a in &w.answers {
        // the answerer is the council's own member, a seat (a thread's council has no outside)
        let seat = rows
            .members
            .iter()
            .any(|m| m.member == a.member && m.kind == MEMBER_SEAT);
        if !seat {
            continue;
        }
        posts.push(post_row(
            &thread,
            &format!("seat:{}", a.member),
            "seat",
            &a.text,
            &[("kind", json!("answer")), ("council", json!(council))],
            Some(&ask),
            &format!("council:{council}:answer:{}", a.member),
        ));
    }
    let stopped = w.marks.iter().find(|m| {
        m.member.is_empty() && [CN_TOO_FEW, CN_SUMMARIZER_FAILED].contains(&m.kind.as_str())
    });
    if let Some(c) = &w.conclusion {
        let by = if c.by.is_empty() || c.by == crate::dev_flow_council::AIBD_BY {
            SYSTEM_KEY.to_owned()
        } else {
            // a conclusion's `by` is the thread's `seat:<id>` already (b58db 12-16: seat:seat:…)
            format!("seat:{}", bare(&c.by))
        };
        let kind = if by == SYSTEM_KEY { "system" } else { "seat" };
        posts.push(post_row(
            &thread,
            &by,
            kind,
            &sum_text(&c.body_json, &c.verdict),
            &[
                ("kind", json!("sum")),
                ("council", json!(council)),
                ("verdict", json!(c.verdict)),
            ],
            Some(&ask),
            &format!("council:{council}:sum"),
        ));
    } else if let Some(m) = stopped {
        let words = if m.kind == CN_TOO_FEW {
            "回答的人不夠，這場會議停了"
        } else {
            "收斂失敗，這場會議停了"
        };
        posts.push(post_row(
            &thread,
            SYSTEM_KEY,
            "system",
            words,
            &[
                ("kind", json!("sum")),
                ("council", json!(council)),
                ("failed", json!(m.kind)),
            ],
            Some(&ask),
            &format!("council:{council}:sum"),
        ));
    }
    if w.conclusion.is_some() || stopped.is_some() {
        posts.push(post_row(
            &thread,
            SYSTEM_KEY,
            "system",
            "會議結束",
            &[("kind", json!("meeting")), ("council", json!(council))],
            Some(&ask),
            &format!("council:{council}:meeting"),
        ));
    }
    // 9ad07 12-16: the person's call on the conclusion (dev_flow_council_review), so the room's
    // AIs see it; one per council (a council is reviewed once)
    if let Some(m) = w
        .marks
        .iter()
        .find(|m| m.member.is_empty() && [CN_YOU_OK, CN_YOU_BACK].contains(&m.kind.as_str()))
    {
        let verdict = rows.conclusion.as_ref().map(|c| c.verdict.as_str());
        posts.push(post_row(
            &thread,
            SYSTEM_KEY,
            "system",
            review_text(&m.kind, verdict),
            &[
                ("kind", json!("review")),
                ("council", json!(council)),
                ("choice", json!(m.kind)),
            ],
            Some(&ask),
            &format!("council:{council}:review"),
        ));
    }
    for p in posts.into_iter().flatten() {
        if let Err(e) = db.post_insert(p, Vec::new()) {
            tracing::warn!(error = %e, council, "r40: a council's post not put back");
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;
    use aib_store::flow::{
        CouncilAnswerRow, CouncilConclusionRow, CouncilMarkRow, CouncilMemberRow, CouncilRow,
    };

    fn rows(id: &str) -> CouncilRows {
        let member = |m: &str, kind: &str| CouncilMemberRow {
            id: format!("dfcm_{m}"),
            council: id.into(),
            member: m.into(),
            kind: kind.into(),
            brand: "claude".into(),
            excluded: None,
            at: "T".into(),
        };
        CouncilRows {
            council: CouncilRow {
                id: id.into(),
                project: "p".into(),
                item: "i".into(),
                cell: None,
                station: None,
                settings_json: "{}".into(),
                by: "page:x".into(),
                opened_ms: 0,
                opened_at: "T".into(),
            },
            members: vec![member("seat_a", MEMBER_SEAT), member("ext_x", "external")],
            answers: Vec::new(),
            marks: Vec::new(),
            conclusion: None,
            sends: Vec::new(),
        }
    }

    fn answer(id: &str, member: &str, text: &str) -> CouncilAnswerRow {
        CouncilAnswerRow {
            id: format!("dfca_{member}"),
            council: id.into(),
            member: member.into(),
            text: text.into(),
            words: 1,
            at_ms: 1,
            at: "T".into(),
        }
    }

    fn stop(id: &str, kind: &str) -> CouncilMarkRow {
        CouncilMarkRow {
            id: format!("dfck_{kind}"),
            council: id.into(),
            member: String::new(),
            kind: kind.into(),
            by: "aibd".into(),
            at_ms: 1,
            at: "T".into(),
        }
    }

    /// The thread's posts (oldest first) and every row in the library.
    fn posts_of(db: &MessageDb, t: &str) -> Vec<MessageRow> {
        db.posts_page(t, None, 200).unwrap().0
    }

    const T: &str = "t_0123456789abcdef";

    /// b58db 12-15: read back, a council's posts say council_kind and council (the ask its
    /// members); a post that is not the council's does not, whatever its item holds.
    #[test]
    fn a_council_post_read_back_says_which_it_is() {
        let read = |p: &MessageRow| crate::threads::post_object(p, None, &[], &[], "human:x", true);
        let ask = post_row(
            T,
            SYSTEM_KEY,
            "system",
            "要不要做?",
            &[
                ("kind", json!("ask")),
                ("council", json!("dfcn_two")),
                ("item_id", json!("N1")),
                ("members", json!(["seat_a", "seat_b"])),
            ],
            None,
            "council:dfcn_two",
        )
        .unwrap();
        let o = read(&ask);
        assert_eq!(
            o["council_kind"], "ask",
            "reason: council_kind_not_read {o}"
        );
        assert_eq!(o["council"], "dfcn_two", "reason: council_not_read {o}");
        assert_eq!(
            o["members"],
            json!(["seat_a", "seat_b"]),
            "reason: members_not_read {o}"
        );
        assert_eq!(o["auto"], AUTO);
        let sum = post_row(
            T,
            "seat:seat_a",
            "seat",
            "結論",
            &[
                ("kind", json!("sum")),
                ("council", json!("dfcn_two")),
                ("verdict", json!("go")),
            ],
            Some(&ask.message_id),
            "council:dfcn_two:sum",
        )
        .unwrap();
        let o = read(&sum);
        assert_eq!(o["council_kind"], "sum");
        assert_eq!(o["verdict"], "go", "reason: verdict_not_read {o}");
        // not the council's: the same item keys say nothing
        let mut other = sum.clone();
        other.item.insert("auto".into(), json!("turn_end"));
        let o = read(&other);
        assert!(
            o.get("council_kind").is_none() && o.get("council").is_none(),
            "reason: council_fields_on_other {o}"
        );
    }

    #[test]
    fn a_council_from_a_thread_puts_its_answers_and_end_back_once_and_calls_no_one() {
        let db = crate::messages::scratch_db();
        let id = "dfcn_one";
        db.council_link(id, T, "q_aaaaaaaaaaaaaaaa", "T").unwrap();
        let mut r = rows(id);
        let w = CouncilWrite {
            answers: vec![
                answer(id, "seat_a", "可以"),
                answer(id, "ext_x", "外面的字"),
            ],
            ..Default::default()
        };
        wrote(&db, &r, &w);
        // the same write again (a retry): nothing more
        wrote(&db, &r, &w);
        let ps = posts_of(&db, T);
        assert_eq!(ps.len(), 1, "reason: answer_count {ps:?}");
        let p = &ps[0];
        assert_eq!(p.from_key, "seat:seat_a", "reason: answer_not_the_member");
        assert_eq!(p.body.as_deref(), Some("可以"));
        assert_eq!(p.item["auto"], "council");
        assert_eq!(p.item["kind"], "answer");
        assert_eq!(
            p.item["reply_to"], "q_aaaaaaaaaaaaaaaa",
            "reason: answer_not_replying"
        );
        assert_eq!(p.item["to"], json!([]), "reason: council_post_calls");
        assert!(
            db.deliveries_of(T, std::slice::from_ref(&p.message_id))
                .unwrap()
                .is_empty(),
            "reason: council_post_delivered"
        );
        // the conclusion: the summarizer's sum and the meeting card
        r.answers.extend(w.answers.clone());
        let c = CouncilConclusionRow {
            id: "dfcc_1".into(),
            council: id.into(),
            verdict: "go".into(),
            body_json: json!({"agreed": "照做", "changes": "改名"}).to_string(),
            by: "seat_a".into(),
            at: "T".into(),
        };
        let w2 = CouncilWrite {
            conclusion: Some(c),
            ..Default::default()
        };
        wrote(&db, &r, &w2);
        let ps = posts_of(&db, T);
        let kinds: Vec<&str> = ps
            .iter()
            .map(|p| p.item["kind"].as_str().unwrap())
            .collect();
        assert_eq!(
            kinds,
            ["answer", "sum", "meeting"],
            "reason: end_not_put_back"
        );
        assert_eq!(
            ps[1].from_key, "seat:seat_a",
            "reason: sum_not_the_summarizer"
        );
        assert_eq!(ps[1].body.as_deref(), Some("結論:go\n照做\n改名"));
        assert_eq!(ps[2].from_key, SYSTEM_KEY);
        assert!(ps.iter().all(|p| p.item["to"] == json!([])));
    }

    #[test]
    fn a_council_that_stops_says_why_and_one_not_from_a_thread_puts_nothing() {
        let db = crate::messages::scratch_db();
        db.council_link("dfcn_two", T, "q_bbbbbbbbbbbbbbbb", "T")
            .unwrap();
        let w = CouncilWrite {
            marks: vec![stop("dfcn_two", CN_TOO_FEW)],
            ..Default::default()
        };
        wrote(&db, &rows("dfcn_two"), &w);
        let ps = posts_of(&db, T);
        assert_eq!(ps.len(), 2, "reason: stop_not_put_back {ps:?}");
        assert_eq!(ps[0].item["failed"], CN_TOO_FEW);
        assert_eq!(ps[0].from_key, SYSTEM_KEY);
        assert_eq!(ps[1].item["kind"], "meeting");
        // a council opened from a card's button: no link, nothing anywhere
        let other = CouncilWrite {
            answers: vec![answer("dfcn_card", "seat_a", "x")],
            marks: vec![stop("dfcn_card", CN_TOO_FEW)],
            ..Default::default()
        };
        wrote(&db, &rows("dfcn_card"), &other);
        assert_eq!(posts_of(&db, T).len(), 2, "reason: unlinked_put_back");
    }

    #[test]
    fn a_long_answer_is_cut_at_a_character_with_a_note() {
        let long = "字".repeat(BODY_MAX); // 3 bytes each
        let cut = fit(&long);
        assert!(cut.len() <= BODY_MAX, "reason: cut_too_long {}", cut.len());
        assert!(cut.ends_with(CUT_NOTE), "reason: cut_without_note");
        assert!(cut.starts_with("字字"));
        assert_eq!(fit("短"), "短");
        let edge = "a".repeat(BODY_MAX);
        assert_eq!(fit(&edge), edge, "reason: cut_at_the_edge");
    }

    #[test]
    fn members_and_summarizer_are_the_threads_seats() {
        let keys = vec!["seat:a".to_owned(), "seat:b".to_owned()];
        assert_eq!(
            all_members(&keys, &["a".into(), "seat:b".into()], "b"),
            Ok(())
        );
        assert_eq!(
            all_members(&keys, &["a".into(), "c".into()], "b"),
            Err("c".to_owned()),
            "reason: not_a_member_taken"
        );
        assert_eq!(
            all_members(&keys, &["a".into()], "seat:z"),
            Err("z".to_owned()),
            "reason: summarizer_not_a_member_taken"
        );
    }

    /// TO30, TO33, TO35, TO36 in a conversation: the same words are counted over every seat's
    /// posts within the hour, after the person's last one; a post without the mark (a turn's
    /// answer aibd brought back) is not.
    #[test]
    fn the_same_words_are_counted_since_the_person_spoke() {
        let db = crate::messages::scratch_db();
        let put = |kind: &str, words: Option<&str>, at: i64, key: &str| {
            let from = if kind == "human" {
                "human:0123456789abcdef"
            } else {
                "seat:seat_a"
            };
            let mut p = post_row(T, from, kind, "好", &[], None, key).unwrap();
            p.created_unix = at;
            if let Some(w) = words {
                p.item.insert("words_sha".into(), json!(w));
            }
            db.post_insert(p, Vec::new()).unwrap();
        };
        let n = |since: i64| db.same_words_posts(T, "w1", since).unwrap();
        put("seat", Some("w1"), 100, "a");
        put("human", None, 110, "b");
        assert_eq!(n(0), 0, "reason: person_did_not_start_it_again");
        put("seat", Some("w1"), 120, "c");
        put("seat", Some("w2"), 130, "d");
        put("seat", None, 140, "e");
        put("seat", Some("w1"), 150, "f");
        assert_eq!(n(0), 2, "reason: other_words_counted");
        assert_eq!(n(120), 1, "reason: never_forgotten");
        assert_eq!(db.same_words_posts("t_other", "w1", 0).unwrap(), 0);
    }

    /// afb95 §7-6: the posts a council puts back are not in the thread's pace; a seat's own are.
    #[test]
    fn a_councils_posts_are_not_in_the_pace() {
        let db = crate::messages::scratch_db();
        for i in 0..25 {
            let p = post_row(T, "seat:seat_a", "seat", "答", &[], None, &format!("k{i}")).unwrap();
            db.post_insert(p, Vec::new()).unwrap();
        }
        let recent = db.recent_posts(T, 40).unwrap();
        assert!(
            recent.is_empty(),
            "reason: council_posts_paced {}",
            recent.len()
        );
        let now = crate::threads::now_unix();
        assert_eq!(crate::threads::pace(&recent, now, false), Ok(()));
        let mut seat = post_row(T, "seat:seat_a", "seat", "我說", &[], None, "own").unwrap();
        seat.item.remove("auto");
        db.post_insert(seat, Vec::new()).unwrap();
        assert_eq!(
            db.recent_posts(T, 40).unwrap().len(),
            1,
            "reason: own_post_not_paced"
        );
    }
}
