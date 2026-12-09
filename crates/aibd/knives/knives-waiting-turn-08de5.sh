#!/usr/bin/env bash
# aib-knives: os=unix
# aib-knives: job=rust
# WT1-WT5 (08de5 12-03; f163c L1 / ebab8 12-02 03:4x, DEEP-1d-08de5-1203 B): an apply refused for its 1 s turn
# (ez2_too_fast) asks the gate again after a tick of SITE_APPLY_TURN_WAIT; other answers are final, the retries
# are bounded, the timer's end stops them, and the apply goes through the waiting path. Each knife, put in, must
# turn its test red. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
wt() { python3 -I scripts/knife.py crates/aibd/src/site_op_web.rs "$1" "$2" --expect-fail "site_op_web::tests::an_apply_too_fast_for_its_turn_waits_instead_of_losing_the_plan" \
         -- cargo test -p aibd --locked --lib "site_op_web::tests::an_apply_too_fast_for_its_turn_waits_instead_of_losing_the_plan"; }
# WT1 no retry at all: a too-fast refusal loses the spent plan (reason: no_wait)
wt '    for _ in 0..APPLY_TURN_TRIES {' '    for _ in 0..0 {'
# WT2 any refusal is asked again (reason: retried_other)
wt '        if got != Err("ez2_too_fast") || !wait() {' '        if got.is_ok() || !wait() {'
# WT3 the timer's end is not heard (reason: past_timer_end)
wt '        if got != Err("ez2_too_fast") || !wait() {' '        if got != Err("ez2_too_fast") || !{ let _ = wait(); true } {'
# WT4 retries without bound (reason: unbounded)
wt '    for _ in 0..APPLY_TURN_TRIES {' '    for _ in 0..APPLY_TURN_TRIES * 2 {'
# WT5 the apply asks the gate once, not through waiting_turn (reason: apply_not_waiting)
wt '        waiting_turn(|| op.tick(), || gate_once(&data, &host_id, &line))' '        { let _ = op.tick(); gate_once(&data, &host_id, &line) }'
