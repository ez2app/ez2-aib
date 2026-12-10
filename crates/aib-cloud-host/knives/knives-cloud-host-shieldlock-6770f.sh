#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# SL1-SL4 (6770f 12-02, 3e53b M4, ebab8 12:14 / 12:16 / 12:27, f163c L1): `edge shield --apply` and `--check` run holding the host lock,
# refused with "nothing was changed" while another operation holds it (the tables not read, the entry not looked at),
# and the lock is given back however the work ends; a cut-off holder is refused too, its lock file left as it is. Each knife must turn its test red. Run from the repo root.
set -eo pipefail
set -eu
ec() { python3 -I scripts/knife.py crates/aib-cloud-host/src/edgecmd.rs "$1" "$2" \
         --expect-fail "edgecmd::tests::$3" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "edgecmd::tests::$3"; }
os() { python3 -I scripts/knife.py crates/aib-cloud-host/src/opstore.rs "$1" "$2" \
         --expect-fail "opstore::tests::$3" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "opstore::tests::$3"; }
# SL1 the shield runs without the host lock
ec '    crate::opstore::under_lock(p, op, pid, || shield_body(apply, own_of, runner))' \
   '    { let _ = (p, op, pid); shield_body(apply, own_of, runner) } // knife' \
   shield_is_refused_while_another_operation_holds_the_host_lock
# SL2 a lock held by another operation is run through anyway
os '        Err(e) => return Err(format!("{e}; nothing was changed")),
    }
    let r = f(&Held { paths: p, op, pid });' \
   '        Err(_) => {} // knife
    }
    let r = f(&Held { paths: p, op, pid });' \
   under_lock_refuses_while_held_and_gives_back_however_it_ends
# SL3 the lock is not given back when the work fails
os '        (r, Ok(())) => r,' \
   '        (r, Ok(())) => { if r.is_err() { let _ = acquire(p, op, pid); } r } // knife' \
   under_lock_refuses_while_held_and_gives_back_however_it_ends
# SL4 a cut-off holder is taken over (its lock file rewritten: the trace of the cut-off operation gone)
os '            Lock::TakeOver if !may_take_over(take_over, current.as_ref(), left.as_deref(), op) => {' \
   '            Lock::TakeOver if !may_take_over(take_over, current.as_ref(), left.as_deref(), op) && false => { // knife' \
   under_lock_refuses_while_held_and_gives_back_however_it_ends
