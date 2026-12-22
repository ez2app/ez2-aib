//! The loop guard (Andy 12-20, with 「長時間不限制」): when bots answer each other in a thread with
//! no person in between, aibd pauses the seat and says so in its conversation, even while the
//! seat's switch ([`super::long_run`]) lets it ignore the per-hour cap. A paused seat sends no
//! letter until the person presses 「繼續」 on the plugin page (act `bot_resume`); nothing
//! resumes it on its own.
//!
//! [`looping`] reads only who spoke and when, never the text, so a reply cannot talk its way
//! past it. Who calls it: whatever routes a bot's reply into a thread (the minute loop and the
//! queue; batch 7's line wires the call, see [`check`]).

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// Bot turns in a row with no person in between that count as a loop.
pub const RUN: usize = 8;
/// Or this many bot turns in a row inside [`BURST_SECS`].
pub const BURST: usize = 5;
pub const BURST_SECS: i64 = 120;
/// How many of a thread's newest posts are read to tell (more than [`RUN`]).
pub const LOOK_BACK: u32 = 20;
/// The pause file in aibd's data folder.
pub const FILE: &str = "bot-paused.json";

/// One turn of a thread, oldest first: whether a bot said it, and when (unix seconds).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Turn {
    pub from_bot: bool,
    pub at: i64,
}

/// One post as a turn: `sender_kind` as the thread wrote it. Only a person's post (`human`)
/// breaks a run; a seat's (an AI seat or a bot seat), aibd's own (`system`) and one with no mark
/// all count as no person (Andy 12-22; unreadable counts as no person, R25).
pub fn turn_of(sender_kind: Option<&str>, at: i64) -> Turn {
    Turn {
        from_bot: sender_kind != Some("human"),
        at,
    }
}

/// Whether the newest turns are bots answering each other: [`RUN`] bot turns since the last
/// person's, or [`BURST`] of them inside [`BURST_SECS`].
pub fn looping(turns: &[Turn]) -> bool {
    let run: Vec<i64> = turns
        .iter()
        .rev()
        .take_while(|t| t.from_bot)
        .map(|t| t.at)
        .collect();
    if run.len() >= RUN {
        return true;
    }
    // `run` is newest first: any BURST consecutive ones spanning at most BURST_SECS
    run.windows(BURST)
        .any(|w| w[0].saturating_sub(w[BURST - 1]) <= BURST_SECS)
}

/// The pause line (`{name}`: the bot's product name; glossary `ui.bot.loop_paused`).
pub const PAUSE_ZH: &str = "偵測到 bot 之間連續互相回覆、中間沒有人說話，已先暫停 {name}。看過對話後，到「BOT 串接」外掛頁按「繼續」。";
pub const PAUSE_EN: &str = "Bots kept answering each other with no person in between, so {name} is paused. After reading the conversation, press 「繼續」 (Continue) on the BOT 串接 plugin page.";
pub const PAUSE_JA: &str = "bot 同士が人を挟まずに返信し続けたため、{name} を一時停止しました。会話を確認したら、「BOT 串接」プラグインのページで「繼續」(続ける)を押してください。";
pub const PAUSE_KO: &str = "bot끼리 사람 없이 계속 서로 답해서 {name}을(를) 일시 정지했습니다. 대화를 확인한 뒤 「BOT 串接」 플러그인 페이지에서 「繼續」(계속)를 누르세요.";

/// The line said in the seat's conversation when it is paused (zh-TW).
pub fn pause_line(name: &str) -> String {
    pause_line_in("zh-TW", name)
}

/// The pause line in the page's language (`lang`: `en`, `ja`, `ko`; anything else zh-TW).
pub fn pause_line_in(lang: &str, name: &str) -> String {
    let w = match lang {
        "en" => PAUSE_EN,
        "ja" => PAUSE_JA,
        "ko" => PAUSE_KO,
        _ => PAUSE_ZH,
    };
    w.replace("{name}", name)
}

/// One paused seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pause {
    /// The bot word of the seat.
    pub bot: String,
    /// When it was paused, unix seconds.
    pub since: i64,
}

/// Read, changed and written as one: the carriers' threads and the page's 「繼續」 all write it.
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The paused seats, by seat id; a private file in aibd's data folder.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Paused {
    #[serde(default)]
    pub seats: BTreeMap<String, Pause>,
    /// When the person last pressed 「繼續」 for a seat, unix seconds: the turns up to then were
    /// looked at already, so they do not pause it again on the next reply.
    #[serde(default)]
    pub resumed: BTreeMap<String, i64>,
    /// The file is there and does not read: every seat counts as paused (R25, fail closed).
    #[serde(skip)]
    pub broken: bool,
}

impl Paused {
    /// The file in `data`; none paused when there is none. A file that is there and does not
    /// read pauses every seat ([`Paused::broken`]) until it reads again or the person removes it.
    pub fn load(data: &Path) -> Self {
        let broken = Self {
            broken: true,
            ..Self::default()
        };
        match std::fs::read(data.join(FILE)) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Ok(b) if b.len() <= 64 * 1024 => serde_json::from_slice(&b).unwrap_or(broken),
            _ => broken,
        }
    }

    pub fn save(&self, data: &Path) -> std::io::Result<()> {
        let bytes = serde_json::to_vec(self).map_err(std::io::Error::other)?;
        crate::platform::write_private_file(&data.join(FILE), &bytes)
    }

    pub fn is_paused(&self, seat: &str) -> bool {
        self.broken || self.seats.contains_key(seat)
    }

    /// The seats of `bot` that are paused, oldest first.
    pub fn of_bot(&self, bot: &str) -> Vec<(&str, i64)> {
        let mut v: Vec<(&str, i64)> = self
            .seats
            .iter()
            .filter(|(_, p)| p.bot == bot)
            .map(|(s, p)| (s.as_str(), p.since))
            .collect();
        v.sort_by_key(|&(_, t)| t);
        v
    }
}

/// Look at a seat's thread after a bot's turn; when it is looping, pause the seat (kept on
/// disk) and answer the line to say in its conversation. A seat already paused answers none.
pub fn check(
    data: &Path,
    seat: &str,
    bot: &str,
    name: &str,
    turns: &[Turn],
    now: i64,
) -> std::io::Result<Option<String>> {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut p = Paused::load(data);
    if p.is_paused(seat) {
        // already paused, or the file does not read (everything counts as paused; not rewritten)
        return Ok(None);
    }
    // only what was said after the person's last 「繼續」 for this seat
    let after = p.resumed.get(seat).copied().unwrap_or(i64::MIN);
    let fresh: Vec<Turn> = turns.iter().copied().filter(|t| t.at > after).collect();
    if !looping(&fresh) {
        return Ok(None);
    }
    p.seats.insert(
        seat.to_owned(),
        Pause {
            bot: bot.to_owned(),
            since: now,
        },
    );
    p.save(data)?;
    Ok(Some(pause_line(name)))
}

/// The person's 「繼續」: the seat sends again. Whether it was paused.
pub fn resume(data: &Path, seat: &str) -> std::io::Result<bool> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
    resume_at(data, seat, now)
}

/// [`resume`] at `now` (unix seconds): the turns up to `now` no longer count for this seat.
pub fn resume_at(data: &Path, seat: &str, now: i64) -> std::io::Result<bool> {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut p = Paused::load(data);
    if p.broken {
        return Err(std::io::Error::other("bot-paused.json does not read"));
    }
    if p.seats.remove(seat).is_none() {
        return Ok(false);
    }
    p.resumed.insert(seat.to_owned(), now);
    p.save(data)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn turns(spec: &[(bool, i64)]) -> Vec<Turn> {
        spec.iter()
            .map(|&(from_bot, at)| Turn { from_bot, at })
            .collect()
    }

    #[test]
    fn a_person_in_between_is_no_loop() {
        // slow bot turns, a person every few
        let t: Vec<Turn> = (0..20)
            .map(|i| Turn {
                from_bot: i % 4 != 0,
                at: i * 600,
            })
            .collect();
        assert!(!looping(&t));
        assert!(!looping(&[]));
        assert!(!looping(&turns(&[(true, 0), (true, 1000), (true, 2000)])));
    }

    #[test]
    fn a_long_run_or_a_fast_burst_of_bots_is_a_loop() {
        let slow: Vec<Turn> = (0..RUN as i64)
            .map(|i| Turn {
                from_bot: true,
                at: i * 1000,
            })
            .collect();
        assert!(looping(&slow), "reason: long_bot_run_not_seen");
        assert!(!looping(&slow[1..]), "one short of a run, and slow");
        let mut fast = turns(&[(false, 0)]);
        fast.extend((0..BURST as i64).map(|i| Turn {
            from_bot: true,
            at: 10 + i * 20,
        }));
        assert!(looping(&fast), "reason: fast_bot_burst_not_seen");
        // the same burst with a person just before its last turn is not one
        let mut broken = fast.clone();
        broken.insert(
            broken.len() - 1,
            Turn {
                from_bot: false,
                at: 85,
            },
        );
        assert!(!looping(&broken));
    }

    #[test]
    fn a_loop_pauses_once_until_the_person_resumes() {
        let d = tempfile::tempdir().unwrap();
        let fast: Vec<Turn> = (0..BURST as i64)
            .map(|i| Turn {
                from_bot: true,
                at: i,
            })
            .collect();
        let line = check(d.path(), "seat_a", "musebot", "Muse", &fast, 100).unwrap();
        assert!(line.unwrap().contains("已先暫停 Muse"));
        assert!(Paused::load(d.path()).is_paused("seat_a"));
        assert_eq!(
            check(d.path(), "seat_a", "musebot", "Muse", &fast, 101).unwrap(),
            None
        );
        assert_eq!(Paused::load(d.path()).of_bot("musebot"), [("seat_a", 100)]);
        assert!(resume(d.path(), "seat_a").unwrap());
        assert!(!resume(d.path(), "seat_a").unwrap());
        assert!(!Paused::load(d.path()).is_paused("seat_a"));
        assert_eq!(
            check(d.path(), "seat_b", "musebot", "Muse", &fast[..1], 1).unwrap(),
            None
        );
    }

    #[test]
    fn after_the_persons_resume_only_new_turns_count() {
        let d = tempfile::tempdir().unwrap();
        let burst = |from: i64| -> Vec<Turn> {
            (0..BURST as i64)
                .map(|i| Turn {
                    from_bot: true,
                    at: from + i,
                })
                .collect()
        };
        let old = burst(0);
        assert!(check(d.path(), "seat_a", "grok", "Grok", &old, 10)
            .unwrap()
            .is_some());
        assert!(resume_at(d.path(), "seat_a", 50).unwrap());
        // the loop the person already looked at, plus one more bot turn: not paused again
        let mut more = old.clone();
        more.push(Turn {
            from_bot: true,
            at: 60,
        });
        assert_eq!(
            check(d.path(), "seat_a", "grok", "Grok", &more, 61).unwrap(),
            None,
            "reason: old_turns_pause_again_after_resume"
        );
        // a new burst after the resume pauses it again
        more.extend(burst(100));
        assert!(
            check(d.path(), "seat_a", "grok", "Grok", &more, 110)
                .unwrap()
                .is_some(),
            "reason: new_loop_after_resume_not_seen"
        );
    }

    #[test]
    fn only_a_persons_post_breaks_a_run() {
        assert!(!turn_of(Some("human"), 1).from_bot);
        for k in [Some("seat"), Some("system"), Some(""), None] {
            assert!(
                turn_of(k, 1).from_bot,
                "reason: no_person_counted_as_person {k:?}"
            );
        }
        // a Claude seat and a bot answering each other, slowly: a loop after RUN turns
        let mut t = vec![turn_of(Some("human"), 0)];
        t.extend((1..=RUN as i64).map(|i| turn_of(Some("seat"), i * 1000)));
        assert!(looping(&t), "reason: ai_seat_and_bot_not_a_loop");
        t.push(turn_of(Some("human"), 99_000));
        assert!(!looping(&t));
    }

    /// As it is today (preview.27 on): aibd's own scheduled wake is a post with no person
    /// (`sender_kind` system) and the bot's answer is one more, so with nobody talking the
    /// answer to the fourth wake is the eighth in a row and pauses the seat, days apart or not.
    /// How this should be is the owner's to choose; this only says what happens.
    #[test]
    fn four_wakes_answered_with_nobody_talking_pause_the_seat_today() {
        let d = tempfile::tempdir().unwrap();
        let day = 86_400;
        let mut t = vec![turn_of(Some("human"), 0)];
        for wake in 1..=4 {
            t.push(turn_of(Some("system"), wake * day));
            t.push(turn_of(Some("seat"), wake * day + 60));
            let said = check(d.path(), "seat_w", "grokapi", "Grok", &t, wake * day + 60).unwrap();
            assert_eq!(said.is_some(), wake == 4, "wake {wake}");
        }
        assert!(Paused::load(d.path()).is_paused("seat_w"));
    }

    #[test]
    fn no_limits_and_the_long_run_switch_do_not_lift_the_guard() {
        // 「全不設限」 open and the seat's 「長時間不限制」 on: the guard still pauses it
        let d = tempfile::tempdir().unwrap();
        crate::talk_limit::write(d.path(), crate::talk_limit::Level::Unlimited, "test", 1).unwrap();
        let on = serde_json::json!({ super::super::long_run::FIELD: super::super::long_run::with(&serde_json::json!({}), "grokapi", true) });
        assert!(super::super::long_run::is_on(&on, "grokapi"));
        let mut t = vec![turn_of(Some("human"), 0)];
        t.extend((1..=RUN as i64).map(|i| turn_of(Some("seat"), i * 1000)));
        let line = check(d.path(), "seat_g", "grokapi", "Grok", &t, 99_000).unwrap();
        assert!(line.is_some(), "reason: lifted_by_no_limits");
        assert!(Paused::load(d.path()).is_paused("seat_g"));
    }

    #[test]
    fn the_pause_line_is_in_four_languages() {
        assert!(pause_line("Grok").contains("已先暫停 Grok"));
        assert!(
            pause_line_in("en", "Grok").contains("so Grok is paused"),
            "reason: en"
        );
        assert!(
            pause_line_in("ja", "Grok").contains("Grok を一時停止"),
            "reason: ja"
        );
        assert!(
            pause_line_in("ko", "Grok").contains("Grok을(를) 일시 정지"),
            "reason: ko"
        );
        assert_eq!(pause_line_in("xx", "Grok"), pause_line("Grok"));
    }

    #[test]
    fn a_broken_pause_file_holds_every_seat() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join(FILE), b"{broken").unwrap();
        let p = Paused::load(d.path());
        assert!(
            p.is_paused("seat_any"),
            "reason: broken_pause_file_fails_open"
        );
        assert!(resume(d.path(), "seat_any").is_err());
        assert_eq!(std::fs::read(d.path().join(FILE)).unwrap(), b"{broken");
    }
}
