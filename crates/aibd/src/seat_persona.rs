//! Which version of its persona a seat was really given, kept per seat, and what follows from it:
//!
//! - **A card that cannot be given now does not leave an open seat stopped** ([`text_for`],
//!   [`last_given`]). A card edited outside AIB, moved, or gone from the list used to refuse every
//!   later start of its seats, also one aibd makes with nobody there. The version last confirmed
//!   is given instead: aibd's kept copy of the version the list names, else of the one this seat
//!   was last given. Its hash is checked again; the edited text is never given unseen. A *new*
//!   seat is still refused ([`crate::seats`]).
//! - **The page can say what a conversation runs on** ([`used`]): claude goes on with the words its
//!   conversation began with, so 「the card's version now」 is not 「this seat's」.
//! - **The conversations a seat left are remembered** ([`Record::past`]), so one can be gone back to.
//!
//! A record is one small file beside the kept cards, in aibd's private folder. It decides no
//! permission and is no fence (DEV-RULES R24): lost or unreadable, the seat starts as before and
//! the page says it does not know. A seat that manages a host or a site gets none of
//! this ([`may_keep`]): it starts with the persona as confirmed, or not at all.
//!
//! PENDING SECURITY REVIEW (R17), not final: a start that was refused now goes on with an older,
//! once confirmed text.

use crate::personas::{card_text, keep_text, kept_text_path, PersonaCard, PersonaTextError};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// One conversation of a seat and the persona's version it began with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Began {
    /// aibd's own id of it (what `--resume` takes, for claude).
    pub conv: String,
    /// Empty: not known (a conversation from before the versions were kept, [`left`]).
    pub sha: String,
    pub at: String,
    /// The brand it was held with; none: not known (kept before this was).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brand: Option<String>,
}

impl Began {
    /// Only claude can be asked to go on with one it left.
    fn may_go_on(&self) -> bool {
        self.brand.as_deref().is_none_or(|b| b == "claude")
    }
}

/// What a seat was given at its last start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub uid: String,
    pub name: String,
    pub sha: String,
    pub at: String,
    /// Why it was not the card as it is ([`Text::why`]); none: it was.
    #[serde(default)]
    pub why: Option<String>,
    /// The conversation it runs; none: not known what it began with (one from before this).
    #[serde(default)]
    pub began: Option<Began>,
    /// The conversations it left that may be gone back to, newest first, [`PAST_MAX`] at most.
    #[serde(default)]
    pub past: Vec<Began>,
}

/// How many left conversations are remembered.
pub const PAST_MAX: usize = 10;

fn file(dir: &Path, seat_id: &str) -> Option<PathBuf> {
    crate::assign::seat_id_ok(seat_id).then(|| dir.join(format!("persona-of-{seat_id}.json")))
}

/// The seat's record; `None`: none, or not one aibd can read.
pub fn read(dir: &Path, seat_id: &str) -> Option<Record> {
    read_checked(dir, seat_id).ok().flatten()
}

/// The seat's record, one that is there and cannot be read said apart (`Err`) from none.
pub fn read_checked(dir: &Path, seat_id: &str) -> std::io::Result<Option<Record>> {
    let Some(p) = file(dir, seat_id) else {
        return Ok(None);
    };
    match std::fs::read(p) {
        Ok(b) => Ok(serde_json::from_slice(&b)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// How a start went, for [`after`].
pub struct Start<'a> {
    pub brand: &'a str,
    pub card: &'a PersonaCard,
    pub why: Option<&'a str>,
    /// aibd's id of the conversation it runs.
    pub conv: &'a str,
    /// It goes on in that conversation (`--resume`), not a new one.
    pub resumed: bool,
    pub at: &'a str,
}

/// The record after a start.
pub fn after(before: Option<Record>, s: &Start<'_>) -> Record {
    let (was, mut past) = before.map_or((None, Vec::new()), |r| (r.began, r.past));
    let began = if s.resumed {
        // the one it ran, or one it left and went back to
        was.iter()
            .chain(&past)
            .find(|b| b.conv == s.conv && !b.sha.is_empty())
            .cloned()
    } else {
        Some(Began {
            conv: s.conv.to_owned(),
            sha: s.card.persona_sha.clone(),
            at: s.at.to_owned(),
            brand: Some(s.brand.to_owned()),
        })
    };
    if let Some(left) = was.filter(|b| b.conv != s.conv && b.may_go_on()) {
        past.retain(|b| b.conv != left.conv);
        past.insert(0, left);
    }
    past.retain(|b| b.conv != s.conv);
    past.truncate(PAST_MAX);
    Record {
        uid: s.card.uid.clone(),
        name: s.card.name.clone(),
        sha: s.card.persona_sha.clone(),
        at: s.at.to_owned(),
        why: s.why.map(str::to_owned),
        began,
        past,
    }
}

/// Keep what a start gave. Not kept is only logged: the seat runs either way.
pub fn started(dir: &Path, seat_id: &str, s: &Start<'_>) {
    keep(dir, seat_id, &after(read(dir, seat_id), s));
}

/// Remember `conv` as left at `at` when the start after it did not (a conversation from before
/// the versions were kept): it can be gone back to, and which version it began with is not known.
pub fn left(dir: &Path, seat_id: &str, conv: &str, at: &str) {
    let Some(mut r) = read(dir, seat_id) else {
        return;
    };
    if r.past.iter().chain(&r.began).any(|b| b.conv == conv) {
        return;
    }
    let old = Began {
        conv: conv.to_owned(),
        sha: String::new(),
        at: at.to_owned(),
        brand: None,
    };
    r.past.insert(0, old);
    r.past.truncate(PAST_MAX);
    keep(dir, seat_id, &r);
}

/// Once the list is full, drop the ones that are not `there`, so that the next one left does not
/// push out one that is.
pub fn make_room(dir: &Path, seat_id: &str, there: impl Fn(&str) -> bool) {
    let Some(mut r) = read(dir, seat_id).filter(|r| r.past.len() >= PAST_MAX) else {
        return;
    };
    r.past.retain(|b| there(&b.conv));
    keep(dir, seat_id, &r);
}

fn keep(dir: &Path, seat_id: &str, r: &Record) {
    let kept = file(dir, seat_id)
        .zip(serde_json::to_vec(r).ok())
        .map(|(p, b)| crate::platform::write_private_file(&p, &b));
    if !matches!(kept, Some(Ok(()))) {
        tracing::warn!(seat = %seat_id, "what the seat's conversations are was not kept");
    }
}

/// Whether an open seat in `mode` may go on with a persona that is not, now, as it was confirmed
/// (edited, moved, archived, gone from the list, the list not read). A seat that manages a host
/// or a site may not, nor one in a mode not named here: its persona is part of who may do that,
/// so it stays stopped until the card is right again. (A bot's seat has no program to start.)
pub fn may_keep(mode: &str) -> bool {
    matches!(mode, "safe" | "work" | "dgrs")
}

/// What a start gives ([`for_start`]).
#[derive(Debug)]
pub struct Given {
    pub card: PersonaCard,
    /// `None`: a card with no text (the built-in persona).
    pub text: Option<Text>,
    /// Why it is not the persona as a new seat would be given it; `None`: it is.
    pub why: Option<&'static str>,
}

/// Why there is no persona to give.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotGiven {
    /// The persona itself: archived, or not on the list, or the list not read.
    Gone,
    /// Its text.
    Text,
}

/// The persona `uid` for a later start of an open seat in `mode`. `listed`: its card on the list
/// now (`Err`: the list cannot be read); `archived`: put away, it opens no new seat.
pub fn for_start(
    dir: &Path,
    seat_id: &str,
    uid: &str,
    listed: Result<Option<PersonaCard>, ()>,
    archived: bool,
    mode: &str,
) -> Result<Given, NotGiven> {
    if archived && !may_keep(mode) {
        return Err(NotGiven::Gone);
    }
    let missing = match listed {
        Ok(_) => "persona_missing",
        Err(()) => "persona_source_unavailable",
    };
    let (mut card, gone) = match listed.ok().flatten() {
        Some(c) => (c, None),
        None => (
            last_given(dir, seat_id, uid, mode).ok_or(NotGiven::Gone)?,
            Some(missing),
        ),
    };
    let text = text_for(dir, seat_id, &card, mode).map_err(|_| NotGiven::Text)?;
    if let Some(t) = &text {
        card.persona_sha.clone_from(&t.sha);
    }
    let why = gone
        .or(text.as_ref().and_then(|t| t.why))
        .or(archived.then_some("persona_archived"));
    Ok(Given { card, text, why })
}

/// A card's text as a start gives it: aibd's own copy, never the vault file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    pub file: PathBuf,
    /// The version of that text.
    pub sha: String,
    /// Why it is an older one than the card's file holds now: the reason a new seat would be
    /// refused with. `None`: it is the card as it is.
    pub why: Option<&'static str>,
}

/// aibd's kept copy of version `sha`, its hash checked again.
fn kept(dir: &Path, sha: &str) -> Option<PathBuf> {
    let p = kept_text_path(dir, sha);
    card_text(&p, sha).ok().map(|_| p)
}

/// The text for a later start of an open seat in `mode`; `Ok(None)`: a card with no text (the
/// built-in persona). An error is the card's own: nothing confirmed is left to give.
pub fn text_for(
    dir: &Path,
    seat_id: &str,
    card: &PersonaCard,
    mode: &str,
) -> Result<Option<Text>, PersonaTextError> {
    let Some(path) = card.text_path.as_deref() else {
        return Ok(None);
    };
    let sha = card.persona_sha.clone();
    let now = card_text(path, &sha)
        .and_then(|t| keep_text(dir, &sha, &t).map_err(|_| PersonaTextError::Unreadable));
    let why = match now {
        Ok(file) => {
            return Ok(Some(Text {
                file,
                sha,
                why: None,
            }))
        }
        Err(e) if !may_keep(mode) => return Err(e),
        Err(e) => e,
    };
    let last = || {
        let r = read(dir, seat_id).filter(|r| r.uid == card.uid)?;
        Some((kept(dir, &r.sha)?, r.sha))
    };
    let (file, sha) = kept(dir, &sha)
        .map(|p| (p, sha))
        .or_else(last)
        .ok_or(why.clone())?;
    Ok(Some(Text {
        file,
        sha,
        why: Some(why.reason()),
    }))
}

/// The card an open seat was last given, where the list does not have persona `uid` now (gone
/// from it, or the list itself cannot be read): from aibd's kept copy, or none.
pub fn last_given(dir: &Path, seat_id: &str, uid: &str, mode: &str) -> Option<PersonaCard> {
    if !may_keep(mode) {
        return None;
    }
    let r = read(dir, seat_id).filter(|r| r.uid == uid)?;
    Some(PersonaCard {
        uid: r.uid,
        name: r.name,
        text_path: Some(kept(dir, &r.sha)?),
        persona_sha: r.sha,
    })
}

/// The red lines of version `sha`: from its kept copy, else from the card itself when that is
/// the version it holds. Compared here only; never shown, logged or answered.
fn red_lines(dir: &Path, sha: &str, card: Option<&PersonaCard>) -> Option<String> {
    let text = card_text(&kept_text_path(dir, sha), sha).ok().or_else(|| {
        let c = card.filter(|c| c.persona_sha == sha)?;
        card_text(c.text_path.as_deref()?, sha).ok()
    })?;
    Some(crate::persona_card::section(
        &String::from_utf8(text).ok()?,
        "紅線",
    ))
}

/// What the page is told of the version a seat runs on; null: not known at all.
///
/// - `sha`, `since`: what its conversation began with and when; null when that is not known.
/// - `is_old`: the card has another version now. null: not known.
/// - `redline_changed`: and its red lines read otherwise. null: not known.
/// - `may_have_renewed`: claude reads the card again when it shortens a long conversation by
///   itself, which aibd does not see: `is_old` may be over by now.
/// - `kept_why`: the last start gave a version kept from before, and why.
/// - `can_go_back`: how many conversations it left can be gone back to (claude's only), and
///   `back_to` the one 接回舊席 takes: when it began (null: not known) and was last spoken in.
///   `there`: when a conversation's file was last written, none when it is not there
///   ([`crate::seat_talk::Files`]).
pub fn used(
    dir: &Path,
    seat_id: &str,
    provider: &str,
    persona: Option<&str>,
    cards: &[PersonaCard],
    there: impl Fn(&str) -> Option<std::time::SystemTime>,
) -> Value {
    let Some(r) = read(dir, seat_id) else {
        return Value::Null;
    };
    let card = cards.iter().find(|c| Some(c.uid.as_str()) == persona);
    let began = r.began.as_ref();
    let is_old = began.zip(card).map(|(b, c)| b.sha != c.persona_sha);
    let redline = match (is_old, began, card) {
        (Some(false), ..) => Some(false),
        (Some(true), Some(b), Some(c)) => red_lines(dir, &b.sha, None)
            .zip(red_lines(dir, &c.persona_sha, Some(c)))
            .map(|(a, b)| a != b),
        _ => None,
    };
    let claude = provider == "claude";
    let back: Vec<_> = r
        .past
        .iter()
        .filter(|_| claude)
        .filter_map(|b| Some((b, there(&b.conv)?)))
        .collect();
    json!({
        "sha": began.map(|b| &b.sha),
        "since": began.map(|b| &b.at),
        "is_old": is_old,
        "redline_changed": redline,
        "may_have_renewed": claude && is_old == Some(true),
        "kept_why": r.why,
        "can_go_back": back.len(),
        "back_to": back.first().map(|(b, last)| json!({
            "since": (!b.sha.is_empty()).then_some(&b.at),
            "last_said": last.duration_since(std::time::UNIX_EPOCH).ok()
                .map(|d| crate::sessions::rfc3339_of_unix(d.as_secs() as i64)),
        })),
    })
}

/// Fill `persona_used` in each row of the person's list.
pub fn fill(
    rows: &mut [Value],
    dir: &Path,
    personas: &dyn crate::personas::PersonaSource,
    metas: &[aib_store::SeatMeta],
) {
    let cards = crate::personas::shown_cards(personas);
    let folders = crate::seats::claude_folders();
    for v in rows {
        let (Some(id), provider) = (v["seat_id"].as_str(), v["provider"].as_str()) else {
            continue;
        };
        let persona = v["persona"]["uid"].as_str();
        let files = metas
            .iter()
            .find(|m| m.seat_id == id)
            .map(|m| crate::seat_talk::Files::of(&folders, &m.cwd));
        let there = |conv: &str| files.as_ref()?.last_written(conv);
        v["persona_used"] = used(
            dir,
            id,
            provider.unwrap_or_default(),
            persona,
            &cards,
            there,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEAT: &str = "seat_0123456789abcdef0123456789abcdef";

    fn sha(t: &str) -> String {
        crate::preview::sha256_hex(t.as_bytes())
    }

    /// A card whose file holds `text`, in a folder beside aibd's own.
    fn card(root: &Path, text: &str) -> PersonaCard {
        let p = root.join("角色.md");
        std::fs::write(&p, text).unwrap();
        PersonaCard {
            uid: "un0eba".into(),
            name: "甲".into(),
            persona_sha: sha(text),
            text_path: Some(p),
        }
    }

    fn start<'a>(card: &'a PersonaCard, conv: &'a str, resumed: bool) -> Start<'a> {
        Start {
            brand: "claude",
            card,
            why: None,
            conv,
            resumed,
            at: "2026-01-02T03:04:05Z",
        }
    }

    fn own() -> (tempfile::TempDir, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let own = d.path().join("sessions");
        crate::platform::create_private_dir(&own).unwrap();
        (d, own)
    }

    /// A seat from before: the conversation it left is remembered once, its version not guessed,
    /// neither when it is gone back to.
    #[test]
    fn a_conversation_from_before_is_remembered_with_no_version() {
        let (d, own) = own();
        let c = card(d.path(), "一版");
        left(&own, SEAT, "old", "t");
        assert_eq!(read_checked(&own, SEAT).unwrap(), None);
        started(&own, SEAT, &start(&c, "new", false));
        left(&own, SEAT, "old", "t");
        left(&own, SEAT, "old", "t");
        left(&own, SEAT, "new", "t");
        let r = read(&own, SEAT).unwrap();
        let past: Vec<&str> = r.past.iter().map(|b| b.conv.as_str()).collect();
        assert_eq!(past, ["old"], "reason: not_once");
        started(&own, SEAT, &start(&c, "old", true));
        let r = read(&own, SEAT).unwrap();
        assert_eq!(r.began, None, "reason: a_guessed_version");
        assert_eq!(r.past.len(), 1);
        std::fs::write(file(&own, SEAT).unwrap(), "{").unwrap();
        assert!(read_checked(&own, SEAT).is_err(), "reason: unread_is_none");
    }

    /// Every kind of seat with every way its persona is not as confirmed: a seat goes on with
    /// what it was last given and says why, or, managing a host or a site, is not started.
    #[test]
    fn who_goes_on_with_a_persona_that_is_not_as_confirmed() {
        let (d, own) = own();
        let good = card(d.path(), "一版");
        for mode in aib_seatopen::pipe_modes("claude") {
            for_start(&own, SEAT, "un0eba", Ok(Some(good.clone())), false, mode).unwrap();
        }
        started(&own, SEAT, &start(&good, "c1", false));
        let edited = {
            let p = d.path().join("edited.md");
            std::fs::write(&p, "二版").unwrap();
            let text_path = Some(p);
            PersonaCard {
                text_path,
                ..good.clone()
            }
        };
        let moved = PersonaCard {
            text_path: Some(d.path().join("nowhere.md")),
            ..good.clone()
        };
        let no_text = PersonaCard {
            text_path: None,
            ..good.clone()
        };
        // (what happened, the list, archived, why it goes on or how it is refused)
        type Way = (
            &'static str,
            Result<Option<PersonaCard>, ()>,
            bool,
            &'static str,
            NotGiven,
        );
        let ways: Vec<Way> = vec![
            (
                "edited",
                Ok(Some(edited)),
                false,
                "persona_changed",
                NotGiven::Text,
            ),
            (
                "moved",
                Ok(Some(moved)),
                false,
                "persona_text_unreadable",
                NotGiven::Text,
            ),
            ("gone", Ok(None), false, "persona_missing", NotGiven::Gone),
            (
                "unread",
                Err(()),
                false,
                "persona_source_unavailable",
                NotGiven::Gone,
            ),
            (
                "archived",
                Ok(Some(good.clone())),
                true,
                "persona_archived",
                NotGiven::Gone,
            ),
            (
                "archived, no text",
                Ok(Some(no_text)),
                true,
                "persona_archived",
                NotGiven::Gone,
            ),
            (
                "archived, gone",
                Ok(None),
                true,
                "persona_missing",
                NotGiven::Gone,
            ),
        ];
        let goes_on = |m: &str| ["safe", "work", "dgrs"].contains(&m);
        // every mode a program is started in, and one nobody knows
        let modes = aib_seatopen::pipe_modes("claude");
        assert_eq!(modes.iter().filter(|m| goes_on(m)).count(), 3);
        assert!(modes.contains(&"host") && modes.contains(&"site"));
        for mode in modes.iter().copied().chain(["later"]) {
            for (what, listed, archived, why, refused) in &ways {
                let got = for_start(&own, SEAT, "un0eba", listed.clone(), *archived, mode);
                if goes_on(mode) {
                    let got = got.unwrap_or_else(|e| panic!("reason: stopped {mode} {what} {e:?}"));
                    assert_eq!(got.why, Some(*why), "reason: why {mode} {what}");
                    assert_eq!(got.card.persona_sha, good.persona_sha, "{mode} {what}");
                } else {
                    let e = got.expect_err(&format!("reason: went_on {mode} {what}"));
                    assert_eq!(e, *refused, "{mode} {what}");
                }
            }
            // as confirmed: every one starts, and nothing is said
            let got = for_start(&own, SEAT, "un0eba", Ok(Some(good.clone())), false, mode);
            assert_eq!(got.unwrap().why, None, "reason: good_card {mode}");
        }
        // a bot's seat is none of these: aibd starts no program for one
        assert!(aib_seatopen::PIPE_PROVIDERS
            .iter()
            .all(|p| !crate::bot::is_bot(p)));
    }

    /// What another brand's seat left takes no place and is not offered; a full list lets go of
    /// what is not there any more, never of one that is.
    #[test]
    fn only_what_claude_can_go_on_with_takes_a_place() {
        let (d, own) = own();
        let c = card(d.path(), "一版");
        started(&own, SEAT, &start(&c, "said", false));
        for n in 0..3 {
            let conv = format!("g{n}");
            let mut s = start(&c, &conv, false);
            s.brand = "grok";
            started(&own, SEAT, &s);
        }
        started(&own, SEAT, &start(&c, "q0", false));
        let past = || -> Vec<String> {
            let r = read(&own, SEAT).unwrap();
            r.past.into_iter().map(|b| b.conv).collect()
        };
        assert_eq!(past(), ["said"], "reason: another_brands");
        for n in 1..2 * PAST_MAX {
            started(&own, SEAT, &start(&c, &format!("q{n}"), false));
            make_room(&own, SEAT, |c| c == "said");
        }
        assert!(past().contains(&"said".to_owned()), "reason: pushed_out");
        let last = std::time::UNIX_EPOCH + std::time::Duration::from_secs(60);
        let there = |c: &str| (c == "said").then_some(last);
        let v = used(&own, SEAT, "claude", None, &[], there);
        assert_eq!(v["can_go_back"], 1, "reason: counted {v}");
        assert_eq!(v["back_to"]["since"], "2026-01-02T03:04:05Z");
        assert_eq!(v["back_to"]["last_said"], "1970-01-01T00:01:00.000Z");
        let v = used(&own, SEAT, "grok", None, &[], there);
        assert_eq!(
            (&v["can_go_back"], &v["back_to"]),
            (&json!(0), &Value::Null)
        );
    }

    #[test]
    fn a_card_edited_outside_gives_the_version_the_list_names() {
        let (d, own) = own();
        let c = card(d.path(), "一版");
        let t = text_for(&own, SEAT, &c, "safe").unwrap().unwrap();
        assert_eq!((t.why, &t.sha), (None, &c.persona_sha));
        // edited where the list has not read it: the kept one, never the new words
        std::fs::write(c.text_path.as_ref().unwrap(), "改過了").unwrap();
        let t = text_for(&own, SEAT, &c, "work").unwrap().unwrap();
        assert_eq!(t.why, Some("persona_changed"), "reason: not_said");
        assert_eq!(
            std::fs::read_to_string(&t.file).unwrap(),
            "一版",
            "reason: unseen_words_given"
        );
        // gone from its place
        std::fs::remove_file(c.text_path.as_ref().unwrap()).unwrap();
        let t = text_for(&own, SEAT, &c, "safe").unwrap().unwrap();
        assert_eq!(t.why, Some("persona_text_unreadable"));
        // a kept copy that is not that version any more is not given
        std::fs::write(&t.file, "假的").unwrap();
        assert_eq!(
            text_for(&own, SEAT, &c, "safe"),
            Err(PersonaTextError::Unreadable),
            "reason: kept_copy_not_checked"
        );
    }

    #[test]
    fn a_version_no_seat_was_given_falls_back_to_this_seats_own() {
        let (d, own) = own();
        let one = card(d.path(), "一版");
        text_for(&own, SEAT, &one, "safe").unwrap();
        started(&own, SEAT, &start(&one, "c1", false));
        // the list moved on to the second version, and the file past it, before any start
        let two = card(d.path(), "二版");
        std::fs::write(two.text_path.as_ref().unwrap(), "三版").unwrap();
        let t = text_for(&own, SEAT, &two, "safe").unwrap().unwrap();
        assert_eq!(
            (t.sha, t.why),
            (one.persona_sha.clone(), Some("persona_changed"))
        );
        // not another seat's, not another persona's, and never a site seat's
        let other = "seat_ffffffffffffffffffffffffffffffff";
        assert!(text_for(&own, other, &two, "safe").is_err(), "reason: seat");
        let mut b = two.clone();
        b.uid = "aaaaa1".into();
        assert!(text_for(&own, SEAT, &b, "safe").is_err(), "reason: persona");
        assert_eq!(
            text_for(&own, SEAT, &two, crate::site_seat::MODE),
            Err(PersonaTextError::Changed),
            "reason: site_seat_given_a_kept_text"
        );
    }

    #[test]
    fn a_persona_gone_from_the_list_is_given_as_it_was() {
        let (d, own) = own();
        let c = card(d.path(), "一版");
        assert_eq!(last_given(&own, SEAT, "un0eba", "safe"), None);
        text_for(&own, SEAT, &c, "safe").unwrap();
        started(&own, SEAT, &start(&c, "c1", false));
        let g = last_given(&own, SEAT, "un0eba", "safe").expect("reason: seat_left_stopped");
        assert_eq!((&g.name, &g.persona_sha), (&c.name, &c.persona_sha));
        assert_eq!(
            text_for(&own, SEAT, &g, "safe").unwrap().unwrap().sha,
            c.persona_sha
        );
        assert_eq!(last_given(&own, SEAT, "aaaaa1", "safe"), None);
        assert_eq!(last_given(&own, SEAT, "un0eba", "site"), None);
        assert_eq!(last_given(&own, "../x", "un0eba", "safe"), None);
    }

    #[test]
    fn a_conversation_keeps_the_version_it_began_with() {
        let (d, _) = own();
        let one = card(d.path(), "一版");
        let two = card(d.path(), "二版");
        let r = after(None, &start(&one, "c1", false));
        assert_eq!(r.began.as_ref().unwrap().sha, one.persona_sha);
        // gone on with: the card is new, the conversation is not
        let r = after(Some(r), &start(&two, "c1", true));
        assert_eq!(r.sha, two.persona_sha);
        assert_eq!(
            r.began.as_ref().unwrap().sha,
            one.persona_sha,
            "reason: resumed_said_renewed"
        );
        assert!(r.past.is_empty());
        // a new one: the version now, and the one left is remembered
        let r = after(Some(r), &start(&two, "c2", false));
        assert_eq!(r.began.as_ref().unwrap().sha, two.persona_sha);
        assert_eq!(r.past.len(), 1, "reason: left_conversation_forgotten");
        assert_eq!((&*r.past[0].conv, &r.past[0].sha), ("c1", &one.persona_sha));
        // gone back to: what that one began with, and the other is the one left now
        let b = after(Some(r), &start(&two, "c1", true));
        assert_eq!(
            b.began.as_ref().unwrap().sha,
            one.persona_sha,
            "reason: back"
        );
        assert_eq!((b.past.len(), &*b.past[0].conv), (1, "c2"));
        // one gone on with that aibd has no beginning of: not known, never a guess
        let r = after(None, &start(&two, "c0", true));
        assert_eq!(r.began, None, "reason: a_guessed_beginning");
        // no more than so many, newest first
        let mut r = after(None, &start(&one, "n0", false));
        for i in 1..=PAST_MAX + 3 {
            r = after(Some(r), &start(&one, &format!("n{i}"), false));
        }
        assert_eq!(r.past.len(), PAST_MAX);
        assert_eq!(r.past[0].conv, format!("n{}", PAST_MAX + 2));
    }

    #[test]
    fn the_page_is_told_what_the_conversation_runs_on() {
        let (d, own) = own();
        let one = card(d.path(), "一版\n## 紅線\n- 甲\n");
        assert_eq!(
            used(
                &own,
                SEAT,
                "claude",
                Some("un0eba"),
                std::slice::from_ref(&one),
                |_| None
            ),
            Value::Null
        );
        text_for(&own, SEAT, &one, "safe").unwrap();
        started(&own, SEAT, &start(&one, "c1", false));
        let say = |c: &PersonaCard, p: &str| {
            let cards = std::slice::from_ref(c);
            let there = |_: &str| Some(std::time::UNIX_EPOCH);
            used(&own, SEAT, p, Some("un0eba"), cards, there)
        };
        let v = say(&one, "claude");
        assert_eq!(
            (&v["is_old"], &v["redline_changed"]),
            (&json!(false), &json!(false))
        );
        // another version, the same red lines; then other red lines (no seat had it yet)
        let two = card(d.path(), "二版\n## 紅線\n- 甲\n");
        let v = say(&two, "claude");
        assert_eq!(
            (&v["is_old"], &v["redline_changed"], &v["may_have_renewed"]),
            (&json!(true), &json!(false), &json!(true))
        );
        assert_eq!(v["sha"], one.persona_sha.as_str());
        let three = card(d.path(), "二版\n## 紅線\n- 乙不可以\n");
        let v = say(&three, "codex");
        assert_eq!(
            (&v["redline_changed"], &v["may_have_renewed"]),
            (&json!(true), &json!(false)),
            "reason: red_lines"
        );
        assert!(!v.to_string().contains("不可以"), "reason: red_lines_told");
        // the card cannot be read: not known, never 「the same」
        std::fs::remove_file(three.text_path.as_ref().unwrap()).unwrap();
        assert_eq!(say(&three, "claude")["redline_changed"], Value::Null);
        let v = used(&own, SEAT, "claude", Some("un0eba"), &[], |_| None);
        assert_eq!(v["is_old"], Value::Null, "reason: a_guessed_version");
        // what was left can be gone back to with claude only
        started(&own, SEAT, &start(&three, "c2", false));
        assert_eq!(say(&three, "claude")["can_go_back"], 1);
        assert_eq!(say(&three, "grok")["can_go_back"], 0);
    }
}
