#!/usr/bin/env bash
# aib-knives: os=any
# Host capacity: handed-out lines and real-use brakes (6770f 12-05, PLAN-tier2 2c r3). Each knife
# takes one line away and must turn its own test red on the assertion. Run from the repo root.
set -eu
hc() { python3 -I scripts/knife.py crates/aib-cloud/src/hostcap.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-cloud --locked --lib "$3"; }
# HC1 the platform reserve is sold too
hc '    let mem_base = total.checked_sub(p.reserve_mem_bytes).filter(|b| *b > 0);' \
   '    let mem_base = Some(total);' \
   the_reserve_is_taken_off_before_the_ratio
# HC2 a line's exact value is refused
hc '    (u128::from(handed) + u128::from(ask)) * 1000 <= u128::from(base) * u128::from(ratio_milli)' \
   '    (u128::from(handed) + u128::from(ask)) * 1000 < u128::from(base) * u128::from(ratio_milli)' \
   each_handed_line_holds_at_exactly_its_value_and_stops_one_past
# HC3 the disk line ignores its ratio
hc '    if !within(disk, ask.disk_bytes, pool, p.disk_ratio_milli) {' \
   '    if !within(disk, ask.disk_bytes, pool, 1000) {' \
   each_handed_line_holds_at_exactly_its_value_and_stops_one_past
# HC4 memory in use does not brake
hc '    if u128::from(total - avail) * 100 >= u128::from(total) * u128::from(p.mem_used_stop_pct) {' \
   '    if false && u128::from(total - avail) * 100 >= u128::from(total) * u128::from(p.mem_used_stop_pct) {' \
   real_use_brakes_whatever_is_handed_out
# HC5 the pool's metadata fill is not looked at
hc '    if data >= pool_stop || meta >= pool_stop {' \
   '    if data >= pool_stop || (false && meta >= pool_stop) {' \
   real_use_brakes_whatever_is_handed_out
# HC6 pressure not read passes once it has a line
hc '        if h.psi_mem_some60_centi.ok_or(Stop::Unread)? >= stop {' \
   '        if h.psi_mem_some60_centi.unwrap_or(0) >= stop {' \
   pressure_is_judged_only_once_it_has_a_line
# HC7 a zero ratio is taken as a policy
hc '    if p.mem_ratio_milli == 0' \
   '    if (false && p.mem_ratio_milli == 0)' \
   a_policy_that_cannot_hold_refuses_and_huge_numbers_do_not_wrap
# HC8 (L3) cpulimit 0, which is no limit, is summed as nothing
hc '    let v = limit.filter(|l| *l > 0).or(cores).unwrap_or(host_milli);' \
   '    let v = limit.or(cores).unwrap_or(host_milli).max(1);' \
   each_ct_counts_at_its_worst_when_its_conf_is_unsure
# HC9 (L3) a CT with no memory line is summed as nothing
hc '        None => Some(PVE_DEFAULT_MEM_MIB * 1024 * 1024),' \
   '        None => Some(0),' \
   each_ct_counts_at_its_worst_when_its_conf_is_unsure
# HC10 (L2) a pressure line not set yet still refuses when the pressure was not read
hc '    if let Some(stop) = p.psi_mem_some60_stop_centi {' \
   '    if let Some(stop) = p.psi_mem_some60_stop_centi.or(Some(u32::MAX)) {' \
   pressure_is_judged_only_once_it_has_a_line
# HC11 a stop percent of 0 is taken as a policy (every site refused as a full pool)
hc '        || p.pool_stop_pct == 0' \
   '        || (false && p.pool_stop_pct == 0)' \
   a_policy_that_cannot_hold_refuses_and_huge_numbers_do_not_wrap
