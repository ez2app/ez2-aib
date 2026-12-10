//! While an AI that manages a site runs: its right is looked at again and again, the host asked, and
//! an AI whose right ended is stopped. Its tools already refuse by then ([`crate::site_bind`]); this is
//! so that it does not go on working on a site it may not touch, and the person sees why.
//!
//! Not known (the host is not reached) stops nothing: the tools that need the host's yes refuse by
//! themselves once the last one is too old.

use crate::api::AppState;
use crate::site_bind::{self, Verdict};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Whether the thread is there: one for all seats, none while no such seat runs.
static ON: Mutex<bool> = Mutex::new(false);

/// Why a seat was stopped here, until it starts again; gone when aibd ends.
static WHY: Mutex<Option<HashMap<String, &'static str>>> = Mutex::new(None);

fn on() -> MutexGuard<'static, bool> {
    ON.lock().unwrap_or_else(PoisonError::into_inner)
}

fn with_why<T>(f: impl FnOnce(&mut HashMap<String, &'static str>) -> T) -> T {
    f(WHY
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_with(HashMap::new))
}

/// Why aibd stopped `seat`, if it did since its last start.
pub fn why(seat: &str) -> Option<&'static str> {
    with_why(|w| w.get(seat).copied())
}

/// The code the seat is stopped with; none: it goes on.
pub fn ends(v: &Result<Verdict, &'static str>) -> Option<&'static str> {
    match v {
        Ok(Verdict::Changed(_)) => Some(site_bind::CHANGED),
        Ok(Verdict::Blocked(c)) => Some(*c),
        Err(c) if *c == site_bind::NOT_BOUND => Some(*c),
        Ok(Verdict::Same | Verdict::Unread(_)) | Err(_) => None,
    }
}

/// Stops `seat` because its right ended: its windows, cards and calls, then its program. Blocks for
/// the stop.
pub fn stop(st: &AppState, seat: &str, code: &'static str) {
    with_why(|w| w.insert(seat.to_owned(), code));
    tracing::info!(seat_id = %seat, code, "a site seat's right ended: stopped");
    if !halt(st, seat) {
        tracing::warn!(seat_id = %seat, code, "a site seat whose right ended could not be stopped");
    }
}

/// The seat's windows, cards and calls end, then its program; whether that was stopped.
pub fn halt(st: &AppState, seat: &str) -> bool {
    crate::site_seat::seat_ended(seat);
    crate::site_bind_page::sessions_of(st, seat)
        .iter()
        .map(|id| st.sessions.stop(id, crate::sessions::DEFAULT_GRACE).is_ok())
        .fold(true, |all, one| all && one)
}

/// The seats with a program that manage a site, each with its brand. A store that cannot be read:
/// unknown, so the thread stays and looks again.
fn live(st: &AppState) -> Option<Vec<(String, String)>> {
    let metas = st.store.seat_metas().ok()?;
    Some(
        metas
            .into_iter()
            .filter(|m| {
                m.mode.as_deref() == Some(crate::site_seat::MODE)
                    && !crate::site_bind_page::sessions_of(st, &m.seat_id).is_empty()
            })
            .map(|m| (m.seat_id, m.provider))
            .collect(),
    )
}

/// One look at every such seat; `false`: there is none any more.
fn look(st: &AppState, rt: &tokio::runtime::Handle) -> bool {
    let seats = {
        // held while looking for seats: a start that comes now waits, then finds the thread gone and
        // begins another
        let mut on = on();
        match live(st) {
            Some(l) if l.is_empty() => {
                *on = false;
                return false;
            }
            l => l.unwrap_or_default(),
        }
    };
    let data = crate::registry::data_of(st);
    for (seat, provider) in seats {
        if let Some(code) = ends(&site_bind::start(&data, &seat, &provider)) {
            stop(st, &seat, code);
            rt.block_on(crate::site_seat::changed(st));
        }
    }
    true
}

/// `seat`'s program was started: from now on its right is looked at every
/// [`crate::timers::SITE_BIND_WATCH`].
pub fn started(st: &AppState, seat: &str) {
    with_why(|w| w.remove(seat));
    let mut there = on();
    if *there {
        return;
    }
    let (st, rt) = (st.clone(), tokio::runtime::Handle::current());
    let made = std::thread::Builder::new()
        .name("site-bind-watch".into())
        .spawn(move || loop {
            let op = crate::timers::SITE_BIND_WATCH.begin(None);
            while op.tick() {
                if !look(&st, &rt) {
                    return;
                }
            }
        });
    match made {
        Ok(_) => *there = true,
        Err(e) => tracing::warn!(error = %e, "the rights of running site seats are not looked at"),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn only_a_known_end_of_the_right_stops_a_seat() {
        assert_eq!(ends(&Ok(Verdict::Same)), None, "reason: same_stopped");
        assert_eq!(
            ends(&Ok(Verdict::Unread("ez2_unreachable"))),
            None,
            "reason: not_known_stopped"
        );
        assert_eq!(
            ends(&Ok(Verdict::Blocked("site_card_expired"))),
            Some("site_card_expired"),
            "reason: no_goes_on"
        );
        assert_eq!(
            ends(&Ok(Verdict::Changed(vec![]))),
            Some(site_bind::CHANGED),
            "reason: changed_goes_on"
        );
        assert_eq!(
            ends(&Err(site_bind::NOT_BOUND)),
            Some(site_bind::NOT_BOUND),
            "reason: unbound_goes_on"
        );
        assert_eq!(ends(&Err(site_bind::UNREAD)), None);
    }

    /// Four seats run at most; each look may ask the host once for each of them.
    #[test]
    fn a_right_that_ended_is_seen_within_five_minutes() {
        let t = &crate::timers::SITE_BIND_WATCH;
        assert!(t.period.as_secs() + 4 * 46 <= 300, "reason: watch_too_slow");
    }

    /// Every start of a site seat begins the watch, and the host's no at a tool stops the seat.
    #[test]
    fn the_watch_is_wired() {
        let seats = include_str!("seats.rs");
        let at = seats.find("pub(crate) async fn start_session(").unwrap();
        assert!(
            seats[at..].contains("crate::site_bind_watch::started(st, seat_id);"),
            "reason: start_not_watched"
        );
        let act = include_str!("site_seat.rs");
        let act = &act[..act.find("mod tests").unwrap()];
        assert!(
            act.contains("crate::site_bind_watch::stop(&st2, &sid2, code)"),
            "reason: no_at_a_tool_goes_on"
        );
    }
}
