#!/usr/bin/env bash
# aib-knives: os=any
# HN1–HN8, HY1–HY3 (18992 12-15; AIB plugin spec v1 r3 §8, 9ad07 12-15 ④): 「AIB 主機」's space
# limit. 5–500 GB, nothing else read; turning to auto_clean, or a change while it is on, needs the
# owner; a broken settings file says so; the settings are under aibd's state, not the plugins
# folder; aib-lease is told the limit it picks by (its own 15 GB for a warning), beside the hosts
# file, read in range only, and its low space is against that limit.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
L=crates/aibd/src/host_limits.rs
A=crates/aib-lease/src/hosts.rs
# the test names written out: the knife contract reads only $1..$9
n() { python3 -I scripts/knife.py crates/aibd/src/host_limits.rs "$1" "$2" \
  --expect-fail host_limits::tests::the_space_limit_is_read_in_range_and_auto_clean_needs_the_owner \
  -- cargo test -p aibd --locked --lib host_limits::tests::the_space_limit_is_read_in_range_and_auto_clean_needs_the_owner; }
y() { python3 -I scripts/knife.py crates/aib-lease/src/hosts.rs "$1" "$2" \
  --expect-fail hosts::tests::the_owners_space_limit_is_read_in_range_and_15_gb_otherwise \
  -- cargo test -p aib-lease --locked --lib hosts::tests::the_owners_space_limit_is_read_in_range_and_15_gb_otherwise; }
# HN1 auto_clean turned on without the owner (reason: auto_clean_without_owner)
n '    now.on_low == AUTO_CLEAN && was != now' '    now.on_low == AUTO_CLEAN && was != now && was.on_low == AUTO_CLEAN'
# HN2 the limit changed under auto_clean without the owner (reason: auto_clean_limit_without_owner)
n '    now.on_low == AUTO_CLEAN && was != now' '    now.on_low == AUTO_CLEAN && was.on_low != now.on_low'
# HN3 every on_low but warn picks by the limit: auto_clean changes what aib-lease picks
# (reason: clean_changed_pick; 9ad07 12-15: only no_compile leaves a machine out by the limit)
n '    let pick = if l.on_low == NO_COMPILE {' '    let pick = if l.on_low != WARN {'
# HN8 no_compile picks by 15 GB, not the owner's limit (reason: lease_limit)
n '    let pick = if l.on_low == NO_COMPILE {' '    let pick = if l.on_low == NO_COMPILE && false {'
# HN4 a limit out of range taken (reason: bad_set_read)
n '        Some(v) => Some(v.as_u64().filter(|n| (LOW_MIN..=LOW_MAX).contains(n))?),' '        Some(v) => Some(v.as_u64().filter(|n| (LOW_MIN..=LOW_MAX * 2).contains(n))?),'
# HN5 a word the act does not know read (reason: bad_set_read)
n '            "type" | "low_free_gb" | "on_low" | "ticket" | "idem_key"' '            "type" | "low_free_gb" | "on_low" | "ticket" | "idem_key" | "path"'
# HN6 a broken settings file not said (reason: broken_settings_silent)
n '            (l, false) => (l, Some("settings_not_read")),' '            (l, false) => (l, None),'
# HN7 the settings kept in the plugins folder (reason: settings_in_plugins_folder)
n '    home.join("state")' '    home.join("plugins")'
# HY1 a limit under 5 GB read (reason: bad_limit_read)
y '    (LIMIT_GB_MIN..=LIMIT_GB_MAX)' '    (LIMIT_GB_MIN - 1..=LIMIT_GB_MAX)'
# HY2 the limits file not beside the hosts file (reason: not_beside_hosts)
y '    config_path().with_file_name(LIMITS_FILE)' '    config_path().join(LIMITS_FILE)'
# HY3 low space against 15 GB whatever the limit
y '    v.disk_free_kb.is_some_and(|free| free < kb)' '    v.disk_free_kb.is_some_and(|free| free < kb.min(LOW_DISK_KB))'
