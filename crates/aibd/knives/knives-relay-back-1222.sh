#!/usr/bin/env bash
# aib-knives: os=unix   # the act tests are cfg(unix) (the seat-input harness)
# SBK1–SBK5 (Andy 12-22): the plugin off, a seat's next start is on the first account in the same
# conversation; nothing is chosen, ordered or switched while it is off; 「現在就換」 stops a seat
# only after its owner's yes for that switch.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
back() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail a_safe_seat_whose_turns_are_in_its_accounts_folder_resumes_them_on_restart_and_rejoin \
  -- cargo test -p aibd --locked --test seat_restart_account_folder a_safe_seat_whose_turns_are_in_its_accounts_folder_resumes_them_on_restart_and_rejoin; }
pin() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail a_seat_s_own_account_changes_only_with_the_owners_ticket_for_it \
  -- cargo test -p aibd --locked --test seat_acct_pin a_seat_s_own_account_changes_only_with_the_owners_ticket_for_it; }
# SBK1 back on the first account it resumes the old copy there (reason: turns_since_dropped)
back crates/aibd/src/seats.rs '                let carried = match look_in.as_deref() {' '                let carried = match claude_cfg_dir.as_deref() {'
# SBK2 off, its next start stays on the other account (reason: not_on_the_first_account)
back crates/aibd/src/account_relay.rs $'    if off {\n        // Andy' $'    if off && false {\n        // Andy'
# SBK3 the switch at once is not bound to the ticket (reason: order_not_bound). The window's own words
# are bound too, so a page's act is refused either way: asked of the code itself
python3 -I scripts/knife.py crates/aibd/src/account_relay.rs '"ids": order, "now": switch_to})' '"ids": order})' \
  --expect-fail account_relay::tests::the_window_says_the_first_account_and_an_uncapped_keys_spending \
  -- cargo test -p aibd --locked --lib account_relay::tests::the_window_says_the_first_account_and_an_uncapped_keys_spending
# SBK4 the window does not say what is stopped (reason: stopped_work_not_said)
pin crates/aibd/src/account_relay.rs 'shown.push(json!({"k": "手上的工作", "v": work, "c": c}));' 'let _ = (work, c);'
# SBK5 off, the order is still taken (reason: taken_while_off)
pin crates/aibd/src/account_relay.rs $'    if let Some(why) = relay_unavailable(&home) {\n        return refuse(StatusCode::CONFLICT, why);\n    }\n    let book = read_book(&home);\n    if !same_set' $'    if let Some(why) = relay_unavailable(&home).filter(|_| false) {\n        return refuse(StatusCode::CONFLICT, why);\n    }\n    let book = read_book(&home);\n    if !same_set'
echo "knives-relay-back: 全咬"
