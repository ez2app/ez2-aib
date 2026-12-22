#!/usr/bin/env bash
# aib-knives: os=unix   # work_folder_restart is unix only; the sandbox words are macOS's; no knife here is run on Windows
# 重開時補核工作資料夾 (afb95 12-19, BUG-work-folder-…-afb95-1219): WF1–WF25. Each rule, broken, turns
# its own test red; WF7–WF11 are the other way round: a seat that may start is not shut out.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
wi() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail a_seat_in_a_folder_the_person_named_never_starts_as_a_work_seat \
  -- cargo test -p aibd --locked --test work_folder_restart a_seat_in_a_folder_the_person_named_never_starts_as_a_work_seat; }
wl() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
  -- cargo test -p aibd --locked --lib "$4"; }
# WF1 the start does not ask (red on started_outside)
wi crates/aibd/src/revive.rs '    crate::work_folder::of_seat(st, &seat.seat_id, &mode, None)' '    crate::work_folder::of_seat(st, &seat.seat_id, "safe", None)'
# WF2 the page's switch is not refused before the owner's window
wi crates/aibd/src/perm_switch.rs '        if let Err(code) = crate::work_folder::before_window(&st, &seat_id, to, None).await {' '        if let Err(code) = crate::work_folder::before_window(&st, &seat_id, "safe", None).await {'
# WF3 the seat's ask puts a card
wi crates/aibd/src/perm_raise_act.rs '    if let Err(code) = crate::work_folder::before_window(st, seat, to, None).await {' '    if let Err(code) = crate::work_folder::before_window(st, seat, "safe", None).await {'
# WF4 the page's raise opens a window
wi crates/aibd/src/perm_raise_act.rs '    if let Err(code) = crate::work_folder::before_window(st, seat, &to, None).await {' '    if let Err(code) = crate::work_folder::before_window(st, seat, "safe", None).await {'
# WF5 from 完全權限 down to 沙盒開發 in a folder of the person's
wi crates/aibd/src/perm_switch.rs '            to = crate::perm_apply::LOWEST;' '            to = "work";'
# WF6 the same by the seat itself (red on said_work)
wi crates/aibd/src/work_folder.rs '    lowered(of_seat(st, seat, &to.base, None).await, to)' '    lowered(of_seat(st, seat, "safe", None).await, to)'
# WF7 every work seat is shut out at its start (red on work_seat_shut_out)
wi crates/aibd/src/revive.rs '    crate::work_folder::of_seat(st, &seat.seat_id, &mode, None)' '    crate::work_folder::of_seat(st, &seat.seat_id, &mode, Some("codex"))'
# WF8 seats under the older name of the folder are shut out
wl crates/aibd/src/work_folder.rs '    ["seat-work", noindex.as_str()]' '    ["seat-work", &noindex[..9]]' work_folder::tests::a_folder_aibd_made_is_a_work_seats_under_both_names
# WF9 no real path read: every seat is shut out
wl crates/aibd/src/work_folder.rs '            let named = plain && cwd != root && cwd.starts_with(root);' '            let named = plain && cwd != root && cwd.starts_with(root) && false;' work_folder::tests::an_unread_real_path_goes_by_the_name
# WF10 a name that climbs out is taken
wl crates/aibd/src/work_folder.rs '            let named = plain && cwd != root && cwd.starts_with(root);' '            let named = (plain || cwd != root) && cwd.starts_with(root);' work_folder::tests::an_unread_real_path_goes_by_the_name
# WF11 a folder that is gone for now is called the person's
wl crates/aibd/src/work_folder.rs '    if std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink()) {' '    if std::fs::symlink_metadata(p).map_or(true, |m| m.file_type().is_symlink()) {' work_folder::tests::a_folder_the_person_named_is_not
# WF12 a link in the folder's place is followed (red on link_inside)
wl crates/aibd/src/work_folder.rs '    if std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink()) {' '    if std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink() && false) {' work_folder::tests::a_folder_the_person_named_is_not
# WF13 a codex work seat anywhere under aibd's folder
wl crates/aibd/src/work_folder.rs '    if provider == "codex" && mode == "work" && !roots.iter().any(|r| same(&r.join(seat))) {' '    if provider == "codex" && mode == "site" && !roots.iter().any(|r| same(&r.join(seat))) {' work_folder::tests::a_codex_work_seat_is_in_its_own_folder_only
# WF14 copilot's work folder may hold the home
wl crates/aibd/src/copilot_box.rs '    crate::work_folder::apart(b.work, &[b.state, b.tmp], b.user_home)' '    crate::work_folder::apart(b.state, &[], b.user_home)' copilot_box::tests::work_words_rejects_non_macos_and_zero_port
# WF15 grok's
wl crates/aibd/src/grok_box.rs '    crate::work_folder::apart(b.work, &[b.state, b.tmp], b.user_home)' '    crate::work_folder::apart(b.state, &[], b.user_home)' grok_box::tests::work_words_rejects_non_macos_and_zero_port
# WF16 only the home itself is kept out, not what holds it
wl crates/aibd/src/work_folder.rs '    if beside.iter().chain([&work]).any(|d| home.starts_with(d)) {' '    if beside.iter().chain([&work]).any(|d| home == *d) {' work_folder::tests::the_sandbox_folders_do_not_hold_the_home_or_each_other
# WF17 a linked folder of the home is closed by its other name
wl crates/aibd/src/work_folder.rs '    real(real(home.to_path_buf()).join(name))' '    real(home.to_path_buf()).join(name)' work_folder::tests::a_folder_in_a_linked_home_is_named_by_its_real_path
# WF18 a link on the way is not looked for when only names tell
wl crates/aibd/src/work_folder.rs '            named.then(|| !linked_below(cwd, root))' '            named.then(|| !linked_below(cwd, cwd))' work_folder::tests::an_unread_real_path_goes_by_the_name
# WF19 a record not read just now takes a work seat down for good
wl crates/aibd/src/work_folder.rs '        Ok(()) | Err(NOT_READ) => to.clone(),' '        Ok(()) => to.clone(),' work_folder::tests::what_a_seat_goes_down_to_by_its_folder
# WF20 going down gives what the seat did not have
wl crates/aibd/src/work_folder.rs '            crate::perm_raise::lower_of(to, &lowest)' '            crate::perm_raise::lower_of(&lowest, &lowest)' work_folder::tests::what_a_seat_goes_down_to_by_its_folder
# WF21 with no home known a sandboxed seat starts
wl crates/aibd/src/work_folder.rs '    h.ok_or("no home folder")' '    h.or_else(|| Some("/".into())).ok_or("no home folder")' work_folder::tests::with_no_home_no_sandboxed_seat_starts
# WF22 back from a raise, its folder is not looked at (red on back_to_work_outside)
wi crates/aibd/src/perm_raise_do.rs '    let to = &crate::work_folder::fit(st, seat, to).await;' '    let to = &{ let _ = crate::work_folder::fit(st, seat, to).await; to.clone() };'
# WF23 another brand is let start there (red on brand_changed_outside / brand_why)
wi crates/aibd/src/seat_brand.rs '    let there = crate::work_folder::before_window(st, &a.seat_id, &mode, Some(&a.brand)).await;' '    let there = crate::work_folder::before_window(st, &a.seat_id, "safe", Some(&a.brand)).await;'
# WF24 a raise is signed for a seat whose folder is gone (red on raised_with_no_folder)
wi crates/aibd/src/work_folder.rs '        if there && !Path::new(&m.cwd).is_dir() {' '        if there && m.cwd.is_empty() {'
# WF25 a home that is not there yet is compared as it is named (red on holds_a_linked_home_to_be)
wl crates/aibd/src/work_folder.rs '    let (work, home) = (real_or_to_be(work), real_or_to_be(home));' '    let (work, home) = (real_or_to_be(work), home.to_path_buf());' work_folder::tests::the_sandbox_folders_do_not_hold_the_home_or_each_other
