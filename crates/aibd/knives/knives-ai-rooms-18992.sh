#!/usr/bin/env bash
# aib-knives: os=unix
# ZR1–ZR20 (DESIGN-ai-rooms-18992-1215 r0 + r1; afb95 REVIEW-ai-rooms-r1, no M; ZR17–20 39ac5 12-16
# idle → think → idle in one second): which room each
# seat is in, from the kind of its tool only; the room's five rules in order; a move recorded
# only when the room changes, a day and a thousand at most; err codes set and cleared; no tool
# name, input or MCP server name in /now; a seat token reads none of it; a query /now does not
# take is 400. Run from the repo root; -eo pipefail like GitHub's `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
rm_() { python3 -I scripts/knife.py crates/aibd/src/rooms.rs "$1" "$2" \
  --expect-fail "rooms::tests::$3" \
  -- cargo test -p aibd --locked --lib "rooms::tests::$3"; }
e2e() { python3 -I scripts/knife.py "crates/aibd/src/$1" "$2" "$3" \
  --expect-fail the_rooms_say_codes_and_times_never_a_tool_or_its_input \
  -- cargo test -p aibd --locked --test seat_now the_rooms_say_codes_and_times_never_a_tool_or_its_input; }
# ZR1 a write tool is not code (red on NotebookEdit)
rm_ 'const CODE: [&str; 4] = ["Edit", "Write", "MultiEdit", "NotebookEdit"];' \
    'const CODE: [&str; 4] = ["Edit", "Write", "MultiEdit", "Bash"];' \
    each_tool_is_one_kind_and_a_tool_not_known_is_look
# ZR2 an MCP tool is run (red on mcp__aibd__seat_send)
rm_ '    } else if RUN.contains(&name) {' \
    '    } else if RUN.contains(&name) || name.starts_with("mcp__") {' \
    each_tool_is_one_kind_and_a_tool_not_known_is_look
# ZR3 the last tool of a line is not the kind (red on Read, Bash)
rm_ '            .next_back()' \
    '            .next()' \
    each_tool_is_one_kind_and_a_tool_not_known_is_look
# ZR4 a line over LINE_MAX is parsed (afb95 N1; red on long run)
rm_ '        if raw.len() > LINE_MAX || !has(raw, br#""tool_use""#) {' \
    '        if (raw.len() > LINE_MAX && false) || !has(raw, br#""tool_use""#) {' \
    a_long_line_is_not_parsed
# ZR5 a failed turn is not heard (red on is_error true)
rm_ '        let error = v.get("is_error").and_then(Value::as_bool) == Some(true);' \
    '        let error = v.get("is_error").and_then(Value::as_bool) == Some(true) && false;' \
    a_result_says_whether_the_turn_failed_and_other_lines_say_nothing
# ZR6 a seat with no session is in its kind's room (red on busy no session)
rm_ '    if !live || (state.is_none() && kind.is_none()) {' \
    '    if (!live && kind.is_none()) || (state.is_none() && kind.is_none()) {' \
    the_room_follows_the_five_rules_in_order
# ZR7 a kind never goes stale (red on stale kind)
rm_ '            .filter(|(_, at)| now - at < KIND_FRESH_S)' \
    '            .filter(|(_, at)| now - at < KIND_FRESH_S * 1000)' \
    a_move_is_recorded_only_when_the_room_changes_and_a_stale_kind_ends_at_its_own_time
# ZR8 the same room is recorded again (red on moves; one check since ba2784d0d, in push())
rm_ '        if self.moves.back().map(|m| m.2) != Some(room) {' \
    '        if self.moves.back().map(|m| m.2) != Some(room) || at >= 0 {' \
    a_move_is_recorded_only_when_the_room_changes_and_a_stale_kind_ends_at_its_own_time
# ZR9 a stale kind's move is put at the read, not at its end (red on 1120)
rm_ '                (heard + KIND_FRESH_S).max(was_at)' \
    '                now.max(heard + KIND_FRESH_S).max(was_at)' \
    a_move_is_recorded_only_when_the_room_changes_and_a_stale_kind_ends_at_its_own_time
# ZR10 the history keeps more than a day (red on a day)
rm_ '            || self.moves.front().is_some_and(|m| now - m.0 > HISTORY_S)' \
    '            || self.moves.front().is_some_and(|m| now - m.0 > HISTORY_S * 1000)' \
    the_history_keeps_a_day_and_a_thousand_moves
# ZR11 exited stays after a session starts (red on exited)
rm_ '        s.exited = false;' \
    '        s.exited = s.exited || false;' \
    err_is_a_code_set_and_cleared_as_the_design_says
# ZR12 a tool's name comes out as the kind (red on secret_server)
rm_ '            .map(kind_of_tool)' \
    '            .map(|n| -> &'"'"'static str { Box::leak(n.to_owned().into_boxed_str()) })' \
    a_row_has_codes_and_times_never_a_tool_or_its_input
# ZR13 history given without since (red on history_unasked)
rm_ '            if let Some(from) = since {' \
    '            if let Some(from) = since.or(Some(0)) {' \
    a_row_has_codes_and_times_never_a_tool_or_its_input
# ZR14 a restart puts back a move older than a day (red on old_seat_put_back: push() trims the move itself)
rm_ '            if now - at > HISTORY_S {' \
    '            if now - at > HISTORY_S && false {' \
    a_restart_puts_back_the_states_only_and_archive_forgets
# ZR15 /now takes a query it does not know (red on bad_query_taken)
e2e seat_now.rs '#[serde(deny_unknown_fields)]' \
    '#[serde(rename_all = "snake_case")]'
# ZR16 a seat token reads /now (red on seat_reads_rooms)
e2e guard.rs '            || (path == ACT && *req.method() == Method::POST);' \
    '            || (path == ACT && *req.method() == Method::POST) || path == NOW;'
# ZR17 a move in the same second as the last is kept beside it (red on same_second_kept)
rm_ '        if self.moves.back().is_some_and(|m| m.0 == at) {' \
    '        if self.moves.back().is_some_and(|m| m.0 == at && false) {' \
    moves_in_one_second_are_one_move
# ZR18 the room before the one replaced is pushed again (red on same_second_kept)
rm_ '        if self.moves.back().map(|m| m.2) != Some(room) {' \
    '        if self.moves.back().map(|m| m.2) != Some(room) || at >= 0 {' \
    moves_in_one_second_are_one_move
# ZR19 a move a second later replaces the last (red on next_second_merged)
rm_ '        if self.moves.back().is_some_and(|m| m.0 == at) {' \
    '        if self.moves.back().is_some_and(|m| m.0 <= at) {' \
    moves_in_one_second_are_one_move
# ZR20 a replay counts a move put back in the same second (red on replay_same_second_counted)
rm_ '        g.values().map(|s| s.moves.len()).sum()' \
    '        g.values().map(|s| s.moves.len().max(2)).sum()' \
    a_restart_puts_back_the_states_only_and_archive_forgets
