#!/usr/bin/env bash
# aib-knives: os=unix
# EO1–EO8 (endone.rs; 18992 12-18; DESIGN-r46-ghost-end-18992-1218 §3, afb95 REVIEW-r46-ghost-end
# M1 M2 L1): one program a seat left is ended only when it is the agreed one, of this account, not
# in a person's open terminal, and never pid 0 / 1 / aibd. may_end and end_on are plain Rust with a
# fake hold. Each rule, broken, turns its own test red; every knife keeps the code warning-free
# (RUSTFLAGS has -D warnings in CI). Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
eo() { python3 -I scripts/knife.py crates/aib-sys/src/endone.rs "$1" "$2" --expect-fail "endone::tests::$3" \
        -- cargo test -p aib-sys --locked --lib "endone::tests::$3"; }
# EO1 (L1) a pid reused with a later start is ended
eo '    if seen.start != want.start || seen.exe != want.exe {' '    if seen.start < want.start || seen.exe != want.exe {' \
   a_reused_pid_is_not_ended
# EO2 another program in the same folder at the same pid and start is ended
eo '    if seen.start != want.start || seen.exe != want.exe {' '    if seen.start != want.start || seen.exe.parent() != want.exe.parent() {' \
   another_program_at_the_same_pid_and_start_is_not_ended
# EO3 (M1) another account's program is ended
eo '    if me.is_empty() || seen.owner != me {' '    if me.is_empty() || seen.owner.is_empty() {' \
   another_accounts_process_is_not_ended
# EO4 (§4.1) a program in an open terminal is ended
eo '    if seen.tty_open == Some(true) {' '    if seen.tty_open == Some(false) && seen.tty_open.is_none() {' \
   a_program_in_an_open_terminal_is_not_ended
# EO5 pid 0 / 1 (a group, init) is signalled
eo '    if want.pid <= 1 || want.pid == my_pid || seen.pid != want.pid {' '    if want.pid == my_pid && seen.pid != want.pid {' \
   pid_0_1_and_this_process_are_never_ended
# EO6 (M2) no pidfd is not reported as unsupported
eo '        SysError::Unsupported => Ended::Unsupported,' '        SysError::Unsupported => Ended::Failed,' \
   no_hold_sends_nothing
# EO7 a setuid program (mixed ids) counts as this account's
eo '        Some((first, rest)) if rest.iter().all(|i| i == first) =>' '        Some((first, rest)) if rest.iter().any(|i| i == first) =>' \
   an_owner_is_one_uid_or_mixed
# EO8 Linux stat fields counted from the name's first `)`
eo "    let rest = &stat[stat.rfind(')')? + 1..];" "    let rest = &stat[stat.find(')')? + 1..];" \
   linux_stat_fields_are_counted_after_the_name
