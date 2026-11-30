#!/usr/bin/env bash
# UC (DESIGN-update-notice-08de5-1130 r1 slice 2; Andy 11-30 09:5x): update_check compares versions with previews below their
# release, only strictly newer counts, drafts are passed over, curl gets no redirect, kept answers expire, and only the built-in page is told.
# Every mutant keeps the changed name in use, so it builds under -D warnings and only an assertion can catch it.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
u() { python3 -I scripts/knife.py crates/aibd/src/update_check.rs "$1" "$2" --expect-fail "update_check::tests::$3" -- cargo test -p aibd --locked --lib "update_check::tests::$3"; }
# UC-K1 a plain release no newer than its previews
u 'pre: pre.unwrap_or(u64::MAX),' 'pre: pre.unwrap_or(0),' versions_compare_by_numbers_then_preview
# UC-K2 the same version counts as newer
u '"newer": cur.is_some_and(|c| ver > c),' '"newer": cur.is_some_and(|c| ver >= c),' the_answer_has_checked_fields_and_a_built_link
# UC-K3 a row without draft:false is taken
u 'if r.get("draft").and_then(Value::as_bool) != Some(false) {' 'if r.get("draft").and_then(Value::as_bool) == Some(true) {' the_newest_published_aibd_release_is_picked
# UC-K4 curl follows redirects
u 'a.extend(["--max-redirs", "0"].map(str::to_owned));' 'a.extend(["--max-redirs", "5"].map(str::to_owned));' curl_gets_a_fixed_argument_list
# UC-K5 a forced ask waits as long as an unforced one
u 'let limit = if force { FORCE_MIN_S } else { FRESH_S };' 'let limit = if force { FRESH_S } else { FRESH_S };' kept_answers_are_reused_until_their_time
# UC-K8 a failed ask is kept as long as a good one (3e53b REVIEW-updcheck L2)
u 'let limit = if failed { limit.min(FAILED_S) } else { limit };' 'let limit = if failed { limit.max(FAILED_S) } else { limit };' kept_answers_are_reused_until_their_time
# UC-K6 a long preview number is read
u '(!s.is_empty() && s.len() <= 9 && s.bytes().all(|b| b.is_ascii_digit()))' '(!s.is_empty() && s.len() <= 12 && s.bytes().all(|b| b.is_ascii_digit()))' other_version_shapes_are_unreadable
# UC-K7 a user folder page is told (ebab8 11-23 09:11 standing rule: built-in-page gates have an integration test and a knife)
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs \
  '            if update_from_user_page {' \
  '            if update_from_user_page && false {' \
  --expect-fail only_the_built_in_page_is_told_about_a_newer_aibd \
  -- cargo test -p aibd --locked --test update_check_userpage only_the_built_in_page_is_told_about_a_newer_aibd
