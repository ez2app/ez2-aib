#!/usr/bin/env bash
# aib-knives: os=unix
# r43 seat_brand_set (18992 DESIGN-seat-brand-set r1; afb95 REVIEW r0 M1 M2 L1 L2 L4): a seat
# moved to another AI brand. Each rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
bs() { python3 -I scripts/knife.py crates/aibd/src/seat_brand.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "seat_brand::tests::$3"; }
# BS1 the brand is written over a row that is not the one read (afb95 L4: back only to from)
python3 -I scripts/knife.py crates/aib-store/src/seat_meta.rs \
  '                 AND model_pinned = ?9 AND resume_id IS ?10",' \
  '                 AND model_pinned = ?9 AND (resume_id IS ?10 OR 1)",' \
  --expect-fail a_brand_is_set_only_from_the_row_read_and_goes_back_only_to_it \
  -- cargo test -p aib-store --locked --test seat_meta a_brand_is_set_only_from_the_row_read_and_goes_back_only_to_it
# BS2 the same brand is switched again
bs '    if from == to {' '    if from == to && from.is_empty() {' \
   a_brand_that_cannot_take_the_seat_is_refused_before_anything
# BS3 a mode the new brand does not run is let by
bs '    if !aib_seatopen::pipe_modes(to).contains(&mode) {' \
   '    if !aib_seatopen::pipe_modes(to).contains(&mode) && mode.is_empty() {' \
   a_brand_that_cannot_take_the_seat_is_refused_before_anything
# BS4 a brand not logged in here is let by
bs '    if !logged_in {' '    if !logged_in && from.is_empty() {' \
   a_brand_that_cannot_take_the_seat_is_refused_before_anything
# BS5 the switch runs with the ticket not checked
bs '    if !crate::owner_ok::approved_for(ticket, &the_ask) {' \
   '    if !crate::owner_ok::approved_for(ticket, &the_ask) && ticket.is_empty() {' \
   the_steps_run_in_order_and_a_failed_start_stops_first
# BS6 another field (a mode) is taken
bs '    if o.keys().any(|k| !FIELDS.contains(&k.as_str())) {' \
   '    if o.keys().any(|k| !FIELDS.contains(&k.as_str())) && false {' \
   only_the_brand_fields_are_taken
# BS7 the summary grows past its cap
bs '    if s.len() > SUMMARY_MAX {' '    if s.len() > SUMMARY_MAX * 4 {' \
   the_summary_is_data_under_aibds_words_and_stays_small
# BS8 the operation is not wired: every ask answers owner_check_unavailable
python3 -I scripts/knife.py crates/aibd/src/owner_ok.rs \
  '    crate::seat_brand::OP,' '    // crate::seat_brand::OP,' \
  --expect-fail every_operation_constant_is_wired \
  -- cargo test -p aibd --locked --lib owner_ok::tests::every_operation_constant_is_wired
# BS9 (afb95 M1) an item the seat has off that the new brand cannot hold back is given back
bs '    crate::perm_tpl::DROPPABLE_NOW.contains(&item) && aib_seatopen::AIB2_BRANDS.contains(&provider)' \
   '    crate::perm_tpl::DROPPABLE_NOW.contains(&item) || !item.is_empty() && aib_seatopen::AIB2_BRANDS.contains(&provider)' \
   a_switch_never_gives_back_an_item_the_seat_has_off
# BS10 (afb95 M2) a failed start goes back to the old brand with the new one not stopped
bs '    if !new_stopped {' '    if !new_stopped && false {' \
   the_steps_run_in_order_and_a_failed_start_stops_first
# BS11 (afb95 L1) the ask's from is not the row read
bs '            "from": {"brand": meta.provider, "model": meta.model},' \
   '            "from": {"brand": to.provider, "model": meta.model},' \
   the_ask_is_bound_to_the_row_read_and_its_mode
# BS12 (afb95 L1) the mode is not in the ask
bs '            "mode": mode,' '            "mode": mode.get(..0),' \
   the_ask_is_bound_to_the_row_read_and_its_mode
# BS13 (afb95 L2) a window too long is shown instead of refused (both checks let go, as KC6)
bs '    (s.chars().count() <= crate::owner_ok::RESOURCE_MAX && crate::owner_ok::object_shown(&s) == s)' \
   '    (s.chars().count() <= crate::owner_ok::RESOURCE_MAX * 2 || crate::owner_ok::object_shown(&s) == s)' \
   the_window_says_the_switch_whole_or_not_at_all
# BS14 (afb95 r1 M1) a failed start that left its process (failed, slot held) is not seen
bs '        .any(|(state, holds)| *holds && !matches!(*state, "running" | "pending"))' \
   '        .any(|(state, holds)| *holds && !matches!(*state, "running" | "pending" | "failed"))' \
   a_session_left_holding_its_slot_stops_the_switch_and_its_going_back
# BS15 (afb95 r1 M1) an ordinary ended session stops the going back too
bs '        .any(|(state, holds)| *holds && !matches!(*state, "running" | "pending"))' \
   '        .any(|(state, holds)| (*holds || state.len() > 1) && !matches!(*state, "running" | "pending"))' \
   a_session_left_holding_its_slot_stops_the_switch_and_its_going_back
# BS16 (afb95 r1 / r2) a seat's note is taken where the new brand cannot read it (a safe seat)
bs '    brand == "claude" && matches!(mode, "work" | "dgrs")' \
   '    brand == "claude" && matches!(mode, "work" | "dgrs" | "safe")' \
   a_handoff_is_one_the_new_brand_can_read
# BS17 (afb95 r1 / r2) a seat's note on another brand is let by
bs '    brand == "claude" && matches!(mode, "work" | "dgrs")' \
   '    (brand == "claude" || brand == "codex") && matches!(mode, "work" | "dgrs")' \
   a_handoff_is_one_the_new_brand_can_read
# BS18 (afb95 r1 / r2) the unreadable note is not refused before anything
bs '        Some(_) if !note_readable(&a.brand, &mode) => {' \
   '        Some(_) if !note_readable(&a.brand, &mode) && mode.is_empty() => {' \
   a_handoff_is_one_the_new_brand_can_read
# BS19 (afb95 r2 N2) a control character of the seat's words is kept (user_line would refuse it)
bs '            .map(|c| if c.is_control() { '"' '"' } else { c })' \
   '            .map(|c| if c == '"'\\n'"' { '"' '"' } else { c })' \
   the_summary_is_data_under_aibds_words_and_stays_small
# BS20 (afb95 r2 L1) a summary whose first line did not go in is not in the answer
bs '            out["summary_line"] = json!(summary_line(&from.provider, &to.provider, text));' \
   '            out["summary_lost"] = json!(summary_line(&from.provider, &to.provider, text));' \
   the_steps_run_in_order_and_a_failed_start_stops_first
