#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 1.1 part 1 (FLOW 1.1 做法 r2; 18992 r1/r2, aeb5c r1): aibd's half of the plugin's
# database, crates/aibd/src/dev_flow.rs. Each knife breaks one protection and must turn its own
# test red (scripts/knife.py: BITES only when the named test is among the failed). Run from the
# repo root. Picked up by the crate-knives job (job rust, the default), as knives-flowrec-9ad07.sh.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function
ck() { python3 -I scripts/knife.py crates/aibd/src/dev_flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow::tests::; }

# DF1 the plugin switched off still reads and creates
ck '    if !on {' \
   '    if false && !on {' \
   the_plugin_switched_off_answers_409_plugin_off
# DF2 the reason the file did not open is dropped from the 503
ck '        message: reason,' \
   '        message: reason.chars().take(0).collect(),' \
   a_file_that_did_not_open_answers_503_with_its_reason
# DF3 the body is not what is hashed: another body under the same key is replayed, not refused
ck '        body_sha: body_sha(body),' \
   '        body_sha: body_sha(&Value::Null), // knife' \
   the_same_key_with_another_body_is_idem_conflict
# DF4 (M5) the event is not looked for before it is written again at start
ck '    let there = store.has_event(&row.event_id())?;' \
   '    let there = false; // knife' \
   a_row_whose_event_is_there_is_only_marked
# DF8 (18992 1.1 完成 L1) the second layer: a UNIQUE on the event's id met on write is an error
ck '        Err(e) if e.is_event_id_taken() => {}' \
   '        Err(e) if false && e.is_event_id_taken() => {}' \
   an_event_found_only_on_write_is_taken_as_there
# DF5 capabilities.ai_dev_flow while the plugin is off
ck '    if switched_on {' \
   '    if true || switched_on {' \
   the_capability_is_there_only_while_the_plugin_is_on
# DF6 (R29) a key the act does not take is let through
ck '#[serde(deny_unknown_fields)]' \
   '#[serde(rename_all = "snake_case")]' \
   an_unknown_field_is_refused_400
# DF7 (L1) a user folder page creates a project
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs \
   '            let flow_not_from_this_page = held_as_user_page(&page).await || page.carried;' \
   '            let flow_not_from_this_page = page.carried; // knife' \
   --expect-fail a_user_folder_page_and_a_seat_create_no_project \
   -- cargo test -p aibd --locked --lib dev_flow::tests::

# DF0 the control: a change to a comment only must leave every dev_flow test green (R18)
python3 -I - crates/aibd/src/dev_flow.rs <<'PY'
import subprocess, sys
f = sys.argv[1]
old = "/// The plugin on and the file open, in that order."
orig = open(f, encoding="utf-8").read()
if orig.count(old) != 1:
    print("KNIFE DF0 control: pattern not found once; nothing changed"); sys.exit(2)
try:
    open(f, "w", encoding="utf-8").write(orig.replace(old, old + " (control)", 1))
    p = subprocess.run(["cargo", "test", "-p", "aibd", "--locked", "--lib", "dev_flow::tests::"],
                       capture_output=True, text=True)
finally:
    open(f, "w", encoding="utf-8").write(orig)
out = p.stdout + p.stderr
ran = sum(1 for ln in out.splitlines() if ln.startswith("test dev_flow::tests::") and ln.rstrip().endswith("ok"))
ok = p.returncode == 0 and ran >= 11
print(f"KNIFE DF0 control: {'GREEN' if ok else 'RED'} rc={p.returncode} ran_ok={ran}")
sys.exit(0 if ok else 1)
PY
