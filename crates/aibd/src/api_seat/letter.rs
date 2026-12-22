//! One message to an API seat, from the first request to the answer: what is asked, how often, and
//! what it may cost. Whoever sends it is behind [`Wire`].
//!
//! - Nothing is sent without a [`Permit`]: the money is held and on disk first, and what it cost
//!   takes its place before anything else is sent.
//! - The model may look at files between requests, a few times; the last request lets it use none,
//!   so it has to answer.
//! - One message costs at most a tenth of the key's month, all its requests together.
//! - Only a request that surely cost nothing is sent again by itself, and the money is held anew.

use super::chat::{body, read, Body, Line, Said, Why};
use super::files;
use super::price::Model;
use crate::vault::money::{End, How, Ledger, Permit, Sent, SpendNo};
use crate::vault::KeyId;
use serde_json::json;
use std::path::Path;
use std::time::Duration;

/// The most requests of one message.
pub const ROUNDS: u32 = 6;
/// How often one that surely cost nothing is sent again.
const AGAIN: u32 = 2;
/// The most tools done for one request, and the most their answers hold in one message.
const CALLS: usize = 4;
const GIVEN_MAX: usize = 64 * 1024;
/// No request is begun after this long.
const TIME_MAX: Duration = Duration::from_secs(600);
/// One message costs at most the cap divided by this.
const PART: u64 = 10;

/// What came back of a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Raw {
    /// How the program that sent it ended.
    pub exit: Option<i32>,
    pub status: u16,
    pub body: Vec<u8>,
}

/// What sends a request.
pub trait Wire {
    /// Send `body` with the key the permit is for, once.
    fn send(&mut self, permit: Permit, body: &Body) -> (Sent, Raw);
    /// Unix seconds, for the book.
    fn now(&self) -> u64;
    /// Since some moment that stays the same: it never goes back, whatever the clock does.
    fn since(&self) -> Duration;
    /// Wait before the `n`th time the same is sent again.
    fn wait(&mut self, n: u32);
}

/// Who is asked, and with whose money.
pub struct Letter<'a> {
    pub ledger: &'a Ledger,
    pub key: &'a KeyId,
    /// The key's cap in a month.
    pub cap: u64,
    /// The index says the key was used before ([`Ledger::book`]).
    pub used: bool,
    pub seat: &'a str,
    /// The seat's own folder.
    pub root: &'a Path,
    pub model: &'a Model,
}

/// Why there is no answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    /// The money is not there, or cannot be counted.
    Money(SpendNo),
    /// It would cost more than one message may.
    Dear { need: u64 },
    /// The conversation is too long to send.
    Long,
    /// It took too long.
    Time,
    /// It asked for tools to the last.
    Rounds,
    /// The provider gave none.
    Said(Why),
}

/// How a message ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Done {
    /// The answer, and whether it was cut.
    pub said: Result<(String, bool), Stop>,
    pub cost_micro: u64,
    /// Some of the cost was not told and the most was counted.
    pub estimated: bool,
    pub requests: u32,
}

/// Ask for the answer to `lines`.
pub fn answer(l: &Letter, wire: &mut dyn Wire, mut lines: Vec<Line>) -> Done {
    let mut d = Done {
        said: Err(Stop::Rounds),
        cost_micro: 0,
        estimated: false,
        requests: 0,
    };
    let begun = wire.since();
    let mut given = 0;
    for round in 1..=ROUNDS {
        match ask(l, wire, &lines, round == ROUNDS, begun, &mut d) {
            Err(stop) => {
                d.said = Err(stop);
                return d;
            }
            Ok(Said::Text { text, cut }) => {
                d.said = Ok((text, cut));
                return d;
            }
            Ok(Said::No(why)) => {
                d.said = Err(Stop::Said(why));
                return d;
            }
            Ok(Said::Calls(calls)) => {
                lines.push(Line::Asked(calls.clone()));
                for (i, c) in calls.iter().enumerate() {
                    let mut text = if i < CALLS {
                        files::give(l.root, c)
                    } else {
                        json!({"error": "too_many_calls"}).to_string()
                    };
                    if given + text.len() > GIVEN_MAX {
                        text = json!({"error": "no_more_this_time"}).to_string();
                    }
                    given += text.len();
                    lines.push(Line::Gave {
                        id: c.id.clone(),
                        text,
                    });
                }
            }
        }
    }
    d
}

/// One request, and again when it surely cost nothing.
fn ask(
    l: &Letter,
    wire: &mut dyn Wire,
    lines: &[Line],
    last: bool,
    begun: Duration,
    d: &mut Done,
) -> Result<Said, Stop> {
    let b = body(l.model, lines, last).ok_or(Stop::Long)?;
    let need = b.hold_micro();
    if d.cost_micro.saturating_add(need) > l.cap / PART {
        return Err(Stop::Dear { need });
    }
    let mut n = 0;
    loop {
        if wire.since().saturating_sub(begun) >= TIME_MAX {
            return Err(Stop::Time);
        }
        let permit = l
            .ledger
            .reserve(l.key, Some(l.cap), l.used, need, l.seat, wire.now())
            .map_err(Stop::Money)?;
        let (sent, raw) = wire.send(permit, &b);
        d.requests += 1;
        let r = read(raw.exit, raw.status, &raw.body, l.model.paid());
        match l.ledger.settle(sent, r.end, wire.now()) {
            Ok(s) => {
                d.cost_micro = d.cost_micro.saturating_add(s.cost_micro);
                d.estimated |= s.how == How::Estimated;
            }
            // the book has it before anything else is held ([`Ledger::settle`])
            Err(_) => {
                let cost = match r.end {
                    End::Reported(c) => c,
                    End::NotSent => 0,
                    End::Unknown | End::Byok => need,
                };
                d.cost_micro = d.cost_micro.saturating_add(cost);
                d.estimated |= matches!(r.end, End::Unknown | End::Byok);
            }
        }
        if !r.may_again() || n == AGAIN {
            return Ok(r.said);
        }
        n += 1;
        wire.wait(n);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // test code: a panic is the failure report
mod tests {
    use super::*;
    use serde_json::Value;

    const NOW: u64 = 1_798_000_000;

    /// Answers in order, and what was asked and held when each was sent.
    struct Fake {
        answers: Vec<Raw>,
        asked: Vec<Value>,
        /// What the book on disk had out at each.
        out: Vec<u64>,
        waits: Vec<u32>,
        passed: Duration,
        slow: u64,
        /// The book is spoiled while a request is out.
        breaks: bool,
        book: std::path::PathBuf,
    }

    impl Wire for Fake {
        fn send(&mut self, p: Permit, body: &Body) -> (Sent, Raw) {
            let b = std::fs::read(&self.book).expect("reason: sent_before_it_was_held");
            let b: Value = serde_json::from_slice(&b).unwrap();
            let open = b["keys"][p.key().as_str()]["open"].as_array().unwrap();
            assert_eq!(open.len(), 1, "reason: not_held_once");
            self.out.push(open[0]["hold_micro"].as_u64().unwrap());
            assert_eq!(p.hold_micro(), body.hold_micro());
            self.asked
                .push(serde_json::from_slice(body.bytes()).unwrap());
            self.passed += Duration::from_secs(self.slow);
            if self.breaks {
                crate::platform::write_private_file(&self.book, b"{").unwrap();
            }
            let raw = if self.answers.len() > 1 {
                self.answers.remove(0)
            } else {
                self.answers[0].clone()
            };
            (p.sent(), raw)
        }
        // a clock that goes back
        fn now(&self) -> u64 {
            NOW - self.passed.as_secs()
        }
        fn since(&self) -> Duration {
            self.passed
        }
        fn wait(&mut self, n: u32) {
            self.waits.push(n);
        }
    }

    fn ok(message: &Value, cost: f64) -> Raw {
        let v = json!({"choices": [{"message": message}],
            "usage": {"cost": cost, "total_tokens": 9}});
        Raw {
            exit: Some(0),
            status: 200,
            body: v.to_string().into_bytes(),
        }
    }

    fn text(cost: f64) -> Raw {
        ok(&json!({"content": "好"}), cost)
    }

    fn calls(n: usize, path: &str) -> Raw {
        let one = |i| {
            json!({"id": format!("c{i}"), "function":
                {"name": "file_read", "arguments": json!({"path": path}).to_string()}})
        };
        let all: Vec<Value> = (0..n).map(one).collect();
        ok(&json!({"content": null, "tool_calls": all}), 0.001)
    }

    fn broken(exit: i32) -> Raw {
        Raw {
            exit: Some(exit),
            status: 0,
            body: Vec::new(),
        }
    }

    fn run(cap: u64, slow: u64, answers: Vec<Raw>) -> (Done, Fake) {
        run_on(cap, slow, false, answers)
    }

    fn run_on(cap: u64, slow: u64, breaks: bool, answers: Vec<Raw>) -> (Done, Fake) {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap().join("seat");
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("a.txt"), "檔案裡的字").unwrap();
        std::fs::write(root.join("long.txt"), "a".repeat(200_000)).unwrap();
        let book = d.path().join("spend.json");
        let ledger = Ledger::new(&book);
        let key = KeyId::parse("vk_0123456789abcdef").unwrap();
        let model = Model {
            id: "a/b".into(),
            name: "B".into(),
            in_pico: 1_000_000,
            out_pico: 1_000_000,
            request_pico: 0,
            search_pico: 0,
            context: None,
            tools: true,
        };
        let l = Letter {
            ledger: &ledger,
            key: &key,
            cap,
            used: false,
            seat: "seat_a",
            root: &root,
            model: &model,
        };
        let mut f = Fake {
            answers,
            asked: Vec::new(),
            out: Vec::new(),
            waits: Vec::new(),
            passed: Duration::ZERO,
            slow,
            breaks,
            book,
        };
        let done = answer(&l, &mut f, vec![Line::To("hi".into())]);
        if let Ok(b) = ledger.book(true) {
            let a = &b.keys[&key];
            assert!(a.open.is_empty(), "reason: still_held");
            assert_eq!(a.settled_micro, done.cost_micro, "reason: counted_wrong");
        }
        (done, f)
    }

    #[test]
    fn a_plain_answer_is_one_request_held_for_and_counted() {
        let (d, f) = run(10_000_000, 1, vec![text(0.002)]);
        assert_eq!(
            d,
            Done {
                said: Ok(("好".into(), false)),
                cost_micro: 2_000,
                estimated: false,
                requests: 1
            }
        );
        assert!(f.out[0] > 2_000);
        assert_eq!(f.asked[0]["messages"][0]["content"], "hi");
    }

    #[test]
    fn it_may_look_at_files_and_must_answer_in_the_end() {
        let (d, f) = run(10_000_000, 1, vec![calls(1, "a.txt"), text(0.001)]);
        assert!(d.said.is_ok());
        assert_eq!((d.requests, d.cost_micro), (2, 2_000));
        let gave = f.asked[1]["messages"][2]["content"].as_str().unwrap();
        assert!(gave.contains("檔案裡的字"), "reason: not_given {gave}");
        // it asks for tools for ever
        let (d, f) = run(10_000_000, 1, vec![calls(1, "a.txt")]);
        assert_eq!(d.said, Err(Stop::Rounds));
        assert_eq!(d.requests, 6, "reason: no_end");
        let may = |v: &Value| v["tool_choice"] == "auto";
        assert!(f.asked[..5].iter().all(may));
        assert!(!may(&f.asked[5]), "reason: tools_to_the_last");
    }

    #[test]
    fn what_tools_give_has_an_end() {
        let twice = vec![calls(6, "long.txt"), calls(3, "long.txt"), text(0.001)];
        let (_, f) = run(10_000_000, 1, twice);
        let gave: Vec<&str> = f.asked[2]["messages"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|m| m["role"] == "tool")
            .map(|m| m["content"].as_str().unwrap())
            .collect();
        assert_eq!(gave.len(), 9, "reason: one_not_answered");
        assert!(gave[4].contains("too_many_calls") && gave[5].contains("too_many_calls"));
        let all: usize = gave.iter().map(|g| g.len()).sum();
        assert!(all <= GIVEN_MAX + 300, "reason: too_much {all}");
        assert!(gave[3].len() > 9_000);
        assert!(gave[8].len() < 99, "reason: goes_on_giving");
    }

    #[test]
    fn only_what_surely_cost_nothing_is_sent_again() {
        let (d, f) = run(10_000_000, 1, vec![broken(7), broken(6), text(0.001)]);
        assert!(d.said.is_ok(), "reason: given_up");
        assert_eq!((d.requests, d.cost_micro), (3, 1_000));
        assert_eq!(f.waits, [1, 2]);
        let (d, _) = run(10_000_000, 1, vec![broken(7)]);
        assert_eq!(d.requests, 3, "reason: for_ever");
        assert_eq!(
            (d.said, d.cost_micro),
            (Err(Stop::Said(Why::Offline)), 0),
            "reason: charged_for_nothing"
        );
        let (d, f) = run(10_000_000, 1, vec![broken(28), text(0.001)]);
        assert_eq!(d.requests, 1, "reason: sent_twice");
        assert_eq!(d.said, Err(Stop::Said(Why::Unknown)));
        assert_eq!((d.cost_micro, d.estimated), (f.out[0], true));
    }

    #[test]
    fn one_message_costs_at_most_a_tenth_of_the_month() {
        let first = run(10_000_000, 1, vec![text(0.001)]).1.out[0];
        let (d, _) = run(first * 10, 1, vec![text(0.001)]);
        assert!(d.said.is_ok(), "reason: exactly_a_tenth_refused");
        let (d, f) = run(first * 10 - 1, 1, vec![text(0.001)]);
        assert_eq!(d.said, Err(Stop::Dear { need: first }));
        assert!(f.asked.is_empty(), "reason: sent");
        // the first fits, the second with it does not
        let (d, f) = run(first * 11, 1, vec![calls(1, "a.txt"), text(0.001)]);
        assert!(
            matches!(d.said, Err(Stop::Dear { .. })),
            "reason: only_the_last_counted"
        );
        assert_eq!(f.asked.len(), 1);
    }

    #[test]
    fn it_ends_after_ten_minutes() {
        let (d, _) = run(10_000_000, 300, vec![calls(1, "a.txt")]);
        assert_eq!((d.said, d.requests), (Err(Stop::Time), 2));
    }

    #[test]
    fn a_cost_that_cannot_be_written_ends_it() {
        let (d, f) = run_on(10_000_000, 1, true, vec![calls(1, "a.txt"), text(0.001)]);
        assert_eq!(d.said, Err(Stop::Money(SpendNo::BookUnread)));
        assert_eq!(f.asked.len(), 1, "reason: goes_on");
        assert_eq!(d.cost_micro, 1_000, "reason: cost_not_told");
        // what was said is not lost
        let (d, _) = run_on(10_000_000, 1, true, vec![text(0.001)]);
        assert!(d.said.is_ok());
    }

    #[test]
    fn a_key_that_stopped_meanwhile_sends_no_more() {
        // more than was held
        let r = ok(
            &json!({"tool_calls": [{"id": "c", "function": {"name": "x", "arguments": ""}}]}),
            0.5,
        );
        let (d, _) = run(100_000_000, 1, vec![r, text(0.001)]);
        assert_eq!(
            d.said,
            Err(Stop::Money(SpendNo::Paused(
                crate::vault::money::Pause::OverHold
            )))
        );
        assert_eq!((d.requests, d.cost_micro), (1, 500_000));
    }
}
