#!/usr/bin/env bash
# aib-knives: os=unix
# NH1–NH4 (18992 12-16; 9ad07 推送規矩 r2, R33): every seat starts with its git refusing ssh
# (GIT_CONFIG_COUNT / KEY / VALUE protocol.ssh.allow=never, command scope), also when a
# .gitconfig rewrites an https URL to ssh and the folder's own .git/config allows ssh; a work
# seat keeps refusing every transport.
# os=unix: the test runs the real git (Windows not_yet_windows_verified).
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
K=crates/aibd/src/seats.rs
# the test name written out: the knife contract reads only $1..$9
ns_() { python3 -I scripts/knife.py crates/aibd/src/seats.rs "$1" "$2" \
  --expect-fail seats::tests::every_seat_s_git_refuses_ssh \
  -- cargo test -p aibd --locked --lib seats::tests::every_seat_s_git_refuses_ssh; }
# NH1 the seat's start without the three (reason: seat_env_without_no_ssh)
ns_ '        .extend(seat_git_env(aib_seatopen::in_folder(mode), &hooks));' '        .extend(seat_git_env(aib_seatopen::in_folder(mode), &hooks).into_iter().filter(|_| false));'
# NH2 a seat that is not a work seat: ssh allowed (reason: seat_env_without_no_ssh false / ssh_taken false)
ns_ '        ("GIT_CONFIG_VALUE_0", "never"),' '        ("GIT_CONFIG_VALUE_0", "always"),'
# NH3 a work seat: only protocol.allow, lost to the folder's own .git/config (reason: seat_env_without_no_ssh true)
ns_ '        ("GIT_CONFIG_KEY_3", "protocol.ssh.allow".to_owned()),' '        ("GIT_CONFIG_KEY_3", "protocol.file.allow".to_owned()),'
# NH4 the count leaves the key out (reason: seat_env_without_no_ssh false)
ns_ '        ("GIT_CONFIG_COUNT", "1"),' '        ("GIT_CONFIG_COUNT", "0"),'
