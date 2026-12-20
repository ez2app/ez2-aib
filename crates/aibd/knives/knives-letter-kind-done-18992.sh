#!/usr/bin/env bash
# aib-knives: os=unix
# NR9 (messages.rs; 18992 12-18; DESIGN-r46-msg-need-wake §1 A4): a seat closes a work order or
# pipeline letter with evidence, not a reason alone. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
mk() { python3 -I scripts/knife.py crates/aibd/src/messages.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test letter_kind "$3"; }
# NR9 a work order is closed by a reason alone
mk '        && crate::seat_send::CLOSE_NEEDS_EVIDENCE.contains(&kind)' \
   '        && crate::seat_send::CLOSE_NEEDS_EVIDENCE.contains(&kind) && kind.is_empty()' \
   a_work_order_is_closed_with_evidence_and_a_plain_letter_with_a_reason
