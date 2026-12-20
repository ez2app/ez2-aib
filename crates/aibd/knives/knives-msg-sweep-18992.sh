#!/usr/bin/env bash
# aib-knives: os=unix
# XW1–XW6 (msg_sweep.rs; 18992 12-18; r46 DESIGN-msg-need-wake r2 §1 A2): a letter to a seat
# closed 12 hours ago is archived as done_12h, not a minute before; a notice read is archived as
# notice_read, no other read letter; a pass says whether a closed letter still waits so the sweep
# ends when nothing does. Each rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
xw() { python3 -I scripts/knife.py crates/aibd/src/msg_sweep.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "msg_sweep::tests::$3"; }
# XW1 (MN3) a letter closed exactly 12 hours ago waits on
xw '            Some(at) if now.saturating_sub(at) >= DONE_KEEP_SECS =>' \
   '            Some(at) if now.saturating_sub(at) > DONE_KEEP_SECS =>' \
   a_closed_letter_is_archived_at_twelve_hours_and_not_before
# XW2 (MN3) a closed letter is archived before its 12 hours
xw 'pub const DONE_KEEP_SECS: i64 = 12 * 3600;' 'pub const DONE_KEEP_SECS: i64 = 11 * 3600;' \
   a_closed_letter_is_archived_at_twelve_hours_and_not_before
# XW3 (MN3) a closed letter with no close time waits forever (the sweep never ends)
xw '                None => return (Swept::Never, None),' \
   '                None => return (Swept::Later, None),' \
   a_closed_letter_is_archived_at_twelve_hours_and_not_before
# XW4 (MN4) any read letter is archived as a read notice
xw '        (Some("read"), Some("notice")) => "notice_read",' \
   '        (Some("read"), Some(_)) => "notice_read",' \
   a_read_notice_is_archived_and_no_other_read_letter
# XW5 (A2) a pass forgets a closed letter that still waits: the sweep stops too soon
xw '            (Swept::Later, _) => later = true,' \
   '            (Swept::Later, _) => later = later && true,' \
   a_pass_archives_what_is_due_and_says_whether_a_closed_letter_waits
# XW6 (A2) a pass writes nothing to the library
xw '                if let Ok(Updated::Done(a)) = db.update(&r.message_id, r.rev, item, stamp) {' \
   '                if let Ok(Updated::Done(a)) = db.update(&r.message_id, r.rev + 1, item, stamp) {' \
   a_pass_archives_what_is_due_and_says_whether_a_closed_letter_waits
