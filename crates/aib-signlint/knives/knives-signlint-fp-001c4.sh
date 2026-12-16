#!/usr/bin/env bash
# aib-knives: os=any
# FP1–FP6 (001c4 12-16, from 9ad07 / afb95): aib-signlint read arithmetic `$((…))` as `$(…)` and a
# case label `a|b)` as a pipeline whose first word is a command (r40y r1 / r2: 20 findings).
# Both directions bite: FP1–FP3 put the false finding back; FP4–FP6 lose a real one.
# Each mutant keeps every name in use, so it builds under -D warnings. Run from the repo root.
set -eu
fp() { python3 -I scripts/knife.py crates/aib-signlint/src/lib.rs "$1" "$2" \
  --expect-fail "$3" \
  -- cargo test -p aib-signlint --locked --test signlint "$3"; }
# FP1 arithmetic is read as a command substitution again (n=$((n+1)) is S3)
fp "    s[i + 2..].starts_with('(')" "    s[i + 2..].starts_with('(') && false" \
   arithmetic_and_case_labels_are_not_commands
# FP2 a label on its own line is not masked (safe|work) is S2 on `safe`)
fp '            } else if want_pattern && case_depth > 0 && !item.trim().is_empty() {' \
   '            } else if want_pattern && case_depth > 0 && !item.trim().is_empty() && false {' \
   arithmetic_and_case_labels_are_not_commands
# FP3 a label after `case W in` on the same line is not masked
fp '                    parts.push((item[e..].to_owned(), mask_case_pattern(&item, e)[e..].to_owned()));' \
   '                    parts.push((item[e..].to_owned(), mask_case_pattern(&item, item.len())[e..].to_owned()));' \
   arithmetic_and_case_labels_are_not_commands
# FP4 any arithmetic on a line hides a real $(…) inside it (age=$(( $(date) - 3 )) is let through)
fp "    s.contains('\`') || s.match_indices(\"\$(\").any(|(i, _)| !is_arith_open(s, i))" \
   "    s.contains('\`') || s.match_indices(\"\$(\").all(|(i, _)| !is_arith_open(s, i)) && s.contains(\"\$(\")" \
   real_substitutions_and_commands_in_case_arms_are_still_seen
# FP5 a real $(…) is not seen at all (case \"\$(back_of x)\" in, r40y r2 line 535, is let through)
fp "    s.contains('\`') || s.match_indices(\"\$(\").any(|(i, _)| !is_arith_open(s, i))" \
   "    s.contains('\`') || s.match_indices(\"\$(\").any(|(i, _)| !is_arith_open(s, i) && false)" \
   real_substitutions_and_commands_in_case_arms_are_still_seen
# FP6 the mask eats the arm: the command after the label is not read (cp a b is let through)
fp '    let rest_from = close + 1;' \
   '    let rest_from = code.len().max(close + 1);' \
   real_substitutions_and_commands_in_case_arms_are_still_seen
echo "signlint FP knives: 6/6 bite"
