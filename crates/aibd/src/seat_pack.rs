//! What a seat is told before anything a person says, for every brand, in one place: aibd's
//! rules for its mode, then its persona card. An open ([`crate::seats`] `open_checked`) and every
//! later start ([`crate::revive`] `rejoin_with`: 重開, 清對話, another model, account or brand,
//! aibd's own start) both ask here, so a seat is told the same whichever way it started. A brand
//! differs in one thing only: where the words go ([`Place`]).
//!
//! PENDING SECURITY REVIEW (DEV-RULES R17, R49), not final: with this, three more brands' programs
//! are given the card's text and the mode line, in front of the person's first message. Only
//! telling, never a fence: what stops a seat is its tools, its flags and its sandbox.
//!
//! The card's text never goes into an argument (`ps` shows those to everyone on the machine).

use serde_json::{json, Value};

/// Where a brand's program takes the words from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// A file named in the arguments, added to the program's own system prompt.
    SystemPrompt,
    /// A field of the line that starts its conversation.
    DeveloperInstructions,
    /// Neither is offered: in front of the first message of its conversation.
    FirstMessage,
}

impl Place {
    /// The word a page reads (never shown as it is).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SystemPrompt => "system_prompt",
            Self::DeveloperInstructions => "developer_instructions",
            Self::FirstMessage => "first_message",
        }
    }
}

/// Where `provider` takes its words; `None` for a brand aibd starts no program of (its open is
/// refused elsewhere: a new brand gets its line here, not a guess).
pub fn place(provider: &str) -> Option<Place> {
    match provider {
        "claude" => Some(Place::SystemPrompt),
        "codex" => Some(Place::DeveloperInstructions),
        "grok" | "copilot" | "agy" => Some(Place::FirstMessage),
        _ => None,
    }
}

/// Whether the words go with the session ([`crate::sessions::Sessions::set_persona`]) and not in
/// a file named in the arguments.
pub fn by_session(provider: &str) -> bool {
    place(provider).is_some_and(|p| p != Place::SystemPrompt)
}

/// A card without the attributes on top of it (`---` … `---`: `model: auto`, `tools: []` and the
/// like, for the card list and not for the AI); every other byte as written. A block that is
/// never closed is no block: the text stays whole. The caller has checked the whole file's hash
/// before this.
pub fn card_body(card: &str) -> &str {
    let text = card.strip_prefix('\u{feff}').unwrap_or(card);
    match crate::persona_write::front_block(text) {
        Some(block) => &text[block.len()..],
        None => card,
    }
}

/// The marks around the words where they share one message with the person's.
const OPENS: &str = "【AIB 開席說明】";
const ENDS: &str = "【AIB 開席說明結束。下面才是這次給你的訊息】";

/// The mode's words for a brand whose tools are its own: what claude's list of commands
/// ([`aib_seatopen::work_note`]) says is not true of it, so a work seat is told what aibd's
/// sandbox does.
fn turn_brand_head(provider: &str, mode: &str) -> String {
    let blocked = crate::workspace::work_net_blocked();
    if mode != "work" {
        return aib_seatopen::mode_note(mode, blocked);
    }
    let (_, net) = aib_seatopen::net_now(mode, blocked);
    let git = if provider == "copilot" {
        "這一席不能用 git 指令。"
    } else {
        ""
    };
    format!(
        "你這一席是【工作】模式:只能在自己的資料夾改檔,指令在沙盒裡跑;{net}。\n\n\
         .git 和各家 AI 的設定資料夾(像 .claude、.codex)裡的檔不能直接改。{git}\
         被擋下的動作就是不准,沒有人會來核准:不要等,也不要一直重試,在回覆裡說明。\n\n\
         推上 GitHub、開 PR 都不是你做的,由主人來做。"
    )
}

/// All a seat of `provider` in `mode` is told, with its persona's `card` as the file has it.
/// Nothing chosen is nothing said: with no card there is no word of one.
pub fn rules(provider: &str, mode: &str, card: Option<&str>) -> String {
    if place(provider) != Some(Place::FirstMessage) {
        return crate::seats::codex_instructions(mode, card);
    }
    let mut t = format!("{OPENS}\n{}", turn_brand_head(provider, mode));
    if let Some(c) = card.map(card_body).filter(|c| !c.trim().is_empty()) {
        t.push_str("\n\n");
        t.push_str(c.trim_end());
    }
    t.push('\n');
    t.push_str(ENDS);
    t
}

/// What an open says of the persona: `applied` only where the program has the text once it is
/// started; `by` is the place it goes, so a page can say 「會跟第一句話一起交」 of a brand that has
/// it with the first message, and is null with no text to give.
pub fn told(provider: &str, has_card: bool) -> Value {
    let by = place(provider).filter(|_| has_card);
    json!({
        "applied": matches!(by, Some(Place::SystemPrompt | Place::DeveloperInstructions)),
        "by": by.map(Place::as_str),
    })
}

/// The words of a [`Place::FirstMessage`] seat for as long as they are still to be given: in
/// front of each message until a turn that carried them was answered. A first turn that failed
/// (not signed in, the account at its limit) may have reached nobody, so the next one carries
/// them again; at worst they are said twice, never not at all.
#[derive(Debug, Default)]
pub struct FirstWords(Option<String>);

impl FirstWords {
    pub fn new(words: Option<String>) -> Self {
        Self(words.filter(|w| !w.is_empty()))
    }

    /// `text` as the program is given it now.
    pub fn before(&self, text: &str) -> String {
        crate::turn_wire::turn_prompt(self.0.as_deref(), text, true)
    }

    /// The turn that carried them is over; `ok`: its program answered.
    pub fn turn_over(&mut self, ok: bool) {
        if ok {
            self.0 = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CARD: &str =
        "---\nuid: un0eba\nmodel: auto\n---\n你是「網站企劃」。\n\n## 紅線\n- a\n---\n- b";
    const BODY: &str = "你是「網站企劃」。\n\n## 紅線\n- a\n---\n- b";

    #[test]
    fn a_cards_attributes_are_left_out_and_nothing_else() {
        assert_eq!(card_body(CARD), BODY, "reason: attributes_or_words");
        let crlf = "---\r\nuid: a\r\n---\r\n你是甲。\r\n";
        assert_eq!(card_body(crlf), "你是甲。\r\n", "reason: crlf_block");
        let bom = "\u{feff}---\nuid: a\n---\n你是甲。";
        assert_eq!(card_body(bom), "你是甲。", "reason: bom_block");
        // no block, one never closed, and a rule further down: as written
        for t in ["你是甲。\n---\nx\n---\n", "---\nuid: a\n你是甲。", ""] {
            assert_eq!(card_body(t), t, "reason: words_cut");
        }
    }

    /// Every brand aibd starts a program of, in every mode it opens: the mode first, then the
    /// card's words, never its attributes; and nothing about a card there is not.
    #[test]
    fn every_brand_is_told_its_mode_then_its_card() {
        for b in aib_seatopen::AIB2_BRANDS {
            assert!(place(b).is_some(), "reason: brand_without_a_place {b}");
            for m in aib_seatopen::pipe_modes(b) {
                let t = rules(b, m, Some(CARD));
                let mode = t.find("你這一席").expect("reason: mode_not_told");
                let body = t.find(BODY).expect("reason: card_not_told");
                assert!(mode < body, "reason: card_first {b} {m}");
                assert!(!t.contains("model: auto"), "reason: attributes {b} {m}");
                let none = rules(b, m, None);
                assert!(
                    none.contains("你這一席") && !none.contains("人格"),
                    "reason: no_card {b} {m} {none}"
                );
                assert_eq!(
                    rules(b, m, Some("---\nuid: a\n---\n\n")),
                    none,
                    "reason: empty_card {b} {m}"
                );
            }
        }
        assert_eq!(place("nope"), None, "reason: a_guessed_place");
    }

    /// claude's list of commands is claude's own: a work seat of a brand with other tools is not
    /// told it (copilot has no git at all).
    #[test]
    fn a_work_seat_is_not_told_another_brands_commands() {
        for b in ["grok", "copilot", "agy"] {
            let t = rules(b, "work", None);
            assert!(
                !t.contains(&aib_seatopen::work_note()) && !t.contains("只能跑下面列的指令"),
                "reason: claudes_commands {b} {t}"
            );
            assert!(t.contains("不能上網"), "reason: network_not_told {b}");
            assert_eq!(
                t.contains("不能用 git 指令"),
                b == "copilot",
                "reason: git {b}"
            );
        }
        assert!(rules("codex", "work", None).contains(&aib_seatopen::work_note()));
    }

    /// Where the words share the message with the person's, they are marked off from them.
    #[test]
    fn the_words_in_a_message_say_where_they_end() {
        let first = FirstWords::new(Some(rules("grok", "safe", Some(CARD))));
        let t = first.before("幫我看首頁");
        assert!(t.starts_with(OPENS), "reason: not_marked {t}");
        assert!(
            t.ends_with(&format!("{BODY}\n{ENDS}\n\n幫我看首頁")),
            "reason: end_not_marked {t}"
        );
        assert!(!rules("claude", "safe", Some(CARD)).contains(OPENS));
    }

    #[test]
    fn the_first_words_go_until_a_turn_was_answered() {
        let mut w = FirstWords::new(Some("CARD".into()));
        assert_eq!(w.before("a"), "CARD\n\na");
        w.turn_over(false);
        assert_eq!(
            w.before("b"),
            "CARD\n\nb",
            "reason: lost_with_a_failed_turn"
        );
        w.turn_over(true);
        assert_eq!(w.before("c"), "c", "reason: said_again");
        w.turn_over(false);
        assert_eq!(w.before("d"), "d", "reason: back_after_a_later_failure");
        assert_eq!(FirstWords::new(None).before("e"), "e");
    }

    /// Never 「已套用」 of what is still to be given.
    #[test]
    fn an_open_says_where_the_persona_goes() {
        let v = |p, by: &str, applied| (p, json!({"applied": applied, "by": by}));
        for (p, want) in [
            v("claude", "system_prompt", true),
            v("codex", "developer_instructions", true),
            v("grok", "first_message", false),
            v("copilot", "first_message", false),
            v("agy", "first_message", false),
        ] {
            assert_eq!(told(p, true), want, "reason: told_{p}");
            assert_eq!(
                told(p, false),
                json!({"applied": false, "by": null}),
                "reason: told_with_no_card_{p}"
            );
        }
        assert_eq!(told("nope", true), json!({"applied": false, "by": null}));
    }

    /// Both ways a seat starts take their words from here, and no brand is named there again
    /// (a start that asks for one brand by name leaves the others without: 27 did for codex).
    #[test]
    fn an_open_and_every_later_start_ask_here() {
        for (name, src, from) in [
            (
                "open",
                include_str!("seats.rs"),
                "async fn open_checked_inner(",
            ),
            (
                "restart",
                include_str!("revive.rs"),
                "async fn rejoin_with(",
            ),
        ] {
            let body = &src[src.find(from).unwrap()..];
            let body = &body[..body.find("\n}\n").unwrap()];
            let asks = body
                .find("seat_pack::by_session(&")
                .unwrap_or_else(|| panic!("reason: {name}_does_not_ask"));
            let sets = body
                .find(".set_persona(")
                .unwrap_or_else(|| panic!("reason: {name}_gives_nothing"));
            let words = body
                .find("seat_pack::rules(&")
                .unwrap_or_else(|| panic!("reason: {name}_has_its_own_words"));
            let start = body
                .rfind("start_session(")
                .unwrap_or_else(|| panic!("reason: {name}_starts_nothing"));
            assert!(
                asks < words && asks < sets && sets < start && words < start,
                "reason: {name}_order"
            );
            assert!(
                !body.contains("codex_instructions("),
                "reason: {name}_for_one_brand"
            );
        }
        // agy's work seat keeps one program: the same rule for its first words
        let agy = include_str!("agy_work.rs");
        let sent = agy.find("first.before(&prompt_raw)").unwrap();
        let over = agy.find("first.turn_over(!is_err)").unwrap();
        assert!(sent < over, "reason: agy_work_first_words");
        assert_eq!(agy.matches(".turn_over(").count(), 1);
    }
}
