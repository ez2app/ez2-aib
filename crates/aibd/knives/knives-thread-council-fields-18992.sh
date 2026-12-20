#!/usr/bin/env bash
# aib-knives: os=any
# CF1–CF5 (18992 12-15; b58db): a council's own posts read back with council_kind (ask / answer /
# sum / meeting), council (its id), the ask's members, the conclusion's verdict; a post that is
# not the council's never shows them.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
F=crates/aibd/src/threads.rs
# the test names written out: the knife contract reads only $1..$9
k() { python3 -I scripts/knife.py crates/aibd/src/threads.rs "$1" "$2" \
  --expect-fail threads_council::tests::a_council_post_read_back_says_which_it_is \
  -- cargo test -p aibd --locked --lib threads_council::tests::a_council_post_read_back_says_which_it_is; }
# CF1 its kind not said (reason: council_kind_not_read)
k '    ("kind", "council_kind"),' '    ("kind_x", "council_kind"),'
# CF2 its id not said (reason: council_not_read)
k '    ("council", "council"),' '    ("council_x", "council"),'
# CF3 the ask's members not said (reason: members_not_read)
k '    ("members", "members"),' '    ("members_x", "members"),'
# CF4 the verdict not said (reason: verdict_not_read)
k '    ("verdict", "verdict"),' '    ("verdict_x", "verdict"),'
# CF5 said on any post (reason: council_fields_on_other)
k '        if p.item.get("auto").and_then(Value::as_str) == Some(crate::threads_council::AUTO) {' '        if p.item.get("auto").and_then(Value::as_str) == Some(crate::threads_council::AUTO) || p.item.contains_key("council") {'
echo "knives-thread-council-fields: 全咬"
