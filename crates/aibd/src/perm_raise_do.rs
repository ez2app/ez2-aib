//! 暫時提權, the doing (DESIGN-perm-four-18992-1219-r4 §一): a raise the owner pressed waits for
//! the seat's turn to end, is checked once more, takes effect at a restart of the same
//! conversation, and is taken back when its time is over, whatever happened in between. The
//! rules are [`crate::perm_raise`]'s; a row is [`aib_store::PermRaise`].
//!
//! - Every way a seat's program starts asks [`at_start`] first, so a raise that is over never
//!   starts the higher program, whether or not the half-minute look came.
//! - A seat whose higher program could not be seen to stop is shut ([`shut`]): its token is
//!   revoked, nothing is written into it and nothing starts it, until the stop is seen. In
//!   memory and in the row, and either of them shuts it.
//! - Letters to a raised seat wait ([`holds`]) and go once it is back.
//!
//! What this does not keep: what the higher program did while it was raised stays done, and a
//! program it left behind outside its own tree may not be found by the stop.

use crate::api::AppState;
use crate::perm_raise::{self as rules, Held, Hold, Times};
use aib_store::PermRaise;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The owner's operation: this seat, from this to that, for this long; alone in its
/// window ([`crate::owner_batch::SIGNED`]).
pub const OP: &str = "seat.perm_raise";

/// Who writes a seat's permission back.
const BY: &str = "aibd:perm_raise";

/// What aibd keeps of a seat's raise besides the row.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Mem {
    /// Letters wait, until then at the latest (`None` inside: no time).
    holds: Option<Option<i64>>,
    /// The mode before the raise, which a letter is judged by; and since when letters wait.
    low: Option<(String, i64)>,
    /// Its higher program may still run: nothing goes into it, nothing starts it.
    shut: bool,
    /// Since when its turn goes on past the raise's time.
    over_since: Option<i64>,
    /// What the seat lowers itself to, or the person takes it back to, when its turn ends; on the
    /// disk too from the press on ([`owe`]).
    wants: Option<Want>,
    /// When its time is over by this computer's own running clock, which nobody sets.
    ends: Option<std::time::Instant>,
}

/// A seat goes down to `to` when its turn ends, and [`rules::OVER_TURN_SECS`] after `at` at the
/// latest.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Want {
    to: Held,
    why: String,
    at: i64,
}

static MEM: Mutex<BTreeMap<String, Mem>> = Mutex::new(BTreeMap::new());

fn mem() -> MutexGuard<'static, BTreeMap<String, Mem>> {
    MEM.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether `seat` is shut: its higher program was not seen to stop.
pub fn shut(seat: &str) -> bool {
    mem().get(seat).is_some_and(|m| m.shut)
}

#[cfg(test)]
pub(crate) fn shut_for_test(seat: &str, shut: bool) {
    mem().entry(seat.to_owned()).or_default().shut = shut;
}

/// Whether letters to `seat` wait, and until when at the latest.
pub fn holds(seat: &str) -> Option<Option<i64>> {
    mem().get(seat).and_then(|m| m.holds)
}

/// The mode a letter to `seat` is judged by: the one before its raise, `mode` with none.
pub fn letters_mode(seat: &str, mode: Option<String>) -> Option<String> {
    match mem().get(seat).filter(|m| m.holds.is_some()) {
        Some(m) => m.low.as_ref().map(|(l, _)| l.clone()),
        None => mode,
    }
}

/// Whether what another seat wrote at `created` (unix seconds) is kept from `seat`.
pub fn keeps_from(seat: &str, created: i64) -> bool {
    mem()
        .get(seat)
        .filter(|m| m.holds.is_some())
        .is_some_and(|m| m.low.as_ref().is_none_or(|(_, since)| created >= *since))
}

/// From `at` on the raise runs to its `until` by the running clock too: the wall clock put back
/// does not lengthen it. That one may stand still while the computer sleeps; the wall clock does
/// not, and the first of the two ends it.
fn runs_out(r: &PermRaise, at: i64) {
    let left = r.until.and_then(|u| u64::try_from(u - at).ok());
    let ends =
        left.and_then(|s| std::time::Instant::now().checked_add(std::time::Duration::from_secs(s)));
    mem().entry(r.seat_id.clone()).or_default().ends = ends;
}

fn ran_out(seat: &str) -> bool {
    let ends = mem().get(seat).and_then(|m| m.ends);
    ends.is_some_and(|e| std::time::Instant::now() >= e)
}

fn hold_letters(r: &PermRaise, until: Option<i64>) {
    let mut m = mem();
    let e = m.entry(r.seat_id.clone()).or_default();
    e.holds = Some(until);
    e.low = Some((r.from_base.clone(), r.at.unwrap_or(r.asked_at)));
}

/// What a seat is told at the start of its next turn, waking nobody: what it holds now.
static NOTES: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());

fn note(seat: &str, words: String) {
    NOTES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(seat.to_owned(), words);
}

/// The note for `seat`, left in its place ([`noted`] takes it once it is written).
pub fn note_for(seat: &str) -> Option<String> {
    NOTES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(seat)
        .cloned()
}

/// `words` were written into the seat's turn: not said again.
pub fn noted(seat: &str, words: &str) {
    let mut n = NOTES.lock().unwrap_or_else(PoisonError::into_inner);
    if n.get(seat).is_some_and(|w| w == words) {
        n.remove(seat);
    }
}

/// The seat is to go down to `to`, or to what it was to go down to already when that is lower:
/// written first, so an aibd that ends before the turn does it at its next start. `false`: not
/// written, so nothing was promised.
async fn owe(st: &AppState, seat: &str, to: &Held, why: &str) -> bool {
    let had = mem().get(seat).and_then(|m| m.wants.clone());
    let want = Want {
        to: had
            .as_ref()
            .map_or_else(|| to.clone(), |h| rules::lower_of(&h.to, to)),
        why: why.to_owned(),
        at: had.map_or_else(now, |h| h.at),
    };
    let row = aib_store::PermLower {
        seat_id: seat.to_owned(),
        base: want.to.base.clone(),
        items: want.to.items.json(),
        why: want.why.clone(),
        at: want.at,
    };
    let db = st.messages.clone();
    if !matches!(off(move || db.lower_put(&row)).await, Some(Ok(()))) {
        return false;
    }
    mem().entry(seat.to_owned()).or_default().wants = Some(want);
    watch(st);
    true
}

/// The seat went down, or the person chose otherwise since.
async fn paid(st: &AppState, seat: &str) {
    if let Some(m) = mem().get_mut(seat) {
        m.wants = None;
    }
    let (db, id) = (st.messages.clone(), seat.to_owned());
    if !matches!(off(move || db.lower_done(&id)).await, Some(Ok(()))) {
        // its next start writes the seat down once more: never up
        tracing::warn!(
            seat,
            "a seat that went down is still on the list of those to go down"
        );
    }
}

/// When the seat goes down at the latest, for one that is to.
fn back_by(seat: &str) -> Option<i64> {
    let m = mem();
    let w = m.get(seat)?.wants.as_ref()?;
    Some(w.at + rules::OVER_TURN_SECS)
}

fn now() -> i64 {
    i64::try_from(crate::pair_carry::now_unix()).unwrap_or(i64::MAX)
}

pub(crate) async fn off<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    tokio::task::spawn_blocking(f).await.ok()
}

pub(crate) async fn said(st: &AppState, r: &PermRaise, state: &str, why: Option<&str>) {
    let p = json!({"seat_id": r.seat_id, "raise_id": r.raise_id, "state": state, "why": why,
        "from": r.from_base, "to": r.to_base, "hold": r.hold, "until": r.until, "by": r.by});
    crate::seats::side_event(st, "seat_perm", rules::EVENT, p).await;
}

/// The owner's ask for a raise, as it is signed: rebuilt from the row and from what the seat is
/// now, so another brand, persona, from or to than the one signed is another ask.
#[allow(clippy::too_many_arguments)]
pub fn ask_of(
    seat: &str,
    provider: &str,
    persona: &str,
    from: &Held,
    to: &Held,
    target: Option<&str>,
    why_sha: &str,
    hold: &str,
    at: i64,
    latest: Option<i64>,
    words: &str,
    by: String,
) -> crate::owner_ok::Ask {
    let params = json!({
        "seat": seat, "provider": provider, "persona": persona,
        "from": from.base, "from_items": from.items.json(),
        "to": to.base, "to_items": to.items.json(),
        "target": target, "why_sha256": why_sha, "for": hold, "at": at, "latest": latest,
    });
    crate::owner_ok::Ask {
        category: aib_approve::category::Category::Command,
        operation: OP,
        resource: words.to_owned(),
        params: serde_json::to_vec(&params).unwrap_or_default(),
        by,
    }
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if s.is_empty() || !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect()
}

/// Whether the row carries the owner's signature of this very raise.
pub fn signed(
    r: &PermRaise,
    provider: &str,
    persona: &str,
    verify: impl Fn(&[u8], &[u8]) -> bool,
) -> bool {
    let held = |b: &str, i: &str| Held::read(b, i);
    let (Some(from), Some(to)) = (
        held(&r.from_base, &r.from_items),
        held(&r.to_base, &r.to_items),
    ) else {
        return false;
    };
    let (Some(words), Some(hold), Some(at), Some(ticket), Some(by)) =
        (&r.words, &r.hold, r.at, &r.ticket, &r.by)
    else {
        return false;
    };
    let Some(sig) = r.sig.as_deref().and_then(unhex) else {
        return false;
    };
    let ask = ask_of(
        &r.seat_id,
        provider,
        persona,
        &from,
        &to,
        r.target_json.as_deref(),
        &r.why_sha,
        hold,
        at,
        r.latest,
        words,
        by.clone(),
    );
    verify(&crate::owner_ok::binding(ticket, &ask), &sig)
}

/// The row's times.
pub fn times(r: &PermRaise) -> Option<Times> {
    Some(Times {
        at: r.at?,
        latest: r.latest,
        took_at: r.took_at,
        until: r.until,
        seen_at: r.seen_at,
    })
}

/// What a seat is now: its brand and persona, and what it holds.
pub(crate) struct Now {
    pub provider: String,
    pub persona: String,
    pub held: Held,
    pub archived: bool,
}

pub(crate) async fn seat_now(st: &AppState, seat: &str) -> Option<Now> {
    let (store, id) = (st.store.clone(), seat.to_owned());
    let (s, m) = off(move || Some((store.seat(&id).ok()??, store.seat_meta(&id).ok()??))).await??;
    let mode = m.mode.clone()?;
    let (_, items, waiting, ..) = crate::perm_apply::now_of(st, seat).await.ok()?;
    // what waits to be taken away counts as gone: a raise and its way back never drop it
    let items = waiting.map_or(items, |w| items.both(&w));
    // what it can do is its mode's, less what its row has off
    let gives = crate::perm_apply::mode_items(&mode);
    Some(Now {
        provider: m.provider,
        persona: m.persona_uid.unwrap_or_default(),
        held: Held::new(&mode, items.both(&gives)),
        archived: s.state == aib_store::ARCHIVED,
    })
}

/// Write what a seat holds in both places it is kept (its mode, its permission row), with
/// nothing left waiting. Not matching: the lowest ([`crate::perm_apply::lowest_after_conflict`]).
async fn put_both(st: &AppState, seat: &str, to: &Held, action: &'static str) -> bool {
    let (store, db, id, to) = (
        st.store.clone(),
        st.messages.clone(),
        seat.to_owned(),
        to.clone(),
    );
    off(move || {
        let at = crate::sessions::now_rfc3339();
        let mode = store
            .seat_meta(&id)
            .ok()
            .flatten()
            .and_then(|m| m.mode)
            .unwrap_or_default();
        let moved = mode == to.base
            || crate::sessions::new_id("ev_").is_ok_and(|ev| {
                store
                    .set_mode(&id, &to.base, &mode, &ev, &at)
                    .is_ok_and(|w| w)
            });
        let state = aib_store::PermState {
            tpl_uid: format!("mode.{}", to.base),
            tpl_rev: 1,
            base: to.base.clone(),
            items_json: to.items.json(),
        };
        let wrote = moved
            && matches!(
                db.seat_perm_set_now(&id, &state, action, BY, &at),
                Ok(aib_store::PermWrite::Done(_))
            );
        wrote || {
            crate::perm_apply::lowest_after_conflict(&store, &db, &id, BY, &at);
            false
        }
    })
    .await
    .unwrap_or(false)
}

/// The seat holds `to` or less now, written. `false`: what it held while raised may still be
/// there, so its row does not end and the seat does not start ([`unstopped`]).
async fn put_low(st: &AppState, seat: &str, to: &Held) -> bool {
    // a folder aibd did not make takes it lower still
    let to = &crate::work_folder::fit(st, seat, to).await;
    put_both(st, seat, to, "raise_back").await
        || seat_now(st, seat).await.is_some_and(|n| n.held.within(to))
}

pub(crate) async fn open_row(st: &AppState, seat: &str) -> Result<Option<PermRaise>, ()> {
    let (db, id) = (st.messages.clone(), seat.to_owned());
    off(move || db.raise_open(&id).map_err(|_| ()))
        .await
        .unwrap_or(Err(()))
}

async fn moved(st: &AppState, was: &str, r: &PermRaise) -> bool {
    let (db, was, r) = (st.messages.clone(), was.to_owned(), r.clone());
    off(move || db.raise_move(&was, &r).unwrap_or(false))
        .await
        .unwrap_or(false)
}

/// Nothing is kept of the seat's raise but that it is to go down, when it is.
fn over_in_memory(seat: &str) {
    let mut m = mem();
    if let Some(wants) = m.remove(seat).and_then(|x| x.wants) {
        m.entry(seat.to_owned()).or_default().wants = Some(wants);
    }
}

/// The row is over, for `why`: letters go, and the event says so.
pub(crate) async fn end(st: &AppState, r: &PermRaise, why: &str) -> bool {
    let mut o = r.clone();
    o.state = "over".into();
    o.over_why = Some(why.into());
    o.over_at = Some(now());
    if !moved(st, &r.state, &o).await {
        return false;
    }
    over_in_memory(&r.seat_id);
    said(st, &o, "over", Some(why)).await;
    if let Some(words) = told_when(&r.state, why) {
        Box::pin(tell(st, &r.seat_id, &format!("{}-over", r.raise_id), words)).await;
    }
    // what waited goes now, in order and at its own pace
    tokio::spawn(crate::seat_send::redeliver(st.clone(), r.seat_id.clone()));
    true
}

/// aibd's words to a seat whose ask came to nothing, by the state it ended from and why; none
/// for one that was on (it reads [`note_for`]) or that the person said no to (told there).
pub(crate) fn told_when(state: &str, why: &str) -> Option<&'static str> {
    match (state, why) {
        ("asked", "not_answered") => Some("你提的提高權限沒有人回應,已收掉。照現在能做的繼續。"),
        ("asked" | "waiting", "perm_changed" | "seat_changed") => {
            Some("你提的提高權限作廢了:這一席的設定在那之後改過。照現在能做的繼續。")
        }
        ("waiting", "waited_too_long") => {
            Some("同意的提高權限等太久沒有換上,已作廢。照現在能做的繼續。")
        }
        ("waiting", "aibd_stopped") => {
            Some("同意的提高權限還沒換上 AIB 就關了,已作廢。要的話再提一次。")
        }
        ("waiting", "stop_unconfirmed") | ("on", "not_written" | "start_failed") => {
            Some("提高權限沒有換成,現在的權限是原本的,或比原本低。照現在能做的繼續。")
        }
        _ => None,
    }
}

/// Its higher program was not seen to stop, or the lower permission not written: shut, until
/// it is.
async fn unstopped(st: &AppState, r: &PermRaise) {
    mem().entry(r.seat_id.clone()).or_default().shut = true;
    crate::seat_token::tokens().revoke(&r.seat_id);
    let mut o = r.clone();
    o.state = "unstopped".into();
    if r.state != "unstopped" && moved(st, &r.state, &o).await {
        said(st, &o, "unstopped", None).await;
    }
}

/// A row of its own that keeps `seat` shut: it holds `held` still and goes back to `low`. An open
/// row it takes the place of (`ended`, with why) ends in the same write, so the seat is shut all
/// the while.
async fn shut_as_own(
    st: &AppState,
    seat: &str,
    ended: Option<(&PermRaise, &str)>,
    low: &Held,
    held: &Held,
) {
    *mem().entry(seat.to_owned()).or_default() = Mem {
        shut: true,
        ..Mem::default()
    };
    let Some(mut r) = crate::perm_raise_act::row(seat, low, held, "") else {
        return;
    };
    r.state = "unstopped".into();
    let (db, r2) = (st.messages.clone(), r.clone());
    let over = ended.map(|(e, why)| {
        let mut o = e.clone();
        o.state = "over".into();
        o.over_why = Some(why.to_owned());
        o.over_at = Some(now());
        (e.state.clone(), o)
    });
    let over2 = over.clone();
    let wrote = off(move || {
        over2.is_some_and(|(was, o)| db.raise_replace(&was, &o, &r2).unwrap_or(false))
            || db.raise_put(&r2).unwrap_or(false)
    })
    .await
    .unwrap_or(false);
    if !wrote {
        tracing::error!(seat, "a shut seat has no row: shut until aibd ends");
    }
    if let Some((_, o)) = over {
        said(st, &o, "over", o.over_why.as_deref()).await;
    }
    unstopped(st, &r).await;
    said(st, &r, "unstopped", None).await;
    watch(st);
}

fn runs(st: &AppState, seat: &str) -> bool {
    st.sessions
        .list()
        .iter()
        .any(|s| s.seat_id.as_deref() == Some(seat) && matches!(s.state, "running" | "pending"))
}

/// In a turn that can still end: one whose program was stopped in the middle of it is in none,
/// though its end was never said.
fn mid_turn(st: &AppState, seat: &str) -> bool {
    st.sessions.in_turn(seat) && runs(st, seat)
}

/// Whether a raise of `seat` may take effect or end at its turn's end: that stops and starts it.
pub fn waits_for_turn(seat: &str) -> bool {
    mem()
        .get(seat)
        .is_some_and(|m| m.holds.is_some() || m.wants.is_some())
}

/// The seat's turn is over (or it is not in one): a raise that waits for it takes effect now.
/// Called before anything that waits for the seat is written ([`crate::server`]).
pub async fn turn_over(st: &AppState, seat: &str) {
    let wants = mem().get_mut(seat).and_then(|m| m.wants.take());
    if let Some(w) = wants {
        go_down(st, seat, &w).await;
        return;
    }
    if holds(seat).is_none() {
        return;
    }
    if let Ok(Some(r)) = open_row(st, seat).await {
        match r.state.as_str() {
            "waiting" => take(st, r).await,
            "on" => look(st, r).await,
            _ => {}
        }
    }
}

/// The raise waiting in `r` takes effect, when nothing changed since the owner's press.
async fn take(st: &AppState, r: PermRaise) {
    let at = now();
    if !r.at.is_some_and(|a| rules::may_take(a, at)) {
        end(st, &r, "waited_too_long").await;
        return;
    }
    if mid_turn(st, &r.seat_id) {
        return;
    }
    // held by another start (an account, a model, a clear): looked at again in half a minute
    let Some(_held) = crate::revive::hold(&r.seat_id) else {
        return;
    };
    let Some(n) = seat_now(st, &r.seat_id).await else {
        end(st, &r, "seat_unread").await;
        return;
    };
    let from = Held::read(&r.from_base, &r.from_items);
    let why = if n.archived {
        Some("seat_archived")
    } else if from.as_ref() != Some(&n.held) {
        Some("perm_changed")
    } else if !signed(&r, &n.provider, &n.persona, crate::owner_ok::verify) {
        Some("seat_changed")
    } else {
        None
    };
    if let Some(why) = why {
        end(st, &r, why).await;
        return;
    }
    let (Some(from), Some(to), Some(hold)) = (
        from,
        Held::read(&r.to_base, &r.to_items),
        r.hold.as_deref().and_then(Hold::of),
    ) else {
        end(st, &r, "row_bad").await;
        return;
    };
    if !crate::seat_brand::stop_all(st, &r.seat_id).await {
        // nothing was raised: the program that may still run holds what it held
        end(st, &r, "stop_unconfirmed").await;
        return;
    }
    // the row first: an aibd that ends between the two finds it and writes the seat low
    let mut o = r.clone();
    let took = now();
    o.state = "on".into();
    o.took_at = Some(took);
    o.until = hold.until(took, o.latest);
    o.seen_at = Some(took);
    runs_out(&o, took);
    let holds_now = times(&o).is_some_and(|t| rules::stands(hold.word(), &t, took));
    if !holds_now || !moved(st, "waiting", &o).await {
        end(st, &r, "waited_too_long").await;
        started_low(st, &r).await;
        return;
    }
    if !put_both(st, &r.seat_id, &to, "raise_timed").await {
        let low = put_low(st, &r.seat_id, &from).await;
        if !low {
            unstopped(st, &o).await;
            return;
        }
        end(st, &o, "not_written").await;
        started_low(st, &r).await;
        return;
    }
    // ended between its row and its writing (a look, aibd closing): nothing would end it later
    let stands = |x: &PermRaise| x.raise_id == o.raise_id && x.state == "on";
    if !matches!(open_row(st, &r.seat_id).await, Ok(Some(x)) if stands(&x)) {
        let down = put_low(st, &r.seat_id, &from).await;
        if down {
            started_low(st, &r).await;
        } else {
            shut_as_own(st, &r.seat_id, None, &from, &to).await;
        }
        return;
    }
    let by = json!({"page": "built_in", "perm_raise": r.to_base});
    if let Err(e) = crate::revive::restart_held(st, &r.seat_id, by).await {
        tracing::warn!(seat = r.seat_id, why = ?e, "a raised seat did not start: put back");
        if !put_low(st, &r.seat_id, &from).await {
            unstopped(st, &o).await;
            return;
        }
        end(st, &o, "start_failed").await;
        started_low(st, &r).await;
        return;
    }
    said(st, &o, "on", None).await;
    let words = match o.until.and_then(|t| u64::try_from(t).ok()) {
        Some(t) => {
            let t = off(move || crate::touch::minute_of(t)).await;
            format!(
                "已提高到{},到 {},請接著做。",
                rules::mode_word(&r.to_base),
                t.unwrap_or_default()
            )
        }
        None => format!("已提高到{},請接著做。", rules::mode_word(&r.to_base)),
    };
    tell(st, &r.seat_id, &format!("{}-on", r.raise_id), &words).await;
    if hold == Hold::Always {
        // for good: nothing to come back by itself; the row keeps the way back
        end(st, &o, "kept").await;
    }
}

/// Letters wait from the owner's press on; it takes effect at once when the seat is in no turn.
pub(crate) async fn wait(st: &AppState, r: &PermRaise) {
    hold_letters(r, r.latest);
    said(st, r, "waiting", None).await;
    watch(st);
    let (st, r) = (st.clone(), r.clone());
    // boxed: a start can come back here (revive → at_start)
    tokio::spawn(async move { Box::pin(take(&st, r)).await });
}

/// The seat goes down to `to` when its turn ends (now, when it is in none). `false`: not written,
/// so it does not.
pub(crate) async fn want_lower(st: &AppState, seat: &str, to: &Held) -> bool {
    if !owe(st, seat, to, "lowered").await {
        return false;
    }
    if !mid_turn(st, seat) {
        let (st, seat) = (st.clone(), seat.to_owned());
        tokio::spawn(async move { Box::pin(turn_over(&st, &seat)).await });
    }
    true
}

/// Lower the seat to what `w` says, never up: stopped, written, started again. A raise goes on
/// unless nothing of it is left ([`rules::change_ends`]).
async fn go_down(st: &AppState, seat: &str, w: &Want) {
    let (to, why) = (&w.to, w.why.as_str());
    let (Ok(open), Some(n)) = (open_row(st, seat).await, seat_now(st, seat).await) else {
        // not read: what the person or the seat wants is kept for the next look
        mem().entry(seat.to_owned()).or_default().wants = Some(w.clone());
        watch(st);
        return;
    };
    let to = rules::lower_of(&n.held, to);
    if to == n.held && !shut(seat) {
        // down already (its raise was over first, or the page lowered it)
        paid(st, seat).await;
        return;
    }
    let Some(_held) = crate::revive::hold(seat) else {
        // another start has it: again at the next look
        mem().entry(seat.to_owned()).or_default().wants = Some(w.clone());
        watch(st);
        return;
    };
    let ran = runs(st, seat);
    let stopped = crate::seat_brand::stop_all(st, seat).await;
    // not written low counts as not stopped
    let stopped = put_low(st, seat, &to).await && stopped;
    if !stopped && open.as_ref().is_none_or(|r| r.state != "on") {
        // no raise is on (one kept for good, or the seat lowering itself): a row of its own
        // keeps it shut, over an aibd restart too
        shut_as_own(st, seat, open.as_ref().map(|r| (r, why)), &to, &n.held).await;
        paid(st, seat).await;
        return;
    }
    let on = open.filter(|r| r.state == "on");
    if let (false, Some(r)) = (stopped, &on) {
        // it still is to go down to `to`, which may be lower than where the raise began
        mem().entry(seat.to_owned()).or_default().wants = Some(w.clone());
        unstopped(st, r).await;
        return;
    }
    paid(st, seat).await;
    say_low(st, seat, &to).await;
    let ends = on.as_ref().is_some_and(|r| {
        Held::read(&r.from_base, &r.from_items).is_none_or(|b| rules::change_ends(&b, &to))
    });
    if let (Some(r), true) = (&on, ends) {
        end(st, r, why).await;
    }
    if ran && !n.archived {
        let by = json!({"aibd": "perm_raise"});
        if let Err(e) = crate::revive::restart_held(st, seat, by).await {
            tracing::warn!(seat, why = ?e, "a lowered seat stays stopped");
            if let (Some(r), true) = (&on, ends) {
                stays_stopped(st, r).await;
            }
        }
    }
}

/// 「現在收回」: a raise that is on, or one kept for good; at the turn's end, or `at_once`.
pub(crate) async fn take_back(
    st: &AppState,
    seat: &str,
    at_once: bool,
    by: &str,
) -> Result<(&'static str, Option<i64>), &'static str> {
    let open = open_row(st, seat).await.map_err(|()| "internal")?;
    let (db, id) = (st.messages.clone(), seat.to_owned());
    let r = match open.filter(|r| r.state == "on") {
        Some(r) => r,
        None => off(move || db.raise_kept(&id))
            .await
            .and_then(Result::ok)
            .flatten()
            .ok_or("raise_gone")?,
    };
    let back = Held::read(&r.from_base, &r.from_items).ok_or("internal")?;
    let n = seat_now(st, seat).await.ok_or("seat_not_found")?;
    if rules::lower_of(&n.held, &back) == n.held {
        return Err("raise_gone");
    }
    // written before it is said: an aibd that ends now takes it back at its next start
    if !owe(st, seat, &back, "taken_back").await {
        return Err("internal");
    }
    said(st, &r, "taken_back", Some(by)).await;
    if at_once || !mid_turn(st, seat) {
        Box::pin(turn_over(st, seat)).await;
        Ok(("lowered", None))
    } else {
        Ok(("at_turn_end", back_by(seat)))
    }
}

/// What the raise `r` put there when it took effect is what the seat holds now.
pub(crate) fn holds_as_put(r: &PermRaise, held: &Held) -> bool {
    Held::read(&r.to_base, &r.to_items).as_ref() == Some(held)
}

/// `on` ends and `kept`, signed for good, takes its place: the seat runs at it already, so
/// nothing restarts.
pub(crate) async fn kept(st: &AppState, on: &PermRaise, kept: PermRaise) -> bool {
    let at = now();
    let mut k = kept;
    k.state = "over".into();
    k.took_at = Some(at);
    k.over_why = Some("kept".into());
    k.over_at = Some(at);
    let (db, k2, was) = (st.messages.clone(), k.clone(), on.clone());
    let wrote = off(move || {
        let mut o = was;
        o.state = "over".into();
        o.over_why = Some("kept_after".into());
        o.over_at = Some(at);
        db.raise_replace("on", &o, &k2).unwrap_or(false)
    })
    .await
    .unwrap_or(false);
    if wrote {
        // the person's last word: it stays, whatever was to come at its turn's end
        paid(st, &k.seat_id).await;
        mem().remove(&k.seat_id);
        said(st, &k, "over", Some("kept")).await;
        tokio::spawn(crate::seat_send::redeliver(st.clone(), k.seat_id.clone()));
    }
    wrote
}

/// aibd's own fixed words to a seat, once for `key`.
pub(crate) async fn tell(st: &AppState, seat: &str, key: &str, words: &str) {
    if let Err(why) = crate::seat_send::perm_send(st, seat, words, key).await {
        tracing::info!(seat, why, "a seat was not told of its raise");
    }
}

/// The seat reads at its next turn what it is at now: as it is written ([`put_low`] may have gone
/// lower than `to` for its folder), `to` when that is not read.
async fn say_low(st: &AppState, seat: &str, to: &Held) {
    let now = seat_now(st, seat).await;
    note_low(seat, now.as_ref().map_or(to, |n| &n.held));
}

fn note_low(seat: &str, to: &Held) {
    note(
        seat,
        format!("[aibd] 你現在的權限是{}。", rules::mode_word(&to.base)),
    );
}

/// Whether no program of the seat is left: every session of it stopped, and, for one an
/// earlier aibd started (no session of it is listed here), none left behind in its folder.
async fn gone(st: &AppState, seat: &str) -> bool {
    // one whose stop was not confirmed is stopped again (stop_all only looks at such a one)
    for x in st.sessions.list() {
        if x.seat_id.as_deref() == Some(seat) && x.holds_slot {
            let (s, id) = (st.sessions.clone(), x.id.clone());
            let _ = off(move || s.stop(&id, crate::sessions::DEFAULT_GRACE)).await;
        }
    }
    crate::seat_brand::stop_all(st, seat).await
        && !crate::ghost_left::left_now(st)
            .await
            .iter()
            .any(|l| l.seat_id == seat)
}

/// Start the seat again at what it holds now (a raise that did not take effect had stopped it).
async fn started_low(st: &AppState, r: &PermRaise) -> bool {
    let by = json!({"aibd": "perm_raise"});
    if let Err(e) = crate::revive::restart_held(st, &r.seat_id, by).await {
        tracing::warn!(seat = r.seat_id, why = ?e, "the seat stays stopped");
        said(st, r, "not_started", Some("start_failed")).await;
        return false;
    }
    true
}

/// The raise ended as it should and its seat did not start again: its row says so, for the
/// page's list ([`page_list`]'s `lately`).
async fn stays_stopped(st: &AppState, r: &PermRaise) {
    let mut o = r.clone();
    o.state = "over".into();
    o.over_why = Some("not_started".into());
    o.over_at = Some(now());
    moved(st, "over", &o).await;
}

fn lowest() -> Held {
    let low = crate::perm_apply::LOWEST;
    Held::new(low, crate::perm_apply::mode_items(low))
}

/// What a raised seat goes back to: the lower of what it holds now and what it held before. A
/// row that does not read: the lowest.
fn back_of(r: &PermRaise, held: &Held) -> Held {
    Held::read(&r.from_base, &r.from_items).map_or_else(lowest, |from| rules::lower_of(held, &from))
}

/// Whether the raise in `r` holds now for the seat as it is.
fn good(r: &PermRaise, n: &Now, at: i64) -> bool {
    let hold = r.hold.as_deref().unwrap_or("");
    times(r).is_some_and(|t| rules::stands(hold, &t, at))
        && !ran_out(&r.seat_id)
        && signed(r, &n.provider, &n.persona, crate::owner_ok::verify)
}

/// The seat holds what it held before the raise in `r`, or less.
fn nothing_left(r: &PermRaise, n: &Now) -> bool {
    Held::read(&r.from_base, &r.from_items).is_some_and(|f| rules::change_ends(&f, &n.held))
}

/// One look at a raise that is on: over ⇒ back down, at once or at its turn's end (ten minutes
/// at most).
async fn look(st: &AppState, r: PermRaise) {
    let at = now();
    let Some(n) = seat_now(st, &r.seat_id).await else {
        return;
    };
    if good(&r, &n, at) {
        mem().entry(r.seat_id.clone()).or_default().over_since = None;
        let mut s = r.clone();
        s.seen_at = Some(at.max(r.seen_at.unwrap_or(at)));
        moved(st, "on", &s).await;
        // changed on the page to what it held before, or less: nothing of the raise is left
        if nothing_left(&r, &n) {
            // … or a start writes it right now: looked at again with no start under way
            let Some(_held) = crate::revive::hold(&r.seat_id) else {
                return;
            };
            let (Ok(Some(r)), Some(n)) = (
                open_row(st, &r.seat_id).await,
                seat_now(st, &r.seat_id).await,
            ) else {
                return;
            };
            if r.state == "on" && nothing_left(&r, &n) {
                end(st, &r, "lowered").await;
            }
        }
        return;
    }
    let since = {
        let mut m = mem();
        *m.entry(r.seat_id.clone())
            .or_default()
            .over_since
            .get_or_insert(at)
    };
    if rules::turn_may_finish(mid_turn(st, &r.seat_id), since, at) {
        return;
    }
    lower(st, &r, "time_over").await;
}

/// Back down now, whatever it is doing: the seat is stopped, what it held before is written
/// whether or not the stop was seen, and it starts again only when it was.
pub async fn lower(st: &AppState, r: &PermRaise, why: &str) -> bool {
    let Some(n) = seat_now(st, &r.seat_id).await else {
        unstopped(st, r).await;
        return false;
    };
    let back = back_of(r, &n.held);
    let ran = runs(st, &r.seat_id);
    let Some(_held) = crate::revive::hold(&r.seat_id) else {
        // another start has it: shut until that start comes through at_start at the lower one
        put_both(st, &r.seat_id, &back, "raise_back").await;
        unstopped(st, r).await;
        return true;
    };
    let stopped = crate::seat_brand::stop_all(st, &r.seat_id).await;
    if !put_low(st, &r.seat_id, &back).await || !stopped {
        unstopped(st, r).await;
        return false;
    }
    say_low(st, &r.seat_id, &back).await;
    end(st, r, why).await;
    if ran && !n.archived && !started_low(st, r).await {
        stays_stopped(st, r).await;
    }
    true
}

/// Every start of a seat's program asks this first ([`crate::revive`]): `Err` = it does not
/// start. `Ok(true)`: the seat's permission was written down, read it again.
pub async fn at_start(st: &AppState, seat: &str) -> Result<bool, &'static str> {
    if !read_in(st).await {
        return Err("raise_unread");
    }
    let row = match open_row(st, seat).await {
        Ok(r) => r,
        Err(()) => return Err("raise_unread"),
    };
    let wants = mem().get(seat).and_then(|m| m.wants.clone());
    if let (Some(w), false) = (wants, shut(seat)) {
        // it was to go down at the end of the turn this start follows
        return down_at_start(st, seat, row, &w).await;
    }
    let Some(r) = row else {
        return if shut(seat) {
            Err("raise_unstopped")
        } else {
            Ok(false)
        };
    };
    if r.state == "unstopped" || shut(seat) {
        // started only once the higher program is seen to be gone
        if !gone(st, seat).await {
            return Err("raise_unstopped");
        }
        let Some(n) = seat_now(st, seat).await else {
            return Err("raise_unread");
        };
        let back = owed_too(seat, back_of(&r, &n.held));
        if !put_low(st, seat, &back).await {
            return Err("raise_unstopped");
        }
        paid(st, seat).await;
        say_low(st, seat, &back).await;
        end(st, &r, "stopped_later").await;
        return Ok(true);
    }
    if r.state != "on" {
        return Ok(false);
    }
    let Some(n) = seat_now(st, seat).await else {
        return Err("raise_unread");
    };
    if good(&r, &n, now()) {
        return Ok(false);
    }
    let back = back_of(&r, &n.held);
    if !put_low(st, seat, &back).await {
        unstopped(st, &r).await;
        return Err("raise_unstopped");
    }
    say_low(st, seat, &back).await;
    end(st, &r, "time_over").await;
    Ok(true)
}

/// What a seat goes back to, and what it is to go down to: the lower of the two.
fn owed_too(seat: &str, back: Held) -> Held {
    match mem().get(seat).and_then(|m| m.wants.as_ref()) {
        Some(w) => rules::lower_of(&back, &w.to),
        None => back,
    }
}

/// A start of a seat that is to go down: written low first, its raise over with it.
async fn down_at_start(
    st: &AppState,
    seat: &str,
    row: Option<PermRaise>,
    w: &Want,
) -> Result<bool, &'static str> {
    let Some(n) = seat_now(st, seat).await else {
        return Err("raise_unread");
    };
    let row = row.filter(|r| matches!(r.state.as_str(), "on" | "parked" | "unstopped"));
    let to = rules::lower_of(&n.held, &w.to);
    let to = row
        .as_ref()
        .map_or(to.clone(), |r| rules::lower_of(&to, &back_of(r, &n.held)));
    if !put_low(st, seat, &to).await {
        return Err("raise_unstopped");
    }
    paid(st, seat).await;
    say_low(st, seat, &to).await;
    if let Some(r) = row {
        end(st, &r, &w.why).await;
    }
    Ok(true)
}

/// Every row that is not over, looked at once; whether any is left.
async fn round(st: &AppState) -> bool {
    let db = st.messages.clone();
    let Some(Ok(rows)) = off(move || db.raises_open()).await else {
        return true;
    };
    let wants: Vec<(String, i64)> = {
        let m = mem();
        // a shut one is let go by its row, and written down there
        m.iter()
            .filter(|(_, m)| !m.shut)
            .filter_map(|(s, m)| Some((s.clone(), m.wants.as_ref()?.at)))
            .collect()
    };
    for (s, since) in wants {
        if !rules::turn_may_finish(mid_turn(st, &s), since, now()) {
            turn_over(st, &s).await;
        }
    }
    for r in rows {
        match r.state.as_str() {
            "asked" if now() - r.asked_at >= rules::ASKED_SECS => {
                end(st, &r, "not_answered").await;
            }
            "waiting" => take(st, r).await,
            "on" => look(st, r).await,
            "unstopped" => again(st, &r).await,
            _ => {}
        }
    }
    let wanted = mem().values().any(|m| m.wants.is_some());
    let db = st.messages.clone();
    wanted || !matches!(off(move || db.raises_open()).await, Some(Ok(v)) if v.is_empty())
}

/// Stop it once more; seen to be gone and written low, the seat is let go.
async fn again(st: &AppState, r: &PermRaise) {
    mem().entry(r.seat_id.clone()).or_default().shut = true;
    let Some(_held) = crate::revive::hold(&r.seat_id) else {
        return;
    };
    if !gone(st, &r.seat_id).await {
        return;
    }
    let Some(n) = seat_now(st, &r.seat_id).await else {
        return;
    };
    let low = owed_too(&r.seat_id, back_of(r, &n.held));
    if put_low(st, &r.seat_id, &low).await {
        paid(st, &r.seat_id).await;
        end(st, r, "stopped_later").await;
    }
}

static LOOKS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Look every half minute while any raise is not over; with none, no timer runs.
pub fn watch(st: &AppState) {
    use std::sync::atomic::Ordering::SeqCst;
    if LOOKS.swap(true, SeqCst) {
        return;
    }
    let (st, rt) = (st.clone(), tokio::runtime::Handle::current());
    let spawned = std::thread::Builder::new()
        .name("aibd-perm-raise".into())
        .spawn(move || loop {
            let op = crate::timers::PERM_RAISE_LOOK.begin(Some(
                std::time::Instant::now() + std::time::Duration::from_secs(12 * 3600),
            ));
            while op.tick() {
                if rt.block_on(round(&st)) {
                    continue;
                }
                // one that came between the look and this is looked for once more
                LOOKS.store(false, SeqCst);
                if !rt.block_on(round(&st)) || LOOKS.swap(true, SeqCst) {
                    return;
                }
            }
        });
    if spawned.is_err() {
        LOOKS.store(false, SeqCst);
    }
}

/// The raises could not be read as aibd started ([`boot`]); asked again by [`at_start`].
static BOOT_OWED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Where aibd could not read the raises as it started: that is done before any seat starts, and
/// before a person's restart is judged by the mode the seat holds (a crash may have left it
/// high: no fingerprint is asked for a start that will be low). `false`: still not read.
pub(crate) async fn read_in(st: &AppState) -> bool {
    use std::sync::atomic::Ordering::SeqCst;
    if BOOT_OWED.load(SeqCst) {
        boot(st).await;
    }
    !BOOT_OWED.load(SeqCst)
}

/// aibd starts: before any seat does. A raise aibd closed itself goes on when all of it still
/// holds; one a crash left on is written down; one that waited is over.
pub async fn boot(st: &AppState) {
    mem().clear();
    let db = st.messages.clone();
    let read = off(move || Some((db.raises_open().ok()?, db.lowers().ok()?))).await;
    let Some(Some((rows, lowers))) = read else {
        tracing::warn!("the raises could not be read: no seat starts until they can");
        BOOT_OWED.store(true, std::sync::atomic::Ordering::SeqCst);
        return;
    };
    BOOT_OWED.store(false, std::sync::atomic::Ordering::SeqCst);
    let any = !rows.is_empty();
    // who was to go down at a turn's end that this aibd never saw: no turn is left, so now
    owed_at_start(st, &rows, lowers).await;
    for r in rows {
        // ended just now with what it was to go down to
        if matches!(open_row(st, &r.seat_id).await, Ok(None)) {
            continue;
        }
        let n = seat_now(st, &r.seat_id).await;
        match (r.state.as_str(), n) {
            ("waiting", _) => {
                end(st, &r, "aibd_stopped").await;
            }
            ("on", Some(n)) => {
                let back = back_of(&r, &n.held);
                if put_low(st, &r.seat_id, &back).await {
                    say_low(st, &r.seat_id, &back).await;
                    end(st, &r, "interrupted").await;
                } else {
                    unstopped(st, &r).await;
                }
            }
            ("parked", Some(n)) => unpark(st, &r, &n).await,
            ("unstopped", _) => {
                mem().entry(r.seat_id.clone()).or_default().shut = true;
            }
            _ => {}
        }
    }
    if any {
        watch(st);
    }
}

/// [`boot`]'s first part. One that could not be read or written is kept in memory: its next start
/// does it, and does not start before ([`at_start`]).
async fn owed_at_start(st: &AppState, rows: &[PermRaise], lowers: Vec<aib_store::PermLower>) {
    for l in lowers {
        let to = Held::read(&l.base, &l.items).unwrap_or_else(lowest);
        let w = Want {
            to,
            why: l.why,
            at: l.at,
        };
        let row = rows.iter().find(|r| r.seat_id == l.seat_id).cloned();
        let shut = row.as_ref().is_some_and(|r| r.state == "unstopped");
        mem().entry(l.seat_id.clone()).or_default().wants = Some(w.clone());
        if shut || down_at_start(st, &l.seat_id, row, &w).await.is_err() {
            watch(st);
        }
    }
}

/// A raise that does not go on: the seat holds what it held before it, or less, before its row
/// ends, whoever wrote it meanwhile.
async fn end_low(st: &AppState, r: &PermRaise, n: &Now, why: &str) {
    let back = back_of(r, &n.held);
    if n.held.within(&back) || put_low(st, &r.seat_id, &back).await {
        end(st, r, why).await;
    } else {
        unstopped(st, r).await;
    }
}

/// A raise aibd closed cleanly: on again at the lower of what was signed and what the seat
/// really held then, when nothing changed since.
async fn unpark(st: &AppState, r: &PermRaise, n: &Now) {
    let held = r
        .now_base
        .as_deref()
        .zip(r.now_items.as_deref())
        .and_then(|(b, i)| Held::read(b, i));
    let to = Held::read(&r.to_base, &r.to_items);
    let (Some(held), Some(to)) = (held, to) else {
        end_low(st, r, n, "row_bad").await;
        return;
    };
    let mut o = r.clone();
    o.state = "on".into();
    // what was written back as aibd closed is what the seat holds: nobody changed it since
    let same = back_of(r, &held) == n.held;
    if !same || n.archived || !good(&o, n, now()) {
        end_low(st, r, n, if same { "time_over" } else { "perm_changed" }).await;
        return;
    }
    if !moved(st, "parked", &o).await {
        return;
    }
    if put_both(st, &r.seat_id, &rules::lower_of(&held, &to), "raise_timed").await {
        hold_letters(r, r.until);
        runs_out(&o, now());
        said(st, &o, "on", Some("aibd_back")).await;
    } else if put_low(st, &r.seat_id, &back_of(r, &held)).await {
        end(st, &o, "not_written").await;
    } else {
        unstopped(st, &o).await;
    }
}

/// aibd closes, its sessions stopped: what each raised seat held before is written back, so an
/// older aibd or a start without this one finds it low; the raise is parked with what the seat
/// really held.
pub async fn close(st: &AppState) {
    let db = st.messages.clone();
    let Some(Ok(rows)) = off(move || db.raises_open()).await else {
        return;
    };
    for r in rows {
        match r.state.as_str() {
            "waiting" => {
                end(st, &r, "aibd_stopped").await;
            }
            "on" => {
                let Some(n) = seat_now(st, &r.seat_id).await else {
                    continue;
                };
                let back = owed_too(&r.seat_id, back_of(&r, &n.held));
                // not written low: the row stays `on`, so nothing takes the seat for one that is
                // low (the next start writes it; an older aibd is not opened on it, 001c4)
                if !put_low(st, &r.seat_id, &back).await {
                    tracing::error!(seat = r.seat_id, "a raised seat could not be written low");
                    continue;
                }
                let mut o = r.clone();
                o.state = "parked".into();
                o.now_base = Some(n.held.base.clone());
                o.now_items = Some(n.held.items.json());
                o.seen_at = Some(now());
                moved(st, "on", &o).await;
            }
            _ => {}
        }
    }
    // no turn is left: who was to go down when one ended goes now. One with a row of its own is
    // written low above, and the next start ends that row ([`owed_at_start`])
    let wants: Vec<(String, Held)> = mem()
        .iter()
        .filter_map(|(s, m)| Some((s.clone(), m.wants.as_ref()?.to.clone())))
        .collect();
    for (seat, to) in wants {
        let (Ok(None), Some(n)) = (open_row(st, &seat).await, seat_now(st, &seat).await) else {
            continue;
        };
        if put_low(st, &seat, &rules::lower_of(&n.held, &to)).await {
            paid(st, &seat).await;
        }
    }
}

/// The programs of `seat` whose stop was not confirmed, by number, for the page's card.
fn left_of(st: &AppState, seat: &str) -> Vec<u32> {
    st.sessions
        .list()
        .into_iter()
        .filter(|x| x.seat_id.as_deref() == Some(seat) && x.holds_slot)
        .flat_map(|x| match x.stop {
            Some(s) if !s.survivors.is_empty() => s.survivors,
            _ => vec![x.pid],
        })
        .collect()
}

/// How far back a card tells of other seats' letters to the one that asks.
const LETTERS_SECS: i64 = 7 * 24 * 3600;
/// How long a raise that came to nothing stays in the page's list.
const LATELY_SECS: i64 = 12 * 3600;

/// The page's list: every raise not over, and those that came to nothing lately with why. A
/// card that asks says how many letters other seats sent that seat, and which seats. `kept`: one
/// kept for good, as long as the seat holds more than before it ([`take_back`] takes it).
pub(crate) async fn page_list(st: &AppState) -> Option<Value> {
    let (db, at) = (st.messages.clone(), now());
    let (open, over, facts) = off(move || {
        let open = db.raises_open().ok()?;
        let asks = open.iter().any(|r| r.state == "asked");
        let facts = if asks {
            db.facts(Some(at - LETTERS_SECS)).ok()?
        } else {
            Vec::new()
        };
        Some((open, db.raises_over_since(at - LATELY_SECS).ok()?, facts))
    })
    .await??;
    let rows: Vec<Value> = open
        .iter()
        .map(|r| {
            let mut v = view(r, true);
            v["back_by"] = json!(back_by(&r.seat_id));
            if r.state == "asked" {
                let me = format!("seat:{}", r.seat_id);
                let from: Vec<&str> = facts
                    .iter()
                    .filter(|f| f.to_key == me)
                    .filter_map(|f| f.from_key.strip_prefix("seat:"))
                    .collect();
                let who: std::collections::BTreeSet<String> =
                    from.iter().map(|s| crate::seats::seat_code(s)).collect();
                v["letters"] = json!({"n": from.len(), "from": who, "since": at - LETTERS_SECS});
            }
            if r.state == "unstopped" {
                v["left"] = json!(left_of(st, &r.seat_id));
            }
            v
        })
        .collect();
    let mut lately: Vec<Value> = over
        .iter()
        .filter(|r| {
            !matches!(
                r.over_why.as_deref(),
                Some("kept" | "kept_after" | "refused" | "time_over" | "taken_back" | "lowered")
            )
        })
        .map(|r| {
            let mut v = view(r, true);
            v["over_at"] = json!(r.over_at);
            v
        })
        .collect();
    for v in &mut lately {
        if matches!(v["over_why"].as_str(), Some("not_started" | "start_failed")) {
            let seat = v["seat_id"].as_str().unwrap_or("").to_owned();
            v["folder_has"] = json!(folder_has(st, seat).await);
        }
    }
    let db = st.messages.clone();
    let mut kept = Vec::new();
    for r in off(move || db.raises_kept().ok()).await?? {
        let (Some(from), Some(n)) = (
            Held::read(&r.from_base, &r.from_items),
            seat_now(st, &r.seat_id).await,
        ) else {
            continue;
        };
        if !n.archived && rules::lower_of(&n.held, &from) != n.held {
            let mut v = view(&r, true);
            v["back_by"] = json!(back_by(&r.seat_id));
            kept.push(v);
        }
    }
    Some(json!({"raises": rows, "lately": lately, "kept": kept}))
}

/// The name of the file or folder that keeps the seat from starting (`CLAUDE.md`, `.claude`):
/// what it wrote or fetched while it was raised is not loaded at its old level, and nothing of
/// it is deleted, so the person has to be told what to move (afb95
/// REVIEW-DESIGN-raise-manage-r2 L1). As it is now: none once it is moved.
async fn folder_has(st: &AppState, seat: String) -> Option<String> {
    let store = st.store.clone();
    off(move || {
        let cwd = store.seat_meta(&seat).ok()??.cwd;
        let home = crate::seats::home_dir(|k| std::env::var(k).ok());
        let found = crate::seats::project_settings_in(std::path::Path::new(&cwd), home.as_deref())?;
        Some(found.file_name()?.to_string_lossy().into_owned())
    })
    .await?
}

/// What a page and the seat itself read of a seat's raise; the reason only for the page.
pub fn view(r: &PermRaise, page: bool) -> Value {
    let mut v = json!({"raise_id": r.raise_id, "seat_id": r.seat_id, "state": r.state,
        "from": r.from_base, "to": r.to_base, "hold": r.hold, "asked_at": r.asked_at,
        "at": r.at, "latest": r.latest, "took_at": r.took_at, "until": r.until,
        "over_why": r.over_why});
    if page {
        v["why"] = json!(r.why);
    }
    v
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // test code: a panic is the failure report
mod tests {
    use super::*;

    fn row(seat: &str) -> PermRaise {
        let work = Held::new("work", crate::perm_apply::mode_items("work"));
        let full = Held::new("dgrs", crate::perm_apply::mode_items("dgrs"));
        let mut r = crate::perm_raise_act::row(seat, &work, &full, "要看外面").unwrap();
        r.state = "waiting".into();
        r.words = Some("讓 18992 從開發提高到全開".into());
        r.hold = Some("30m".into());
        r.at = Some(1_000);
        r.latest = Some(1_000 + 1800 + rules::WAIT_SECS);
        r.ticket = Some("t-1".into());
        r.by = Some("page:00".into());
        let ask = ask_of(
            seat,
            "claude",
            "p1",
            &work,
            &full,
            None,
            &r.why_sha,
            "30m",
            1_000,
            r.latest,
            r.words.as_deref().unwrap(),
            "page:00".into(),
        );
        let sig = crate::owner_ok::binding("t-1", &ask);
        r.sig = Some(sig.iter().map(|b| format!("{b:02x}")).collect());
        r
    }

    /// PR29: over by the running clock, though the wall clock was put back.
    #[test]
    fn a_raise_runs_out_by_the_running_clock_too() {
        let mut r = row("seat_clock");
        assert!(!ran_out("seat_clock"), "reason: out_before_it_is_on");
        r.until = Some(5_000);
        runs_out(&r, 3_200);
        assert!(!ran_out("seat_clock"), "reason: out_at_once");
        runs_out(&r, 5_000);
        assert!(ran_out("seat_clock"), "reason: goes_on_past_its_time");
        r.until = None;
        runs_out(&r, 5_000);
        assert!(!ran_out("seat_clock"), "reason: for_good_runs_out");
        mem().remove("seat_clock");
    }

    /// The tests' own switch that makes a stop fail is called by no product code (afb95 N1).
    #[test]
    fn no_product_code_makes_a_stop_fail() {
        fn count(dir: &std::path::Path, needle: &str) -> usize {
            std::fs::read_dir(dir)
                .unwrap()
                .map(|e| e.unwrap().path())
                .map(|p| {
                    if p.is_dir() {
                        count(&p, needle)
                    } else {
                        std::fs::read_to_string(&p).map_or(0, |t| t.matches(needle).count())
                    }
                })
                .sum()
        }
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let name = concat!("stops_leave_it_running", "_for_test(");
        assert_eq!(count(&src, name), 1, "reason: called_outside_the_tests");
    }

    /// A seat that is to go down goes to the lower of the two, and a raise's end does not forget
    /// it (afb95 M2, L3).
    #[test]
    fn what_a_seat_is_to_go_down_to_outlives_its_raise() {
        let s = "seat_owed";
        let held = |b: &str| Held::new(b, crate::perm_apply::mode_items(b));
        assert_eq!(owed_too(s, held("work")), held("work"));
        mem().entry(s.to_owned()).or_default().wants = Some(Want {
            to: held("safe"),
            why: "taken_back".into(),
            at: 100,
        });
        assert_eq!(owed_too(s, held("work")), held("safe"), "reason: not_lower");
        hold_letters(&row(s), Some(9_000));
        over_in_memory(s);
        assert_eq!(holds(s), None, "reason: letters_still_wait");
        assert_eq!(
            back_by(s),
            Some(100 + rules::OVER_TURN_SECS),
            "reason: forgotten_with_its_raise"
        );
        mem().remove(s);
    }

    /// Only a seat whose raise may move at its turn's end is taken out of the one loop.
    #[test]
    fn only_a_raised_seat_has_its_turns_end_apart() {
        assert!(!waits_for_turn("seat_apart"));
        hold_letters(&row("seat_apart"), Some(9_000));
        assert!(waits_for_turn("seat_apart"), "reason: others_wait_for_it");
        *mem().get_mut("seat_apart").unwrap() = Mem {
            wants: Some(Want {
                to: lowest(),
                why: "lowered".into(),
                at: 1,
            }),
            ..Mem::default()
        };
        assert!(waits_for_turn("seat_apart"), "reason: a_lowering_not_seen");
        mem().remove("seat_apart");
    }

    /// PR2, PR12: the signature is of the row as it is and of the seat as it is; each changed
    /// alone is another ask.
    #[test]
    fn a_row_is_signed_whole() {
        let ok = |r: &PermRaise, b: &str, p: &str| signed(r, b, p, |m, s| m == s);
        let r = row("seat_signed");
        assert!(ok(&r, "claude", "p1"), "reason: own_row_not_signed");
        assert!(!ok(&r, "codex", "p1"), "reason: other_brand");
        assert!(!ok(&r, "claude", "p2"), "reason: other_persona");
        let with = |f: fn(&mut PermRaise)| {
            let mut x = r.clone();
            f(&mut x);
            ok(&x, "claude", "p1")
        };
        assert!(
            !with(|x| x.seat_id = "seat_other".into()),
            "reason: other_seat"
        );
        assert!(!with(|x| x.from_base = "safe".into()), "reason: other_from");
        assert!(!with(|x| x.to_base = "work".into()), "reason: other_to");
        assert!(
            !with(|x| x.hold = Some("always".into())),
            "reason: other_hold"
        );
        assert!(!with(|x| x.at = Some(1_001)), "reason: other_press");
        assert!(!with(|x| x.latest = Some(999_999)), "reason: other_latest");
        assert!(
            !with(|x| x.target_json = Some("{}".into())),
            "reason: other_target"
        );
        assert!(!with(|x| x.why_sha = "00".into()), "reason: other_reason");
        assert!(
            !with(|x| x.words = Some("讓 18992 重開".into())),
            "reason: other_words"
        );
        assert!(!with(|x| x.sig = None), "reason: unsigned");
    }

    /// PR15: letters wait from the press on, judged by the mode before it; what was written
    /// before the press is not kept back.
    #[test]
    fn letters_wait_from_the_press_on() {
        let s = "seat_letters_wait";
        let dgrs = Some("dgrs".to_owned());
        assert_eq!(letters_mode(s, dgrs.clone()), dgrs);
        assert!(!keeps_from(s, 5_000), "reason: kept_with_no_raise");
        hold_letters(&row(s), Some(9_000));
        assert_eq!(holds(s), Some(Some(9_000)));
        assert_eq!(
            letters_mode(s, dgrs).as_deref(),
            Some("work"),
            "reason: judged_as_raised"
        );
        assert!(keeps_from(s, 1_000), "reason: written_since_shown");
        assert!(!keeps_from(s, 999), "reason: written_before_kept");
        mem().remove(s);
    }

    /// A row that does not read is the lowest, and coming back never goes up.
    #[test]
    fn back_is_the_lower_and_an_unread_row_the_lowest() {
        let full = Held::new("dgrs", crate::perm_apply::mode_items("dgrs"));
        let safe = Held::new("safe", crate::perm_apply::mode_items("safe"));
        let mut r = row("seat_back");
        assert_eq!(back_of(&r, &full).base, "work");
        assert_eq!(back_of(&r, &safe).base, "safe", "reason: put_up_by_the_end");
        r.from_items = "not json".into();
        assert_eq!(
            back_of(&r, &full).base,
            "safe",
            "reason: unread_row_kept_high"
        );
    }

    /// The seat is told once, at its next turn, and only what is true then.
    #[test]
    fn a_seat_reads_what_it_is_back_to_once() {
        let s = "seat_note_once";
        assert_eq!(note_for(s), None);
        note_low(s, &Held::new("work", crate::perm_apply::mode_items("work")));
        let first = note_for(s).unwrap();
        assert!(first.contains("開發"), "{first}");
        note_low(s, &Held::new("safe", crate::perm_apply::mode_items("safe")));
        noted(s, &first);
        let now = note_for(s).unwrap();
        assert!(now.contains("討論"), "reason: newer_note_lost {now}");
        noted(s, &now);
        assert_eq!(note_for(s), None, "reason: told_twice");
    }

    /// PR36, PR37: each way a yes comes to nothing is said; a no is said by the press itself.
    #[test]
    fn a_seat_is_told_when_its_ask_came_to_nothing() {
        for (state, why) in [
            ("asked", "not_answered"),
            ("waiting", "perm_changed"),
            ("waiting", "seat_changed"),
            ("waiting", "waited_too_long"),
            ("waiting", "aibd_stopped"),
            ("waiting", "stop_unconfirmed"),
            ("on", "start_failed"),
            ("on", "not_written"),
        ] {
            assert!(told_when(state, why).is_some(), "reason: not_told {why}");
        }
        for (state, why) in [("asked", "refused"), ("on", "time_over"), ("on", "kept")] {
            assert_eq!(told_when(state, why), None, "reason: told_twice {why}");
        }
    }
}
