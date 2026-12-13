#!/usr/bin/env bash
# aib-knives: os=unix   # the gates' tests start a stand-in script
# A program that says no version is not called one AIB has not measured (afb95, 001c4 12-12; 18992).
# Run from the repo root.
set -euo pipefail
umask 022
vs() { python3 -I scripts/knife.py crates/aibd/src/sessions.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib "sessions::tests::$3"; }
# VU1-VU3 a brand's gate does not ask: agy, grok, copilot
vs '        if let Some(why) = version_unread("Antigravity", &printed) {' \
   '        if let Some(why) = version_unread("Antigravity", &printed).filter(|w| w.is_empty()) {' \
   an_agy_that_says_no_version_is_not_called_unmeasured
vs '        if let Some(why) = version_unread("Grok", &printed) {' \
   '        if let Some(why) = version_unread("Grok", &printed).filter(|w| w.is_empty()) {' \
   a_grok_seat_is_checked_at_the_gate
vs '        if let Some(why) = version_unread("Copilot", &printed) {' \
   '        if let Some(why) = version_unread("Copilot", &printed).filter(|w| w.is_empty()) {' \
   a_copilot_seat_is_checked_at_the_gate
# VU8 codex is waited for without an end; VU9 it is asked with nothing of the seat's environment
vs '        let printed = probe_listed(&real, &["--version".to_owned()], None, &env);' \
   '        let printed = std::process::Command::new(&real).arg("--version").envs(env.iter().map(|(k, v)| (k, v))).output().map_or_else(|_| String::new(), |o| if o.status.success() { String::from_utf8_lossy(&o.stdout).into_owned() } else { String::new() });' \
   a_codex_that_says_no_version_is_cut_and_not_called_unmeasured
vs '        let printed = probe_listed(&real, &["--version".to_owned()], None, &env);' \
   '        let printed = probe_listed(&real, &["--version".to_owned()], None, &env[..0]);' \
   a_codex_that_says_no_version_is_cut_and_not_called_unmeasured
# VU4 a line with nothing on it counts as a version
vs '    let none = printed.trim().is_empty();' \
   '    let none = printed.is_empty();' \
   no_version_said_is_not_an_unmeasured_one
# VU5 any version said is called none: the brand's own check never speaks
vs '    let none = printed.trim().is_empty();' \
   '    let none = printed.trim().is_empty() || !name.is_empty();' \
   no_version_said_is_not_an_unmeasured_one
# VU6 the page is told start_failed, not why
python3 -I scripts/knife.py crates/aibd/src/revive.rs \
  '    "version_unread",' '    "version_unread_not",' \
  --expect-fail no_version_said_is_not_an_unmeasured_one \
  -- cargo test -p aibd --locked --lib sessions::tests::no_version_said_is_not_an_unmeasured_one
# VU7 the page has no words for it
python3 -I scripts/knife.py apps/web/dist/ws.js \
  "    version_unread: '" "    version_unread_not: '" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser
