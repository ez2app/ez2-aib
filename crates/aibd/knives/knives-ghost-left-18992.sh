#!/usr/bin/env bash
# aib-knives: os=unix
# XG1–XG10 (ghost_left.rs; 18992 12-18; DESIGN-r46-ghost-end-18992-1218 §1, afb95
# REVIEW-r46-ghost-end §4.1 M1 L2): a left program is this account's orphan outside aibd, in a
# seat's own folder by whole components (never the home folder or above), looked at again as this
# account with no open terminal; the page gets its file name, the path only feeds the id. Each
# rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
xg() { python3 -I scripts/knife.py crates/aibd/src/ghost_left.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "ghost_left::tests::$3"; }
# XG1 a program whose parent still runs is listed
xg '        .filter(|p| p.parent <= 1 || !procs.iter().any(|q| q.pid == p.parent))' \
   '        .filter(|p| p.parent <= 1 || procs.iter().any(|q| q.pid == p.parent))' \
   only_this_accounts_orphans_outside_aibd_are_candidates
# XG2 (M1) another account's orphan is listed
xg '        .filter(|p| p.pid > 1 && p.pid != aibd && p.user.as_ref() == Some(&me))' \
   '        .filter(|p| p.pid > 1 && p.pid != aibd && (p.user.as_ref() == Some(&me) || p.user.is_none()))' \
   only_this_accounts_orphans_outside_aibd_are_candidates
# XG3 a folder compared as text (/w/seat10 inside /w/seat1)
xg '        .filter(|(_, d)| cwd.starts_with(d))' \
   '        .filter(|(_, d)| cwd.to_string_lossy().starts_with(&*d.to_string_lossy()))' \
   a_seat_holds_a_folder_by_whole_components
# XG4 a seat whose folder is the home folder holds everything under it
xg '        .filter(|(_, d)| home.is_none_or(|h| !h.starts_with(d)))' \
   '        .filter(|(_, d)| home.is_none_or(|h| h.starts_with(d)))' \
   a_seat_holds_a_folder_by_whole_components
# XG5 a folder one level under the root holds everything under it
xg '        .filter(|(_, d)| d.has_root() && d.components().count() > 2)' \
   '        .filter(|(_, d)| d.has_root() && d.components().count() > 1)' \
   a_seat_holds_a_folder_by_whole_components
# XG6 the shallowest seat wins
xg '        .max_by_key(|(_, d)| d.components().count())' '        .min_by_key(|(_, d)| d.components().count())' \
   a_seat_holds_a_folder_by_whole_components
# XG7 (M1, §4.1) the look's account and open terminal are not checked
xg '        if me.is_empty() || seen.owner != me || seen.tty_open == Some(true) || seen.pid != pid {' \
   '        if me.is_empty() || seen.owner.is_empty() || seen.tty_open.is_some_and(|t| t && !t) || seen.pid != pid {' \
   a_left_program_is_this_accounts_orphan_in_a_seat_folder_with_no_open_terminal
# XG8 another program on the look (a pid reused between the reads) is listed
xg '        if seen.exe.file_name() != exe.file_name() {' '        if seen.exe.file_name().is_none() && exe.file_name().is_none() {' \
   a_left_program_is_this_accounts_orphan_in_a_seat_folder_with_no_open_terminal
# XG9 (design §1) the id leaves the path out
xg '    h.update(exe.to_string_lossy().as_bytes());' \
   '    h.update(exe.file_name().unwrap_or_default().to_string_lossy().as_bytes());' \
   the_id_holds_the_path_and_the_page_gets_the_name_only
# XG10 (L2) the page gets the full path
xg '        "exe": l.name,' '        "exe": l.want.exe,' \
   the_id_holds_the_path_and_the_page_gets_the_name_only
