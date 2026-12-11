#!/usr/bin/env bash
# aib-knives: os=unix   # WU1b runs the real ssh to a port nobody listens on
# WU1–WU4 (12-11, aeb5c / 5b560 after r21d 第 13 格: a bound site seat stopped as ez2_refused two
# minutes after its start, the host not shown to have said no). A card call's answer is a no only
# when the gate says gate_refused; nothing said (ssh did not reach it) or a bad exit without it is
# not known, ez2_unreachable; a running site seat is stopped on the host's no at once, and on not
# known only after UNREAD_ROUNDS rounds in a row. Each, broken, turns its own test red on its reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kl() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
  -- cargo test -p aibd --locked --lib "$4"; }
# WU1 the old reading: any exit that is not 0 is the gate's no (red on ssh_failure_refused)
kl crates/aibd/src/ez2_host.rs '    if lines.iter().any(|l| l == "gate_refused") {' '    if lines.iter().any(|l| l == "gate_refused") || rc != Some(0) {' ez2_host::tests::only_the_gates_own_refusal_is_a_no
# WU1b the same, through the real ssh to a port nobody listens on (red on unreached_host_read_as_refused)
kl crates/aibd/src/ez2_host.rs '    if lines.iter().any(|l| l == "gate_refused") {' '    if lines.iter().any(|l| l == "gate_refused") || rc != Some(0) {' ez2_host::tests::a_site_is_bound_only_as_its_cards_list_names_it
# WU2 the gate's own no is read as not known: a site seat whose right was taken goes on (red on refusal_not_a_no)
kl crates/aibd/src/ez2_host.rs '        return Err(refused_code(lines));' '        return Err(refused_code(lines)).or(Err("ez2_unreachable"));' ez2_host::tests::only_the_gates_own_refusal_is_a_no
# WU3 one round without the host stops the seat (red on stopped_on_one_unread)
kl crates/aibd/src/site_bind_watch.rs '    if *n < UNREAD_ROUNDS {' '    if *n < UNREAD_ROUNDS.min(1) {' site_bind_watch::tests::a_seat_is_stopped_only_after_rounds_without_the_host
# WU4 a round the host is read does not start the count again (red on same_stopped)
kl crates/aibd/src/site_bind_watch.rs '    if !matches!(got, Ok(Verdict::Unread(_))) {' '    if !matches!(got, Ok(Verdict::Unread(_))) && seat.is_empty() {' site_bind_watch::tests::a_seat_is_stopped_only_after_rounds_without_the_host
