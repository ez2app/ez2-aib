#!/usr/bin/env bash
# aib-knives: os=unix   # CL-link tests a link (cfg(unix))
# CL5 CL6 CL8 CL9 CL10 + link / full / range (6770f DESIGN-cleanlog-6770f-1128 r1; 3e53b
# PRE-READ-cleanlog-patrol-3e53b-1128 L3 L4 M2): the clean log keeps the three sizes apart, counts
# each byte once, takes only codes off its lists, counts a bad line, never writes through a link,
# goes on in the next file when one is full and reads only from `since`. The aibd side (M1 CL1,
# CL7, the skip / trash item lines, the range) is crates/aibd/knives/knives-cleanlog-6770f.sh.
# Broken, each turns its test red and still builds under -D warnings. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file
cl() { python3 -I scripts/knife.py crates/aib-cleanlog/src/lib.rs "$1" "$2" --expect-fail "tests::$3" \
  -- cargo test -p aib-cleanlog --locked --lib "tests::$3"; }
# CL5 an item still in the trash is counted freed
cl '                    t.in_trash += l.bytes.trashed;' '                    t.freed += l.bytes.trashed; // knife' totals_count_each_byte_once
# CL10 an emptied item moved in within the range is counted again by its emptying
cl '            "removed" if !l.trash_item.is_empty() && trashed.contains(l.trash_item.as_str()) => {}' '            "removed" if !l.trash_item.is_empty() && trashed.contains(l.trash_item.as_str()) && false => {} // knife' totals_count_each_byte_once
# CL8 a reason off the list is taken
cl '    if done != l.reason.is_empty() || (!done && !REASONS.contains(&l.reason.as_str())) {' '    if (done != l.reason.is_empty() || (!done && !REASONS.contains(&l.reason.as_str()))) && false { // knife' a_code_off_the_lists_is_refused_and_unreadable
# CL6 a bad line is not counted (taken as nothing)
cl '                None => out.unreadable += 1,' '                None => out.unreadable += 0, // knife' a_bad_line_is_counted_not_taken_as_nothing
# CL9 a line at exactly `since` is left out
cl '                Some(l) if l.at >= since => out.lines.push(l),' '                Some(l) if l.at > since => out.lines.push(l), // knife' since_cuts_older_lines
# a full file is written on past its size
cl '            Ok(m) if m.len().saturating_add(add) > FILE_MAX => continue,' '            Ok(m) if m.len().saturating_add(add) > FILE_MAX && false => continue, // knife' a_full_file_goes_on_in_the_next_and_then_stops
# a link above the log folder is followed (the folder made through it)
cl '    if !no_link_below(home, &dir) {' '    if !no_link_below(home, &dir) && false { // knife' a_link_on_the_way_writes_and_reads_nothing
# L3 a trashed line carrying freed bytes is taken
cl '        "trashed" => b.freed == 0,' '        "trashed" => b.freed == 0 || b.freed > 0, // knife' the_three_sizes_stay_apart
# f163c L1 a log file name cut inside a character panics the read (the log page 500s)
cl '        9 => (stem.get(..7)?, Some(stem.get(7..)?)),' '        9 => (&stem[..7], Some(&stem[7..])), // knife' month_names
# the level is not the table's (an unknown kind read as safe)
cl '        .map_or(3, |(_, l)| *l)' '        .map_or(1, |(_, l)| *l) // knife' the_level_is_the_tables_not_the_lines
