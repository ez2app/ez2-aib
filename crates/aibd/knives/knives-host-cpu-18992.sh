#!/usr/bin/env bash
# aib-knives: os=any
# QC1–QC8 (18992 12-15; 9ad07: the r40 bar's CPU cell never showed, GET /api/v1/host said only
# cpus): host says cpu {used_pct, top} read between two asks (no wait in a request), the busiest
# five as shares of the whole machine.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
K=crates/aibd/src/workspace.rs
# the test names written out: the knife contract reads only $1..$9
k() { python3 -I scripts/knife.py crates/aibd/src/workspace.rs "$1" "$2" \
  --expect-fail workspace::tests::the_cpu_use_is_read_between_two_asks_and_the_busiest_are_listed \
  -- cargo test -p aibd --locked --lib workspace::tests::the_cpu_use_is_read_between_two_asks_and_the_busiest_are_listed; }
# QC1 the first read guesses a use (reason: first_read_guessed)
k $'        r.last = None;\n        return None;\n    };' $'        r.last = None;\n        return Some(CpuNow { used_pct: 0.0, top: Vec::new() });\n    };'
# QC2 a use averaged over long ago said as now (reason: stale_use_said)
k '    gap >= sysinfo::MINIMUM_CPU_UPDATE_INTERVAL && gap <= CPU_STALE' '    gap >= sysinfo::MINIMUM_CPU_UPDATE_INTERVAL && gap <= CPU_STALE || gap > CPU_STALE'
# QC3 a read with no gap gives a use (reason: no_gap_read)
k '    gap >= sysinfo::MINIMUM_CPU_UPDATE_INTERVAL && gap <= CPU_STALE' '    gap >= std::time::Duration::ZERO && gap <= CPU_STALE && sysinfo::MINIMUM_CPU_UPDATE_INTERVAL > std::time::Duration::ZERO'
# QC4 the last answer not kept (reason: kept_not_given)
k '        if now.saturating_duration_since(*t) < CPU_KEEP {' '        if now.saturating_duration_since(*t) < CPU_KEEP && v.used_pct < 0.0 {'
# QC5 a process's % of one core said as the machine's (reason: busiest_wrong)
k '            pct: pct_said(f64::from(one_core) / cores),' '            pct: pct_said(f64::from(one_core) / cores * cores),'
# QC6 the lowest first (reason: busiest_wrong)
k '    all.sort_by(|a, b| b.pct.total_cmp(&a.pct).then(a.pid.cmp(&b.pid)));' '    all.sort_by(|a, b| a.pct.total_cmp(&b.pct).then(a.pid.cmp(&b.pid)));'
# QC7 more than five listed (reason: busiest_wrong)
k '    all.truncate(n);' '    all.truncate(n + 1);'
# QC8 a percentage over 100 kept (reason: pct_over_100)
k '        (x.clamp(0.0, 100.0) * 10.0).round() / 10.0' '        (x.clamp(0.0, 1000.0) * 10.0).round() / 10.0'
