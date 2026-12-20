#!/usr/bin/env bash
# aib-knives: os=unix
# page_prefs r44 (18992): 問答 hiding qa_autohide {sec} (9ad07 / 39ac5 12-18); left column folds leftcol (b58db 12-17); 問答 board qa_board {pin, tab, per} (39ac5 12-17; r6 §4 / §0.6), and the
# AI slots' optional desc / auto and home "-" (39ac5 12-17, Andy 18:1x). Each rule, broken, turns
# its test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
bk() { python3 -I scripts/knife.py crates/aibd/src/page_prefs.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "page_prefs::tests::$3"; }
# QB1 a tab other than seat / all is kept
bk '    if !matches!(o["tab"].as_str(), Some("seat" | "all")) {' \
   '    if !matches!(o["tab"].as_str(), Some("seat" | "all" | "mine")) {' \
   the_qa_board_takes_its_own_shape_only
# QB2 any page size is kept
bk '    if !matches!(o["per"].as_u64(), Some(5 | 10 | 20)) {' \
   '    if !matches!(o["per"].as_u64(), Some(5 | 7 | 10 | 20)) {' \
   the_qa_board_takes_its_own_shape_only
# QB3 a key beyond the three is kept
bk '    let o = exactly(v, &["pin", "tab", "per"])?;' \
   '    let o = exactly(v, &["pin", "tab", "per"]).or_else(|_| v.as_object().ok_or(bad("x")))?;' \
   the_qa_board_takes_its_own_shape_only
# AS1 a slot's desc longer than 60 characters is kept
bk '                d.chars().count() <= SLOT_DESC_MAX && !d.chars().any(char::is_control)' \
   '                d.chars().count() <= SLOT_DESC_MAX * 2 && !d.chars().any(char::is_control)' \
   a_slot_may_say_its_words_and_auto_and_a_seat_may_be_kept_out
# AS2 auto that is not true / false is kept
bk '        if s.get("auto").is_some_and(|a| !a.is_boolean()) {' \
   '        if s.get("auto").is_some_and(|a| !a.is_boolean() && a.is_null()) {' \
   a_slot_may_say_its_words_and_auto_and_a_seat_may_be_kept_out
# AS3 a slot key beyond desc / auto is kept
bk '            .all(|k| MUST.contains(&k.as_str()) || MAY.contains(&k.as_str()))' \
   '            .all(|k| MUST.contains(&k.as_str()) || MAY.contains(&k.as_str()) || k == "why")' \
   a_slot_may_say_its_words_and_auto_and_a_seat_may_be_kept_out
# AS4 any mark is taken as home, not only "-"
bk '                .is_some_and(|x| x == HOME_OUT || ids.contains(x))' \
   '                .is_some_and(|x| x.len() == HOME_OUT.len() || ids.contains(x))' \
   a_slot_may_say_its_words_and_auto_and_a_seat_may_be_kept_out
# LC1 (b58db 12-17) a fold that is not open / fold is kept
bk '        if !matches!(o[k].as_str(), Some("open" | "fold")) {' \
   '        if !matches!(o[k].as_str(), Some("open" | "fold" | "shut")) {' \
   the_left_column_folds_take_their_own_shape_only
# LC2 more than 200 quiet seats are kept
bk '    if quiet.len() > HOMES_MAX {' '    if quiet.len() > HOMES_MAX + 1 {' \
   the_left_column_folds_take_their_own_shape_only
# LC3 a quiet seat listed twice is kept
bk '        if !seen.insert(code) {' '        if !seen.insert(code) && code.is_empty() {' \
   the_left_column_folds_take_their_own_shape_only
# LC4 a quiet entry of another length is kept
bk '            c.len() == 5' '            c.len() >= 4' \
   the_left_column_folds_take_their_own_shape_only
# AB1 (b58db / 9ad07 12-17) a note-bar place past 10000 is kept
bk '        if !o[k].as_u64().is_some_and(|n| n <= ANNBAR_MAX) {' '        if !o[k].as_u64().is_some_and(|n| n <= ANNBAR_MAX + 1) {' \
   the_note_bar_place_takes_its_own_shape_only
# QA1 (9ad07 / 39ac5 12-18) qa_autohide takes 2 seconds
bk 'pub const QA_AUTOHIDE_MIN: u64 = 3;' 'pub const QA_AUTOHIDE_MIN: u64 = 2;' \
   the_qa_autohide_takes_0_or_3_to_300_seconds_only
# QA2 qa_autohide takes 301 seconds
bk 'pub const QA_AUTOHIDE_MAX: u64 = 300;' 'pub const QA_AUTOHIDE_MAX: u64 = 301;' \
   the_qa_autohide_takes_0_or_3_to_300_seconds_only
# QA3 0 (never) is refused
bk '    let never = sec == Some(0);' '    let never = sec == Some(0) && sec.is_none();' \
   the_qa_autohide_takes_0_or_3_to_300_seconds_only
# QA4 1 second is taken (the gap below 3 is not checked)
bk '    let never = sec == Some(0);' '    let never = sec.is_some_and(|n| n < QA_AUTOHIDE_MIN);' \
   the_qa_autohide_takes_0_or_3_to_300_seconds_only
# QA5 a key beyond sec is kept
bk '    let o = exactly(v, &["sec"])?;' '    let o = exactly(v, &["sec"]).or_else(|_| v.as_object().ok_or(bad("x")))?;' \
   the_qa_autohide_takes_0_or_3_to_300_seconds_only
