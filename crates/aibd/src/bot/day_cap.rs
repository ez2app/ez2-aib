//! The daily letter cap of a bot that is paid by use (Andy 12-22 「三項都補」: an API such as
//! Grok's charges for every request, and its only limit was six a minute). Each API bot sends at
//! most [`per_day`] letters in any 24 hours (a rolling window, so no clock or time zone decides
//! when the day turns). The count is kept in a private file in aibd's data folder ([`FILE`]), so
//! a restart does not reset it; a file that is there and does not read stops every API bot's
//! letters until it reads again (R25, fail closed).
//!
//! At the cap a letter is not sent and not dropped: it waits in the conversation, which is told
//! once why and when the next one can go. 「長時間不限制」 ([`super::long_run`]) does not lift
//! this cap: it lifts the hourly cap of a bot whose use costs nothing per letter.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::bot::caps::Cap;
use crate::bot::limits::BY_AIBD;

/// The plugin page's shared setting: letters a day for each API bot.
pub const FIELD: &str = "api_per_day";
/// Its default: about a working day of steady use, a small bill if something loops.
pub const DEFAULT: u32 = 100;
/// The most the page takes.
pub const MAX: u32 = 1000;
/// The window, seconds.
pub const WINDOW: i64 = 86_400;
/// The file in aibd's data folder.
pub const FILE: &str = "bot-api-day.json";
/// The file is read only up to this size.
const FILE_MAX: usize = 256 * 1024;

/// Letters a day from the shared settings answer (`values.api_per_day`), else [`DEFAULT`].
pub fn per_day(shared: Option<&Value>) -> u32 {
    shared
        .and_then(|s| s["values"][FIELD].as_u64())
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| (1..=MAX).contains(n))
        .unwrap_or(DEFAULT)
}

/// When each API bot's letters went (unix seconds), the last 24 hours.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayBook {
    #[serde(default)]
    pub sent: BTreeMap<String, Vec<i64>>,
    /// The file is there and does not read: nothing goes (R25).
    #[serde(skip)]
    pub broken: bool,
}

impl DayBook {
    /// The file in `data`; empty when there is none, [`DayBook::broken`] when it does not read.
    pub fn load(data: &Path) -> Self {
        let broken = Self {
            broken: true,
            ..Self::default()
        };
        match std::fs::read(data.join(FILE)) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Ok(b) if b.len() <= FILE_MAX => serde_json::from_slice(&b).unwrap_or(broken),
            _ => broken,
        }
    }

    pub fn save(&self, data: &Path) -> std::io::Result<()> {
        let bytes = serde_json::to_vec(self).map_err(std::io::Error::other)?;
        crate::platform::write_private_file(&data.join(FILE), &bytes)
    }

    /// `bot`'s letters in the 24 hours before `now`.
    pub fn count(&self, bot: &str, now: i64) -> usize {
        self.sent
            .get(bot)
            .map_or(0, |v| v.iter().filter(|&&t| in_window(t, now)).count())
    }

    /// Whether `bot` may send one more at `now` under `per_day`.
    pub fn may_send(&self, bot: &str, per_day: u32, now: i64) -> bool {
        !self.broken && self.count(bot, now) < per_day as usize
    }

    /// A letter of `bot` went at `now`; older than the window are dropped.
    pub fn note(&mut self, bot: &str, now: i64) {
        let v = self.sent.entry(bot.to_owned()).or_default();
        v.retain(|&t| in_window(t, now));
        v.push(now);
    }

    /// When `bot` may send again: the oldest letter of the window plus 24 hours.
    pub fn next_free(&self, bot: &str, now: i64) -> Option<i64> {
        self.sent
            .get(bot)?
            .iter()
            .copied()
            .filter(|&t| in_window(t, now))
            .min()
            .map(|t| t + WINDOW)
    }
}

fn in_window(t: i64, now: i64) -> bool {
    t > 0 && t <= now && now - t < WINDOW
}

/// What the conversation is told when a letter waits for the cap: how many, and in how many
/// hours the next one goes (or that the record does not read).
pub fn cap_line(cap: &Cap, per_day: u32, wait_secs: Option<i64>) -> String {
    match wait_secs {
        Some(s) => {
            let hours = (s.max(0) + 3599) / 3600;
            format!(
                "{BY_AIBD}{} 24 小時內已送滿 {per_day} 封（每日上限，外掛頁可調），這封先排著沒有丟，大約 {hours} 小時後會自動送出。",
                cap.name
            )
        }
        None => format!(
            "{BY_AIBD}{} 的每日用量紀錄讀不到，為了不多花錢先不送，這封排著沒有丟；請到 BOT 串接外掛頁看一下。",
            cap.name
        ),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use serde_json::json;

    #[test]
    fn the_cap_is_the_pages_or_a_hundred() {
        assert_eq!(per_day(None), DEFAULT);
        assert_eq!(per_day(Some(&json!({"values": {"api_per_day": 20}}))), 20);
        for bad in [json!(0), json!(5000), json!("x"), json!(-1)] {
            assert_eq!(
                per_day(Some(&json!({"values": {"api_per_day": bad}}))),
                DEFAULT
            );
        }
    }

    #[test]
    fn the_window_is_24_hours_and_kept_on_disk() {
        let d = tempfile::tempdir().unwrap();
        let mut b = DayBook::load(d.path());
        let t0 = 1_000_000;
        for i in 0..3 {
            assert!(b.may_send("grokapi", 3, t0 + i));
            b.note("grokapi", t0 + i);
        }
        assert!(
            !b.may_send("grokapi", 3, t0 + 10),
            "reason: daily_cap_not_held"
        );
        assert!(b.may_send("other", 3, t0 + 10), "a cap per bot");
        b.save(d.path()).unwrap();
        // a restart reads it back: still full
        let b = DayBook::load(d.path());
        assert!(
            !b.may_send("grokapi", 3, t0 + 10),
            "reason: restart_resets_the_count"
        );
        assert_eq!(b.next_free("grokapi", t0 + 10), Some(t0 + WINDOW));
        // a day later the first one has left the window
        assert!(b.may_send("grokapi", 3, t0 + WINDOW));
    }

    #[test]
    fn a_record_that_does_not_read_sends_nothing() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join(FILE), b"{broken").unwrap();
        let b = DayBook::load(d.path());
        assert!(
            !b.may_send("grokapi", 1000, 1),
            "reason: broken_day_file_fails_open"
        );
    }

    #[test]
    fn the_line_says_how_long_and_that_nothing_was_dropped() {
        let cap = crate::bot::of("grokapi").unwrap();
        let l = cap_line(cap, 100, Some(3601));
        assert!(l.starts_with(BY_AIBD) && l.contains("100 封") && l.contains("2 小時"));
        assert!(l.contains("沒有丟"));
        assert!(cap_line(cap, 100, None).contains("讀不到"));
    }
}
