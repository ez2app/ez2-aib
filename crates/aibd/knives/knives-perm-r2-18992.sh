#!/usr/bin/env bash
# aib-knives: os=unix
# PR1–PR24 (18992 12-17; afb95 q_8746d4d99913ee0e R2 / R3 and REVIEW-r41-page S1 / S2, 39ac5
# page_prefs lang): a raise waits for its restart only so long (a lowering always taken); past
# its time the next start drops it, puts the mode back and does not start the seat; a raise
# whose restart failed is taken back at once, the mode too; a waiting change is dropped only
# as expected; an apply's window says the seat and from what to what in aibd's words; a
# template's name with a hidden character is refused; a way back that does not match puts the seat
# at the lowest; the page gives no window words; the page language takes its shape only.
# Each, broken, turns its own test red. Run from the repo root; -eo pipefail like `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
pw() { python3 -I scripts/knife.py crates/aibd/src/perm_apply.rs "$1" "$2" --expect-fail a_raise_waits_for_its_restart_only_so_long \
  -- cargo test -p aibd --locked --lib perm_apply::tests::a_raise_waits_for_its_restart_only_so_long; }
pl() { python3 -I scripts/knife.py crates/aibd/src/perm_apply.rs "$1" "$2" --expect-fail an_apply_window_says_the_seat_and_from_what_to_what \
  -- cargo test -p aibd --locked --lib perm_apply::tests::an_apply_window_says_the_seat_and_from_what_to_what; }
ps() { python3 -I scripts/knife.py crates/aib-store/src/seat_perm.rs "$1" "$2" --expect-fail a_waiting_change_is_dropped_only_as_expected_and_a_lower_replaces_a_raise \
  -- cargo test -p aib-store --locked --lib seat_perm::tests::a_waiting_change_is_dropped_only_as_expected_and_a_lower_replaces_a_raise; }
pn() { python3 -I scripts/knife.py crates/aibd/src/perm_tpl.rs "$1" "$2" --expect-fail reserved_names_and_the_window_line \
  -- cargo test -p aibd --locked --lib perm_tpl::tests::reserved_names_and_the_window_line; }
pg() { python3 -I scripts/knife.py crates/aibd/src/page_prefs.rs "$1" "$2" --expect-fail the_page_language_takes_its_shape_only \
  -- cargo test -p aibd --locked --lib page_prefs::tests::the_page_language_takes_its_shape_only; }
pk() { python3 -I scripts/knife.py crates/aibd/src/perm_switch.rs "$1" "$2" --expect-fail a_seat_put_below_its_row_is_raised_back_only_with_the_owner \
  -- cargo test -p aibd --locked --lib perm_switch::tests::a_seat_put_below_its_row_is_raised_back_only_with_the_owner; }
pe() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail a_seats_switches_raise_with_the_owner_lower_without_and_restart_into_its_conversation \
  -- cargo test -p aibd --locked --test perm_switch a_seats_switches_raise_with_the_owner_lower_without_and_restart_into_its_conversation; }
# PR1 a lowering waiting past a raise's time is dropped (red on lower_dropped / old_lower_dropped)
pw $'    if !raise {\n        return true;' \
   $'    if !raise && pending.base.is_empty() {\n        return true;'
# PR2 a raise of the mode waits a day as a template's does (red on stale_mode_raise_taken)
pw '    let wait = if pending.base == now.base {' \
   '    let wait = if pending.base != now.base {'
# PR3 a raise is taken however long it waited (red on stale_mode_raise_taken / stale_raise_taken)
pw '        .is_some_and(|at| at.len() == now_at.len() && at <= now_at && at >= cutoff(wait).as_str())' \
   '        .is_some_and(|at| at.len() == now_at.len() && at <= now_at && (at >= cutoff(wait).as_str() || wait > 0))'
# PR4 a raise dated after now is taken (red on future_raise_taken)
pw '        .is_some_and(|at| at.len() == now_at.len() && at <= now_at && at >= cutoff(wait).as_str())' \
   '        .is_some_and(|at| at.len() == now_at.len() && (at <= now_at || wait > 0) && at >= cutoff(wait).as_str())'
# PR5 a raise of the mode whose items are not read is not timed (red on unread_mode_raise_taken)
pw '        _ => crate::perm_tpl::base_raised(&now.base, &pending.base),' \
   '        _ => crate::perm_tpl::base_raised(&now.base, &pending.base) && now.base.is_empty(),'
# PR6 (S1) an apply's window does not say which seat (red on the exact line)
pl '    let mut s = format!("{who} · 權限 {from} → {to}(重開後生效)");' \
   '    let mut s = format!("權限 {from} → {to}(重開後生效){}", &who[..0]);'
# PR7 another waiting change than the one expected is dropped (red on another_change_dropped)
ps '            if old.pending.as_ref() != Some(&expected) {' \
   '            if old.pending.is_none() {'
# PR8 (S2) a template's name with a bidi or zero-width mark is cleaned into one, not refused (red on bad_char_name_taken)
pn '    if s.chars().any(aib_approve::text::is_bad_char) {' \
   '    if s.chars().any(|c| aib_approve::text::is_bad_char(c) && c.is_control()) {'
# PR9 (R2) a raise whose restart failed stays waiting (red on raise_kept_after_failed_restart)
pe crates/aibd/src/perm_switch.rs \
   $'            if ch == Change::Raise {\n                let (back, conflict) = rolled_back(' \
   $'            if ch == Change::Raise && seat_id.is_empty() {\n                let (back, conflict) = rolled_back('
# PR10 (R2 ii) a raise past its time is started at the raised mode read before (red on started_raised_after_expiry)
pe crates/aibd/src/perm_apply.rs \
   '        return Ok(moved);' \
   '        return Ok(moved && seat_id.is_empty());'
# PR11 (R2) a raise past its time leaves the mode raised (red on mode_not_put_back)
pe crates/aibd/src/perm_apply.rs \
   '                            .set_mode(&id, &row.now.base, &pending.base, &ev, &now_at)' \
   '                            .set_mode(&id, &pending.base, &pending.base, &ev, &row.now.base)'
# PR15 (R2 i) a way back that does not match leaves the seat raised (red on left_raised_after_conflict)
pe crates/aibd/src/perm_apply.rs \
   '                (!back).then(|| lowest_after_conflict(&store, &db, &id, "aibd:expired", &now_at));' \
   '                (!back && id.is_empty()).then(|| lowest_after_conflict(&store, &db, &id, "aibd:expired", &now_at));'
# PR21 (N5) the way back matched against whatever the mode is now, so a seat lowered in between is put back up (red on conflict_unsaid in (j2), raised_back_after_lower_between in (j3))
pe crates/aibd/src/perm_apply.rs \
   '                            .set_mode(&id, &row.now.base, &pending.base, &ev, &now_at)' \
   '                            .set_mode(&id, &row.now.base, &store.seat_meta(&id).ok().flatten().and_then(|m| m.mode).unwrap_or_default(), &ev, &now_at)'
# PR22 (A1 M1) only the row is looked at: a seat put below its row is raised back unasked (red on conflict_raised_back_unasked)
pk '        if change(base, held, to, new) == Change::Raise {' \
   '        if change(base, held, to, new) == Change::Raise && base == now_base {'
# PR23 (A1 M1, too strict) anything not the same asks the owner (red on lowest_asks_owner)
pk '        if change(base, held, to, new) == Change::Raise {' \
   '        if change(base, held, to, new) != Change::Same {'
# PR24 (A1 M1) the switch judges against its row alone (red on conflict_raised_back_unasked in (m1))
pe crates/aibd/src/perm_switch.rs \
   '    let (ch, from, from_items) = change_over(&mode, &now_state.base, &now, waits, to, &new);' \
   '    let (ch, from, from_items) = change_over(&now_state.base, &now_state.base, &now, waits.filter(|_| mode.is_empty()), to, &new);'
# PR16 (R3, too strict) a raise inside its time is not taken (red on the 11:55 raise)
pw '        .is_some_and(|at| at.len() == now_at.len() && at <= now_at && at >= cutoff(wait).as_str())' \
   '        .is_some_and(|at| at.len() == now_at.len() + 1 && at <= now_at && at >= cutoff(wait).as_str())'
# PR17 (R3, too strict) an approved raise restarted at once is not given (red on mode_not_written / row_not_taken)
pe crates/aibd/src/perm_apply.rs \
   '        .is_some_and(|at| at.len() == now_at.len() && at <= now_at && at >= cutoff(wait).as_str())' \
   '        .is_some_and(|at| at.len() == now_at.len() + 1 && at <= now_at && at >= cutoff(wait).as_str())'
# PR18 (S1) a switch takes the page's window words (red on page_words_taken)
python3 -I scripts/knife.py crates/aibd/src/perm_switch.rs \
  '            "type" | "seat_id" | "items" | "ticket" | "idem_key"' \
  '            "type" | "seat_id" | "items" | "ticket" | "idem_key" | "what"' \
  --expect-fail the_page_gives_no_window_words \
  -- cargo test -p aibd --locked --lib perm_switch::tests::the_page_gives_no_window_words
# PR19 (S1) an apply takes the page's window words (red on page_words_taken)
python3 -I scripts/knife.py crates/aibd/src/perm_apply.rs \
  '            "type" | "seat_id" | "tpl_uid" | "rev" | "ticket"' \
  '            "type" | "seat_id" | "tpl_uid" | "rev" | "ticket" | "what"' \
  --expect-fail an_apply_takes_no_window_words_from_the_page \
  -- cargo test -p aibd --locked --lib perm_apply::tests::an_apply_takes_no_window_words_from_the_page
# PR20 (S2) a name of 21 code points is taken (red on twenty_one_taken)
pn '    let n = crate::registry::clean(s, 20)?;' \
   '    let n = crate::registry::clean(s, 21)?;'
# PR12 lang.v longer than its bytes is taken (red on v_bytes)
pg '    if lang.len() > LANG_V_MAX || !(LANGS.contains(&lang) || named) {' \
   '    if lang.len() > LANG_V_MAX + 1 || !(LANGS.contains(&lang) || named) {'
# PR13 a language listed twice is taken (red on twice)
pg '        if !seen.insert(n) {' \
   '        if !seen.insert(n) && n.is_empty() {'
# PR14 a language's name with a bidi mark is taken (red on bidi_x)
pg '        && !n.chars().any(aib_approve::text::is_bad_char)' \
   '        && !n.chars().any(char::is_control)'
