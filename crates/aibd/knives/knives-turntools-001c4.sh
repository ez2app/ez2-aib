#!/usr/bin/env bash
# aib-knives: os=any
# TT1–TT30, EF1–EF13 (001c4 12-12, afb95 REVIEW-agy-1529-schedule-swarm A): a seat aibd starts one program
# a turn for (agy, grok, copilot) may be seen to use only the tools on its brand's list; anything
# else, and a turn past its time, stops the whole tree. Each, broken, turns its own test red.
# Run from the repo root. TT12 needs unix links.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kn() { python3 -I scripts/knife.py "crates/$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aibd --locked --lib "$4"; }
# each calls knife.py itself: CI's knife-anchors does not see a knife behind two functions
# and names its test in full: the contract (aib-xtask knife-spec) reads no variable but $1..$9
tw() { python3 -I scripts/knife.py crates/aibd/src/turn_wire.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "$3"; }
ag() { python3 -I scripts/knife.py crates/aibd/src/agy_wire.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "$3"; }
# TT1 timers are on agy's list
ag $'    "ask_question",\n    "read_file",' $'    "ask_question",\n    "schedule",\n    "read_file",' agy_wire::tests::a_step_names_its_tool_and_only_the_listed_go_on
# TT2 swarm is on agy's list
ag $'    "ask_question",\n    "read_file",' $'    "ask_question",\n    "swarm",\n    "read_file",' agy_wire::tests::a_step_names_its_tool_and_only_the_listed_go_on
# TT3 a worker's step is told by its tool's name alone
ag '            Some(n) => format!("{kind}: {n}"),' \
   '            Some(n) => n.to_owned(),' agy_wire::tests::a_step_names_its_tool_and_only_the_listed_go_on
# TT4 a step of an unknown kind with no name is passed over
ag '            None => kind.to_owned(),' \
   '            None => return None,' agy_wire::tests::a_step_names_its_tool_and_only_the_listed_go_on
# TT5 a tool the settings must refuse came back done, and the turn goes on
ag '        Some(n) if REFUSED_TOOLS.contains(&n) && said("state") == Some("DONE") => {' \
   '        Some(n) if REFUSED_TOOLS.contains(&n) && said("state") == Some("NEVER") => {' agy_wire::tests::a_step_names_its_tool_and_only_the_listed_go_on
# TT6 the turn's lines are not looked at for tools
tw '            if let Some(tool) = tool_unlisted(tools, used, &line) {' \
   '            if let Some(tool) = tool_unlisted(tools, used, &line).filter(|_| false) {' turn_wire::tests::a_tool_not_on_the_list_ends_the_turn_there
# TT7 the list is turned round: the listed tool ends the turn
tw '    (!tools.contains(&tool.as_str())).then(|| {' \
   '    (tools.contains(&tool.as_str())).then(|| {' turn_wire::tests::a_tool_not_on_the_list_ends_the_turn_there
# TT8 the turn has no limit
tw '        let end = Instant::now().checked_add(limit);' \
   '        let end = Instant::now().checked_add(limit + Duration::from_secs(20));' turn_wire::tests::a_turn_that_does_not_end_is_stopped_at_its_limit
# TT9 a turn cut at its limit does not say so
tw '            write_line(out_w, &stopped_line(&why, WHY_TIME, ms_since(began)));' \
   '            write_line(out_w, &stopped_line(&why, "", ms_since(began)));' turn_wire::tests::a_turn_that_does_not_end_is_stopped_at_its_limit
# TT10 nothing is cleared after a turn
tw '                if let Some(said) = brand.clear_after_turn(&env, gone) {' \
   '                if let Some(said) = brand.clear_after_turn(&env, gone && false) {' turn_wire::tests::a_tool_not_on_the_list_ends_the_turn_there
# TT17 it is cleared while something of the turn still runs
tw '            self.alive.store(true, Ordering::SeqCst);' \
   '            self.alive.store(false, Ordering::SeqCst);' turn_wire::tests::a_tool_not_on_the_list_ends_the_turn_there
# TT11 another conversation's copies are removed with this one's
ag '        && std::fs::remove_dir_all(&dir).is_ok()' \
   '        && std::fs::remove_dir_all(&trees).is_ok()' \
   agy_wire::tests::only_this_conversations_copies_are_removed
case "$(uname -s)" in Darwin | Linux)
# TT12 a link in the way is followed (the two checks that see it, both gone)
ag $'            .all(own)\n        && real\n' $'            .all(|p| own(p) || real || true)\n' \
   agy_wire::tests::a_linked_copies_folder_is_not_followed
;; esac
# TT13 a turn agy cut itself reads as an answer
ag '            let late = text("finished_reason") == "print_timeout";' \
   '            let late = text("finished_reason") == "never";' \
   agy_wire::tests::agys_own_time_limit_is_a_cut_turn_not_an_answer
# TT14 a grok tool with no name is passed over
kn aibd/src/grok_wire.rs '            .unwrap_or(crate::turn_wire::UNNAMED)' \
   '            .unwrap_or(SEEN_TOOLS[0])' \
   grok_wire::tests::only_groks_own_search_goes_on
# TT15 a copilot worker is not seen
kn aibd/src/copilot_wire.rs 'kind.starts_with("subagent.")' 'kind.starts_with("sub-agent.")' \
   copilot_wire::tests::any_copilot_tool_is_off_the_list
# TT16 an agy turn starts without its own time limit
python3 -I scripts/knife.py crates/aib-seatopen/src/pipe.rs $'    ("--print-timeout", Some("9m30s")),\n' '' --expect-fail pipe::tests::agy_safe_reads_the_prompt_from_stdin_and_refuses_what_gives_tools_back \
   -- cargo test -p aib-seatopen --locked --lib pipe::tests::agy_safe_reads_the_prompt_from_stdin_and_refuses_what_gives_tools_back
# EF (afb95 REVIEW-agy-1529-empty-folder): an agy seat's turns run in an empty folder aibd made,
# never in the project; a folder that does not pass, and the turn does not run
case "$(uname -s)" in Darwin | Linux)
ef() { python3 -I scripts/knife.py crates/aibd/src/agy_folder.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "$3"; }
# EF1 something in it
ef '    if inside.next().is_some() {' '    if inside.next().is_some() && false {' \
   agy_folder::tests::a_folder_with_something_in_it_is_not_run_in
# EF2 a link in its place (the link's own check and the whole path's)
ef '        Ok(m) if m.is_dir() && !m.file_type().is_symlink() => {}' \
   '        Ok(m) if m.is_dir() || m.file_type().is_symlink() => return Ok(()),' agy_folder::tests::a_link_is_not_run_in
# EF3 behind a link
ef '    if std::fs::canonicalize(dir).ok().as_deref() != Some(dir) {' \
   '    if std::fs::canonicalize(dir).is_err() {' agy_folder::tests::a_folder_behind_a_link_is_not_run_in
# EF4 a .git above
ef '        for mark in [".git", ".agents"] {' '        for mark in [".agents"] {' \
   agy_folder::tests::a_git_above_it_is_refused_and_the_next_place_used
# EF5 a .agents above
ef '        for mark in [".git", ".agents"] {' '        for mark in [".git"] {' \
   agy_folder::tests::an_agents_above_it_is_refused_and_the_next_place_used
# EF6 a folder that is not aibd's
ef '    if !is_ours(dir) {' '    if !is_ours(dir) && false {' agy_folder::tests::a_project_folder_is_never_run_in
# EF7 the turn's check does not look at the folder
kn aibd/src/sessions.rs '    let folder = || crate::agy_folder::ready(&here).map_err(|why| format!("{why} (agy_folder)"));' \
   '    let folder = || crate::agy_folder::ready(&here).or(Ok::<(), String>(()));' \
   sessions::tests::an_agy_turn_runs_in_its_empty_folder_only
# EF8 the seat is handed the folder the request names
kn aibd/src/sessions.rs '    req.cwd = Some(d.clone());' \
   '    req.cwd = req.cwd.take().or(Some(d.clone()));' \
   sessions::tests::an_agy_seat_is_not_handed_the_project
;; esac
# EF9 agy counts as one that opens on Windows
kn aibd/src/session_policy_setup.rs '(name == COPILOT || name == "agy")' '(name == COPILOT)' \
   session_policy_setup::tests::copilot_does_not_open_on_windows_yet
# TT18 the limit lets go of the turn before it is stopped (aeb5c M1)
tw $'    if let Some(mut r) = active.take() {\n        let s' \
   $'    let run = active.take();\n    drop(active);\n    if let Some(mut r) = run {\n        let s' \
   turn_wire::tests::a_seat_stopped_while_the_limit_stops_its_turn_does_not_say_clean
# TT20 a turn past its limit waits for its output to close (aeb5c L3)
tw '            Ok(Msg::Late) | Err(_) => break,' \
   $'            Ok(Msg::Late) => continue,\n            Err(_) => break,' \
   turn_wire::tests::a_turn_past_its_limit_ends_with_its_output_still_open
# TT21 a line of a kind not measured is passed over (afb95 L3)
ag '    if !EVENTS.contains(&event) {' '    if !EVENTS.contains(&event) && false {' agy_wire::tests::a_step_names_its_tool_and_only_the_listed_go_on
# TT22 a copy is removed while a program of the turn may still run (afb95 L2)
ag $'    if gone\n        &&' $'    if (gone || true)\n        &&' agy_wire::tests::only_this_conversations_copies_are_removed
# TT23 a copy that stays is not told
ag $'    tracing::warn!(\n        "agy' $'    if dir.exists() {\n        return None;\n    }\n    tracing::warn!(\n        "agy' agy_wire::tests::only_this_conversations_copies_are_removed
case "$(uname -s)" in Darwin | Linux)
# EF10 what an aibd that died left stays
ef $'        .filter(|d| {\n            let dir' $'        .filter(|d| !d.exists())\n        .filter(|d| {\n            let dir' agy_folder::tests::a_seats_folder_is_empty_its_own_and_the_owners_only
# EF11 what is already at the name is taken for the new folder
ef $'    std::fs::create_dir(dir)\n        .and_then' $'    std::fs::create_dir_all(dir)\n        .and_then' agy_folder::tests::what_is_already_there_is_not_taken_for_a_new_folder
;; esac
# TT19 the reader does not stop it at the line
tw '            stop_active(&reader_st, this);' \
   '            let _ = (&reader_st, this);' turn_wire::tests::a_turn_is_stopped_though_nobody_reads_what_it_said
# TT24 an agy seat's second turn is refused for the word that goes on with its conversation
kn aibd/src/sessions.rs '    let words = crate::agy_wire::seat_words(&spec.argv);' \
   '    let words = crate::agy_wire::seat_words(&spec.argv).first().map_or(&[][..], |_| &spec.argv[..]);' \
   sessions::tests::an_agy_turn_runs_in_its_empty_folder_only
# TT25 any word that names a conversation is let in
ag '                .is_some_and(|id| conv_id(&json!(id)).is_some()) =>' \
   '                .is_some_and(|id| conv_id(&json!(id)).is_some() || true) =>' \
   agy_wire::tests::turn_two_picks_the_conversation_up
case "$(uname -s)" in Darwin | Linux)
# EF12 agy is asked its version before its folder is looked at: one cleared away stays away (afb95 r2 L1)
kn aibd/src/sessions.rs $'    if !is_work {\n        folder()?;\n    }\n    let printed' '    let printed' \
   sessions::tests::an_agy_turn_runs_in_its_empty_folder_only
# EF13 the folder is not looked at again right before the turn
kn aibd/src/sessions.rs $'(agy_plugins)"))?;\n    // last, right before the program starts: the empty folder, never the project (afb95\n    // REVIEW-agy-1529-empty-folder)\n    if !is_work {\n        folder()?;\n    }' $'(agy_plugins)"))?;\n    let _ = is_work;' \
   sessions::tests::an_agy_turn_runs_in_its_empty_folder_only
;; esac
# TT26 a stop that could not say the programs are gone counts as gone (afb95 r2 L2)
tw '        if !s.releases_slot() {' \
   '        if matches!(s.status, StopStatus::TreeNotClean) || !s.survivors.is_empty() {' turn_wire::tests::a_tool_not_on_the_list_ends_the_turn_there
# TT27 the reader of a turn that is over stops the turn that runs now (aeb5c r2 L1)
tw '    if st.turn.load(Ordering::SeqCst) != turn {' \
   '    if st.turn.load(Ordering::SeqCst) < turn {' \
   turn_wire::tests::what_got_away_from_one_turn_does_not_stop_the_next
# TT28 the brand says stop and the tree is stopped after the line is written (aeb5c r2 L2)
tw $'        if cut {\n            stop_active(st, this);\n        }\n        for' '        for' \
   turn_wire::tests::a_brand_that_says_stop_is_not_kept_waiting_by_its_reader
# TT29 what waits for its reader has no end (aeb5c r2 L3)
# (still counted as it comes: uncounted, what is taken off it wraps round and stops the turn all the same)
tw '            if size + reader_waits.fetch_add(size, Ordering::SeqCst) >= OUT_WAITS_MAX {' \
   '            if size + reader_waits.fetch_add(size, Ordering::SeqCst) >= OUT_WAITS_MAX * 1024 {' \
   turn_wire::tests::a_turn_that_floods_its_output_is_stopped
# TT30 a line that cannot be read is the end of the output (afb95 r2 N1)
tw '                Err(_) => break Msg::Unread("its output could not be read"),' \
   '                Err(_) => break Msg::Closed,' \
   turn_wire::tests::a_turn_whose_output_cannot_be_read_is_stopped
