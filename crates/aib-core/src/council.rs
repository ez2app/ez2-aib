//! AI Dev Flow 2.5 遇事不決 (a council), the pure half (FLOW 乙段 2.5 做法 r3 §0, §1; aeb5c
//! r1-r3, afb95 r1/r2, 18992 r1): what a council's settings may be, how its verdict meets the
//! rulebook's exits, and how an answer's words are counted. No clock, no file, no platform:
//! `aibd::dev_flow_council` decides with these, and 2.3's cell catalog (`graph`, merged later)
//! reads the same constants for its `council` cell.
//!
//! - **The rulebook never forks** (做法 §0, 2.3 r3): 可以開工 is the cell's success (the next
//!   cell), 改了再開工 a step back to the cell the settings name (`plan` or `code`, as a review
//!   cell's 退回), 不要開工 stops the round (2.3 r2's stop: the task waits for the person).
//! - **A custom cell is never built on a council** ([`custom_base_ok`]): a custom cell is one
//!   cell with nothing inside.
//! - **Words** ([`words_ok`], afb95 r2 N1): an answer's length is its Unicode characters (a
//!   Chinese character is one) and, for English, its words split on white space; both within
//!   the limit, or the answer is refused whole (never cut).

/// The cell kind 2.3's catalog lists among its eight.
pub const KIND: &str = "council";

/// Every settings key a council takes (R29: any other is 400).
pub const SETTINGS_KEYS: [&str; 9] = [
    "question",
    "members",
    "combo",
    "max_words",
    "wait_min",
    "min_answers",
    "summarizer",
    "you_review",
    "back_to",
];

/// How many members a council asks (before an author is left out).
pub const MEMBERS_MIN: usize = 2;
pub const MEMBERS_MAX: usize = 7;
/// An answer's limit, in words (characters for Chinese).
pub const MAX_WORDS_MIN: u32 = 100;
pub const MAX_WORDS_MAX: u32 = 3000;
pub const MAX_WORDS_DEFAULT: u32 = 800;
/// How long each member is waited for, in minutes; the summary and the outside send wait as
/// long, each from its own start.
pub const WAIT_MIN_MIN: u32 = 5;
pub const WAIT_MIN_MAX: u32 = 120;
pub const WAIT_MIN_DEFAULT: u32 = 30;
/// The fewest answers a summary is made of.
pub const MIN_ANSWERS_MIN: u32 = 2;
/// The longest question the person types, in characters.
pub const QUESTION_MAX: usize = 2000;
/// The longest line a conclusion says of one member, in characters.
pub const SAID_MAX: usize = 300;
/// The most "not changed" lines a conclusion lists.
pub const NOT_CHANGED_MAX: usize = 50;

/// A conclusion's verdict (規格 10.7 三條結果).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// 可以開工.
    Go,
    /// 改了再開工.
    Revise,
    /// 不要開工.
    Stop,
}

impl Verdict {
    pub const ALL: [Verdict; 3] = [Verdict::Go, Verdict::Revise, Verdict::Stop];

    pub fn as_str(self) -> &'static str {
        match self {
            Verdict::Go => "go",
            Verdict::Revise => "revise",
            Verdict::Stop => "stop",
        }
    }

    /// The verdict written as `word`; none for another word.
    pub fn parse(word: &str) -> Option<Verdict> {
        Verdict::ALL.into_iter().find(|v| v.as_str() == word)
    }
}

/// Where 改了再開工 sends the task back (a review cell's 退回: the plan or the code).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackTo {
    Plan,
    Code,
}

impl BackTo {
    pub const ALL: [BackTo; 2] = [BackTo::Plan, BackTo::Code];
    pub const DEFAULT: BackTo = BackTo::Code;

    pub fn as_str(self) -> &'static str {
        match self {
            BackTo::Plan => "plan",
            BackTo::Code => "code",
        }
    }

    pub fn parse(word: &str) -> Option<BackTo> {
        BackTo::ALL.into_iter().find(|b| b.as_str() == word)
    }
}

/// The rulebook's exit a verdict takes (做法 §0: the rulebook never forks).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    /// The cell's success: the next cell.
    Next,
    /// Back to this cell, as a review cell's 退回.
    Back(BackTo),
    /// The round stops; the task waits for the person.
    Stop,
}

/// The exit `v` takes, `back` being the settings' `back_to`.
pub fn exit_of(v: Verdict, back: BackTo) -> Exit {
    match v {
        Verdict::Go => Exit::Next,
        Verdict::Revise => Exit::Back(back),
        Verdict::Stop => Exit::Stop,
    }
}

/// Whether a custom cell may be built on `kind` (a council: never).
pub fn custom_base_ok(kind: &str) -> bool {
    kind != KIND
}

/// An answer's length in characters (afb95 r2 N1: a Chinese character is one).
pub fn chars(text: &str) -> usize {
    text.chars().count()
}

/// Whether `text` is within `max`: its characters, and its words split on white space.
pub fn words_ok(text: &str, max: usize) -> bool {
    chars(text) <= max && text.split_whitespace().count() <= max
}

#[cfg(test)]
mod tests {
    use super::*;

    // DCN-C1 (afb95 r2 N1) a Chinese character counts one; English words count too; never cut
    #[test]
    fn words_are_characters_and_english_words_both() {
        let zh = "遇".repeat(100);
        assert!(words_ok(&zh, 100));
        assert!(
            !words_ok(&(zh.clone() + "事"), 100),
            "reason: chinese_not_counted"
        );
        assert_eq!(chars("遇事不決"), 4);
        assert!(words_ok("go on", 5));
        assert!(!words_ok("a b c", 2), "reason: words_not_counted");
    }

    // DCN-C2 (做法 §0) the three verdicts meet the three exits; a custom cell is not a council's
    #[test]
    fn a_verdict_takes_one_exit_and_no_custom_cell_is_a_council() {
        assert_eq!(exit_of(Verdict::Go, BackTo::Code), Exit::Next);
        assert_eq!(
            exit_of(Verdict::Revise, BackTo::Plan),
            Exit::Back(BackTo::Plan)
        );
        assert_eq!(exit_of(Verdict::Stop, BackTo::Plan), Exit::Stop);
        for v in Verdict::ALL {
            assert_eq!(Verdict::parse(v.as_str()), Some(v));
        }
        assert_eq!(Verdict::parse("maybe"), None);
        assert_eq!(BackTo::parse("lookback"), None);
        assert!(!custom_base_ok(KIND), "reason: custom_on_council");
        assert!(custom_base_ok("ai_step"));
        assert_eq!(SETTINGS_KEYS.len(), 9);
    }
}
