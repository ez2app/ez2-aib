#!/usr/bin/env bash
# aib-knives: os=any
# LK1–LK7 (18992 12-17; 39ac5 / 9ad07 r42 主帳號): a first account the owner never renamed is
# aibd's own word (label_kind "default", the page says it in its language); one the owner renamed
# and every other account is the owner's ("owner"); the list, a turn's account, a seat's pin and
# the last relay say which; the list's words for a key's end and spend come as codes too. Each,
# broken, turns its own test red. Run from the repo root; -eo pipefail like `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
lk() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" \
  --expect-fail a_first_account_s_own_name_is_said_as_aibd_s_word \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_first_account_s_own_name_is_said_as_aibd_s_word; }
# LK1 no first account is aibd's word (red: the first one said as the owner's)
lk '        if id.ends_with(":first") && !self.first_labels.contains_key(id) {' \
   '        if id.ends_with(":first") && !self.first_labels.contains_key(id) && id.is_empty() {'
# LK2 a renamed first account still said as aibd's word (red on renamed_first_said_default)
lk '        if id.ends_with(":first") && !self.first_labels.contains_key(id) {' \
   '        if id.ends_with(":first") && (!self.first_labels.contains_key(id) || !id.is_empty()) {'
# LK3 the list's row does not say it (red on first_row_not_default)
lk '                    "label_kind": book.label_kind(id),' \
   '                    "label_kind": book.label_kind(id).get(..0),'
# LK4 a turn's account does not say it (red on turn_kind_not_said)
lk $'        "label": book.label(id),\n        "label_kind": book.label_kind(id),' \
   $'        "label": book.label(id),\n        "label_kind": book.label_kind(id).get(..0),'
# LK5 a seat's pin does not say it (red on pin_kind_not_said)
lk '"label_kind": book.label_kind(pin),' \
   '"label_kind": book.label_kind(pin).get(..0),'
# LK6 the last relay's two ends said the wrong way round (red on relay_kind_not_said)
lk '        let (fk, tk) = (b.label_kind(&from), b.label_kind(&to));' \
   '        let (tk, fk) = (b.label_kind(&from), b.label_kind(&to));'
lq() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" \
  --expect-fail the_list_says_when_a_limit_frees_and_what_is_not_known \
  -- cargo test -p aibd --locked --lib account_relay::tests::the_list_says_when_a_limit_frees_and_what_is_not_known; }
# LK7 a key's spend not given as a code (red on local_spend_code_not_said)
lq '.then_some(SPENT_LOCAL),' \
   '.then_some(SPENT_LOCAL).filter(|_| false),'
