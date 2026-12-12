#!/usr/bin/env bash
# aib-knives: os=any
# AG1–AG19, AQ1–AQ4 (BUG-addai-picker B4, DESIGN-agy-wire-08de5-1128; agy 1.5.19 measured 08de5 11-28, 1.5.29 001c4 12-12): an agy
# safe seat starts only on the measured version, with the prompt on stdin (never argv), nothing that
# gives tools back or runs them without asking, none of the user's own hooks / MCP servers / plugins,
# and only a uuid agy named goes back into the next turn's words. Each, broken, turns its own test red.
# Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-spec reads only $1..$9 of a function: one wrapper per file and test target
sp() { python3 -I scripts/knife.py crates/aib-seatopen/src/pipe.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aib-seatopen --locked --lib "$3"; }
aw() { python3 -I scripts/knife.py crates/aibd/src/agy_wire.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "$3"; }
tw() { python3 -I scripts/knife.py crates/aibd/src/turn_wire.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "$3"; }
us() { python3 -I scripts/knife.py crates/aibd/src/usage.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "$3"; }
# AG1 nothing is forbidden: --dangerously-skip-permissions / --mode / --add-dir … start a safe seat
sp 'pub const AGY_SAFE_FORBIDDEN: &[&str] = &[' \
   'pub const AGY_SAFE_FORBIDDEN: &[&str] = &[]; const _KNIFE: &[&str] = &[' \
   agy_safe_reads_the_prompt_from_stdin_and_refuses_what_gives_tools_back
# AG2 a prompt in argv (--print=<text>) is taken
sp '        [w] if w.as_str() == "--print=" => {}' \
   '        [_] => {}' \
   agy_safe_reads_the_prompt_from_stdin_and_refuses_what_gives_tools_back
# AG3 another agy version is taken
sp '    out.lines().any(|l| l.trim() == AGY_MEASURED)' \
   '    out.lines().any(|l| l.trim().starts_with("1.5") || l.trim() == AGY_MEASURED)' \
   agy_safe_reads_the_prompt_from_stdin_and_refuses_what_gives_tools_back
# AG4 a turn whose tools run without asking (always-proceed) goes on
aw '            if mode == Some(ASKS_FIRST) {' \
   '            if mode == Some(ASKS_FIRST) || mode != Some(ASKS_FIRST) {' \
   agy_wire::tests::an_init_that_does_not_ask_first_ends_the_turn
# AG5 an MCP server of the user's own is taken
aw '    if listed.trim() == "No MCP servers configured." {' \
   '    if listed.trim() == "No MCP servers configured." || !listed.is_empty() {' \
   agy_wire::tests::hooks_mcp_and_plugins_of_the_user_refuse
# AG6 a plugin that does not say it is off is taken
aw '        .filter(|p| p.get("enabled").and_then(Value::as_bool) != Some(false))' \
   '        .filter(|p| p.get("enabled").and_then(Value::as_bool) == Some(true))' \
   agy_wire::tests::hooks_mcp_and_plugins_of_the_user_refuse
# AG7 the global hooks.json is not looked at
aw '    if global.exists() {' \
   '    if global.exists() && global.as_os_str().is_empty() {' \
   agy_wire::tests::hooks_mcp_and_plugins_of_the_user_refuse
# AG8 the prompt goes on stdin as plain text, not agy's one user event line
aw '        user_line(prompt)' \
   '        prompt.to_owned()' \
   agy_wire::tests::the_prompt_goes_as_one_user_event_line
# AG9 any conversation id agy prints goes back into the next turn's words
aw '    ok.then(|| s.to_owned())' \
   '    (ok || !s.is_empty()).then(|| s.to_owned())' \
   agy_wire::tests::steps_and_other_lines_say_nothing
# AG10 any --settings (a file, {}) is taken in place of the deny-everything one
sp '        [w] if w.strip_prefix("--settings=") == Some(AGY_SAFE_SETTINGS) => None,' \
   '        [_] => None,' \
   agy_safe_reads_the_prompt_from_stdin_and_refuses_what_gives_tools_back
# AG11 the seat's settings stop denying reading files (measured: workspace reads run unasked)
sp '"deny":["read_file(*)","write_file(*)",' \
   '"deny":["write_file(*)",' \
   agy_safe_reads_the_prompt_from_stdin_and_refuses_what_gives_tools_back
# AG17 (001c4 12-12, agy 1.5.29) the seat's settings stop denying writing files: edit_file goes through the same rule
sp '"deny":["read_file(*)","write_file(*)",' \
   '"deny":["read_file(*)",' \
   agy_safe_reads_the_prompt_from_stdin_and_refuses_what_gives_tools_back
# AG18 … stop denying unsandboxed commands: run_command and an inline run_workflow go through it
sp '"mcp(*)","unsandboxed(*)"]' \
   '"mcp(*)"]' \
   agy_safe_reads_the_prompt_from_stdin_and_refuses_what_gives_tools_back
# AG19 the version before the measured one is still started
sp 'pub const AGY_MEASURED: &str = "1.5.29";' \
   'pub const AGY_MEASURED: &str = "1.5.19";' \
   agy_safe_reads_the_prompt_from_stdin_and_refuses_what_gives_tools_back
# AG12 a slash command or skill in a prompt is expanded
sp '    ("--disable-slash-commands", None),' \
   '    // knife: no --disable-slash-commands' \
   agy_safe_reads_the_prompt_from_stdin_and_refuses_what_gives_tools_back
# AQ1 agy's quota error says nothing to account-relay (the account is never marked full)
aw '                out.extend(quota_line(error, now_secs()));' \
   '                let _ = quota_line(error, now_secs());' \
   agy_wire::tests::measured_errors_say_logged_out_and_quota
# AQ2 agy's limit line is taken as claude's
us '        let (brand, source) = if v["provider"] == "agy" {' \
   '        let (brand, source) = if v["provider"] == "agy-knife" {' \
   usage::tests::agys_quota_line_is_agys_and_at_its_limit
# AQ3 "Resets in 118h" read as minutes
aw "            'h' => 3_600," \
   "            'h' => 60," \
   agy_wire::tests::a_quota_error_says_when_the_account_frees
# AQ4 the other system's home variable is read as agy's home
aw '        .find(|(n, _)| n == home_var)' \
   '        .find(|(n, _)| n == home_var || n == "HOME" || n == "USERPROFILE")' \
   agy_wire::tests::hooks_mcp_and_plugins_of_the_user_refuse
# AG13 (3e53b M1) a brand that says stop: the turn reads on and writes what came after
tw '        cut = brand.stop_turn();' \
   '        cut = brand.stop_turn() && brand.name().is_empty();' \
   turn_wire::tests::a_brand_that_says_stop_ends_the_turn_and_drops_the_rest
# AG14 (M1) agy's result comes first (no init): the answer is taken
aw '        if !self.seen_init && !is_init {' \
   '        if !self.seen_init && !is_init && raw.is_empty() {' \
   agy_wire::tests::a_turn_whose_first_event_is_not_a_strict_init_stops_there
# AG15 (M1) an init that is not strict says so but the turn goes on
aw '            if !out.is_empty() {' \
   '            if !out.is_empty() && self.conv.is_none() {' \
   agy_wire::tests::a_turn_whose_first_event_is_not_a_strict_init_stops_there
# AG16 (3e53b N4) a second init in the turn that is not strict: the turn goes on
aw '        if is_init {' \
   '        if is_init && !self.seen_init {' \
   agy_wire::tests::a_turn_whose_first_event_is_not_a_strict_init_stops_there
