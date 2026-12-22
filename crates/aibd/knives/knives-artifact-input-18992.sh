#!/usr/bin/env bash
# aib-knives: os=unix
# AI1–AI4 (18992 12-17; DESIGN-artifact-post-aibd r1, afb95 art_other_seat_cannot_read,
# art_event_no_content): a seat's token reads no artifact; the event says seat, id and n only; a
# user folder page reads none; only a work or dgrs seat posts (the MCP tool:
# knives-artifact-tool-18992.sh). Each, broken, turns its own test red and still builds under
# -D warnings. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# the test names written out: the knife contract reads only $1..$9
ai() { python3 -I scripts/knife.py crates/aibd/src/seat_input.rs "$1" "$2" \
  --expect-fail a_seat_posts_its_own_and_only_the_built_in_page_reads_them \
  -- cargo test -p aibd --locked --test artifact a_seat_posts_its_own_and_only_the_built_in_page_reads_them; }
# AI1 art_other_seat_cannot_read (reason: seat_token_read)
ai '            if crate::artifact::is_page_act(&body) {' '            if crate::artifact::is_page_act(&body) && false {'
# AI2 art_event_no_content (reason: event_has_content)
ai '                        payload: json!({"seat": seat, "id": id, "n": n}),' '                        payload: json!({"seat": seat, "id": id, "n": n, "title": "x"}),'
# AI3 a user folder page reads them (reason: user_page_read)
ai '            if user_page_reads_none || page.carried {' '            if (user_page_reads_none || page.carried) && false {'
# AI4 (afb95 artifact MCP r1) a safe seat posts (reason: safe_seat_posted)
ai '                if !crate::seat_pending::mode_may_read(mode.as_deref()) {' '                if !(crate::seat_pending::mode_may_read(mode.as_deref()) || mode.is_some()) {'
echo "knives-artifact-input: 全咬"
