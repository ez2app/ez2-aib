#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 5.2.3, the team opened after 同意 (FLOW 甲段其餘 做法 r2 §D; 18992 r1 核過 with N2):
# the page opens each chosen seat in turn through seat_open (one fingerprint window a dgrs seat),
# marks one not opened 沒開 and opens the rest, then names only the opened ones on the item with
# dev_flow_item_assign (apps/web/dist/dev-flow.js); aibd names a seat only from the person's page,
# with the page as set_by, and only a seat it has open (crates/aibd/src/dev_flow_api.rs, R25).
# Each knife breaks one rule and must turn its own test red (scripts/knife.py: BITES only when the
# named test is among the failed); each still builds under RUSTFLAGS=-Dwarnings. Run from the repo
# root. Picked up by the crate-knives job (job rust, the default), as knives-dev-flow-resume-9ad07.sh.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function; one function a file
ka() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_api.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kp() { python3 -I scripts/knife.py apps/web/dist/dev-flow.js "$1" "$2" \
         --expect-fail the_page_is_checked_without_a_browser \
         -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }

# DFT1 a seat the page says it opened is named without asking the main database (R25)
ka '        seat_named_ok(cx.store, &b.seat)?;' \
   '        let _ = seat_named_ok(cx.store, &b.seat);' \
   a_seat_not_opened_is_not_named_and_the_other_still_is
# DFT2 an archived seat counts as open
ka '        Ok(Some(s)) if s.state != aib_store::ARCHIVED => Ok(()),' \
   '        Ok(Some(_)) => Ok(()),' \
   a_seat_not_opened_is_not_named_and_the_other_still_is
# DFT3 taking a seat off asks for an open seat (an archived one could never be taken off)
ka '    if !id_ok(&b.item) || !seat_ok(&b.seat) {' \
   '    seat_named_ok(cx.store, &b.seat)?; if !id_ok(&b.item) || !seat_ok(&b.seat) {' \
   a_seat_not_opened_is_not_named_and_the_other_still_is
# DFT4 the row's setter is not the person's page (N2: 誰設的 is the person)
ka '        set_by: who.to_owned(),' \
   '        set_by: "aibd".to_owned(),' \
   a_team_of_two_opened_is_named_with_the_person_as_setter
# DFT5 a seat's token may name seats
ka '        FlowAct::ItemAssign => WhoMay::PageOnly,' \
   '        FlowAct::ItemAssign => WhoMay::PageAndSeat,' \
   a_seat_token_names_no_team

# DFT6 (afb95 REVIEW-dev-flow-CD-a2697fd4d N3) the page starts the writer's row in full permission
# (dgrs), not work (沙盒開發)
python3 -I scripts/knife.py apps/web/dist/dev-flow.js \
   "    const want = 'work';" "    const want = 'dgrs';" \
   --expect-fail the_team_writer_starts_in_work_and_full_permission_is_never_the_default \
   -- cargo test -p aibd --locked --lib dev_flow_api::tests::

# DFTP1 a cancelled fingerprint is sent again with its ticket
kp "      if (said !== 'approved') return teamNot(r, said === 'no_stream' ? 'stream' : 'finger');" \
   "      if (said === 'no_stream') return teamNot(r, 'stream');"
# DFTP2 every chosen seat is named on the item, opened or not
kp "      for (const r of queue.filter((x) => x.state === 'opened')) await teamName(item, r);" \
   "      for (const r of queue) await teamName(item, r);"
# DFTP3 one seat not opened stops the rest
kp "      for (const r of queue) { r.state = 'opening'; r.why = ''; teamDraw(); await teamOpen(r); teamDraw(); }" \
   "      for (const r of queue) { r.state = 'opening'; r.why = ''; teamDraw(); await teamOpen(r); teamDraw(); if (r.state === 'not') break; }"
# DFTP4 every seat is opened under one key (a second open replays the first)
kp "    if (!r.key) r.key = newKey();" \
   "    r.key = 'one';"

# DFT0 the control: a change to a comment only must leave every test these knives use green (R18)
python3 -I - crates/aibd/src/dev_flow_api.rs <<'PY'
import subprocess, sys
f = sys.argv[1]
old = "/// 甲段其餘 §D (R25): a seat named to write or review is one the main database has and has not"
orig = open(f, encoding="utf-8").read()
if orig.count(old) != 1:
    print("KNIFE DFT0 control: pattern not found once; nothing changed"); sys.exit(2)
try:
    open(f, "w", encoding="utf-8").write(orig.replace(old, old + " (control)", 1))
    p = subprocess.run(["cargo", "test", "-p", "aibd", "--locked", "--lib", "dev_flow_api::tests::"],
                       capture_output=True, text=True)
finally:
    open(f, "w", encoding="utf-8").write(orig)
out = p.stdout + p.stderr
ran = sum(1 for ln in out.splitlines() if ln.startswith("test dev_flow_api::tests::") and ln.rstrip().endswith("ok"))
ok = p.returncode == 0 and ran >= 32
print(f"KNIFE DFT0 control: {'GREEN' if ok else 'RED'} rc={p.returncode} ran_ok={ran}")
sys.exit(0 if ok else 1)
PY
