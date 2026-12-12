#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# CR (18992 12-12, afb95 REVIEW-plan-ez2host-key-per-customer C1-C5, 9ad07 PLAN r2 host half, afb95 DECISION-DRAFT
# keys-pq r2): card-register renews narrowly. Same computer, customer, member and key: the old card is stopped by
# serial and moved out of cards/ in the same write, one live card per key. Anything else is key_on_another_card.
# Both ways are cut here. Each knife, put in, must turn its test red. Run from the repo root.
set -eo pipefail
set -eu
cw() { python3 -I scripts/knife.py crates/aib-cloud-host/src/cardwrite.rs "$1" "$2" --expect-fail "cardwrite::tests::$3" \
         -- cargo test -p aib-cloud-host --locked "cardwrite::tests::$3"; }
# CRW1 another computer's card with the key is renewed away
cw '        [old] if old.computer == id && old.cert_end < cert_end => Ok(Some(old.serial.clone())),' \
   '        [old] if (old.computer == id || !id.is_empty()) && old.cert_end < cert_end => Ok(Some(old.serial.clone())), // knife' \
   a_key_on_another_computer_is_still_refused
# CRW2 a card that does not end later renews
cw '        [old] if old.computer == id && old.cert_end < cert_end => Ok(Some(old.serial.clone())),' \
   '        [old] if old.computer == id && (old.cert_end < cert_end || cert_end > 0) => Ok(Some(old.serial.clone())), // knife' \
   a_key_on_another_computer_is_still_refused
# CRW3 two cards with the key taken as none
cw '        [] => Ok(None),' \
   '        [] | [_, _, ..] => Ok(None), // knife' \
   a_key_on_another_computer_is_still_refused
# CRW4 no renewal: the same computer's own card still refused (the way it was)
cw '        [old] if old.computer == id && old.cert_end < cert_end => Ok(Some(old.serial.clone())),' \
   '        [old] if old.computer == id && old.cert_end < cert_end && id.is_empty() => Ok(Some(old.serial.clone())), // knife' \
   a_card_renewed_on_its_own_computer_retires_the_old_one
# CRW5 the old serial not stopped
cw '            let after = stoplist::add(&at.cards.stopped, made.now, &what, &why)' \
   '            let after = stoplist::add(&at.cards.stopped, made.now, &what[..0], &why) // knife' \
   a_card_renewed_on_its_own_computer_retires_the_old_one
# CRW6 the old card left in cards/
cw '            std::fs::rename(cards_dir.join(old), aside(old)).map_err(|_| ("retire", "unmoved"))?;' \
   '            std::fs::copy(cards_dir.join(old), aside(old)).map_err(|_| ("retire", "unmoved"))?; // knife' \
   a_card_renewed_on_its_own_computer_retires_the_old_one
# CRW7 the card moved aside read as a card again
cw "    name.starts_with('.') && (name.ends_with(\".new\") || name.ends_with(RENEWED))" \
   "    name.starts_with('.') && (name.ends_with(\".new\") || (name.ends_with(RENEWED) && name.is_empty())) // knife" \
   a_card_renewed_on_its_own_computer_retires_the_old_one
# CRW8 cut short, the old card not put back: its key on no card, free for another computer
cw '    if let (true, Some(old)) = (moved, &made.retire) {' \
   '    if let (true, Some(old)) = (moved && made.now == 0, &made.retire) { // knife' \
   a_renewal_cut_short_keeps_the_old_card_stopped_and_finishes_again
# CRW9 the plan does not say which card it renews
cw '            Some(old) => format!("{line} renews {old}"),' \
   '            Some(old) => format!("{line} renews {}", old.len()), // knife' \
   a_card_renewed_on_its_own_computer_retires_the_old_one
# CRW10 (afb95 M1) a card stopped for another reason renewed anyway
cw '        if stopped.rows().iter().any(stopped_else) {' \
   '        if stopped.rows().iter().any(stopped_else) && ours.is_empty() { // knife' \
   a_stopped_card_is_not_renewed_unless_this_renewal_stopped_it
# CRW11 (afb95 M1) any renewed-by reason taken as this renewal's own
cw '            r.kind == stoplist::Kind::Serial && r.value == *old && r.why != ours' \
   '            r.kind == stoplist::Kind::Serial && r.value == *old && !(r.why == ours || r.why.starts_with("renewed-by-")) // knife' \
   a_stopped_card_is_not_renewed_unless_this_renewal_stopped_it
# CRW12 (aeb5c L1) the old serial's binding left behind: card-check --all bad every week (red on old_binding_kept)
cw '            if bind.look(old, &c.key) == Bound::Same {' \
   '            if bind.look(old, &c.key) == Bound::Same && old.is_empty() { // knife' \
   a_renewal_takes_the_old_binding_away_and_back_when_cut_short
# CRW13 (aeb5c L1) cut short, the old binding not put back (red on old_binding_not_back)
cw '    if let (true, Some(old)) = (old_unbound, &made.retire) {' \
   '    if let (true, Some(old)) = (old_unbound && made.now == 0, &made.retire) { // knife' \
   a_renewal_takes_the_old_binding_away_and_back_when_cut_short
# CRW14 (aeb5c L1) a binding that will not go taken as gone (red on stuck_binding)
cw '                if !bind.unbind(old, &c.key) || bind.look(old, &c.key) != Bound::Free {' \
   '                if (!bind.unbind(old, &c.key) || bind.look(old, &c.key) != Bound::Free) && old.is_empty() { // knife' \
   a_renewal_takes_the_old_binding_away_and_back_when_cut_short
