#!/usr/bin/env bash
# aib-knives: os=unix
# XG1–XG16 (ghost_left.rs; 18992 12-18; DESIGN-r46-ghost-end-18992-1218 §1, afb95
# REVIEW-r46-ghost-end §4.1 M1 L2): a left program is this account's orphan outside aibd, in a
# seat's own folder by whole components (never the home folder or above), looked at again as this
# account with no open terminal; the page gets its file name, the path only feeds the id. Each
# rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
xg() { python3 -I scripts/knife.py crates/aibd/src/ghost_left.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "ghost_left::tests::$3"; }
# XG1 a program whose parent still runs is listed
xg '    let gone = |pid: u32| pid <= 1 || !procs.iter().any(|q| q.pid == pid);' \
   '    let gone = |pid: u32| pid <= 1 || procs.iter().any(|q| q.pid == pid);' \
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
# XG11 (afb95 NOTE 1) a reaper's children are left while aibd still runs its session
xg '            !r.live.contains(&pid)' '            (!r.live.contains(&pid) || true)' \
   a_reapers_children_are_left_once_aibd_runs_no_session_on_it
# XG12 a reaper is judged before its session can be recorded
xg '                    q.pid == pid && is_reaper(q) && q.start.saturating_add(REAPER_SETTLE) <= r.now' \
   '                    q.pid == pid && is_reaper(q) && q.start <= r.now' \
   a_reapers_children_are_left_once_aibd_runs_no_session_on_it
# XG13 a reaper an earlier aibd left is offered itself
xg '        .filter(|p| !is_reaper(p))' '        .filter(|p| !is_reaper(p) || p.parent <= 1)' \
   a_reapers_children_are_left_once_aibd_runs_no_session_on_it
# XG14 any program aibd started counts as a reaper (a git helper's child is listed)
xg '            && q.name == own.name' '            && (q.name == own.name || q.parent == aibd)' \
   a_reapers_children_are_left_once_aibd_runs_no_session_on_it
# XG15 (afb95 M2) a seat on the person's own folder has a seat's folder
xg '            (d != base && d.starts_with(&base)).then(|| (m.seat_id.clone(), d))' \
   '            (d != base || d.starts_with(&base)).then(|| (m.seat_id.clone(), d))' \
   only_folders_aibd_made_are_a_seats
# XG16 (afb95 M2) a seat on the seat-work root itself has it all
xg '            (d != base && d.starts_with(&base)).then(|| (m.seat_id.clone(), d))' \
   '            d.starts_with(&base).then(|| (m.seat_id.clone(), d))' \
   only_folders_aibd_made_are_a_seats
