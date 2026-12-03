#!/usr/bin/env bash
# aib-knives: os=unix
# PCR1–PCR3 (08de5 11-29; ebab8 07:35, Andy pressed 登記 once for nothing): the built-in page
# whose pairing was carried over an update is refused registering a site's container and the
# machines handed to a partner with a reason of its own, `pair_carried`; a page held as a user
# folder page is told `page_only` and nothing of its pairing.
# Each rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file and test target
si() { python3 -I scripts/knife.py crates/aibd/src/seat_input.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --test pair_carry "$3"; }
mh() { python3 -I scripts/knife.py crates/aibd/src/managed_host_web.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --test pair_carry "$3"; }
# PCR1 registering a site's container from a carried pairing reads as not the built-in page
si '                return crate::site_register::pair_carried();' \
   '                return crate::site_register::page_only(); // knife' \
   a_carried_built_in_page_is_told_its_pairing_is_from_before_the_update
# PCR2 the machines handed to a partner, from a carried pairing, read as not the built-in page
# (the `refuse_pair_carried` line alone is also the owner key acts' since 12-01, so the anchor
# carries the partner arm's last kind: exactly once)
si $'            | crate::managed_host_web::REMOVE),\n        ) => {\n            if crate::managed_host_web::only_carried(held_as_user_page(&page).await, page.carried) {\n                return crate::managed_host_web::refuse_pair_carried();' \
   $'            | crate::managed_host_web::REMOVE),\n        ) => {\n            if crate::managed_host_web::only_carried(held_as_user_page(&page).await, page.carried) {\n                return crate::managed_host_web::refuse_page_only(); // knife' \
   a_carried_built_in_page_is_told_its_pairing_is_from_before_the_update
# PCR3 a user folder page is told its pairing was carried
mh '    carried && !user_page' \
   '    carried && (!user_page || true) // knife' \
   a_carried_user_page_credential_keeps_its_mark
echo "KNIVES-OK paircarried 3"
