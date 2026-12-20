#!/usr/bin/env bash
# aib-knives: os=unix
# NR6, NR11 (ctl.rs; 18992 12-18; DESIGN-r46-msg-need-wake r2 §3): the seat_send tool passes the
# letter's kind, and shows the seat the words that no reply can come. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
ct() { python3 -I scripts/knife.py crates/aibd/src/ctl.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --bin aibd "$3"; }
# NR6 the words that no reply can come are dropped
ct '                                Some(w) => format!("{sent}\n{w}"),' \
   '                                Some(_w) => sent,' \
   seat_send_passes_the_kind_and_shows_when_no_reply_can_come
# NR11 the kind is not passed
ct '                                "kind": args.get("kind").cloned().unwrap_or(Value::Null),' \
   '                                "kind": Value::Null,' \
   seat_send_passes_the_kind_and_shows_when_no_reply_can_come
