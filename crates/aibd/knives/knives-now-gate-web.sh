#!/usr/bin/env bash
# aib-knives: os=unix
# NG1–NG5 (7b81e 11-20; N-webonly-c19, ORDER-webonly-today 11「回合結束的狀態閘」): with
# AIBD_SEAT_NOW_GATE=1 a claude seat (not a work seat) gets a settings file whose Stop and
# SessionStart hooks run `aibd ctl now-gate`; off by default; the switch reaches the preview.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
ng() { python3 -I scripts/knife.py crates/aibd/src/seats.rs "$1" "$2" \
  --expect-fail seats::tests::a_seat_gets_aibds_one_server_and_its_two_tools_only \
  -- cargo test -p aibd --locked --lib seats::tests::a_seat_gets_aibds_one_server_and_its_two_tools_only; }
# NG1 the gate is on with no switch
ng '    if gate && !aib_seatopen::in_folder(mode) && mode != "host" {' \
   '    if (gate || true) && !aib_seatopen::in_folder(mode) && mode != "host" { // knife'
# NG2 a work seat gets a second --settings after its sandbox one
ng '    if gate && !aib_seatopen::in_folder(mode) && mode != "host" {' \
   '    if gate && mode != "site" && mode != "host" { // knife'
# NG3 a data dir with a space is split by the hook's shell
ng '    let cmd = format!("{} ctl now-gate --data-dir {}", q(aibd_exe), q(data_dir));' \
   '    let _ = &q; let cmd = format!("{} ctl now-gate --data-dir {}", aibd_exe, data_dir); // knife'
# NG4 a cleared or compacted seat does not get its line back
ng '    let mut hooks = serde_json::json!({ "Stop": stop, "SessionStart": [own] });' \
   '    let mut hooks = serde_json::json!({ "Stop": stop }); // knife'
# NG5 the switch stays behind in the parent
python3 -I scripts/knife.py crates/aibd/src/preview.rs '    "AIBD_SEAT_NOW_GATE",' '    "AIBD_NO_SUCH_GATE", // knife' \
  --expect-fail preview::tests::the_preview_gets_its_own_home_data_and_port_and_no_other_aibd_setting \
  -- cargo test -p aibd --locked --lib preview::tests::the_preview_gets_its_own_home_data_and_port_and_no_other_aibd_setting
# NG6–NG8 (5d33a PREREAD 114ee0ac1 L1): a work seat's gate hooks go into its one sandbox
# --settings, keeping every sandbox key
nw() { python3 -I scripts/knife.py crates/aibd/src/seats.rs "$1" "$2" \
  --expect-fail seats::tests::a_work_seats_gate_rides_in_its_sandbox_settings \
  -- cargo test -p aibd --locked --lib seats::tests::a_work_seats_gate_rides_in_its_sandbox_settings; }
# NG6 the hooks are not added
nw '    v["hooks"] = gate["hooks"].clone();' \
   '    let _ = (&gate, &mut v); // knife'
# NG7 the sandbox settings are replaced by the gate's
nw '    v["hooks"] = gate["hooks"].clone();' \
   '    v = if v.is_object() { gate.clone() } else { v }; // knife'
# NG8 any --settings value is taken, a file path included
nw '            && serde_json::from_str::<serde_json::Value>(&w[1]).is_ok_and(|v| {' \
   '            && serde_json::from_str::<serde_json::Value>(&w[1]).map_or(true, |v| { // knife'
# NG9–NG16 (cabin move r6, c2f0b M1 12-06; c2f0b / f163c L1): the owner's two hooks in a seat's
# settings, each only when aibd's environment names its program; a sandbox seat keeps aibd's own
# gate alone; a named sheetguard that is not there refuses aloud, a missing mail gate lets the turn end
ns() { python3 -I scripts/knife.py crates/aibd/src/seats.rs "$1" "$2" \
  --expect-fail seats::tests::a_seat_s_settings_carry_sheetguard_and_the_mail_gate_only_when_named \
  -- cargo test -p aibd --locked --lib seats::tests::a_seat_s_settings_carry_sheetguard_and_the_mail_gate_only_when_named; }
# NG9 sheetguard is run with a flag nobody asked for
ns '            "test -x {p} || {{ echo \"sheetguard missing: \"{p} >&2; exit 2; }}; exec {p} sheetguard"' \
   '            "test -x {p} || {{ echo \"sheetguard missing: \"{p} >&2; exit 2; }}; exec {p} sheetguard --warn"'
# NG10 the mail gate runs in a seat that has no old code
ns '            "[ -n \"$AIB_SEAT_CODE\" ] || exit 0; \' \
   '            "true; \'
# NG11 a sandbox seat is given the owner's hooks too
ns '        all.into_iter().take(1).collect()' \
   '        all.into_iter().take(9).collect() // knife'
# NG12 a name that is not an absolute path is taken as a program
ns '        v.filter(|v| cfg!(unix) && std::path::Path::new(v).is_absolute())' \
   '        v.filter(|v| cfg!(unix) && !v.is_empty()) // knife'
# NG13 the 1.x status-line half runs too, and refuses every turn of a 2.x seat
ns '             AIB_NOW_GATE=0 AIB_NOW_GATE_CODE=\"$AIB_SEAT_CODE\" exec python3 {p} stop"' \
   '             AIB_NOW_GATE_CODE=\"$AIB_SEAT_CODE\" exec python3 {p} stop"'
# NG14 a sheetguard that is named and not there lets every Bash call through, saying nothing
ns '            "test -x {p} || {{ echo \"sheetguard missing: \"{p} >&2; exit 2; }}; exec {p} sheetguard"' \
   '            "test -x {p} || exit 0; exec {p} sheetguard"'
# NG15 a mail gate that is not there holds the seat at every Stop
ns '             test -f {p} || {{ echo \"dm gate missing\" >&2; exit 0; }}; \' \
   '             test -f {p} || {{ echo \"dm gate missing\" >&2; exit 2; }}; \'
# NG16 the line aibd writes at the open says absent for a program it carries
ns '        let at = |p: &Option<String>| p.clone().unwrap_or_else(|| "absent".to_owned());' \
   '        let at = |p: &Option<String>| p.as_ref().map_or("absent", |_| "absent").to_owned(); // knife'
# NG17–NG18 (afb95 12-15, Andy 「改」; VERIFY-sheetguard-onfailure-9ad07-1215): a sheetguard that
# times out or crashes refuses the Bash call (onFailure "block"); the Stop hooks stay as they were
# NG17 a timed-out or crashed sheetguard lets the call run again
ns '            "hooks": [{ "type": "command", "command": cmd, "timeout": 10, "onFailure": "block" }],' \
   '            "hooks": [{ "type": "command", "command": cmd, "timeout": 10 }],'
# NG18 the mail gate fails closed too, and holds the seat at every Stop it cannot run
ns '        stop.push(serde_json::json!({ "hooks": [{ "type": "command", "command": cmd }] }));' \
   '        stop.push(serde_json::json!({ "hooks": [{ "type": "command", "command": cmd, "onFailure": "block" }] }));'
