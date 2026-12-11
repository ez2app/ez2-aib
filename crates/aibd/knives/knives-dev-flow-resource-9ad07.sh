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
# FRW2 (design RW2) the wait before 等你按 is 48 hours, not 24
kw 'pub const WAIT_MAX_MS: i64 = 24 * 3600 * 1000;' \
   'pub const WAIT_MAX_MS: i64 = 48 * 3600 * 1000;' \
   twenty_four_hours_on_the_wall_clock_turn_the_task_to_waiting_for_you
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

# FRWP1 the 等資源 row leaves out how much space is missing
kp "    return fill(asked ? W.p_you_short : W.p_res_short, { gb: gbText(r.short_gb) });" \
   "    return asked ? W.p_you : W.p_res;"

# FRW0 the control: a change to a comment only must leave every test these knives use green (R18)
python3 -I - crates/aibd/src/dev_flow_resource.rs <<'PY'
import subprocess, sys
f = sys.argv[1]
old = "/// Tenths of a GB as the number the page shows."
orig = open(f, encoding="utf-8").read()
if orig.count(old) != 1:
    print("KNIFE FRW0 control: pattern not found once; nothing changed"); sys.exit(2)
try:
    open(f, "w", encoding="utf-8").write(orig.replace(old, old + " (control)", 1))
    p = subprocess.run(["cargo", "test", "-p", "aibd", "--locked", "--lib", "dev_flow_"],
                       capture_output=True, text=True)
finally:
    open(f, "w", encoding="utf-8").write(orig)
out = p.stdout + p.stderr
ran = sum(1 for ln in out.splitlines() if ln.startswith("test dev_flow_resource::tests::") and ln.rstrip().endswith("ok"))
ok = p.returncode == 0 and ran >= 10
print(f"KNIFE FRW0 control: {'GREEN' if ok else 'RED'} rc={p.returncode} ran_ok={ran}")
sys.exit(0 if ok else 1)
PY
