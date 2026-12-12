#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 2.6, 範本、乾跑、改圖留版本 (做法 r2; aeb5c r1/r2, 18992 r1): the shared dry run
# engine in crates/aib-core/src/graph.rs (RunMode, act_or_list, diff), the run modes and dry
# records of crates/aib-store/src/flow.rs and flow/dry.rs (dev-flow.sqlite version 20), the gate's
# dry branch in crates/aibd/src/dev_flow_custom.rs, the templates and what each version changed
# (dev_flow_rulebook.rs, dev_flow_api.rs) and the page's 改過的紀錄 (apps/web/dist/dev-flow.js,
# ws-static 15l). Each knife breaks one protection and must turn its own
# test red (scripts/knife.py: BITES only when the named test is among the failed); each still
# builds under RUSTFLAGS=-Dwarnings (what a mutant leaves unread is read with `let _ =`). The DDY
# number in a test's comment is the test's. Run from the repo root.
# Picked up by the crate-knives job (job rust, the default).
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function
kg() { python3 -I scripts/knife.py crates/aib-core/src/graph.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-core --locked --lib graph::tests::; }
kc() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_custom.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_custom::tests::; }
ks() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::tests::; }
kd() { python3 -I scripts/knife.py crates/aib-store/src/flow/dry.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::tests::; }
kt() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_rulebook::tests::; }
ka() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_api.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kp() { python3 -I scripts/knife.py apps/web/dist/dev-flow.js "$1" "$2" \
         --expect-fail the_page_is_checked_without_a_browser \
         -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }

# DDY1 (DDY-C1, §2) a dry run acts
kg '        RunMode::Dry => Did::WouldDo(would),' \
   '        RunMode::Dry => { let _ = would; Did::Done(act()) }' \
   a_dry_run_lists_and_a_real_one_acts
# DDY2 (DDY-C2, §3 knife) a change of the exits is not one
kg '            if was != Some(text) {' \
   '            if was != Some(text) && *name != "exits" {' \
   a_diff_names_added_moved_and_changed_by_their_parts
# DDY3 (DDY-C2, 18992 r1 N1) moved is read by place: a cell put in moves every one after it
kg '        if !kept.contains(&c.key) {' \
   '        let _ = &kept; if a.iter().position(|o| o.key == c.key) != b.iter().position(|o| o.key == c.key) {' \
   a_diff_names_added_moved_and_changed_by_their_parts
# DDY4 (DDY-1, r2 M1) a dry run's act is handed on to the gates after this one
kc '        Some(RunMode::Dry) => Ok(Gate::Dry(t)),' \
   '        Some(RunMode::Dry) => Ok(Gate::Through(t)),' \
   a_dry_run_keeps_the_act_and_hands_it_to_no_other_gate
# DDY5 (DDY-2, r2 L1) a run with no mode is taken as real
kc '        None => Ok(no(Why::ModeUnread, Some(item), Some(key))),' \
   '        None => { let _ = no(Why::ModeUnread, Some(item), Some(key)); Ok(Gate::Through(t)) }' \
   a_run_with_no_mode_is_refused_not_taken_as_real
# DDY6 (DDY-1, r2 M1) flow_tool_gate lets a dry act on
kc '        Gate::Dry(t) => Some(dry_response(t, act)),' \
   '        Gate::Dry(_) => { let _ = (act, dry_response); None }' \
   a_dry_run_keeps_the_act_and_hands_it_to_no_other_gate
# DDY7 (DDY-1, §2) a dry act is answered but not kept
kc '            if !keep_dry(&db, act, t) {' \
   '            if !{ let _ = (&db, act, t, keep_dry); true } {' \
   a_dry_run_keeps_the_act_and_hands_it_to_no_other_gate
# DDY8 (DDY-S2, r2 M1) a claim starts no run: its task has no mode
ks '                dry::run_starts_in(&tx, &row.item, dry::RunMode::Real, &row.at)?;' \
   '                let _ = (&row.item, dry::run_starts_in);' \
   a_claim_starts_its_run_real_once_and_the_mode_never_changes
# DDY9 (DDY-S1, r2 L1) the version step leaves the tasks started before it with no mode
ks '        tx.execute_batch(dry::RUN_MODES_BEFORE)?;' \
   '        let _ = dry::RUN_MODES_BEFORE;' \
   a_version_19_file_comes_to_the_dry_version_and_its_started_tasks_are_real
# DDY10 (DDY-S2, §2) a run started again takes the new mode
kd '                Some(m) => RunMode::parse(&m),' \
   '                Some(_) => Some(mode),' \
   a_claim_starts_its_run_real_once_and_the_mode_never_changes
# DDY11 (DDY-3, 2.6.1) 還原預設 reads one table, not the template's
kt '    template(rulebook).map(|t| t.cells)' \
   '    let _ = template; (rulebook == RULEBOOK_GENERAL).then_some(BUILTIN_GENERAL)' \
   every_template_checks_as_its_graph_and_restore_reads_it
# DDY12 (DDY-4, §3) a cell's todo is not compared
ka '        let parts = ["kind", "todo", "rules", "settings", "exits"]' \
   '        let parts = ["kind", "rules", "settings", "exits"]' \
   each_version_says_what_it_changed_by_part

# DDY19 (DDY-5, aeb5c 2.6 L4) a page's first version is compared with nothing
ka $'            before = now;\n            continue;' \
   $'            drop(now);\n            continue;' \
   the_changes_are_read_a_page_at_a_time
# DDY20 (DDY-5, aeb5c 2.6 L4) every version is read at each call
ka '    let from = (last - limit + 1).max(1);' \
   '    let from = (last - limit + 1).min(1);' \
   the_changes_are_read_a_page_at_a_time
# DDY18 (DDY-2b, 18992 r1 L1) a frozen table's line is another
ks $'    todo: &["ui.devflow.rule.review_person.todo1"],' \
   $'    todo: &["ui.devflow.rule.review_person.todo2"],' \
   the_built_in_tables_are_frozen

# ---- the page (ws-static 15l, 2.6.3) ----
# DDY13 (15l changes_not_read_with_the_rulebook) the changes are not read again with the rulebook
kp '      loadCh(); // 改過的紀錄跟著規章一起重讀(2.6.3)' \
   '      // not read'
# DDY14 (15l changes_old_cell_named_by_todays_kind) a cell deleted and added again as another kind
# is called by today's kind in the versions before
kp "c.change === 'added' || c.change === 'removed' || (Array" \
   "(Array"
# DDY15 (15l changes_redrawn_without_a_change, R15) the same answer is drawn again
kp '    if (sig === CH.drawn) return; // 一樣不動' \
   '    // drawn every time'
# DDY16 (15l changes_side_bad_not_said) a version that cannot be read is not said
kp '{ CH.sideBad = true; drawCh(); }' \
   '{ drawCh(); }'
# DDY17 (15l changes_code_shown, R23) the page's own code is shown as who changed it
kp "const chBy = (by) => W[by === 'aib' ?" \
   "const chBy = (by) => /^page:/.test(by) ? by : W[by === 'aib' ?"

# DDY21 (15l changes_older_dropped) the older versions read are dropped with each read
kp 'CH.list = got && old.length && old[old.length - 1].version === got[0].version - 1 ? old.concat(got) : got;' \
   'CH.list = got;'

# DDY0 the control: a change to a comment only must leave every flow test green (R18)
python3 -I - crates/aib-store/src/flow/dry.rs <<'PY'
import subprocess, sys
f = sys.argv[1]
old = "/// A dry record's id starts with this."
orig = open(f, encoding="utf-8").read()
if orig.count(old) != 1:
    print("KNIFE DDY0 control: pattern not found once; nothing changed"); sys.exit(2)
try:
    open(f, "w", encoding="utf-8").write(orig.replace(old, old + " (control)", 1))
    runs = [subprocess.run(["cargo", "test", "-p", "aib-store", "--locked", "--lib",
                            "flow::tests::"], capture_output=True, text=True)]
finally:
    open(f, "w", encoding="utf-8").write(orig)
out = "".join(p.stdout + p.stderr for p in runs)
ran = sum(1 for ln in out.splitlines()
          if ln.startswith("test flow::tests::") and ln.rstrip().endswith("ok"))
ok = all(p.returncode == 0 for p in runs) and ran >= 3
print(f"KNIFE DDY0 control: {'GREEN' if ok else 'RED'} rcs={[p.returncode for p in runs]} ran_ok={ran}")
sys.exit(0 if ok else 1)
PY
