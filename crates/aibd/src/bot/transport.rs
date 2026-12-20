//! The transport interface (shared bot core plan §9): every way a bot's letters travel
//! implements the same three acts, send one letter, take what came back, and check its health.
//! The shared queue (batch 2) drives a [`Transport`]; it never knows whether the letter went as
//! a GitHub comment, an API request or to the Codex desktop app.
//!
//! What comes back is data from outside: a [`Response`] only ever becomes a line in the seat's
//! own conversation (plan §2). Nothing in it names a place, a command or a permission.
//!
//! Skeleton (batch 2 opens it): the types and signatures that the transports (GitHub mailbox,
//! API, Codex desktop) and the queue are written against.

use std::path::PathBuf;

use crate::bot::caps::Cap;

/// One earlier turn of the seat's conversation, for a transport that sends context with each
/// letter (an API keeps no conversation of its own).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Turn {
    /// True when the bot said it, false when the person did.
    pub from_bot: bool,
    pub text: String,
}

/// One letter for a bot seat, as the queue hands it to a transport.
#[derive(Clone, Debug, Default)]
pub struct Letter {
    /// The bot seat's id (`seat_…`).
    pub seat: String,
    /// The letter's id in the ledger; a reply names it.
    pub id: String,
    /// What the person wrote, within the row's `max_chars` (the queue checks).
    pub text: String,
    /// Pictures, already copied into the seat's attachment folder; a transport whose bot
    /// `sees_images` hands them over as pictures, any other names where they are.
    pub images: Vec<PathBuf>,
    /// Other files, already in the seat's attachment folder.
    pub files: Vec<PathBuf>,
    /// The most recent turns, oldest first (may be empty).
    pub history: Vec<Turn>,
}

/// What sending did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sent {
    /// The letter is out and the bot will answer on its own time (a mailbox): `remote` is the
    /// transport's own id for it (a comment id), kept so a later reply or read mark can be matched.
    Posted { remote: String },
    /// The answer came back with the request (an API): the reply's text.
    Answered { text: String },
}

/// Something a bot sent back about one letter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Response {
    /// It saw the letter (👀 or the like).
    Read { letter: String },
    /// It answered the letter.
    Reply { letter: String, text: String },
}

/// Why a send or a look did not work, in words the queue maps to the conversation's line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransportError {
    /// Its settings are missing or do not read.
    NotSet,
    /// No key or token where the settings say, or the service refused it.
    NoCredentials,
    /// The service said no (a status and its short reason); not worth retrying.
    Refused(String),
    /// The network or the service failed; worth retrying (plan §2: three times).
    Failed(String),
}

impl TransportError {
    /// Whether the queue retries.
    pub fn retry(&self) -> bool {
        matches!(self, TransportError::Failed(_))
    }
}

/// The five steps of a health check (plan §4, 1.x `aib bot ping`), in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Settings,
    Credentials,
    Send,
    Seen,
    Reply,
}

impl Step {
    /// Every step, in order.
    pub const ALL: [Step; 5] = [
        Step::Settings,
        Step::Credentials,
        Step::Send,
        Step::Seen,
        Step::Reply,
    ];

    /// The word the page reads.
    pub fn word(self) -> &'static str {
        match self {
            Step::Settings => "settings",
            Step::Credentials => "credentials",
            Step::Send => "send",
            Step::Seen => "seen",
            Step::Reply => "reply",
        }
    }
}

/// One step's result: `ok` None = not reached (an earlier step failed) or not asked yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepResult {
    pub step: Step,
    pub ok: Option<bool>,
    /// A short reason when it failed, in the page's words.
    pub why: Option<String>,
}

/// A health check's result, one entry per [`Step`] in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Health {
    pub steps: Vec<StepResult>,
}

impl Health {
    /// Every step not reached yet.
    pub fn untried() -> Self {
        Health {
            steps: Step::ALL
                .iter()
                .map(|&step| StepResult {
                    step,
                    ok: None,
                    why: None,
                })
                .collect(),
        }
    }

    /// The first step that failed, if any.
    pub fn stuck_at(&self) -> Option<&StepResult> {
        self.steps.iter().find(|s| s.ok == Some(false))
    }
}

/// A way a bot's letters travel. Calls block (curl, a socket); the queue runs them off the
/// async threads.
pub trait Transport: Send + Sync {
    /// The bot this transport carries.
    fn cap(&self) -> &'static Cap;

    /// Send one letter.
    fn send(&self, letter: &Letter) -> Result<Sent, TransportError>;

    /// What came back since the last look (replies and read marks). A transport that answers
    /// in [`Sent::Answered`] returns nothing here.
    fn poll(&self) -> Result<Vec<Response>, TransportError>;

    /// Check the five steps as far as this transport can without a person (the queue fills
    /// `Seen` and `Reply` from what it already knows when the transport cannot).
    fn health(&self) -> Health;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn health_starts_untried_and_names_the_first_failure() {
        let mut h = Health::untried();
        assert_eq!(h.steps.len(), 5);
        assert!(h.stuck_at().is_none());
        h.steps[0].ok = Some(true);
        h.steps[1].ok = Some(false);
        h.steps[1].why = Some("no_token".into());
        assert_eq!(h.stuck_at().map(|s| s.step), Some(Step::Credentials));
    }

    #[test]
    fn only_failures_retry() {
        assert!(TransportError::Failed("timeout".into()).retry());
        assert!(!TransportError::Refused("401".into()).retry());
        assert!(!TransportError::NotSet.retry() && !TransportError::NoCredentials.retry());
    }
}
