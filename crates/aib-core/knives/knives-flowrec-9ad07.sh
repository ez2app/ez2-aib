#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 1.3 (FLOW 1.3 做法 r2; 18992 r2, aeb5c r1): the shared records in
# crates/aib-core/src/flowrec.rs. Each knife breaks one rule and must turn its own test red
# (scripts/knife.py: BITES only when the named test is among the failed). Run from the repo root.
# Picked up by the crate-knives job (job rust, the default); no aibd.yml step of its own (aeb5c N1).
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# the file is written in each call: knife-anchors reads $1..$9 only (001c4 12-11)
ck() { python3 -I scripts/knife.py crates/aib-core/src/flowrec.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-core --locked --lib flowrec::tests; }

# FRC1 an unknown span kind no longer reads as Unknown
ck '    #[serde(other, skip_serializing)] // a span kind a newer AIB wrote' \
   '    #[serde(skip_serializing)] // a span kind a newer AIB wrote // knife' \
   an_unknown_kind_reads_as_unknown
# FRC2 a missing length reads as 0
ck '    None // the length of a span still running' \
   '    Some(0) // knife' \
   a_missing_optional_field_is_empty_not_zero
# FRC3 the reader refuses a field it does not know
ck 'pub struct Span {' \
   '#[serde(deny_unknown_fields)] pub struct Span { // knife' \
   an_unknown_field_is_ignored
# FRC4 two event names the same
ck '    pub const RUN_WAITING: &str = "schedule.run.waiting";' \
   '    pub const RUN_WAITING: &str = "schedule.run.skipped"; // knife' \
   event_names_are_distinct_and_prefixed
# FRC5 Unknown is written back
ck '    #[serde(other, skip_serializing)] // a span kind a newer AIB wrote' \
   '    #[serde(other)] // a span kind a newer AIB wrote // knife' \
   unknown_is_never_written
# FRC6 milliseconds written with two digits
ck '        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{ms:03}Z",' \
   '        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{ms:02}Z", // knife' \
   utc_ms_writes_known_values
# FRC7 January and February counted in the wrong year (the leap day moves)
ck '    let y = yoe + era * 400 + i64::from(m <= 2);' \
   '    let y = yoe + era * 400 + i64::from(m < 2); // knife' \
   utc_ms_writes_known_values
# FRC8 one millisecond past 9999 is written instead of refused
ck '    if !(0..=UTC_MS_MAX).contains(&unix_ms) {' \
   '    if !(0..=UTC_MS_MAX + 1).contains(&unix_ms) { // knife' \
   utc_ms_refuses_out_of_range

# FRC9 (3.1 §7 9, R29; 3.1 完成單 r1: no knife) a field kind a newer AIB wrote is written back: the
# reader takes it as Unknown and a writer sends "unknown" on (two lines with $'…': the attribute
# alone is also Span's kind's, which a comment follows; verified by hand)
ck $'    Cannot,\n    #[serde(other, skip_serializing)]' \
   $'    Cannot,\n    #[serde(other)]' \
   a_field_kind_reads_back_and_an_unknown_one_is_not_written
# FRC10 (3.1 §7 9) a field kind this AIB does not know is not read at all: a newer AIB's file
# cannot be opened
ck $'    Cannot,\n    #[serde(other, skip_serializing)]' \
   $'    Cannot,\n    #[serde(skip_serializing)]' \
   a_field_kind_reads_back_and_an_unknown_one_is_not_written

# FRC0 the control: a change to a comment only must leave every flowrec test green (R18)
python3 -I - crates/aib-core/src/flowrec.rs <<'PY'
import subprocess, sys
f = sys.argv[1]
old = "/// Who opened a run: a task of AI Dev Flow, or a round of AI Schedule (its id is the"
orig = open(f, encoding="utf-8").read()
if orig.count(old) != 1:
    print("KNIFE FRC0 control: pattern not found once; nothing changed"); sys.exit(2)
try:
    open(f, "w", encoding="utf-8").write(orig.replace(old, old + " (control)", 1))
    p = subprocess.run(["cargo", "test", "-p", "aib-core", "--locked", "--lib", "flowrec::tests"],
                       capture_output=True, text=True)
finally:
    open(f, "w", encoding="utf-8").write(orig)
out = p.stdout + p.stderr
ran = sum(1 for ln in out.splitlines() if ln.startswith("test flowrec::tests::") and ln.rstrip().endswith("ok"))
ok = p.returncode == 0 and ran >= 11
print(f"KNIFE FRC0 control: {'GREEN' if ok else 'RED'} rc={p.returncode} ran_ok={ran}")
sys.exit(0 if ok else 1)
PY
