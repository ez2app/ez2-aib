#!/usr/bin/env bash
# aib-knives: os=any
# AD1–AD14 (18992 12-15; Andy 18:0x 緊急停用, DESIGN-acct-disable-18992-1215 §2 §4 §5): a
# disabled account is never picked, relayed to or chosen; a seat on it does not start (the
# first account too, a parent's in a preview); its key is not handed out; the list says when;
# disabling and using again come from the built-in page in this pairing only, using again after
# the owner's fingerprint.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
F=crates/aibd/src/account_relay.rs
I=crates/aibd/src/seat_input.rs
# the test names written out: the knife contract reads only $1..$9
pick() { python3 -I scripts/knife.py "$F" "$1" "$2" \
  --expect-fail account_relay::tests::a_disabled_account_is_never_picked_relayed_to_or_used \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_disabled_account_is_never_picked_relayed_to_or_used; }
start() { python3 -I scripts/knife.py "$F" "$1" "$2" \
  --expect-fail account_relay::tests::a_seat_on_a_disabled_account_does_not_start \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_seat_on_a_disabled_account_does_not_start; }
page() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail seat_input::tests::an_account_is_disabled_and_used_again_from_the_built_in_page_only \
  -- cargo test -p aibd --locked --lib seat_input::tests::an_account_is_disabled_and_used_again_from_the_built_in_page_only; }
# AD1 a disabled account picked and relayed to (reason: disabled_picked)
pick $'        if self.disabled.contains_key(id) {\n            return true;' $'        if self.disabled.contains_key(id) && id.is_empty() {\n            return true;'
# AD2 all disabled said when one is (reason: all_disabled_not_said)
pick '            .all(|id| self.disabled.contains_key(id))' '            .any(|id| self.disabled.contains_key(id))'
# AD3 a seat on a disabled account started (reason: disabled_started)
start '    if off(book) || parent.is_some_and(off) {' '    if off(book) && parent.is_some_and(off) {'
# AD4 the parent's book not read in a preview (reason: parents_disabled_not_read)
start '    if off(book) || parent.is_some_and(off) {' '    if off(book) || parent.is_some_and(off) && false {'
# AD5 a seat on the first account not checked (reason: first_disabled_started)
start $'        .unwrap_or_else(|| first_id(family_name));\n    let off' $'        .unwrap_or_else(|| first_id(family_name) + "-x");\n    let off'
# AD6 a disabled key handed out (reason: disabled_key_given)
start $'    !book.disabled.contains_key(id)\n}' $'    !book.disabled.contains_key(id) || true\n}'
# AD7 the preview's snapshot drops what its parent disabled (reason: snapshot_drops_disabled)
start $'            .filter(|(id, _)| kept(id))\n            .map(|(k, v)| (k.clone(), v.clone()))\n            .collect(),\n        accounts,' $'            .filter(|(id, _)| kept(id))\n            .filter(|_| false)\n            .map(|(k, v)| (k.clone(), v.clone()))\n            .collect(),\n        accounts,'
# AD8 the list does not say when (reason: disabled_at_not_listed)
start '"disabled_at": book.disabled.get(id.as_str()).map(|d| d.at),' '"disabled_at": book.disabled.get(id.as_str()).map(|d| d.at).filter(|_| false),'
# AD9 the key helper hands a disabled key out (reason: key_or_choice_not_refused)
start '    if book.is_some_and(|b| !key_given(&b, id)) {' '    if book.is_some_and(|b| !key_given(&b, id) && false) {'
# AD10 a disabled account chosen for the next seats (reason: key_or_choice_not_refused)
start $'    if book.disabled.contains_key(&id) {\n        return refuse(StatusCode::CONFLICT, DISABLED);' $'    if book.disabled.contains_key(&id) && id.is_empty() {\n        return refuse(StatusCode::CONFLICT, DISABLED);'
# AD11 a user page or a carried pairing disables (reason: a_user_page_or_a_carried_pairing_disables)
page "$I" '            if disable_not_from_this_page {' '            if disable_not_from_this_page && false {'
# AD12 a user page or a carried pairing uses an account again (reason: a_user_page_or_a_carried_pairing_disables)
page "$I" '            if enable_not_from_this_page {' '            if enable_not_from_this_page && false {'
# AD13 used again without the owner's fingerprint (reason: enabled_without_the_fingerprint)
page "$F" $'    if !crate::owner_ok::approved_for(&ticket, &ask) {\n        return crate::repos::not_approved();\n    }\n    let done = with_book(&home, |b| b.disabled.remove(&id).is_some());' $'    if !crate::owner_ok::approved_for(&ticket, &ask) && false {\n        return crate::repos::not_approved();\n    }\n    let done = with_book(&home, |b| b.disabled.remove(&id).is_some());'
# AD14 a preview disables its parent's account (reason: a_preview_disables_its_parents)
page "$F" $'    if accounts_are_parents() {\n        return refuse(StatusCode::FORBIDDEN, PREVIEW_PARENTS);\n    }\n    let Some((provider, id, None)) = asked_remove(&body) else {' $'    if accounts_are_parents() && false {\n        return refuse(StatusCode::FORBIDDEN, PREVIEW_PARENTS);\n    }\n    let Some((provider, id, None)) = asked_remove(&body) else {'
