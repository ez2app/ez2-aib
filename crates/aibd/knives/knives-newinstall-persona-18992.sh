#!/usr/bin/env bash
# aib-knives: os=any
# NIP1–NIP9 (18992 12-12, Andy 01:0x): a new install's first AI could not be made: no persona was chosen, and the persona row
# was locked by the new-user guide. A cards file with no card is the built-in persona; the built-in persona asked by name
# opens without the cards file; a persona list that cannot be read says why and still gives the built-in one; the persona
# row is not locked while no persona is chosen. Each knife turns its own test red on the reason written after it.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
r() { python3 -I scripts/knife.py "$2" "$3" "$4" --expect-fail "$1" -- cargo test -p aibd --locked --lib "$1"; }
o() { python3 -I scripts/knife.py "$2" "$3" "$4" --expect-fail "$1" -- cargo test -p aibd --locked --test seats_open "$1"; }
# NIP1 an empty cards file lists nothing (red on empty_file_no_builtin)
r personas::tests::a_cards_file_with_no_card_is_the_built_in_persona crates/aibd/src/personas.rs \
  '        Ok(if cards.is_empty() {' \
  '        Ok(if cards.is_empty() && text.is_empty() { // knife'
# NIP2 the built-in persona listed beside real cards (red on builtin_beside_cards)
r personas::tests::a_cards_file_with_no_card_is_the_built_in_persona crates/aibd/src/personas.rs \
  '        Ok(if cards.is_empty() {' \
  '        Ok(if cards.len() < 2 { // knife'
# NIP3 the built-in persona refused when the file cannot be read (red on builtin_refused_on_a_broken_file)
r personas::tests::the_built_in_persona_opens_without_the_cards_file crates/aibd/src/personas.rs \
  '        Err(_) if uid == BUILTIN_UID => Ok(vec![builtin_card()]),' \
  '        Err(_) if uid == BUILTIN_UID && uid.is_empty() => Ok(vec![builtin_card()]), // knife'
# NIP4 any persona opened as the built-in one when the file cannot be read (red on other_opened_on_a_broken_file)
r personas::tests::the_built_in_persona_opens_without_the_cards_file crates/aibd/src/personas.rs \
  '        Err(_) if uid == BUILTIN_UID => Ok(vec![builtin_card()]),' \
  '        Err(_) if uid == BUILTIN_UID || !uid.is_empty() => Ok(vec![builtin_card()]), // knife'
# NIP5 seat open not wired to open_cards: the file read as before (red on builtin_refused_on_a_broken_file)
o a_new_install_opens_the_built_in_persona_with_an_empty_or_broken_cards_file crates/aibd/src/seats.rs \
  '        crate::personas::open_cards(personas.as_ref(), &uid)' \
  '        crate::personas::open_cards(personas.as_ref(), &uid).and_then(|c| personas.cards().map(|_| c)) // knife'
# NIP6 the persona row locked while no persona is chosen (red on guide_persona_row_locked_while_none)
k apps/web/dist/ws.js \
  "  const guidePersonaLit = (a, v) => a === 'aprow' && v === 'persona' && !(S.add && S.add.persona);" \
  "  const guidePersonaLit = (a, v) => a === 'aprow' && v === 'persona' && !(S.add && S.add.persona) && !a; // knife"
# NIP7 the persona row unlocked even when one is chosen (red on guide_panel_only_chat_lit)
k apps/web/dist/ws.js \
  "  const guidePersonaLit = (a, v) => a === 'aprow' && v === 'persona' && !(S.add && S.add.persona);" \
  "  const guidePersonaLit = (a, v) => a === 'aprow' && v === 'persona' && !(S.add && S.add.persona && !S.add); // knife"
# NIP8 a persona list that cannot be read gives nothing (red on persona_unread_no_builtin)
k apps/web/dist/ws.js \
  "      if (!L && pErr) L = [{ uid: PERSONA_BUILTIN_UID, builtin: true }];" \
  "      if (!L && pErr && !pErr) L = [{ uid: PERSONA_BUILTIN_UID, builtin: true }];"
# NIP9 aibd's reason dropped for its code (red on persona_err_why)
k apps/web/dist/ws.js \
  "  const personaErrWhy = (e) => String((e && e.body && (e.body.reason || e.body.code)) || (e && e.status ? 'HTTP ' + e.status : 'unreachable')).slice(0, 60);" \
  "  const personaErrWhy = (e) => String((e && e.body && (e.body.code || e.body.reason)) || (e && e.status ? 'HTTP ' + e.status : 'unreachable')).slice(0, 60);"
