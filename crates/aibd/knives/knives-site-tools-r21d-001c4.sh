#!/usr/bin/env bash
# aib-knives: os=unix   # site_seat_tools_real uses the seat-input harness (cfg(unix)); the lib test runs anywhere
# SR1–SR4 (12-11, r21d; 5b560 第 11 格): a 管理網站 seat's own token (issued by mode, host_only) reaches its site
# tools: the host seat gate hands a site seat to the site seat gate, the token stays on the narrow road (POST /act
# only), and the page's 再啟動 of a stopped site seat goes past the owner gate into the start. Each, broken, turns
# its own test red on its own reason.
# SR5 (afb95 r21d L1): a site seat now meets the site seat gate alone, so its list is knifed too.
# Not knifed, said as it is (afb95 SR6): site_seat_gate's "record unread ⇒ refused" arm. It cannot turn a test red:
# host_seat_gate runs first on every Seat act and reads the same record (store.seat_meta); a read that fails there is
# refused seat_record_unread before the site gate is reached, so "let it by" in the site gate's arm changes no answer;
# and no test can make the store fail (the same reason knives-c18-hostgate-c2f0b.sh gives for host_seat_gate's arm).
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kt() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail a_site_seats_own_token_reaches_its_site_tools_and_nothing_else \
  -- cargo test -p aibd --locked --test site_seat_tools_real a_site_seats_own_token_reaches_its_site_tools_and_nothing_else; }
# SR1 the fix taken out: a site seat's token is refused its site tools as a host seat's (red on site_tools_refused_as_host)
kt crates/aibd/src/host_exec.rs '            if site_acts_elsewhere(mode.as_deref()) {' '            if false && site_acts_elsewhere(mode.as_deref()) {'
# SR2 a host seat is let by to the site gate too (red on let_by)
python3 -I scripts/knife.py crates/aibd/src/host_exec.rs '    mode == Some(crate::site_seat::MODE)' '    mode == Some(crate::site_seat::MODE) || mode == Some("host")' \
  --expect-fail only_a_site_seat_goes_on_to_its_own_gate \
  -- cargo test -p aibd --locked --lib host_exec::tests::only_a_site_seat_goes_on_to_its_own_gate
# SR3 a site seat's token leaves the narrow road: it lists the seats (red on site_token_listed_seats)
kt crates/aibd/src/seat_token.rs '        self.issue_inner(seat_id, host_only_mode(mode))' '        self.issue_inner(seat_id, host_only_mode(mode) && mode != "site")'
# SR4 the page's 再啟動 of a site seat stops at the owner gate as no_mode (red on restart_refused_before_start)
kt crates/aibd/src/repos.rs '        Some(crate::site_seat::MODE) => PageOwner::Site,' '        Some(crate::site_seat::MODE) if false => PageOwner::Site,'
# SR5 the site seat gate lets every act by: a site seat's token sends to a seat (red on outside_act_let_by / outside_act_other_answer)
kt crates/aibd/src/site_seat.rs '        SITE_SEAT_ACTS.contains(&t)' '        true || SITE_SEAT_ACTS.contains(&t)'
