//! `needs.changed {rev, total, unread}`: told to the owner's page when [`crate::needs`]' list is
//! another one, so that the page never asks on a timer.
//!
//! - **Only while asked for by name**: a stream that names [`EVENT`] in `types=`, of the owner's
//!   page. One that takes every type is a page from before this, which would not read it: it
//!   costs nothing. With nobody listening nothing here runs.
//! - **No poll**: it waits, with no time out, for a stored event ([`crate::events_push::woke`])
//!   or a [`touch`] by what no event is stored of (an owner's window, a held connection, a turn
//!   that ended). What comes together is read once, [`crate::timers::NEEDS_SETTLE`] later.
//! - Only a list with another `rev` is told, and once as the looking starts; the notice holds
//!   counts and codes, no word.
//! - A page opens its stream first and reads the list after: then no change is missed.
//! - The queue for the owner's finger is folders another program writes: its own listing
//!   ([`crate::consent_pending`]) runs while this listens, and touches when they changed.
//! - A deadline that passes is no change to tell: the page has the time (`look_again_at`).

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};

use serde_json::{json, Value};

use crate::api::AppState;

/// The pushed event's type.
pub const EVENT: &str = "needs.changed";
/// How many notices a stream may hold: only the last one matters.
const BUFFER: usize = 8;
const PAGE: u32 = 500;

static LISTENERS: AtomicUsize = AtomicUsize::new(0);
static RUNNING: AtomicBool = AtomicBool::new(false);

/// What woke the thread since it last looked.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Woken {
    /// Something was stored: it may be of another kind altogether.
    wrote: bool,
    /// Something that changes the list for sure, or the end of listening.
    touched: bool,
}

static WOKEN: (Mutex<Woken>, Condvar) = (
    Mutex::new(Woken {
        wrote: false,
        touched: false,
    }),
    Condvar::new(),
);

fn wake(f: impl FnOnce(&mut Woken)) {
    let mut g = WOKEN.0.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut g);
    drop(g);
    WOKEN.1.notify_all();
}

fn listened() -> bool {
    LISTENERS.load(Ordering::SeqCst) > 0
}

/// How many streams listen now.
pub fn listeners() -> usize {
    LISTENERS.load(Ordering::SeqCst)
}

/// The list may be another now, and no stored event says so.
pub fn touch() {
    if listened() {
        wake(|w| w.touched = true);
    }
}

/// Something was stored (called after every write: with nobody listening, one atomic read).
pub fn wrote() {
    if listened() {
        wake(|w| w.wrote = true);
    }
}

fn tx() -> &'static tokio::sync::broadcast::Sender<Value> {
    static T: OnceLock<tokio::sync::broadcast::Sender<Value>> = OnceLock::new();
    T.get_or_init(|| tokio::sync::broadcast::channel(BUFFER).0)
}

/// A stream's receiver of the notices (`{type, payload}`).
pub fn subscribe() -> tokio::sync::broadcast::Receiver<Value> {
    tx().subscribe()
}

/// A stored event that may begin or end something in the list. The words a seat writes and
/// reads, and its programs' output, never do: a busy seat writes many of those.
pub fn may_change(kind: &str) -> bool {
    let of = [
        "seat.",
        "session.",
        "account.",
        "decision.",
        "slot.",
        "dev_flow.",
        "persona_propose.",
        "owner.",
        "net.",
        "site_window.",
    ];
    let never = ["session.output", "seat.input", "seat.message", "seat.usage"];
    of.iter().any(|p| kind.starts_with(p)) && !never.iter().any(|p| kind.starts_with(p))
}

/// A page's stream listening, counted while it is held; the approval queue's listing runs with
/// it, since a request there is told by nothing else.
pub struct Listening {
    _consent: crate::consent_pending::Listening,
}

impl Listening {
    pub fn start(st: &AppState) -> Listening {
        LISTENERS.fetch_add(1, Ordering::SeqCst);
        ensure_started(st);
        Listening {
            _consent: crate::consent_pending::Listening::start(),
        }
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        if LISTENERS.fetch_sub(1, Ordering::SeqCst) == 1 {
            // the thread waits with no time out: it ends by being told
            wake(|w| w.touched = true);
        }
    }
}

/// The thread is over, however it ended.
struct Ends;

impl Drop for Ends {
    fn drop(&mut self) {
        RUNNING.store(false, Ordering::SeqCst);
    }
}

fn ensure_started(st: &AppState) {
    if !listened() || RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    let mine = st.clone();
    let spawned = std::thread::Builder::new()
        .name("aibd-needs".into())
        .spawn(move || {
            {
                let _ends = Ends;
                watch(&mine);
            }
            // a page that came while this ended found it running: look once more
            if listened() {
                ensure_started(&mine);
            }
        });
    if spawned.is_err() {
        RUNNING.store(false, Ordering::SeqCst);
        tracing::error!("needs: could not start the thread");
    }
}

/// Waits until something woke it, then takes what did.
fn next_wake() -> Woken {
    let g = WOKEN.0.lock().unwrap_or_else(|e| e.into_inner());
    let mut g = WOKEN
        .1
        .wait_while(g, |w| *w == Woken::default())
        .unwrap_or_else(|e| e.into_inner());
    std::mem::take(&mut *g)
}

/// Whether an event stored after `seq` may change the list, and the newest seq there is. What
/// cannot be read may.
fn stored_since(st: &AppState, seq: &mut i64) -> bool {
    loop {
        let Ok(new) = st.store.events_after(*seq, PAGE) else {
            return true;
        };
        let n = new.len();
        let mut may = false;
        for e in new {
            *seq = e.global_seq;
            may |= may_change(&e.event_type);
        }
        if may {
            // the rest is taken with it
            *seq = st.store.latest_seq().unwrap_or(*seq).max(*seq);
            return true;
        }
        if n < PAGE as usize {
            return false;
        }
    }
}

fn notice(l: &super::Listed, rev: &str) -> Value {
    json!({
        "type": EVENT,
        "payload": {"rev": rev, "total": l.needs.len(), "unread": l.unread},
    })
}

fn watch(st: &AppState) {
    let mut seq = st.store.latest_seq().unwrap_or(0);
    // told once at the start: what changed between the page's own read and this one is not lost
    // (a page whose `rev` is the same does nothing)
    let first = super::now_for(st, None).0;
    let mut last = first.rev();
    let _ = tx().send(notice(&first, &last));
    while listened() {
        let mut woken = next_wake();
        if !listened() {
            return;
        }
        let op = crate::timers::NEEDS_SETTLE.begin(None);
        op.tick();
        drop(op);
        // what came meanwhile is of the same round
        {
            let mut g = WOKEN.0.lock().unwrap_or_else(|e| e.into_inner());
            let more = std::mem::take(&mut *g);
            woken.wrote |= more.wrote;
            woken.touched |= more.touched;
        }
        let stored = woken.wrote && stored_since(st, &mut seq);
        if !woken.touched && !stored {
            continue;
        }
        let now = super::now_for(st, None).0;
        let rev = now.rev();
        if rev != last {
            let _ = tx().send(notice(&now, &rev));
            last = rev;
        }
    }
}

/// Whether `c`'s stream may be told now: asked as it opens and again before each notice, as the
/// approval queue's are ([`crate::consent_pending::still_pushed_to`]).
pub async fn may_hear(c: &crate::guard::Caller, pairing: Option<&crate::pairing::Pairing>) -> bool {
    crate::consent_pending::still_pushed_to(c, pairing).await
}

#[cfg(test)]
mod tests {
    use super::*;

    // NDP1 every event one of the kinds is read from may change the list; a seat's talk may not
    #[test]
    fn what_a_kind_is_told_by_wakes_the_list_and_talk_does_not() {
        for k in [
            "seat.now",
            "seat.asked",
            "decision.answered",
            "slot.dismissed",
            "slot.restored",
            "seat.merge_conflict",
            "seat.merged_back",
            crate::perm_raise::EVENT,
            crate::site_seat::EVENT,
            "persona_propose.asked",
            "dev_flow.council_wait",
            "session.exited",
            "session.started",
            "seat.turn_failed",
            "account.started",
            crate::owner_ok::OWNER_ANSWER,
            "net.card_answered",
        ] {
            assert!(may_change(k), "reason: missed_{k}");
        }
        for k in [
            "session.output",
            "session.output_segment",
            "seat.input",
            "seat.message",
            "message.sent",
            "thread.posted",
        ] {
            assert!(!may_change(k), "reason: woken_by_{k}");
        }
    }
}
