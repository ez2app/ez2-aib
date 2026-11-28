#!/usr/bin/env bash
# aib-knives: os=unix   # the clean-and-empty log test is cfg(unix) (scan_of)
# CL1 CL7 + the logged lines and the range (6770f DESIGN-cleanlog-6770f-1128 r1; 3e53b
# PRE-READ-cleanlog-patrol-3e53b-1128 M1 L1): disk-clean writes the clean log and reads it for
# the page only; another host's lines are labelled by where they came from. The log's own
# knives are crates/aib-cleanlog/knives/knives-cleanlog-6770f.sh.
# Broken, each turns its test red and still builds under -D warnings. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file
lg() { python3 -I scripts/knife.py crates/aibd/src/disk_clean.rs "$1" "$2" --expect-fail "disk_clean::tests::$3" \
  -- cargo test -p aibd --locked --lib "disk_clean::tests::$3"; }
# CL1 (M1) the scan reads the clean log
lg '    log_emptied(home, "empty_auto", PURGE_BY, &trash, &gone, now);' '    log_emptied(home, "empty_auto", PURGE_BY, &trash, &gone, now); let _ = aib_cleanlog::read(home, 0); // knife' the_clean_log_is_read_for_the_page_only
# CL7 (L1) a line naming itself this host is counted as this host's
lg '            if host == "this" {' '            if host == "this" || l.host == "this" { // knife' another_hosts_lines_are_labelled_by_where_they_came_from
# an item left is logged as kept, not skipped
lg '                l.result = "skipped".into();' '                l.result = "kept".into(); // knife' a_clean_and_an_emptying_are_logged_and_counted_once
# the moved line names another trash item
lg '                l.trash_item = item.clone();' '                l.trash_item = format!("{item}x"); // knife' a_clean_and_an_emptying_are_logged_and_counted_once
# a week is six days
lg '        "week" => 7,' '        "week" => 6, // knife' clean_log_takes_a_range_only
