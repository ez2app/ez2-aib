#!/usr/bin/env bash
# aib-knives: os=windows
# aib-knives: job=rust-windows
# MW1–MW6 (18992; afb95 REVIEW-pr965-567822b5f2 L1, REVIEW-pr965-e866a3fcf4 L1): on Windows a
# picture handed to a seat is never written through a junction. Each, broken, turns its own test
# red and still builds under -D warnings. MW3 / MW4: a junction already above the seat's folder is
# not held and can be pointed elsewhere; the final-path checks are what catch it.
# Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file
mw() { python3 -I scripts/knife.py crates/aibd/src/media.rs "$1" "$2" --expect-fail "media::tests::$3" \
  -- cargo test -p aibd --locked --lib "media::tests::$3"; }
# MW1 the seat's folder and 附圖 are opened through a junction to where it leads
mw '            .custom_flags(BACKUP_SEMANTICS | OPEN_REPARSE_POINT)' '            .custom_flags(BACKUP_SEMANTICS | (OPEN_REPARSE_POINT & 0))' on_windows_a_junction_on_the_way_never_gets_a_picture_written_through
# MW2 a held folder shares delete, so it (or one above it) can be moved and a junction put there
mw '            .share_mode(SHARE_NO_DELETE)' '            .share_mode(SHARE_NO_DELETE | 0x4)' on_windows_a_junction_on_the_way_never_gets_a_picture_written_through
# MW3 a file made through a junction pointed elsewhere is taken as 附圖's
mw '        aib_sys::fileid::final_path(f).is_ok_and(|p| p == win::child(&self.held.2, name))' '        aib_sys::fileid::final_path(f).is_ok_and(|p| p == win::child(&self.held.2, name) || true)' on_windows_a_junction_above_pointed_elsewhere_is_caught_by_the_final_path
# MW4 附圖 opened through a junction pointed elsewhere after the seat's folder was held is taken as its own
mw '        if at != win::child(&aib_sys::fileid::final_path(&seat)?, name) {' '        if at != win::child(&aib_sys::fileid::final_path(&seat)?, name) && false {' on_windows_a_junction_above_pointed_elsewhere_is_caught_by_the_final_path
# MW5 / MW6 (18992 REVIEW #971 M1): the same two checks for 附件, where long texts go
mw '        aib_sys::fileid::final_path(f).is_ok_and(|p| p == win::child(&self.held.2, name))' '        aib_sys::fileid::final_path(f).is_ok_and(|p| p == win::child(&self.held.2, name) || true)' on_windows_a_junction_above_a_seats_attachments_is_caught_by_the_final_path
mw '        if at != win::child(&aib_sys::fileid::final_path(&seat)?, name) {' '        if at != win::child(&aib_sys::fileid::final_path(&seat)?, name) && false {' on_windows_a_junction_above_a_seats_attachments_is_caught_by_the_final_path
