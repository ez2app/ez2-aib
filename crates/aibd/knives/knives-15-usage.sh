#!/usr/bin/env bash
# aib-knives: os=unix
# N-workspace usage knives UG1-UG20, CX1-CX5, NU1-NU5, SU1-SU9 (7ebca 11-18, ORDER-workspace-519d0-1118 第二波): a seat's
# context read from its own output by the 1.x seat_fork.context_usage rule, the 85 / 95 lines as
# slot-3 cards, a seat waiting or silent past the cutoff as a slot-4 card; CX: a codex seat's thread/tokenUsage/updated read by
# the 1.x codex statusline rule (第三波 3); NU: GET nodes/{id}/usage from the board's
# usage-cache.json (第四波, SPEC §15). Each rule, broken,
# turns its own test red. Run from the repo root.
set -eo pipefail
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-spec reads only $1..$9 of a function (no default-value form): one wrapper per test target
uu() { python3 -I scripts/knife.py crates/aibd/src/usage.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "$3"; }
us() { python3 -I scripts/knife.py crates/aibd/src/slots.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "$3"; }
uo() { python3 -I scripts/knife.py crates/aibd/src/session_output.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test usage "$3"; }
ub() { python3 -I scripts/knife.py crates/aibd/src/sessions.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test usage "$3"; }
un() { python3 -I scripts/knife.py crates/aibd/src/usage.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test node_usage "$3"; }
# UG1
uu 'if line.get("type").and_then(Value::as_str) != Some("assistant") {' \
   'if false {' \
   usage::tests::the_context_is_the_three_input_counts_of_the_last_assistant_line
# UG2
uu '.fold(0u64, u64::saturating_add);' \
   '.fold(0u64, u64::max);' \
   usage::tests::the_context_is_the_three_input_counts_of_the_last_assistant_line
# UG3
uu '(total > 0).then_some(total)' \
   'Some(total)' \
   usage::tests::the_context_is_the_three_input_counts_of_the_last_assistant_line
# UG4 a window smaller than what is used is kept, and the seat reads full
uu '    row.window = said.or(row.window).filter(|w| used <= *w);' \
   '    row.window = said.or(row.window).filter(|w| used <= *w || true);' \
   usage_window::tests::a_window_smaller_than_what_is_used_was_wrong
# UG5
uu 'used.saturating_mul(100) / window' \
   'used.saturating_mul(100).div_ceil(window)' \
   usage::tests::a_percent_is_rounded_down_and_never_past_100
# UG6
uu '    row.last_output_at = Some(at.to_owned());' \
   '    let _ = at;' \
   usage::tests::a_row_keeps_the_last_reading_and_every_line_moves_last_output
# UG7
uu '.min_by_key(|(_, u)| u.order)' \
   '.filter(|_| false).min_by_key(|(_, u)| u.order)' \
   usage::tests::the_board_binds_a_seat_and_forgets_the_oldest_past_the_cap
# UG8
us 'if p < crate::usage::HANDOFF_PCT {' \
   'if p < 90 {' \
   slots::tests::a_full_context_is_slot_3_and_a_new_card_past_the_red_line
# UG9
us 'let line = if p >= crate::usage::RED_PCT {' \
   'let line = if p > 100 {' \
   slots::tests::a_full_context_is_slot_3_and_a_new_card_past_the_red_line
# UG10
us '"reply" if n.updated_at.as_str() < cutoff => (' \
   '"reply" => (' \
   slots::tests::a_seat_waiting_or_busy_and_silent_past_the_cutoff_is_stuck
# UG11
us '.filter(|last| *last < cutoff)' \
   '.filter(|_| true)' \
   slots::tests::a_seat_waiting_or_busy_and_silent_past_the_cutoff_is_stuck
# UG12
us '.chain(live.iter().cloned())' \
   '.chain(live.iter().cloned().filter(|_| false))' \
   slots::tests::a_seat_waiting_or_busy_and_silent_past_the_cutoff_is_stuck
# UG13
uo 'crate::usage::board().observe(&self.session, without_eol(raw), &now_rfc3339());' \
   'let _ = raw;' \
   a_seat_near_its_context_limit_shows_its_percent_and_a_slot_3_card
# UG14
ub 'crate::usage::board().bind(&id, rec.seat_id.as_deref());' \
   'let _ = &id;' \
   a_seat_near_its_context_limit_shows_its_percent_and_a_slot_3_card
# UG15 a subagent's line read as the seat's
uu '    if crate::usage_window::is_subagents(&v) {' \
   '    if crate::usage_window::is_subagents(&v) && false {' \
   usage_window::tests::a_subagents_line_and_an_error_shown_as_an_answer_move_nothing
# UG16 claude's own error line read as a model
uu ".filter(|m| !m.starts_with('<'))" \
   ".filter(|m| !m.starts_with('!'))" \
   usage_window::tests::a_subagents_line_and_an_error_shown_as_an_answer_move_nothing
# UG17 another model keeps the old one's window
uu 'row.model.as_deref().is_some_and(other)' \
   'row.model.as_deref().is_some_and(|had| other(had) && false)' \
   usage_window::tests::a_seat_on_another_model_waits_for_that_ones_window
uw() { python3 -I scripts/knife.py crates/aibd/src/usage_window.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "$3"; }
# UG18 any model's window is the seat's
uw 'same_model(name, model) || canonical' \
   'same_model(name, model) || !name.is_empty() || canonical' \
   usage_window::tests::another_models_window_is_not_the_seats
# UG19 two windows for one model: the first is taken
uw '    if windows.all(|w| w == Some(first)) {' \
   '    if windows.all(|w| w == Some(first)) || first > 0 {' \
   usage_window::tests::another_models_window_is_not_the_seats
# UG20 the window a name was asked for makes it another model
uw '    base(a) == base(b)' \
   '    base(a) == base(b) && a == b' \
   usage_window::tests::a_name_with_its_window_is_the_same_model_each_turn
# CX1
uu 'let raw_used = t.get("last")?.get("totalTokens")?.as_u64()?;' \
   'let raw_used = t.get("total")?.get("totalTokens")?.as_u64()?;' \
   codex_reads_its_last_turn_against_the_window_it_names_rounded_as_codex
# CX2
uu '.div_ceil(2)' \
   '.max(0)' \
   codex_reads_its_last_turn_against_the_window_it_names_rounded_as_codex
# CX3
uu 'let raw_window = t.get("modelContextWindow")?.as_u64()?;' \
   'let raw_window = t.get("modelContextWindow").and_then(Value::as_u64).unwrap_or(200_000);' \
   codex_reads_its_last_turn_against_the_window_it_names_rounded_as_codex
# CX4
uu '.filter(|r| r.get("thread").is_some())' \
   '.filter(|_| false)' \
   a_codex_row_takes_the_model_from_thread_start_and_its_usage_lines
# CX5
uu '    if let Some((used, w, p)) = codex_context_of(&v) {' \
   '    if let Some((used, w, p)) = codex_context_of(&v).filter(|_| false) {' \
   a_codex_row_takes_the_model_from_thread_start_and_its_usage_lines
# NU1
uu 'if !want.contains(id) {' \
   'if !want.contains(id) && false {' \
   a_node_s_usage_is_the_board_s_rows_for_it_per_seat_per_hour
# NU2
uu 'if cache.get("v").and_then(Value::as_u64) != Some(2) {' \
   'if false {' \
   a_node_s_usage_is_the_board_s_rows_for_it_per_seat_per_hour
# NU3
uu '.entry(hb.saturating_mul(HOUR_S))' \
   '.entry(hb)' \
   a_node_s_usage_is_the_board_s_rows_for_it_per_seat_per_hour
# NU4
uu 'out.sort_by_key(|(spent, _)| std::cmp::Reverse(*spent));' \
   'out.sort_by_key(|(spent, _)| *spent);' \
   a_node_s_usage_is_the_board_s_rows_for_it_per_seat_per_hour
# NU5
un '.or_else(|| crate::workspace::data_file(NODE_USAGE_FILE))' \
   '.or_else(|| crate::workspace::data_file("usage.json"))' \
   a_node_s_tokens_per_seat_per_hour_come_from_the_board_s_count
# SU1 a subtree keeps the largest, not the sum
uu '*s = s.saturating_add(q.get(i).map_or(0, round));' \
   '*s = (*s).max(q.get(i).map_or(0, round));' \
   a_subtree_sums_every_seat_of_every_node_under_it
# SU2 grandchildren left out
uu 'next = deeper;' \
   'next = Vec::new();' \
   descendants_walk_the_whole_subtree_once
# SU3 spent leaves out new input
uu '"spent": sum[0].saturating_add(sum[1]),' \
   '"spent": sum[0],' \
   a_subtree_sums_every_seat_of_every_node_under_it
# SU4 first and last swapped
un '"first_at": t[5], "last_at": t[6]' \
   '"first_at": t[6], "last_at": t[5]' \
   a_node_s_tokens_per_seat_per_hour_come_from_the_board_s_count
# SU5 items not ranked by spend (Andy 11-19 00:3x via 519d0: subtree curve + items)
uu 'rows.sort_by_key(|v| std::cmp::Reverse(v["spent"].as_u64().unwrap_or(0)));' \
   'rows.sort_by_key(|v| v["spent"].as_u64().unwrap_or(0));' \
   a_subtree_carries_the_curve_and_its_items_ranked
# SU6 items not capped at 12 (Andy 11-19 00:3x via 519d0: subtree curve + items)
uu 'rows.truncate(TOP_CHILDREN);' \
   'rows.truncate(TOP_CHILDREN * 2);' \
   a_subtree_carries_the_curve_and_its_items_ranked
# SU7 the same hour of two items not summed (Andy 11-19 00:3x via 519d0: subtree curve + items)
uu '*x = x.saturating_add(r.get(i).map_or(0, round));' \
   '*x = r.get(i).map_or(0, round);' \
   a_subtree_carries_the_curve_and_its_items_ranked
# SU8 first is not the earliest (Andy 11-19 00:3x via 519d0: subtree curve + items)
uu 'if n(5) > 0 && (t[5] == 0 || n(5) < t[5]) {' \
   'if n(5) > 0 {' \
   a_subtree_carries_the_curve_and_its_items_ranked
# SU9 items with no use listed (Andy 11-19 00:3x via 519d0: subtree curve + items)
uu '.filter(|v| v["nodes"].as_u64().unwrap_or(0) > 0)' \
   '.filter(|v| v["nodes"].as_u64().is_some())' \
   a_subtree_carries_the_curve_and_its_items_ranked
# UG21 the name a model stands for is not looked at
uw 'canonical.is_some_and(|c| same_model(c, model))' \
   'canonical.is_some_and(|c| c.is_empty())' \
   usage_window::tests::only_a_turns_end_says_a_window_and_a_name_it_stands_for_counts
# UG22 a line that is no turn's end says a window
uw '    if line.get("type").and_then(Value::as_str) != Some("result") {' \
   '    if line.get("type").is_none() {' \
   usage_window::tests::only_a_turns_end_says_a_window_and_a_name_it_stands_for_counts
# UG23 the seat's own whole name is not what picks between two windows
uw '        .filter(|a| same_model(a, model))' \
   '        .filter(|a| a.is_empty())' \
   usage_window::tests::a_seat_that_said_which_window_it_asked_for_keeps_its_own_beside_a_subagents
# UG24 a codex seat that names another model loses its reading
python3 -I scripts/knife.py crates/aibd/src/usage.rs \
  '        if v.get("type").is_some() && row.model.as_deref().is_some_and(other) {' \
  '        if row.model.as_deref().is_some_and(other) {' \
  --expect-fail usage_window::tests::a_codex_seat_that_names_another_model_keeps_its_reading \
  -- cargo test -p aibd --locked --lib usage_window::tests::a_codex_seat_that_names_another_model_keeps_its_reading
