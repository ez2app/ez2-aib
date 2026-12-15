#!/usr/bin/env bash
# aib-knives: os=any
# PY1-PY5 what this computer lacks is said beside the reason (DESIGN-win-repo-push §5; 39ac5 12-13; 18992).
# Run from the repo root.
set -euo pipefail
umask 022
pu() { python3 -I scripts/knife.py crates/aibd/src/repo_push.rs "$1" "$2" --expect-fail "repo_push::tests::$3" \
        -- cargo test -p aibd --locked --lib "repo_push::tests::$3"; }
po() { python3 -I scripts/knife.py crates/aibd/src/pr_open.rs "$1" "$2" --expect-fail "pr_open::tests::$3" \
        -- cargo test -p aibd --locked --lib "pr_open::tests::$3"; }
# PY1 on Windows it is called a missing git, installed or not
pu '        (true, _) => "system",' '        (true, _) => "git_missing",' a_machine_that_cannot_push_says_what_it_lacks
# PY2 a missing ssh is called a missing git
pu '        (false, true) => "ssh_missing",' '        (false, true) => "git_missing",' a_machine_that_cannot_push_says_what_it_lacks
# PY3 what is lacking is not in the answer
pu '"reason": NO_PROGRAMS, "why": why,' '"reason": NO_PROGRAMS, "why": &why[..0],' a_machine_that_cannot_push_says_what_it_lacks
# PY4 a system that cannot open a pull request is said to be able to
po '        "supported": slug.is_some(), "request_id": request_id()});' \
   '        "supported": slug.is_some() || slug.is_none(), "request_id": request_id()});' \
   no_token_is_told_apart_from_a_system_that_cannot
# PY5 a token gone after the approval is taken for a system that cannot
po '    if r.1 == "pr_open_unavailable" {' '    if r.1 == "pr_open_unavailable" && slug.is_empty() {' \
   no_token_is_told_apart_from_a_system_that_cannot
