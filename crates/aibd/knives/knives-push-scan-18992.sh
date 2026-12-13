#!/usr/bin/env bash
# aib-knives: os=unix
# PN1-PN5: the push asks the leak scan in a way it answers (18992 12-13: said as a new branch to a URL, every push was refused)
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
K() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" -- cargo test -p "$5" --locked "${@:6}" "$4"; }
P=crates/aibd/src/repo_push.rs
T=repo_push::tests::the_scan_is_asked_the_way_it_answers
# PN1 the branch is said to be new (red on not_from_the_remotes_main)
K $P '        "refs/heads/{b} {s} refs/heads/{b} {main}\n",' '        "refs/heads/{b} {s} refs/heads/{b} {ZERO}{main:.0}\n",' $T aibd --lib
# PN2 the files are read as the attributes say (red on not_read_as_text)
K $P 'c.args(["--local-sources", "--pre-push", "--full-read", "--repo"])' 'c.args(["--local-sources", "--pre-push", "--repo"])' $T aibd --lib
# PN3 the scan takes --full-read and does not do it (red on word_not_seen)
K crates/aib-public-leak/src/main.rs '"--full-read" => a.full_read = true,' '"--full-read" => a.full_read = false,' a_push_to_a_url_is_read_from_the_remotes_main aib-public-leak --test local
R=repo_push::tests::the_real_scan_lets_a_clean_branch_out_and_holds_a_listed_word
# PN4 as PN1, with the real scan (red on real_scan_notthere: nothing is pushed)
K $P '        "refs/heads/{b} {s} refs/heads/{b} {main}\n",' '        "refs/heads/{b} {s} refs/heads/{b} {ZERO}{main:.0}\n",' $R aibd --lib
# PN5 the branch is said to be there already, so no commit is read (red on real_scan_secretword: it is pushed)
K $P '        "refs/heads/{b} {s} refs/heads/{b} {main}\n",' '        "refs/heads/{b} {s} refs/heads/{b} {s}{main:.0}\n",' $R aibd --lib
echo KNIVES-OK push-scan 5
