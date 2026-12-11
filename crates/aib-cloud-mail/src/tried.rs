//! What is known of one mail to one owner. The record is written and on the disk BEFORE the mail goes
//! out: if it cannot be written nothing is sent, and a sender killed after sending waits for the next
//! gap instead of sending every minute (afb95 L1).
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const MAX_BYTES: u64 = 1024;
const MIN: i64 = 60;
/// after the 1st, 2nd, 3rd, 4th and every later try
const GAPS: [i64; 4] = [MIN, 5 * MIN, 15 * MIN, 60 * MIN];
pub const HOLD: i64 = 60 * MIN;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    /// about to send, or killed while sending
    Sending,
    /// a passing trouble: the gaps above
    Retry,
    /// a person has to look; tried once an hour meanwhile
    Hold,
    /// the record could not be read: nothing for an hour, then as if never sent
    Lost,
    Sent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tried {
    pub v: u8,
    pub state: State,
    /// how many times it was about to be sent
    pub n: u32,
    /// seconds since 1970, of the last time
    pub at: i64,
    /// the result word, or the message id once sent
    pub why: String,
}

/// The record's file name. Not the owner's place in the list: the list may change between two rounds.
pub fn name(op: &str, address: &str) -> String {
    let mut h = Sha256::new();
    h.update(op.as_bytes());
    h.update(b"\n");
    h.update(address.as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

impl Tried {
    pub fn read(bytes: &[u8], now: i64) -> Option<Tried> {
        let t: Tried = serde_json::from_slice(bytes).ok()?;
        // a time that has not been yet would hold the mail back for ever
        (t.v == 1 && t.at >= 0 && t.at <= now + MIN).then_some(t)
    }

    pub fn lost(now: i64) -> Tried {
        Tried {
            v: 1,
            state: State::Lost,
            n: 0,
            at: now,
            why: "record-not-read".into(),
        }
    }

    pub fn next(before: Option<&Tried>, now: i64) -> Tried {
        Tried {
            v: 1,
            state: State::Sending,
            n: before.map_or(0, |t| t.n).saturating_add(1),
            at: now,
            why: String::new(),
        }
    }

    pub fn due(&self, now: i64) -> bool {
        let gap = match self.state {
            State::Sent => return false,
            State::Hold | State::Lost => HOLD,
            State::Sending | State::Retry => {
                let i = usize::try_from(self.n.saturating_sub(1)).unwrap_or(usize::MAX);
                GAPS.get(i).copied().unwrap_or(HOLD)
            }
        };
        now >= self.at.saturating_add(gap)
    }

    /// Someone should look, for as long as it stays like this.
    pub fn alerts(&self) -> bool {
        matches!(self.state, State::Hold | State::Lost)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gaps_are_1_5_15_60_60_minutes() {
        for (n, min) in [(1, 1), (2, 5), (3, 15), (4, 60), (5, 60), (4000, 60)] {
            for state in [State::Sending, State::Retry] {
                let t = Tried {
                    v: 1,
                    state,
                    n,
                    at: 1000,
                    why: String::new(),
                };
                assert!(!t.due(1000 + min * 60 - 1), "{n}");
                assert!(t.due(1000 + min * 60), "{n}");
            }
        }
    }

    #[test]
    fn sent_is_never_due_and_hold_and_lost_once_an_hour() {
        let t = |state| Tried {
            v: 1,
            state,
            n: 1,
            at: 0,
            why: String::new(),
        };
        assert!(!t(State::Sent).due(i64::MAX));
        for s in [State::Hold, State::Lost] {
            assert!(!t(s).due(3599) && t(s).due(3600) && t(s).alerts());
        }
    }

    #[test]
    fn a_record_from_the_future_or_with_more_in_it_is_not_read() {
        let t = Tried {
            v: 1,
            state: State::Retry,
            n: 1,
            at: 5000,
            why: String::new(),
        };
        let b = serde_json::to_vec(&t).unwrap();
        assert_eq!(Tried::read(&b, 5000), Some(t));
        assert_eq!(Tried::read(&b, 4000), None);
        assert_eq!(
            Tried::read(
                br#"{"v":1,"state":"sent","n":1,"at":1,"why":"","x":1}"#,
                5000
            ),
            None
        );
        assert_eq!(Tried::read(b"", 5000), None);
    }

    #[test]
    fn the_name_is_of_the_operation_and_the_address() {
        assert_eq!(name("a", "b").len(), 64);
        assert_ne!(name("a", "b"), name("a", "c"));
        assert_ne!(name("a", "b"), name("c", "b"));
    }
}
