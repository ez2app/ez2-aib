#!/usr/bin/env bash
# aib-knives: job=cloud-knives
# EM1-EM3, EM5 (18992 12-10, customer ssh P4-a): a customer key's entry names its member (--member <id>), written by us
# from the roster, so the host's ssh-key commands know who asks; the entry sudoers check takes --member only as a
# code. Each knife, put in, must turn its test red. Run from the repo root.
set -eo pipefail
set -eu
ro() { python3 -I scripts/knife.py crates/aib-cloud/src/roster.rs "$1" "$2" --expect-fail "roster::tests::$3" \
         -- cargo test -p aib-cloud --locked --lib "roster::tests::$3"; }
ve() { python3 -I scripts/knife.py crates/aib-cloud/src/verify.rs "$1" "$2" --expect-fail "verify::tests::$3" \
         -- cargo test -p aib-cloud --locked --lib "verify::tests::$3"; }
# EM1 the entry names some other member
ro '    let who = &m.identity_id;' \
   '    let who = &m.identity_id.replace(&m.identity_id, "m-00"); // knife' \
   one_roster_writes_both_kinds_of_lines
# EM2 a sudoers rule takes any word as its member
ve '        ["--tenant", t, "--roles", r, "--member", m] => valid_code(t) && list(r) && valid_code(m),' \
   '        ["--tenant", t, "--roles", r, "--member", m] => valid_code(t) && list(r) && (valid_code(m) || true), // knife' \
   h14_the_entry_sudoers_file_is_the_generated_one
# EM3 a sudoers rule with sites takes any word as its member
ve '            valid_code(t) && list(s) && list(r) && valid_code(m)' \
   '            valid_code(t) && list(s) && list(r) && (valid_code(m) || true) // knife' \
   h14_the_entry_sudoers_file_is_the_generated_one
# EM5 the sudoers file drops the rule of an entry line written before --member (aeb5c L2 on #1010)
ro '                    sudoers_escape(&entry_args_before(&r.tenant_id, m))' \
   '                    sudoers_escape(&entry_args(&r.tenant_id, m)) // knife' \
   the_sudoers_file_names_each_forced_command_and_nothing_wider
