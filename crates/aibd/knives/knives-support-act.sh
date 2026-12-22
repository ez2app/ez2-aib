#!/usr/bin/env bash
# aib-knives: os=unix
# The problem report for the page (crates/aibd/src/support_act.rs): only AIB's own page gets it,
# nothing is guessed from a request that is not understood, and the version and the built-in
# plugins are the running aibd's own. Each rule broken turns its test red. From the repo root.
set -euo pipefail
umask 022  # self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
sa_page() { python3 -I scripts/knife.py crates/aibd/src/support_act.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --test support_api "$3"; }
# SA1 a user's own page gets the report
sa_page '    if user_page {' '    if user_page && body.is_null() {' \
   only_the_built_in_page_gets_the_report_and_only_what_it_asked_for
# SA2 a part the user wanted out is in because its name was misspelt
python3 -I scripts/knife.py crates/aibd/src/support_act.rs \
  '    let leave_out: Option<Vec<Part>> = b.leave_out.iter().map(|p| Part::from_id(p)).collect();' \
  '    let leave_out: Option<Vec<Part>> = Some(b.leave_out.iter().filter_map(|p| Part::from_id(p)).collect());' \
  --expect-fail support_act::tests::what_is_not_understood_is_refused_and_not_guessed \
  -- cargo test -p aibd --locked --lib support_act::tests::what_is_not_understood_is_refused_and_not_guessed
# SA3 the built-in plugins are not handed over
sa_page '        builtin: Some(&builtin),' '        builtin: Some(&builtin[..0]),' \
   only_the_built_in_page_gets_the_report_and_only_what_it_asked_for
# SA4 the version is asked of the file on disk, which may already be a newer one
sa_page '        version_line: Some(crate::selfcheck::version_line()),' '        version_line: None,' \
   only_the_built_in_page_gets_the_report_and_only_what_it_asked_for
