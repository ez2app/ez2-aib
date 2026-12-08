#!/usr/bin/env bash
# aib-public-leak tree_words: private words must not be anywhere in the public tree (5b560 12-08).
# aibd.yml runs every crates/*/knives/*.sh in name order; aib-xtask knife-anchors reads them.
# Run from the repo root. Each knife, put in, must turn its own test red.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
set -eu
tw() { python3 -I scripts/knife.py crates/aib-public-leak/src/tree_words.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-public-leak --locked --lib "$3"; }
F=each_blocked_word_is_found_where_it_stands_alone_and_not_inside_a_longer_word
W=the_tree_walk_reads_nested_files_and_skips_git_target_and_node_modules
# TW1 the hash list is never consulted (nothing is ever blocked)
tw '.any(|w| !w.is_empty() && BLOCKED.contains(&hash_word(w)));' \
   '.any(|w| !w.is_empty() && false && BLOCKED.contains(&hash_word(w)));' "$F"
# TW2 the word is not lowercased (an upper-case spelling passes)
tw '    let lower = w.to_ascii_lowercase();' '    let lower = w.to_string();' "$F"
# TW3 only spaces split words (host\<w> and <w>@x pass)
tw '.split(|c: char| !c.is_ascii_alphanumeric())' '.split(|c: char| c == '"' '"')' "$F"
# TW4 the piece cut is not left out of the hash (the listed hashes stop matching)
tw '        if i != cut {' '        if i != cut || true {' "$F"
# TW5 the line number is off by one
tw '            out.push(n + 1);' '            out.push(n);' "$F"
# TW6 the skip list is ignored (.git, target, node_modules are read)
tw '            if ft.is_symlink() || SKIP_DIRS.iter().any(|s| name == *s) {' \
   '            if ft.is_symlink() || (SKIP_DIRS.iter().any(|s| name == *s) && false) {' "$W"
# TW7 only directories are skipped (a worktree's .git file, naming a home path, is read)
tw '            if ft.is_symlink() || SKIP_DIRS.iter().any(|s| name == *s) {' \
   '            if ft.is_symlink() || (ft.is_dir() && SKIP_DIRS.iter().any(|s| name == *s)) {' "$W"
# TW8 the walk does not go into subdirectories
tw '                stack.push(p);' '                let _ = &p;' "$W"
echo "knives-02-tree-words: 全咬"
