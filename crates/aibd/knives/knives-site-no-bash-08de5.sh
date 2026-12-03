#!/usr/bin/env bash
# aib-knives: os=any
# SB1-SB3 (3e53b REVIEW-siteseat M1 on 6d60ff8bdc, 12-02 00:42): a 管理網站 seat names no Bash
# in --tools and allows no Bash( rule (work's node --test runs any JS, and on Windows no sandbox
# holds it: the site key could be read and the push window skipped); and it keeps its site tools.
# Broken, its test turns red. Run from the repo root.
set -eo pipefail
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file and test target
sb() { python3 -I scripts/knife.py crates/aibd/src/seats.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "$3"; }
sp() { python3 -I scripts/knife.py crates/aib-seatopen/src/pipe.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "$3"; }
# SB1 a site seat's allowedTools take the work list's Bash rules too
sb '                .filter(|t| !t.starts_with("Bash")),' \
   '                .filter(|t| !t.is_empty()),' \
   a_site_seat_works_in_its_folder_with_site_tools_and_no_host_tool
# SB2 a site seat is started with work's --tools (Bash named)
sp '                        crate::SITE_BUILTINS' \
   '                        crate::WORK_TOOLS' \
   a_site_seat_works_in_its_folder_with_site_tools_and_no_host_tool
# SB3 a site seat loses its site tools
sb '        allowed.extend(SITE_TOOLS);' \
   '        allowed.extend(SITE_TOOLS.iter().take(0));' \
   a_site_seat_works_in_its_folder_with_site_tools_and_no_host_tool
echo "KNIVES-OK site-no-bash 3"
