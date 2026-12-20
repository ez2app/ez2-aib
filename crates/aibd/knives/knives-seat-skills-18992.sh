#!/usr/bin/env bash
# aib-knives: os=any
# SK1–SK20 (SK15–SK20 r46 TERMINAL_ONLY by measurement, /heapdump refused; 18992 12-15; SK13 SK14 afb95 12-16 a preview reads none, the session said; SK10–SK12 origin, 9ad07 12-15 the page's AIB group; Andy 18:1x via 9ad07, DESIGN-seat-skills-18992-1215): a claude seat's
# skills are read from the answer to aibd's own initialize only, claude's internal and terminal
# commands left out, a non-builtin one said custom; only a claude stream-json seat is asked; the
# answer is never kept as output; the first text waits for it, never past its end.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# the test names written out: the knife contract reads only $1..$9
read_() { python3 -I scripts/knife.py crates/aibd/src/seat_skills.rs "$1" "$2" \
  --expect-fail seat_skills::tests::a_seats_skills_are_read_from_aibds_own_request_only \
  -- cargo test -p aibd --locked --lib seat_skills::tests::a_seats_skills_are_read_from_aibds_own_request_only; }
wait_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail seat_skills::tests::the_answer_is_not_output_and_the_first_text_waits_for_it_only_so_long \
  -- cargo test -p aibd --locked --lib seat_skills::tests::the_answer_is_not_output_and_the_first_text_waits_for_it_only_so_long; }
# SK1 another request's answer read (reason: another_request_read)
read_ '    if r.get("request_id").and_then(Value::as_str) != Some(REQUEST_ID) {' '    if r.get("request_id").and_then(Value::as_str) != Some(REQUEST_ID) && false {'
# SK2 claude's internal commands listed (reason: listed_wrong)
read_ '        && !name.starts_with("__")' '        && !name.starts_with("__-x")'
# SK3 the terminal's own commands listed (reason: listed_wrong)
read_ '        && !TERMINAL_ONLY.contains(&name)' '        && !TERMINAL_ONLY.contains(&"x")'
# SK4 a user's or project's command said builtin (reason: custom_said_builtin)
read_ '    let builtin = c.get("builtin").and_then(Value::as_bool) == Some(true);' '    let builtin = c.get("builtin").and_then(Value::as_bool) == Some(true) || true;'
# SK5 another program asked (reason: codex_asked)
read_ '    claude && stream' '    (claude || stream) && stream'
# SK6 the answer kept as output (reason: answer_kept_as_output)
wait_ crates/aibd/src/session_output.rs $'        if stream == "stdout" && crate::seat_skills::heard(&self.session, without_eol(raw)) {\n            return;' $'        if stream == "stdout" && crate::seat_skills::heard(&self.session, without_eol(raw)) && false {\n            return;'
# SK7 the first text waits on after the answer came (reason: waited_after_answer)
wait_ crates/aibd/src/seat_skills.rs '        while !self.answered() {' '        while !self.answered() || since.elapsed().as_secs() < 3 {'
# SK8 the wait not measured from the start (reason: waits_past_its_end)
wait_ crates/aibd/src/seat_skills.rs '            .begin(Some(since + crate::timers::SEAT_SKILLS_WAIT.max_lifetime));' '            .begin(Some(Instant::now() + crate::timers::SEAT_SKILLS_WAIT.max_lifetime + (since - since)));'
# SK9 the list not kept under the seat (reason: not_kept_for_seat)
wait_ crates/aibd/src/seat_skills.rs $'        kept().lock().unwrap_or_else(|e| e.into_inner()).insert(\n            seat,\n' $'        kept().lock().unwrap_or_else(|e| e.into_inner()).insert(\n            seat + "-x",\n'
# SK10 a name that only looks like aibd's plugin's said aib (reason: look_alike_said_aib)
read_ '    } else if name.starts_with(AIB_PLUGIN) && aib.iter().any(|a| a == name) {' '    } else if name.starts_with(AIB_PLUGIN) || aib.iter().any(|a| a == name) {'
# SK11 claude's own said aib or custom (reason: a builtin's origin)
read_ $'    if builtin {\n        "claude"' $'    if builtin && name.is_empty() {\n        "claude"'
# SK12 the page given the wrong origin (reason: origin of claude's own)
read_ '        "origin": origin(name, builtin, crate::seat_plugins::aib_names()),' '        "origin": origin(name, !builtin, crate::seat_plugins::aib_names()),'
# SK13 (afb95 REVIEW-seat-skills-3e013bea95 ②) a preview token reads a seat's skills (reason: preview_reads_skills)
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs \
  '    if page.preview && kind.as_deref() != Some(crate::web_custom::STATE) {' \
  '    if page.preview && kind.as_deref() != Some(crate::web_custom::STATE) && kind.as_deref() != Some(crate::seat_skills::LIST) {' \
  --expect-fail seat_skills::tests::a_preview_reads_no_seats_skills \
  -- cargo test -p aibd --locked --lib seat_skills::tests::a_preview_reads_no_seats_skills
# SK14 (afb95 N3) the page not told which opening of the seat said them (reason: session_not_said)
wait_ crates/aibd/src/seat_skills.rs '            (crate::sessions::now_rfc3339(), session.to_owned(), list),' '            (crate::sessions::now_rfc3339(), session.to_owned() + "-x", list),'
# SK15–SK19 (r46, 9ad07 on FACTS-claude-commands-act-18992-1218: TERMINAL_ONLY by measurement, /heapdump refused)
hd_() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail seat_skills::tests::heapdump_is_not_listed_and_not_typed \
  -- cargo test -p aibd --locked --lib seat_skills::tests::heapdump_is_not_listed_and_not_typed; }
# SK15 doctor left out again though the pipe runs it (reason: listed_wrong)
read_ 'pub const TERMINAL_ONLY: [&str; 2] = ["focus", "fast"];' 'pub const TERMINAL_ONLY: [&str; 3] = ["focus", "fast", "doctor"];'
# SK16 heapdump listed (reason: heapdump_listed)
hd_ crates/aibd/src/seat_skills.rs '        && !REFUSED.contains(&name)' '        && !REFUSED.contains(&"x")'
# SK17 a typed /heapdump goes to the seat (reason: heapdump_typed)
hd_ crates/aibd/src/seat_skills.rs '        .find(|r| r.eq_ignore_ascii_case(name))' '        .find(|r| r.eq_ignore_ascii_case(name) && !name.is_empty() && false)'
# SK20 (afb95 N1) /HEAPDUMP in capitals goes to the seat (reason: heapdump_typed)
hd_ crates/aibd/src/seat_skills.rs '        .find(|r| r.eq_ignore_ascii_case(name))' '        .find(|r| **r == name)'
# SK18 a longer name or a word in a sentence refused (reason: other_text_refused)
hd_ crates/aibd/src/seat_skills.rs '    let cmd = text.trim_start().strip_prefix('"'"'/'"'"')?;' '    let cmd = text.trim_start().trim_start_matches(|c: char| c != '"'"'/'"'"').strip_prefix('"'"'/'"'"')?;'
# SK19 the input does not ask (reason: heapdump_typed; a source-string check, afb95 N2)
hd_ crates/aibd/src/seat_input.rs '    if let Some(n) = crate::seat_skills::refused_slash(text) {' '    if let Some(n) = crate::seat_skills::refused_slash(text).filter(|_| false) {'
