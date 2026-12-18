#!/usr/bin/env bash
# aib-knives: os=unix
# DESIGN-model-live r1 (18992; afb95 REVIEW-model-live 9d8780ce + app. 1 55e1af68): a claude
# seat's model changes live only when aibd says so (a running claude seat, a model of its own
# session's list); aibd reads only the answers to its own set_model; only a plain value may go in
# a line; asked again within the wait, the later choice stands (M1), a late success is kept (L1).
# (model_seen: knives-model-seen-18992.sh; seat_model: knives-seat-model-live-18992.sh)
# Each rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
ml() { python3 -I scripts/knife.py crates/aibd/src/model_live.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "model_live::tests::$3"; }
# ML1 (afb95 condition 2) another brand, or a stopped seat, goes live
ml '    if provider != "claude" || !running {' '    if provider != "claude" && !running {' \
   live_only_for_a_running_claude_seat_and_a_model_of_its_own_list
# ML2 (condition 2) a model off the session's own list goes live
ml '        .find(|m| m["value"] == asked || m["resolvedModel"] == asked)' \
   '        .find(|m| m["value"] == asked || m["resolvedModel"] == asked || !asked.is_empty())' \
   live_only_for_a_running_claude_seat_and_a_model_of_its_own_list
# ML3 another request's answer is read as aibd's set_model answer
ml '    if !id.starts_with(REQ_PREFIX) {' '    if !id.starts_with(REQ_PREFIX) && id.is_empty() {' \
   the_answer_is_read_by_aibds_own_id
# ML4 (afb95 r0 L1) a value with a space or a newline is taken
ml '            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._[]-".contains(&b))' \
   '            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._[]- \n".contains(&b))' \
   a_value_with_a_space_or_a_newline_is_not_a_value
# ML5 (afb95 REVIEW-r45-relay-chain-stack M1) an earlier request's wait puts its old model back
# over a later choice
ml '            if gone.is_none() {' '            if gone.is_none() && false {' \
   a_choice_made_again_within_the_wait_keeps_the_second
# ML6 (M1) a request a later choice took the place of sends the page to the restart path
ml '        "superseded" => ("model_superseded", false),' '        "superseded" => ("model_superseded", true),' \
   a_choice_made_again_within_the_wait_keeps_the_second
# ML7 (L1) a success after the wait leaves the old model on the record
ml '    let Some(store) = store.filter(|_| ok) else {' '    let Some(store) = store.filter(|_| ok && false) else {' \
   a_success_after_the_wait_sets_the_record_to_what_runs
# ML8 (L1) a late success sets its model over a later choice of the seat
ml '        late_list.retain(|(_, q)| q.seat != p.seat);' '        late_list.retain(|(_, q)| q.seat != p.seat || true);' \
   a_success_after_the_wait_sets_the_record_to_what_runs
# ML9 (afb95 appendix 1 L3) the model is written with no request out first
ml '    begin(id, p);' '    if id.is_empty() { begin(id, p) }' \
   the_request_is_out_before_its_model_is_written
# MP1–MP4 (aeb5c 12-18 pv8): a switch that did not take puts back exactly what the seat had (a
# seat on the default stays on it, unpinned; a pinned one stays pinned)
ms() { python3 -I scripts/knife.py crates/aib-store/src/seat_meta.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "model_live::tests::$3"; }
# MP1 the put-back always pins (red on default_pinned_on_refusal)
ml '    let (model, pinned) = (p.was.0.as_deref(), p.was.1);' \
   '    let (model, pinned) = (p.was.0.as_deref(), p.was.1 || true);' \
   a_switch_not_taken_puts_back_the_default_or_the_pin_as_it_was
# MP2 a seat on the default is put back on the id it ran (red on default_pinned_on_refusal)
ml '    let (model, pinned) = (p.was.0.as_deref(), p.was.1);' \
   '    let (model, pinned) = (p.was.0.as_deref().or(Some(p.from.as_str())), p.was.1);' \
   a_switch_not_taken_puts_back_the_default_or_the_pin_as_it_was
# MP3 the store pins whatever it is told (red on unpinned_pinned_on_refusal)
ms '                params![seat_id, model, pinned, occurred_at],' \
   '                params![seat_id, model, pinned || true, occurred_at],' \
   a_switch_not_taken_puts_back_the_default_or_the_pin_as_it_was
# MP4 an empty model is written (red on empty_model_written)
ms '        if model == Some("") {' '        if model == Some("") && false {' \
   a_switch_not_taken_puts_back_the_default_or_the_pin_as_it_was
# MP5 (afb95 REVIEW-r45pv8c2b M1) a second pick puts back what the first one wrote (red on second_put_back_the_first)
ml '    if let Some(was) = earlier {' '    if let Some(was) = earlier.filter(|_| false) {' \
   two_picks_in_a_row_both_refused_put_back_what_was_before_the_first
