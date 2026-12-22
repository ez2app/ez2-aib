//! Where each kind of [`crate::needs`] is read, each on its own, so that one that cannot be read
//! takes no other with it. Every function is blocking and writes nothing.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use aib_store::flow::{FlowDb, WAIT_COUNCIL};
use aib_store::{Store, StoredEvent};
use serde_json::{json, Value};

use super::{Got, Need, Read};
use crate::account_relay::{Book, LOGIN as REFUSED_LOGIN, PAYMENT};
use crate::api::AppState;

/// Every kind, for the page `by`.
pub fn all(st: &AppState, by: Option<&str>, now: i64) -> Read {
    let mut later = Vec::new();
    let (asks, merges) = asked(&st.store);
    let stopped = stopped_now(st, now);
    later.extend(stopped.later);
    let kinds = vec![
        (super::DECIDE, Got::Some(decides())),
        (super::ASK, asks),
        (super::MERGE, merges),
        (super::NEXT, Got::Some(nexts())),
        (super::PERSONA, Got::Some(personas(now))),
        (super::RAISE, raises(st)),
        (super::SITE, Got::Some(sites())),
        (
            super::COUNCIL,
            councils(switched(crate::dev_flow::PLUGIN), crate::dev_flow::opened()),
        ),
        (super::CONSENT, consents()),
        (super::OWNER, owners(by)),
        (super::NET, nets()),
        (super::QUOTA, stopped.quota),
        (super::BROKEN, stopped.broken),
        (super::LOGIN, stopped.login),
    ];
    Read { kinds, later }
}

/// The kinds a seat's own asking makes ([`super::ask_card::OWN`]), and no other.
pub fn own_asks(st: &AppState, now: i64) -> Read {
    let (asks, merges) = asked(&st.store);
    Read {
        kinds: vec![
            (super::DECIDE, Got::Some(decides())),
            (super::ASK, asks),
            (super::MERGE, merges),
            (super::NEXT, Got::Some(nexts())),
            (super::PERSONA, Got::Some(personas(now))),
            (super::RAISE, raises(st)),
            (super::CONSENT, consents()),
            (super::NET, nets()),
        ],
        later: Vec::new(),
    }
}

/// `page:<pair>`: how aibd names a page that asks the owner.
pub fn page_name(digest: &[u8; 32]) -> String {
    let hex: String = digest[..8].iter().map(|b| format!("{b:02x}")).collect();
    format!("page:{hex}")
}

fn unix(t: &str) -> Option<i64> {
    crate::revive::unix_of(t)
}

/// Whether the built-in plugin `name` is on; none: the switches cannot be read (which
/// [`crate::plugins_page::builtin_on`] takes for off).
fn switched(name: &str) -> Option<bool> {
    let home = crate::plugins_page::home_now()?;
    aib_plugin::read_switches(&aib_plugin::switches_file(&home)).ok()?;
    Some(crate::plugins_page::builtin_on(&home, name))
}

/// A seat of this aibd (a 1.x terminal seat's line is no question of now:
/// [`crate::slots::Card::origin`]).
fn ours(seat: &str) -> bool {
    seat.starts_with("seat_")
}

// ---- the seats' own lines ----

fn decides() -> Vec<Need> {
    let lines = crate::seat_now::board().all();
    let asks = lines.iter().filter(|(s, n)| ours(s) && n.state == "decide");
    asks.map(|(seat, n)| {
        let id = crate::slots::now_card_id(seat, &n.updated_at);
        let answer = json!({
            "how": "act",
            "act": crate::slots::ANSWER,
            "card_id": id,
            "seat_id": seat,
            "options": n.options,
        });
        Need {
            seats: vec![seat.clone()],
            since: unix(&n.updated_at),
            title: Some(n.item.clone()),
            why: n.why.clone(),
            ..Need::new(super::DECIDE, id, answer)
        }
    })
    .collect()
}

/// A step the seat left for when it handed the turn back, that aibd will not send it: it asks the
/// person for something, or the limit of steps in a row is reached.
fn nexts() -> Vec<Need> {
    let lines = crate::seat_now::board().all();
    let mut out = Vec::new();
    for (seat, n) in lines.iter().filter(|(s, _)| ours(s)) {
        let Some(next) = n.next.as_deref() else {
            continue;
        };
        // the states `seat_next_send` takes for "the seat goes on by itself"
        if matches!(n.state, "busy" | "decide") {
            continue;
        }
        let why = if crate::seat_next_send::needs_person(next) {
            "person"
        } else if crate::seat_next_send::auto_held(seat) {
            "held"
        } else {
            continue;
        };
        out.push(Need {
            seats: vec![seat.clone()],
            since: unix(&n.updated_at),
            title: Some(next.to_owned()),
            why: Some(why.to_owned()),
            ..Need::new(
                super::NEXT,
                format!("next:{seat}:{}", n.updated_at),
                json!({"how": "seat"}),
            )
        });
    }
    out
}

// ---- the events ----

/// The events an ask or a merge back is told by.
const ASKED: [&str; 5] = [
    crate::asks::EVENT,
    "decision.answered",
    "seat.merge_conflict",
    "seat.merge_settings",
    "seat.merged_back",
];
/// The most of them kept: with as many, an older one may be missing, and that is said.
const ASKED_MAX: u32 = 20_000;
const PAGE: u32 = 500;

/// [`ASKED`]'s events of one store up to `seq`.
struct Kept {
    seq: i64,
    events: Vec<StoredEvent>,
    /// There were more than [`ASKED_MAX`].
    cut: bool,
}

/// By the store's file. The slots look at the last 500 events of any type, so an ask no one
/// answered is off them after a busy hour; these are read whole once, then only what is new.
static KEPT: Mutex<Option<HashMap<PathBuf, Kept>>> = Mutex::new(None);

fn asked_events(store: &Store) -> aib_store::Result<(Vec<StoredEvent>, bool)> {
    let mut g = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let kept = g.get_or_insert_with(HashMap::new);
    let path = store.path().to_path_buf();
    let mut k = match kept.remove(&path) {
        Some(k) => k,
        None => {
            // the seq first: an event written in between is read again below, never missed
            let seq = store.latest_seq()?;
            let mut events = store.events_of_types(&ASKED, ASKED_MAX)?;
            let cut = events.len() >= ASKED_MAX as usize;
            events.retain(|e| e.global_seq <= seq);
            Kept { seq, events, cut }
        }
    };
    loop {
        let new = store.events_after(k.seq, PAGE)?;
        let n = new.len();
        for e in new {
            k.seq = e.global_seq;
            if ASKED.contains(&e.event_type.as_str()) {
                k.events.push(e);
            }
        }
        if n < PAGE as usize {
            break;
        }
    }
    let out = (k.events.clone(), k.cut);
    kept.insert(path, k);
    Ok(out)
}

/// The seat a merge back is of, by its code: `seat.merged_back` says the code alone, the two that
/// stopped the whole id.
fn merged_seat(e: &StoredEvent) -> Option<String> {
    let text = |k: &str| e.payload.get(k).and_then(Value::as_str);
    let whole = text("seat_id").map(crate::seats::seat_code);
    whole.or_else(|| text("seat").map(str::to_owned))
}

/// The asks and the stopped merges back, of seats not archived.
fn asked(store: &Store) -> (Got, Got) {
    let (events, cut) = match asked_events(store) {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!(error = %e, "needs: the asks not read");
            return (Got::Unread(Vec::new()), Got::Unread(Vec::new()));
        }
    };
    let mut gone: HashMap<String, bool> = HashMap::new();
    let mut here = |n: &Need| {
        n.seats.iter().all(|s| {
            let gone = gone
                .entry(s.clone())
                .or_insert_with(|| crate::dev_flow_steps::archived(store, s));
            !*gone
        })
    };
    let mut asks = asks_of(&events);
    asks.retain(&mut here);
    let mut merges = merges_of(&events);
    merges.retain(&mut here);
    if cut {
        return (Got::Unread(asks), Got::Unread(merges));
    }
    (Got::Some(asks), Got::Some(merges))
}

fn asks_of(events: &[StoredEvent]) -> Vec<Need> {
    let cards = crate::asks::cards(events).into_iter();
    cards
        .map(|c| {
            let open = c.open.unwrap_or(Value::Null);
            let two = if open["kind"] == crate::asks::KIND_PERSONS {
                crate::asks::ANSWERS_PERSONS
            } else {
                crate::asks::ANSWERS
            };
            let answer = json!({
                "how": "act",
                "act": crate::slots::ANSWER,
                "card_id": c.card_id,
                "answers": two.map(|(a, _)| a),
            });
            Need {
                seats: c.seat_id.into_iter().collect(),
                since: unix(&c.at),
                about: open,
                ..Need::new(super::ASK, c.card_id, answer)
            }
        })
        .collect()
}

/// The last merge back of each seat, while it is one that stopped for the person.
fn merges_of(events: &[StoredEvent]) -> Vec<Need> {
    let mut last: BTreeMap<String, &StoredEvent> = BTreeMap::new();
    for e in events {
        let of_merge = e.event_type.starts_with("seat.merge");
        if let Some(code) = merged_seat(e).filter(|_| of_merge) {
            last.insert(code, e);
        }
    }
    last.into_values()
        .filter_map(|e| {
            let why = match e.event_type.as_str() {
                "seat.merge_conflict" => "conflict",
                "seat.merge_settings" => "settings",
                // it went through
                _ => return None,
            };
            let seat = e.payload.get("seat_id")?.as_str()?.to_owned();
            Some(Need {
                seats: vec![seat],
                since: unix(&e.occurred_at),
                about: json!({"files": e.payload["files"].as_array().map_or(0, Vec::len)}),
                why: Some(why.to_owned()),
                ..Need::new(super::MERGE, e.event_id.clone(), json!({"how": "seat"}))
            })
        })
        .collect()
}

// ---- cards that are kept in memory or in the message library ----

fn personas(now: i64) -> Vec<Need> {
    let now = u64::try_from(now).unwrap_or(0);
    let all = crate::persona_propose::BOOK.waiting(now).into_iter();
    all.map(|p| Need {
        seats: vec![p.seat_id],
        since: i64::try_from(
            p.expires_at
                .saturating_sub(crate::persona_propose::TTL_SECS),
        )
        .ok(),
        deadline: i64::try_from(p.expires_at).ok(),
        about: json!({"persona_uid": p.persona_uid, "persona_name": p.persona_name}),
        ..Need::new(
            super::PERSONA,
            format!("persona:{}", p.id),
            json!({"how": "open", "request_id": p.id}),
        )
    })
    .collect()
}

fn raises(st: &AppState) -> Got {
    let rows = match st.messages.raises_open() {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!(error = %e, "needs: the raises asked for not read");
            return Got::Unread(Vec::new());
        }
    };
    let asked = rows.into_iter().filter(|r| r.state == "asked");
    Got::Some(
        asked
            .map(|r| Need {
                seats: vec![r.seat_id],
                since: Some(r.asked_at),
                deadline: Some(r.asked_at + crate::perm_raise::ASKED_SECS),
                about: json!({"from": r.from_base, "to": r.to_base}),
                ..Need::new(
                    super::RAISE,
                    format!("raise:{}", r.raise_id),
                    json!({"how": "open", "raise_id": r.raise_id}),
                )
            })
            .collect(),
    )
}

fn sites() -> Vec<Need> {
    let all = crate::site_seat::waiting_now().into_iter();
    all.map(|w| Need {
        seats: vec![w.seat],
        since: i64::try_from(w.at).ok(),
        deadline: i64::try_from(w.at + crate::site_seat::OWNER_WAIT_SECS).ok(),
        about: json!({"site": w.site}),
        ..Need::new(
            super::SITE,
            format!("site:{}", w.id),
            json!({"how": "open", "id": w.id}),
        )
    })
    .collect()
}

fn nets() -> Got {
    let Some(cards) = crate::net_card_web::waiting_cards() else {
        return Got::Unread(Vec::new());
    };
    Got::Some(
        cards
            .into_iter()
            .map(|c| {
                let answer = json!({
                    "how": "open",
                    "request_id": c.request_id,
                    // no answer in time is a refusal
                    "if_none": crate::net_card::Choice::Deny.id(),
                });
                Need {
                    deadline: i64::try_from(c.expires_at).ok(),
                    about: json!({
                        "dest_name": c.dest_name,
                        "dest_port": c.dest.port(),
                        "high": c.high,
                    }),
                    ..Need::new(super::NET, format!("net:{}", c.request_id), answer)
                }
                .of(c.seat_id)
            })
            .collect(),
    )
}

impl Need {
    fn of(mut self, seat: String) -> Need {
        self.seats = vec![seat];
        self
    }
}

// ---- the owner's finger ----

fn consents() -> Got {
    match crate::consent_pending::rows_now() {
        Ok(None) => Got::NotHere("not_macos"),
        Ok(Some(rows)) => Got::Some(rows.into_iter().map(consent_need).collect()),
        Err(e) => {
            tracing::warn!(error = %e, "needs: the approval queue not read");
            Got::Unread(Vec::new())
        }
    }
}

fn consent_need(r: crate::consent_pending::Row) -> Need {
    Need {
        seats: r.seat.into_iter().collect(),
        since: Some(r.at),
        deadline: r.ends,
        about: json!({"stage": r.stage}),
        ..Need::new(
            super::CONSENT,
            format!("consent:{}", r.id),
            json!({"how": "finger", "request_id": r.id}),
        )
    }
}

fn owners(by: Option<&str>) -> Got {
    match crate::owner_ok::waiting_now() {
        None => Got::NotHere("owner_window_off"),
        Some(all) => Got::Some(all.into_iter().map(|w| owner_need(w, by)).collect()),
    }
}

/// A page waits at the owner's window: which page and until when, and no way to say yes. The
/// ticket is in none of it: [`crate::owner_ok::Waits`] has only its hash.
fn owner_need(w: crate::owner_ok::Waits, by: Option<&str>) -> Need {
    let page: String = w.by.trim_start_matches("page:").chars().take(4).collect();
    Need {
        since: i64::try_from(w.at).ok(),
        deadline: i64::try_from(w.expires_at).ok(),
        about: json!({"operation": w.operation}),
        ..Need::new(
            super::OWNER,
            format!("owner:{}", w.key),
            json!({"how": "page", "same": by == Some(w.by.as_str()), "page": page}),
        )
    }
}

// ---- the councils ----

/// The councils that stopped for the person, of every project (the shared conversation's too,
/// which the board leaves out), while the item each is on is not put aside.
pub(crate) fn councils(on: Option<bool>, opened: crate::dev_flow::Opened) -> Got {
    match on {
        Some(true) => {}
        Some(false) => return Got::NotHere("plugin_off"),
        None => return Got::Unread(Vec::new()),
    }
    let db = match opened {
        Ok(db) => db,
        Err(_) => return Got::Unread(Vec::new()),
    };
    let projects = match db.projects() {
        Ok(p) => p,
        Err(e) => {
            tracing::warn!(error = %e, "needs: the flow's projects not read");
            return Got::Unread(Vec::new());
        }
    };
    let mut out = Vec::new();
    let mut missing = false;
    for p in &projects {
        match councils_of(&db, &p.id) {
            Ok(v) => out.extend(v),
            Err(e) => {
                tracing::warn!(error = %e, project = %p.id, "needs: a project's councils not read");
                missing = true;
            }
        }
    }
    if missing {
        Got::Unread(out)
    } else {
        Got::Some(out)
    }
}

fn councils_of(db: &FlowDb, project: &str) -> aib_store::Result<Vec<Need>> {
    let mut open = db.waits_of(project)?;
    open.retain(|w| w.open() && w.wait.kind == WAIT_COUNCIL);
    if open.is_empty() {
        return Ok(Vec::new());
    }
    let tree = db.tree(project)?.map(|t| (t.items, t.broken));
    let (items, broken) = tree.unwrap_or_default();
    let rows = crate::dev_flow_board::rows_of(db, &items, &broken)?;
    // the rule of `dev_flow_waiting::of_project`: under an item put aside nobody answers it now
    let aside = |id: &str| {
        let row = rows.iter().find(|r| r.item.id == id);
        row.is_none_or(|r| r.state == crate::dev_flow_board::STATE_CANCELLED)
    };
    open.retain(|w| !w.wait.item.as_deref().is_some_and(aside));
    Ok(open
        .into_iter()
        .map(|w| {
            let said: Value = serde_json::from_str(&w.wait.content_json).unwrap_or(Value::Null);
            let about = json!({
                "project": project,
                "item": w.wait.item,
                "council": said["council"],
            });
            Need {
                since: unix(&w.wait.made_at),
                about,
                why: said["why"].as_str().map(str::to_owned),
                ..Need::new(
                    super::COUNCIL,
                    format!("council:{}", w.wait.id),
                    json!({"how": "open", "wait": w.wait.id}),
                )
            }
        })
        .collect())
}

// ---- the seats that stopped, and their accounts ----

/// A seat's newest session as this judges it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Fact {
    pub seat: String,
    /// The account it runs on (`claude:…`); none when its brand has none.
    pub account: Option<String>,
    pub stop: Stop,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Stop {
    /// Its program runs and its last turn failed on its account's limit, at this time.
    Limited { at: String },
    /// Its program runs and its last turn ended as an error.
    TurnFailed { session: String, at: i64 },
    /// Its session ended with nobody asking for it, or did not start.
    Ended {
        session: String,
        at: Option<i64>,
        why: &'static str,
        /// What its last lines say of the account ([`crate::slots::end_reason`]).
        said: Option<&'static str>,
    },
}

#[derive(Debug)]
pub(crate) struct Stopped {
    pub broken: Got,
    pub quota: Got,
    pub login: Got,
    pub later: Vec<i64>,
}

/// How a session ended, as memory or the store has it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct End<'a> {
    pub state: &'a str,
    pub ended_by: Option<&'a str>,
    pub holds_slot: bool,
    pub exit_code: Option<i32>,
    pub signal: Option<&'a str>,
    pub why: Option<&'static str>,
}

/// Why a session's end is one the person has to look at; none: it runs, waits its turn, was
/// stopped by someone, or ended well.
pub(crate) fn ended_why(s: End<'_>) -> Option<&'static str> {
    if crate::seat_watch::failed_start(s.state, s.ended_by) {
        return Some("start_failed");
    }
    match s.state {
        "timeout" => Some("timeout"),
        "stop_unconfirmed" if s.holds_slot => Some("stop_unconfirmed"),
        "exited" if s.exit_code != Some(0) || s.signal.is_some() => Some(s.why.unwrap_or("exited")),
        _ => None,
    }
}

/// A seat that stopped longer ago than this (seconds), before this start of aibd, is no news:
/// one never put away would stand in the list for good.
const OLD_END_SECS: i64 = 7 * 24 * 3600;

/// How the newest session of a seat ended that this aibd's memory does not have (it ended before
/// aibd started, or many ended since), as the store has it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct StoredEnd {
    seat: String,
    session: String,
    at: Option<i64>,
    why: &'static str,
}

impl StoredEnd {
    /// It is broken and no more: its last words, days old, say nothing of its account as it is
    /// now, so they are not read.
    fn fact(self, account: &impl Fn(&str) -> Option<String>) -> Fact {
        Fact {
            account: account(&self.seat),
            seat: self.seat,
            stop: Stop::Ended {
                session: self.session,
                at: self.at,
                why: self.why,
                said: None,
            },
        }
    }
}

/// By store and seat, read once: only a new session changes it, and that one is in memory.
static STORED: Mutex<BTreeMap<(PathBuf, String), Option<StoredEnd>>> = Mutex::new(BTreeMap::new());

/// The ends of the store's seats that are in none of `seen`, put away seats left out.
fn stored_ends(
    store: &Store,
    seen: &std::collections::BTreeSet<String>,
    now: i64,
) -> aib_store::Result<Vec<StoredEnd>> {
    let mut g = STORED.lock().unwrap_or_else(|e| e.into_inner());
    let here = store.path().to_path_buf();
    g.retain(|(p, s), _| *p != here || !seen.contains(s));
    let mut out = Vec::new();
    for seat in store.seats()? {
        if seat.state == aib_store::ARCHIVED || seen.contains(&seat.seat_id) {
            continue;
        }
        let key = (here.clone(), seat.seat_id.clone());
        let end = match g.get(&key) {
            Some(e) => e.clone(),
            None => {
                let rows = store.sessions_of_seat(&seat.seat_id)?;
                let end = rows.last().and_then(|r| {
                    let why = ended_why(End {
                        state: &r.state,
                        ended_by: r.ended_by.as_deref(),
                        holds_slot: r.holds_slot,
                        exit_code: r.exit_code,
                        signal: r.signal.as_deref(),
                        why: None,
                    })?;
                    Some(StoredEnd {
                        seat: seat.seat_id.clone(),
                        session: r.session_id.clone(),
                        at: r.ended_at.as_deref().and_then(unix),
                        why,
                    })
                });
                g.insert(key, end.clone());
                end
            }
        };
        let news = |e: &StoredEnd| e.at.is_none_or(|t| now - t < OLD_END_SECS);
        out.extend(end.filter(news));
    }
    Ok(out)
}

/// What each ended session's last lines said, read once a session.
static SAID: Mutex<BTreeMap<String, Option<&'static str>>> = Mutex::new(BTreeMap::new());

fn said_at_end(store: &Store, session: &str) -> Option<&'static str> {
    let mut g = SAID.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(r) = g.get(session) {
        return *r;
    }
    let lines = crate::output_seg::tail_lines(store, session, crate::slots::END_LINES);
    let r = lines.and_then(|l| {
        let l: Vec<&str> = l.iter().map(String::as_str).collect();
        crate::slots::end_reason(&l)
    });
    if g.len() >= 1024 {
        g.clear();
    }
    g.insert(session.to_owned(), r);
    r
}

fn stopped_now(st: &AppState, now: i64) -> Stopped {
    let home = crate::plugins_page::home_now();
    let book = home.as_deref().and_then(book_of);
    let relay = switched(crate::account_relay::PLUGIN);
    let failed = crate::rooms::board().turn_errors();
    // the brand of each seat: what its account is one of
    let brands: Option<BTreeMap<String, String>> = st.store.seat_metas().ok().map(|m| {
        let each = m.into_iter().map(|m| (m.seat_id, m.provider));
        each.collect()
    });
    let account = |seat: &str| {
        let brand = brands.as_ref()?.get(seat)?;
        crate::account_relay::family(brand)?;
        Some(crate::account_relay::in_use(book.as_ref()?, seat, brand))
    };
    let mut seen = std::collections::BTreeSet::new();
    let mut facts = Vec::new();
    let mut on: Vec<(String, String)> = Vec::new();
    // newest first: the first session of each seat is its newest
    for s in st.sessions.list() {
        let Some(seat) = s.seat_id.clone().filter(|x| seen.insert(x.clone())) else {
            continue;
        };
        let runs = s.state == "running";
        let end = End {
            state: s.state,
            ended_by: s.ended_by,
            holds_slot: s.holds_slot,
            exit_code: s.exit_code,
            signal: s.signal.as_deref(),
            why: s.why,
        };
        let stop = if let Some(why) = ended_why(end) {
            Stop::Ended {
                at: s.ended_at.as_deref().and_then(unix),
                why,
                said: said_at_end(&st.store, &s.id),
                session: s.id.clone(),
            }
        } else if !runs || st.sessions.in_turn(&seat) {
            if let (true, Some(a)) = (runs, account(&seat)) {
                on.push((seat, a));
            }
            continue;
        } else if let Some(at) = crate::account_relay::limit_failed_at(&seat) {
            Stop::Limited { at }
        } else if let Some(at) = failed.get(&seat) {
            Stop::TurnFailed {
                session: s.id.clone(),
                at: *at,
            }
        } else {
            if let Some(a) = account(&seat) {
                on.push((seat, a));
            }
            continue;
        };
        // one put away after it stopped waits for nobody
        if crate::dev_flow_steps::archived(&st.store, &seat) {
            continue;
        }
        facts.push(Fact {
            account: account(&seat),
            seat,
            stop,
        });
    }
    // the seats that stopped before this aibd started
    let ends = stored_ends(&st.store, &seen, now);
    let read = ends.is_ok();
    if let Err(e) = &ends {
        tracing::warn!(error = %e, "needs: the seats stopped before not read");
    }
    for e in ends.unwrap_or_default() {
        facts.push(e.fact(&account));
    }
    // with no brand read, no seat's account is known: said, not guessed
    let book = book.filter(|_| brands.is_some());
    let mut all = stopped(&facts, &on, book.as_ref(), relay, now);
    if !read {
        for g in [&mut all.broken, &mut all.quota, &mut all.login] {
            if let Got::Some(v) = g {
                *g = Got::Unread(std::mem::take(v));
            }
        }
    }
    all
}

fn book_of(home: &Path) -> Option<Book> {
    match crate::account_relay::load_book(home) {
        Ok(b) => Some(b),
        Err(e) => {
            tracing::warn!(error = e, "needs: the account book not read");
            None
        }
    }
}

/// `facts` sorted into the three kinds. `on`: the other seats that run, and their accounts;
/// `relay`: whether the relay plugin is on (none: not read). With it on a seat goes on by itself
/// once its account is good again; with it off, or not known, the person has to say so.
pub(crate) fn stopped(
    facts: &[Fact],
    on: &[(String, String)],
    book: Option<&Book>,
    relay: Option<bool>,
    now: i64,
) -> Stopped {
    let t = u64::try_from(now).unwrap_or(0);
    let at = |s: u64| i64::try_from(s).unwrap_or(i64::MAX);
    let mut later = Vec::new();
    let mut broken = Vec::new();
    let mut quota = Vec::new();
    // one an account: what the provider said of it
    let mut login: BTreeMap<String, Need> = BTreeMap::new();
    for (id, x) in book.iter().flat_map(|b| b.trouble.iter()) {
        if book.is_none_or(|b| b.trouble_at(id, t).is_none() || b.disabled.contains_key(id)) {
            continue;
        }
        // aibd tries it again then, and until then takes it for refused
        later.push(at(x.at + x.lasts()));
        // one refused login may be a token another program was just renewing
        if x.kind == REFUSED_LOGIN && x.times < 2 {
            continue;
        }
        let mut n = login_need(id, &format!("{}", x.at), &x.kind);
        n.since = Some(at(x.at));
        login.insert(id.clone(), n);
    }
    for (seat, id) in on {
        if let Some(n) = login.get_mut(id) {
            n.seats.push(seat.clone());
        }
    }
    for f in facts {
        let refused = f.account.as_ref().filter(|a| login.contains_key(*a));
        if let Some(n) = refused.and_then(|a| login.get_mut(a)) {
            n.seats.push(f.seat.clone());
            continue;
        }
        let full = match (&f.account, book) {
            (Some(a), Some(b)) => b.limits.get(a).map(|l| at(l.until)),
            _ => None,
        };
        let quota_need = |since: Option<i64>, key: &str| Need {
            seats: vec![f.seat.clone()],
            since,
            about: json!({"account": f.account}),
            ..Need::new(
                super::QUOTA,
                format!("quota:{}:{key}", f.seat),
                json!({"how": "seat"}),
            )
        };
        let error = |session: &str, key: &str, since, why: &str| Need {
            seats: vec![f.seat.clone()],
            since,
            about: json!({"session_id": session}),
            why: Some(why.to_owned()),
            ..Need::new(
                super::BROKEN,
                format!("broken:{session}{key}"),
                json!({"how": "seat"}),
            )
        };
        match &f.stop {
            Stop::Limited { at: said } => match full {
                Some(until) if until > now => later.push(until),
                _ if relay == Some(true) => {}
                until => quota.push(quota_need(until.or_else(|| unix(said)), said)),
            },
            Stop::TurnFailed { session, at } => {
                broken.push(error(session, &format!(":{at}"), Some(*at), "turn_error"));
            }
            Stop::Ended {
                session,
                at: when,
                why,
                said,
            } => match (said, &f.account) {
                // its program is gone: no relay takes it on, so the person does once it can
                (Some("額度"), _) => match full {
                    Some(until) if until > now => later.push(until),
                    _ => quota.push(quota_need(full.or(*when), session)),
                },
                // words that name signing in refuse no account: only the account book does
                _ => broken.push(error(session, "", *when, why)),
            },
        }
    }
    let known = |v: Vec<Need>, read: bool| {
        if read {
            Got::Some(v)
        } else {
            Got::Unread(v)
        }
    };
    Stopped {
        broken: Got::Some(broken),
        quota: known(quota, book.is_some() && relay.is_some()),
        login: known(login.into_values().collect(), book.is_some()),
        later,
    }
}

/// The account `id`, refused for `why` ([`REFUSED_LOGIN`] or [`PAYMENT`]).
fn login_need(id: &str, key: &str, why: &str) -> Need {
    let provider = id.split(':').next().unwrap_or_default();
    // signing in again helps a refused login; a payment is settled with the provider
    let answer = if why == PAYMENT {
        json!({"how": "open", "account_id": id})
    } else {
        json!({
            "how": "act",
            "act": crate::provider_login::RELOGIN,
            "provider": provider,
            "account_id": id,
        })
    };
    Need {
        about: json!({"account": id}),
        why: Some(why.to_owned()),
        ..Need::new(super::LOGIN, format!("login:{id}:{key}"), answer)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use std::sync::Arc;

    use super::*;
    use crate::account_relay::{Disabled, Limit, Trouble};

    const T: i64 = 1_800_000_000;
    const AT: &str = "2026-12-22T06:00:00.000Z";
    const SEAT: &str = "seat_0123456789abcdef";
    const OTHER: &str = "seat_fedcba9876543210";

    fn ids(g: &Got) -> Vec<String> {
        let (Got::Some(v) | Got::Unread(v)) = g else {
            return Vec::new();
        };
        v.iter().map(|n| n.id.clone()).collect()
    }

    fn rows(g: &Got) -> &[Need] {
        match g {
            Got::Some(v) | Got::Unread(v) => v,
            Got::NotHere(_) => &[],
        }
    }

    // ---- asks and merges ----

    fn event(n: usize, kind: &str, payload: Value) -> aib_store::NewEvent {
        aib_store::NewEvent {
            event_id: format!("ev_{n}"),
            aggregate_type: "t".into(),
            aggregate_id: format!("a{n}"),
            sequence: 1,
            event_type: kind.into(),
            correlation_id: None,
            occurred_at: AT.into(),
            payload,
        }
    }

    fn ask(n: usize, id: &str, seat: &str) -> aib_store::NewEvent {
        let p = json!({"ask_id": id, "seat_id": seat, "kind": crate::asks::KIND_REVIEW,
            "thread_id": "t_0123456789abcdef", "review_msg_id": "q_r", "person_msg_id": "q_p"});
        event(n, crate::asks::EVENT, p)
    }

    // NDR1 an ask nobody answered stays, however much was stored after it (the slots look at the
    // last 500 events), and what comes later is read on from there
    #[test]
    fn an_ask_stays_after_a_busy_hour() {
        let d = tempfile::tempdir().unwrap();
        let store = Store::open(&d.path().join("a.sqlite")).unwrap();
        store.append(vec![ask(0, "ask_1", SEAT)]).unwrap();
        let busy = |from: usize| {
            let each = (from..from + 700).map(|n| event(n, "session.output_segment", json!({})));
            each.collect::<Vec<_>>()
        };
        store.append(busy(1)).unwrap();
        let (asks, merges) = asked(&store);
        assert_eq!(rows(&asks).len(), 1, "reason: ask_gone_after_500");
        assert_eq!(rows(&asks)[0].seats, [SEAT]);
        assert_eq!(rows(&asks)[0].since, unix(AT));
        assert_eq!(merges, Got::Some(Vec::new()));
        // more than a page later: the next one is read, the first one kept
        store.append(busy(1000)).unwrap();
        store.append(vec![ask(9000, "ask_2", OTHER)]).unwrap();
        assert_eq!(rows(&asked(&store).0).len(), 2, "reason: later_ask_missed");
    }

    // NDR2 a merge back that stopped waits until the same seat's next one went through, which
    // says the seat's code alone
    #[test]
    fn a_stopped_merge_waits_until_the_seat_merged() {
        let d = tempfile::tempdir().unwrap();
        let store = Store::open(&d.path().join("a.sqlite")).unwrap();
        let stop = |n, kind: &str, seat: &str| {
            event(n, kind, json!({"seat_id": seat, "files": ["a.rs", "b.rs"]}))
        };
        store
            .append(vec![
                stop(1, "seat.merge_conflict", SEAT),
                stop(2, "seat.merge_settings", OTHER),
            ])
            .unwrap();
        let (_, m) = asked(&store);
        let why: Vec<_> = rows(&m).iter().filter_map(|n| n.why.as_deref()).collect();
        assert_eq!(why, ["conflict", "settings"], "reason: merges {m:?}");
        assert_eq!(rows(&m)[0].about, json!({"files": 2}), "reason: names_told");
        let code = crate::seats::seat_code(SEAT);
        store
            .append(vec![event(3, "seat.merged_back", json!({"seat": code}))])
            .unwrap();
        let (_, m) = asked(&store);
        assert_eq!(rows(&m).len(), 1, "reason: merged_still_waits");
        assert_eq!(rows(&m)[0].seats, [OTHER]);
    }

    // ---- the councils ----

    const P: &str = "dfp_kiwi";

    fn flow(dir: &Path) -> Arc<FlowDb> {
        use aib_store::flow::{NewItem, NewProject, ReqKey, Request};
        let db = crate::dev_flow::open_at(&dir.join(aib_store::flow::FLOW_FILE)).unwrap();
        let text = |s: &str| s.to_owned();
        let p = NewProject {
            id: text(P),
            name: text("Kiwi"),
            station: text("draft"),
            budget_milli: None,
            ruleset: text(aib_store::flow::RULEBOOK_GENERAL),
            created_at: text(AT),
        };
        let req = Request {
            who: text("page:1"),
            req_key: text("p"),
            body_sha: text("p"),
            answer: text("{}"),
            at: text(AT),
        };
        db.create_project(p, req).unwrap();
        let it = NewItem {
            id: text("dfi_1"),
            project: text(P),
            parent: None,
            name: text("登入頁"),
            how_to_test: text("1. 打開還在"),
            est_min: None,
        };
        let key = ReqKey {
            who: text("page:1"),
            req_key: text("i"),
            body_sha: text("i"),
            at: text(AT),
        };
        db.add_item(it, key, |_| None, |_| String::new()).unwrap();
        db
    }

    fn put(db: &FlowDb, kind: &str, why: &str) -> String {
        let it = db.item("dfi_1").unwrap().unwrap();
        let said = json!({"item": "dfi_1", "council": "dfc_1", "why": why});
        let key = format!("{kind}:{why}");
        crate::dev_flow_four::put_wait(db, &it, kind, key, &said, None, AT)
            .unwrap()
            .0
            .id
    }

    // NDR3 a council that stopped is listed with its reason; the flow's other waits are on the
    // project's own page and not here
    #[test]
    fn a_council_that_stopped_for_the_person_is_listed() {
        let d = tempfile::tempdir().unwrap();
        let db = flow(d.path());
        let w = put(&db, WAIT_COUNCIL, "conclusion");
        put(&db, aib_store::flow::WAIT_USAGE_80, "usage");
        let got = councils(Some(true), Ok(db));
        assert_eq!(
            ids(&got),
            [format!("council:{w}")],
            "reason: council_not_listed"
        );
        let n = &rows(&got)[0];
        assert_eq!(n.why.as_deref(), Some("conclusion"));
        assert_eq!(n.about["project"], P);
        assert_eq!(n.since, unix(AT));
        assert!(matches!(got, Got::Some(_)));
    }

    // NDR4 (R25) the flow file or the switches not read are said so, the plugin off is not here
    #[test]
    fn a_council_that_cannot_be_read_is_said() {
        let bad = || Err("broken".to_owned());
        assert_eq!(
            councils(Some(true), bad()),
            Got::Unread(Vec::new()),
            "reason: unread_flow_is_none"
        );
        assert_eq!(
            councils(None, bad()),
            Got::Unread(Vec::new()),
            "reason: unread_switches_are_off"
        );
        assert_eq!(councils(Some(false), bad()), Got::NotHere("plugin_off"));
    }

    // ---- the seats that stopped ----

    const ACCT: &str = "claude:default";

    fn fact(seat: &str, account: Option<&str>, stop: Stop) -> Fact {
        Fact {
            seat: seat.into(),
            account: account.map(str::to_owned),
            stop,
        }
    }

    fn limited() -> Stop {
        Stop::Limited { at: AT.into() }
    }

    fn ended(why: &'static str, said: Option<&'static str>) -> Stop {
        ended_of("ses_1", why, said)
    }

    fn ended_of(session: &str, why: &'static str, said: Option<&'static str>) -> Stop {
        Stop::Ended {
            session: session.into(),
            at: Some(T - 60),
            why,
            said,
        }
    }

    fn trouble(kind: &str, times: u32) -> Trouble {
        Trouble {
            kind: kind.into(),
            at: u64::try_from(T).unwrap() - 10,
            times,
            seat: None,
        }
    }

    fn book(limit: Option<i64>, t: Option<Trouble>) -> Book {
        let mut b = Book::default();
        if let Some(l) = limit {
            let until = u64::try_from(l).unwrap();
            b.limits.insert(ACCT.into(), Limit { until });
        }
        if let Some(t) = t {
            b.trouble.insert(ACCT.into(), t);
        }
        b
    }

    // NDR5 a seat at its account's limit is the person's only once the account is good again,
    // and only when no relay takes it on; before that the time to look again is said
    #[test]
    fn a_full_account_waits_for_the_person_only_once_it_frees() {
        let facts = [fact(SEAT, Some(ACCT), limited())];
        let of = |limit, relay| stopped(&facts, &[], Some(&book(limit, None)), relay, T);

        let still = of(Some(T + 600), Some(false));
        assert!(rows(&still.quota).is_empty(), "reason: asked_too_early");
        assert_eq!(still.later, [T + 600], "reason: no_time_to_look_again");

        let free = of(Some(T - 5), Some(false));
        assert_eq!(rows(&free.quota).len(), 1, "reason: free_not_listed");
        assert_eq!(rows(&free.quota)[0].since, Some(T - 5));
        assert!(rows(&free.broken).is_empty(), "reason: twice");

        let taken = of(Some(T - 5), Some(true));
        assert!(rows(&taken.quota).is_empty(), "reason: relays_work_asked");
        assert!(matches!(taken.quota, Got::Some(_)));

        // whether the relay is on is not known: listed, and said
        let unknown = of(Some(T - 5), None);
        assert_eq!(rows(&unknown.quota).len(), 1);
        assert!(
            matches!(unknown.quota, Got::Unread(_)),
            "reason: unread_relay_not_said"
        );
    }

    // NDR6 a login refused twice, or a payment, is one row an account with every seat on it;
    // once may be a token being renewed, and a disabled account is the person's own doing
    #[test]
    fn a_refused_account_is_one_row_with_its_seats() {
        let on = [(OTHER.to_owned(), ACCT.to_owned())];
        let facts = [fact(SEAT, Some(ACCT), ended("exited", None))];
        let of = |b: &Book| stopped(&facts, &on, Some(b), Some(false), T);

        let once = of(&book(None, Some(trouble(REFUSED_LOGIN, 1))));
        assert!(rows(&once.login).is_empty(), "reason: refused_once_listed");
        assert_eq!(once.later.len(), 1, "reason: no_time_to_look_again");
        assert_eq!(rows(&once.broken).len(), 1);

        let twice = of(&book(None, Some(trouble(REFUSED_LOGIN, 2))));
        assert_eq!(rows(&twice.login).len(), 1, "reason: refused_not_listed");
        assert_eq!(rows(&twice.login)[0].seats, [OTHER, SEAT]);
        assert_eq!(
            rows(&twice.login)[0].answer["act"],
            crate::provider_login::RELOGIN
        );
        assert!(rows(&twice.broken).is_empty(), "reason: twice");

        let unpaid = of(&book(None, Some(trouble(PAYMENT, 1))));
        assert_eq!(rows(&unpaid.login).len(), 1, "reason: payment_not_listed");
        assert_eq!(rows(&unpaid.login)[0].answer["how"], "open");

        let mut off = book(None, Some(trouble(PAYMENT, 1)));
        let (at, by, lease_left) = (1, "page:1".to_owned(), Vec::new());
        off.disabled
            .insert(ACCT.into(), Disabled { at, by, lease_left });
        assert!(rows(&of(&off).login).is_empty(), "reason: disabled_listed");
    }

    // NDR7 a seat that ended is sorted by what its last lines say; one with nothing to say is
    // broken, with its reason
    #[test]
    fn an_ended_seat_is_sorted_by_its_last_words() {
        let of = |said, limit| {
            let f = [fact(SEAT, Some(ACCT), ended("exited", said))];
            stopped(&f, &[], Some(&book(limit, None)), Some(true), T)
        };
        let plain = of(None, None);
        assert_eq!(
            ids(&plain.broken),
            ["broken:ses_1"],
            "reason: broken_missed"
        );
        assert_eq!(rows(&plain.broken)[0].why.as_deref(), Some("exited"));
        // its program is gone, so the relay does not take it on
        let quota = of(Some("額度"), Some(T - 5));
        assert_eq!(rows(&quota.quota).len(), 1, "reason: quota_missed");
        let full = of(Some("額度"), Some(T + 5));
        assert!(rows(&full.quota).is_empty() && full.later == [T + 5]);
        assert!(rows(&full.broken).is_empty(), "reason: full_is_broken");
    }

    // NDR11 the last words of a seat say nothing of its account: one that worked on signing in
    // talks of it all day. Only the account book says an account was refused, and a seat that
    // stopped keeps its own row beside another on the same account
    #[test]
    fn a_seats_last_words_do_not_refuse_its_account() {
        let facts = [
            fact(SEAT, Some(ACCT), ended("exited", Some("登入"))),
            fact(OTHER, Some(ACCT), ended("timeout", None)),
        ];
        let on = [("seat_runs".to_owned(), ACCT.to_owned())];
        let s = stopped(&facts, &on, Some(&book(None, None)), Some(false), T);
        assert!(rows(&s.login).is_empty(), "reason: words_refuse {s:?}");
        let why: Vec<_> = rows(&s.broken).iter().map(|n| n.why.as_deref()).collect();
        assert_eq!(why, [Some("exited"), Some("timeout")], "reason: covered");
    }

    // NDR8 (R25) with the account book not read, what depends on it is said unread, and the
    // seats that stopped are still listed
    #[test]
    fn the_account_book_not_read_is_said() {
        let failed = Stop::TurnFailed {
            session: "ses_2".into(),
            at: T,
        };
        let facts = [
            fact(SEAT, None, ended("exited", Some("登入"))),
            fact(OTHER, None, failed),
        ];
        let s = stopped(&facts, &[], None, Some(false), T);
        assert!(matches!(s.login, Got::Unread(_)), "reason: login_is_none");
        assert!(matches!(s.quota, Got::Unread(_)), "reason: quota_is_none");
        assert_eq!(rows(&s.broken).len(), 2, "reason: stopped_seat_lost");
    }

    // NDR10 a seat that stopped before aibd started is known from the store: one that ended on an
    // error is listed, one that ended well, was put away, runs in memory or stopped long ago not
    #[test]
    fn a_seat_that_stopped_before_aibd_started_is_not_lost() {
        let d = tempfile::tempdir().unwrap();
        let store = Store::open(&d.path().join("a.sqlite")).unwrap();
        let end = |seat: &str, code: i32, at: i64| {
            let id = format!("ses_{seat}");
            let when = crate::sessions::rfc3339_of_unix(at);
            let one = |id: &str, kind: &str| aib_store::NewEvent {
                event_id: format!("ev_{id}"),
                aggregate_type: kind.into(),
                aggregate_id: id.into(),
                sequence: 1,
                event_type: format!("{kind}.t"),
                correlation_id: None,
                occurred_at: when.clone(),
                payload: json!({}),
            };
            let row = aib_store::Seat {
                seat_id: seat.into(),
                name: "x".into(),
                state: if seat == "seat_away" {
                    aib_store::ARCHIVED.into()
                } else {
                    "READY".into()
                },
                revision: 1,
                created_at: when.clone(),
                updated_at: when.clone(),
            };
            let made = store.create_seat(row, one(seat, "seat"), None, 201, json!({}));
            made.unwrap();
            let s = aib_store::SessionRow {
                session_id: id.clone(),
                seat_id: Some(seat.into()),
                pid: 1,
                argv0: None,
                argc: 0,
                state: "exited".into(),
                holds_slot: false,
                started_at: when.clone(),
                ended_at: Some(when.clone()),
                ended_by: Some("root_exit".into()),
                exit_code: Some(code),
                signal: None,
                stop_status: None,
                stop_reason: None,
                updated_at: when.clone(),
            };
            store.session_event(s, one(&id, "session")).unwrap();
        };
        end("seat_bad", 1, T - 60);
        end("seat_well", 0, T - 60);
        end("seat_old", 1, T - OLD_END_SECS - 1);
        end("seat_runs", 1, T - 60);
        end("seat_away", 1, T - 60);
        let seen = ["seat_runs".to_owned()].into();
        for round in ["read", "kept"] {
            let got = stored_ends(&store, &seen, T).unwrap();
            let seats: Vec<_> = got.iter().map(|e| (e.seat.as_str(), e.why)).collect();
            assert_eq!(seats, [("seat_bad", "exited")], "reason: ends_{round}");
            // broken and no more, whatever it said days ago
            let f = got[0].clone().fact(&|_| Some(ACCT.to_owned()));
            assert_eq!(f.account.as_deref(), Some(ACCT));
            assert_eq!(
                f.stop,
                ended_of("ses_seat_bad", "exited", None),
                "reason: old_words"
            );
        }
    }

    // ---- the owner's window ----

    // NDR9 a page that waits at the owner's window: which page and how long, and nothing that
    // could be sent back as a yes
    #[test]
    fn an_owners_window_is_listed_without_a_way_to_answer() {
        let w = crate::owner_ok::Waits {
            key: "k1".into(),
            by: "page:0011223344556677".into(),
            operation: "op".into(),
            at: 100,
            expires_at: 160,
        };
        let same = owner_need(w.clone(), Some("page:0011223344556677"));
        assert_eq!(
            same.answer,
            json!({"how": "page", "same": true, "page": "0011"}),
            "reason: answer_says_more"
        );
        assert_eq!((same.since, same.deadline), (Some(100), Some(160)));
        assert_eq!(owner_need(w, Some("page:ff")).answer["same"], false);
    }
}
