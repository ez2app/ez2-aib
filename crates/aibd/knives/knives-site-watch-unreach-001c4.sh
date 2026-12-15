#!/usr/bin/env bash
# aib-knives: os=unix   # WU2b runs the real ssh to a port nobody listens on
# WU1–WU10 (12-11, aeb5c / 5b560 after r21d 第 13 格: a bound site seat stopped as ez2_refused two
# minutes after its start, the host not shown to have said no). A card call's answer is a no only
# when the gate says gate_refused; nothing said (ssh did not reach it) or a bad exit without it is
# not known, ez2_unreachable; exit 0 with nothing said is a list with no site (r3, aeb5c M1); a running
# site seat is stopped on the host's no at once, and on not known only after UNREAD_SECS in a row, with
# the last round's code (r3: 5b560 time, aeb5c L1; WU6 / WU7 afb95 L1). Each, broken, turns its own
# test red on its reason.
# Not knifed, said as it is: the stop's log line carrying rc and lines (a log line; no test reads it).
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kl() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
  -- cargo test -p aibd --locked --lib "$4"; }
# WU1 lines and a bad exit, no gate_refused, read as the gate's no: the seat stopped (red on bad_exit_refused)
kl crates/aibd/src/ez2_host.rs '    if lines.iter().any(|l| l == "gate_refused") {' '    if lines.iter().any(|l| l == "gate_refused") || rc != Some(0) {' ez2_host::tests::only_the_gates_own_refusal_is_a_no
# WU2 nothing said and a bad exit (ssh rc 255, 0 lines) read as a list: the site not on it, the seat stopped (red on ssh_failure_refused)
kl crates/aibd/src/ez2_host.rs '    if rc != Some(0) {' '    if rc != Some(0) && !lines.is_empty() {' ez2_host::tests::only_the_gates_own_refusal_is_a_no
# WU2b the old reading through the real ssh to a port nobody listens on (red on unreached_host_read_as_refused)
kl crates/aibd/src/ez2_host.rs '    if lines.iter().any(|l| l == "gate_refused") {' '    if lines.iter().any(|l| l == "gate_refused") || lines.is_empty() {' ez2_host::tests::the_system_ssh_runs_in_the_childs_environment
# WU3 the gate's own no, its code not listed, read as not known: the seat goes on (red on refusal_unlisted_not_a_no)
kl crates/aibd/src/ez2_host.rs '        return Err(refused_code(lines));' '        return Err(refused_code(lines)).or(Err("ez2_unreachable"));' ez2_host::tests::only_the_gates_own_refusal_is_a_no
# WU4 one round without the host stops the seat (red on stopped_before_the_time)
kl crates/aibd/src/site_bind_watch.rs '    if now.saturating_sub(since) < UNREAD_SECS {' '    if now.saturating_sub(since) < UNREAD_SECS.min(1) {' site_bind_watch::tests::a_seat_is_stopped_only_after_minutes_without_the_host
# WU5 a round the host is read does not start the time again (red on count_not_started_again)
kl crates/aibd/src/site_bind_watch.rs '        Ok(Verdict::Unread(c)) => *c,' '        Ok(Verdict::Unread(c)) => *c, Ok(Verdict::Same) if !seat.is_empty() => "ez2_unreachable",' site_bind_watch::tests::a_seat_is_stopped_only_after_minutes_without_the_host
# WU6 not known never stops the seat (afb95 L1; red on unread_rounds_never_stop)
kl crates/aibd/src/site_bind_watch.rs '    if now.saturating_sub(since) < UNREAD_SECS {' '    if now.saturating_sub(since) < UNREAD_SECS || true {' site_bind_watch::tests::a_seat_is_stopped_only_after_minutes_without_the_host
# WU7 the host's no waits like not known (afb95 L1; red on no_waits)
kl crates/aibd/src/site_bind_watch.rs '    if let Some(c) = ends(got) {' '    if let Some(c) = ends(got).filter(|_| false) {' site_bind_watch::tests::a_seat_is_stopped_only_after_minutes_without_the_host
# WU8 exit 0 with nothing said read as not known: a card with no site waits fifteen minutes (aeb5c M1; red on empty_list_unreachable)
kl crates/aibd/src/ez2_host.rs '    if rc != Some(0) {' '    if lines.is_empty() || rc != Some(0) {' site_bind_watch::tests::an_empty_list_is_a_site_not_on_the_card
# WU9 the stop after the time always says ez2_unreachable, not the last round's code (aeb5c L1; red on last_code_lost)
kl crates/aibd/src/site_bind_watch.rs '    Some(code)' '    Some(code).and(Some("ez2_unreachable"))' site_bind_watch::tests::a_seat_is_stopped_only_after_minutes_without_the_host
# WU10 one time for all seats: another seat's first unread round counted from this one's (aeb5c r3 L1; red on counts_shared)
kl crates/aibd/src/site_bind_watch.rs '    let since = *missed.entry(seat.to_owned()).or_insert(now);' '    let since = *missed.entry(String::new()).or_insert(now);' site_bind_watch::tests::a_seat_is_stopped_only_after_minutes_without_the_host
