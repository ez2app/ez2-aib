//! While an AI that manages a site runs: its right is looked at again and again, the host asked, and
//! an AI whose right ended is stopped. Its tools already refuse by then ([`crate::site_bind`]); this is
//! so that it does not go on working on a site it may not touch, and the person sees why.
//!
//! Not known (the host is not reached) stops nothing at once: the tools that need the host's yes
//! refuse by themselves once the last one is too old, and a seat the host could not be read for
//! [`UNREAD_SECS`] in a row is stopped with the last round's code (5b560 / aeb5c 12-11). Only the
//! host's own no stops a seat on the round it is said.

use crate::api::AppState;
use crate::site_bind::{self, Grant, Host, Verdict};
use std::collections::{BTreeSet, HashMap};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Whether the thread is there: one for all seats, none while no such seat runs. One that fell over is
/// made again by the next start; until then each tool still looks by itself.
static ON: Mutex<bool> = Mutex::new(false);

/// Why a seat was stopped here, until it starts again; gone when aibd ends.
static WHY: Mutex<Option<HashMap<String, &'static str>>> = Mutex::new(None);

/// When (seconds) the host was first not read for a seat in this run of rounds; gone when it is
/// read, stopped or started.
static MISSED: Mutex<Option<HashMap<String, u64>>> = Mutex::new(None);

/// Fifteen minutes without the host's answer, every round: longer than sshd's longest drop of a
/// source (PerSourcePenalties max, 600 s), so a penalty alone stops no seat (5b560 12-11: cell 13
/// was stopped while sshd dropped the call). A seat that cannot reach the host cannot push to it
/// either, so waiting adds no risk.
pub const UNREAD_SECS: u64 = 15 * 60;

fn with_missed<T>(f: impl FnOnce(&mut HashMap<String, u64>) -> T) -> T {
    f(MISSED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_with(HashMap::new))
}

/// This round's code (at `now`, seconds) to stop `seat` with: the host's no at once; not known, once
/// the host was not read for [`UNREAD_SECS`] in a row, with this round's code (ez2_unreachable,
/// ez2_timeout, …: aeb5c L1); else none.
fn after(
    missed: &mut HashMap<String, u64>,
    seat: &str,
    got: &Result<Verdict, &'static str>,
    now: u64,
) -> Option<&'static str> {
    if let Some(c) = ends(got) {
        missed.remove(seat);
        return Some(c);
    }
    let code = match got {
        Ok(Verdict::Unread(c)) => *c,
        _ => {
            missed.remove(seat);
            return None;
        }
    };
    let since = *missed.entry(seat.to_owned()).or_insert(now);
    if now.saturating_sub(since) < UNREAD_SECS {
        return None;
    }
    missed.remove(seat);
    Some(code)
}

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
pub fn stop(st: &AppState, seat: &str, code: &'static str) -> bool {
    stop_after(st, seat, code, None)
}

/// [`stop`] after a host answer: its ssh exit (-1: none) and line count go in the log line, numbers
/// only (aeb5c 12-11).
fn stop_after(
    st: &AppState,
    seat: &str,
    code: &'static str,
    answer: Option<(Option<i32>, usize)>,
) -> bool {
    with_why(|w| w.insert(seat.to_owned(), code));
    match answer {
        Some((rc, lines)) => tracing::info!(
            seat_id = %seat,
            code,
            rc = rc.unwrap_or(-1),
            lines,
            "a site seat's right ended: stopped"
        ),
        None => tracing::info!(seat_id = %seat, code, "a site seat's right ended: stopped"),
    }
    let stopped = halt(st, seat);
    if !stopped {
        tracing::warn!(seat_id = %seat, code, "a site seat whose right ended could not be stopped");
    }
    stopped
}

/// The seat's windows, cards and calls end, then its program; whether that was stopped.
pub fn halt(st: &AppState, seat: &str) -> bool {
    crate::site_seat::seat_ended(seat);
    let mut all = true;
    for id in &crate::site_bind_page::sessions_of(st, seat) {
        all &= st.sessions.stop(id, crate::sessions::DEFAULT_GRACE).is_ok();
    }
    all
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

/// What the host said for each customer's card: its sites' lines, or a code; with its exit and lines.
type Said = crate::ez2_host::Answer;

/// Asks once for each customer, all at the same time: one whose host does not answer holds up no
/// other, so a round takes as long as one answer may.
fn ask_each<T: Send>(
    customers: &BTreeSet<String>,
    ask: &(dyn Fn(&str) -> T + Sync),
) -> HashMap<String, T> {
    std::thread::scope(|s| {
        let all: Vec<_> = customers
            .iter()
            .filter_map(|c| {
                let t = std::thread::Builder::new().name("site-bind-ask".into());
                Some((c, t.spawn_scoped(s, move || ask(c)).ok()?))
            })
            .collect();
        all.into_iter()
            .filter_map(|(c, t)| Some((c.clone(), t.join().ok()?)))
            .collect()
    })
}

/// The grant's site in what was said this round; a customer nobody could ask for is not known.
fn host_in(said: &HashMap<String, Said>, g: &Grant) -> Host {
    let site = match said.get(&g.customer).map(|a| &a.said) {
        Some(Ok((customer, lines))) => {
            crate::ez2_host::site_in(lines, &g.site).map(|domain| (customer.clone(), domain))
        }
        Some(Err(c)) => Err(*c),
        None => Err("ez2_unreachable"),
    };
    match site {
        Ok((customer, domain)) => Host::Lists { customer, domain },
        Err(c) => Host::No(c),
    }
}

/// A card of `customer` was removed from this computer: without another one that stands, the AIs on
/// that customer's sites are stopped now. Blocks for the stops.
pub fn card_gone(st: &AppState, customer: &str) {
    let data = crate::registry::data_of(st);
    let Err(code) = crate::ez2_host::card_of(&data, customer, crate::site_seat::now()) else {
        return;
    };
    for (seat, _) in live(st).unwrap_or_default() {
        if site_bind::of_seat(&data, &seat).is_ok_and(|k| k.grant.customer == customer) {
            stop(st, &seat, code);
        }
    }
}

/// The thread's end by a panic: the next start finds none there and begins another.
struct Gone;

impl Drop for Gone {
    fn drop(&mut self) {
        if std::thread::panicking() {
            *on() = false;
        }
    }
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
    let customers = seats
        .iter()
        .filter_map(|(seat, _)| Some(site_bind::of_seat(&data, seat).ok()?.grant.customer))
        .collect();
    let said = ask_each(&customers, &|c| {
        crate::ez2_host::card_of(&data, c, crate::site_seat::now())
            .map_or_else(crate::ez2_host::Answer::not_asked, |row| {
                crate::ez2_host::sites_answer(&data, &row.id)
            })
    });
    for (seat, provider) in seats {
        let got = site_bind::start_by(&data, &seat, &provider, &|g| host_in(&said, g));
        let now = crate::site_seat::now();
        if let Some(code) = with_missed(|m| after(m, &seat, &got, now)) {
            let answer = site_bind::of_seat(&data, &seat)
                .ok()
                .and_then(|k| said.get(&k.grant.customer))
                .map(|a| (a.rc, a.lines));
            stop_after(st, &seat, code, answer);
            rt.block_on(crate::site_seat::changed(st));
        }
    }
    true
}

/// Right after a start: a right that ended since the start was checked (`was`) stops the program
/// again; the code.
pub fn ended_meanwhile(
    st: &AppState,
    seat: &str,
    was: Option<&site_bind::Kept>,
) -> Option<&'static str> {
    let code = site_bind::still(&crate::registry::data_of(st), was).err()?;
    Some(told(code, stop(st, seat, code)))
}

/// What a start whose right ended meanwhile is answered: why, or that its program still runs.
fn told(code: &'static str, stopped: bool) -> &'static str {
    if stopped {
        code
    } else {
        site_bind::STILL_RUNS
    }
}

/// `seat`'s program was started: from now on its right is looked at every
/// [`crate::timers::SITE_BIND_WATCH`].
pub fn started(st: &AppState, seat: &str) {
    with_why(|w| w.remove(seat));
    with_missed(|m| m.remove(seat));
    let mut there = on();
    if *there {
        return;
    }
    let (st, rt) = (st.clone(), tokio::runtime::Handle::current());
    let made = std::thread::Builder::new()
        .name("site-bind-watch".into())
        .spawn(move || {
            let _gone = Gone;
            loop {
                let op = crate::timers::SITE_BIND_WATCH.begin(None);
                while op.tick() {
                    if !look(&st, &rt) {
                        return;
                    }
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

    /// The host not read: no stop until [`UNREAD_SECS`] in a row, then with the last round's code; a
    /// round it is read starts the time again; the host's no stops at once (aeb5c / 5b560 12-11).
    #[test]
    fn a_seat_is_stopped_only_after_minutes_without_the_host() {
        let mut m = HashMap::new();
        let un = |c| -> Result<Verdict, &'static str> { Ok(Verdict::Unread(c)) };
        let u = un("ez2_unreachable");
        // one seat's time is not another's: t's first round, the time after s's first one (aeb5c L1);
        // first and on a map of its own, so no other step of this test sees a shared time before it
        let mut own = HashMap::new();
        assert_eq!(after(&mut own, "s", &u, 5000), None);
        assert_eq!(
            after(&mut own, "t", &u, 5000 + UNREAD_SECS),
            None,
            "reason: counts_shared"
        );
        assert_eq!(
            after(&mut m, "s", &u, 1000),
            None,
            "reason: stopped_on_one_unread"
        );
        assert_eq!(
            after(&mut m, "s", &u, 1100),
            None,
            "reason: stopped_before_the_time"
        );
        assert_eq!(
            after(&mut m, "s", &Ok(Verdict::Same), 1200),
            None,
            "reason: same_stopped"
        );
        // read in between: the time starts again
        assert_eq!(after(&mut m, "s", &u, 1300), None);
        assert_eq!(
            after(&mut m, "s", &u, 1300 + UNREAD_SECS - 1),
            None,
            "reason: count_not_started_again"
        );
        let last = after(&mut m, "s", &un("ez2_timeout"), 1300 + UNREAD_SECS);
        assert!(last.is_some(), "reason: unread_rounds_never_stop");
        assert_eq!(last, Some("ez2_timeout"), "reason: last_code_lost");
        assert!(m.is_empty(), "reason: count_kept_after_stop");
        // the host's no stops at once, and ends the time
        assert_eq!(after(&mut m, "s", &u, 5000), None);
        assert_eq!(
            after(&mut m, "s", &Ok(Verdict::Blocked("ez2_refused")), 5001),
            Some("ez2_refused"),
            "reason: no_waits"
        );
        assert!(!m.contains_key("s"), "reason: count_kept_after_no");
        // sshd's longest drop of a source (600 s) stops nothing
        assert_eq!(after(&mut m, "p", &u, 0), None);
        assert_eq!(after(&mut m, "p", &u, 600), None, "reason: penalty_stops");
    }

    /// Exit 0 and no line is the gate's list of a card with no site: the seat's site is not on it,
    /// a no that stops the seat this round (aeb5c M1); no line and a bad exit is not known.
    #[test]
    fn an_empty_list_is_a_site_not_on_the_card() {
        let g = Grant {
            v: 1,
            id: "g".into(),
            at: 0,
            customer: "c".into(),
            site: "abcd2345".into(),
            domain: "a.example".into(),
            seat: "s".into(),
            provider: "claude".into(),
            rights: 0,
        };
        let said = |rc| {
            HashMap::from([(
                "c".to_owned(),
                crate::ez2_host::Answer::of("c".into(), vec![], rc),
            )])
        };
        assert_eq!(
            host_in(&said(Some(0)), &g),
            Host::No("site_not_on_card"),
            "reason: empty_list_unreachable"
        );
        assert_eq!(
            host_in(&said(Some(255)), &g),
            Host::No("ez2_unreachable"),
            "reason: no_answer_a_no"
        );
    }

    /// A round takes as long as one card's answer may (46 s), however many seats run.
    #[test]
    fn a_right_that_ended_is_seen_within_five_minutes() {
        let t = &crate::timers::SITE_BIND_WATCH;
        assert!(t.period.as_secs() + 2 * 46 <= 300, "reason: watch_too_slow");
    }

    /// Both are asked at the same time: each waits until it sees the other.
    #[test]
    fn one_customers_silence_holds_up_no_other() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let there = AtomicUsize::new(0);
        let customers = BTreeSet::from(["c-1".to_owned(), "c-2".to_owned()]);
        let got = ask_each(&customers, &|_| {
            there.fetch_add(1, Ordering::SeqCst);
            let t = std::time::Instant::now();
            while there.load(Ordering::SeqCst) < 2 && t.elapsed().as_secs() < 5 {
                std::thread::yield_now();
            }
            there.load(Ordering::SeqCst)
        });
        assert_eq!(got.get("c-1"), Some(&2), "reason: asked_in_turn");
        assert_eq!(got.get("c-2"), Some(&2), "reason: asked_in_turn");
        assert_eq!(there.load(Ordering::SeqCst), 2, "reason: asked_twice");
    }

    #[test]
    fn a_round_reads_each_site_from_its_customers_answer() {
        let held = crate::site_seat::Held {
            customer: "c-1".into(),
            site: "abcd2345".into(),
            domain: "shop.flower.example".into(),
        };
        let (g, _) = site_bind::offer(&held, "claude", None, "page:p".into(), 1).unwrap();
        let said = |s: Result<(String, Vec<String>), &'static str>| {
            HashMap::from([(
                "c-1".to_owned(),
                crate::ez2_host::Answer {
                    said: s,
                    rc: Some(0),
                    lines: 0,
                },
            )])
        };
        assert_eq!(
            host_in(&said(Err("site_card_expired")), &g),
            Host::No("site_card_expired")
        );
        assert_eq!(
            host_in(&said(Ok(("c-1".into(), vec![]))), &g),
            Host::No("site_not_on_card"),
            "reason: site_gone_not_seen"
        );
        let Host::No(c) = host_in(&HashMap::new(), &g) else {
            panic!("reason: unasked_taken_for_yes");
        };
        assert_eq!(site_bind::ended(c), None, "reason: unasked_stops");
    }

    #[test]
    fn a_watch_that_fell_over_is_begun_again() {
        *on() = true;
        let t: std::thread::JoinHandle<()> = std::thread::spawn(|| {
            let _gone = Gone;
            panic!("a watch that falls over (this test's own)");
        });
        assert!(t.join().is_err());
        assert!(!*on(), "reason: watch_stays_gone");
    }

    #[test]
    fn a_program_that_could_not_be_stopped_is_not_called_stopped() {
        let no = site_bind::NOT_BOUND;
        assert_eq!(told(no, true), no, "reason: why_not_told");
        assert_eq!(
            told(no, false),
            site_bind::STILL_RUNS,
            "reason: still_runs_not_told"
        );
        assert_eq!(
            site_bind::start_code(site_bind::STILL_RUNS),
            Some(site_bind::STILL_RUNS),
            "reason: still_runs_no_word"
        );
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
        let find = |s: &str| {
            seats[at..]
                .find(s)
                .expect("reason: end_on_the_way_not_seen")
        };
        let last = find("crate::site_bind::still(&data, was.as_ref())");
        let start = find("s.start_gated(Some(seat), req, asked)");
        let after = find("crate::site_bind_watch::ended_meanwhile(&st2, &id, right.as_ref())");
        assert!(
            find("crate::site_bind_args::start_refusal(") < last && last < start && start < after,
            "reason: end_on_the_way_seen_too_early"
        );
        let act = include_str!("site_seat.rs");
        let act = &act[..act.find("mod tests").unwrap()];
        assert!(
            act.contains("crate::site_bind_watch::stop(&st2, &sid2, code)"),
            "reason: no_at_a_tool_goes_on"
        );
        let cards = include_str!("ez2_host.rs");
        let remove = &cards[cards.find("pub async fn remove(").unwrap()..];
        let remove = &remove[..remove.find("host.ez2_removed").unwrap()];
        assert!(
            remove.contains("crate::site_bind_watch::card_gone(&s2, &customer)"),
            "reason: card_gone_goes_on"
        );
    }
}
