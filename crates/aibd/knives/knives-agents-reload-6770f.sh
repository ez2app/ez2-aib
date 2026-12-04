#!/usr/bin/env bash
# aib-knives: os=unix
# LA1–LA23 (6770f 12-04 PLAN-agents-reload r5; f163c r1–r3 + 1fb1840746 L1 N, 3e53b r3 + 1fb1840746
# L1 L2, ebab8 14:33 L2): Ez2's own agents are loaded again after a restart with one switch, only
# within the boot's window and while print-disabled was read, never a disabled or unregistered one,
# read back; one card a boot, kept on disk with labels and codes only; a retired plist is quiet.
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
# LA2c a file name of any letters is put on the card (3e53b L1)
la '            (name_ok(&n)' \
   '            (!n.is_empty()' \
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
# LA8 the not-running card's id cannot tell agents apart (f163c L1)
la '        format!("{OFF_ID}{}", labels.join(",")),' \
   '        format!("{OFF_ID}{}", labels.len()),' \
   the_off_card_tells_each_agent_apart_and_says_the_tail_once
# LA9 a plist whose label is not its file name is loaded
la '    if p.get("Label").and_then(PValue::as_str) != Some(e.label) {' \
   '    if false && p.get("Label").and_then(PValue::as_str) != Some(e.label) {' \
   a_plist_that_is_not_the_registered_one_is_left
# LA10 an agent whose script is missing is loaded
la '    if want.iter().any(|w| !Path::new(w).is_file()) {' \
   '    if want.iter().any(|w| false && !Path::new(w).is_file()) {' \
   a_missing_script_is_not_loaded_and_a_retired_plist_is_quiet
# LA11 a reload past the window still says it was the start
la '    let first = if n.at_boot {' \
   '    let first = if true || n.at_boot {' \
   a_reload_after_the_window_does_not_say_it_was_the_start
# LA12 past the window the others are still loaded (f163c r1 M1)
la '    reload && disabled_read && mark.is_some_and(|m| in_window(m, now))' \
   '    reload && disabled_read && (true || mark.is_some_and(|m| in_window(m, now)))' \
   past_the_window_or_without_the_switch_the_others_are_only_reported
# LA12b print-disabled unread and the others still loaded (3e53b L2, f163c N1)
la '    reload && disabled_read && mark.is_some_and(|m| in_window(m, now))' \
   '    reload && (true || disabled_read) && mark.is_some_and(|m| in_window(m, now))' \
   past_the_window_or_without_the_switch_the_others_are_only_reported
# LA13 a plist whose program is not the registered one is loaded (catches drift, not a guard)
la '    if args.get(..want.len()) != Some(want.as_slice()) {' \
   '    if false && args.get(..want.len()) != Some(want.as_slice()) {' \
   a_plist_that_is_not_the_registered_one_is_left
# LA14 a disabled approval agent is still looked after (f163c N4)
la '    disabled.is_some_and(|d| !d.contains(crate::consent_agent::LABEL))' \
   '    disabled.is_some_and(|d| { let _ = d; true })' \
   a_disabled_agent_is_left_and_not_looked_at
# LA14b print-disabled unread and the approval agent still looked after (3e53b L2)
la '    disabled.is_some_and(|d| !d.contains(crate::consent_agent::LABEL))' \
   '    disabled.map_or(true, |d| !d.contains(crate::consent_agent::LABEL))' \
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
# LA17 a retired plist (taken away) is a card every look (ebab8 14:33 L2)
la '        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Seen::Gone,' \
   '        Err(err) if false && err.kind() == std::io::ErrorKind::NotFound => return Seen::Gone,' \
   a_missing_script_is_not_loaded_and_a_retired_plist_is_quiet
# LA18 a label written into the note file is shown (3e53b L1)
la '    n.reloaded.retain(|l| name_of(l).is_some());' \
   '    n.reloaded.retain(|l| !l.is_empty());' \
   a_note_on_disk_only_says_what_this_file_writes
# LA19 an unregistered name of any letters in the note file is shown
la '    n.unregistered.retain(|u| name_ok(u));' \
   '    n.unregistered.retain(|u| !u.is_empty());' \
   a_note_on_disk_only_says_what_this_file_writes
# LA20 a note of another shape (id / times) is taken
la '    let shape = n.card_id.starts_with(RELOADED_ID)' \
   '    let shape = true || n.card_id.starts_with(RELOADED_ID)' \
   a_note_on_disk_only_says_what_this_file_writes
# LA21 native agents loaded again are said to be bash ones (f163c N)
la '        let bash = if n.reloaded.iter().any(|l| is_bash(l)) {' \
   '        let bash = if true || n.reloaded.iter().any(|l| is_bash(l)) {' \
   one_boot_is_one_card_kept_on_disk
# LA22 a not-running label written into the note file is kept
la '    n.left.retain(|(l, _)| name_of(l).is_some());' \
   '    n.left.retain(|(l, _)| !l.is_empty());' \
   a_note_on_disk_only_says_what_this_file_writes
# LA23 the off card says the 登入項目 tail twice when the approval agent is off (f163c N3)
la '        .filter_map(|(l, w)| Some(format!("{}:{}", name_of(l)?, w.text())))' \
   '        .filter_map(|(l, w)| Some(format!("{}:{}{}", name_of(l)?, w.text(), if l.starts_with("page.") { "請不要在「登入項目」裡把 bash 整個打開" } else { "" })))' \
   the_off_card_tells_each_agent_apart_and_says_the_tail_once
