#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 1.1b part 2a (FLOW 1.1 做法 r2 第 4 節, 第 7 節 tests 7 and 10): time spans that
# leave no gaps, crates/aibd/src/dev_flow_time.rs. Each knife breaks one protection and must turn
# its own test red (scripts/knife.py: BITES only when the named test is among the failed); each
# still builds under RUSTFLAGS=-Dwarnings. Run from the repo root. Picked up by the crate-knives
# job (job rust, the default), as knives-dev-flow-9ad07.sh.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function
ck() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_time.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_time::tests::; }

# DT1 a sleep is not seen: ten minutes between two ticks stay one work span
ck '                (Some(m), Some(b)) if b.saturating_sub(m.last) > SLEEP_GAP_MS => {' \
   '                (Some(m), Some(b)) if b.saturating_sub(m.last) > SLEEP_GAP_MS * 1000 => {' \
   a_stop_the_plugin_off_sleep_and_a_moved_clock_leave_no_gap
# DT2 a restart joins work to work: no wait span while the AI is not back yet
ck '                        open.push(self.new_span(&at, SpanKind::Wait, &now.at, None)?);' \
   '                        open.push(self.new_span(&at, SpanKind::Work, &now.at, None)?); // knife' \
   a_stop_the_plugin_off_sleep_and_a_moved_clock_leave_no_gap
# DT3 a length reckoned from the wall clock is not marked estimated
ck '        (wall_between(&row.start_at, now.ms), true)' \
   '        (wall_between(&row.start_at, now.ms), false) // knife' \
   no_ticket_until_the_interruption_is_joined
# DT4 a clock moved back gives a length below 0
ck '    parse_utc_ms(from).map_or(0, |f| to_ms.saturating_sub(f)).max(0)' \
   '    parse_utc_ms(from).map_or(0, |f| to_ms.saturating_sub(f)) // knife' \
   a_clock_moved_back_across_a_restart_is_zero_and_estimated
# DT5 lengths inside one aibd run come from the wall clock, not the boot clock
ck '            if let Some(d) = b.checked_sub(m.start) {' \
   '            if let Some(d) = b.checked_sub(m.start).filter(|_| false) {' \
   a_stop_the_plugin_off_sleep_and_a_moved_clock_leave_no_gap
# DT6 the plugin switched off is not an interruption
ck '            (!on).then_some(SpanKind::Interrupted)' \
   '            (!on).then_some(SpanKind::Wait) // knife' \
   a_stop_the_plugin_off_sleep_and_a_moved_clock_leave_no_gap
# DT7 a ticket is taken while an interruption still runs
ck '        Ok(!open.iter().any(|r| is(r, SpanKind::Interrupted)))' \
   '        Ok(!open.iter().any(|r| is(r, SpanKind::Unknown))) // knife' \
   no_ticket_until_the_interruption_is_joined
# DT8 a ticket is taken before the start's joining
ck '        if !self.started.load(Ordering::SeqCst) {' \
   '        if false && !self.started.load(Ordering::SeqCst) {' \
   no_ticket_until_the_interruption_is_joined
# DT9 a wait span is ticked as if worked
ck '            if !is(&row, SpanKind::Work) {' \
   '            if is(&row, SpanKind::Unknown) { // knife' \
   a_tick_writes_last_alive_of_work_spans_only
# DT10 (test 10) a work span opened does not start dev_flow.alive (a knife that starts it for a
# wait span too would race the thread's own stop, so this one is the deterministic side)
ck '        if w == SpanWrite::Done && kind == SpanKind::Work {' \
   '        if w == SpanWrite::Done && kind == SpanKind::Unknown {' \
   the_alive_timer_runs_only_while_a_work_span_is_open
# DT11 a span that began before this aibd is measured on this aibd's boot clock
ck '            .filter(|s| s.ended.is_none() && s.start_at == now.at)' \
   '            .filter(|s| s.ended.is_none()) // knife' \
   no_ticket_until_the_interruption_is_joined

# DT0 the control: a change to a comment only must leave every dev_flow_time test green (R18)
python3 -I - crates/aibd/src/dev_flow_time.rs <<'PY'
import subprocess, sys
f = sys.argv[1]
old = "/// Is `r` a span of kind `k`?"
orig = open(f, encoding="utf-8").read()
if orig.count(old) != 1:
    print("KNIFE DT0 control: pattern not found once; nothing changed"); sys.exit(2)
try:
    open(f, "w", encoding="utf-8").write(orig.replace(old, old + " (control)", 1))
    p = subprocess.run(["cargo", "test", "-p", "aibd", "--locked", "--lib", "dev_flow_time::tests::"],
                       capture_output=True, text=True)
finally:
    open(f, "w", encoding="utf-8").write(orig)
out = p.stdout + p.stderr
ran = sum(1 for ln in out.splitlines() if ln.startswith("test dev_flow_time::tests::") and ln.rstrip().endswith("ok"))
ok = p.returncode == 0 and ran >= 6
print(f"KNIFE DT0 control: {'GREEN' if ok else 'RED'} rc={p.returncode} ran_ok={ran}")
sys.exit(0 if ok else 1)
PY
