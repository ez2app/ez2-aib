#!/usr/bin/env bash
# aib-knives: os=macos   # L1 lowers through setpriority / setiopolicy_np before exec (macOS); Windows lowers the Job (not_yet_windows_verified)
# AI 資源規矩 L1 (DESIGN-resource-budget-001c4-1215 r4 §12.2 / §13 / §14, afb95 REVIEW r4 M1 M3; Andy 12-15): a seat starts
# below the person's programs while L1 is on and at normal priority while it is off, read fresh at
# every start; the rules are changed from the built-in page only, after the fingerprint, and a file
# aibd did not write is not used. Each knife breaks one rule and must turn its own test red (scripts/knife.py: BITES only
# when the named test is among the failed); each still builds under RUSTFLAGS=-Dwarnings. Look for
# KNIFE-MISS line by line (set -u, no -e).
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
ks() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail a_seat_follows_the_l1_switch_as_it_is_now \
  -- cargo test -p aibd --locked --test rules_l1 a_seat_follows_the_l1_switch_as_it_is_now || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $4" >&2; }; }
kc() { python3 -I scripts/knife.py crates/aib-sys/src/background.rs "$1" "$2" --expect-fail a_child_started_low_runs_at_nice_ten_and_one_without_does_not \
  -- cargo test -p aib-sys --locked --lib a_child_started_low_runs_at_nice_ten_and_one_without_does_not || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $3" >&2; }; }
kr() { python3 -I scripts/knife.py crates/aibd/src/rules.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "rules::tests::$3" || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $4" >&2; }; }
# RL1 the nice level starts a seat in the background tier instead (nice stays where it was)
kc '        Low::Nice => lower_nice,' \
   '        Low::Nice => if false { lower_nice } else { lower_background }, // knife' RL1
# RL2 the nice level leaves the nice value alone
kc '    let _ = unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, LOW_NICE) };' \
   '    let _ = unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, LOW_NICE - LOW_NICE) }; // knife' RL2
# RL3 the tree is started without its low hook
ks crates/aibd/src/platform/tree.rs \
   '        aib_sys::background::low_child(&mut c, l.sys());' \
   '        if false { aib_sys::background::low_child(&mut c, l.sys()); } // knife' RL3
# RL4 a seat is started without asking the rules
ks crates/aibd/src/platform/session_unix.rs \
   '        low: crate::rules::l1_spawn(),' \
   '        low: crate::rules::l1_spawn().filter(|_| false), // knife' RL4
# RL5 switched off, a seat is still lowered
ks crates/aibd/src/rules.rs \
   '    r.l1_on.then_some(r.l1_level)' \
   '    r.l1_on.then_some(r.l1_level).or(Some(r.l1_level)) // knife' RL5
# RL6 a file aibd did not write is used
kr '        (w, Some(b)) if w.is_none() || w.as_deref() == Some(&b[..]) => {' \
   '        (w, Some(b)) if w.is_none() || w.as_deref() == Some(&b[..]) || true => { // knife' \
   a_file_changed_behind_aibd_is_not_used RL6
# RL7 a name other than l1 is taken without a word
kr '            other => return Err(other.to_string()),' \
   '            other => { let _ = other; } // knife' \
   a_change_takes_only_l1_on_and_level RL7
# RL8 switching L1 on leaves the running seats as they are
kr '        (false, true) => Some(true),' \
   '        (false, true) => None, // knife' \
   only_moving_the_switch_reaches_running_seats RL8
# RL9 an l1.on that is not a bool is taken silently
kr '        Some(_) => bad.push("l1.on"),' \
   '        Some(_) => {} // knife' \
   rules_read_with_defaults_and_name_what_is_not_understood RL9
# RL11 the background level is chosen before the approval helpers leave it (afb95 M1) and M5
kr 'pub const BACKGROUND_READY: bool = false;' \
   'pub const BACKGROUND_READY: bool = !false; // knife' \
   a_change_takes_only_l1_on_and_level RL11
# RL12 a change too long for the window is asked with its words cut (afb95 M3)
kr '    words.chars().count() <= crate::owner_ok::RESOURCE_MAX' \
   '    words.chars().count() <= crate::owner_ok::RESOURCE_MAX || !words.is_empty() // knife' \
   the_window_says_every_change_whole_or_nothing_is_asked RL12
# RL13 the rules are written without the owner's fingerprint (afb95 r4 (3))
kr '    if !crate::owner_ok::approved_for(ticket, &ask) {' \
   '    if !crate::owner_ok::approved_for(ticket, &ask) && ticket.is_empty() { // knife' \
   a_change_is_written_only_after_its_fingerprint RL13
# RL14 the window's top line takes a name it does not know
kr '        name_words(c["name"].as_str()?)?;' \
   '        let _ = name_words(c["name"].as_str()?); // knife' \
   the_window_says_every_change_whole_or_nothing_is_asked RL14
# RL15 sheetguard runs with its seat's throttled disk IO (afb95 REVIEW-rules-l1 M1)
python3 -I scripts/knife.py crates/aib-seathook/src/main.rs \
   '    let _ = aib_sys::background::io_default_self();' \
   '    let _ = aib_sys::background::io_default_self as fn() -> bool; // knife' \
   --expect-fail sheetguard_takes_its_disk_io_back_when_its_seat_is_throttled \
   -- cargo test -p aib-seathook --locked --test io_policy || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS RL15" >&2; }
# RL16 the nice level leaves the disk IO alone (afb95 N4)
python3 -I scripts/knife.py crates/aib-sys/src/background.rs \
   '    let _ = unsafe { setiopolicy_np(IOPOL_TYPE_DISK, IOPOL_SCOPE_PROCESS, IOPOL_THROTTLE) };' \
   '    let _ = unsafe { setiopolicy_np(IOPOL_TYPE_DISK, IOPOL_SCOPE_PROCESS, IOPOL_THROTTLE - IOPOL_THROTTLE) }; // knife' \
   --expect-fail sheetguard_takes_its_disk_io_back_when_its_seat_is_throttled \
   -- cargo test -p aib-seathook --locked --test io_policy || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS RL16" >&2; }
# RL10 a user folder page or a carried pairing changes the rules
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs \
   '            let rules_from_elsewhere = held_as_user_page(&page).await || page.carried;' \
   '            let rules_from_elsewhere = held_as_user_page(&page).await; // knife' \
   --expect-fail the_ai_rules_are_changed_from_the_built_in_page_in_this_pairing_only \
   -- cargo test -p aibd --locked --lib seat_input::tests::the_ai_rules_are_changed_from_the_built_in_page_in_this_pairing_only || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS RL10" >&2; }
if [ -n "$KNIFE_MISS" ]; then echo "knives-rules-l1-001c4: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-rules-l1-001c4: 全咬"
