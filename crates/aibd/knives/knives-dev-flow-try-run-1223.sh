#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow, 開工前試跑 (crates/aibd/src/dev_flow_try.rs, 2026-12-23): before a team is opened the
# person hears that the project's tests cannot run in a writer's sandbox, not after the work is
# done. A false "it starts" and a false "it does not" are both held, and so is what is run at all.
# Each knife breaks one protection and must turn its own test red. Run from the repo root.
# How a trial is run, who may ask and the page are here; what is judged is in knives-dev-flow-try-1223.sh.
set -euo pipefail
umask 022
kt() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_try.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_try::tests::; }
kp() { python3 -I scripts/knife.py apps/web/dist/dev-flow-summary.js "$1" "$2" \
         --expect-fail the_page_is_checked_without_a_browser \
         -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }

# DTR11 what a work seat is denied to read is readable here: a trial that says yes for nothing
kt '        deny.push_str(&format!("(deny file-read* (subpath {}))\n", quoted(d)?));' \
   '        let _ = quoted(d)?;' \
   the_rules_deny_what_a_work_seat_is_denied
# DTR12 a path that ends its own string writes a rule
kt "    let bad = |c: char| c == '\"' || c == '\\\\' || c.is_control();" \
   "    let bad = |c: char| c == '\\\\' || c.is_control();" \
   the_rules_deny_what_a_work_seat_is_denied
# DTR13 Linux: the whole disk may be written
kt '["--ro-bind", "/", "/",' '["--bind", "/", "/",' \
   a_run_is_behind_the_fence
# DTR14 aibd's own environment goes to what is run
kt '        .env_clear()' '' \
   a_runs_end_is_read_as_a_shell_reads_it
# DTR15 one that was killed (node's 134) is told without its code
kt '            return Ok(128 + n);' '            return Ok(n);' \
   a_runs_end_is_read_as_a_shell_reads_it
# DTR16 a trial leaves its folder behind
kt '        if let Err(e) = std::fs::remove_dir_all(&self.0) {' \
   '        if let Err(e) = std::fs::metadata(&self.0) {' \
   a_trials_folder_goes_with_it
# DTR18 a seat's token has it run
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs \
  '                || act == Some(crate::dev_flow_try::TRY)' '' \
  --expect-fail a_seats_token_does_none_of_the_persons_dev_flow_acts \
  -- cargo test -p aibd --locked --test dev_flow_page_only
# DTR19 the page opens the team before the answer is told
kp 'if (said) { S.note = said; S.askGo = true;' 'if (said && S.note === said) { S.note = said; S.askGo = true;'
# DTR20 no answer, or one not understood, is taken for a good one
kp "if (!r.ok || typeof r.body.go !== 'boolean') return W.t_try_unread;" "if (!r.ok || typeof r.body.go !== 'boolean') return '';"
# DTR21 the other way: a warning that keeps the person out for good
kp 'S.tried = true; try { await agree(); }' 'S.tried = false; try { await agree(); }'
# DTR29 a system no AI can be opened on offers to open them all the same
kp 'if (S.askGo && !S.tryShut) {' 'if (S.askGo) {'
# DTR30 what is not known is not said
kp 'r.body.known === false ? [W.t_try_unknown] : []' 'r.body.known === null ? [W.t_try_unknown] : []'
# DTR22 another project opened while it waited gets this one's team
kp 'if (S.id !== id) {' 'if (S.id === null) {'
