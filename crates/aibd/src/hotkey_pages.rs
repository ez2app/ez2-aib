//! Which page gets a system-wide key (DESIGN-rail-R2b-hotkeys r2, addendum 1): one built-in page
//! on this computer, the one a person used last. Nothing here is stored or logged: a key nobody
//! took within [`TAKE`] is gone.
//!
//! Each event stream of such a page has a random number ([`Pages::join`]), given to that page
//! alone. With it the page says when it was last used ([`Pages::used`]; also right after it
//! connects, or a page woken from sleep would never be picked) and asks for a key it was told of
//! ([`Pages::take`]); it acts only on a yes. The number is no permission: both calls also compare
//! the pairing that opened the stream.

use std::time::{Duration, Instant};

/// How long a key waits for its page to ask for it.
pub const TAKE: Duration = Duration::from_secs(3);

struct Page<T> {
    id: String,
    who: String,
    /// When a person last used it; `None` until it says so (never picked).
    used: Option<i128>,
    tx: T,
}

struct Press {
    number: String,
    page: String,
    at: Instant,
}

/// The open pages and the one key that waits, if any.
pub struct Pages<T> {
    start: Instant,
    open: Vec<Page<T>>,
    wait: Option<Press>,
    /// The last key reached no page (only this, no time: shown in the settings).
    missed: bool,
}

impl<T> Pages<T> {
    pub fn new(start: Instant) -> Self {
        Pages {
            start,
            open: Vec::new(),
            wait: None,
            missed: false,
        }
    }

    /// A stream of the built-in page opened under pairing `who`; `id` is fresh and random.
    pub fn join(&mut self, id: String, who: String, tx: T) {
        self.open.push(Page {
            id,
            who,
            used: None,
            tx,
        });
    }

    /// That stream ended.
    pub fn leave(&mut self, id: &str) {
        self.open.retain(|p| p.id != id);
    }

    /// The page says a person used it `ago` ago. `false`: no such stream under this pairing.
    pub fn used(&mut self, id: &str, who: &str, ago: Duration, now: Instant) -> bool {
        let at =
            now.saturating_duration_since(self.start).as_millis() as i128 - ago.as_millis() as i128;
        let page = self.open.iter_mut().find(|p| p.id == id && p.who == who);
        page.is_some_and(|p| {
            p.used = Some(p.used.map_or(at, |u| u.max(at)));
            true
        })
    }

    /// A key was pressed: tell the page used last, by `send` (`false`: it could not be told, the
    /// key is dropped, the stream is not). `number` is fresh and random.
    pub fn press(&mut self, number: String, now: Instant, send: impl FnOnce(&T) -> bool) -> bool {
        let page = self
            .open
            .iter()
            .filter(|p| p.used.is_some())
            .max_by_key(|p| p.used);
        self.wait = page.filter(|p| send(&p.tx)).map(|p| Press {
            number,
            page: p.id.clone(),
            at: now,
        });
        self.missed = self.wait.is_none();
        !self.missed
    }

    /// The page asks for the key it was told of: yes once, within [`TAKE`], to that page under
    /// its pairing.
    pub fn take(&mut self, id: &str, who: &str, number: &str, now: Instant) -> bool {
        let own = self.open.iter().any(|p| p.id == id && p.who == who);
        let due = self.wait.as_ref().is_some_and(|w| {
            w.page == id && w.number == number && now.saturating_duration_since(w.at) <= TAKE
        });
        if own && due {
            self.wait = None;
        }
        own && due
    }

    /// The last key was not taken in time.
    pub fn missed(&self, now: Instant) -> bool {
        self.missed
            || self
                .wait
                .as_ref()
                .is_some_and(|w| now.saturating_duration_since(w.at) > TAKE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: Duration = Duration::from_secs(1);

    fn two(now: Instant) -> Pages<&'static str> {
        let mut p = Pages::new(now);
        p.join("a".into(), "w1".into(), "A");
        p.join("b".into(), "w2".into(), "B");
        p
    }
    fn press(p: &mut Pages<&'static str>, n: &str, now: Instant) -> Vec<&'static str> {
        let mut told = Vec::new();
        p.press(n.into(), now, |t| {
            told.push(*t);
            true
        });
        told
    }

    #[test]
    fn only_the_page_used_last_is_told_and_none_before_it_says_so() {
        let t = Instant::now();
        let mut p = two(t);
        assert!(press(&mut p, "1", t).is_empty(), "reason: unused_page_told");
        assert!(p.missed(t), "reason: miss_not_said");
        // both connected just now; b was used later, though both long before aibd started
        assert!(p.used("a", "w1", S * 900, t) && p.used("b", "w2", S * 600, t));
        assert_eq!(press(&mut p, "2", t), ["B"], "reason: wrong_page");
        p.used("a", "w1", Duration::ZERO, t + S);
        // an older word does not move it back
        p.used("a", "w1", S * 5000, t + S);
        assert_eq!(press(&mut p, "3", t + S), ["A"], "reason: wrong_page later");
        p.leave("a");
        assert_eq!(press(&mut p, "4", t + S), ["B"], "reason: closed_page_told");
    }

    #[test]
    fn a_key_is_taken_once_in_time_by_its_page_under_its_pairing() {
        let t = Instant::now();
        let mut p = two(t);
        p.used("a", "w1", Duration::ZERO, t);
        press(&mut p, "n1", t);
        assert!(!p.take("b", "w2", "n1", t), "reason: other_page_took");
        assert!(!p.take("a", "w2", "n1", t), "reason: other_pairing_took");
        assert!(!p.take("a", "w1", "n0", t), "reason: old_number_took");
        assert!(p.take("a", "w1", "n1", t + TAKE), "reason: not_given");
        assert!(!p.missed(t + S * 9), "reason: miss_said_wrongly");
        assert!(!p.take("a", "w1", "n1", t), "reason: taken_twice");
        press(&mut p, "n2", t);
        let late = t + TAKE + Duration::from_millis(1);
        assert!(!p.take("a", "w1", "n2", late), "reason: taken_late");
        assert!(p.missed(late), "reason: miss_not_said late");
    }

    #[test]
    fn another_pairing_cannot_speak_for_a_page() {
        let t = Instant::now();
        let mut p = two(t);
        assert!(
            !p.used("a", "w2", Duration::ZERO, t),
            "reason: other_pairing_spoke"
        );
        assert!(
            press(&mut p, "1", t).is_empty(),
            "reason: other_pairing_spoke told"
        );
    }

    #[test]
    fn a_full_page_loses_the_key_not_its_stream() {
        let t = Instant::now();
        let mut p = two(t);
        p.used("a", "w1", Duration::ZERO, t);
        assert!(!p.press("1".into(), t, |_| false), "reason: full_said_told");
        assert!(
            p.missed(t) && !p.take("a", "w1", "1", t),
            "reason: full_kept"
        );
        assert_eq!(press(&mut p, "2", t), ["A"], "reason: full_stream_ended");
    }
}
