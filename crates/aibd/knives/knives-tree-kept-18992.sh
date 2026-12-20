#!/usr/bin/env bash
# aib-knives: os=any
# TK1–TK3 (18992 12-18; 9ad07 q_00d1ec79 CPU design 3, condition a): the tree file is read
# again only when its size or mtime moved; a read of a file changed under 2 s ago is not kept.
# Each, broken, turns its test red and still builds under -D warnings. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# the test names written out: the knife contract reads only $1..$9
tk() { python3 -I scripts/knife.py crates/aibd/src/workspace.rs "$1" "$2" --expect-fail "workspace::tests::$3" \
        -- cargo test -p aibd --locked --lib "workspace::tests::$3"; }
# TK1 a kept read is never used again (reason: unchanged_tree_reread)
tk '        Some((l, m, v, _)) if *l == len && *m == Some(mtime) => return Some(v.clone()),' \
   '        Some((l, m, v, _)) if *l == len && *m == Some(mtime) && v.is_null() => return Some(v.clone()),' \
   the_tree_file_is_read_again_only_when_it_changes
# TK2 a file written again with the same size is not read (reason: changed_tree_missed)
tk '        Some((l, m, v, _)) if *l == len && *m == Some(mtime) => return Some(v.clone()),' \
   '        Some((l, m, v, _)) if *l == len && (m.is_some() || *m == Some(mtime)) => return Some(v.clone()),' \
   the_tree_file_is_read_again_only_when_it_changes
# TK3 a read of a file changed under 2 s ago is kept (reason: young_tree_kept)
tk '            let keep = now.duration_since(mtime).is_ok_and(|age| age >= TREE_FRESH);' \
   '            let keep = now.duration_since(mtime).is_ok_and(|age| age >= TREE_FRESH || age < TREE_FRESH);' \
   the_tree_file_is_read_again_only_when_it_changes
echo "knives-tree-kept: 全咬"
