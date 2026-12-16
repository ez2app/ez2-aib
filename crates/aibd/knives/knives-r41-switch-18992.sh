#!/usr/bin/env bash
# aib-knives: os=unix
# MC1–MC7, PS1–PS16 (18992 12-16; 9ad07 r41, Andy 選甲): the model catalogue (model_id /
# version_label / alias / latest / default_resolves / catalog_as_of) and perm.switch
# (seat_perm_set: the lowest mode that gives every item, the brain the only item taken away, a
# raise asks the owner with its own ticket, a mode the page could not open refused first, a user
# folder page refused, seat_meta.mode written compare-and-set, the seat restarted).
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# the test names written out: the knife contract reads only $1..$9
mc() { python3 -I scripts/knife.py crates/aibd/src/model_catalog.rs "$1" "$2" \
  --expect-fail "$3" -- cargo test -p aibd --locked --lib "model_catalog::tests::$3"; }
ps() { python3 -I scripts/knife.py crates/aibd/src/perm_switch.rs "$1" "$2" \
  --expect-fail "$3" -- cargo test -p aibd --locked --lib "perm_switch::tests::$3"; }
sw() { python3 -I scripts/knife.py crates/aibd/src/perm_switch.rs "$1" "$2" \
  --expect-fail a_seats_switches_raise_with_the_owner_lower_without_and_restart_into_its_conversation \
  -- cargo test -p aibd --locked --test perm_switch a_seats_switches_raise_with_the_owner_lower_without_and_restart_into_its_conversation; }
# MC1 a claude id's number read with another mark (reason: Fable 5-2 shown)
mc '    Some(format!("{head}{} {}", f.as_str(), ver.join(".")))' '    Some(format!("{head}{} {}", f.as_str(), ver.join("-")))' a_claude_id_reads_as_its_family_and_number
# MC2 the version kept in the family (reason: gpt-6-luna and gpt-5.6-luna not one family)
mc '        .filter(|p| !version_part(p))' '        .filter(|p| !version_part(p) || !p.is_empty())' a_family_is_the_id_without_its_version
# MC3 latest is the lowest of a family (reason: GPT-6 Luna not latest)
mc '!o["alias"].is_string() && family(oid) == fam && version_of(oid) > mine' '!o["alias"].is_string() && family(oid) == fam && version_of(oid) < mine' latest_is_the_highest_of_each_family_only
# MC4 an alias row's id is the alias itself, not what a seat said (reason: model_id fable)
mc '                m["seen_id"].as_str().map(str::to_owned)' '                m["seen_id"].as_str().map(str::to_owned).and(Some(id.clone()))' an_alias_shows_the_id_a_seat_said_and_nothing_when_none_did
# MC5 the default set read from another row (reason: default_resolves not the default's id)
mc '                let row = models.iter().find(|m| m["id"] == d.as_str());' '                let row = models.iter().find(|m| m["id"] != d.as_str());' an_alias_shows_the_id_a_seat_said_and_nothing_when_none_did
# MC6 aibd's own table not dated (reason: catalog_as_of null on copilot_known)
mc '            .is_some_and(|s| TABLE_SOURCES.contains(&s));' '            .is_some_and(|s| TABLE_SOURCES.contains(&s) && s.is_empty());' latest_is_the_highest_of_each_family_only
# MC7 what a seat opened with no model said not kept (reason: default_resolves null)
python3 -I scripts/knife.py crates/aibd/src/model_seen.rs \
  '        if opened.is_none() && b.default_said.as_ref().is_none_or(|s| s.id != id) {' \
  '        if opened.is_some() && b.default_said.as_ref().is_none_or(|s| s.id != id) {' \
  --expect-fail with_no_default_set_the_default_is_what_a_seat_opened_without_one_said \
  -- cargo test -p aibd --locked --lib model_catalog::tests::with_no_default_set_the_default_is_what_a_seat_opened_without_one_said
# PS1 the highest mode picked (reason: chat alone opens dgrs)
ps '    MODES.into_iter().find(|m| {' '    MODES.into_iter().rev().find(|m| {' the_mode_is_the_lowest_that_gives_every_item_switched_on
# PS2 the brain given when switched off (reason: brain_given)
ps '        .filter(|k| items.on(k) || !DROPPABLE_NOW.contains(k))' '        .filter(|k| items.on(k) || !DROPPABLE_NOW.contains(k) || k.is_ascii())' a_seat_holds_what_its_mode_gives_less_the_brain_when_switched_off
# PS3 an item turned on in the same mode not a raise (reason: brain on without the owner)
ps '    } else if needs_owner_change(from, old, to, new) {' '    } else if needs_owner_change(from, old, to, new) && from != to {' up_a_mode_or_an_item_on_is_a_raise_and_down_is_not
# PS4 the window's items not in words (reason: 這次多開 not said)
ps '        s.push_str(&format!(";這次多開 {}", r.join("、")));' '        s.push_str(&format!(";多開 {}", r.join("、")));' the_window_names_both_modes_and_every_item_turned_on
# PS5 the ticket not bound to the mode it goes from (reason: another_from_same_ticket)
ps '        "seat": seat, "request": request, "from": from, "to": to, "items": new.json(),' '        "seat": seat, "request": request, "from": to, "to": to, "items": new.json(),' a_ticket_is_bound_to_the_seat_both_modes_and_the_items
# PS6 a body naming its own mode taken (reason: page_base_taken)
ps '            "type" | "seat_id" | "items" | "ticket" | "idem_key"' '            "type" | "seat_id" | "items" | "ticket" | "idem_key" | "base"' a_body_with_more_or_less_than_its_fields_is_refused
# PS7 work opened from the page with no switch (reason: work opened without the dgrs switch)
ps '        "work" => preview || dgrs_on,' '        "work" => preview || dgrs_on || !preview,' a_switch_starts_only_a_mode_the_page_could_open_here
# PS8 a raise not asked (reason: raise_not_asked)
sw $'    if ch == Change::Raise {\n        let raised = turned_on(&from_items, &new);' $'    if ch == Change::Raise && from.is_empty() {\n        let raised = turned_on(&from_items, &new);'
# PS9 a mode the page could not open asked anyway (reason: work_without_switch)
sw '        && !page_opens(' '        && from.is_empty() && !page_opens('
# PS10 the mode not written (reason: mode_not_written)
sw $'        if m != t2 {\n            let ev = crate::sessions::new_id' $'        if m != t2 && m.is_empty() {\n            let ev = crate::sessions::new_id'
# PS11 a user folder page switches a seat (reason: user_page_switched; afb95 6 owner page only)
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs \
  '            if !page.confirmed || page.preview || page.carried || held_as_user_page(&page).await {' \
  '            if !page.confirmed || page.preview || page.carried || (held_as_user_page(&page).await && page.preview) {' \
  --expect-fail a_seats_switches_raise_with_the_owner_lower_without_and_restart_into_its_conversation \
  -- cargo test -p aibd --locked --test perm_switch a_seats_switches_raise_with_the_owner_lower_without_and_restart_into_its_conversation
# PS12 the switch's window not wired (reason: raise_not_asked)
python3 -I scripts/knife.py crates/aibd/src/owner_ok.rs \
  $'    crate::perm_switch::OP,\n' \
  $'    crate::perm_apply::OP_OPEN,\n' \
  --expect-fail a_seats_switches_raise_with_the_owner_lower_without_and_restart_into_its_conversation \
  -- cargo test -p aibd --locked --test perm_switch a_seats_switches_raise_with_the_owner_lower_without_and_restart_into_its_conversation
# PS13 a mode written over another change (reason: mode_set_over_another)
python3 -I scripts/knife.py crates/aib-store/src/seat_meta.rs \
  'WHERE seat_id = ?1 AND mode = ?3' \
  'WHERE seat_id = ?1 AND (mode = ?3 OR 1 = 1)' \
  --expect-fail a_seats_mode_is_changed_only_from_the_mode_it_has \
  -- cargo test -p aib-store --locked --test seat_meta a_seats_mode_is_changed_only_from_the_mode_it_has
# PS14 a lowering asks the owner (reason: lowering made a raise; afb95 6 both ways)
ps '    } else if needs_owner_change(from, old, to, new) {' '    } else if needs_owner_change(from, old, to, new) || to == "safe" {' up_a_mode_or_an_item_on_is_a_raise_and_down_is_not
# PS15 a long window taken and cut (reason: long_window_taken)
ps '    line.chars().count() <= crate::owner_ok::RESOURCE_MAX' '    line.chars().count() <= crate::owner_ok::RESOURCE_MAX + 1' the_window_names_both_modes_and_every_item_turned_on
# PS16 a used ticket's request taken again (reason: used_ticket_taken 409)
sw $'        if used()\n            .lock()\n            .unwrap_or_else(|e| e.into_inner())\n            .contains(&key)\n        {' $'        if used()\n            .lock()\n            .unwrap_or_else(|e| e.into_inner())\n            .contains(&key)\n            && key.is_empty()\n        {'
