#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# SE1-SE8 (18992 12-10, DESIGN-stop-computer-member r3 §4, §5a, §7): a key is stopped from the list to its done mark, a
# busy host lock keeps nobody in, the timer ends what is left, and what may still get in or could not be seen is never
# done. Each knife, put in, must turn its test red. Run from the repo root.
set -euo pipefail
k() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1.rs" "$2" "$3" --expect-fail "sshkeycmd::tests::$4" \
        -- cargo test -p aib-cloud-host --locked "sshkeycmd::tests::$4"; }
# SE1 the done mark is written while a line may still let the key in
k stopcmd '    if e.open.is_empty() && !host.set_key(Stage::Done, tenant, fp) {' \
   '    if !host.set_key(Stage::Done, tenant, fp) { // knife' \
   a_key_that_may_still_get_in_is_8_and_never_done
# SE2 a stopped container counts as cleaned
k stopcmd '    if done.ct_skipped > 0 {' '    if done.ct_skipped > 9 { // knife' \
   what_could_not_be_seen_is_not_done
# SE3 a roster that cannot be read is said nowhere
k stopcmd '        left.extend(unread);' '        left.extend(unread.filter(|_| false)); // knife' \
   what_could_not_be_seen_is_not_done
# SE4 the timer passes over every key
k stopcmd '        .filter(|(_, t, k)| !host.key_at(Stage::Done, t, k))' \
   '        .filter(|(_, t, k)| !host.key_at(Stage::Done, t, k) && false) // knife' \
   a_busy_host_lock_keeps_nobody_in_and_the_timer_ends_it
# SE5 a host lock not to be had is not said: shut out reads as all done
k stopcmd '                e.cleaning.get_or_insert_with(|| w.to_owned());' \
   '                e.cleaning = e.cleaning.take().filter(|_| w.is_empty()); // knife' \
   a_busy_host_lock_keeps_nobody_in_and_the_timer_ends_it
# SE6 a signal may end it half-way, the host lock held
k stopcmd '    if !hold_signals() {' '    if !hold_signals() || { let_signals(); false } { // knife' \
   a_key_is_stopped_from_start_to_end
# SE7 no done mark at all: the timer never ends
k stopcmd '    if e.open.is_empty() && !host.set_key(Stage::Done, tenant, fp) {' \
   '    if e.open.is_empty() && !host.set_key(Stage::Blocked, tenant, fp) { // knife' \
   a_busy_host_lock_keeps_nobody_in_and_the_timer_ends_it
# SE8 may still get in reads as shut out
k stopcmd '            (false, _) => 8,' '            (false, _) => 7, // knife' \
   a_key_that_may_still_get_in_is_8_and_never_done
