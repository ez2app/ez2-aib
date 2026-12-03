#!/usr/bin/env bash
# RC (08de5 12-03; 3e53b FINDING-repo-settings-changed-gitconfig): a registered repo's shared .git/config hash leaves out
# only branch tracking keys (remote / merge / rebase / pushRemote in [branch] sections); every other key still refuses the
# open, and a repo registered with the older hash still opens while its config is the same. Mutants keep names in use.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
rc() { python3 -I scripts/knife.py crates/aibd/src/seat_worktree.rs "$1" "$2" --expect-fail "seat_worktree::tests::$3" -- cargo test -p aibd --locked --lib "seat_worktree::tests::$3"; }
# RC1 no key is left out: a seat's new branch refuses the registered repo again
rc 'const BRANCH_TRACKING_KEYS: [&str; 4] = ["remote", "merge", "rebase", "pushremote"];' 'const BRANCH_TRACKING_KEYS: [&str; 4] = ["k1", "k2", "k3", "k4"]; // knife' branch_tracking_keys_do_not_change_the_settings_and_program_keys_still_do
# RC2 every key of a branch section is left out, not only the tracking ones
rc '            if key.is_empty() || BRANCH_TRACKING_KEYS.contains(&key.as_str()) {' '            if true || key.is_empty() || BRANCH_TRACKING_KEYS.contains(&key.as_str()) { // knife' branch_tracking_keys_do_not_change_the_settings_and_program_keys_still_do
# RC3 a repo registered with the older hash is refused at once
rc '            let same_older = registered.git_config == older' '            let same_older = false && registered.git_config == older // knife' a_repo_registered_with_the_older_hash_still_opens_until_its_config_changes
# RC4 tracking keys are left out of every section, not only [branch]
rc '            in_branch = name.eq_ignore_ascii_case("branch");' '            in_branch = true || name.eq_ignore_ascii_case("branch"); // knife' only_branch_sections_lose_their_tracking_keys
# RP1 (3e53b 18:18) a repo whose settings moved still asks the owner's fingerprint before it is refused
python3 -I scripts/knife.py crates/aibd/src/repos.rs '    seat_worktree::check_unchanged(&repo.manifest, Path::new(&repo.path), hooks)' '    seat_worktree::check_unchanged(&repo.manifest, Path::new(&repo.path), hooks).or(Ok(())) // knife' --expect-fail a_repo_reaches_a_seat_only_through_the_owners_fingerprint -- cargo test -p aibd --locked --test seats_page_open_repo a_repo_reaches_a_seat_only_through_the_owners_fingerprint
echo "KNIVES-OK repocfg 5"
