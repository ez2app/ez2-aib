#!/usr/bin/env bash
# aib-knives: os=any
# GL1–GL7 (08de5 11-28; GL6 GL7 3e53b REVIEW-guardlog N1; ebab8 20:09 on n=55: every act and its 403 logged as <unmatched>, the refused
# call could not be found): a request's log line names its route, a route with {…} by its
# template only (never the path's segment), a known act by name, a refusal by its code. Each,
# broken, turns its own test red. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file and test target
gg() { python3 -I scripts/knife.py crates/aibd/src/guard.rs "$1" "$2" --expect-fail "guard::tests::$3" \
  -- cargo test -p aibd --locked --lib "guard::tests::$3"; }
gs() { python3 -I scripts/knife.py crates/aibd/src/seat_input.rs "$1" "$2" --expect-fail "seat_input::tests::$3" \
  -- cargo test -p aibd --locked --lib "seat_input::tests::$3"; }
# GL1 a route with {…} is not logged by its template (back to <unmatched>)
gg '        .or_else(|| LOGGED_ROUTES.iter().find(|r| is_template_of(r, path)))' \
   '        .or_else(|| LOGGED_ROUTES.iter().find(|r| is_template_of(r, path) && false)) // knife' \
   a_path_is_logged_as_its_route_or_template_only
# GL2 an empty segment fills a {…} slot
gg '                if p.is_empty() {' \
   '                if p.is_empty() && path.is_empty() { // knife' \
   a_path_is_logged_as_its_route_or_template_only
# GL3 a route without a slot counts as its own template
gg '            (None, None) => return slots > 0,' \
   '            (None, None) => return slots > 0 || !route.is_empty(), // knife' \
   a_path_is_logged_as_its_route_or_template_only
# GL4 an act not of PAGE_ACTS is named
gs '    PAGE_ACTS.iter().find(|a| **a == k).copied()' \
   '    PAGE_ACTS.iter().find(|a| **a == k).copied().or(PAGE_ACTS.first().copied()) // knife' \
   only_a_known_act_is_named_in_the_log
# GL5 a refusal's code does not reach the log line
gs '    r.extensions_mut().insert(crate::guard::LoggedCode(code));' \
   '    r.extensions_mut().insert(crate::guard::LoggedCode("-")); // knife' \
   only_a_known_act_is_named_in_the_log
# GL6 (3e53b REVIEW-guardlog N1) a refused act's name does not reach its log line (whole HTTP call; r's mut still used)
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs \
  '        r.extensions_mut().insert(crate::guard::LoggedAct(a));' \
  '        let _ = a; r.extensions_mut().insert(crate::guard::LoggedAct("-")); // knife' \
  --expect-fail logs_never_contain_token_raw_method_path_or_query \
  -- cargo test -p aibd --locked --test guard_log logs_never_contain_token_raw_method_path_or_query
# GL7 (3e53b REVIEW-guardlog f6ba) the guard's own refusal code does not reach its log line
python3 -I scripts/knife.py crates/aibd/src/guard.rs \
  '            r.extensions_mut().insert(LoggedCode(code.as_str()));' \
  '            r.extensions_mut().insert(LoggedCode("-")); // knife' \
  --expect-fail logs_never_contain_token_raw_method_path_or_query \
  -- cargo test -p aibd --locked --test guard_log logs_never_contain_token_raw_method_path_or_query
