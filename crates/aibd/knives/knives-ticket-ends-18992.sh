#!/usr/bin/env bash
# aib-knives: os=any
# TE1–TE3 (18992 12-17; 39ac5 r41): a ticket says when it ends only to the page holding it and
# only while it lives. Each, broken, turns its own test red. Run from the repo root; -eo
# pipefail like `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
te() { python3 -I scripts/knife.py crates/aibd/src/owner_ok.rs "$1" "$2" \
  --expect-fail a_ticket_says_when_it_ends \
  -- cargo test -p aibd --locked --lib owner_ok::tests::a_ticket_says_when_it_ends; }
# TE1 another page is told (red on end_told_to_another_page)
te '            .filter(|v| by.is_none_or(|b| v.by == b) && !v.rec.used && now < v.rec.expires_at)' \
   '            .filter(|v| by.is_none_or(|b| v.by == b || !b.is_empty()) && !v.rec.used && now < v.rec.expires_at)'
# TE2 a used ticket still says it (red on used_ticket_end_said)
te '            .filter(|v| by.is_none_or(|b| v.by == b) && !v.rec.used && now < v.rec.expires_at)' \
   '            .filter(|v| by.is_none_or(|b| v.by == b) && (!v.rec.used || now > 0) && now < v.rec.expires_at)'
# TE3 a past ticket still says it (red on past_ticket_end_said)
te '            .filter(|v| by.is_none_or(|b| v.by == b) && !v.rec.used && now < v.rec.expires_at)' \
   '            .filter(|v| by.is_none_or(|b| v.by == b) && !v.rec.used && now <= v.rec.expires_at)'
