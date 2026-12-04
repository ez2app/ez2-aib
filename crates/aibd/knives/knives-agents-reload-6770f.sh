#!/usr/bin/env bash
# aib-knives: os=unix
# LA1–LA16 (6770f 12-04 PLAN-agents-reload r5; f163c r1–r3, 3e53b r3): Ez2's own agents are
# loaded again after a restart with one switch, only within the boot's window, never a disabled
# or unregistered one, read back; one card a boot, kept on disk.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
la() { python3 -I scripts/knife.py crates/aibd/src/launch_agents.rs "$1" "$2" \
  --expect-fail "launch_agents::tests::$3" \
  -- cargo test -p aibd --locked --lib "launch_agents::tests::$3"; }
# LA1 a disabled agent is loaded again
la '    if disabled.contains(e.label) {' \
   '    if false && disabled.contains(e.label) {' \
   a_disabled_agent_is_left_and_not_looked_at
# LA2 agents on the list are named as unregistered
la '                && !known.contains(n.as_str())' \
   '                && !known.is_empty()' \
   only_ez2_agents_off_the_list_are_named
# LA2b a disabled Ez2 agent off the list is named
la '                && !disabled.contains(&n))' \
   '                && { let _ = disabled; true })' \
   only_ez2_agents_off_the_list_are_named
# LA3 not allowed to load (switch off / past the window) and still bootstrapped
la '    if !may_load {' \
   '    if false && !may_load {' \
   not_loaded_is_loaded_again_only_when_it_may
# LA4 the reload is not read back
la '    if up.ok() && matches!(loaded(&l.print(e.label)), Loaded::Yes { .. }) {' \
   '    if up.ok() {' \
   a_bootstrap_that_loads_nothing_fails_and_the_same_file_is_not_tried_again
# LA5 a failed file is tried again every look
la '    if failed.get(e.label) == Some(&hash) {' \
   '    if false && failed.get(e.label) == Some(&hash) {' \
   a_bootstrap_that_loads_nothing_fails_and_the_same_file_is_not_tried_again
# LA6 every reload of one boot is a new card
la '        Some(k) => format!("{RELOADED_ID}boot:{k}"),' \
   '        Some(k) => format!("{RELOADED_ID}boot:{k}:{at}"),' \
   one_boot_is_one_card_kept_on_disk
# LA7 the note is not kept on disk
la '    crate::platform::write_private_file(file, &b)' \
   '    { let _ = (file, &b); Ok(()) }' \
   one_boot_is_one_card_kept_on_disk
# LA8 the not-running card changes id every look (a dismissed one comes back)
la '        format!("{OFF_ID}{}", names.join(",")),' \
   '        format!("{OFF_ID}{}{at}", names.join(",")),' \
   the_off_card_names_each_and_keeps_its_first_time
# LA9 a plist whose label is not its file name is loaded
la '    if p.get("Label").and_then(PValue::as_str) != Some(e.label) {' \
   '    if false && p.get("Label").and_then(PValue::as_str) != Some(e.label) {' \
   a_plist_that_is_not_the_registered_one_is_left
# LA10 an agent whose script is missing is loaded
la '    if let Some(w) = want.iter().find(|w| !Path::new(w).is_file()) {' \
   '    if let Some(w) = want.iter().find(|w| false && !Path::new(w).is_file()) {' \
   a_missing_script_is_not_loaded
# LA11 a reload past the window still says it was the start
la '    let first = if n.at_boot {' \
   '    let first = if true || n.at_boot {' \
   a_reload_after_the_window_does_not_say_it_was_the_start
# LA12 past the window the others are still loaded (f163c r1 M1)
la '    reload && mark.is_some_and(|m| in_window(m, now))' \
   '    reload || mark.is_some_and(|m| in_window(m, now))' \
   past_the_window_or_without_the_switch_the_others_are_only_reported
# LA13 a plist whose program is not the registered one is loaded (3e53b r3 L1: catches drift, not a guard)
la '    if args.get(..want.len()) != Some(want.as_slice()) {' \
   '    if false && args.get(..want.len()) != Some(want.as_slice()) {' \
   a_plist_that_is_not_the_registered_one_is_left
# LA14 a disabled approval agent is still looked after (f163c N4)
la '    !disabled.contains(crate::consent_agent::LABEL)' \
   '    true || !disabled.contains(crate::consent_agent::LABEL)' \
   a_disabled_agent_is_left_and_not_looked_at
# LA15 a later aibd start of the same boot opens the window again (f163c r2 M)
la '    if let Some(m) = prev.filter(|m| same_boot(m, session, secs)) {' \
   '    if let Some(m) = prev.filter(|m| false && same_boot(m, session, secs)) {' \
   the_window_opens_once_a_boot_from_the_first_aibd_start
# LA15b the window counts from the boot time, not from the first aibd start
la '        window_from: now,' \
   '        window_from: secs.unwrap_or(now),' \
   the_window_opens_once_a_boot_from_the_first_aibd_start
# LA16 a reload leaves no note (was CA7; Andy 13:49 D1:頁面告訴一次)
la '    if reloaded.is_empty() {' \
   '    if true || reloaded.is_empty() {' \
   one_boot_is_one_card_kept_on_disk
