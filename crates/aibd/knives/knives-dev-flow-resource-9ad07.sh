#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 3.4.0 等資源, waiting for disk space (FLOW 甲段其餘 做法 r2 §C; 18992 r1 核過 with L1 and
# N1, aeb5c r1 with L1, N1, N2): crates/aibd/src/dev_flow_resource.rs (the hold, the looks, the
# dev_flow.resource_wait thread, the restart), the claim's need in crates/aibd/src/dev_flow_api.rs,
# the marks in crates/aib-store/src/flow.rs and the page's 等資源 row in apps/web/dist/dev-flow.js.
# The design's RW1-RW5 are FRW1-FRW5 here (RW1 and RW2 are knife names knives-51-restart-why.sh has).
# Each knife breaks one rule and must turn its own test red (scripts/knife.py: BITES only when the
# named test is among the failed); each still builds under RUSTFLAGS=-Dwarnings. Run from the repo
# root. Picked up by the crate-knives job (job rust, the default), as knives-dev-flow-resume-9ad07.sh.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function; one function a file
kw() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_resource.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_resource::tests::; }
ka() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_api.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
ks() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::tests::; }
kp() { python3 -I scripts/knife.py apps/web/dist/dev-flow.js "$1" "$2" \
         --expect-fail the_page_is_checked_without_a_browser \
         -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }

# FRW1 (design RW1) the operation is never let go: active() stays up after the last task left
kw '            drop(op);' \
   '            std::mem::forget(op);' \
   the_timer_is_there_only_while_a_task_waits
# FRW2 (design RW2; 18992 r1 ① 30 minutes) the wait before 等你按 is an hour, not 30 minutes
kw 'pub const WAIT_MAX_MS: i64 = 30 * 60 * 1000;' \
   'pub const WAIT_MAX_MS: i64 = 60 * 60 * 1000;' \
   thirty_minutes_on_the_wall_clock_turn_the_task_to_waiting_for_you
# FRW3 (design RW3) a wake that finds the space still short writes a span all the same
kw '        Ok(Looked::Short(room))' \
   '        Ok(self.keeper.open(&span_at(&step_of(m)), SpanKind::WaitResource).map(|_| Looked::Short(room))?)' \
   a_wake_still_short_writes_nothing
# FRW4 (design RW4) aibd started again does not read the waiting tasks from the file
kw '        let read_again = (self.on)();' \
   '        let read_again = false;' \
   a_restart_reads_the_waiting_tasks_from_the_file
# FRW5 (design RW5, aeb5c L1) after one task turns to 等你按 no operation is begun again: the other is not watched
kw '            let Some((d, s)) = self.look() else {' \
   '            let Some((d, s)) = self.look().filter(|_| ended) else {' \
   after_one_task_turns_to_you_the_other_is_still_watched
# FRW6 (aeb5c N2) 差 N GB rounded down: a task still waiting reads 差 0 GB
kw '    short.div_ceil(TENTH_GB).max(1)' \
   '    short / TENTH_GB' \
   short_is_rounded_up_to_a_tenth_and_never_zero
# FRW7 (aeb5c N1) the plugin on again begins the timer but leaves the task's time interrupted
kw '            self.at_start();' \
   '            self.kick();' \
   the_plugin_off_ends_the_timer_and_on_begins_it_again
# FRW8 (R25) free space that cannot be read counts as enough
kw '        self.free.is_some_and(|f| f >= self.need)' \
   '        self.free.is_none_or(|f| f >= self.need)' \
   too_little_space_holds_the_task_and_room_again_lets_it_go_on
# FRW9 room again lets the task go but the held step does not go on through the step move
kw '        self.mover().move_on(&step);' \
   '        drop(self.mover());' \
   a_wake_reads_the_space_and_takes_the_resume_path_only
# FRW10 a claim's need_gb is taken and not kept
ka '        (Some(gb), TicketKind::Claim) => Some(need_of_gb(gb)?),' \
   '        (Some(gb), TicketKind::Claim) => need_of_gb(gb).ok().and(None),' \
   a_claim_keeps_its_need_and_the_recheck_is_the_pages
# FRW11 a mark is written over a change another write made first (the stale check gone)
ks '            if last != after {' \
   '            if last.is_some() && after.is_none() {' \
   the_last_mark_is_the_state_and_a_stale_one_is_refused

# FRW12 (C3, test 2; 甲段其餘 完成單 r1: no knife) room again lets the task go on but its wait for
# space is never ended: the wait is not in its time
kw '            self.keeper.end(&step.who, None)?;' \
   '            let _ = &step.who;' \
   a_wake_with_room_again_moves_the_task_on
# FRW13 (C5, 18992 L1 b) the timer's tick reads the wall clock no more: only the operation's own
# end on the monotonic clock looks, so a Mac asleep 30 min is not asked (anchor and replacement are
# two lines each, $'…': verified by hand, as SF4 / SF11)
kw $'            self.wake();\n            match self.look() {' \
   $'            let _ = &self.on;\n            match self.look() {' \
   thirty_minutes_on_the_wall_clock_turn_the_task_to_waiting_for_you
# FRW14 (C1) 再看一次 answers without what the look saw (how much is free, how much is short)
python3 -I scripts/knife.py crates/aibd/src/dev_flow_api.rs \
   '    let v = looked.json(&b.item);' \
   '    let v = looked.json(&b.item); let v = json!({ "looked": v["looked"].clone() });' \
   --expect-fail the_recheck_act_looks_once_and_says_what_it_saw \
   -- cargo test -p aibd --locked --lib dev_flow_resource::tests::
# FRW15 (C12, 18992 N1) dev_flow.resource_wait is not in the timers' registry: docs/perf/timers.md
# no longer matches it
python3 -I scripts/knife.py crates/aibd/src/timers.rs \
   '    &DEV_FLOW_RESOURCE_WAIT,' \
   '    // knife: dev_flow.resource_wait left out of ALL' \
   --expect-fail timers_doc_matches_the_registry \
   -- cargo test -p aibd --locked --lib timers::tests::
# FRW16 (C14, afb95 CD L1) a need under 0.1 GB, down to 0 bytes, is taken
kw '    (bytes >= as_i64(TENTH_GB)).then_some(bytes)' \
   '    (bytes >= as_i64(0 * TENTH_GB)).then_some(bytes)' \
   short_is_rounded_up_to_a_tenth_and_never_zero
# FRW17 (C14, afb95 CD L1) the same, as a claim sends it: need_gb 1e-10 (0 bytes, enough for ever)
# is kept, not 400 need_gb
python3 -I scripts/knife.py crates/aibd/src/dev_flow_resource.rs \
   '    (bytes >= as_i64(TENTH_GB)).then_some(bytes)' \
   '    (bytes >= as_i64(0 * TENTH_GB)).then_some(bytes)' \
   --expect-fail a_claim_keeps_its_need_and_the_recheck_is_the_pages \
   -- cargo test -p aibd --locked --lib dev_flow_api::tests::

# FRWP1 the 等資源 row leaves out how much space is missing
kp "    return fill(asked ? W.p_you_short : W.p_res_short, { gb: gbText(r.short_gb) });" \
   "    return asked ? W.p_you : W.p_res;"

# FRW0 the control: a change to a comment only must leave every test these knives use green (R18):
# dev_flow_resource's and dev_flow_api's (the dev_flow_ run) and the timers' registry test (FRW15)
python3 -I - crates/aibd/src/dev_flow_resource.rs crates/aibd/src/timers.rs <<'PY'
import subprocess, sys
res, timers = sys.argv[1], sys.argv[2]
marks = [(res, "/// Tenths of a GB as the number the page shows."),
         (timers, "/// AI Dev Flow (甲段其餘 做法 r2 §C, 3.4.0 等資源): the tasks waiting for disk space")]
origs = {}
for f, old in marks:
    origs[f] = open(f, encoding="utf-8").read()
    if origs[f].count(old) != 1:
        print("KNIFE FRW0 control: pattern not found once; nothing changed"); sys.exit(2)
runs = [(["cargo", "test", "-p", "aibd", "--locked", "--lib", "dev_flow_"],
         ["test dev_flow_resource::tests::", "test dev_flow_api::tests::"], [10, 57]),
        (["cargo", "test", "-p", "aibd", "--locked", "--lib", "timers::tests::"],
         ["test timers::tests::"], [4])]
ok = True
try:
    for f, old in marks:
        open(f, "w", encoding="utf-8").write(origs[f].replace(old, old + " (control)", 1))
    for cmd, prefixes, leasts in runs:
        p = subprocess.run(cmd, capture_output=True, text=True)
        out = p.stdout + p.stderr
        for prefix, least in zip(prefixes, leasts):
            ran = sum(1 for ln in out.splitlines() if ln.startswith(prefix) and ln.rstrip().endswith("ok"))
            good = p.returncode == 0 and ran >= least
            print(f"KNIFE FRW0 control {prefix.split()[1]}: {'GREEN' if good else 'RED'} rc={p.returncode} ran_ok={ran}")
            ok = ok and good
finally:
    for f, _ in marks:
        open(f, "w", encoding="utf-8").write(origs[f])
sys.exit(0 if ok else 1)
PY
