#!/usr/bin/env bash
# aib-knives: os=unix
# aib-public-leak --hide-words (12-22, the Rust check that replaced scripts/check-hide-words.py).
# aibd.yml runs every crates/*/knives/*.sh in name order; aib-xtask knife-anchors reads them.
# Run from the repo root. Each knife, put in, must turn its own test red.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
hl() { python3 -I scripts/knife.py crates/aib-public-leak/src/hide_words.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-public-leak --locked --lib "hide_words::tests::$3"; }
hw() { python3 -I scripts/knife.py crates/aib-public-leak/src/hide_words.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-public-leak --locked --test hide_words "unix::$3"; }
# HW0 control: a comment changes, the unit tests stay green
cargo run -q --locked -p aib-xtask -- knife-control --name HW0 \
  --mark crates/aib-public-leak/src/hide_words.rs '/// The exit code of a push that adds a listed word.' \
  --run 'test hide_words::tests::=6' \
  -- cargo test -p aib-public-leak --locked --lib hide_words::tests::
# HW1 the character before the hit is not looked at
hl '            if (s > 0 && letter(b.get(s - 1))) || letter(b.get(e)) {' '            if letter(b.get(e)) {' a_hit_is_a_whole_word_and_case_does_not_matter
# HW2 only the first place of a word on a line is looked at
hl '        from += k + step;' '        from = text.len() + step;' a_hit_is_a_whole_word_and_case_does_not_matter
# HW3 a dotless i counts as an ASCII letter
hl "        } else if c == 'ı' {" "        } else if c == 'ı' && false {" letters_of_other_scripts_fold_like_the_1x_check
# HW4 an allowed phrase anywhere on the line covers every hit
hl '            !spans.iter().any(|(a, z)| *a <= s && e <= *z)' '            !spans.iter().any(|(a, z)| *a <= s || e <= *z)' an_allowed_phrase_covers_only_a_hit_wholly_inside_it
# HW5 a line one parent already had counts in a merge
hl "        if marks.bytes().all(|c| c == b'+') {" "        if marks.contains('+') {" a_combined_diff_counts_only_lines_no_parent_has
# HW6 a list others can read is used
hw '    if mode & 0o077 != 0 {' '    if mode & 0o077 != 0 && false {' a_loose_list_is_refused_without_its_content
# HW7 a path that hits is printed
hw '                    let shown = if path_terms(p).is_empty() {' '                    let shown = if path_terms(p).is_empty() || true {' a_path_and_a_message_that_hit_never_print_the_entry
# HW8 commit messages are not read
hw "        for (i, text) in msg.split('\n').enumerate() {" "        for (i, text) in msg.split('\n').enumerate().skip(9999) {" a_path_and_a_message_that_hit_never_print_the_entry
# HW9 a deleted path blocks (taking a leak away could not be pushed)
hw '                "--diff-filter=d",' '                "--no-renames",' deleting_a_file_that_hit_passes
# HW10 commits the remote already has are read again
hw '        args.push(&remotes);' '        let _ = &remotes;' only_commits_the_remote_lacks_are_read
# HW11 a hit is printed but the push goes on
hw 'const HIT: u8 = 1;' 'const HIT: u8 = 0;' a_hit_blocks_and_names_only_file_line_and_entry_number
# HW12 a row that cannot be read adds nothing and the push goes on
hw '            return Err("看不懂 git 給的推送清單".to_owned());' '            continue;' a_ref_with_a_space_in_it_is_read_all_the_same
# HW13 a name with a space in it moves the numbers along
hw "row.rsplitn(4, ' ').collect();" "row.splitn(4, ' ').collect::<Vec<_>>().into_iter().rev().collect();" a_ref_with_a_space_in_it_is_read_all_the_same
# HW14 the mark in front of a list goes with its first entry
hw "text.strip_prefix('\u{feff}').unwrap_or(text);" "text;" a_list_saved_with_a_mark_in_front_keeps_its_first_entry
# HW15 a list in another home is one that is not there
hw "Err(_) if p.to_string_lossy().starts_with('~')" "Err(_) if p.to_string_lossy().starts_with('~') && false" a_list_in_somebody_else_s_home_is_refused_and_not_skipped
hook() { python3 -I scripts/knife.py scripts/hooks/pre-push "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aib-public-leak --locked --test hide_words "unix::$3"; }
# HW16 the hook asks the old Python check though there is a Rust one
hook 'if [ -z "$FROM" ]; then' 'if true; then # knife' the_hook_asks_the_rust_check_first_wherever_it_is
# HW17 any old check is asked, one with nothing in it too
hook '= "$OLD_CHECK" ] ||' '!= "" ] ||' the_hook_asks_an_old_trees_own_check
# HW18 a row with a space in the ref goes to the old check, which passes over it
hook "'NF != 4 { exit 1 }'" "'NF < 4 { exit 1 }'" the_hook_asks_an_old_trees_own_check
# HW19 a list in another home is one that is not there
hook '"~"*) stop' '"~~"*) stop' the_hook_asks_an_old_trees_own_check
# HW20 a list with a mark in front loses its first entry
hook ' = efbbbf ]' ' = none ]' the_hook_asks_an_old_trees_own_check
# HW21 only the tree that is pushed is looked at for the Rust check
hook 'for c in "$TOP" "$MAIN_TOP"; do' 'for c in "$TOP" "$TOP"; do' the_hook_asks_the_rust_check_first_wherever_it_is
# HW22 a name with a space of another script in it is cut there, and the row passed over
hook "awk 'NF { print \"here\", \$2, \"there\", \$4 }'" "awk 1" the_hook_asks_an_old_trees_own_check
# HW23 without a home there is no list
hook '[ -n "${HOME:-}" ] || stop' '[ -n "x${HOME:-}" ] || stop' the_hook_asks_an_old_trees_own_check
