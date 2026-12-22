//! AI Dev Flow 4.1, from the talk to a draft (FLOW 4.1 做法 r3; 18992 r1 / r2, aeb5c r1 / r2 /
//! r3): a project's talk is one free thread of aibd's threads ([`crate::threads`], called, never
//! changed), the points the talk settles are kept a row a rev, and a draft is made from them by
//! aibd itself (no model) and locked once the person confirms it in the owner's window.
//!
//! - `dev_flow_talk_open {project, members, lang?, idem_key}` (the built-in page): the project's
//!   one thread. A project that has one answers it (`existing: true`); else aibd opens a free
//!   thread titled with the project's name with the chosen seats through `thread_open`'s own
//!   checks, writes it to `project_threads` with the first seat as the collector (收整理), and
//!   posts the collector's fixed words as aibd itself (`system:aibd`, `flow: "collector_intro"`,
//!   calls nobody; [`intro_text`], the four languages are `ui.devflow.talk.collector_intro` in
//!   `docs/i18n/GLOSSARY-aib2.json`). The talk itself is the thread's: its reads, its
//!   `thread_send`, its limits.
//! - `dev_flow_collector_set {project, seat, idem_key}` (the built-in page): another collector,
//!   a member of the thread now (400 `collector_not_member` else); a new row, the old collector
//!   is refused from that moment.
//! - `dev_flow_point_put {project, id?, rev?, text, state, source, post_id?, quote?, idem_key}`
//!   (the built-in page, and the collector's token): a point, or its next rev at the rev read.
//!   A seat is the collector and a member of the thread now (dgrs: reading the quoted post as a
//!   dgrs seat reads it), or 403 `not_collector` **before any quote is looked at** (18992 r1
//!   M2: a check's answer would tell a seat that cannot read the post whether words are in it).
//!   A seat never writes the next rev of a row the person wrote last (403
//!   `person_row_is_the_page`, afb95 r1 M1). A quote is whole sentences or clauses
//!   ([`QUOTE_EDGES`], 400 `quote_cuts_a_sentence`, afb95 r1 L1).
//!   `decided` takes the person's own words only: `human_post` quoting a post of this thread
//!   that [`crate::threads::host_reads`] says is the owner's from the built-in page, at least
//!   [`QUOTE_MIN`] characters of it word for word (400 `decided_needs_your_words`), not in a
//!   sentence that ends with a question mark (400 `question_not_decision`); or `human_page`,
//!   the page's own row (a seat: 403 `human_page_is_the_page`); or the page's 同意 to an AI's
//!   idea (`ai_suggest` made `decided` at its rev: the row keeps `ai_suggest`, `who` is the
//!   page). An AI's idea is otherwise `open` or `not_this_version` (400 `ai_suggest_not_decided`).
//!   A settled point quoting a post and words another point settles already: 409
//!   `already_point` with its id. Whether a question is a question beyond its mark is the
//!   person's to see (人看).
//! - `dev_flow_draft_make {project, idem_key}` (the built-in page): the next version, made from
//!   the last rev of each point not `not_this_version` ([`draft_rows`]): what (the text's first
//!   sentence), the text (the AI's writing), the person's words (the quote, word for word; a
//!   page row's own text), who said it (`you` only with words of the person's, `ai`, `ai_agreed`)
//!   and when. Event `dev_flow.draft.made`.
//! - `dev_flow_draft_confirm {project, version, sha256, ticket?, idem_key}` (the built-in page):
//!   the owner's window ([`OP_DRAFT_CONFIRM`], R24) shows the fixed words, how many rows are not
//!   settled yet and the draft's first 8 characters, then binds the project, the version and the
//!   whole hash; approved, the draft is locked once (`draft_locks`). Not the latest version or
//!   another hash: 409 `draft_changed`. No word of the request skips the window. Event
//!   `dev_flow.draft.locked`. A draft has no act that changes it; points still change, and the
//!   next make is the next version.
//! - Reads: `GET /api/v1/dev-flow/projects/{id}/talk` (a page) and `dev_flow_talk_view
//!   {project}` (a seat's token): the talk, the points with their earlier revs, the drafts. The
//!   person's words (a point's text and quote, a draft row's what, text and words) are given as
//!   threads gives a post's text (18992 r1 M2): to the built-in page and a member of the thread
//!   (a dgrs member as [`crate::threads::dgrs_reads`] says); anyone else gets `{len, sha256}`.
//!   Events carry ids, a version and a hash only (R32).

use crate::api::AppState;
use crate::dev_flow::{
    body_sha, gate, journal_new, not_finished, opened, plugin_on, read_failed, Opened, Refused,
};
use crate::dev_flow_api::{
    asked_body, bad, check_idem, id_ok, idem_conflict, parse, replayed, said, seat_ok, sha256_hex,
    window_said, with_request_id, AibdWindow, OwnerWindow, Said, WhoMay, WindowSaid,
};
use crate::dev_flow_brand::{cannot_work, works_the_flow};
use crate::guard::Caller;
use crate::owner_ok::Ask;
use aib_approve::category::Category;
use aib_store::flow::{
    point_put_id, DraftLock, DraftRow, FlowDb, FlowTable, NewPoint, PointRow, Put, ReqKey,
    TalkRefused, TalkRow, PERSON, POINT_DECIDED, POINT_NOT_THIS, POINT_OPEN, SOURCE_AI,
    SOURCE_HUMAN_PAGE, SOURCE_HUMAN_POST,
};
use aib_store::{MessageDb, MessageRow, Store};
use axum::extract::Path as UrlPath;
use axum::http::StatusCode;
use axum::response::Response;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, LazyLock};

/// The project's one thread (the built-in page).
pub const TALK_OPEN: &str = "dev_flow_talk_open";
/// Another collector (the built-in page).
pub const COLLECTOR_SET: &str = "dev_flow_collector_set";
/// A point, or its next rev (the built-in page; the collector's token).
pub const POINT_PUT: &str = "dev_flow_point_put";
/// The talk, its points and drafts as a seat reads them (a seat's token; the page reads
/// `GET /api/v1/dev-flow/projects/{id}/talk`).
pub const TALK_VIEW: &str = "dev_flow_talk_view";
/// The next version of the draft (the built-in page).
pub const DRAFT_MAKE: &str = "dev_flow_draft_make";
/// The draft confirmed in the owner's window and locked (the built-in page).
pub const DRAFT_CONFIRM: &str = "dev_flow_draft_confirm";
/// The owner check's operation of 確認草稿 (on [`crate::owner_ok::WIRED`]).
pub const OP_DRAFT_CONFIRM: &str = "dev_flow.draft_confirm";
/// The window's fixed words of 確認草稿, before the draft's 8 characters.
pub const CONFIRM_WORDS: &str = "確認草稿";
/// How much of the project's name the 確認草稿 window shows after the fixed words.
pub const CONFIRM_NAME_SHOWN: usize = 20;

/// A `project_threads` row's id: this and 16 hex digits.
pub const TALK_ID_PREFIX: &str = "dfc_";
/// A new point's id.
pub const POINT_ID_PREFIX: &str = "dfq_";
/// A draft's id.
pub const DRAFT_ID_PREFIX: &str = "dfd_";
/// The fewest characters a quote takes (做法 r3 §2: 至少 4 個字).
pub const QUOTE_MIN: usize = 4;
/// The longest quote, in characters.
pub const QUOTE_MAX: usize = 2000;
/// The longest point text, in characters.
pub const POINT_TEXT_MAX: usize = 2000;
/// The longest thread title aibd gives a talk, in bytes (threads' own limit).
pub const TITLE_BYTES: usize = crate::threads::TITLE_MAX;
/// Where the collector's fixed words name the project.
pub const INTRO_PROJECT: &str = "{project}";
/// The `flow` mark of the collector's fixed words in the thread.
pub const INTRO_MARK: &str = "collector_intro";
/// The fixed words' languages, as the page sends `lang`.
pub const LANGS: [&str; 4] = ["zh-TW", "en", "ja", "ko"];

/// The collector's fixed words (做法 r3 §2; aeb5c r2 L1: 「你」 is the collecting AI only, the
/// person is 本人(真人)). The same in `ui.devflow.talk.collector_intro` of the glossary.
pub const INTRO_ZH: &str = "你是這個專案(編號 `{project}`)的「收整理」。談話中每有一件事，\
    用工具 `dev_flow`(do = point,project 填上面的編號)收進右邊的整理:\
    本人(真人)明說定了的，state = decided、source = human_post,並附那則 post 的 id(thread_view \
    看得到)和逐字原話(quote);AI 的主意(包括你自己的)一律 source = ai_suggest,state 只能 open 或 \
    not_this_version;本人(真人)只是問一句的，不能收成 decided。同一件事已經收過，用 rev 改那一列\
    ，不要再加一列。";

/// The same words in English.
pub const INTRO_EN: &str = "You are the \"collector\" of this project (id `{project}`). Put \
    each thing that comes up in the talk into the points on the right with the tool `dev_flow` \
    (do = point, project = that id): what the owner (the person) \
    clearly said is settled is state = decided, source = human_post, with that post's id (see \
    thread_view) and the exact words (quote); an AI's idea (yours too) is always source = \
    ai_suggest, state open or not_this_version only; a question the owner asked is never \
    decided. A thing put in already is changed at its row with rev, not added again.";

/// The same words in Japanese.
pub const INTRO_JA: &str = "あなたはこのプロジェクト(番号 `{project}`)の「まとめ係」です。\
    会話で何か一つ出るたびに、ツール `dev_flow`(do = point、project は上の番号)で右側のまとめに入れてください:本人(人間)がはっきり決めたと\
    言ったものは state = decided、source = human_post とし、その post の id(thread_view で見えま\
    す)と一字一句そのままの言葉(quote)を付けます;AI の案(あなた自身のものも含む)は必ず source = \
    ai_suggest で、state は open か not_this_version だけです;本人(人間)が聞いただけのものは \
    decided にしてはいけません。同じことをすでに入れてあれば、rev でその行を直し、行を増やさない\
    でください。";

/// The same words in Korean.
pub const INTRO_KO: &str = "당신은 이 프로젝트(번호 `{project}`)의 「정리 담당」입니다. 대\
    화에서 무언가 나올 때마다 도구 `dev_flow`(do = point, project는 위의 번호)\
    로 오른쪽 정리에 넣으세요: 본인(사람)이 정했다고 분명히 말한 것은 \
    state = decided, source = human_post로 하고, 그 post의 id(thread_view에서 보임)와 글자 그대\
    로의 말(quote)을 붙입니다; AI의 생각(당신 자신의 것 포함)은 언제나 source = ai_suggest이고 \
    state는 open 또는 not_this_version만 됩니다; 본인(사람)이 묻기만 한 것은 decided로 넣으면 안 \
    됩니다. 같은 일을 이미 넣었다면 rev로 그 줄을 고치고, 줄을 더 만들지 마세요.";

/// The collector's fixed words in `lang` (one of [`LANGS`]; anything else: zh-TW, the original).
pub fn intro_text(lang: &str) -> &'static str {
    match lang {
        "en" => INTRO_EN,
        "ja" => INTRO_JA,
        "ko" => INTRO_KO,
        _ => INTRO_ZH,
    }
}

/// [`intro_text`] as it is posted for `project`: the words name the id each point is sent with.
/// Without it the collector has read what to do and cannot do it (Andy's walk, 2026-12-23).
pub fn intro_for(lang: &str, project: &str) -> String {
    intro_text(lang).replace(INTRO_PROJECT, project)
}

/// What a call in a talk's thread adds for the seat that collects there: it is called with what
/// was said last, and the words that say what it is stand at the talk's top. Only the one aibd
/// asked to collect, while it is; not read: nothing is added, and the call goes all the same.
pub(crate) fn called_to_collect(
    db: &FlowDb,
    msgs: &MessageDb,
    thread: &str,
    seat: &str,
) -> aib_store::Result<Option<String>> {
    let me = format!("seat:{seat}");
    let Some(t) = db.talk_in_thread(thread)?.filter(|t| t.collector == me) else {
        return Ok(None);
    };
    // one opened for the person to write the points has a first member all the same, never asked
    let asked = msgs.posts_of_flow(thread, INTRO_MARK)?;
    let asked = asked.iter().any(|i| i["collector"] == json!(me));
    Ok(asked.then(|| collect_words(&t.project)))
}

/// The words of [`called_to_collect`] (zh-TW, as every line aibd says a call with).
pub(crate) fn collect_words(project: &str) -> String {
    format!(
        "你是這個專案(編號 {project})的收整理:這裡談定的事、你的主意,先用工具 dev_flow\
         (do=point,project 填這個編號)收進整理,再回話。"
    )
}

/// The open seats that can collect, for the page to say before a talk is opened with none; not
/// read: none is given, and the page says nothing of it (R25).
pub(crate) fn can_collect(store: &Store) -> Option<Vec<String>> {
    let mut out = Vec::new();
    for s in store.seats().ok()? {
        if s.state == aib_store::ARCHIVED {
            continue;
        }
        if store
            .seat_meta(&s.seat_id)
            .ok()?
            .is_some_and(|m| works_the_flow(&m))
        {
            out.push(s.seat_id);
        }
    }
    Some(out)
}

/// The one named cannot collect: 400, with the open seats that can (null: not read).
fn no_collector(store: &Store) -> Said {
    Ok(with_request_id(
        StatusCode::BAD_REQUEST,
        json!({
            "code": "collector_cannot_collect",
            "message": "a seat opened so has no tool to put points with; name one that has, or \
                        write the points on the page",
            "can_collect": can_collect(store),
        }),
    ))
}

// ---- who may send what ----

/// The acts of the talk and the draft.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TalkAct {
    TalkOpen,
    CollectorSet,
    PointPut,
    TalkView,
    DraftMake,
    DraftConfirm,
}

impl TalkAct {
    pub const ALL: [TalkAct; 6] = [
        TalkAct::TalkOpen,
        TalkAct::CollectorSet,
        TalkAct::PointPut,
        TalkAct::TalkView,
        TalkAct::DraftMake,
        TalkAct::DraftConfirm,
    ];

    pub fn name(self) -> &'static str {
        match self {
            TalkAct::TalkOpen => TALK_OPEN,
            TalkAct::CollectorSet => COLLECTOR_SET,
            TalkAct::PointPut => POINT_PUT,
            TalkAct::TalkView => TALK_VIEW,
            TalkAct::DraftMake => DRAFT_MAKE,
            TalkAct::DraftConfirm => DRAFT_CONFIRM,
        }
    }

    /// The act `body`'s `type` names, if it is one of these.
    pub fn of(body: &Value) -> Option<TalkAct> {
        let t = body.get("type").and_then(Value::as_str)?;
        TalkAct::ALL.into_iter().find(|a| a.name() == t)
    }
}

/// The one table of who may send which (as [`crate::dev_flow_api::who_may`]): a seat puts a
/// point (the collector only) and reads the talk; it never opens the talk, names the collector,
/// makes or confirms a draft.
pub fn who_may(act: TalkAct) -> WhoMay {
    match act {
        TalkAct::TalkOpen => WhoMay::PageOnly,
        TalkAct::CollectorSet => WhoMay::PageOnly,
        TalkAct::PointPut => WhoMay::PageAndSeat,
        TalkAct::TalkView => WhoMay::PageAndSeat,
        TalkAct::DraftMake => WhoMay::PageOnly,
        TalkAct::DraftConfirm => WhoMay::PageOnly,
    }
}

/// Whether `body` is one of these acts.
pub fn is_talk_act(body: &Value) -> bool {
    TalkAct::of(body).is_some()
}

fn page_only() -> Refused {
    Refused::new(
        StatusCode::FORBIDDEN,
        "page_only",
        "this AI Dev Flow act is the built-in page's",
    )
}

/// The refusal a seat's token gets for `body` before anything is read ([`who_may`]).
pub(crate) fn seat_refusal(body: &Value) -> Option<Refused> {
    let act = TalkAct::of(body)?;
    match who_may(act) {
        // no act of the talk is a seat's only (B33's SeatOnly); one would be a seat's to send
        WhoMay::PageAndSeat | WhoMay::SeatOnly => None,
        WhoMay::PageOnly => Some(page_only()),
    }
}

// ---- what an answer is made with ----

/// A seat as its token and the main database say: its id, and whether it is a dgrs seat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SeatIs {
    pub(crate) id: String,
    pub(crate) dgrs: bool,
}

impl SeatIs {
    fn key(&self) -> String {
        format!("seat:{}", self.id)
    }
}

/// Who sends an act: the built-in page (its key in `requests`), or a seat.
pub(crate) enum TalkWho {
    Page { key: String },
    Seat(SeatIs),
}

impl TalkWho {
    /// The key a request is kept under.
    fn req_who(&self) -> String {
        match self {
            TalkWho::Page { key, .. } => key.clone(),
            TalkWho::Seat(s) => s.key(),
        }
    }

    /// `who` of a row it writes.
    fn row_who(&self) -> String {
        match self {
            TalkWho::Page { .. } => PERSON.to_owned(),
            TalkWho::Seat(s) => s.key(),
        }
    }
}

/// Who reads the talk: a page (`words`: the built-in one), or a seat.
pub(crate) enum Reader {
    Page { words: bool },
    Seat(SeatIs),
}

/// What an act's answer is made with: the plugin's switch, the file, the main database (the
/// events), the message library (the thread, its members and posts), this machine's dgrs switch
/// (what a dgrs seat reads, `seat_input::dgrs_input_on`) and the owner's window.
pub(crate) struct TalkCx<'a> {
    pub(crate) on: bool,
    pub(crate) opened: Opened,
    pub(crate) store: &'a Store,
    pub(crate) msgs: &'a MessageDb,
    pub(crate) dgrs_on: bool,
    pub(crate) window: &'a dyn OwnerWindow,
}

impl TalkCx<'_> {
    fn db(&self) -> Result<Arc<FlowDb>, Refused> {
        gate(self.on, self.opened.clone())
    }

    /// Whether `member` (`seat:<id>`) is in the thread now; not read is not a member (R25).
    fn member_now(&self, thread_id: &str, member: &str) -> bool {
        crate::threads::is_member_now(self.msgs, thread_id, member).unwrap_or(false)
    }
}

/// A new row's id and the time now.
pub(crate) struct Fresh {
    pub(crate) id: String,
    pub(crate) now: String,
}

fn key_of(who: &str, idem_key: String, body_sha: String, at: &str) -> ReqKey {
    ReqKey {
        who: who.to_owned(),
        req_key: idem_key,
        body_sha,
        at: at.to_owned(),
    }
}

/// The same key answered before: its first answer, or 409 `idem_conflict`; none: not sent yet.
fn seen(db: &FlowDb, key: &ReqKey) -> Result<Option<Said>, Refused> {
    match db.request(&key.who, &key.req_key).map_err(read_failed)? {
        None => Ok(None),
        Some((sha, first)) if sha == key.body_sha => Ok(Some(replayed(&first))),
        Some(_) => Err(idem_conflict()),
    }
}

/// The text kept under a request's key: its status and body (as the other acts keep theirs).
fn kept_text(status: StatusCode, body: &Value) -> String {
    json!({ "status": status.as_u16(), "body": body }).to_string()
}

const NOT_COLLECTOR: &str = "only the project's collector, a member of its thread now, puts points";

/// 403 `not_collector`: before any quote is looked at.
fn not_collector() -> Refused {
    Refused::new(StatusCode::FORBIDDEN, "not_collector", NOT_COLLECTOR)
}

/// A refusal of the talk's writes as status and body.
fn talk_refusal(r: &TalkRefused) -> (StatusCode, Value) {
    let (status, code, message) = match r {
        TalkRefused::ProjectMissing => (StatusCode::NOT_FOUND, "not_found", "no such project"),
        TalkRefused::NoTalk => (
            StatusCode::NOT_FOUND,
            "no_talk",
            "this project has no talk yet; open it first",
        ),
        TalkRefused::TalkThere(_) => (
            StatusCode::CONFLICT,
            "talk_exists",
            "this project has its talk already",
        ),
        TalkRefused::NotCollector => (StatusCode::FORBIDDEN, "not_collector", NOT_COLLECTOR),
        TalkRefused::PointMissing => (
            StatusCode::NOT_FOUND,
            "point_not_found",
            "no such point in this project",
        ),
        TalkRefused::PointStale(_) => (
            StatusCode::CONFLICT,
            "revision_mismatch",
            "the point changed since it was read; read it again",
        ),
        TalkRefused::NotAnAiPoint => (
            StatusCode::CONFLICT,
            "not_an_ai_point",
            "only an AI's idea is agreed to as ai_suggest",
        ),
        TalkRefused::PersonRow => (
            StatusCode::FORBIDDEN,
            "person_row_is_the_page",
            "a row the person wrote or agreed to is changed on the built-in page only",
        ),
        TalkRefused::AlreadyPoint(_) => (
            StatusCode::CONFLICT,
            "already_point",
            "this post and quote is a settled point already; change that one at its rev",
        ),
        TalkRefused::DraftMissing => (
            StatusCode::NOT_FOUND,
            "draft_not_found",
            "no such draft version",
        ),
        TalkRefused::DraftChanged => (
            StatusCode::CONFLICT,
            "draft_changed",
            "this is not the latest draft as it was read; read it again",
        ),
        TalkRefused::DraftLocked => (
            StatusCode::CONFLICT,
            "draft_locked",
            "this draft is confirmed already",
        ),
    };
    let mut v = json!({ "code": code, "message": message });
    if let TalkRefused::PointStale(rev) = r {
        v["expected_revision"] = json!(rev);
    }
    if let TalkRefused::AlreadyPoint(id) = r {
        v["point"] = json!(id);
    }
    (status, v)
}

/// What a write of the talk came to, as an answer.
fn put<T>(w: Put<T>, done: impl FnOnce(T) -> Value) -> Said {
    match w {
        Put::New(row) => Ok((StatusCode::OK, done(row))),
        Put::Replayed(kept) => replayed(&kept),
        Put::Conflict => Err(idem_conflict()),
        Put::Refused(r) => {
            let (status, v) = talk_refusal(&r);
            Ok(with_request_id(status, v))
        }
    }
}

fn talk_json(t: &TalkRow) -> Value {
    json!({
        "thread_id": t.thread_id,
        "collector": t.collector,
        "set_by": t.set_by,
        "at": t.at,
    })
}

fn talk_done(t: &TalkRow) -> String {
    kept_text(
        StatusCode::OK,
        &json!({ "talk": talk_json(t), "existing": false }),
    )
}

// ---- reading the person's words ----

/// The person's words or `{len, sha256}`, as threads gives a post's text.
fn words(s: &str, given: bool) -> Value {
    crate::workspace::words_or_hash(s, given)
}

/// Whether this reader is given a row's words (18992 r1 M2): the built-in page; a seat that is
/// a member of the thread now, a dgrs one only where a dgrs seat reads the words (a quoted post
/// as [`crate::threads::dgrs_reads`] says, the page's own words with this machine's switch on,
/// an AI's words its own only). `post` is the quoted post when the row quotes one.
fn row_words(
    r: &Reader,
    member: bool,
    dgrs_on: bool,
    source: &str,
    who: &str,
    post: Option<&MessageRow>,
) -> bool {
    match r {
        Reader::Page { words } => *words,
        Reader::Seat(s) => {
            if !member {
                return false;
            }
            if !s.dgrs {
                return true;
            }
            match source {
                SOURCE_HUMAN_POST => post.is_some_and(|p| crate::threads::dgrs_reads(p, dgrs_on)),
                SOURCE_HUMAN_PAGE => dgrs_on,
                _ => who == s.key(),
            }
        }
    }
}

/// A point's post, read for a dgrs reader only (nobody else needs it to decide).
fn post_for(cx: &TalkCx<'_>, r: &Reader, post_id: Option<&str>) -> Option<MessageRow> {
    let dgrs = matches!(r, Reader::Seat(s) if s.dgrs);
    let id = post_id.filter(|_| dgrs)?;
    cx.msgs.get(id).ok().flatten()
}

fn point_json(p: &PointRow, given: bool) -> Value {
    json!({
        "id": p.id,
        "rev": p.rev,
        "text": words(&p.text, given),
        "state": p.state,
        "source": p.source,
        "post_id": p.post_id,
        "quote": p.quote.as_deref().map(|q| words(q, given)),
        "who": p.who,
        "at": p.at,
    })
}

fn point_done(p: &PointRow) -> String {
    kept_text(StatusCode::OK, &json!({ "point": point_json(p, true) }))
}

/// A draft row's words, given or hashed.
fn row_shown(row: &Value, given: bool) -> Value {
    let mut out = row.clone();
    for k in ["item", "text", "quote"] {
        if let Some(s) = row[k].as_str() {
            out[k] = words(s, given);
        }
    }
    out
}

/// How many rows of a draft are not settled yet (還有 N 件沒定); none when its rows do not read
/// (18992 r1 N2: never a number that was not read).
fn open_left(rows_json: &str) -> Option<usize> {
    let rows: Vec<Value> = serde_json::from_str(rows_json).ok()?;
    let left = rows
        .iter()
        .filter(|r| r["state"].as_str() == Some(POINT_OPEN))
        .count();
    Some(left)
}

/// A draft as a reader reads it: each row's words given or hashed by the same rule as a point.
fn draft_json(cx: &TalkCx<'_>, r: &Reader, member: bool, d: &DraftRow) -> Value {
    let rows: Vec<Value> = serde_json::from_str(&d.rows_json).unwrap_or_default();
    let shown: Vec<Value> = rows
        .iter()
        .map(|row| {
            let source = row["source"].as_str().unwrap_or_default();
            let who = row["who"].as_str().unwrap_or_default();
            let post = post_for(cx, r, row["post_id"].as_str());
            let given = row_words(r, member, cx.dgrs_on, source, who, post.as_ref());
            row_shown(row, given)
        })
        .collect();
    json!({
        "id": d.id,
        "version": d.version,
        "sha256": d.sha256,
        "made_at": d.made_at,
        "locked_at": d.lock.as_ref().map(|l| l.at.clone()),
        "locked_by": d.lock.as_ref().map(|l| l.who.clone()),
        "open_left": open_left(&d.rows_json),
        "rows": shown,
    })
}

/// The talk, its points (each with its earlier revs) and its drafts, as `r` reads them.
pub(crate) fn view_answer(cx: &TalkCx<'_>, r: &Reader, project: &str) -> Said {
    let db = cx.db()?;
    if !id_ok(project) || db.project(project).map_err(read_failed)?.is_none() {
        return Err(Refused::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "no such project",
        ));
    }
    let talk = db.talk(project).map_err(read_failed)?;
    let member = match (r, &talk) {
        (Reader::Seat(s), Some(t)) => cx.member_now(&t.thread_id, &s.key()),
        (Reader::Seat(_), None) => false,
        (Reader::Page { .. }, _) => true,
    };
    let mut points = Vec::new();
    for p in db.points(project).map_err(read_failed)? {
        let revs = db.point_revs(&p.id).map_err(read_failed)?;
        let shown = |q: &PointRow| {
            let post = post_for(cx, r, q.post_id.as_deref());
            let given = row_words(r, member, cx.dgrs_on, &q.source, &q.who, post.as_ref());
            point_json(q, given)
        };
        let mut v = shown(&p);
        let earlier: Vec<Value> = revs.iter().filter(|q| q.rev < p.rev).map(shown).collect();
        v["earlier"] = json!(earlier);
        points.push(v);
    }
    let drafts: Vec<Value> = db
        .drafts(project)
        .map_err(read_failed)?
        .iter()
        .map(|d| draft_json(cx, r, member, d))
        .collect();
    let mut v = json!({
        "project": project,
        "talk": talk.as_ref().map(talk_json),
        "points": points,
        "drafts": drafts,
    });
    if matches!(r, Reader::Page { words: true }) {
        v["can_collect"] = json!(can_collect(cx.store));
    }
    Ok((StatusCode::OK, v))
}

// ---- the bodies ----

/// `dev_flow_talk_open`'s body: the seats (ids) the thread opens with, the first the collector.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TalkOpenBody {
    #[serde(rename = "type")]
    _kind: String,
    project: String,
    members: Vec<String>,
    #[serde(default)]
    lang: Option<String>,
    /// The person puts the points: the first member is asked nothing.
    #[serde(default)]
    no_collector: bool,
    idem_key: String,
}

/// `dev_flow_collector_set`'s body.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CollectorBody {
    #[serde(rename = "type")]
    _kind: String,
    project: String,
    seat: String,
    #[serde(default)]
    lang: Option<String>,
    /// One not in the talk joins it first.
    #[serde(default)]
    join: bool,
    idem_key: String,
}

/// `dev_flow_point_put`'s body: `id` and `rev` together are the point's next rev.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PointBody {
    #[serde(rename = "type")]
    _kind: String,
    project: String,
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    rev: Option<i64>,
    text: String,
    state: String,
    source: String,
    #[serde(default)]
    post_id: Option<String>,
    #[serde(default)]
    quote: Option<String>,
    idem_key: String,
}

/// `dev_flow_talk_view`'s body (a read: no key).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ViewBody {
    #[serde(rename = "type")]
    _kind: String,
    project: String,
}

/// `dev_flow_draft_make`'s body.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MakeBody {
    #[serde(rename = "type")]
    _kind: String,
    project: String,
    idem_key: String,
}

/// `dev_flow_draft_confirm`'s body: the version and hash the page shows; `ticket` the window's
/// on the resend. No key skips the window.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfirmBody {
    #[serde(rename = "type")]
    _kind: String,
    project: String,
    version: i64,
    sha256: String,
    #[serde(default)]
    ticket: Option<String>,
    idem_key: String,
}

const OPEN_TAKES: &str = "type, project, members, lang, no_collector, idem_key";
const COLLECTOR_TAKES: &str = "type, project, seat, lang, join, idem_key";
const POINT_TAKES: &str = "type, project, id, rev, text, state, source, post_id, quote, idem_key";
const VIEW_TAKES: &str = "type, project";
const MAKE_TAKES: &str = "type, project, idem_key";
const CONFIRM_TAKES: &str = "type, project, version, sha256, ticket, idem_key";

/// Text of a point or a quote: 1-`max` characters, lines allowed, no other control or direction
/// character, not blank.
fn text_ok(s: &str, max: usize) -> bool {
    let n = s.chars().count();
    let odd = |c: char| (c.is_control() && c != '\n') || aib_plugin::info::is_direction_control(c);
    (1..=max).contains(&n) && !s.trim().is_empty() && !s.chars().any(odd)
}

fn your_words() -> Refused {
    bad(
        "decided_needs_your_words",
        "a settled point quotes the person's own post in this talk, 4 or more characters word for \
         word",
    )
}

// ---- the talk ----

/// What opening the talk needs once the page's request is checked: the thread to open.
pub(crate) struct Opening {
    pub(crate) project: String,
    pub(crate) title: String,
    pub(crate) members: Vec<String>,
    pub(crate) lang: &'static str,
    /// The person puts the points: nobody is asked to collect.
    pub(crate) by_hand: bool,
    key: ReqKey,
}

/// `dev_flow_talk_open` before the thread: answered here (a key sent before, the project's
/// thread there already, a refusal), or the thread to open.
pub(crate) enum Start {
    Said(Said),
    Open(Box<Opening>),
}

/// A title of at most [`TITLE_BYTES`] bytes, cut at a character.
fn title_of(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if out.len() + c.len_utf8() > TITLE_BYTES {
            break;
        }
        out.push(c);
    }
    out
}

pub(crate) fn talk_start(cx: &TalkCx<'_>, who: &str, body: &Value, now: &str) -> Start {
    match talk_start_or(cx, who, body, now) {
        Ok(s) => s,
        Err(r) => Start::Said(Err(r)),
    }
}

/// The language of the fixed words as the page sends it; none sent: the first of [`LANGS`].
fn lang_of(sent: Option<&str>) -> Result<&'static str, Refused> {
    let Some(l) = sent else {
        return Ok(LANGS[0]);
    };
    let known = LANGS.into_iter().find(|x| *x == l);
    known.ok_or_else(|| bad("lang", "lang is zh-TW, en, ja or ko"))
}

fn talk_start_or(cx: &TalkCx<'_>, who: &str, body: &Value, now: &str) -> Result<Start, Refused> {
    let db = cx.db()?;
    let b: TalkOpenBody = parse(body, OPEN_TAKES)?;
    check_idem(&b.idem_key)?;
    if !id_ok(&b.project) {
        return Err(bad("invalid_request", "project is an id"));
    }
    let mut seen_seats: Vec<&str> = Vec::new();
    for m in &b.members {
        if !seat_ok(m) || seen_seats.contains(&m.as_str()) {
            return Err(bad("members", "members are seat ids, each once"));
        }
        seen_seats.push(m);
    }
    if b.members.is_empty() || b.members.len() > crate::threads::MEMBERS_MAX {
        return Err(bad(
            "members",
            "members are 1-32 seat ids, the collector first",
        ));
    }
    let lang = lang_of(b.lang.as_deref())?;
    let key = key_of(who, b.idem_key, body_sha(body), now);
    if let Some(first) = seen(&db, &key)? {
        return Ok(Start::Said(first));
    }
    let Some(project) = db.project(&b.project).map_err(read_failed)? else {
        return Err(Refused::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "no such project",
        ));
    };
    // 一個專案只一條: the project's thread, as it is
    if let Some(t) = db.talk(&project.id).map_err(read_failed)? {
        let v = json!({ "talk": talk_json(&t), "existing": true });
        return Ok(Start::Said(Ok((StatusCode::OK, v))));
    }
    // before the thread is there: a talk nobody collects in is the person's own choice
    if !b.no_collector && b.members.first().is_some_and(|s| cannot_work(cx.store, s)) {
        return Ok(Start::Said(no_collector(cx.store)));
    }
    Ok(Start::Open(Box::new(Opening {
        by_hand: b.no_collector,
        title: title_of(&project.name),
        project: project.id,
        members: b.members,
        lang,
        key,
    })))
}

/// The thread opened: the talk written with the first seat as its collector. `true` with a
/// new talk (aibd then posts the collector's fixed words).
pub(crate) fn talk_record(
    cx: &TalkCx<'_>,
    o: Opening,
    thread_id: String,
    set_by: &str,
    fresh: Fresh,
) -> (Said, bool) {
    let db = match cx.db() {
        Ok(db) => db,
        Err(r) => return (Err(r), false),
    };
    let Some(first) = o.members.first() else {
        return (Err(bad("members", "members are 1-32 seat ids")), false);
    };
    let t = TalkRow {
        id: fresh.id,
        project: o.project,
        thread_id,
        collector: format!("seat:{first}"),
        set_by: set_by.to_owned(),
        at: fresh.now,
    };
    match db.open_talk(t, o.key, talk_done) {
        Ok(Put::Refused(TalkRefused::TalkThere(there))) => {
            let v = json!({ "talk": talk_json(&there), "existing": true });
            (Ok((StatusCode::OK, v)), false)
        }
        Ok(w) => {
            let new = matches!(w, Put::New(_));
            let v = put(w, |t| json!({ "talk": talk_json(&t), "existing": false }));
            (v, new)
        }
        Err(e) => (Err(read_failed(e)), false),
    }
}

/// The fixed words to post, once the act they go with is written: in which thread, to whom, and
/// the words themselves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Intro {
    pub(crate) thread_id: String,
    /// The collector's seat id.
    pub(crate) seat: String,
    pub(crate) text: String,
    /// The words in the thread call nobody. Of one named while the talk goes on, the letter that
    /// does, and its send key: what was said before is there to be collected.
    pub(crate) letter: Option<(String, String)>,
}

/// A send key of the letter to one that collects from now on: this and the row's id.
const COLLECT_KEY_PREFIX: &str = "flow-collect:";

/// The letter's fixed words (zh-TW, aibd's own; ids only, R32), by the names its tools take.
pub(crate) fn takes_over_words(project: &str, thread_id: &str) -> String {
    format!(
        "從現在起由你當專案 {project} 的「收整理」。先用 thread_view 看整段共同對話 {thread_id}\
         (怎麼收寫在裡面),再用工具 dev_flow:do=talk_read 看已經收了什麼,\
         把本人(真人)說定了、還沒收的用 do=point 收進整理。都收了就不用再做什麼。"
    )
}

/// The seat `seat` in the talk's thread from now on, by the person's own press on the page: a talk
/// is opened with the AIs of that moment, and once none of them is there any more nobody could
/// collect or break down. Only one that is open; one already in it stays as it is.
pub(crate) fn join(
    store: &Store,
    msgs: &MessageDb,
    thread_id: &str,
    seat: &str,
    now: &str,
) -> Result<(), Refused> {
    let member = format!("seat:{seat}");
    if crate::threads::is_member_now(msgs, thread_id, &member).map_err(read_failed)? {
        return Ok(());
    }
    crate::dev_flow_api::seat_named_ok(store, seat)?;
    let there = msgs.thread_members(thread_id).map_err(read_failed)?;
    if there.len() >= crate::threads::MEMBERS_MAX {
        return Err(bad("talk_full", "a talk has 32 members at most"));
    }
    let role = "author".to_owned();
    let new = aib_store::Member { member, role };
    msgs.thread_join(thread_id, new, now).map_err(read_failed)?;
    Ok(())
}

/// `dev_flow_collector_set`, and what the new collector is told (`tell`; a key sent before tells
/// nothing again). Naming the one that collects now tells it again: how a talk opened before the
/// words named the project goes on.
fn collector_answer(
    cx: &TalkCx<'_>,
    who: &str,
    body: &Value,
    fresh: Fresh,
    tell: &mut Option<Intro>,
) -> Said {
    let db = cx.db()?;
    let b: CollectorBody = parse(body, COLLECTOR_TAKES)?;
    check_idem(&b.idem_key)?;
    if !id_ok(&b.project) || !seat_ok(&b.seat) {
        return Err(bad("invalid_request", "project is an id, seat a seat's id"));
    }
    let lang = lang_of(b.lang.as_deref())?;
    let key = key_of(who, b.idem_key, body_sha(body), &fresh.now);
    if let Some(first) = seen(&db, &key)? {
        return first;
    }
    let Some(talk) = db.talk(&b.project).map_err(read_failed)? else {
        let (status, v) = talk_refusal(&TalkRefused::NoTalk);
        return Ok(with_request_id(status, v));
    };
    // first: one that cannot collect does not join for it
    if b.join && cannot_work(cx.store, &b.seat) {
        return no_collector(cx.store);
    }
    if b.join {
        join(cx.store, cx.msgs, &talk.thread_id, &b.seat, &fresh.now)?;
    }
    // 18992 r1 M2: the collector is a member of the thread now
    let collector = format!("seat:{}", b.seat);
    if !cx.member_now(&talk.thread_id, &collector) {
        return Err(bad(
            "collector_not_member",
            "the collector is a member of the project's thread",
        ));
    }
    if cannot_work(cx.store, &b.seat) {
        return no_collector(cx.store);
    }
    let letter = (
        format!("{COLLECT_KEY_PREFIX}{}", fresh.id),
        takes_over_words(&b.project, &talk.thread_id),
    );
    let intro = Intro {
        thread_id: talk.thread_id,
        seat: b.seat,
        text: intro_for(lang, &b.project),
        letter: Some(letter),
    };
    let t = TalkRow {
        id: fresh.id,
        project: b.project,
        thread_id: String::new(),
        collector,
        set_by: who.to_owned(),
        at: fresh.now,
    };
    let w = db.set_collector(t, key, talk_done).map_err(read_failed)?;
    if matches!(w, Put::New(_)) {
        *tell = Some(intro);
    }
    put(w, |t| json!({ "talk": talk_json(&t), "existing": false }))
}

// ---- a point ----

/// Where a quote may end (afb95 r1 L1): the post's end, or before or with one of these (a
/// sentence's or a clause's mark, a line break), white space aside. A quote cut inside a
/// sentence (「要用 Redis」 of 「不要用 Redis。」) is no quote.
pub const QUOTE_EDGES: &[char] = &['。', '．', '.', '！', '!', '？', '?', ';', '；', '、', '\n'];

/// Where a quote may start (aeb5c r2 L1): the post's start, or after a sentence's end or a line
/// break only. A clause's mark (、;；) is no start: 「發票開立功能。」 of 「這版不做退款功能、發票開立
/// 功能。」 drops the 不做 its list hangs on.
pub const QUOTE_STARTS: &[char] = &['。', '．', '.', '！', '!', '？', '?', '\n'];

/// Whether `quote` at byte `at` of `body` starts on [`QUOTE_STARTS`] and ends on
/// [`QUOTE_EDGES`].
fn on_edges(body: &str, at: usize, quote: &str) -> bool {
    let before = body[..at].trim_end();
    let after = body[at + quote.len()..].trim_start();
    let starts = before.is_empty() || before.ends_with(QUOTE_STARTS);
    let ends = after.is_empty()
        || after.starts_with(QUOTE_EDGES)
        || quote.trim_end().ends_with(QUOTE_EDGES);
    starts && ends
}

/// Where `quote` stands in `body` as whole sentences or clauses: the first place it does (afb95
/// r1 L1); none when it is only a piece of one.
pub fn quote_at(body: &str, quote: &str) -> Option<usize> {
    body.match_indices(quote)
        .map(|(i, _)| i)
        .find(|i| on_edges(body, *i, quote))
}

/// The sentence of `body` the quote at byte `at` ends in (cut at 。．.！!？? and line breaks)
/// ends with a question mark (aeb5c r1 L2; afb95 r1 N1: where the quote stands, not where its
/// words first appear). A sentence with no mark after it is not a question here.
pub fn quote_is_question(body: &str, at: usize, quote: &str) -> bool {
    let last = quote.chars().last().map_or(0, char::len_utf8);
    let from = at + quote.len() - last;
    let stop = |c: char| matches!(c, '。' | '．' | '.' | '！' | '!' | '？' | '?' | '\n');
    body[from..]
        .chars()
        .find(|c| stop(*c))
        .is_some_and(|c| c == '?' || c == '？')
}

/// The state and source as the file writes them, or 400.
fn state_source(b: &PointBody) -> Result<(&'static str, &'static str), Refused> {
    let state = [POINT_DECIDED, POINT_OPEN, POINT_NOT_THIS]
        .into_iter()
        .find(|s| *s == b.state)
        .ok_or_else(|| bad("state", "state is decided, open or not_this_version"))?;
    let source = [SOURCE_HUMAN_POST, SOURCE_HUMAN_PAGE, SOURCE_AI]
        .into_iter()
        .find(|s| *s == b.source)
        .ok_or_else(|| bad("source", "source is human_post, human_page or ai_suggest"))?;
    Ok((state, source))
}

/// The point's own shape (400s, before anything is read): its text; a quote and post with
/// `human_post` only; an AI's idea `decided` only as the page's 同意 at its rev.
fn point_shape(b: &PointBody, state: &str, source: &str, page: bool) -> Result<(), Refused> {
    if !id_ok(&b.project) || b.id.as_deref().is_some_and(|i| !id_ok(i)) {
        return Err(bad("invalid_request", "project and id are ids"));
    }
    if b.id.is_some() != b.rev.is_some() {
        return Err(bad(
            "invalid_request",
            "id and rev go together: the point's next rev",
        ));
    }
    if !text_ok(&b.text, POINT_TEXT_MAX) {
        return Err(bad("text", "text is 1-2000 characters"));
    }
    let quoted = b.post_id.is_some() || b.quote.is_some();
    if source != SOURCE_HUMAN_POST && quoted {
        return Err(bad(
            "invalid_request",
            "post_id and quote go with human_post only",
        ));
    }
    if source == SOURCE_HUMAN_POST {
        let quote_ok = |q: &str| text_ok(q, QUOTE_MAX) && q.trim().chars().count() >= QUOTE_MIN;
        if !b.quote.as_deref().is_some_and(quote_ok) || !b.post_id.as_deref().is_some_and(id_ok) {
            return Err(your_words());
        }
    }
    let agrees = page && b.id.is_some();
    if source == SOURCE_AI && state == POINT_DECIDED && !agrees {
        return Err(bad(
            "ai_suggest_not_decided",
            "an AI's idea is open or not_this_version; the person settles it on the page",
        ));
    }
    Ok(())
}

/// A seat sending a point: the collector, a member of the thread now (18992 r1 M2), never the
/// page's own row. 403 before anything of a post is read.
fn seat_may_put(cx: &TalkCx<'_>, s: &SeatIs, talk: &TalkRow, source: &str) -> Result<(), Refused> {
    let me = s.key();
    if talk.collector != me || !cx.member_now(&talk.thread_id, &me) {
        return Err(not_collector());
    }
    // aeb5c r2 L2: the page's own row is the built-in page's alone
    if source == SOURCE_HUMAN_PAGE {
        return Err(Refused::new(
            StatusCode::FORBIDDEN,
            "human_page_is_the_page",
            "a row the person writes on the page is the built-in page's alone",
        ));
    }
    Ok(())
}

/// The quote checked against the post it names (after [`seat_may_put`]): a post of this talk,
/// one a dgrs seat reads when the sender is one (403 else), the owner's own words from the
/// built-in page ([`crate::threads::host_reads`], 18992 r1 M1), the quote in it word for word,
/// and, settled, not in a question.
fn quote_holds(
    cx: &TalkCx<'_>,
    who: &TalkWho,
    talk: &TalkRow,
    b: &PointBody,
    state: &str,
) -> Result<(), Refused> {
    let (Some(post_id), Some(quote)) = (b.post_id.as_deref(), b.quote.as_deref()) else {
        return Err(your_words());
    };
    let post = cx.msgs.get(post_id).map_err(|e| {
        tracing::warn!(error = %e, "dev-flow: the quoted post not read");
        not_finished()
    })?;
    let here = |p: &MessageRow| p.thread_id == talk.thread_id && p.to_key == talk.thread_id;
    let Some(post) = post.filter(here) else {
        return Err(your_words());
    };
    if let TalkWho::Seat(s) = who {
        if s.dgrs && !crate::threads::dgrs_reads(&post, cx.dgrs_on) {
            return Err(not_collector());
        }
    }
    if !crate::threads::host_reads(&post) {
        return Err(your_words());
    }
    let Some(text) = post.body.as_deref().filter(|t| t.contains(quote)) else {
        return Err(your_words());
    };
    let Some(at) = quote_at(text, quote) else {
        return Err(bad(
            "quote_cuts_a_sentence",
            "a quote is whole sentences or clauses of the post, from a mark to a mark",
        ));
    };
    if state == POINT_DECIDED && quote_is_question(text, at, quote) {
        return Err(bad(
            "question_not_decision",
            "the quoted sentence asks; a question is not a decision",
        ));
    }
    Ok(())
}

pub(crate) fn point_answer(cx: &TalkCx<'_>, who: &TalkWho, body: &Value, fresh: Fresh) -> Said {
    let db = cx.db()?;
    let b: PointBody = parse(body, POINT_TAKES)?;
    check_idem(&b.idem_key)?;
    let (state, source) = state_source(&b)?;
    let page = matches!(who, TalkWho::Page { .. });
    point_shape(&b, state, source, page)?;
    let key = key_of(
        &who.req_who(),
        b.idem_key.clone(),
        body_sha(body),
        &fresh.now,
    );
    if let Some(first) = seen(&db, &key)? {
        return first;
    }
    let Some(talk) = db.talk(&b.project).map_err(read_failed)? else {
        let (status, v) = talk_refusal(&TalkRefused::NoTalk);
        return Ok(with_request_id(status, v));
    };
    if let TalkWho::Seat(s) = who {
        seat_may_put(cx, s, &talk, source)?;
    }
    if source == SOURCE_HUMAN_POST {
        quote_holds(cx, who, &talk, &b, state)?;
    }
    let collector = match who {
        TalkWho::Seat(s) => Some(s.key()),
        TalkWho::Page { .. } => None,
    };
    let p = NewPoint {
        row: PointRow {
            id: b.id.clone().unwrap_or(fresh.id),
            rev: 0,
            project: b.project.clone(),
            text: b.text.clone(),
            state: state.to_owned(),
            source: source.to_owned(),
            post_id: b.post_id.clone(),
            quote: b.quote.clone(),
            who: who.row_who(),
            at: fresh.now,
        },
        after: b.rev,
    };
    let w = db
        .put_point(p, collector, key, point_done)
        .map_err(read_failed)?;
    // 18992 4.1 r1 L1: the page reads again on this event, not on the post before it
    if let Put::New(row) = &w {
        let put_id = point_put_id(&row.id, row.rev);
        journal_new(&db, cx.store, FlowTable::PointPuts, &put_id);
    }
    put(w, |p| json!({ "point": point_json(&p, true) }))
}

// ---- the draft ----

/// The text's first sentence (the draft's 項目), cut at 。．！？ and line breaks, and at . ! ?
/// where a sentence can end: before white space, a letter that is not ASCII, or nothing. The
/// dot of `add.mjs` and of 3.5 is inside a word.
pub fn first_sentence(text: &str) -> String {
    let mut at = text.char_indices().peekable();
    let mut end = text.len();
    while let Some((i, c)) = at.next() {
        let stop = match c {
            '。' | '．' | '！' | '？' | '\n' => true,
            '.' | '!' | '?' => at
                .peek()
                .is_none_or(|(_, n)| n.is_whitespace() || !n.is_ascii()),
            _ => false,
        };
        if stop {
            end = i + c.len_utf8();
            break;
        }
    }
    text[..end].trim().to_owned()
}

/// 誰說的 (aeb5c r1 M2): `you` only with words of the person's (a quote, or the page's own row);
/// an AI's idea the page agreed to is `ai_agreed`; anything else `ai`.
fn said_by(p: &PointRow) -> &'static str {
    if p.source == SOURCE_AI {
        if p.state == POINT_DECIDED && p.who == PERSON {
            return "ai_agreed";
        }
        return "ai";
    }
    let yours = p.source == SOURCE_HUMAN_PAGE || p.quote.is_some();
    if yours {
        "you"
    } else {
        "ai"
    }
}

/// One row of a draft from a point's last rev: 項目, 內容 (the AI's writing), 你的原話 (the quote
/// word for word; the page's own row is its own words), 誰說的 and the time.
fn draft_row(p: &PointRow) -> Value {
    let quote = if p.source == SOURCE_HUMAN_PAGE {
        Some(p.text.clone())
    } else {
        p.quote.clone()
    };
    json!({
        "point": p.id,
        "rev": p.rev,
        "item": first_sentence(&p.text),
        "text": p.text,
        "quote": quote,
        "said_by": said_by(p),
        "state": p.state,
        "source": p.source,
        "post_id": p.post_id,
        "who": p.who,
        "at": p.at,
    })
}

/// A draft's rows from the points' last revs (none `not_this_version`) and their SHA-256: built
/// from the points only, so a row is a point the talk had (aeb5c r1 M2: the quote is checked,
/// the text is the AI's).
pub fn draft_rows(points: &[PointRow]) -> (String, String) {
    let rows: Vec<Value> = points
        .iter()
        .filter(|p| p.state != POINT_NOT_THIS)
        .map(draft_row)
        .collect();
    let text = Value::Array(rows).to_string();
    let sha = sha256_hex(&text);
    (text, sha)
}

fn draft_done(d: &DraftRow) -> String {
    let v = json!({
        "draft": {
            "id": d.id,
            "version": d.version,
            "sha256": d.sha256,
            "open_left": open_left(&d.rows_json),
        }
    });
    kept_text(StatusCode::OK, &v)
}

fn make_answer(cx: &TalkCx<'_>, who: &str, body: &Value, fresh: Fresh) -> Said {
    let db = cx.db()?;
    let b: MakeBody = parse(body, MAKE_TAKES)?;
    check_idem(&b.idem_key)?;
    if !id_ok(&b.project) {
        return Err(bad("invalid_request", "project is an id"));
    }
    let key = key_of(who, b.idem_key, body_sha(body), &fresh.now);
    let d = DraftRow {
        id: fresh.id,
        project: b.project,
        version: 0,
        rows_json: String::new(),
        sha256: String::new(),
        made_at: fresh.now,
        lock: None,
    };
    let w = db
        .make_draft(d, key, draft_rows, draft_done)
        .map_err(read_failed)?;
    if let Put::New(d) = &w {
        journal_new(&db, cx.store, FlowTable::Drafts, &d.id);
    }
    put(w, |d| {
        json!({
            "draft": {
                "id": d.id,
                "version": d.version,
                "sha256": d.sha256,
                "open_left": open_left(&d.rows_json),
            }
        })
    })
}

/// The window's object: the fixed words and the draft's first 8 characters (inside the 24 a
/// long object keeps), how many rows are not settled and that they are locked with the rest
/// (aeb5c r1 L3), then the project's name cleaned and cut to [`CONFIRM_NAME_SHOWN`], so the
/// whole object stays within what the window shows uncut (as the verdict 對's, afb95 L2).
pub fn confirm_object(project: &str, sha: &str, open: usize) -> String {
    let names = crate::owner_ok::object_shown(project);
    let sha8 = sha.get(..8).unwrap_or(sha);
    let draft = format!("草稿 {sha8}");
    let left = if open > 0 {
        format!("還有 {open} 件沒定,沒定的也一起鎖住")
    } else {
        String::new()
    };
    crate::owner_ok::fixed_then_cut(&[CONFIRM_WORDS, &draft, &left], &names, CONFIRM_NAME_SHOWN)
}

/// What the owner approves for 確認草稿, made by aibd from the file: the project, the version and
/// its whole SHA-256. Never a word of the page's.
fn confirm_params(project: &str, version: i64, sha: &str) -> Vec<u8> {
    let p = json!({ "project": project, "version": version, "draft_sha256": sha });
    serde_json::to_vec(&p).unwrap_or_default()
}

fn confirm_ask(name: &str, d: &DraftRow, left: usize, by: &str) -> Ask {
    Ask {
        category: Category::ProjectRuling,
        operation: OP_DRAFT_CONFIRM,
        resource: confirm_object(name, &d.sha256, left),
        params: confirm_params(&d.project, d.version, &d.sha256),
        by: by.to_owned(),
    }
}

/// The confirm's body hash without `ticket`: the send with the ticket is the same request.
fn confirm_sha(body: &Value) -> String {
    let mut b = body.clone();
    if let Some(o) = b.as_object_mut() {
        o.remove("ticket");
    }
    body_sha(&b)
}

/// A window's end other than approved (each of the moment: nothing kept under the key).
fn window_end(said: &WindowSaid, ask: &Ask, d: &DraftRow, left: usize) -> (StatusCode, Value) {
    let refused = |status: StatusCode, code: &str, message: &str| {
        (status, json!({ "code": code, "message": message }))
    };
    let asked = |t: &str| {
        let mut v = asked_body(t, ask, &d.sha256);
        v["open_left"] = json!(left);
        (StatusCode::ACCEPTED, v)
    };
    match said {
        WindowSaid::Asked(t) => asked(t),
        WindowSaid::Pending(t) => asked(t),
        WindowSaid::Unavailable(why) => {
            let mut v = crate::owner_ok::refusal(why);
            v["code"] = json!(why);
            (StatusCode::FORBIDDEN, v)
        }
        WindowSaid::Denied => refused(
            StatusCode::FORBIDDEN,
            "denied",
            "the owner said no; nothing changed",
        ),
        WindowSaid::Expired => refused(
            StatusCode::FORBIDDEN,
            "expired",
            "the ticket is out of time or not this page's; press again",
        ),
        WindowSaid::ContentChanged => talk_refusal(&TalkRefused::DraftChanged),
        WindowSaid::Approved => refused(StatusCode::OK, "approved", "approved"),
    }
}

fn confirm_answer(cx: &TalkCx<'_>, key_who: &str, by: &str, body: &Value, fresh: Fresh) -> Said {
    let db = cx.db()?;
    let b: ConfirmBody = parse(body, CONFIRM_TAKES)?;
    check_idem(&b.idem_key)?;
    let sha_ok = b.sha256.len() == 64 && b.sha256.bytes().all(|c| c.is_ascii_hexdigit());
    let ticket_bad = matches!(&b.ticket, Some(t) if !crate::owner_ok::ticket_ok(t));
    if !id_ok(&b.project) || b.version < 1 || !sha_ok || ticket_bad {
        return Err(bad(
            "invalid_request",
            "project is an id, version 1 or more, sha256 64 hex, ticket a ticket",
        ));
    }
    let key = key_of(key_who, b.idem_key, confirm_sha(body), &fresh.now);
    // the same key answered before: that answer, and no window (a 202 is never kept)
    if let Some(first) = seen(&db, &key)? {
        return first;
    }
    let refusal = |r: TalkRefused| -> Said {
        let (status, v) = talk_refusal(&r);
        Ok(with_request_id(status, v))
    };
    let Some(d) = db.draft(&b.project, b.version).map_err(read_failed)? else {
        return refusal(TalkRefused::DraftMissing);
    };
    if d.lock.is_some() {
        return refusal(TalkRefused::DraftLocked);
    }
    // 18992 r1 N2: rows that do not read are no window (it would say 0 left)
    let Some(left) = open_left(&d.rows_json) else {
        return Err(Refused::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "draft_unreadable",
            "this draft's rows could not be read; nothing is asked or locked",
        ));
    };
    let last = db.drafts(&b.project).map_err(read_failed)?;
    let latest = last.last().map(|l| l.version) == Some(d.version);
    if !latest || d.sha256 != b.sha256 {
        return refusal(TalkRefused::DraftChanged);
    }
    let name = db
        .project(&b.project)
        .map_err(read_failed)?
        .map(|p| p.name)
        .unwrap_or_default();
    let ask = confirm_ask(&name, &d, left, by);
    let said = window_said(cx.window, b.ticket.as_deref(), &ask);
    if said != WindowSaid::Approved {
        let (status, v) = window_end(&said, &ask, &d, left);
        return Ok(with_request_id(status, v));
    }
    let lock = DraftLock {
        who: PERSON.to_owned(),
        at: fresh.now,
    };
    let w = db
        .lock_draft(b.project, b.version, b.sha256, lock, key, draft_done)
        .map_err(read_failed)?;
    if let Put::New(d) = &w {
        journal_new(&db, cx.store, FlowTable::DraftLocks, &d.id);
    }
    let reader = Reader::Page { words: true };
    put(w, |d| json!({ "draft": draft_json(cx, &reader, true, &d) }))
}

// ---- the answers by who sends ----

/// A page act of the talk but `dev_flow_talk_open` (answered in two halves around the thread).
pub(crate) fn page_answer(
    act: TalkAct,
    cx: &TalkCx<'_>,
    key: &str,
    by: &str,
    body: &Value,
    fresh: Fresh,
) -> Said {
    let who = TalkWho::Page {
        key: key.to_owned(),
    };
    match act {
        TalkAct::TalkOpen => Err(bad(
            "invalid_request",
            "dev_flow_talk_open is answered by its own arm",
        )),
        TalkAct::CollectorSet => collector_answer(cx, key, body, fresh, &mut None),
        TalkAct::PointPut => point_answer(cx, &who, body, fresh),
        TalkAct::TalkView => {
            let b: ViewBody = parse(body, VIEW_TAKES)?;
            view_answer(cx, &Reader::Page { words: true }, &b.project)
        }
        TalkAct::DraftMake => make_answer(cx, key, body, fresh),
        TalkAct::DraftConfirm => confirm_answer(cx, key, by, body, fresh),
    }
}

/// A seat token's act: [`who_may`] first, then the point or the read.
pub(crate) fn seat_answer(cx: &TalkCx<'_>, seat: &SeatIs, body: &Value, fresh: Fresh) -> Said {
    if let Some(r) = seat_refusal(body) {
        return Err(r);
    }
    match TalkAct::of(body) {
        Some(TalkAct::PointPut) => point_answer(cx, &TalkWho::Seat(seat.clone()), body, fresh),
        Some(TalkAct::TalkView) => {
            let b: ViewBody = parse(body, VIEW_TAKES)?;
            view_answer(cx, &Reader::Seat(seat.clone()), &b.project)
        }
        Some(
            TalkAct::TalkOpen | TalkAct::CollectorSet | TalkAct::DraftMake | TalkAct::DraftConfirm,
        ) => Err(page_only()),
        None => Err(bad("invalid_request", "not an act of the talk")),
    }
}

/// The prefix of the row an act makes.
pub(crate) fn id_prefix(act: TalkAct) -> &'static str {
    match act {
        TalkAct::TalkOpen => TALK_ID_PREFIX,
        TalkAct::CollectorSet => TALK_ID_PREFIX,
        TalkAct::PointPut => POINT_ID_PREFIX,
        TalkAct::TalkView => POINT_ID_PREFIX,
        TalkAct::DraftMake => DRAFT_ID_PREFIX,
        TalkAct::DraftConfirm => DRAFT_ID_PREFIX,
    }
}

fn fresh_for(act: TalkAct) -> Option<Fresh> {
    let id = crate::sessions::new_id(id_prefix(act)).ok()?;
    Some(Fresh {
        id,
        now: crate::sessions::now_rfc3339(),
    })
}

/// Run `f` with this aibd's context, off the async threads.
async fn with_cx(st: &AppState, f: impl FnOnce(&TalkCx<'_>) -> Said + Send + 'static) -> Said {
    let (store, msgs) = (st.store.clone(), st.messages.clone());
    let got = tokio::task::spawn_blocking(move || {
        let cx = TalkCx {
            on: plugin_on(),
            opened: opened(),
            store: &store,
            msgs: &msgs,
            dgrs_on: crate::seat_input::dgrs_input_on(),
            window: &AibdWindow,
        };
        f(&cx)
    })
    .await;
    got.unwrap_or_else(|_| Err(not_finished()))
}

/// The page's key in `requests` and `by` for the owner's window, as the other acts make them.
fn page_who(page: &crate::pairing::PageAccess) -> Option<(String, String)> {
    let by = format!(
        "page:{}",
        page.digest[..8]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    );
    let key = crate::contacts_api::page_key(&Caller::Page(*page))?;
    Some((key, by))
}

/// A page's act of the talk (seat_input let only the built-in page in this pairing through).
pub async fn page_act(st: AppState, page: crate::pairing::PageAccess, body: Value) -> Response {
    let Some((key, by)) = page_who(&page) else {
        return Refused::new(
            StatusCode::FORBIDDEN,
            "act_needs_a_paired_page",
            "only a confirmed paired page may act",
        )
        .into_response();
    };
    let Some(act) = TalkAct::of(&body) else {
        return bad("invalid_request", "not an act of the talk").into_response();
    };
    if act == TalkAct::TalkOpen {
        return open_act(st, page, key, body).await;
    }
    let Some(fresh) = fresh_for(act) else {
        return not_finished().into_response();
    };
    if act == TalkAct::CollectorSet {
        return collector_act(st, key, body, fresh).await;
    }
    let project = body
        .get("project")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let got = with_cx(&st, move |cx| page_answer(act, cx, &key, &by, &body, fresh)).await;
    // FLOW 5.1.1: a confirmed draft goes to the breaker (once a draft, by its send key)
    if act == TalkAct::DraftConfirm && matches!(&got, Ok((StatusCode::OK, _))) {
        if let Some(p) = project {
            crate::dev_flow_split::draft_locked(&st, p).await;
        }
    }
    said(got)
}

/// `dev_flow_collector_set`: written, then the new collector's fixed words posted as at the
/// talk's opening.
async fn collector_act(st: AppState, key: String, body: Value, fresh: Fresh) -> Response {
    let told = Arc::new(std::sync::Mutex::new(None));
    let kept = told.clone();
    let got = with_cx(&st, move |cx| {
        let mut tell = None;
        let said = collector_answer(cx, &key, &body, fresh, &mut tell);
        *kept
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = tell;
        said
    })
    .await;
    let tell = told
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take();
    if let Some(i) = tell {
        post_intro(&st, &i).await;
        if let Some((key, text)) = &i.letter {
            if let Err(code) = crate::seat_send::flow_send(&st, &i.seat, text, key).await {
                tracing::warn!(seat = %i.seat, code, "dev-flow: the collector's letter not sent");
            }
        }
    }
    said(got)
}

/// The collector's fixed words in the thread, from aibd itself; calls nobody.
async fn post_intro(st: &AppState, i: &Intro) {
    let mark = [
        ("flow", json!(INTRO_MARK)),
        ("collector", json!(format!("seat:{}", i.seat))),
    ];
    let posted =
        crate::threads::system_post(st, &i.thread_id, "", &i.text, INTRO_MARK, &mark).await;
    if !posted {
        tracing::warn!("dev-flow: the collector's first words not posted");
    }
}

/// The talk opens of each project, one at a time (18992 4.1 r1 L2).
type OpenGates = std::sync::Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>;
static OPENING: LazyLock<OpenGates> = LazyLock::new(OpenGates::default);

/// Run `open` while no other talk open of `project` runs (18992 4.1 r1 L2): the check, the
/// thread and the record are one step, so two sends at once open one thread; the second finds
/// the first's talk. Another project waits for nothing.
pub(crate) async fn one_open_at_a_time<T>(project: &str, open: impl Future<Output = T>) -> T {
    let gate = {
        let mut all = OPENING
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        all.entry(project.to_owned()).or_default().clone()
    };
    let _held = gate.lock().await;
    open.await
}

/// `dev_flow_talk_open`, one at a time a project ([`one_open_at_a_time`]).
async fn open_act(
    st: AppState,
    page: crate::pairing::PageAccess,
    key: String,
    body: Value,
) -> Response {
    let project = body
        .get("project")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    one_open_at_a_time(&project, open_talk_now(st, page, key, body)).await
}

/// `dev_flow_talk_open`: checked, the thread opened through `thread_open` (its own checks: the
/// seats there, …), the talk written, then the collector's fixed words posted by aibd itself.
async fn open_talk_now(
    st: AppState,
    page: crate::pairing::PageAccess,
    key: String,
    body: Value,
) -> Response {
    let now = crate::sessions::now_rfc3339();
    let (k, b) = (key.clone(), body.clone());
    let (store, msgs) = (st.store.clone(), st.messages.clone());
    let start = tokio::task::spawn_blocking(move || {
        let cx = TalkCx {
            on: plugin_on(),
            opened: opened(),
            store: &store,
            msgs: &msgs,
            dgrs_on: crate::seat_input::dgrs_input_on(),
            window: &AibdWindow,
        };
        talk_start(&cx, &k, &b, &now)
    })
    .await;
    let o = match start {
        Ok(Start::Said(s)) => return said(s),
        Ok(Start::Open(o)) => *o,
        Err(_) => return not_finished().into_response(),
    };
    let members: Vec<Value> = o
        .members
        .iter()
        .map(|m| json!({ "seat": m, "role": "author" }))
        .collect();
    let ask = json!({ "type": crate::threads::OPEN, "title": o.title, "members": members });
    let sender = crate::threads::page_sender(&page).await;
    let r = crate::threads::open_as(st.clone(), sender, ask).await;
    if r.status() != StatusCode::CREATED {
        return r; // the thread's own refusal (a seat not there, …): nothing written here
    }
    let Ok(bytes) = axum::body::to_bytes(r.into_body(), 256 * 1024).await else {
        return not_finished().into_response();
    };
    let opened_v: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    let Some(thread_id) = opened_v["thread"]["thread_id"].as_str().map(str::to_owned) else {
        return not_finished().into_response();
    };
    let Some(fresh) = fresh_for(TalkAct::TalkOpen) else {
        return not_finished().into_response();
    };
    let seat = o.members.first().cloned().unwrap_or_default();
    let intro = Intro {
        text: intro_for(o.lang, &o.project),
        thread_id: thread_id.clone(),
        seat,
        letter: None,
    };
    let (store, msgs) = (st.store.clone(), st.messages.clone());
    let recorded = tokio::task::spawn_blocking(move || {
        let cx = TalkCx {
            on: plugin_on(),
            opened: opened(),
            store: &store,
            msgs: &msgs,
            dgrs_on: crate::seat_input::dgrs_input_on(),
            window: &AibdWindow,
        };
        let by_hand = o.by_hand;
        let (said, new) = talk_record(&cx, o, thread_id, &key, fresh);
        // one that cannot collect is asked nothing: the page says so, and the person writes
        // the points
        let tell = Some(intro).filter(|i| new && !by_hand && !cannot_work(cx.store, &i.seat));
        (said, tell)
    })
    .await;
    let (answer, tell) = recorded.unwrap_or_else(|_| (Err(not_finished()), None));
    if let Some(i) = tell {
        post_intro(&st, &i).await;
    }
    said(answer)
}

/// The seat as the main database has it; not read: none (R25, refused).
fn seat_is(store: &Store, seat: &str) -> Option<SeatIs> {
    let meta = store.seat_meta(seat).ok()??;
    Some(SeatIs {
        id: seat.to_owned(),
        dgrs: meta.mode.as_deref() == Some("dgrs"),
    })
}

/// A seat token's act of the talk (seat_input: after the host and site seats' closed lists).
pub async fn seat_act(st: AppState, seat: String, body: Value) -> Response {
    if let Some(r) = seat_refusal(&body) {
        return r.into_response();
    }
    let Some(fresh) = fresh_for(TalkAct::PointPut) else {
        return not_finished().into_response();
    };
    let got = with_cx(&st, move |cx| {
        let Some(s) = seat_is(cx.store, &seat) else {
            return Err(Refused::new(
                StatusCode::FORBIDDEN,
                "seat_record_unread",
                "the seat's record could not be read",
            ));
        };
        seat_answer(cx, &s, &body, fresh)
    })
    .await;
    said(got)
}

/// `GET /api/v1/dev-flow/projects/{id}/talk`: the talk, its points and drafts. The person's
/// words go to the built-in page; a user folder page (or any other caller) gets their lengths
/// and hashes.
pub async fn talk(
    axum::extract::State(st): axum::extract::State<AppState>,
    axum::Extension(c): axum::Extension<Caller>,
    UrlPath(id): UrlPath<String>,
) -> Response {
    let given = match &c {
        Caller::Page(page) => !crate::seat_input::held_as_user_page(page).await,
        Caller::Anonymous | Caller::StartupToken | Caller::Seat(_) => false,
    };
    said(
        with_cx(&st, move |cx| {
            view_answer(cx, &Reader::Page { words: given }, &id)
        })
        .await,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::owner_ok::{Asked, Owner, State, WindowGate};
    use aib_core::flowrec::event::{DRAFT_LOCKED, DRAFT_MADE};
    use aib_store::flow::DraftBuild;
    use aib_store::{Member, ThreadRow};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    const AT: &str = "2026-12-12T09:00:00.000Z";
    const PAGE: &str = "human:0011223344556677";
    const BY: &str = "page:0011223344556677";
    const PROJECT_NAME: &str = "Kiwi Orchard";
    const A: &str = "seat_a1";
    const B: &str = "seat_b1";
    const C: &str = "seat_c1";
    const THREAD: &str = "t_00112233aabbccdd";
    const ELSEWHERE: &str = "t_99887766aabbccdd";
    /// The person's words in the talk (never in an event).
    const SAID: &str = "付款要串綠界。這個要做嗎?";

    /// The stand-in window (R27): answers from its list (a yes when it is empty) and keeps what
    /// it showed.
    struct Says {
        answers: Mutex<Vec<Result<(), &'static str>>>,
        shown: Mutex<Vec<String>>,
    }

    impl crate::touch::Presence for Says {
        fn ask(&self, reason: &str, _msg: &[u8]) -> Result<(), &'static str> {
            self.shown.lock().expect("shown").push(reason.to_owned());
            let mut a = self.answers.lock().expect("answers");
            if a.is_empty() {
                Ok(())
            } else {
                a.remove(0)
            }
        }
    }

    struct Open;

    impl WindowGate for Open {
        fn open(&self) -> Result<(), &'static str> {
            Ok(())
        }

        fn closed(&self, _yes: bool) {}
    }

    /// owner_ok's own Owner with the stand-in window, its window run inline.
    struct Stand(Arc<Owner>);

    impl OwnerWindow for Stand {
        fn ask(&self, ask: &Ask) -> Asked {
            self.0.ask(ask, |f| f())
        }

        fn state(&self, ticket: &str, by: &str) -> State {
            self.0.state(ticket, by)
        }

        fn approved_for(&self, ticket: &str, ask: &Ask) -> bool {
            self.0.approved_for(ticket, ask)
        }
    }

    /// A machine with no window (Linux, the switch off).
    struct NoWindow;

    impl OwnerWindow for NoWindow {
        fn ask(&self, _ask: &Ask) -> Asked {
            Asked::Unavailable(crate::owner_ok::UNAVAILABLE)
        }

        fn state(&self, _ticket: &str, _by: &str) -> State {
            State::Unavailable(crate::owner_ok::UNAVAILABLE)
        }

        fn approved_for(&self, _ticket: &str, _ask: &Ask) -> bool {
            false
        }
    }

    struct Here {
        db: Arc<FlowDb>,
        store: Arc<Store>,
        msgs: Arc<MessageDb>,
        stand: Stand,
        says: Arc<Says>,
        n: AtomicUsize,
        _dir: tempfile::TempDir,
    }

    fn here() -> Here {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join(aib_store::flow::FLOW_FILE);
        let db = crate::dev_flow::open_at(&path).expect("flow open");
        let store = Arc::new(Store::open(&dir.path().join("aibd.sqlite")).expect("store open"));
        let msgs = Arc::new(MessageDb::open(&dir.path().join("messages.sqlite")).expect("msgs"));
        let says = Arc::new(Says {
            answers: Mutex::new(Vec::new()),
            shown: Mutex::default(),
        });
        let owner =
            Owner::new(says.clone(), Arc::new(Open), crate::owner_ok::unix_now).dry_by(|| false);
        Here {
            db,
            store,
            msgs,
            stand: Stand(Arc::new(owner)),
            says,
            n: AtomicUsize::new(0),
            _dir: dir,
        }
    }

    /// Who wrote a post: the person on the built-in page, the person on a user folder page, a
    /// pairing carried over an update, or a seat.
    #[derive(Clone, Copy)]
    enum By {
        Person,
        UserPage,
        Carried,
        Seat(&'static str),
    }

    impl Here {
        fn cx(&self, on: bool) -> TalkCx<'_> {
            TalkCx {
                on,
                opened: Ok(self.db.clone()),
                store: &self.store,
                msgs: &self.msgs,
                dgrs_on: false,
                window: &self.stand,
            }
        }

        fn fresh(&self, act: TalkAct) -> Fresh {
            let n = self.n.fetch_add(1, Ordering::SeqCst);
            Fresh {
                id: format!("{}{n}", id_prefix(act)),
                now: AT.to_owned(),
            }
        }

        fn page_on(&self, on: bool, body: &Value) -> Said {
            let act = TalkAct::of(body).expect("reason: not_a_talk_act");
            page_answer(act, &self.cx(on), PAGE, BY, body, self.fresh(act))
        }

        /// The built-in page's act.
        fn page(&self, body: &Value) -> Said {
            self.page_on(true, body)
        }

        /// A seat token's act (a seat that is not dgrs).
        fn seat(&self, seat: &str, body: &Value) -> Said {
            let s = SeatIs {
                id: seat.to_owned(),
                dgrs: false,
            };
            let act = TalkAct::of(body).expect("reason: not_a_talk_act");
            seat_answer(&self.cx(true), &s, body, self.fresh(act))
        }

        fn project(&self) -> String {
            let b = json!({
                "type": crate::dev_flow::CREATE,
                "name": PROJECT_NAME,
                "idem_key": "p",
            });
            let v = crate::dev_flow::create_answer(
                true,
                Ok(self.db.clone()),
                &self.store,
                PAGE,
                &b,
                "dfp_1".to_owned(),
                AT.to_owned(),
            )
            .expect("create");
            text(&v["project"]["id"])
        }

        /// A seat as `seats/open` writes it.
        fn opened(&self, id: &str, provider: &str, mode: &str) {
            let seat = aib_store::Seat {
                seat_id: id.to_owned(),
                name: id.to_owned(),
                state: "CREATED".to_owned(),
                revision: 1,
                created_at: AT.to_owned(),
                updated_at: AT.to_owned(),
            };
            let meta = aib_store::SeatMeta {
                seat_id: id.to_owned(),
                provider: provider.to_owned(),
                role: None,
                cwd: "x".to_owned(),
                model: None,
                model_pinned: false,
                resume_id: None,
                project_uid: None,
                persona_uid: None,
                brain_route: None,
                updated_at: AT.to_owned(),
                mode: Some(mode.to_owned()),
                axis_id: None,
                cabin: None,
            };
            let made = aib_store::NewEvent {
                event_id: format!("evt_{id}"),
                aggregate_type: "seat".to_owned(),
                aggregate_id: id.to_owned(),
                sequence: 1,
                event_type: "seat.created".to_owned(),
                correlation_id: None,
                occurred_at: AT.to_owned(),
                payload: json!({}),
            };
            let got = self
                .store
                .create_seat_with_meta(seat, meta, made, None, 201, json!({}));
            assert!(got.is_ok(), "precondition: seat");
        }

        /// A second project, with no talk.
        fn other_project(&self) -> String {
            let b = json!({ "type": crate::dev_flow::CREATE, "name": "Fig", "idem_key": "p2" });
            let (id, at) = ("dfp_2".to_owned(), AT.to_owned());
            let db = Ok(self.db.clone());
            let v = crate::dev_flow::create_answer(true, db, &self.store, PAGE, &b, id, at);
            text(&v.expect("create")["project"]["id"])
        }

        /// The thread `thread_open` would have opened, with `members` (seat ids).
        fn thread(&self, id: &str, members: &[&str]) {
            let t = ThreadRow {
                thread_id: id.to_owned(),
                node: None,
                title: PROJECT_NAME.to_owned(),
                opened_by: PAGE.to_owned(),
                created: AT.to_owned(),
                created_unix: 1,
                last_unix: 1,
            };
            let m = members
                .iter()
                .map(|s| Member {
                    member: format!("seat:{s}"),
                    role: "author".to_owned(),
                })
                .collect();
            let got = self.msgs.thread_open(t, m).expect("thread");
            assert_eq!(got, aib_store::Opened::New, "reason: thread_not_new");
        }

        /// A post `id` in `thread` with the words `said`.
        fn post(&self, id: &str, thread: &str, from: By, said: &str) {
            let (key, kind, safe, user) = match from {
                By::Person => (PAGE.to_owned(), "human", false, false),
                By::UserPage => (PAGE.to_owned(), "human", true, true),
                By::Carried => (PAGE.to_owned(), "human", true, false),
                By::Seat(s) => (format!("seat:{s}"), "seat", true, false),
            };
            let mut item = serde_json::Map::new();
            item.insert("sender_kind".into(), json!(kind));
            item.insert("sender_safe".into(), json!(safe));
            if user {
                item.insert("user_page".into(), json!(true));
            }
            let row = MessageRow {
                message_id: id.to_owned(),
                thread_id: thread.to_owned(),
                from_key: key,
                to_key: thread.to_owned(),
                created: AT.to_owned(),
                created_unix: 1,
                updated: AT.to_owned(),
                rev: 1,
                item,
                body: Some(said.to_owned()),
                body_sha256: sha256_hex(said),
                len: i64::try_from(said.len()).expect("len"),
                idem_owner: None,
                idem_key: None,
                journaled: false,
            };
            self.msgs.post_insert(row, Vec::new()).expect("post");
        }

        /// The collector's fixed words posted by aibd for `seat`.
        fn intro(&self, id: &str, seat: &str) {
            let mut item = serde_json::Map::new();
            item.insert("flow".into(), json!(INTRO_MARK));
            item.insert("collector".into(), json!(format!("seat:{seat}")));
            let row = MessageRow {
                message_id: id.to_owned(),
                thread_id: THREAD.to_owned(),
                from_key: "system:aibd".to_owned(),
                to_key: THREAD.to_owned(),
                created: AT.to_owned(),
                created_unix: 1,
                updated: AT.to_owned(),
                rev: 1,
                item,
                body: Some("x".to_owned()),
                body_sha256: sha256_hex("x"),
                len: 1,
                idem_owner: None,
                idem_key: None,
                journaled: false,
            };
            self.msgs.post_insert(row, Vec::new()).expect("post");
        }

        /// A project whose talk is [`THREAD`] with `members`, the first its collector.
        fn talk(&self, members: &[&str]) -> String {
            let p = self.project();
            self.thread(THREAD, members);
            let body = open_body(&p, members, "o1");
            let o = match talk_start(&self.cx(true), PAGE, &body, AT) {
                Start::Open(o) => *o,
                Start::Said(s) => panic!("reason: not_opened {:?}", code(&s)),
            };
            let fresh = self.fresh(TalkAct::TalkOpen);
            let (s, new) = talk_record(&self.cx(true), o, THREAD.to_owned(), PAGE, fresh);
            ok(s);
            assert!(new, "reason: talk_not_new");
            p
        }

        fn shown(&self) -> Vec<String> {
            self.says.shown.lock().expect("shown").clone()
        }
    }

    fn text(v: &Value) -> String {
        v.as_str().expect("reason: not_text").to_owned()
    }

    fn ok(s: Said) -> Value {
        match s {
            Ok((StatusCode::OK, v)) => v,
            Ok((status, v)) => panic!("answered {status} {v}"),
            Err(r) => panic!("refused {} {}", r.code, r.message),
        }
    }

    /// The status and code of an answer.
    fn code(s: &Said) -> (StatusCode, String) {
        match s {
            Ok((status, v)) => (*status, v["code"].as_str().unwrap_or_default().to_owned()),
            Err(r) => (r.status, r.code.to_owned()),
        }
    }

    fn open_body(project: &str, members: &[&str], key: &str) -> Value {
        json!({ "type": TALK_OPEN, "project": project, "members": members, "idem_key": key })
    }

    /// A point quoting post `post_id`.
    fn quoted(project: &str, state: &str, post_id: &str, quote: &str, key: &str) -> Value {
        json!({
            "type": POINT_PUT, "project": project, "text": format!("{quote} (as the AI writes it)"),
            "state": state, "source": SOURCE_HUMAN_POST, "post_id": post_id, "quote": quote,
            "idem_key": key,
        })
    }

    /// A point with no quote.
    fn plain(project: &str, state: &str, source: &str, words: &str, key: &str) -> Value {
        json!({
            "type": POINT_PUT, "project": project, "text": words, "state": state,
            "source": source, "idem_key": key,
        })
    }

    fn make(project: &str, key: &str) -> Value {
        json!({ "type": DRAFT_MAKE, "project": project, "idem_key": key })
    }

    fn confirm(project: &str, version: i64, sha: &str, key: &str) -> Value {
        json!({
            "type": DRAFT_CONFIRM, "project": project, "version": version, "sha256": sha,
            "idem_key": key,
        })
    }

    fn with_ticket(body: &Value, ticket: &str) -> Value {
        let mut b = body.clone();
        b["ticket"] = json!(ticket);
        b
    }

    /// The draft a make answered: its version and hash.
    fn made(v: &Value) -> (i64, String) {
        let d = &v["draft"];
        (d["version"].as_i64().expect("version"), text(&d["sha256"]))
    }

    /// The page reads the talk.
    fn view(h: &Here, project: &str) -> Value {
        ok(view_answer(
            &h.cx(true),
            &Reader::Page { words: true },
            project,
        ))
    }

    // DDR1 (4.1.1) a project has one thread: the first open writes it with the first seat as the
    // collector, the next answers the same thread
    #[test]
    fn a_project_has_one_talk_and_its_first_seat_collects() {
        let h = here();
        let p = h.talk(&[A, B]);
        let t = h.db.talk(&p).expect("talk").expect("reason: no_talk_row");
        assert_eq!(
            (t.thread_id.as_str(), t.collector.as_str()),
            (THREAD, "seat:seat_a1")
        );
        match talk_start(&h.cx(true), PAGE, &open_body(&p, &[C], "o2"), AT) {
            Start::Said(s) => {
                let v = ok(s);
                assert_eq!(v["existing"], true, "reason: not_existing");
                assert_eq!(v["talk"]["thread_id"], THREAD, "reason: another_thread");
            }
            Start::Open(_) => panic!("reason: a_second_thread_opened"),
        }
        // the same key again: the first answer, nothing opened
        assert!(matches!(
            talk_start(&h.cx(true), PAGE, &open_body(&p, &[A, B], "o1"), AT),
            Start::Said(Ok((StatusCode::OK, _)))
        ));
        // a second record of the same project (two opens at once): the first thread stays
        let o = Opening {
            project: p.clone(),
            title: PROJECT_NAME.to_owned(),
            members: vec![C.to_owned()],
            lang: LANGS[0],
            by_hand: false,
            key: key_of(PAGE, "o3".into(), "h3".into(), AT),
        };
        let fresh = h.fresh(TalkAct::TalkOpen);
        let (s, new) = talk_record(&h.cx(true), o, ELSEWHERE.to_owned(), PAGE, fresh);
        assert!(!new, "reason: second_talk_new");
        assert_eq!(ok(s)["talk"]["thread_id"], THREAD);
    }

    // DDR2 (4.1.1, aeb5c r2 L1) the collector's first words are the glossary's, in four
    // languages; 「你」 is the AI and the person is 本人(真人)
    #[test]
    fn the_collectors_first_words_are_the_glossarys_in_four_languages() {
        let glossary = include_str!("../../../docs/i18n/GLOSSARY-aib2.json");
        let g: Value = serde_json::from_str(glossary).expect("json");
        let terms = g["terms"].as_array().expect("terms");
        let term = terms
            .iter()
            .find(|t| t["key"] == "ui.devflow.talk.collector_intro")
            .expect("reason: intro_not_in_glossary");
        for lang in LANGS {
            assert_eq!(term[lang], intro_text(lang), "reason: intro_differs {lang}");
            assert!(
                intro_text(lang).contains("do = point") && !intro_text(lang).contains(POINT_PUT),
                "reason: act_not_named {lang}"
            );
            // what is posted names the project's id, and is read whole by a seat told of the
            // talk between turns
            let id = format!("dfp_{}", "0".repeat(16));
            let said = intro_for(lang, &id);
            assert!(said.contains(&id), "reason: project_not_named {lang}");
            assert!(!said.contains(INTRO_PROJECT), "reason: blank_left {lang}");
            let room = crate::catch_up::MAX_POST_CHARS;
            assert!(said.chars().count() <= room, "reason: intro_cut {lang}");
        }
        assert_eq!(intro_text("xx"), INTRO_ZH);
        assert!(INTRO_ZH.contains("本人(真人)明說定了的") && INTRO_ZH.starts_with("你是這個專案"));
    }

    // DDR3 (4.1.1) the plugin off: 409 on every act and the read
    #[test]
    fn the_plugin_off_answers_plugin_off_on_the_talks_acts_and_read() {
        let h = here();
        let p = h.talk(&[A]);
        let bodies = [
            plain(&p, POINT_OPEN, SOURCE_HUMAN_PAGE, "one thing", "k1"),
            json!({ "type": COLLECTOR_SET, "project": p, "seat": A, "idem_key": "k2" }),
            make(&p, "k3"),
            confirm(&p, 1, &"0".repeat(64), "k4"),
        ];
        for b in &bodies {
            let got = code(&h.page_on(false, b));
            assert_eq!(got, (StatusCode::CONFLICT, "plugin_off".to_owned()), "{b}");
        }
        match talk_start(&h.cx(false), PAGE, &open_body(&p, &[A], "k5"), AT) {
            Start::Said(s) => assert_eq!(code(&s).1, "plugin_off"),
            Start::Open(_) => panic!("reason: opened_with_the_plugin_off"),
        }
        let read = view_answer(&h.cx(false), &Reader::Page { words: true }, &p);
        assert_eq!(code(&read).1, "plugin_off");
    }

    // DDR4 (4.1.2, aeb5c r1 M1, 18992 r1 M2) only the collector, a member of the thread now,
    // puts a point; a seat that is not is 403 before its quote is looked at (a wrong quote is
    // 403, not 400)
    #[test]
    fn only_the_collector_a_member_now_puts_and_before_any_quote() {
        let h = here();
        let p = h.talk(&[A, B]);
        h.post("q_p1", THREAD, By::Person, SAID);
        let right = quoted(&p, POINT_DECIDED, "q_p1", "付款要串綠界", "k1");
        let got = code(&h.seat(B, &right));
        assert_eq!(got, (StatusCode::FORBIDDEN, "not_collector".to_owned()));
        // C named collector while it is not in the thread (taken out): a wrong quote is 403
        let t = TalkRow {
            id: "dfc_x".into(),
            project: p.clone(),
            thread_id: String::new(),
            collector: format!("seat:{C}"),
            set_by: PAGE.into(),
            at: AT.into(),
        };
        let w =
            h.db.set_collector(t, key_of(PAGE, "c".into(), "c".into(), AT), talk_done);
        assert!(matches!(w.expect("set"), Put::New(_)));
        let wrong = quoted(&p, POINT_DECIDED, "q_p1", "沒有這幾個字", "k2");
        let got = code(&h.seat(C, &wrong));
        let forbidden = (StatusCode::FORBIDDEN, "not_collector".to_owned());
        assert_eq!(got, forbidden, "reason: quote_checked_first");
        // and A, a member but no longer the collector
        assert_eq!(code(&h.seat(A, &right)).1, "not_collector");
        assert!(h.db.points(&p).expect("points").is_empty());
    }

    // DDR5 (4.1.2, 第 4 節, 18992 r1 M1) 「已定」 takes the person's own words only: a post of this
    // talk the owner wrote on the built-in page, the quote in it word for word
    #[test]
    fn decided_takes_the_persons_own_words_only() {
        let h = here();
        let p = h.talk(&[A]);
        h.post("q_p1", THREAD, By::Person, SAID);
        h.post("q_ai", THREAD, By::Seat(A), "付款要串綠界,我覺得好");
        h.post("q_up", THREAD, By::UserPage, "付款要串綠界,用戶頁說的");
        h.post("q_cr", THREAD, By::Carried, "付款要串綠界,換版帶過來的");
        h.thread(ELSEWHERE, &[A]);
        h.post("q_far", ELSEWHERE, By::Person, "付款要串綠界,別的地方");
        let your_words = (
            StatusCode::BAD_REQUEST,
            "decided_needs_your_words".to_owned(),
        );
        for (n, post) in ["q_ai", "q_up", "q_cr", "q_far"].into_iter().enumerate() {
            let b = quoted(&p, POINT_DECIDED, post, "付款要串綠界", &format!("w{n}"));
            assert_eq!(
                code(&h.seat(A, &b)),
                your_words,
                "reason: not_yours_taken {post}"
            );
        }
        let not_in = quoted(&p, POINT_DECIDED, "q_p1", "付款要串支付寶", "k1");
        assert_eq!(
            code(&h.seat(A, &not_in)),
            your_words,
            "reason: words_not_there_taken"
        );
        // a whole sentence of three characters: refused as short, not as a piece (afb95 r1 L1)
        h.post("q_p3", THREAD, By::Person, "做搜尋。好");
        let short = quoted(&p, POINT_DECIDED, "q_p3", "做搜尋", "k2");
        assert_eq!(
            code(&h.seat(A, &short)),
            your_words,
            "reason: three_characters_taken"
        );
        let v = ok(h.seat(A, &quoted(&p, POINT_DECIDED, "q_p1", "付款要串綠界", "k3")));
        assert_eq!(v["point"]["quote"], "付款要串綠界");
        assert_eq!(v["point"]["rev"], 1);
        assert_eq!(v["point"]["who"], "seat:seat_a1");
    }

    // DDR6 (4.1.2, aeb5c r1 L2) a quoted sentence that ends with a question mark is not a decision
    #[test]
    fn a_question_is_not_a_decision() {
        let h = here();
        let p = h.talk(&[A]);
        h.post("q_p1", THREAD, By::Person, SAID);
        h.post("q_p2", THREAD, By::Person, "這個要做。好");
        let asked = quoted(&p, POINT_DECIDED, "q_p1", "這個要做嗎", "k1");
        let got = code(&h.seat(A, &asked));
        assert_eq!(
            got,
            (StatusCode::BAD_REQUEST, "question_not_decision".to_owned())
        );
        // the same words still go in as not settled
        ok(h.seat(A, &quoted(&p, POINT_OPEN, "q_p1", "這個要做嗎", "k2")));
        ok(h.seat(A, &quoted(&p, POINT_DECIDED, "q_p2", "這個要做", "k3")));
        let asks = |b: &str, q: &str| quote_at(b, q).is_some_and(|at| quote_is_question(b, at, q));
        assert!(asks("要做嗎？", "要做嗎") && !asks("要做嗎", "要做嗎"));
        assert!(!asks("要做。好嗎?", "要做"));
        assert!(asks("好。要做嗎?", "要做嗎"));
    }

    // DDR7 (4.1.2, aeb5c r1 M1) the same post and quote settled twice: 409 with the first point
    #[test]
    fn the_same_post_and_quote_is_one_point() {
        let h = here();
        let p = h.talk(&[A]);
        h.post("q_p1", THREAD, By::Person, SAID);
        let v = ok(h.seat(A, &quoted(&p, POINT_DECIDED, "q_p1", "付款要串綠界", "k1")));
        let first = text(&v["point"]["id"]);
        let again = h.seat(A, &quoted(&p, POINT_DECIDED, "q_p1", "付款要串綠界", "k2"));
        assert_eq!(
            code(&again),
            (StatusCode::CONFLICT, "already_point".to_owned())
        );
        assert_eq!(again.expect("answer").1["point"], first.as_str());
        assert_eq!(h.db.points(&p).expect("points").len(), 1);
    }

    // DDR8 (4.1.2, 第 5 節) an AI's idea is open or not this version; the page agrees to it at
    // its rev (a new rev by the page, still the AI's idea); the old rev stays
    #[test]
    fn an_ai_idea_is_never_decided_but_the_page_agrees_at_its_rev() {
        let h = here();
        let p = h.talk(&[A]);
        let decided = plain(&p, POINT_DECIDED, SOURCE_AI, "用綠界。", "k1");
        let got = code(&h.seat(A, &decided));
        assert_eq!(
            got,
            (StatusCode::BAD_REQUEST, "ai_suggest_not_decided".to_owned())
        );
        assert_eq!(code(&h.page(&decided)).1, "ai_suggest_not_decided");
        let v = ok(h.seat(A, &plain(&p, POINT_OPEN, SOURCE_AI, "用綠界。", "k2")));
        let id = text(&v["point"]["id"]);
        let mut agree = plain(&p, POINT_DECIDED, SOURCE_AI, "用綠界。", "k3");
        agree["id"] = json!(id);
        agree["rev"] = json!(2);
        let stale = h.page(&agree);
        assert_eq!(
            code(&stale),
            (StatusCode::CONFLICT, "revision_mismatch".to_owned())
        );
        agree["rev"] = json!(1);
        agree["idem_key"] = json!("k4");
        let v = ok(h.page(&agree));
        assert_eq!(v["point"]["rev"], 2);
        assert_eq!(v["point"]["who"], PERSON);
        assert_eq!(v["point"]["source"], SOURCE_AI);
        let revs = h.db.point_revs(&id).expect("revs");
        assert_eq!(revs.len(), 2, "reason: old_rev_gone");
        assert_eq!(
            (revs[0].state.as_str(), revs[0].who.as_str()),
            (POINT_OPEN, "seat:seat_a1")
        );
        assert_eq!(view(&h, &p)["points"][0]["earlier"][0]["rev"], 1);
        // the page's 同意 is for an AI's idea only
        let mine = ok(h.page(&plain(
            &p,
            POINT_OPEN,
            SOURCE_HUMAN_PAGE,
            "我自己寫的。",
            "k5",
        )));
        let mut not_ai = plain(&p, POINT_DECIDED, SOURCE_AI, "我自己寫的。", "k6");
        not_ai["id"] = mine["point"]["id"].clone();
        not_ai["rev"] = json!(1);
        assert_eq!(code(&h.page(&not_ai)).1, "not_an_ai_point");
        // aeb5c 4.1 r1 L1: in the draft the agreed idea is said by the AI and agreed, no words
        ok(h.page(&make(&p, "m1")));
        let drafts = view(&h, &p)["drafts"].clone();
        let rows = drafts[0]["rows"].as_array().expect("rows").clone();
        let agreed = rows
            .iter()
            .find(|r| r["point"] == id.as_str())
            .expect("reason: agreed_row_missing");
        assert_eq!(agreed["said_by"], "ai_agreed", "reason: agreed_said_by");
        assert!(agreed["quote"].is_null(), "reason: agreed_row_with_words");
    }

    // DDR9 (4.1.2, aeb5c r2 L2) the page writes its own row, settled with no quote, said by 你; a
    // seat sending the page's row is 403
    #[test]
    fn the_page_writes_its_own_row_and_a_seat_does_not() {
        let h = here();
        let p = h.talk(&[A]);
        let mine = plain(&p, POINT_DECIDED, SOURCE_HUMAN_PAGE, "首頁要有搜尋。", "k1");
        let got = code(&h.seat(A, &mine));
        assert_eq!(
            got,
            (StatusCode::FORBIDDEN, "human_page_is_the_page".to_owned())
        );
        ok(h.page(&mine));
        let d = ok(h.page(&make(&p, "m1")));
        let row = &view(&h, &p)["drafts"][0]["rows"][0];
        assert_eq!(row["said_by"], "you");
        assert_eq!(row["quote"], "首頁要有搜尋。");
        assert_eq!(made(&d).0, 1);
        // seat_input: a user folder page and a carried pairing are 403 before this arm
        let src = include_str!("seat_input.rs").replace("\r\n", "\n");
        let at = src
            .find("            crate::dev_flow_talk::TALK_OPEN")
            .expect("reason: arm_moved");
        let end = src[at..].find("\n        }\n").expect("reason: arm_end");
        let arm = &src[at..at + end];
        let gate = arm
            .find("held_as_user_page(&page).await || page.carried;")
            .expect("reason: user_page_acts");
        let call = arm
            .find("crate::dev_flow_talk::page_act(")
            .expect("reason: arm_does_not_act");
        assert!(gate < call, "reason: acted_before_the_gate");
        assert!(arm.contains("StatusCode::FORBIDDEN"));
    }

    // DDR10 (4.1.2, 18992 r1 M2) the page names another collector, a member of the thread now
    // only; the new one puts, the old one is 403
    #[test]
    fn the_collector_is_changed_by_the_page_to_a_member_only() {
        let h = here();
        let p = h.talk(&[A, B]);
        let to_c = json!({ "type": COLLECTOR_SET, "project": p, "seat": C, "idem_key": "c1" });
        let got = code(&h.page(&to_c));
        assert_eq!(
            got,
            (StatusCode::BAD_REQUEST, "collector_not_member".to_owned())
        );
        let to_b = json!({ "type": COLLECTOR_SET, "project": p, "seat": B, "idem_key": "c2" });
        assert_eq!(ok(h.page(&to_b))["talk"]["collector"], "seat:seat_b1");
        ok(h.seat(B, &plain(&p, POINT_OPEN, SOURCE_AI, "加一頁說明。", "k1")));
        let old = h.seat(A, &plain(&p, POINT_OPEN, SOURCE_AI, "再加一頁。", "k2"));
        assert_eq!(
            code(&old),
            (StatusCode::FORBIDDEN, "not_collector".to_owned())
        );
        let t = h.db.talk(&p).expect("talk").expect("row");
        assert_eq!(t.thread_id, THREAD, "reason: thread_changed");
        // let in by the person in the same press, one that is not in it collects (a talk's AIs may
        // all be gone); one put away is not let in
        let join = |seat: &str, k: &str| json!({ "type": COLLECTOR_SET, "project": p, "seat": seat, "join": true, "idem_key": k });
        let gone = code(&h.page(&join("seat_never", "c3")));
        assert_eq!(gone, (StatusCode::CONFLICT, "seat_not_open".to_owned()));
        crate::dev_flow_api::tests::seat_in(&h.store, C);
        assert_eq!(
            ok(h.page(&join(C, "c4")))["talk"]["collector"],
            "seat:seat_c1"
        );
        ok(h.seat(C, &plain(&p, POINT_OPEN, SOURCE_AI, "再補一點。", "k3")));
        let all = h.msgs.thread_members(THREAD).expect("members");
        let mine = all.iter().filter(|m| m.member == "seat:seat_c1");
        assert_eq!(mine.count(), 1, "reason: not_let_in_or_twice");
        assert_eq!(all.len(), 3, "reason: the_others_put_out");
    }

    // DDR25 a seat with no tool of the flow, or of a mode that has none, is not said to collect
    // and is not named; one that is named is told the project's id once, and told again when it
    // is named again
    // DTK (Andy's walk, 2026-12-23) a seat called in the talk is told there that it collects, with
    // the project and the act; another member, one that collects no more and a talk opened for the
    // person to write the points are told nothing of it
    #[test]
    fn who_collects_is_told_so_in_every_call_there() {
        let h = here();
        let p = h.talk(&[A, B]);
        let said = |seat: &str| called_to_collect(&h.db, &h.msgs, THREAD, seat).expect("read");
        assert_eq!(said(A), None, "reason: told_though_nobody_asked_it");
        h.intro("m_i1", A);
        let words = said(A).expect("reason: collector_not_told");
        assert!(words.contains(&p) && words.contains("do=point"), "{words}");
        assert!(
            !words.contains("dev_flow_point_put"),
            "reason: no_such_tool"
        );
        assert_eq!(said(B), None, "reason: another_told_it_collects");
        let to_b = json!({ "type": COLLECTOR_SET, "project": p, "seat": B, "idem_key": "c1" });
        ok(h.page(&to_b));
        assert_eq!(said(A), None, "reason: the_one_before_still_told");
    }

    #[test]
    fn a_collector_can_collect_and_is_told_the_project() {
        let h = here();
        h.opened(A, "claude", "work");
        h.opened(B, "grok", "work");
        h.opened(C, "claude", "safe");
        let p = h.talk(&[A, B, C, "seat_d1"]);
        assert_eq!(view(&h, &p)["can_collect"], json!([A]), "reason: who_can");
        let to = |seat: &str, key: &str, lang: &str| {
            json!({ "type": COLLECTOR_SET, "project": p, "seat": seat, "lang": lang,
                "idem_key": key })
        };
        let name = |body: &Value| {
            let mut tell = None;
            let fresh = h.fresh(TalkAct::CollectorSet);
            let said = collector_answer(&h.cx(true), PAGE, body, fresh, &mut tell);
            (code(&said), tell)
        };
        let no = (
            StatusCode::BAD_REQUEST,
            "collector_cannot_collect".to_owned(),
        );
        for s in [B, C] {
            let got = name(&to(s, s, "en"));
            assert_eq!(got, (no.clone(), None), "reason: cannot_and_named {s}");
        }
        // nor does a talk open with one that cannot, unless the person puts the points
        let mut open = open_body("dfp_none", &[B, A], "t1");
        let p2 = h.other_project();
        open["project"] = json!(p2);
        let Start::Said(said) = talk_start(&h.cx(true), PAGE, &open, AT) else {
            panic!("reason: opened_with_nobody_to_collect");
        };
        assert_eq!(code(&said), no);
        let Ok((_, v)) = said else {
            panic!("reason: no_answer");
        };
        assert_eq!(v["can_collect"], json!([A]), "reason: nobody_to_choose");
        open["no_collector"] = json!(true);
        open["idem_key"] = json!("t2");
        let by_hand = match talk_start(&h.cx(true), PAGE, &open, AT) {
            Start::Open(o) => o.by_hand,
            Start::Said(_) => false,
        };
        assert!(by_hand, "reason: the_person_may_not_collect");
        // a seat with nothing written of it is not said to be unable
        assert_eq!(name(&to("seat_d1", "d", "en")).0 .0, StatusCode::OK);
        let (_, told) = name(&to(A, "a1", "ja"));
        let want = Intro {
            thread_id: THREAD.to_owned(),
            seat: A.to_owned(),
            text: intro_for("ja", &p),
            letter: None,
        };
        let letter = told.as_ref().and_then(|i| i.letter.clone());
        let bare = told.map(|i| Intro { letter: None, ..i });
        assert_eq!(bare, Some(want), "reason: collector_not_told");
        // the words in the thread call nobody: a letter does, once a naming, by what its tools take
        let (sent, words) = letter.expect("reason: nobody_calls_it");
        assert!(sent.starts_with(COLLECT_KEY_PREFIX));
        for w in [
            p.as_str(),
            THREAD,
            "thread_view",
            "do=talk_read",
            "do=point",
        ] {
            assert!(words.contains(w), "reason: not_told {w}");
        }
        assert_eq!(name(&to(A, "a1", "ja")).1, None, "reason: told_twice");
        let again = name(&to(A, "a2", "ja")).1;
        let again = again.and_then(|i| i.letter).map(|l| l.0);
        assert!(
            again.is_some_and(|k| k != sent),
            "reason: named_again_not_told"
        );
        let odd = name(&to(A, "a3", "fr"));
        assert_eq!(odd, ((StatusCode::BAD_REQUEST, "lang".to_owned()), None));
        // the plugin off: nobody is named, and nobody is told
        let mut tell = None;
        let fresh = h.fresh(TalkAct::CollectorSet);
        let off = collector_answer(&h.cx(false), PAGE, &to(A, "a4", "ja"), fresh, &mut tell);
        assert_eq!(code(&off).1, "plugin_off");
        assert_eq!(tell, None, "reason: told_with_the_plugin_off");
        // it is the built-in page's alone
        let r = Reader::Page { words: false };
        let v = ok(view_answer(&h.cx(true), &r, &p));
        assert!(v.get("can_collect").is_none(), "reason: said_to_another");
        // both ways to a collector post them
        let src = include_str!("dev_flow_talk.rs");
        let posts = src.matches("post_intro(&st, &i)").count();
        assert_eq!(posts, 2 + 1, "reason: words_not_posted");
    }

    // DDR11 (4.1.2, 18992 r1 M2) the person's words in points and drafts go as the thread's own:
    // the built-in page and a member read them, a seat out of the thread and a user folder page
    // get their length and hash
    #[test]
    fn a_non_member_reads_lengths_and_hashes_only() {
        let h = here();
        let p = h.talk(&[A]);
        h.post("q_p1", THREAD, By::Person, SAID);
        ok(h.seat(A, &quoted(&p, POINT_DECIDED, "q_p1", "付款要串綠界", "k1")));
        ok(h.page(&make(&p, "m1")));
        let as_seat = |s: &str| {
            let b = json!({ "type": TALK_VIEW, "project": p });
            ok(h.seat(s, &b))
        };
        let member = as_seat(A);
        assert_eq!(member["points"][0]["quote"], "付款要串綠界");
        assert_eq!(member["drafts"][0]["rows"][0]["quote"], "付款要串綠界");
        let outside = as_seat(C);
        let row = &outside["drafts"][0]["rows"][0];
        let point = &outside["points"][0];
        for v in [&point["quote"], &point["text"], &row["quote"], &row["item"]] {
            let hashed = v["sha256"].is_string() && v["len"].is_u64();
            assert!(hashed, "reason: words_to_a_non_member {v}");
        }
        assert_eq!(
            outside["points"][0]["quote"]["sha256"],
            sha256_hex("付款要串綠界")
        );
        let user = ok(view_answer(&h.cx(true), &Reader::Page { words: false }, &p));
        assert!(
            user["points"][0]["quote"]["sha256"].is_string(),
            "reason: words_to_a_user_page"
        );
        assert_eq!(view(&h, &p)["points"][0]["quote"], "付款要串綠界");
        // a dgrs member reads the owner's post only with this machine's switch on
        let dgrs = SeatIs {
            id: A.to_owned(),
            dgrs: true,
        };
        let off = ok(view_answer(&h.cx(true), &Reader::Seat(dgrs.clone()), &p));
        assert!(
            off["points"][0]["quote"]["sha256"].is_string(),
            "reason: dgrs_reads_switch_off"
        );
        let mut on = h.cx(true);
        on.dgrs_on = true;
        let on = ok(view_answer(&on, &Reader::Seat(dgrs), &p));
        assert_eq!(on["points"][0]["quote"], "付款要串綠界");
    }

    // DDR12 (4.1.3, aeb5c r1 M2) a draft is the points' last revs but those not this version:
    // 內容 is the AI's writing, 你的原話 the quote word for word, 誰說的 「你」 only with it
    #[test]
    fn a_draft_is_made_from_the_points_and_says_who_said_it() {
        let h = here();
        let p = h.talk(&[A]);
        h.post("q_p1", THREAD, By::Person, SAID);
        ok(h.seat(A, &quoted(&p, POINT_DECIDED, "q_p1", "付款要串綠界", "k1")));
        ok(h.seat(
            A,
            &plain(
                &p,
                POINT_OPEN,
                SOURCE_AI,
                "用綠界的測試帳號。先試小額",
                "k2",
            ),
        ));
        ok(h.seat(A, &plain(&p, POINT_NOT_THIS, SOURCE_AI, "做退款。", "k3")));
        let v = ok(h.page(&make(&p, "m1")));
        let (version, sha) = made(&v);
        let d =
            h.db.draft(&p, version)
                .expect("read")
                .expect("reason: no_draft");
        assert_eq!(d.sha256, sha);
        assert_eq!(sha256_hex(&d.rows_json), sha, "reason: hash_not_of_rows");
        let rows: Vec<Value> = serde_json::from_str(&d.rows_json).expect("rows");
        assert_eq!(rows.len(), 2, "reason: not_this_version_in_draft");
        assert_eq!(rows[0]["said_by"], "you");
        assert_eq!(rows[0]["quote"], "付款要串綠界");
        assert_eq!(rows[0]["text"], "付款要串綠界 (as the AI writes it)");
        assert_eq!(rows[1]["said_by"], "ai");
        assert_eq!(rows[1]["item"], "用綠界的測試帳號。");
        assert!(rows[1]["quote"].is_null(), "reason: ai_row_with_words");
        assert_eq!(v["draft"]["open_left"], 1);
        assert_eq!(first_sentence("一件事!二"), "一件事!");
        // a dot inside a word ends nothing
        for (whole, first) in [
            ("做 add.mjs 和 3.5 版. 再測", "做 add.mjs 和 3.5 版."),
            ("Keep add.mjs. Then test", "Keep add.mjs."),
            ("v1.2。第二句", "v1.2。"),
            ("add.mjs", "add.mjs"),
            ("done.", "done."),
        ] {
            assert_eq!(first_sentence(whole), first, "reason: cut_in_a_word");
        }
    }

    fn approved_confirm(h: &Here, body: &Value) -> Value {
        let got = h.page(body);
        let ticket = match &got {
            Ok((StatusCode::ACCEPTED, v)) => text(&v["ticket"]),
            other => panic!("reason: not_asked {:?}", code(other)),
        };
        ok(h.page(&with_ticket(body, &ticket)))
    }

    // DDR13 (4.1.3) confirmed, a draft is locked once; a point changed after it leaves it as it
    // was; the next make is the next version and an older one is not the one confirmed; all of
    // it there after a reopen
    #[test]
    fn a_confirmed_draft_is_locked_once_and_a_new_make_is_the_next_version() {
        let h = here();
        let p = h.talk(&[A]);
        let v = ok(h.seat(A, &plain(&p, POINT_OPEN, SOURCE_AI, "用綠界。", "k1")));
        let id = text(&v["point"]["id"]);
        let (v1, sha1) = made(&ok(h.page(&make(&p, "m1"))));
        let locked = approved_confirm(&h, &confirm(&p, v1, &sha1, "f1"));
        assert!(
            locked["draft"]["locked_at"].is_string(),
            "reason: not_locked"
        );
        let again = h.page(&confirm(&p, v1, &sha1, "f2"));
        assert_eq!(
            code(&again),
            (StatusCode::CONFLICT, "draft_locked".to_owned())
        );
        let before = h.db.draft(&p, v1).expect("read").expect("v1");
        let mut change = plain(&p, POINT_NOT_THIS, SOURCE_AI, "不用綠界。", "k2");
        change["id"] = json!(id);
        change["rev"] = json!(1);
        ok(h.seat(A, &change));
        let after = h.db.draft(&p, v1).expect("read").expect("v1");
        assert_eq!(after, before, "reason: locked_changed");
        let (v2, sha2) = made(&ok(h.page(&make(&p, "m2"))));
        let (v3, sha3) = made(&ok(h.page(&make(&p, "m3"))));
        assert_eq!((v2, v3), (2, 3));
        let old = h.page(&confirm(&p, v2, &sha2, "f3"));
        let changed = (StatusCode::CONFLICT, "draft_changed".to_owned());
        assert_eq!(code(&old), changed, "reason: older_confirmed");
        // v2 and v3 are made of the same points, so one hash: v1's is another draft's
        assert_ne!(sha1, sha3);
        let wrong = h.page(&confirm(&p, v3, &sha1, "f4"));
        assert_eq!(code(&wrong), changed, "reason: other_hash_confirmed");
        assert!(h
            .db
            .draft(&p, v2)
            .expect("read")
            .expect("v2")
            .lock
            .is_none());
        // reopened, every version is there as it was
        let path = h.db.path().to_owned();
        let all = h.db.drafts(&p).expect("drafts");
        drop(h.db);
        let db = crate::dev_flow::open_at(&path).expect("reopen");
        assert_eq!(db.drafts(&p).expect("drafts"), all, "reason: drafts_lost");
        assert_eq!(db.drafts(&p).expect("drafts")[0], before);
    }

    // DDR14 (4.1.3, R24, aeb5c r1 L3) 確認草稿 asks the owner's window, which says how many are
    // not settled; no window, nothing is locked
    #[test]
    fn the_confirm_asks_the_window_and_says_how_many_are_not_settled() {
        let h = here();
        let p = h.talk(&[A]);
        ok(h.seat(A, &plain(&p, POINT_OPEN, SOURCE_AI, "用綠界。", "k1")));
        ok(h.seat(A, &plain(&p, POINT_OPEN, SOURCE_AI, "加發票。", "k2")));
        let (v1, sha1) = made(&ok(h.page(&make(&p, "m1"))));
        let body = confirm(&p, v1, &sha1, "f1");
        let got = h.page(&body);
        let v = match got {
            Ok((StatusCode::ACCEPTED, v)) => v,
            other => panic!("reason: not_asked {:?}", code(&other)),
        };
        assert_eq!(v["open_left"], 2);
        assert_eq!(v["sha8"], &sha1[..8]);
        let d = h.db.draft(&p, v1).expect("read").expect("v1");
        assert!(d.lock.is_none(), "reason: locked_before_the_owner");
        let shown = h.shown().join("\n");
        let says = shown.contains("還有 2 件沒定") && shown.contains(&sha1[..8]);
        assert!(says, "reason: window_words {shown}");
        assert!(confirm_object("名", &sha1, 0).starts_with(CONFIRM_WORDS));
        // no window on this machine: 403, nothing locked
        let mut cx = h.cx(true);
        cx.window = &NoWindow;
        let body = confirm(&p, v1, &sha1, "f2");
        let fresh = h.fresh(TalkAct::DraftConfirm);
        let none = page_answer(TalkAct::DraftConfirm, &cx, PAGE, BY, &body, fresh);
        assert_eq!(
            code(&none),
            (
                StatusCode::FORBIDDEN,
                crate::owner_ok::UNAVAILABLE.to_owned()
            )
        );
        assert!(h
            .db
            .draft(&p, v1)
            .expect("read")
            .expect("v1")
            .lock
            .is_none());
        assert!(crate::owner_ok::WIRED.contains(&OP_DRAFT_CONFIRM));
    }

    // DDR15 (4.1.3, afb95 L1's table) a seat's token never opens the talk, names the collector,
    // makes or confirms a draft
    #[test]
    fn a_seat_never_opens_names_makes_or_confirms() {
        let h = here();
        let p = h.talk(&[A]);
        let page_only = [
            open_body(&p, &[A], "s1"),
            json!({ "type": COLLECTOR_SET, "project": p, "seat": A, "idem_key": "s2" }),
            make(&p, "s3"),
            confirm(&p, 1, &"0".repeat(64), "s4"),
        ];
        for b in &page_only {
            assert_eq!(
                code(&h.seat(A, b)),
                (StatusCode::FORBIDDEN, "page_only".to_owned()),
                "{b}"
            );
        }
        for act in TalkAct::ALL {
            let seat = matches!(act, TalkAct::PointPut | TalkAct::TalkView);
            let want = if seat {
                WhoMay::PageAndSeat
            } else {
                WhoMay::PageOnly
            };
            assert_eq!(who_may(act), want, "reason: who_may {}", act.name());
        }
        assert!(h.db.drafts(&p).expect("drafts").is_empty() && h.shown().is_empty());
    }

    // DDR16 (4.1, R29) a key no act takes is 400 unknown_field; each act and field the doc lists
    // is one these take
    #[test]
    fn a_key_no_act_takes_is_refused_and_the_doc_lists_what_is_taken() {
        let h = here();
        let p = h.talk(&[A]);
        let mut extra = plain(&p, POINT_OPEN, SOURCE_AI, "多一個鍵。", "u1");
        extra["seat_id"] = json!(A);
        assert_eq!(
            code(&h.seat(A, &extra)),
            (StatusCode::BAD_REQUEST, "unknown_field".to_owned())
        );
        let mut skip = make(&p, "u2");
        skip["skip_window"] = json!(true);
        assert_eq!(code(&h.page(&skip)).1, "unknown_field");
        let doc = include_str!("../docs/dev-flow-api.md");
        let mut fields = 0;
        for span in doc.split('`').skip(1).step_by(2) {
            let Some(f) = span.strip_prefix("talk_field ") else {
                continue;
            };
            let (a, name) = f.split_once('.').expect("reason: field_not_act_dot_name");
            let act = TalkAct::ALL.into_iter().find(|x| x.name() == a);
            let act = act.unwrap_or_else(|| panic!("reason: doc_field_of_no_act {f}"));
            assert!(takes(act, name), "reason: doc_field_missing {f}");
            fields += 1;
        }
        assert!(fields >= 20, "reason: doc_not_read {fields}");
        for act in TalkAct::ALL {
            let span = format!("`act {}`", act.name());
            assert!(
                doc.contains(&span),
                "reason: doc_act_missing {}",
                act.name()
            );
            assert!(crate::dev_flow_api::ACTS.contains(&act.name()));
            assert!(crate::seat_input::PAGE_ACTS.contains(&act.name()));
        }
        assert!(!takes(TalkAct::DraftConfirm, "skip_window"));
    }

    /// Whether `act` takes the key `field` (its value aside): not refused as unknown.
    fn takes(act: TalkAct, field: &str) -> bool {
        let mut body = json!({ "type": act.name() });
        body[field] = Value::Null;
        let known = |r: Result<(), Refused>| !matches!(r, Err(e) if e.code == "unknown_field");
        match act {
            TalkAct::TalkOpen => known(parse::<TalkOpenBody>(&body, OPEN_TAKES).map(drop)),
            TalkAct::CollectorSet => {
                known(parse::<CollectorBody>(&body, COLLECTOR_TAKES).map(drop))
            }
            TalkAct::PointPut => known(parse::<PointBody>(&body, POINT_TAKES).map(drop)),
            TalkAct::TalkView => known(parse::<ViewBody>(&body, VIEW_TAKES).map(drop)),
            TalkAct::DraftMake => known(parse::<MakeBody>(&body, MAKE_TAKES).map(drop)),
            TalkAct::DraftConfirm => known(parse::<ConfirmBody>(&body, CONFIRM_TAKES).map(drop)),
        }
    }

    // DDR17 (4.1.3, R32) a draft's two events carry ids, its version and hash only: no word of
    // the talk
    #[test]
    fn the_draft_events_carry_ids_version_and_hash_only() {
        let h = here();
        let p = h.talk(&[A]);
        h.post("q_p1", THREAD, By::Person, SAID);
        ok(h.seat(A, &quoted(&p, POINT_DECIDED, "q_p1", "付款要串綠界", "k1")));
        let (v1, sha1) = made(&ok(h.page(&make(&p, "m1"))));
        approved_confirm(&h, &confirm(&p, v1, &sha1, "f1"));
        let agg = crate::dev_flow::aggregate_of(&p);
        let events = h.store.events_of(&agg, 0, 50).expect("events");
        let mine: Vec<_> = events
            .iter()
            .filter(|e| e.event_type == DRAFT_MADE || e.event_type == DRAFT_LOCKED)
            .collect();
        assert_eq!(mine.len(), 2, "reason: events_missing");
        for e in mine {
            let o = e.payload.as_object().expect("object");
            let keys: Vec<&str> = o.keys().map(String::as_str).collect();
            let want = ["at", "draft_id", "project_id", "sha256", "version"];
            assert_eq!(keys, want, "reason: payload_keys");
            let all = e.payload.to_string();
            assert!(
                !all.contains("綠界") && !all.contains(PROJECT_NAME),
                "reason: words_in_event"
            );
            assert_eq!(e.payload["sha256"], sha1.as_str());
        }
        assert!(
            h.db.unjournaled().expect("rows").is_empty(),
            "reason: row_not_marked"
        );
    }

    // DDR18 (4.1.1, R2, R15) the talk page reads on events only, one stream (dev-flow.js's), and
    // puts the person's words in with textContent only
    #[test]
    fn the_talk_page_listens_to_events_and_never_polls() {
        let js = include_str!("../../../apps/web/dist/dev-flow-talk.js");
        for poll in [
            "setInterval",
            "/api/v1/events/stream",
            "EventSource",
            "innerHTML",
        ] {
            assert!(!js.contains(poll), "reason: talk_page_{poll}");
        }
        assert!(js.contains("'thread.posted'") && js.contains("'dev_flow.draft.made'"));
        let flow = include_str!("../../../apps/web/dist/dev-flow.js");
        assert!(
            flow.contains("new CustomEvent('dfw:event'"),
            "reason: stream_not_shared"
        );
        let html = include_str!("../../../apps/web/dist/dev-flow.html");
        assert!(
            html.contains("dev-flow-talk.js"),
            "reason: talk_page_not_loaded"
        );
    }

    // DDR19 (4.1.2, 18992 r1 M2) a dgrs collector quotes only a post a dgrs seat reads: the
    // owner's post with this machine's switch off is 403 not_collector, nothing written; on, taken
    #[test]
    fn a_dgrs_collector_quotes_only_a_post_it_reads() {
        let h = here();
        let p = h.talk(&[A]);
        h.post("q_p1", THREAD, By::Person, SAID);
        let dgrs = SeatIs {
            id: A.to_owned(),
            dgrs: true,
        };
        let b = quoted(&p, POINT_DECIDED, "q_p1", "付款要串綠界", "k1");
        let off = seat_answer(&h.cx(true), &dgrs, &b, h.fresh(TalkAct::PointPut));
        let forbidden = (StatusCode::FORBIDDEN, "not_collector".to_owned());
        assert_eq!(code(&off), forbidden, "reason: unread_post_quoted");
        assert!(
            h.db.points(&p).expect("points").is_empty(),
            "reason: point_written"
        );
        let mut on = h.cx(true);
        on.dgrs_on = true;
        let b = quoted(&p, POINT_DECIDED, "q_p1", "付款要串綠界", "k2");
        let v = ok(seat_answer(&on, &dgrs, &b, h.fresh(TalkAct::PointPut)));
        assert_eq!(v["point"]["quote"], "付款要串綠界");
    }

    // DDR20 (4.1.2, afb95 r1 M1) a row the person wrote last (the page's own, or an AI's idea the
    // person agreed to) is the person's: the collector neither changes its words nor drops it;
    // its own rows it still changes
    #[test]
    fn a_seat_never_changes_a_row_the_person_wrote() {
        let h = here();
        let p = h.talk(&[A]);
        let person_row = (StatusCode::FORBIDDEN, "person_row_is_the_page".to_owned());
        let page_row = plain(&p, POINT_DECIDED, SOURCE_HUMAN_PAGE, "首頁要有搜尋。", "k1");
        let mine_id = text(&ok(h.page(&page_row))["point"]["id"]);
        let mut words = plain(&p, POINT_OPEN, SOURCE_AI, "首頁不用搜尋。", "k2");
        words["id"] = json!(mine_id);
        words["rev"] = json!(1);
        assert_eq!(
            code(&h.seat(A, &words)),
            person_row,
            "reason: person_row_rewritten"
        );
        let v = ok(h.seat(A, &plain(&p, POINT_OPEN, SOURCE_AI, "用綠界。", "k3")));
        let ai_id = text(&v["point"]["id"]);
        let mut agree = plain(&p, POINT_DECIDED, SOURCE_AI, "用綠界。", "k4");
        agree["id"] = json!(ai_id);
        agree["rev"] = json!(1);
        ok(h.page(&agree));
        for (id, rev, key) in [(&mine_id, 1, "k5"), (&ai_id, 2, "k6")] {
            let mut gone = plain(&p, POINT_NOT_THIS, SOURCE_AI, "這一版不做。", key);
            gone["id"] = json!(id);
            gone["rev"] = json!(rev);
            assert_eq!(
                code(&h.seat(A, &gone)),
                person_row,
                "reason: person_row_dropped {id}"
            );
        }
        assert_eq!(h.db.point_revs(&mine_id).expect("revs").len(), 1);
        assert_eq!(h.db.point_revs(&ai_id).expect("revs").len(), 2);
        // the collector's own row: its next rev, words and state both
        let own = ok(h.seat(A, &plain(&p, POINT_OPEN, SOURCE_AI, "加發票。", "k7")));
        let mut next = plain(&p, POINT_NOT_THIS, SOURCE_AI, "加發票，下一版。", "k8");
        next["id"] = own["point"]["id"].clone();
        next["rev"] = json!(1);
        assert_eq!(
            ok(h.seat(A, &next))["point"]["rev"],
            2,
            "reason: own_row_refused"
        );
    }

    // DDR21 (4.1.2, afb95 r1 L1 N1, aeb5c r2 L1) a quote is whole sentences or clauses: a piece
    // that turns 「不要用 Redis。」 into 「要用 Redis」 is 400, so is a list's later item; the whole
    // sentence is taken; words that stand twice are read where the quote stands on the marks
    #[test]
    fn a_quote_is_whole_sentences_not_a_piece() {
        let h = here();
        let p = h.talk(&[A]);
        h.post("q_p1", THREAD, By::Person, "不要用 Redis。用 Postgres 就好");
        let piece = quoted(&p, POINT_DECIDED, "q_p1", "要用 Redis", "k1");
        let cut = (StatusCode::BAD_REQUEST, "quote_cuts_a_sentence".to_owned());
        assert_eq!(code(&h.seat(A, &piece)), cut, "reason: piece_taken");
        assert!(h.db.points(&p).expect("points").is_empty());
        let whole = ok(h.seat(
            A,
            &quoted(&p, POINT_DECIDED, "q_p1", "不要用 Redis。", "k2"),
        ));
        assert_eq!(whole["point"]["quote"], "不要用 Redis。");
        // aeb5c r2 L1: a list's later item is no start: the 不做 before it would be dropped
        h.post(
            "q_p3",
            THREAD,
            By::Person,
            "這版不做退款功能、發票開立功能。",
        );
        let item = quoted(&p, POINT_DECIDED, "q_p3", "發票開立功能。", "k4");
        assert_eq!(code(&h.seat(A, &item)), cut, "reason: list_piece_taken");
        let twice = "要不要做全站搜尋?做全站搜尋。";
        h.post("q_p2", THREAD, By::Person, twice);
        let got = h.seat(A, &quoted(&p, POINT_DECIDED, "q_p2", "做全站搜尋", "k3"));
        assert_eq!(
            code(&got).0,
            StatusCode::OK,
            "reason: read_at_the_first_words"
        );
        assert_eq!(ok(got)["point"]["quote"], "做全站搜尋");
        assert_eq!(
            quote_at(twice, "做全站搜尋"),
            Some("要不要做全站搜尋?".len())
        );
        assert_eq!(quote_at("不要用 Redis。", "要用 Redis"), None);
    }

    // DDR22 (4.1.2, 18992 r1 L1) each write of a point, the collector's or the page's, is an
    // event with ids and its rev only, so the page reads it on the event and not before
    #[test]
    fn a_point_written_is_an_event_with_ids_and_rev_only() {
        let h = here();
        let p = h.talk(&[A]);
        h.post("q_p1", THREAD, By::Person, SAID);
        let v = ok(h.seat(A, &quoted(&p, POINT_DECIDED, "q_p1", "付款要串綠界", "k1")));
        let id = text(&v["point"]["id"]);
        let mut next = quoted(&p, POINT_OPEN, "q_p1", "付款要串綠界", "k2");
        next["id"] = json!(id);
        next["rev"] = json!(1);
        ok(h.seat(A, &next));
        ok(h.page(&plain(
            &p,
            POINT_OPEN,
            SOURCE_HUMAN_PAGE,
            "首頁要有搜尋。",
            "k3",
        )));
        let agg = crate::dev_flow::aggregate_of(&p);
        let events = h.store.events_of(&agg, 0, 50).expect("events");
        let puts: Vec<_> = events
            .iter()
            .filter(|e| e.event_type == aib_core::flowrec::event::POINT_PUT)
            .collect();
        assert_eq!(puts.len(), 3, "reason: point_event_missing");
        assert_eq!(puts[0].payload["point_id"], id.as_str());
        assert_eq!(puts[0].payload["rev"], 1);
        assert_eq!(puts[1].payload["rev"], 2);
        for e in puts {
            let o = e.payload.as_object().expect("object");
            let keys: Vec<&str> = o.keys().map(String::as_str).collect();
            assert_eq!(
                keys,
                ["at", "point_id", "project_id", "rev"],
                "reason: payload_keys"
            );
            let all = e.payload.to_string();
            assert!(
                !all.contains("綠界") && !all.contains("搜尋"),
                "reason: words_in_event"
            );
        }
        assert!(
            h.db.unjournaled().expect("rows").is_empty(),
            "reason: row_not_marked"
        );
        let js = include_str!("../../../apps/web/dist/dev-flow-talk.js");
        assert!(
            js.contains("'dev_flow.point.put'"),
            "reason: page_does_not_read_on_it"
        );
    }

    /// One talk open as `open_talk_now` runs it, with a stand-in thread library: the talk
    /// looked for, the thread opened (an await another send may run in), the talk written.
    async fn open_like(project: &str, talks: &Mutex<Vec<String>>, opened: &AtomicUsize) -> String {
        one_open_at_a_time(project, async {
            let there = talks.lock().expect("talks").first().cloned();
            if let Some(t) = there {
                return t;
            }
            tokio::task::yield_now().await;
            let t = format!("t_{}", opened.fetch_add(1, Ordering::SeqCst));
            talks.lock().expect("talks").push(t.clone());
            t
        })
        .await
    }

    // DDR23 (4.1.1, 18992 r1 L2) two opens of one project at once open one thread; the second
    // gets the first's; another project waits for nothing
    #[tokio::test]
    async fn two_opens_at_once_open_one_thread() {
        let (talks, opened) = (Mutex::new(Vec::new()), AtomicUsize::new(0));
        let (a, b) = tokio::join!(
            open_like("dfp_1", &talks, &opened),
            open_like("dfp_1", &talks, &opened)
        );
        assert_eq!(
            opened.load(Ordering::SeqCst),
            1,
            "reason: two_threads_opened"
        );
        assert_eq!(a, b, "reason: second_got_another_thread");
        let other = Mutex::new(Vec::new());
        open_like("dfp_2", &other, &opened).await;
        assert_eq!(opened.load(Ordering::SeqCst), 2);
        // the act goes through it: the check, the thread and the record inside
        let src = include_str!("dev_flow_talk.rs");
        let call = [
            "one_open_at_a_time(&project, ",
            "open_talk_now(st, page, key, body))",
        ]
        .concat();
        assert!(src.contains(&call), "reason: open_not_one_at_a_time");
    }

    // DDR24 (4.1.3, 18992 r1 N2) a draft whose rows do not read asks no window: 500
    // draft_unreadable, nothing locked (the window would have said 0 left)
    #[test]
    fn a_draft_that_does_not_read_asks_no_window() {
        let h = here();
        let p = h.talk(&[A]);
        let d = DraftRow {
            id: "dfd_bad".into(),
            project: p.clone(),
            version: 0,
            rows_json: String::new(),
            sha256: String::new(),
            made_at: AT.into(),
            lock: None,
        };
        let broken: DraftBuild = |_| ("[{".to_owned(), "a".repeat(64));
        let w = h.db.make_draft(
            d,
            key_of(PAGE, "m".into(), "m".into(), AT),
            broken,
            draft_done,
        );
        assert!(matches!(w.expect("made"), Put::New(_)));
        let got = h.page(&confirm(&p, 1, &"a".repeat(64), "f1"));
        let unread = (
            StatusCode::INTERNAL_SERVER_ERROR,
            "draft_unreadable".to_owned(),
        );
        assert_eq!(code(&got), unread, "reason: window_on_unread_rows");
        assert!(h.shown().is_empty(), "reason: window_shown");
        assert!(h.db.draft(&p, 1).expect("read").expect("v1").lock.is_none());
        assert_eq!(view(&h, &p)["drafts"][0]["open_left"], Value::Null);
    }
}
