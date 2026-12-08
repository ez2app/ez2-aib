#!/usr/bin/env bash
# aib-knives: os=windows
# aib-knives: job=rust-windows
# MW1–MW2 (18992; afb95 REVIEW-pr965-567822b5f2 L1): on Windows a picture handed to a seat is
# never written through a junction. Each, broken, turns its own test red and still builds under
# -D warnings. Not here: the final-path checks (open / is_mine) are a second wall a held folder
# makes unreachable (no folder above a held 附圖 can be renamed), so nothing can make them bite.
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
