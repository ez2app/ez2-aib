#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 3.3.7, how far every AI of a project is (做法 r3 甲; crates/aibd/src/dev_flow_seats.rs).
# Each knife breaks one rule and must turn its own test red (scripts/knife.py: BITES only when the
# named test is among the failed); each still builds under RUSTFLAGS=-Dwarnings. Run from the repo
# root. Picked up by the crate-knives job (job rust, the default), as
# knives-dev-flow-misdo-9ad07.sh.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function
ks() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_seats.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::seats::; }
kd() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_desk.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::seats::; }
kf() { python3 -I scripts/knife.py crates/aib-store/src/flow/calls.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::seats::; }

# SEK1 a span that runs is said to be work, whatever it is
ks '    Ok(progress(&steps, &spans, |id| marks().waits_call(id)).state)' \
   '    let state = progress(&steps, &spans, |id| marks().waits_call(id)).state;
    Ok(if state == TaskState::WaitingCallback { TaskState::Working } else { state })' \
   a_seat_cut_off_waits_to_be_called_back
# SEK2 the work of another project is taken for one here
ks '            Some(_) => here.is_none(),' \
   '            Some(_) => here.is_none() && false,' \
   another_projects_work_is_never_named
# SEK3 the next call is asked before the work at hand
ks '            Some(_) => here.is_none(),' \
   '            Some(_) => here.is_none() || own.is_some() && own_here.is_none(),' \
   a_seat_at_work_here_is_here_whatever_is_next
# SEK4 one taken off is dropped while it works
ks '            if left {' \
   '            if left && false {' \
   a_seat_taken_off_at_work_is_still_listed
# SEK5 one put away is not said to be
ks '        if gone {
            v.insert(' \
   '        if gone && false {
            v.insert(' \
   a_seat_put_away_is_said_to_be_gone
# SEK6 what is waited for in another project is said here
kd '        Ok(Some((all, here)))' \
   '        let here = if here == Waits::Nothing { all.waits } else { here };
        Ok(Some((all, here)))' \
   what_is_waited_for_elsewhere_is_not_said_here
# SEK7 a seat not read is called to nothing
kd '            None => return Err(StoreError::Invalid("a seat'"'"'s mode was not read")),' \
   '            None => return Ok(None),' \
   what_is_not_read_is_an_error
# SEK8 the ones taken off are listed as named
kf 'WHERE i.project = ?1 AND r.item = i.id AND r.active = 1
               AND r.rowid' \
   'WHERE i.project != ?1 AND r.item = i.id AND r.active = 1
               AND r.rowid' \
   every_ai_of_a_project_is_said_where_it_is
# SEK9 the reviews that wait for it are not counted
ks '        if !reviews.is_empty() {' \
   '        if !reviews.is_empty() && false {' \
   every_ai_of_a_project_is_said_where_it_is
# SEK10 the cut off are not counted
ks '        if ours && seat_of(s).is_some() && state_of(db, id, s)? == TaskState::WaitingCallback {' \
   '        if ours && seat_of(s).is_some() && state_of(db, id, s)? == TaskState::WaitingBack {' \
   a_seat_cut_off_waits_to_be_called_back
