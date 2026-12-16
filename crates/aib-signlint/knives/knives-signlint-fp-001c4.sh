#!/usr/bin/env bash
# aib-knives: os=any
# LFP1–LFP8 (001c4 12-16, from 9ad07 / afb95): aib-signlint read arithmetic `$((…))` as `$(…)` and a
# case label `a|b)` as a pipeline whose first word is a command (r40y r1 / r2: 20 findings).
# Both directions bite: LFP1–LFP3 / LFP8 put the false finding back; LFP4–LFP7 lose a real one (LFP7 / LFP8
# from afb95 M1 on 94d2769882). afb95 N1 (a quoted `)` in a label) has a test and no knife: lex masks
# quoted text before the label is read, so there is no line of the label code to break for it.
# Each mutant keeps every name in use, so it builds under -D warnings. Run from the repo root.
set -eu
fp() { python3 -I scripts/knife.py crates/aib-signlint/src/lib.rs "$1" "$2" \
  --expect-fail "$3" \
  -- cargo test -p aib-signlint --locked --test signlint "$3"; }
# LFP1 arithmetic is read as a command substitution again (n=$((n+1)) is S3)
fp "    if !inner.starts_with('(') {" "    if !inner.starts_with('(') || true {" \
   arithmetic_and_case_labels_are_not_commands
# LFP2 a label on its own line is not masked (safe|work) is S2 on `safe`)
fp '            } else if want_pattern && case_depth > 0 && !item.trim().is_empty() {' \
   '            } else if want_pattern && case_depth > 0 && !item.trim().is_empty() && false {' \
   arithmetic_and_case_labels_are_not_commands
# LFP3 a label after `case W in` on the same line is not masked
fp '                        mask_case_pattern(&item, e)[e..].to_owned(),' \
   '                        mask_case_pattern(&item, item.len())[e..].to_owned(),' \
   arithmetic_and_case_labels_are_not_commands
# LFP4 any arithmetic on a line hides a real $(…) inside it (age=$(( $(date) - 3 )) is let through)
fp "    s.contains('\`') || s.match_indices(\"\$(\").any(|(i, _)| !is_arith_open(s, i))" \
   "    s.contains('\`') || s.match_indices(\"\$(\").all(|(i, _)| !is_arith_open(s, i)) && s.contains(\"\$(\")" \
   real_substitutions_and_commands_in_case_arms_are_still_seen
# LFP5 a real $(…) is not seen at all (case \"\$(back_of x)\" in, r40y r2 line 535, is let through)
fp "    s.contains('\`') || s.match_indices(\"\$(\").any(|(i, _)| !is_arith_open(s, i))" \
   "    s.contains('\`') || s.match_indices(\"\$(\").any(|(i, _)| !is_arith_open(s, i) && false)" \
   real_substitutions_and_commands_in_case_arms_are_still_seen
# LFP6 the mask eats the arm: the command after the label is not read (cp a b is let through)
fp '    let rest_from = close + 1;' \
   '    let rest_from = code.len().max(close + 1);' \
   real_substitutions_and_commands_in_case_arms_are_still_seen
# LFP7 afb95 M1: only the three characters `$((` are looked at again, so `$((curl h) | jq .)` is let through
fp "                    return inner[k + 1..].starts_with(')');" \
   "                    return inner[k + 1..].starts_with(')') || true;" \
   real_substitutions_and_commands_in_case_arms_are_still_seen
# LFP8 nested parens are not counted, so `$(( (n+1) * 2 ))` is read as a command substitution
fp "            '(' => open += 1," "            '(' => open = 1," \
   arithmetic_and_case_labels_are_not_commands
echo "signlint FP knives: 8/8 bite"
