#!/usr/bin/env bash
# aib-knives: os=any
# AR1–AR4 (DESIGN-agy-accounts-08de5-1128 5B; 3e53b PRE-READ-agy-multiaccount A1 A2; Andy 11-28
# 17:37 agy accounts relay): an agy account is used, and relayed to, only once its login file is
# there, and a seat given an account's home keeps it in a preview. Each, broken, turns its own
# test red. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-spec reads only $1..$9 of a function: one wrapper per file and test target
ar() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "$3"; }
sx() { python3 -I scripts/knife.py crates/aibd/src/platform/session.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "$3"; }
# AR1 an agy account with no login file is taken as logged in
ar '    dir.is_some_and(|d| agy_login_file(&d).is_file())' \
   '    dir.is_some_and(|d| !d.as_os_str().is_empty())' \
   account_relay::tests::an_agy_account_folder_is_the_seats_home_and_its_login_is_looked_at
# AR2 a new seat opens with an agy account that is not logged in
ar '        let free_and_usable = |id: &&String| !self.full(id, now) && usable(id.as_str());' \
   '        let free_and_usable = |id: &&String| !self.full(id, now) && (usable(id.as_str()) || !id.is_empty());' \
   account_relay::tests::an_agy_account_is_used_only_when_logged_in
# AR3 a seat relays to an agy account that is not logged in
ar '            .find(|id| self.may_take(id, None) && !self.full(id, now) && usable(id.as_str()))' \
   '            .find(|id| self.may_take(id, None) && !self.full(id, now) && (usable(id.as_str()) || !id.is_empty()))' \
   account_relay::tests::an_agy_account_is_used_only_when_logged_in
# AR4 a preview puts its HOME over the agy account's home the seat was given
sx '    let keys: Vec<&str> = keys.iter().copied().filter(|h| !given(h)).collect();' \
   '    let keys: Vec<&str> = keys.iter().copied().filter(|h| !given(h) || !h.is_empty()).collect();' \
   platform::session::tests::a_preview_seat_logs_in_with_the_real_home_and_nothing_else_does
