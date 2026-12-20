#!/usr/bin/env bash
# aib-knives: os=unix
# XE1–XE10 (ghost_end.rs; 18992 12-18; DESIGN-r46-ghost-end-18992-1218 §2, afb95
# REVIEW-r46-ghost-end §4.2 M3 L1): the ask and the force are two fingerprint kinds whose words
# are aibd's own lookup; force only after an ask to that row; the same idem_key ends nothing
# twice; only a signal sent is an end. Each rule, broken, turns its own test red. Run from the
# repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
xe() { python3 -I scripts/knife.py crates/aibd/src/ghost_end.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "ghost_end::tests::$3"; }
# XE1 (M3) one fingerprint kind for the ask and the force
xe '        operation: if hard { OP_END_HARD } else { OP_END },' '        operation: if hard { OP_END } else { OP_END },' \
   the_ask_and_the_force_are_two_fingerprint_kinds_from_aibds_lookup
# XE2 (M3, L2) the window's program is the full path
xe '        "exe": l.name,' '        "exe": l.want.exe,' \
   the_ask_and_the_force_are_two_fingerprint_kinds_from_aibds_lookup
# XE3 force right after the ask
xe '                .is_some_and(|t| now.saturating_duration_since(*t) >= HARD_AFTER)' \
   '                .is_some_and(|t| now >= *t)' \
   force_comes_only_after_an_ask_to_that_row
# XE4 force after an ask to another row
xe '                .get(id)' '                .values().next().filter(|_| !id.is_empty())' \
   force_comes_only_after_an_ask_to_that_row
# XE5 (L1) a force press gets the ask's kept answer
xe '            .find(|((k, h), _)| k == key && *h == hard)' '            .find(|((k, h), _)| k == key && (*h == hard || hard))' \
   the_same_idem_key_gets_the_first_answer_and_ends_nothing_again
# XE6 the kept answers grow without end
xe '        while self.answers.len() > KEEP_ANSWERS {' '        while self.answers.len() > KEEP_ANSWERS * 2 {' \
   the_same_idem_key_gets_the_first_answer_and_ends_nothing_again
# XE7 "cannot end it safely" answers 200
xe '            StatusCode::NOT_IMPLEMENTED,' '            StatusCode::OK,' \
   only_a_sent_signal_is_an_end
# XE8 (afb95 NOTE 3) the list is not read again after the fingerprint
xe '    let Some(now) = w.find(id).await.filter(|n| n.want == l.want) else {' \
   '    let Some(now) = Some(l.clone()).filter(|n| n.want == l.want && !id.is_empty()) else {' \
   a_list_changed_after_the_fingerprint_is_409_and_ends_nothing
# XE9 (afb95 NOTE 3) the row read again is taken by its id alone (another program in its place)
xe '    let Some(now) = w.find(id).await.filter(|n| n.want == l.want) else {' \
   '    let Some(now) = w.find(id).await.filter(|n| n.id == l.id) else {' \
   a_list_changed_after_the_fingerprint_is_409_and_ends_nothing
# XE10 (afb95 M1) a name longer than the window shows goes on to the window
xe '    if l.name.chars().count() > EXE_SHOWN {' '    if l.name.chars().count() > EXE_SHOWN * 2 {' \
   a_name_too_long_for_the_window_is_refused_not_cut
