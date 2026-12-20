#!/usr/bin/env bash
# aib-knives: os=any
# QR1–QR6 (18992 12-15; 9ad07: the 「/」 menu's 最近使用 kept across a reload in aibd, not the
# browser): slash_recent_set keeps at most ten command names (a skill's, or a plugin's
# <plugin>:<name>), each once; slash_recent_get reads them back; the built-in page only.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
K=crates/aibd/src/chat_keep.rs
I=crates/aibd/src/seat_input.rs
# the test names written out: the knife contract reads only $1..$9
qr() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail chat_keep::tests::the_slash_menus_recent_names_are_kept_and_read_back \
  -- cargo test -p aibd --locked --lib chat_keep::tests::the_slash_menus_recent_names_are_kept_and_read_back; }
# QR1 more than ten kept (reason: past_ten_kept)
qr crates/aibd/src/chat_keep.rs '    if list.len() > SLASH_RECENT_MAX {' '    if list.len() > SLASH_RECENT_MAX + 1 {'
# QR2 a name that is not a command's kept (reason: bad_name_kept)
qr crates/aibd/src/chat_keep.rs '            .filter(|n| slash_name_ok(n))' '            .filter(|n| slash_name_ok(n) || !n.is_empty())'
# QR3 a plugin's part not checked (reason: bad_name_kept :x)
qr crates/aibd/src/chat_keep.rs "            crate::skills_page::name_ok(p) && crate::skills_page::name_ok(s) && !s.contains(':')" "            crate::skills_page::name_ok(p) || crate::skills_page::name_ok(s) && !s.contains(':')"
# QR4 a name kept twice (reason: not_kept)
qr crates/aibd/src/chat_keep.rs '        if !names.iter().any(|x| x == n) {' '        if !names.iter().any(|x| x == n) || !n.is_empty() {'
# QR5 the read gives something else (reason: none_yet_not_empty / not_kept)
qr crates/aibd/src/chat_keep.rs '            Ok(json!({ "names": load(dir)?.slash_recent }))' '            Ok(json!({ "names": load(dir)?.cats }))'
# QR6 not on the page's list (the built-in page's act; reason: act listed)
qr crates/aibd/src/seat_input.rs '    crate::chat_keep::SLASH_RECENT_SET,' '    // crate::chat_keep::SLASH_RECENT_SET,'
