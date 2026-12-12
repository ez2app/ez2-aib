#!/usr/bin/env bash
# aib-knives: os=any
# TT1–TT16 (001c4 12-12, afb95 REVIEW-agy-1529-schedule-swarm A): a seat aibd starts one program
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
tw '        if let Some(tool) = tool_unlisted(brand, &line) {' \
   '        if let Some(tool) = tool_unlisted(brand, &line).filter(|_| false) {' "$ENDS"
# TT7 the list is turned round: the listed tool ends the turn
tw '    (!brand.tools().contains(&tool.as_str())).then(|| {' \
   '    (brand.tools().contains(&tool.as_str())).then(|| {' "$ENDS"
# TT8 the turn has no limit
tw '        let end = Instant::now().checked_add(limit);' \
   '        let end = Instant::now().checked_add(limit + Duration::from_secs(20));' "$LATE"
# TT9 a turn cut at its limit does not say so
tw '            write_line(out_w, &stopped_line(&why, WHY_TIME, ms_since(began)));' \
   '            write_line(out_w, &stopped_line(&why, "", ms_since(began)));' "$LATE"
# TT10 nothing is cleared after a tool stop
tw '        if unlisted {' '        if unlisted && false {' "$ENDS"
# TT11 another conversation's copies are removed with this one's
ag '    for step in ["antigravity-cli", "worktrees", conv] {' \
   '    for step in ["antigravity-cli", "worktrees", conv].into_iter().take(2) {' \
   agy_wire::tests::only_this_conversations_copies_are_removed
case "$(uname -s)" in Darwin | Linux)
# TT12 a link in the way is followed
ag '        std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())' \
   '        std::fs::metadata(p).is_ok_and(|m| m.is_dir())' \
   agy_wire::tests::a_linked_copies_folder_is_not_followed
;; esac
# TT13 a turn agy cut itself reads as an answer
ag '            let late = text("finished_reason") == "print_timeout";' \
   '            let late = text("finished_reason") == "never";' \
   agy_wire::tests::agys_own_time_limit_is_a_cut_turn_not_an_answer
# TT14 a grok tool with no name is passed over
kn aibd/src/grok_wire.rs '                .unwrap_or(crate::turn_wire::UNNAMED)' \
   '                .unwrap_or(SEEN_TOOLS[0])' \
   grok_wire::tests::only_groks_own_search_goes_on
# TT15 a copilot worker is not seen
kn aibd/src/copilot_wire.rs 'kind.starts_with("subagent.")' 'kind.starts_with("sub-agent.")' \
   copilot_wire::tests::any_copilot_tool_is_off_the_list
# TT16 an agy turn starts without its own time limit
kn aib-seatopen/src/pipe.rs '    ("--print-timeout", Some("25m")),
' '' pipe::tests::agy_safe_reads_the_prompt_from_stdin_and_refuses_what_gives_tools_back aib-seatopen
