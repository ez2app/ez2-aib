#!/usr/bin/env bash
# aib-knives: os=any
# SD1–SD7 (SD6 / SD7: 3e53b REVIEW-sidla-c2f0b-3e53b-1201 N1; andywin r13, partner key renew M5; moved from knives-partner-renew-c2f0b.sh PR6 / PR12 /
# PR13 when host-win was cut without the partner key renew, ebab8 11-30 20:05): a Windows access
# list is judged by numeric SID, never by an account name. Plain text, tested on every system.
# Run from the repo root.
set -uo pipefail
fail=0
kq() { python3 -I scripts/knife.py crates/aibd/src/platform/sddl.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "$3" || fail=1; }
# SD1 (M5) Administrators on the key's list refused on Windows (bites platform::sddl::tests::reach_key_list_is_judged_like_openssh)
kq '|s: &str| s.eq_ignore_ascii_case(me) || s == "S-1-5-18" || s == "S-1-5-32-544";' '|s: &str| s.eq_ignore_ascii_case(me) || s == "S-1-5-18";' platform::sddl::tests::reach_key_list_is_judged_like_openssh
# SD2 (andywin r13) owner-only passes with one entry of the owner among others (bites platform::sddl::tests::owner_only_is_judged_by_sid)
kq '    if !aces.is_empty() && aces.iter().all(mine) {' '    if !aces.is_empty() && aces.iter().any(mine) {' platform::sddl::tests::owner_only_is_judged_by_sid
# SD3 (andywin r13) the owner's own SID is taken away too (bites platform::sddl::tests::the_others_are_numeric_sids)
kq '        if !s.eq_ignore_ascii_case(me) && !out.contains(&s) {' '        if { let _ = me; !out.contains(&s) } {' platform::sddl::tests::the_others_are_numeric_sids
# SD4 (3e53b SID review L1) owner-only takes a list whose owner is another account (bites platform::sddl::tests::owner_only_needs_this_account_as_owner)
kq '    if !owner_sid(sddl).is_some_and(|o| o.eq_ignore_ascii_case(me)) {' '    if owner_sid(sddl).is_some_and(|o| o.is_empty()) {' platform::sddl::tests::owner_only_needs_this_account_as_owner
# SD5 (same) OpenSSH's rule passes any owner (bites platform::sddl::tests::reach_key_owner_is_me_system_or_admins)
kq '        trusted(&owner)' '        !owner.is_empty()' platform::sddl::tests::reach_key_owner_is_me_system_or_admins
# SD6 (3e53b REVIEW-sidla N1) whatever the resolver answers is written in, a name too (bites platform::sddl::tests::a_computer_relative_alias_is_judged_by_the_number_the_os_gives_it: name_not_sid)
kq '            .filter(|n| n.starts_with("S-1-"))' '            .filter(|n| !n.is_empty()) // knife' platform::sddl::tests::a_computer_relative_alias_is_judged_by_the_number_the_os_gives_it
# SD7 (same N1) an alias neither the table nor the OS knows is dropped instead of left (bites the same test: unknown_left)
kq '            .unwrap_or_else(|| s.to_owned())' '            .unwrap_or_default() // knife' platform::sddl::tests::a_computer_relative_alias_is_judged_by_the_number_the_os_gives_it
exit "$fail"
