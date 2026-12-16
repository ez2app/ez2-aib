#!/usr/bin/env bash
# aib-knives: os=unix
# NO1–NO15 (18992 12-17; 9ad07 r41, Andy 「待決裡每則都要有按鈕」): a decide line carries 2–6
# short answers the page draws as buttons, and no other line does; the journal and a user page
# get lengths and hashes only; the MCP tool passes them; version says aibd takes them. Each,
# broken, turns its own test red. Run from the repo root; -eo pipefail like `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
nd() { python3 -I scripts/knife.py crates/aibd/src/seat_now.rs "$1" "$2" \
  --expect-fail a_decide_line_offers_two_to_six_short_answers_and_no_other_line_does \
  -- cargo test -p aibd --locked --lib seat_now::tests::a_decide_line_offers_two_to_six_short_answers_and_no_other_line_does; }
nj() { python3 -I scripts/knife.py crates/aibd/src/seat_now.rs "$1" "$2" \
  --expect-fail options_are_counted_in_the_journal_and_hashed_for_a_user_page \
  -- cargo test -p aibd --locked --lib seat_now::tests::options_are_counted_in_the_journal_and_hashed_for_a_user_page; }
# NO1 options on a busy / reply line (red on options_off_decide)
nd '    if options.is_some() && state != "decide" {' \
   '    if options.is_some() && state == "clear" {'
# NO2 seven answers (red on seven_options)
nd '    if list.len() < OPTIONS_MIN || list.len() > OPTIONS_MAX {' \
   '    if list.len() < OPTIONS_MIN || list.len() > OPTIONS_MAX + 1 {'
# NO3 one answer (red on one_option)
nd '    if list.len() < OPTIONS_MIN || list.len() > OPTIONS_MAX {' \
   '    if list.len() < OPTIONS_MIN - 1 || list.len() > OPTIONS_MAX {'
# NO4 an answer past 40 characters (red on long_option)
nd '            && s.chars().count() <= MAX_OPTION' \
   '            && s.chars().count() <= MAX_OPTION + 1'
# NO5 a space at an end kept (red on untrimmed_option)
nd '            && s.trim() == s' \
   '            && s.trim() == s.trim()'
# NO6 a hidden character kept, a newline still refused (red on hidden_char_option)
nd '            && !s.chars().any(aib_approve::text::is_bad_char)' \
   "            && !s.chars().any(|c| c == '\\n')"
# NO7 the same answer twice (red on option_twice)
nd '            && !out.iter().any(|x| x == s);' \
   '            && !out.iter().any(|x| x == s && x.is_empty());'
# NO14 an answer starting with / (a skill on the person's page) taken (red on slash_option)
nd "            && !s.starts_with(['/', '!'])" \
   "            && !s.starts_with(['!'])"
# NO15 an answer starting with ! (a shell line) taken (red on bang_option)
nd "            && !s.starts_with(['/', '!'])" \
   "            && !s.starts_with(['/'])"
# NO8 an empty answer (red on empty_option)
nd '        let ok = !s.is_empty()' \
   '        let ok = s.len() < usize::MAX'
# NO9 the parse no longer takes the field (red on decide_options_lost)
nd '                | "options"' \
   '                | "options_"'
# NO10 the journal keeps the words (red on journal_options)
nj '            "options": n.options.as_ref().map(|o| o.iter().map(|s| text(Some(s))).collect::<Vec<_>>()),' \
   '            "options": n.options.as_ref().map(|o| o.iter().map(|s| json!(s).as_str().map(|_| json!(s)).or(text(Some(s)))).collect::<Vec<_>>()),'
# NO11 a user page sees the words (red on user_page_sees_options)
nj '        if let Some(o) = n.options.as_ref() {' \
   '        if let Some(o) = n.options.as_ref().filter(|_| !user_page) {'
# NO12 the MCP tool drops the answers (red on options_not_sent)
python3 -I scripts/knife.py crates/aibd/src/ctl.rs \
  '        "item", "done", "total", "state", "track", "why", "idea", "next", "options",' \
  '        "item", "done", "total", "state", "track", "why", "idea", "next", "options_",' \
  --expect-fail a_seat_notes_the_tree_and_sets_its_line_as_itself \
  -- cargo test -p aibd --locked --bin aibd ctl::tests::a_seat_notes_the_tree_and_sets_its_line_as_itself
# NO13 version no longer says aibd takes them (red on capabilities_no_options)
python3 -I scripts/knife.py crates/aibd/src/workspace.rs \
  '            "now_options": {"min": crate::seat_now::OPTIONS_MIN, "max": crate::seat_now::OPTIONS_MAX, "chars": crate::seat_now::MAX_OPTION},' \
  '            "now_option": {"min": crate::seat_now::OPTIONS_MIN, "max": crate::seat_now::OPTIONS_MAX, "chars": crate::seat_now::MAX_OPTION},' \
  --expect-fail a_decide_line_brings_its_answers_to_the_page_and_only_a_decide_line \
  -- cargo test -p aibd --locked --test seat_now a_decide_line_brings_its_answers_to_the_page_and_only_a_decide_line
