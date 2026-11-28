#!/usr/bin/env bash
# aib-knives: os=unix
# HS1–HS4 (ebab8; 3e53b REVIEW-hosts-ssh-path L1 11-29 00:00; GET /api/v1/hosts): the ssh to a test machine is the system's own by
# absolute path, never looked up on PATH; with none, the machine is offline saying so; the local probe
# is /bin/sh; a probe child gets only the environment it needs.
# Each rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
hs() { python3 -I scripts/knife.py crates/aibd/src/hosts.rs "$1" "$2" --expect-fail "hosts::tests::$3" \
  -- cargo test -p aibd --locked --lib "hosts::tests::$3"; }
# HS1 the ssh is found on PATH by name
hs '    let mut c = Command::new(ssh);' '    let mut c = Command::new("ssh"); let _ = ssh; // knife' the_ssh_is_the_systems_own_by_its_path_never_looked_up
# HS2 no system ssh is not said (reads as a timeout)
hs '        v.why = Some(NO_SYSTEM_SSH.into());' '        v.why = Some(NO_ANSWER.into()); // knife' with_no_system_ssh_a_machine_is_offline_saying_so
# HS3 a probe child gets all of aibd's environment
hs '    c.env_clear();' '    c.env_remove("AIBD_KNIFE"); // knife' a_probe_child_gets_only_the_environment_it_needs
# HS4 the local probe's sh is found on PATH by name
hs '        let mut c = Command::new("/bin/sh");' '        let mut c = Command::new("sh"); // knife' the_ssh_is_the_systems_own_by_its_path_never_looked_up
echo "KNIVES-OK hostssh 4"
