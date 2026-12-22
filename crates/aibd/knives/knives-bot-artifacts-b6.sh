#!/usr/bin/env bash
# aib-knives: os=any
# BOTART0–BOTART9 (shared bot core plan §11, batch 6: the bots' output cards): only an https address on
# the bot's own allow list becomes a button, read again for every press; the preview ticket is
# one plain 32-hex path segment, opens its one file once, and the file is served sandboxed;
# only asked-for html comes down and nothing is written over. Each knife breaks one rule and
# must turn its own test red.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
ba() { python3 -I scripts/knife.py crates/aibd/src/bot/artifacts.rs "$1" "$2" \
         --expect-fail "$3" -- cargo test -p aibd --locked --lib "bot::artifacts::tests::$3"; }
# BOTART0 control: a comment changes, the allow-list test stays green
cargo run -q --locked -p aib-xtask -- knife-control --name BOTART0 \
  --mark crates/aibd/src/bot/artifacts.rs '/// Whether `url` may become a button for a bot whose allow list is `hosts`: `https`, plain' \
  --run 'test bot::artifacts::tests::only_allow_listed_https_addresses_become_buttons=1' --tail only_allow_listed \
  -- cargo test -p aibd --locked --lib bot::artifacts::tests::only_allow_listed_https_addresses_become_buttons
# BOTART1 any host on the list's path counts (red: another host, a look-alike host)
ba '        host.eq_ignore_ascii_case(h) && path.starts_with(p) && path.len() > p.len()' \
   '        path.starts_with(p) && path.len() > p.len() && !h.is_empty() // knife' \
  only_allow_listed_https_addresses_become_buttons
# BOTART2 a `..` passes (red: the path climbs out of the listed folder)
ba '        || url.contains("..")' \
   '        || url.is_empty() // knife' \
  only_allow_listed_https_addresses_become_buttons
# BOTART3 a press is not checked against the list again (red: an address off the list opens)
ba '    allowed(&link.url, cap.artifact_hosts).then_some(link)' \
   '    let _ = cap; Some(link) // knife' \
  a_press_is_checked_against_its_own_bots_list
# BOTART4 a ticket opens more than once (red: a_ticket_opens_once)
ba '    let (f, until) = g.as_mut()?.remove(ticket)?;' \
   '    let (f, until) = g.as_mut()?.get(ticket).cloned()?; // knife' \
  a_ticket_opens_one_file_for_a_while
# BOTART5 the preview is served without the sandbox (red: same origin, scripts)
ba 'pub const PREVIEW_CSP: &str = "sandbox; default-src '"'"'none'"'"'; style-src '"'"'unsafe-inline'"'"' data:; \' \
   'pub const PREVIEW_CSP: &str = "default-src '"'"'none'"'"'; style-src '"'"'unsafe-inline'"'"' data:; \' \
  the_preview_is_sandboxed_and_loads_nothing
# BOTART6 the guard takes any path under the preview route (red: /x, ../act, a longer one)
python3 -I scripts/knife.py crates/aibd/src/guard.rs \
   '        .is_some_and(crate::bot::artifacts::ticket_ok)' \
   '        .is_some_and(|t| !t.is_empty()) // knife' \
   --expect-fail the_preview_path_is_one_ticket_only \
   -- cargo test -p aibd --locked --lib bot::artifacts::tests::the_preview_path_is_one_ticket_only
# BOTART7 what is not html comes down (red: the PDF lands in Bot 成品)
ba '        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > FILE_MAX || !looks_html(&bytes) {' \
   '        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > FILE_MAX { // knife' \
  pull_takes_only_asked_html_and_never_writes_over
# BOTART8 a file already there is written over (red: the person's own file is replaced)
ba '        return std::fs::read(&f).is_ok_and(|b| b == bytes);' \
   '        return std::fs::write(&f, bytes).is_ok(); // knife' \
  a_file_already_there_is_not_written_over
# BOTART9 a ticket never runs out (red: a_ticket_runs_out)
python3 -I scripts/knife.py crates/aibd/src/bot/artifacts.rs \
   '    (until > now).then_some(f)' \
   '    let _ = (until, now); Some(f) // knife' \
   --expect-fail a_ticket_opens_one_file_for_a_while \
   -- cargo test -p aibd --locked --lib bot::artifacts::tests::a_ticket_opens_one_file_for_a_while
