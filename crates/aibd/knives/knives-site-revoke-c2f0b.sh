#!/usr/bin/env bash
# aib-knives: os=unix
# n=62 site container take-back (DESIGN-site-host-revoke-c2f0b-1129 r4, 3e53b PRE-READ): judged only by the ssh
# client's own lines, control before removal, every field and both files, refused before the window.
# Each rule, broken, turns its own test red. Run from the repo root; -eo pipefail like GitHub's `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-spec reads only $1..$9 of a function (no default-value form): one wrapper per test target
sr() { python3 -I scripts/knife.py crates/aibd/src/site_revoke.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "site_revoke::tests::$3"; }
sw() { python3 -I scripts/knife.py crates/aibd/src/managed_host_web.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test site_revoke_page "$3"; }
sv() { python3 -I scripts/knife.py crates/aibd/src/site_revoke.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test site_revoke_run "$3"; }
sm() { python3 -I scripts/knife.py crates/aibd/src/managed_test.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test site_revoke_page "$3"; }
# SR1 the key still opening the container after the removal is taken as done (M1)
sr '        Seen::Open => return Err("site_key_still_opens"),' '        Seen::Open => {} // knife' \
   it_holds_only_when_the_key_opened_before_and_not_after
# SR2 no control line and the removal is sent anyway (L5 r4)
sr '        Seen::Neither => return Err("ssh_words_unknown"),' '        Seen::Neither => {} // knife' \
   without_the_control_line_nothing_is_removed
# SR3 a container line counted inside a longer line (what the remote echoes)
sr '        if l == open {' '        if l.contains(open.as_str()) { // knife' \
   only_whole_lines_for_the_rows_addresses_count
# SR4 only the second field matched: a tab or extra blanks keep the line (L4)
sr "  awk -v k=\"\$K\" '{{for(i=1;i<=NF;i++) if(\$i==k) next; print}}' \"\$F\" > \"\$T\" || {{ rm -f \"\$T\"; exit 4; }}" \
   "  awk -v k=\"\$K\" '{{if(\$2==k) next; print}}' \"\$F\" > \"\$T\" || {{ rm -f \"\$T\"; exit 4; }} # knife" \
   the_removal_drops_the_key_whatever_the_spacing_in_both_files
# SR5 authorized_keys2 left alone (sshd reads it too)
sr 'for F in "$HOME/.ssh/authorized_keys" "$HOME/.ssh/authorized_keys2"; do' 'for F in "$HOME/.ssh/authorized_keys"; do # knife' \
   the_removal_drops_the_key_whatever_the_spacing_in_both_files
# SR6 a site row goes the owner-login path (no jump, refused after a lookup that asks nothing useful)
sw '    if site {' '    if site && false { // knife' \
   a_site_take_back_that_cannot_happen_asks_no_one
# SR7 a take-back with no partner key makes one (then asks for a key that was never handed out)
sm '    std::fs::symlink_metadata(&key).map_err(|_| "no_partner_key")?;' '    let _ = std::fs::symlink_metadata(&key); // knife' \
   a_site_take_back_that_cannot_happen_asks_no_one
# SR8 a run started while the owner was asked throws the ticket away (3e53b REVIEW-siterevoke L1)
sv '    if when == When::BeforeWindow && crate::host_exec::running_on(&target.id) > 0 {' \
   '    if (when == When::BeforeWindow || when == When::Approved) && crate::host_exec::running_on(&target.id) > 0 { // knife' \
   an_approved_site_take_back_removes_the_row_only_when_the_key_is_seen_shut
# SR9 a take-back that did not hold is taken as held: the row goes (the approved half, L3)
sv '        Err(why) => Err(Failed { why, steps }),' '        Err(_why) => Ok(Held { steps, account_said: Vec::new() }), // knife' \
   an_approved_site_take_back_removes_the_row_only_when_the_key_is_seen_shut
