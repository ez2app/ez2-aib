#!/usr/bin/env bash
# aib-knives: os=unix
# PN1-PN5: the push asks the leak scan in a way it answers (18992 12-13: said as a new branch to a URL, every push was refused)
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
sn() { python3 -I scripts/knife.py crates/aibd/src/repo_push.rs "$1" "$2" --expect-fail "repo_push::tests::$3" \
        -- cargo test -p aibd --locked --lib "repo_push::tests::$3"; }
lk() { python3 -I scripts/knife.py crates/aib-public-leak/src/main.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aib-public-leak --locked --test local "$3"; }
# PN1 the branch is said to be new (red on not_from_the_remotes_main)
sn '        "refs/heads/{b} {s} refs/heads/{b} {main}\n",' \
   '        "refs/heads/{b} {s} refs/heads/{b} {ZERO}{main:.0}\n",' \
   the_scan_is_asked_the_way_it_answers
# PN2 the files are read as the attributes say (red on not_read_as_text)
sn 'c.args(["--local-sources", "--pre-push", "--full-read", "--repo"])' \
   'c.args(["--local-sources", "--pre-push", "--repo"])' \
   the_scan_is_asked_the_way_it_answers
# PN3 the scan takes --full-read and does not do it (red on word_not_seen)
lk '"--full-read" => a.full_read = true,' '"--full-read" => a.full_read = false,' \
   a_push_to_a_url_is_read_from_the_remotes_main
# PN4 as PN1, with the real scan (red on real_scan_notthere: nothing is pushed)
sn '        "refs/heads/{b} {s} refs/heads/{b} {main}\n",' \
   '        "refs/heads/{b} {s} refs/heads/{b} {ZERO}{main:.0}\n",' \
   the_real_scan_lets_a_clean_branch_out_and_holds_a_listed_word
# PN5 the branch is said to be there already, so no commit is read (red on real_scan_secretword: it is pushed)
sn '        "refs/heads/{b} {s} refs/heads/{b} {main}\n",' \
   '        "refs/heads/{b} {s} refs/heads/{b} {s}{main:.0}\n",' \
   the_real_scan_lets_a_clean_branch_out_and_holds_a_listed_word
echo KNIVES-OK push-scan 5
