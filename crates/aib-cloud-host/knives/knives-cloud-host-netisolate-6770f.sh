#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# NI1-NI13, NI15, NI16 (6770f 12-05, PLAN-net-isolate-r1-6770f-1205 on 3e53b PLAN-bridge-port-isolate-3e53b-1204): every guest's
# port on the sites' bridge is isolated and read back; the platform's ports are not, and one found isolated is a failure;
# a port that is no guest's is never touched; only the named bridge is read; a port whose flag is not said fails; the
# round's file is written only in a folder no one else writes; the bridge file is one name. Each knife must turn its own
# test red on the assertion. Run from the repo root.
set -eo pipefail
set -eu
ni() { python3 -I scripts/knife.py crates/aib-cloud-host/src/netisolate.rs "$1" "$2" \
         --expect-fail "netisolate::tests::$3" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "netisolate::tests::$3"; }
# NI1 the platform's port is isolated too (the entry loses every site)
ni '        (true, Some(false)) => Action::Platform,' \
   '        (true, Some(false)) => if platform.is_empty() { Action::Platform } else { Action::Set },' \
   sites_are_isolated_the_platform_is_not
# NI2 a port that is no guest's (the uplink) is set
ni '        return Action::Foreign;' \
   '        return if p.name.is_empty() { Action::Foreign } else { Action::Set };' \
   sites_are_isolated_the_platform_is_not
# NI3 a set is written down as done without the bridge saying so
ni '                    (Ok(_), Some(true)) => "set".to_owned(),' \
   '                    (Ok(_), Some(true) | Some(false)) => "set".to_owned(),' \
   a_set_not_read_back_and_a_platform_isolated_are_failures
# NI4 the platform's port found isolated is taken as well
ni '        (true, Some(true)) => Action::Fail("platform_isolated"),' \
   '        (true, Some(true)) => Action::Platform,' \
   a_set_not_read_back_and_a_platform_isolated_are_failures
# NI5 ports of another bridge are read as the sites'
ni '        if p.get("master").and_then(Value::as_str) != Some(bridge) {' \
   '        if false && p.get("master").and_then(Value::as_str) != Some(bridge) {' \
   only_the_bridge_s_ports_are_read_and_the_flag_must_be_said
# NI6 a port whose flag is not said is taken as isolated
ni '        (_, None) => Action::Fail("isolated_unread"),' \
   '        (_, None) => Action::Ok,' \
   only_the_bridge_s_ports_are_read_and_the_flag_must_be_said
# NI7 the round's file is written in a folder others can write
ni '        Ok(m) if m.file_type().is_dir() && m.uid() == uid && m.mode() & 0o022 == 0 => {}' \
   '        Ok(m) if m.file_type().is_dir() && m.uid() == uid => {}' \
   the_round_file_is_written_only_in_a_folder_no_one_else_writes
# NI8 the bridge file may name anything
ni "            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.');" \
   '            .all(|_| true);' \
   the_bridge_file_is_one_name_or_the_round_stops
# NI9 (3e53b PLAN r1 M1) a platform list without the entry isolates the entry too
ni '    if !platform.contains(&aib_cloud::site::EDGE_CT) {' \
   '    if false && !platform.contains(&aib_cloud::site::EDGE_CT) {' \
   a_set_not_read_back_and_a_platform_isolated_are_failures
# NI10 (f163c netisolate L1) a round that cannot start leaves the last round's file as it was
ni '    let book = write_round(dir, BOOK_NAME, &text, uid);' \
   '    let book = if well { write_round(dir, BOOK_NAME, &text, uid) } else { Ok(()) };' \
   a_round_that_cannot_start_is_written_down_red
# NI11 (second commit, the watch) a heartbeat older than a minute is taken as alive
ni '        Some(age) if age <= BEAT_STALE_S => format!("alive {age}s"),' \
   '        Some(age) if age <= BEAT_STALE_S * 1000 => format!("alive {age}s"),' \
   the_watch_is_alive_only_with_a_fresh_heartbeat
# NI12 a round without a live watch beside it is green
ni '    if !watch.starts_with("alive") {' \
   '    if false && !watch.starts_with("alive") {' \
   a_round_that_cannot_start_is_written_down_red
# NI13 another bridge's events start rounds
ni '            return w.next() == Some(bridge);' \
   '            return w.next().is_some_and(|b| !b.is_empty() || bridge.is_empty());' \
   only_the_bridge_s_link_events_start_a_round
# NI15 (3e53b PLAN r1 L2) events are not gathered: a storm is one round per event
ni '        Some(self.pending_since? + GATHER_MS)' \
   '        Some(self.pending_since? + GATHER_MS * 0)' \
   events_are_gathered_so_a_storm_is_five_rounds_a_second
# NI16 (3e53b 809597a096 N2) the watch prints every port of every round
ni '        .filter(|l| all || l.ends_with(" set") || l.contains(" fail "))' \
   '        .filter(|l| all || !l.is_empty())' \
   the_watch_prints_only_what_it_set_or_failed
