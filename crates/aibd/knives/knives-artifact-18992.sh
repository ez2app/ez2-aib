#!/usr/bin/env bash
# aib-knives: os=unix
# AR1–AR9 (18992 12-17; DESIGN-artifact-post-aibd r1, afb95 REVIEW r0/r1 knives): a post keeps
# only allowed files in the shared pending folder, by parts with no ..; the seat is the token's;
# the same path again is one row; a full seat is refused, none dropped; a secret-like text is
# withheld; a path outside is not read. Each, broken, turns its own test red and still builds
# under -D warnings. Run from the repo root.
# art_no_follow has two walls here (the post's own look at what is there, then fs_plain's read,
# FP1): one alone broken cannot turn it red; FP1 is its knife.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# the test names written out: the knife contract reads only $1..$9
ar() { python3 -I scripts/knife.py crates/aibd/src/artifact.rs "$1" "$2" --expect-fail "artifact::tests::$3" \
  -- cargo test -p aibd --locked --lib "artifact::tests::$3"; }
# AR1 art_ext_allow_list: a .env is kept (reason: scope_or_kind)
ar '        return Err("kind_not_allowed");' '        let _ = "kind_not_allowed";' only_allowed_files_in_pending_are_kept
# AR2 art_scope_pending_only: a file outside pending is kept (reason: scope_or_kind)
ar '    if !places.pending.as_deref().is_some_and(|r| under(&p, r)) {' '    if !places.pending.as_deref().is_some_and(|r| under(&p, r) || r.exists()) {' only_allowed_files_in_pending_are_kept
# AR3 a .. part goes out of pending (reason: scope_or_kind)
ar '            std::path::Component::CurDir | std::path::Component::ParentDir' '            std::path::Component::CurDir' only_allowed_files_in_pending_are_kept
# AR4 art_seat_is_the_tokens: a seat key is taken (reason: seat_field_taken)
ar '    only(body, &["paths", "title", "kind"])?;' '    only(body, &["paths", "title", "kind", "seat"])?;' the_seat_is_the_tokens
# AR5 art_full_refuses: the 501st is kept (reason: full_not_refused)
ar '                if mine >= SEAT_MAX || d.items.len() >= ALL_MAX {' '                if mine > SEAT_MAX || d.items.len() >= ALL_MAX {' a_full_seat_is_refused_and_nothing_dropped
# AR6 the same path again is a new row (reason: same_path_new_row)
ar '            Some(i) => d.items.remove(i).id,' '            Some(i) => format!("{}x", d.items.remove(i).id),' the_same_path_again_is_one_row
# AR7 a secret-like card head is shown (reason: secret_shown)
ar '    if lines.iter().any(|l| crate::chat_keep::secretish(l)) {' '    if lines.iter().any(|l| crate::chat_keep::secretish(l) && l.is_empty()) {' views_withhold_secrets_and_show_source_only
# AR8 a secret-like text is shown in the view (reason: secret_shown)
ar '        if crate::chat_keep::secretish(&text) {' '        if crate::chat_keep::secretish(&text) && text.is_empty() {' views_withhold_secrets_and_show_source_only
# AR9 a path outside pending is read for its card (reason: outside_read)
ar '    let in_scope = places.pending.as_deref().is_some_and(|r| under(path, r));' '    let in_scope = places.pending.as_deref().is_some_and(|r| under(path, r) || r.exists());' views_withhold_secrets_and_show_source_only
echo "knives-artifact: 全咬"
