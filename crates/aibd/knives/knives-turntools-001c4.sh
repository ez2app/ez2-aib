#!/usr/bin/env bash
# aib-knives: os=any
# TT1–TT25, EF1–EF11 (001c4 12-12, afb95 REVIEW-agy-1529-schedule-swarm A): a seat aibd starts one program
# a turn for (agy, grok, copilot) may be seen to use only the tools on its brand's list; anything
# else, and a turn past its time, stops the whole tree. Each, broken, turns its own test red.
# Run from the repo root. TT12 needs unix links.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kn() { python3 -I scripts/knife.py "crates/$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p "${5:-aibd}" --locked --lib "$4"; }
tw() { kn aibd/src/turn_wire.rs "$@"; }
ag() { kn aibd/src/agy_wire.rs "$@"; }
LIST=agy_wire::tests::a_step_names_its_tool_and_only_the_listed_go_on
ENDS=turn_wire::tests::a_tool_not_on_the_list_ends_the_turn_there
LATE=turn_wire::tests::a_turn_that_does_not_end_is_stopped_at_its_limit
# TT1 timers are on agy's list
ag '    "ask_question",
    "read_file",' '    "ask_question",
    "schedule",
    "read_file",' "$LIST"
# TT2 swarm is on agy's list
ag '    "ask_question",
    "read_file",' '    "ask_question",
    "swarm",
    "read_file",' "$LIST"
# TT3 a worker's step is told by its tool's name alone
ag '            Some(n) => format!("{kind}: {n}"),' \
   '            Some(n) => n.to_owned(),' "$LIST"
# TT4 a step of an unknown kind with no name is passed over
ag '            None => kind.to_owned(),' \
   '            None => return None,' "$LIST"
# TT5 a tool the settings must refuse came back done, and the turn goes on
ag '        Some(n) if REFUSED_TOOLS.contains(&n) && said("state") == Some("DONE") => {' \
   '        Some(n) if REFUSED_TOOLS.contains(&n) && said("state") == Some("NEVER") => {' "$LIST"
# TT6 the turn's lines are not looked at for tools
tw '            if let Some(tool) = tool_unlisted(tools, used, &line) {' \
   '            if let Some(tool) = tool_unlisted(tools, used, &line).filter(|_| false) {' "$ENDS"
# TT7 the list is turned round: the listed tool ends the turn
tw '    (!tools.contains(&tool.as_str())).then(|| {' \
   '    (tools.contains(&tool.as_str())).then(|| {' "$ENDS"
# TT8 the turn has no limit
tw '        let end = Instant::now().checked_add(limit);' \
   '        let end = Instant::now().checked_add(limit + Duration::from_secs(20));' "$LATE"
# TT9 a turn cut at its limit does not say so
tw '            write_line(out_w, &stopped_line(&why, WHY_TIME, ms_since(began)));' \
   '            write_line(out_w, &stopped_line(&why, "", ms_since(began)));' "$LATE"
# TT10 nothing is cleared after a turn
tw '                if let Some(said) = brand.clear_after_turn(&env, gone) {' \
   '                if let Some(said) = brand.clear_after_turn(&env, gone && false) {' "$ENDS"
# TT17 it is cleared while something of the turn still runs
tw '            self.alive.store(true, Ordering::SeqCst);' \
   '            self.alive.store(false, Ordering::SeqCst);' "$ENDS"
# TT11 another conversation's copies are removed with this one's
ag '        && std::fs::remove_dir_all(&dir).is_ok()' \
   '        && std::fs::remove_dir_all(&trees).is_ok()' \
   agy_wire::tests::only_this_conversations_copies_are_removed
case "$(uname -s)" in Darwin | Linux)
# TT12 a link in the way is followed (the two checks that see it, both gone)
ag '            .all(own)
        && real
' '            .all(|p| own(p) || real || true)
' \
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
kn aib-seatopen/src/pipe.rs '    ("--print-timeout", Some("9m30s")),
' '' pipe::tests::agy_safe_reads_the_prompt_from_stdin_and_refuses_what_gives_tools_back aib-seatopen
# EF (afb95 REVIEW-agy-1529-empty-folder): an agy seat's turns run in an empty folder aibd made,
# never in the project; a folder that does not pass, and the turn does not run
case "$(uname -s)" in Darwin | Linux)
ef() { kn aibd/src/agy_folder.rs "$1" "$2" "agy_folder::tests::$3"; }
# EF1 something in it
ef '    if inside.next().is_some() {' '    if inside.next().is_some() && false {' \
   a_folder_with_something_in_it_is_not_run_in
# EF2 a link in its place (the link's own check and the whole path's)
ef '        Ok(m) if m.is_dir() && !m.file_type().is_symlink() => {}' \
   '        Ok(m) if m.is_dir() || m.file_type().is_symlink() => return Ok(()),' a_link_is_not_run_in
# EF3 behind a link
ef '    if std::fs::canonicalize(dir).ok().as_deref() != Some(dir) {' \
   '    if std::fs::canonicalize(dir).is_err() {' a_folder_behind_a_link_is_not_run_in
# EF4 a .git above
ef '        for mark in [".git", ".agents"] {' '        for mark in [".agents"] {' \
   a_git_above_it_is_refused_and_the_next_place_used
# EF5 a .agents above
ef '        for mark in [".git", ".agents"] {' '        for mark in [".git"] {' \
   an_agents_above_it_is_refused_and_the_next_place_used
# EF6 a folder that is not aibd's
ef '    if !is_ours(dir) {' '    if !is_ours(dir) && false {' a_project_folder_is_never_run_in
# EF7 the turn's check does not look at the folder
kn aibd/src/sessions.rs '    crate::agy_folder::ready(&here).map_err(|why| format!("{why} (agy_folder)"))' \
   '    crate::agy_folder::ready(&here).or(Ok(()))' \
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
tw '    let mut active = locked(&st.active);
    if let Some(mut r) = active.take() {' \
   '    let run = locked(&st.active).take();
    if let Some(mut r) = run {' \
   turn_wire::tests::a_seat_stopped_while_the_limit_stops_its_turn_does_not_say_clean
# TT20 a turn past its limit waits for its output to close (aeb5c L3)
tw '            Ok(Msg::Late) | Err(_) => break,' \
   '            Ok(Msg::Late) => continue,
            Err(_) => break,' \
   turn_wire::tests::a_turn_past_its_limit_ends_with_its_output_still_open
# TT21 a line of a kind not measured is passed over (afb95 L3)
ag '    if !EVENTS.contains(&event) {' '    if !EVENTS.contains(&event) && false {' "$LIST"
# TT22 a copy is removed while a program of the turn may still run (afb95 L2)
ag '    if gone
        &&' '    if (gone || true)
        &&' agy_wire::tests::only_this_conversations_copies_are_removed
# TT23 a copy that stays is not told
ag '    tracing::warn!(
        "agy' '    if dir.exists() {
        return None;
    }
    tracing::warn!(
        "agy' agy_wire::tests::only_this_conversations_copies_are_removed
case "$(uname -s)" in Darwin | Linux)
# EF10 what an aibd that died left stays
ef '        .filter(|d| {
            let dir' '        .filter(|d| !d.exists())
        .filter(|d| {
            let dir' a_seats_folder_is_empty_its_own_and_the_owners_only
# EF11 what is already at the name is taken for the new folder
ef '    std::fs::create_dir(dir)
        .and_then' '    std::fs::create_dir_all(dir)
        .and_then' what_is_already_there_is_not_taken_for_a_new_folder
;; esac
# TT19 the turn stops it once it comes to the line, not the reader at the line
tw '                stop_active(&reader_st);
                let _ =' '                let _ = &reader_st;
                let _ =' turn_wire::tests::a_turn_is_stopped_though_nobody_reads_what_it_said
# TT24 an agy seat's second turn is refused for the word that goes on with its conversation
kn aibd/src/sessions.rs '    let words = crate::agy_wire::seat_words(&spec.argv);' \
   '    let words = crate::agy_wire::seat_words(&spec.argv).first().map_or(&[][..], |_| &spec.argv[..]);' \
   sessions::tests::an_agy_turn_runs_in_its_empty_folder_only
# TT25 any word that names a conversation is let in
ag '                .is_some_and(|id| conv_id(&json!(id)).is_some()) =>' \
   '                .is_some_and(|id| conv_id(&json!(id)).is_some() || true) =>' \
   agy_wire::tests::turn_two_picks_the_conversation_up
