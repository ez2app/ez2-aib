#!/usr/bin/env bash
# aib-knives: os=unix
# PL-K: a template that turns 名單指令 / 寫程式 off (crates/aibd/src/perm_less.rs): only where it was
# measured, 寫程式 only with 名單指令, out of both tool lists, refused at aibd's own acts, by the seat's
# own row at every start, and read back from the program. PL0 is the control: it must stay green.
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)" || exit 2
KNIFE_MISS=
# the test names written out: the knife contract reads only $1..$9
pl() { python3 -I scripts/knife.py crates/aibd/src/perm_less.rs "$1" "$2" \
  --expect-fail "$3" -- cargo test -p aibd --locked --lib "perm_less::tests::$3" || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $3" >&2; }; }
seat() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail a_seat_never_has_what_its_template_turned_off \
  -- cargo test -p aibd --locked --test perm_less_seat a_seat_never_has_what_its_template_turned_off || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1" >&2; }; }
# PL1 a brand and system nobody measured is taken (reason: unmeasured_brand_taken)
pl '    if !measured(provider, os, key) {' '    if !measured(provider, os, key) && key.is_empty() {' an_item_goes_only_where_it_was_measured
# PL2 寫程式 off with commands on (reason: code_off_with_commands_on)
pl '    if key == CODE && items.on(CMD) {' '    if key == CODE && items.on(CMD) && base.is_empty() {' an_item_goes_only_where_it_was_measured
# PL3 taken from another base (reason: taken_from_another_base)
pl '    if base != BASE || !matches!(key, CMD | CODE) {' '    if (base != BASE && base.is_empty()) || !matches!(key, CMD | CODE) {' an_item_goes_only_where_it_was_measured
# PL4 the command tool left (reason: command_tool_left)
pl '        (self.cmd && (name == RUNS || name == crate::seats::RECEIPT_TOOL))' '        (self.cmd && (tool == RUNS || name == crate::seats::RECEIPT_TOOL))' what_is_off_is_out_of_both_lists
# PL5 the receipt left (reason: receipt_left)
pl '        (self.cmd && (name == RUNS || name == crate::seats::RECEIPT_TOOL))' '        (self.cmd && name == RUNS)' what_is_off_is_out_of_both_lists
# PL6 one of the writing tools left (reason: writing_tool_left)
pl '                && (WRITES.contains(&name)' '                && (WRITES[..1].contains(&name)' what_is_off_is_out_of_both_lists
# PL7 only what may be used unasked is cut, not what the program has
pl '        for i in [tools, allowed] {' '        for i in [allowed] {' what_is_off_is_out_of_both_lists
# PL8 a tool list aibd did not write is started (reason: unknown_tools_started)
pl '        if argv[tools] != aib_seatopen::WORK_TOOLS {' '        if argv[tools].is_empty() {' an_argv_not_known_is_not_cut
# PL9 寫程式 off alone started (reason: code_off_alone_started)
pl '        if self.code && !self.cmd {' '        if self.code && !self.cmd && argv.is_empty() {' an_argv_not_known_is_not_cut
# PL10 a second list left in the argv (reason: second_list_left)
pl '    (at.next().is_none() && i + 1 < argv.len()).then_some(i + 1)' '    (i + 1 < argv.len()).then_some(i + 1)' an_argv_not_known_is_not_cut
# PL11 a row not read starts with the whole mode (reason: unread_started)
pl '    let Some((now, waiting)) = row.map_err(|()| UNREAD)? else {' '    let Some((now, waiting)) = row.unwrap_or_default() else {' a_start_goes_by_the_seats_own_row
# PL12 a change waiting is taken as it is, a raise too (reason: waiting_raise_given)
pl '        items = items.both(&read(&w)?);' '        items = read(&w)?;' a_start_goes_by_the_seats_own_row
# PL13 a brand that cannot be kept from it is started (reason: started_with_more_than_its_row)
pl '        return Err(NOT_HELD);' '        return Ok(Less::default());' a_start_goes_by_the_seats_own_row
# PL14 a tool more is not seen (reason: command_tool_not_seen)
pl '                    .filter(|t| !t.starts_with("mcp__aibd__") && !self.0.contains(t))' '                    .filter(|t| t == "?" && !self.0.contains(t))' the_programs_own_list_is_read_back
# PL15 no list, or one cut, is taken (reason: no_list_taken)
pl '        let unread = || Said::Over(vec!["?".to_owned()]);' '        let unread = || Said::Right;' the_programs_own_list_is_read_back
# PL25 a program that never said its tools goes on (reason: never_said_and_went_on)
pl '            Said::Works if !begun.load(SeqCst) && !told.swap(true, SeqCst) => vec!["?".to_owned()],' '            Said::Works if begun.load(SeqCst) && !begun.load(SeqCst) => vec!["?".to_owned()],' the_programs_own_list_is_read_back
# PL26 stricter: a right seat that works is stopped (reason: right_seat_stopped)
pl '            Said::Works if !begun.load(SeqCst) && !told.swap(true, SeqCst) => vec!["?".to_owned()],' '            Said::Works if !told.swap(true, SeqCst) => vec!["?".to_owned()],' the_programs_own_list_is_read_back
# PL27 an argv made before the item went off is started (reason: lowered_meanwhile_started)
pl '        ["--tools", "--allowedTools"].iter().all(|flag| {' '        ["--tools", "--allowedTools"].iter().take(0).all(|flag| {' an_argv_not_known_is_not_cut
# PL16 a switch of another item turns commands on (reason: switch_turned_commands_on)
pl '                || now.on(k)' '                || !now.on(k)' a_switch_leaves_off_what_is_off
# PL17 a switch asked for is not done
pl '                || asked.on(k)' '                || asked.on("host")' a_switch_leaves_off_what_is_off
# PL18 a seat goes to a brand that gives back what is off (reason: switched_to_more)
python3 -I scripts/knife.py crates/aibd/src/seat_brand.rs \
  '            !held_back_on(provider, k)' \
  '            !held_back_on(provider, k) && *k != "cmd"' \
  --expect-fail another_brand_never_gets_back_what_is_off \
  -- cargo test -p aibd --locked --lib perm_less::tests::another_brand_never_gets_back_what_is_off || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS PL18" >&2; }
# PL19-PL24 and PL28-PL31 need a seat opened with 名單指令 off, which opens only where it was measured
# (perm_less::MEASURED_OFF): Linux. macOS joins when it has its row.
case "$(uname -s)" in Linux)
  # PL19 a start does not take the seat's row (reason: start_0_has_more)
  seat crates/aibd/src/seats.rs \
    '    crate::perm_less::before_start(st, seat_id, &relay_family, mode, &mut argv).await?;' \
    '    crate::perm_less::before_start(st, seat_id, &relay_family, "safe", &mut argv).await?;'
  # PL20 a receipt asked by a seat with no commands (reason: receipt_taken)
  seat crates/aibd/src/receipt_run.rs \
    '        if crate::perm_less::item_off(&st, seat, mode.as_deref(), crate::perm_less::CMD).await {' \
    '        if crate::perm_less::item_off(&st, seat, mode.as_deref(), "chat").await {'
  # PL21 a file written by a seat that writes none (reason: write_taken)
  seat crates/aibd/src/seat_pending.rs \
    '        && crate::perm_less::item_off(&st, seat_id, mode.as_deref(), crate::perm_less::CODE).await' \
    '        && crate::perm_less::item_off(&st, seat_id, mode.as_deref(), "chat").await'
  # PL22 a work posted by a seat that writes none (reason: write_taken)
  seat crates/aibd/src/seat_input.rs \
    '                if crate::perm_less::item_off(&st, &seat, mode.as_deref(), crate::perm_less::CODE)' \
    '                if crate::perm_less::item_off(&st, &seat, mode.as_deref(), "chat")'
  # PL23 a program with more tools goes on (reason: ran_on_with_more_tools)
  seat crates/aibd/src/sessions.rs \
    '                let stopped = me.stop(&id, SHORT_GRACE).is_ok_and(|r| !r.holds_slot);' \
    '                let stopped = id.is_empty();'
  # PL24 the seat is told the whole mode's words (reason: told_it_may_run_commands)
  seat crates/aibd/src/perm_less.rs \
    '        let text = format!("{head}{rest}");' \
    '        let text = format!("{head}{rest}{text}");'
  # PL28 a lower asked for during a turn is forgotten (reason: lower_forgotten_after_the_turn)
  seat crates/aibd/src/server.rs \
    '    crate::perm_apply::lower_after_turn(&st, &seat).await;' \
    '    crate::perm_apply::lower_after_turn(&st, "").await;'
  # PL29 while it waits it counts as held, and a raise would bring it back (reason: waiting_lower_not_counted)
  seat crates/aibd/src/perm_raise_do.rs \
    '    let items = waiting.map_or(items, |w| items.both(&w));' \
    '    let items = waiting.map_or(items, |_| items);'
  # PL30 started with its caller's own arguments (reason: started_past_its_row)
  seat crates/aibd/src/sessions.rs \
    '    if crate::perm_less::starts_its_own_way(&st, &seat).await {' \
    '    if crate::perm_less::starts_its_own_way(&st, "").await {'
  # PL31 a commit brought into the copy of a seat that writes none (reason: write_taken)
  seat crates/aibd/src/seat_fetch.rs \
    '        && mode == Some(crate::perm_less::BASE)' \
    '        && mode == Some("host")'
;; esac
if [ "$(uname -s)" != Linux ]; then
  echo "knives-perm-less: PL19-PL24, PL28-PL31 not run here (not measured on this system)" >&2
fi
# PL0 對照刀(R18):只在一行註解後面加字,perm_less 要照樣綠
cargo run -q --locked -p aib-xtask -- knife-control --name PL0 \
  --mark crates/aibd/src/perm_less.rs '/// A row is added only after `tests/perm_less_measure.rs` passed on that system.' \
  --run 'test perm_less::tests::=9' \
  -- cargo test -p aibd --locked --lib perm_less::tests || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS PL0" >&2; }

if [ -n "$KNIFE_MISS" ]; then echo "knives-perm-less: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-perm-less: 全咬"
