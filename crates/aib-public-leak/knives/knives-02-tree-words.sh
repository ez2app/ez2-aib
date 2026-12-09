#!/usr/bin/env bash
# aib-knives: os=unix
# aib-public-leak tree_words: private words must not be anywhere in the public tree (5b560 12-08).
# aibd.yml runs every crates/*/knives/*.sh in name order; aib-xtask knife-anchors reads them.
# Run from the repo root. Each knife, put in, must turn its own test red.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
set -eu
tw() { python3 -I scripts/knife.py crates/aib-public-leak/src/tree_words.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-public-leak --locked --lib "$3"; }
# TW1 the hash list is never consulted (nothing is ever blocked)
tw '.any(|w| !w.is_empty() && BLOCKED.contains(&hash_word(w)));' \
   '.any(|w| !w.is_empty() && false && BLOCKED.contains(&hash_word(w)));' each_blocked_word_is_found_where_it_stands_alone_and_not_inside_a_longer_word
# TW2 the word is not lowercased (an upper-case spelling passes)
tw '    let lower = w.to_ascii_lowercase();' '    let lower = w.to_string();' each_blocked_word_is_found_where_it_stands_alone_and_not_inside_a_longer_word
# TW3 only spaces split words (host\<w> and <w>@x pass)
tw '.split(|c: char| !c.is_ascii_alphanumeric())' '.split(|c: char| c == '"' '"')' each_blocked_word_is_found_where_it_stands_alone_and_not_inside_a_longer_word
# TW4 the piece cut is not left out of the hash (the listed hashes stop matching)
tw '        if i != cut {' '        if i != cut || true {' each_blocked_word_is_found_where_it_stands_alone_and_not_inside_a_longer_word
# TW5 the line number is off by one
tw '            out.push(n + 1);' '            out.push(n);' each_blocked_word_is_found_where_it_stands_alone_and_not_inside_a_longer_word
# TW6 the skip list is ignored (.git, target, node_modules are read)
tw '            if ft.is_symlink() || SKIP_DIRS.iter().any(|s| name == *s) {' \
   '            if ft.is_symlink() || (SKIP_DIRS.iter().any(|s| name == *s) && false) {' the_tree_walk_reads_nested_files_and_skips_git_target_and_node_modules
# TW7 only directories are skipped (a worktree's .git file, naming a home path, is read)
tw '            if ft.is_symlink() || SKIP_DIRS.iter().any(|s| name == *s) {' \
   '            if ft.is_symlink() || (ft.is_dir() && SKIP_DIRS.iter().any(|s| name == *s)) {' the_tree_walk_reads_nested_files_and_skips_git_target_and_node_modules
# TW8 the walk does not go into subdirectories
tw '                stack.push(p);' '                let _ = &p;' the_tree_walk_reads_nested_files_and_skips_git_target_and_node_modules
# TW9 the allow list is not consulted (the 1.x test's own block regex is reported)
tw '                    if !allowed(&rel_slash, lines[n - 1]) {' \
   '                    if !allowed(&rel_slash, lines[n - 1]) || true {' only_the_listed_line_of_the_listed_file_is_allowed
# TW10 the whole file is allowed, not the one line (another line of it passes)
tw '    ALLOWED_LINES.iter().any(|(p, lh)| *p == rel && *lh == h)' \
   '    ALLOWED_LINES.iter().any(|(p, lh)| *p == rel && (*lh == h || true))' only_the_listed_line_of_the_listed_file_is_allowed
# TW11 the line is allowed in any file (the same line elsewhere passes)
tw '    ALLOWED_LINES.iter().any(|(p, lh)| *p == rel && *lh == h)' \
   '    ALLOWED_LINES.iter().any(|(p, lh)| (*p == rel || true) && *lh == h)' only_the_listed_line_of_the_listed_file_is_allowed
# TW12 the test machine's account name is not in the hash list (18992 REVIEW #950 M1)
tw '    fnv1a64(b"sho\x00whu", 3),' '    fnv1a64(b"sho\x00whx", 3),' a_test_machines_account_name_is_blocked_like_the_others
echo "knives-02-tree-words: 全咬"
