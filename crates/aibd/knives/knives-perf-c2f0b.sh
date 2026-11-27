#!/usr/bin/env bash
# aib-knives: os=unix
# P2 / G1 perf-thermal (DESIGN-plugins-perf-clean-ebab8-1127 r1 §B; 3e53b PRE-READ-plugins-perf-clean
# r1 共通 + B): perf_apply lowers only sessions aibd runs now (the page's ids are only a choice
# among them), and new sessions are refused only while the plugin is switched on. Every knife keeps
# the code warning-free (RUSTFLAGS -D warnings).
set -uo pipefail
umask 022
cd "$(git rev-parse --show-toplevel)" || exit 2
fail=0
pp() { python3 -I scripts/knife.py crates/aibd/src/perf_page.rs "$1" "$2" --expect-fail "perf_page::tests::$3" \
        -- cargo test -p aibd --locked --lib "perf_page::tests::$3" || fail=1; }
tg() { python3 -I scripts/knife.py crates/aibd/src/thermal.rs "$1" "$2" --expect-fail "thermal::tests::$3" \
        -- cargo test -p aibd --locked --lib "thermal::tests::$3" || fail=1; }
# P2 every id the page sent is lowered, running or not
pp '    for id in chosen_ids {' '    for id in ids.iter().map(String::as_str).collect::<Vec<_>>() {' only_running_sessions_of_aibd_are_asked_for_and_lowered
# G1 new sessions are refused on a hot round with the plugin off (the dry run acts)
tg '        !(self.plugin_on.load(Ordering::SeqCst) && self.nogo_now.load(Ordering::SeqCst))' '        !(self.nogo_now.load(Ordering::SeqCst))' a_reap_is_only_recorded_and_names_the_newest_session
exit "$fail"
