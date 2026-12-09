#!/usr/bin/env bash
# aib-knives: os=unix
# UC (DESIGN-update-notice-08de5-1130 r1 slice 2; Andy 11-30 09:5x): update_check compares versions with previews below their
# release, only strictly newer counts, drafts are passed over, curl gets no redirect, kept answers expire, and only the built-in page is told.
# Every mutant keeps the changed name in use, so it builds under -D warnings and only an assertion can catch it.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
u() { python3 -I scripts/knife.py crates/aibd/src/update_check.rs "$1" "$2" --expect-fail "update_check::tests::$3" -- cargo test -p aibd --locked --lib "update_check::tests::$3"; }
# UC-K1 a plain release no newer than its previews
u 'pre: pre.unwrap_or(u64::MAX),' 'pre: pre.unwrap_or(0),' versions_compare_by_numbers_then_preview
# UC-K11 a candidate (-preview.N-rc.M) no older than its own preview (ebab8 12-05 PLAN-fast-pv17 C)
u 'rc: rc.unwrap_or(u64::MAX),' 'rc: rc.unwrap_or(0),' a_candidate_sorts_after_the_last_preview_and_before_its_own
# UC-K2 the same version counts as newer (re-aimed 18992 12-08: the top `newer` is set in answer(), the per-kind one in part())
u '            a["newer"] = json!(cur.is_some_and(|c| ver > c));' '            a["newer"] = json!(cur.is_some_and(|c| ver >= c));' the_answer_has_checked_fields_and_a_built_link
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
# UC-K9 control characters in a release text are passed on (DESIGN r3–r5 U1 update_compare)
u ".filter(|c| *c == '\\n' || *c == '\\t' || !c.is_control())" ".filter(|c| *c == '\\n' || *c == '\\t' || c.is_control() || !c.is_control())" compare_lists_newer_versions_oldest_first_as_plain_text
# UC-K10 this very version is listed as newer
u 'if ver <= cur {' 'if ver < cur {' compare_lists_newer_versions_oldest_first_as_plain_text
# UC-K11 the release texts are not capped in all
u 'left -= notes.len();' 'left -= notes.len() / NOTES_MAX;' compare_says_when_versions_between_may_be_missing_and_caps_the_total
# UC-K12 a user folder page is told what changed between versions
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs \
  '            if compare_from_user_page {' \
  '            if compare_from_user_page && false {' \
  --expect-fail only_the_built_in_page_is_told_about_a_newer_aibd \
  -- cargo test -p aibd --locked --test update_check_userpage only_the_built_in_page_is_told_about_a_newer_aibd
# UC-K13 bidi / zero-width characters stay in a release text (3e53b REVIEW-updcompare L1)
u '        .filter(|c| !hidden(*c))' '        .filter(|c| !hidden(*c) || c.len_utf8() > 0)' compare_lists_newer_versions_oldest_first_as_plain_text
# UC-K14 a seat whose record could not be read is not counted as a host seat (3e53b REVIEW-pv13-updnotice M2)
u '    let hosts = live.iter().filter(|(_, host)| *host != Some(false)).count();' '    let hosts = live.iter().filter(|(_, host)| *host == Some(true)).count();' seats_an_upgrade_stops_are_counted
# UC-K15 an ended session is counted as one an upgrade stops
u '        .filter(|(state, _)| matches!(*state, "running" | "pending"))' '        .filter(|(state, _)| !state.is_empty())' seats_an_upgrade_stops_are_counted
# UC-K16 any seen version quiets the mark (Andy 11-30 丙: only the very version clicked; re-aimed 18992 12-08 to the per-kind seen)
u '            a[k]["seen"] = json!(latest.is_some() && latest == s.as_deref());' '            a[k]["seen"] = json!(latest.is_some() && s.is_some());' a_seen_mark_is_for_one_version_per_kind
# UC-K17 a version other than the newest kept can be marked seen (re-aimed 18992 12-08: seen_kind)
u '    if a["stable"]["latest"].as_str() == Some(version) {' '    if a["stable"]["latest"].as_str().is_some() {' a_seen_mark_is_for_one_version_per_kind
# UC-K18 a user folder page marks the newer version seen
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs \
  '            if seen_from_user_page {' \
  '            if seen_from_user_page && false {' \
  --expect-fail only_the_built_in_page_is_told_about_a_newer_aibd \
  -- cargo test -p aibd --locked --test update_check_userpage only_the_built_in_page_is_told_about_a_newer_aibd
