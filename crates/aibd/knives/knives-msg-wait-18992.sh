#!/usr/bin/env bash
# aib-knives: os=unix
# XV1–XV7 (msg_wait.rs; 18992 12-18; r46 DESIGN-msg-need-wake r2 §1 A5, afb95 REVIEW L2): a seat
# writes what it waits for only on a letter it read, and the letter stays read; a work order
# read and untouched past four hours is a slot-4 card, not a moment before; the seat's wait shows
# as its own words. Each rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
xv() { python3 -I scripts/knife.py crates/aibd/src/msg_wait.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "msg_wait::tests::$3"; }
# XV1 (L2) a wait is written on a letter not read (or closed)
xv '    if item.get("status").and_then(Value::as_str) != Some("read") {' \
   '    if item.get("status").and_then(Value::as_str) == Some("never") {' \
   a_wait_is_written_on_a_read_letter_only_and_never_closes_it
# XV2 (L2) an empty who is taken
xv '    if w.is_empty() {' '    if w.is_empty() && w.len() > 1 {' \
   a_wait_is_written_on_a_read_letter_only_and_never_closes_it
# XV3 (L2) a who of two lines is taken
xv '    if w.chars().any(char::is_control) {' '    if w.chars().all(char::is_control) {' \
   a_wait_is_written_on_a_read_letter_only_and_never_closes_it
# XV4 (MN8) a plain letter or a notice left four hours is a card
xv '            if !WATCHED_KINDS.contains(&kind) {' '            if kind.is_empty() && !WATCHED_KINDS.contains(&kind) {' \
   a_work_order_left_four_hours_is_a_card_and_a_wait_changes_its_words
# XV5 (L2) the seat's wait is shown as "dealt with": no card
xv '            let said = if aib_dmq::view::wait_overdue(&v, now) {' \
   '            let said = if aib_dmq::view::wait_overdue(&v, now) && v.is_null() {' \
   a_work_order_left_four_hours_is_a_card_and_a_wait_changes_its_words
# XV6 (MN8) an order read and not yet left four hours is a card
xv '            } else if aib_dmq::view::wait_stale(&v, now) {' \
   '            } else if aib_dmq::view::wait_stale(&v, now + 1) || v.is_object() {' \
   a_work_order_left_four_hours_is_a_card_and_a_wait_changes_its_words
# XV7 (L2) the wait's text is not the seat's (a card that would read as aibd's word)
xv '    it.insert("wait".into(), json!({"text": who, "who": who, "at": now}));' \
   '    it.insert("wait".into(), json!({"text": "", "who": who, "at": now}));' \
   a_wait_is_written_on_a_read_letter_only_and_never_closes_it
