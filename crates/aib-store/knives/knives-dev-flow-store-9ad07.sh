#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 1.1a (FLOW 1.1 做法 r2; 18992 r1/r2, aeb5c r1): dev-flow.sqlite in
# crates/aib-store/src/flow.rs. Each knife breaks one rule and must turn its own test red
# (scripts/knife.py: BITES only when the named test is among the failed). Run from the repo root.
# Picked up by the crate-knives job (job rust, the default); no aibd.yml step of its own (aeb5c N1).
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
# the file is written in each call: knife-anchors reads $1..$9 only (001c4 12-11)
ck() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::tests::; }

# FS1 no INSERT trigger: INSERT OR REPLACE over a ticket goes through with recursive_triggers off
ck '    sql.push_str(&reuse_trigger(t.table, t.key));' \
   '    let _ = (reuse_trigger, t.key); // knife: no reuse trigger (both still used: -Dwarnings)' \
   a_replace_is_refused_with_recursive_triggers_off
# FS2 the column list no longer matches the table (a column added later and not to the trigger)
ck '    "body",' \
   '    // knife: body dropped from TICKET_COLS' \
   every_column_is_named_in_its_trigger
# FS3 the trigger skips a column: journaled 0 -> 1 with the body changed goes through
ck '        .filter(|c| **c != "journaled")' \
   '        .filter(|c| **c != "journaled" && **c != "body") // knife' \
   append_only_rows_refuse_update_delete_and_replace
# FS4 a 0-byte file is not called empty
ck '    if std::fs::metadata(path)?.len() == 0 {' \
   '    if std::fs::metadata(path)?.len() == u64::MAX { // knife' \
   an_empty_file_is_refused_and_left_as_it_is
# FS5 a file without a version is opened
ck '    if v == 0 {' \
   '    if v == -1 { // knife' \
   a_file_without_a_version_is_refused_and_left_as_it_is
# FS6 a file from a newer AIB is opened
ck '    if v > FLOW_SCHEMA {' \
   '    if v > FLOW_SCHEMA + 1 { // knife' \
   a_newer_file_is_refused
# FS7 rename instead of hard_link: a file already there is replaced
ck '    let made = match std::fs::hard_link(tmp, path) {' \
   '    let made = match std::fs::rename(tmp, path) { // knife' \
   publish_never_replaces_a_file_already_there
# FS8 a temporary file a stopped run left is not removed first
ck '    remove_tmp(&tmp)?; // a half-built file a stopped run left' \
   '    // knife: the half-built file is left' \
   a_left_temp_file_is_removed_and_nothing_else
# FS9 the same key with another body is answered as the same request
ck '                if sha == req.body_sha {' \
   '                if !sha.is_empty() { // knife' \
   the_same_key_answers_once_and_another_body_conflicts
# FS10 a stale rev is written over
ck '                Some(now) if now.rev != expected_rev => Ok(Renamed::Stale(Box::new(now))),' \
   '                Some(now) if now.rev == i64::MIN => Ok(Renamed::Stale(Box::new(now))), // knife' \
   a_stale_rev_is_refused_with_the_row_as_it_is
# FS11 rows without their event are not found
ck '                "SELECT id FROM {} WHERE journaled = 0 ORDER BY rowid",' \
   '                "SELECT id FROM {} WHERE journaled = 2 ORDER BY rowid", // knife' \
   unjournaled_rows_are_listed_until_marked
# FS12 an ended span can still change
ck '        &format!("WHEN NOT (OLD.end_at IS NULL AND {fixed})"),' \
   '        &format!("WHEN NOT ({fixed})"), // knife' \
   a_span_changes_while_it_runs_and_never_after

# FS0 the control: a change to a comment only must leave every flow test green (R18)
python3 -I - crates/aib-store/src/flow.rs <<'PY'
import subprocess, sys
f = sys.argv[1]
old = "/// The temporary name a missing file is built under: ours alone, next to the real one."
orig = open(f, encoding="utf-8").read()
if orig.count(old) != 1:
    print("KNIFE FS0 control: pattern not found once; nothing changed"); sys.exit(2)
try:
    open(f, "w", encoding="utf-8").write(orig.replace(old, old + " (control)", 1))
    p = subprocess.run(["cargo", "test", "-p", "aib-store", "--locked", "--lib", "flow::tests::"],
                       capture_output=True, text=True)
finally:
    open(f, "w", encoding="utf-8").write(orig)
out = p.stdout + p.stderr
ran = sum(1 for ln in out.splitlines() if ln.startswith("test flow::tests::") and ln.rstrip().endswith("ok"))
ok = p.returncode == 0 and ran >= 16
print(f"KNIFE FS0 control: {'GREEN' if ok else 'RED'} rc={p.returncode} ran_ok={ran}")
sys.exit(0 if ok else 1)
PY
