#!/usr/bin/env bash
# aib-knives: os=unix
# RC (08de5 12-03; 3e53b FINDING-repo-settings-changed-gitconfig, 3e53b / c2f0b L1, ebab8 18:57): the shared .git/config
# hash is taken over git's own `config --file --no-includes --list -z`; it leaves out only branch merge / rebase, a branch
# remote / pushRemote that is "." or a [remote] of the file, and aibd's own extensions.worktreeConfig; every other key
# still refuses the open, and a repo registered with the older hash still opens while its config is the same.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
rc() { python3 -I scripts/knife.py crates/aibd/src/seat_worktree.rs "$1" "$2" --expect-fail "seat_worktree::tests::$3" -- cargo test -p aibd --locked --lib "seat_worktree::tests::$3"; }
# RC1 a branch key other than merge / rebase is left out too
rc '                b"merge" | b"rebase" => false,' '                b"merge" | b"rebase" | b"description" => false, // knife' branch_tracking_keys_do_not_change_the_settings_and_program_keys_still_do
# RC2 c2f0b L1: a branch remote / pushRemote naming a URL or a path is left out
rc '                    !matches!(e.value, Some(name) if name == b"." || remotes.contains(&name))' '                    !matches!(e.value, Some(name) if true || name == b"." || remotes.contains(&name)) // knife' branch_tracking_keys_do_not_change_the_settings_and_program_keys_still_do
# RC3 a remote name compared without its case (git compares a subsection as written)
rc '                    !matches!(e.value, Some(name) if name == b"." || remotes.contains(&name))' '                    !matches!(e.value, Some(name) if name == b"." || remotes.iter().any(|r| r.eq_ignore_ascii_case(name))) // knife' branch_tracking_keys_do_not_change_the_settings_and_program_keys_still_do
# RC4 a repo registered with the older hash is refused at once
rc '            let same_older = registered.git_config == older' '            let same_older = false && registered.git_config == older // knife' a_repo_registered_with_the_older_hash_still_opens_until_its_config_changes
# RC5 every extension is left out, not only the one aibd writes
rc '            if e.key == b"extensions.worktreeconfig" && e.value == Some(b"true".as_slice()) {' '            if e.key.starts_with(b"extensions.") || (e.key == b"extensions.worktreeconfig" && e.value == Some(b"true".as_slice())) { // knife' a_second_tree_of_the_same_repo_still_matches_what_was_registered
# RC6 a config git cannot read is hashed as empty instead of refusing the open
rc '    if !out.status.success() {' '    if false && !out.status.success() { // knife' the_config_is_read_as_git_reads_it
# RC7 the key aibd writes when it opens a tree counts, so a repo's second seat is refused
rc '            if e.key == b"extensions.worktreeconfig" && e.value == Some(b"true".as_slice()) {' '            if false && e.key == b"extensions.worktreeconfig" && e.value == Some(b"true".as_slice()) { // knife' a_second_tree_of_the_same_repo_still_matches_what_was_registered
# RC8 3e53b / c2f0b L1: the hash is taken over text, so values differing only in non-UTF-8 bytes hash alike
rc '        kept_bytes.extend_from_slice(e.raw);' '        kept_bytes.extend_from_slice(String::from_utf8_lossy(e.raw).as_bytes()); // knife' the_config_is_read_as_git_reads_it
# RP1 (3e53b 18:18) a repo whose settings moved still asks the owner's fingerprint before it is refused
python3 -I scripts/knife.py crates/aibd/src/repos.rs '    seat_worktree::check_unchanged(&repo.manifest, Path::new(&repo.path), hooks)' '    seat_worktree::check_unchanged(&repo.manifest, Path::new(&repo.path), hooks).or(Ok(())) // knife' --expect-fail a_repo_reaches_a_seat_only_through_the_owners_fingerprint -- cargo test -p aibd --locked --test seats_page_open_repo a_repo_reaches_a_seat_only_through_the_owners_fingerprint
echo "KNIVES-OK repocfg 9"
