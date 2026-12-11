#!/usr/bin/env bash
# aib-knives: os=unix   # WU2b runs the real ssh to a port nobody listens on
# WU1–WU5 (12-11, aeb5c / 5b560 after r21d 第 13 格: a bound site seat stopped as ez2_refused two
# minutes after its start, the host not shown to have said no). A card call's answer is a no only
# when the gate says gate_refused; nothing said (ssh did not reach it) or a bad exit without it is
# not known, ez2_unreachable; a running site seat is stopped on the host's no at once, and on not
# known only after UNREAD_ROUNDS rounds in a row. Each, broken, turns its own test red on its reason.
# Not knifed, said as it is: the stop's log line carrying rc and lines (a log line; no test reads it).
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kl() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
  -- cargo test -p aibd --locked --lib "$4"; }
# WU1 lines and a bad exit, no gate_refused, read as the gate's no: the seat stopped (red on bad_exit_refused)
kl crates/aibd/src/ez2_host.rs '    if lines.iter().any(|l| l == "gate_refused") {' '    if lines.iter().any(|l| l == "gate_refused") || rc != Some(0) {' ez2_host::tests::only_the_gates_own_refusal_is_a_no
# WU2 nothing said (ssh rc 255, 0 lines) read as a list: the site not on it, the seat stopped (red on ssh_failure_refused)
kl crates/aibd/src/ez2_host.rs '    if lines.is_empty() || rc != Some(0) {' '    if !lines.is_empty() && rc != Some(0) {' ez2_host::tests::only_the_gates_own_refusal_is_a_no
# WU2b the old reading through the real ssh to a port nobody listens on (red on unreached_host_read_as_refused)
kl crates/aibd/src/ez2_host.rs '    if lines.iter().any(|l| l == "gate_refused") {' '    if lines.iter().any(|l| l == "gate_refused") || lines.is_empty() {' ez2_host::tests::the_system_ssh_runs_in_the_childs_environment
# WU3 the gate's own no, its code not listed, read as not known: the seat goes on (red on refusal_unlisted_not_a_no)
kl crates/aibd/src/ez2_host.rs '        return Err(refused_code(lines));' '        return Err(refused_code(lines)).or(Err("ez2_unreachable"));' ez2_host::tests::only_the_gates_own_refusal_is_a_no
# WU4 one round without the host stops the seat (red on stopped_on_one_unread)
kl crates/aibd/src/site_bind_watch.rs '    if *n < UNREAD_ROUNDS {' '    if *n < UNREAD_ROUNDS.min(1) {' site_bind_watch::tests::a_seat_is_stopped_only_after_rounds_without_the_host
# WU5 a round the host is read does not start the count again (red on same_stopped)
kl crates/aibd/src/site_bind_watch.rs '    if !matches!(got, Ok(Verdict::Unread(_))) {' '    if !matches!(got, Ok(Verdict::Unread(_))) && seat.is_empty() {' site_bind_watch::tests::a_seat_is_stopped_only_after_rounds_without_the_host
