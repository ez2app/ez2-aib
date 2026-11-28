#!/usr/bin/env bash
# aib-knives: os=unix   # repo_push's tests are cfg(unix) (a folder remote, shell scripts)
# EF3a EF3b EF4a EF4b EF9 EF9b EF10 EF11 (建議 #8; f163c AUDIT-empty-finger-f163c-1128 §一 #3 #4, §二 #9 #10): an act
# with nothing to do raises no fingerprint window — a branch the remote has at this head, a branch
# with an open pull request, resuming an empty tick list, turning on a drive switch that is on.
# Each, broken (the "nothing to do" check taken out), turns its own test red.
# Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py "crates/aibd/src/$1.rs" "$2" "$3" --expect-fail "$1::tests::$4" \
  -- cargo test -p aibd --locked --lib "$1::tests::$4"; }
# EF3a (#3) the remote's head is never read as this one: pushed again after a window
k repo_push '    (rc == Some(0)).then_some(out)' '    (rc == Some(0) && out.is_empty()).then_some(out) // knife' a_branch_already_pushed_asks_no_one
# EF3b (#3) any head the remote has reads as this one
k repo_push '        matches!((p.next(), p.next()), (Some(s), Some(r)) if r.trim() == want && s.trim() == sha)' '        matches!((p.next(), p.next()), (Some(_), Some(r)) if r.trim() == want && !sha.is_empty()) // knife' a_branch_already_pushed_asks_no_one
# EF4a (#4) the open pull request is not looked for: asked, then pr_exists after the window
k pr_open '    api.existing(slug, &t.branch)' '    api.existing(slug, &t.branch).filter(|_| false) // knife' a_branch_with_an_open_pull_request_asks_no_one
# EF4b (#4) GitHub's list is not read
k pr_api '        (status == 200).then(|| found(&open_list)).flatten()' '        (status == 200).then(|| found(&open_list)).flatten().filter(|_| false) // knife' an_open_pull_request_is_found_before_asking
# EF9 (#9) an empty paused list asks the owner to go again
k seat_tick '    paused && !on && entries > 0' '    paused && !on && entries < usize::MAX // knife' an_empty_paused_list_goes_again_without_asking
# EF10 (#10) turning on what is on asks again
k drive_switch '    to == "on" && now == "on"' '    to == "on" && now == "on" && false // knife' turning_on_what_is_on_asks_no_one
# EF9b (3e53b REVIEW N2) after going again, an entry with no signature is let through as signed
k seat_tick '    if t.sig.is_empty() {' '    if t.sig.is_empty() && false { // knife' an_empty_paused_list_goes_again_without_asking
# EF11 (N1) one look in 30 s: the same repo and branch reach GitHub each time
k look_cache '                if *at <= now && now < at.saturating_add(SECS) {' '                if *at <= now && now < at.saturating_add(SECS) && false { // knife' one_look_in_thirty_seconds
echo "KNIVES-OK emptyfinger 8"
