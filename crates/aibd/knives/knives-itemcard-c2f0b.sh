#!/usr/bin/env bash
# aib-knives: os=unix
# IC1–IC6 統一資訊卡片 1+2 (DECISION-itemcard-council-ebab8-1128 §六 1、2; 3e53b PRE-READ-item-card M1,
# GS1–GS3): a SKILL.md front matter takes only name / description / license / metadata, a pasted text
# too, a refused skill is not turned on and the list says why; the card's words are shown text and fall
# back user → en → the thing's own. Every knife keeps the code warning-free (RUSTFLAGS -D warnings).
set -uo pipefail
umask 022
cd "$(git rev-parse --show-toplevel)" || exit 2
fail=0
sk() { python3 -I scripts/knife.py crates/aibd/src/skills_page.rs "$1" "$2" --expect-fail "skills_page::tests::$3" \
        -- cargo test -p aibd --locked --lib "skills_page::tests::$3" || fail=1; }
ck() { python3 -I scripts/knife.py crates/aib-plugin/src/card.rs "$1" "$2" --expect-fail "card::tests::$3" \
        -- cargo test -p aib-plugin --locked --lib "card::tests::$3" || fail=1; }
# IC1 (GS1 GS2) a key outside the four is read as one of them
sk '        let Some(key) = FRONT_KEYS.iter().copied().find(|f| *f == k) else {' '        let Some(key) = FRONT_KEYS.iter().copied().find(|f| *f == k || !k.is_empty()) else {' a_front_matter_key_outside_the_four_is_refused_when_pasted
# IC2 (GS3) a pasted text is not held to the keys
sk '    card_of(name, &n).map(|_| ()).map_err(|r| r.word())' '    card_of(name, &n).map(|_| ()).or(Ok(()))' a_front_matter_key_outside_the_four_is_refused_when_pasted
# IC3 a refused skill is turned on
sk '        .map_err(|w| (StatusCode::CONFLICT, w.word()))' '        .or(Ok(()))' a_skill_with_a_refused_key_is_listed_with_why_and_not_turned_on
# IC4 the list does not say which key
sk '            Refused::Key(k) => format!("front_matter_key:{k}"),' '            Refused::Key(_k) => "front_matter_key".to_owned(),' a_skill_with_a_refused_key_is_listed_with_why_and_not_turned_on
# IC5 a direction control in a card title is taken
ck '            Some(s) if info::shown_text_ok(s, max) => {' '            Some(s) if !s.is_empty() || info::shown_text_ok(s, max) => {' card_words_that_would_draw_themselves_as_something_else_are_refused
# IC6 no fall back to en
ck '        let lang = [want, FALLBACK_LANG]' '        let lang = [want, want]' the_shown_words_fall_back_to_english_then_to_the_things_own
exit "$fail"
