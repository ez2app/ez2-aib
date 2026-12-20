#!/usr/bin/env bash
# aib-knives: os=unix
# N4GK1–3, N4TD1–4, N4CX1–5, N4SW1–6, N4WY1–3, N4RC1–3, N4MS1–2, N4GE1–5, N4AP1–2, N4GD1–5, N4MN1–7, N4CM1–2, N4PQ1–10 (08de5 11-29; ebab8 04:39 / 04:53 dispatch, Andy's n=60 try): the file
# grok's installer links `grok` to is still grok (its checks run, one program a turn), a listed
# brand whose real file is not known as that brand starts nothing; a turn's result with no time
# of its own says the turn's, never 0, and one with its own keeps it; a codex seat's answer and
# its turn's end are kept again in the shape the page draws, right after codex's own lines.
# A 補登 changes an entry of an unmeasured version to the measured one of a fixed folder: a file
# not its maker's is never taken or run, a version is asked with an empty environment, and the
# change and the measured choice both reach the add.
# Each rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file and test target
gw() { python3 -I scripts/knife.py crates/aibd/src/grok_wire.rs "$1" "$2" --expect-fail "grok_wire::tests::$3" \
  -- cargo test -p aibd --locked --lib "grok_wire::tests::$3"; }
ss() { python3 -I scripts/knife.py crates/aibd/src/sessions.rs "$1" "$2" --expect-fail "sessions::tests::$3" \
  -- cargo test -p aibd --locked --lib "sessions::tests::$3"; }
tw() { python3 -I scripts/knife.py crates/aibd/src/turn_wire.rs "$1" "$2" --expect-fail "turn_wire::tests::$3" \
  -- cargo test -p aibd --locked --lib "turn_wire::tests::$3"; }
# N4GK1 the installer's file is not taken as grok (the seat starts unchecked and stays open)
gw '    versioned.is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))' \
   '    versioned.is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit())) && false // knife' \
   grok_binary_name_matches_plain_and_path
# N4GK2 any name starting grok- is taken as grok
gw '    versioned.is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))' \
   '    versioned.is_some_and(|rest| !rest.is_empty()) // knife' \
   grok_binary_name_matches_plain_and_path
# N4GK3 a listed brand whose real file is not known as it starts all the same
ss '    if let Some((brand, _)) = brands.iter().find(|(_, is)| is(argv0) && !is(&real)) {' \
   '    if let Some((brand, _)) = brands.iter().find(|(_, is)| is(argv0) && !is(&real) && false) { // knife' \
   a_grok_its_installer_links_is_still_checked_and_an_unknown_real_file_starts_nothing
# N4TD1 a result with no time of its own is left without one
tw '        Some(o) if is_result && !said => {' \
   '        Some(o) if is_result && !said && false => { // knife' \
   a_result_with_no_time_of_its_own_says_the_turn_s
# N4TD2 a brand's own time is replaced
tw '        Some(o) if is_result && !said => {' \
   '        Some(o) if is_result && (!said || true) => { // knife' \
   a_result_with_no_time_of_its_own_says_the_turn_s
# N4TD3 a turn of no measurable time says 0 (the page reads 0 as none said)
tw '            o.insert("duration_ms".to_owned(), json!(ms.max(1)));' \
   '            o.insert("duration_ms".to_owned(), json!(ms)); // knife' \
   a_result_with_no_time_of_its_own_says_the_turn_s
# N4TD4 the brand's result line is written as it came, untimed
tw '            write_line(out_w, &result_timed(&out_line, ms_since(began)));' \
   '            write_line(out_w, &out_line); // knife' \
   every_turn_goes_through_aibds_spawn_and_its_stop_is_reported
cw() { python3 -I scripts/knife.py crates/aibd/src/codex_wire.rs "$1" "$2" --expect-fail "codex_wire::tests::$3" \
  -- cargo test -p aibd --locked --lib "codex_wire::tests::$3"; }
so() { python3 -I scripts/knife.py crates/aibd/src/session_output.rs "$1" "$2" --expect-fail "session_output::tests::$3" \
  -- cargo test -p aibd --locked --lib "session_output::tests::$3"; }
sc() { python3 -I scripts/knife.py crates/aibd/src/sessions.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --test seat_codex "$3"; }
# N4CX1 the model's finished message is not shown
cw '                if text.is_empty() {' \
   '                if text.is_empty() || true { // knife' \
   a_codex_answer_is_shown_as_every_other_brands
# N4CX2 the turn's end is not shown (the page never sees the turn over)
cw '            Some("turn/completed") => {' \
   '            Some("turn/completed") if false => { // knife' \
   a_codex_answer_is_shown_as_every_other_brands
# N4CX3 a request of codex's own (it has an id) is shown as the model's answer
cw '        if v.get("id").is_some() {' \
   '        if v.get("id").is_some() && false { // knife' \
   a_codex_answer_is_shown_as_every_other_brands
# N4CX4 what is made of a line is not kept (001c4 12-15 re-anchored: 18e5cac309 / b58db pass the line's turn `t`; the knife uses `t` too so it still builds under -D warnings)
so '            let _ = self.keep(&mut st, stream, l.as_bytes(), false, t);' \
   '            let _ = (l, t); // knife' \
   what_more_makes_of_a_stdout_line_is_kept_right_after_it
# N4CX5 a codex seat's output is started without the lines made for the page
sc '            let more = pipe.as_ref().is_some_and(|p| p.codex.is_some()).then(|| {' \
   '            let more = pipe.as_ref().is_some_and(|p| p.codex.is_some() && false).then(|| { // knife' \
   a_codex_seat_is_spoken_to_in_its_protocol
sw() { python3 -I scripts/knife.py crates/aibd/src/session_policy_swap.rs "$1" "$2" --expect-fail "session_policy_swap::tests::$3" \
  -- cargo test -p aibd --locked --lib "session_policy_swap::tests::$3"; }
sa() { python3 -I scripts/knife.py crates/aibd/src/session_policy_add.rs "$1" "$2" --expect-fail "session_policy_add::tests::$3" \
  -- cargo test -p aibd --locked --lib "session_policy_add::tests::$3"; }
# N4SW1 a candidate that is not its maker's is taken (and run)
sw '            if (ask.signed)(name, &real).ok()?.as_deref() != signer {' \
   '            if false && (ask.signed)(name, &real).ok()?.as_deref() != signer { // knife' \
   an_entry_of_an_unmeasured_version_is_swapped_for_the_measured_one_in_a_fixed_folder
# N4SW2 a version is asked with aibd's own environment
sw '        .env_clear()' \
   '        .env_remove("AIBD_KNIFE") // knife' \
   a_version_is_asked_with_an_empty_environment_and_a_home_of_its_own
# N4SW3 an add leaves the entry of an unmeasured version as it is
sa '    let swaps = crate::session_policy_swap::find(old_text, fixed, cfg!(windows), ask);' \
   '    let swaps: Vec<crate::session_policy_swap::Swap> = Vec::new(); // knife' \
   an_entry_of_an_unmeasured_version_is_changed_in_the_same_add
# N4SW4 a program the look met as an older one is added as that older one
sa '    let found = crate::session_policy_swap::prefer(found, fixed, cfg!(windows), ask);' \
   '    let found = found.to_vec(); // knife' \
   an_entry_of_an_unmeasured_version_is_changed_in_the_same_add
# N4SW5 a program that never answers is run again at every asking
sw '    if tries >= VERSION_TRIES {' \
   '    if tries >= VERSION_TRIES && false { // knife' \
   a_version_is_asked_once_and_a_silent_program_is_given_up
# N4SW6 a version that was printed is not kept (the program runs at every read of the state)
sw '        keep(&VERSIONS, key, &printed);' \
   '        let _ = (&VERSIONS, key); // knife' \
   a_version_is_asked_once_and_a_silent_program_is_given_up
se() { python3 -I scripts/knife.py crates/aibd/src/seats.rs "$1" "$2" --expect-fail "seats::tests::$3" \
  -- cargo test -p aibd --locked --lib "seats::tests::$3"; }
# N4WY1 an open's refusal does not say why (the page can only say it did not start)
se '    if let Some(why) = crate::revive::start_reason(&e.1) {' \
   '    if let Some(why) = crate::revive::start_reason(&e.1).filter(|_| false) { // knife' \
   a_gate_refusal_says_why_in_a_fixed_word
# N4WY2 a seat does not keep why its program was refused (a stopped seat says nothing once the page is loaded again)
se '                .insert(seat_id.to_owned(), w);' \
   '                .remove(seat_id).map(|_| w); // knife' \
   a_seat_keeps_why_its_program_was_last_refused_as_a_fixed_word_only
# N4WY3 a word that is not aibd's own is kept as the reason
se '            .find(|known| *known == w)' \
   '            .find(|known| *known == w || true) // knife' \
   a_seat_keeps_why_its_program_was_last_refused_as_a_fixed_word_only
uq() { python3 -I scripts/knife.py crates/aibd/src/usage.rs "$1" "$2" --expect-fail "usage::tests::$3" \
  -- cargo test -p aibd --locked --lib "usage::tests::$3"; }
# N4RC1 a reset credit already redeemed is counted as available
uq '        .filter(|c| c.status.as_deref() == Some("available"))' \
   '        .filter(|c| c.status.as_deref() == Some("available") || true) // knife' \
   codex_says_its_reset_credits_by_kind_and_nothing_else_of_them
# N4RC2 every credit listed is read, however many
uq '        .take(RESET_CREDITS_MAX)' \
   '        .take(usize::MAX) // knife' \
   codex_says_its_reset_credits_by_kind_and_nothing_else_of_them
# N4RC3 the reset credits never reach the page
uq '    if let Some(resets) = resets_of(v) {' \
   '    if let Some(resets) = resets_of(v).filter(|_| false) { // knife' \
   codex_says_its_reset_credits_by_kind_and_nothing_else_of_them
# N4MS1 a name that is not a plain model name is shown as it came
uq '                let model = model_shape(u.model.as_deref()?)?;' \
   '                let model = u.model.as_deref()?; // knife' \
   a_seat_shows_the_model_its_own_program_said
# N4MS2 a seat shows what an older session of it said
uq '        rows.sort_by_key(|u| u.order);' \
   '        rows.sort_by_key(|u| std::cmp::Reverse(u.order)); // knife' \
   a_seat_shows_the_model_its_own_program_said
# N4GE1 a grok seat starts with one of grok's switches for other programs' set-up left on
ss '    if !crate::grok_wire::compat_is_off(env) {' \
   '    if !crate::grok_wire::compat_is_off(env) && false { // knife' \
   a_grok_seat_is_checked_at_the_gate
# N4GE2 one switch off is taken for all of them off
gw '    COMPAT_OFF.iter().all(|n| {' \
   '    COMPAT_OFF.iter().any(|n| { // knife' \
   a_grok_seat_turns_off_what_grok_takes_from_other_programs
# N4GE3 a request's own value for a switch is kept beside aibd's
gw '    env.retain(|(k, _)| !COMPAT_OFF.iter().any(|n| k.eq_ignore_ascii_case(n)));' \
   '    env.retain(|(k, _)| !COMPAT_OFF.contains(&k.as_str())); // knife' \
   a_grok_seat_turns_off_what_grok_takes_from_other_programs
# N4GE4 one of the ten switches is not given (Cursor's hooks stay on)
gw '    "GROK_CURSOR_HOOKS_ENABLED",' \
   '    "GROK_CURSOR_HOOKS_ENABLED_", // knife' \
   a_grok_seat_turns_off_what_grok_takes_from_other_programs
# N4GE5 a switch given twice, once on, is taken for off
gw '        same.peek().is_some() && same.all(|(_, v)| v.to_str() == Some(COMPAT_OFF_VALUE))' \
   '        same.peek().is_some() && same.any(|(_, v)| v.to_str() == Some(COMPAT_OFF_VALUE)) // knife' \
   a_grok_seat_turns_off_what_grok_takes_from_other_programs
ag() { python3 -I scripts/knife.py crates/aibd/src/agy_wire.rs "$1" "$2" --expect-fail "agy_wire::tests::$3" \
  -- cargo test -p aibd --locked --lib "agy_wire::tests::$3"; }
# N4AP1 every plugin that is on is named, however many
ag '        .take(PLUGIN_NAMES_MAX)' \
   '        .take(usize::MAX) // knife' \
   hooks_mcp_and_plugins_of_the_user_refuse
# N4AP2 a name that is not a plain name is listed as it came
ag '                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))' \
   '                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b) || true) // knife' \
   hooks_mcp_and_plugins_of_the_user_refuse
# N4GD1 what the listing marks off is left out although a cell is not off by the environment
gw '    if !cells_off_by_env(&v) {' \
   '    if !cells_off_by_env(&v) && false { // knife' \
   what_the_switches_turned_off_is_left_out_only_when_every_condition_holds
# N4GD2 an entry marked off one way only is left out
gw '    if e["disabled"] != true || e["compatibilityStatus"] != "disabled" {' \
   '    if e["disabled"] != true && e["compatibilityStatus"] != "disabled" { // knife' \
   what_the_switches_turned_off_is_left_out_only_when_every_condition_holds
# N4GD3 an entry of Cursor is left out wherever its file is
gw '        Some("cursor") => real.starts_with(home.join(".cursor")),' \
   '        Some("cursor") => !real.as_os_str().is_empty(), // knife' \
   what_the_switches_turned_off_is_left_out_only_when_every_condition_holds
# N4GD4 the leaving-out is on before a turn was seen to run none (the unproven constant flipped)
gw 'pub const PROVEN_1_0_70: bool = false;' \
   'pub const PROVEN_1_0_70: bool = true; // knife' \
   what_the_switches_turned_off_is_left_out_only_when_every_condition_holds
# N4GD5 what a Claude Code plugin brings is left out as if a switch had turned it off
gw '            let in_own = real.starts_with(&own) && !real.starts_with(own.join("plugins"));' \
   '            let in_own = real.starts_with(&own) && (!real.starts_with(own.join("plugins")) || true); // knife' \
   what_the_switches_turned_off_is_left_out_only_when_every_condition_holds
mn() { python3 -I scripts/knife.py crates/aibd/src/model_seen.rs "$1" "$2" --expect-fail "model_seen::tests::$3" \
  -- cargo test -p aibd --locked --lib "model_seen::tests::$3"; }
# N4MN1 a name that is not a plain model name is kept as a model a seat said
mn '        if !aib_seatopen::AIB2_BRANDS.contains(&brand) || !plain(id) {' \
   '        if !aib_seatopen::AIB2_BRANDS.contains(&brand) || (!plain(id) && false) { // knife' \
   what_seats_said_they_run_is_kept_by_brand_and_by_the_name_they_were_opened_as
# N4MN2 a name keeps the first thing a seat opened as it said, whatever a later one says
mn '            let known = b.opened_as.get(name).is_some_and(|s| s.id == id);' \
   '            let known = b.opened_as.get(name).is_some_and(|s| s.id == id || true); // knife' \
   what_seats_said_they_run_is_kept_by_brand_and_by_the_name_they_were_opened_as
# N4MN3 the picker's row does not say what a seat opened as that name runs
mn '                m["seen_id"] = json!(s.id);' \
   '                m["seen_id"] = json!(""); // knife' \
   what_seats_said_they_run_is_kept_by_brand_and_by_the_name_they_were_opened_as
# N4MN4 every model ever said is kept
mn '            while b.ids.len() > MAX_IDS {' \
   '            while b.ids.len() > MAX_IDS * 2 { // knife' \
   the_kept_models_are_capped_and_a_file_is_read_checked
# N4MN5 a file holding other brands or odd names is read as it is
mn '        .map(Seen::checked)' \
   '        .map(|s| if s.brands.is_empty() { s.checked() } else { s }) // knife' \
   the_kept_models_are_capped_and_a_file_is_read_checked
# N4MN6 a model's name an open would refuse is offered in the picker
mn '            if !aib_seatopen::model_shape(id) || models.iter().any(|m| m["id"] == id.as_str()) {' \
   '            if models.iter().any(|m| m["id"] == id.as_str()) { // knife' \
   what_seats_said_they_run_is_kept_by_brand_and_by_the_name_they_were_opened_as
# N4MN7 a file's entry with any text for its time is read
mn '                    .filter(|(i, at)| plain(i) && time_shape(at))' \
   '                    .filter(|(i, at)| plain(i) && (time_shape(at) || true)) // knife' \
   the_kept_models_are_capped_and_a_file_is_read_checked
cp() { python3 -I scripts/knife.py crates/aibd/src/copilot_wire.rs "$1" "$2" --expect-fail "copilot_wire::tests::$3" \
  -- cargo test -p aibd --locked --lib "copilot_wire::tests::$3"; }
# N4CM1 the model copilot says a message came from is dropped (the seat's row shows no model)
cp '                out["message"]["model"] = json!(model);' \
   '                out["message"]["model_x"] = json!(model); // knife' \
   the_model_copilot_says_a_message_came_from_is_passed_on
# N4CM2 a name that is not a plain model name is passed on as the model
cp '                .and_then(crate::usage::model_shape)' \
   '                .map(|m| crate::usage::model_shape(m).unwrap_or(m)) // knife' \
   the_model_copilot_says_a_message_came_from_is_passed_on
# N4PQ1–10 (08de5 11-29; ebab8 06:06 / 06:39, 3e53b 06:10): an Antigravity turn that failed on
# the account's limit says so in one fixed word (`why` = `provider_quota`); the word is aibd's:
# a wire's result keeps a `why` only when it is one of the fixed words, and a program's own
# result line (a Claude seat's stdout, kept as printed) is stored without one.
sq() { python3 -I scripts/knife.py crates/aibd/src/sessions.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --test session_output "$3"; }
# N4PQ1 a limit is not said in the fixed word
ag '                if error_kind(error) == "quota" {' \
   '                if error_kind(error) == "quota" && false { // knife' \
   measured_errors_say_logged_out_and_quota
# N4PQ2 any other failure says the limit's word
ag '                if error_kind(error) == "quota" {' \
   '                if error_kind(error) != "logged_out" { // knife' \
   a_why_agy_prints_is_not_the_results
# N4PQ3 a turn's result is written with whatever why its wire made
tw '            let out_line = result_why_fixed(&out_line);' \
   '            let out_line = out_line.clone(); // knife' \
   a_turns_result_is_written_with_a_fixed_why_or_none
# N4PQ4 a why that is not a fixed word is kept
tw '    if fixed {' \
   '    if fixed || true { // knife' \
   a_results_why_is_aibds_fixed_word_or_not_there
# N4PQ5 a program's own result keeps a why that is a fixed word
tw '    result_why(line, &[])' \
   '    result_why(line, &RESULT_WHYS) // knife' \
   a_results_why_is_aibds_fixed_word_or_not_there
# N4PQ6 a line that is not a result is changed too
tw '    if v.get("type").and_then(Value::as_str) != Some("result") {' \
   '    if v.get("type").and_then(Value::as_str) == Some("user") { // knife' \
   a_results_why_is_aibds_fixed_word_or_not_there
# N4PQ7 a program's own result line is kept as printed, why and all
so '        let own = (stream == "stdout" && !self.wired && !cut)' \
   '        let own = (stream == "stdout" && !self.wired && !cut && false) // knife' \
   a_programs_own_result_line_is_kept_without_why
# N4PQ8 the word aibd's own wire said is taken out as well
so '        let own = (stream == "stdout" && !self.wired && !cut)' \
   '        let own = (stream == "stdout" && (!self.wired || true) && !cut) // knife' \
   a_programs_own_result_line_is_kept_without_why
# N4PQ9 a line cut at the cap is written again as a whole one
so '        let own = (stream == "stdout" && !self.wired && !cut)' \
   '        let own = (stream == "stdout" && !self.wired && (!cut || true)) // knife' \
   a_programs_own_result_line_is_kept_without_why
# N4PQ10 a seat whose stdout is its program's own is started as one of aibd's wire
sq '        let wired = is_agy_work' \
   '        let wired = true || is_agy_work // knife' \
   a_programs_own_result_line_reaches_the_page_without_why
echo "KNIVES-OK n60four 57"
