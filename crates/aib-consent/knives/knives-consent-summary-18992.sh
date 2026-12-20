#!/usr/bin/env bash
# aib-knives: os=unix
# CS1–CS3 (afb95 N5, 9ad07 12-16): the finger window shows a seat's summary whole or not at all;
# a summary over SUMMARY_MAX is refused (invalid summary_too_long), never cut with …. Run from
# the repo root.
set -euo pipefail
umask 022
# CS1 the cut comes back (red on summary_cut)
python3 -I scripts/knife.py crates/aib-consent/src/request.rs "    kept.trim_matches(' ').to_string()" \
  "    kept.trim_matches(' ').chars().take(SUMMARY_MAX).collect()" \
  --expect-fail request::tests::summary_is_cleaned_to_one_line \
  -- cargo test -p aib-consent --locked --lib request::tests::summary_is_cleaned_to_one_line
# CS2 a long summary is shown, not refused (red on long_summary_shown)
python3 -I scripts/knife.py crates/aib-consent/src/prepare.rs '    if summary.chars().count() > request::SUMMARY_MAX {' \
  '    if summary.chars().count() > request::SUMMARY_MAX * 2 {' \
  --expect-fail the_summary_is_cleaned_like_1x_str_or_empty \
  -- cargo test -p aib-consent --locked --test prepare the_summary_is_cleaned_like_1x_str_or_empty
# CS3 one at the most is refused too (red on summary_cut: the most is shown whole)
python3 -I scripts/knife.py crates/aib-consent/src/prepare.rs '    if summary.chars().count() > request::SUMMARY_MAX {' \
  '    if summary.chars().count() >= request::SUMMARY_MAX {' \
  --expect-fail the_summary_is_cleaned_like_1x_str_or_empty \
  -- cargo test -p aib-consent --locked --test prepare the_summary_is_cleaned_like_1x_str_or_empty
