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
   '    Ok(progress(&steps, &spans, |id| marks().waits_call(id)).state).map(|s| if s == TaskState::WaitingCallback { TaskState::Working } else { s })' \
   a_seat_cut_off_waits_to_be_called_back
# SEK2 the work of another project is taken for one here
ks '            (Some(s), None) => own_here.is_none() || !self.only_waits(s)?,' \
   '            (Some(s), None) => own_here.is_none() && self.only_waits(s)?,' \
   another_projects_work_is_never_named
# SEK3 the next call is asked before the work at hand
ks '            (Some(_), Some(_)) => false,' \
   '            (Some(_), Some(_)) => own.is_some() && own_here.is_none(),' \
   a_seat_at_work_here_is_here_whatever_is_next
# SEK4 one taken off is dropped while it works
ks '            if left {' \
   '            if left && false {' \
   a_seat_taken_off_at_work_is_still_listed
# SEK5 one put away is not said to be
ks '        if gone {' \
   '        if gone && false {' \
   a_seat_put_away_is_said_to_be_gone
# SEK6 what is waited for in another project is said here
kd '        Ok(Some((all, here)))' \
   '        Ok(Some((all.clone(), Judged { waits: here.waits.max(all.waits), ..here })))' \
   what_is_waited_for_elsewhere_is_not_said_here
# SEK7 a seat not read is called to nothing
kd '                return Err(aib_store::StoreError::Invalid(why));' \
   '                return if why.is_empty() { Err(aib_store::StoreError::Invalid(why)) } else { Ok(None) };' \
   what_is_not_read_is_an_error
# SEK8 the seats of other projects are listed, not this one's
kf 'WHERE i.project = ?1 AND r.item = i.id AND r.active = 1' \
   'WHERE i.project != ?1 AND r.item = i.id AND r.active = 1' \
   every_ai_of_a_project_is_said_where_it_is
# SEK9 the reviews that wait for it are not counted
ks '        if !reviews.is_empty() {' \
   '        if !reviews.is_empty() && false {' \
   every_ai_of_a_project_is_said_where_it_is
# SEK10 the cut off are not counted
ks '        if ours && seat_of(s).is_some() && state_of(db, id, s)? == TaskState::WaitingCallback {' \
   '        if ours && seat_of(s).is_some() && state_of(db, id, s)? == TaskState::WaitingBack {' \
   a_seat_cut_off_waits_to_be_called_back
# SEK11 (SEA10) one that only waits in another project is said to be there, whatever is to do here
ks '            (Some(s), None) => own_here.is_none() || !self.only_waits(s)?,' \
   '            (Some(s), None) => own_here.is_none() || !self.only_waits(s)? || true,' \
   a_seat_that_only_waits_elsewhere_is_called_here
# SEK12 (SEA11) held by a review in another project, its row says nothing
ks '            (None, _) => own.is_some() && own_here.is_none() || held_there,' \
   '            (None, _) => own.is_some() && own_here.is_none() || held_there && false,' \
   a_claim_held_by_another_projects_review_is_elsewhere
# SEK13 (SEA7) one taken off and cut off is counted and not listed
ks '            let left = cut_off || kind_of(&s.kind) == SpanKind::Work;' \
   '            let left = cut_off && false || kind_of(&s.kind) == SpanKind::Work;' \
   a_seat_cut_off_waits_to_be_called_back
# SEK14 (SEA12) what was waited is said to be worked
ks '        let work = spans.iter().filter(|s| kind_of(&s.kind) == SpanKind::Work);' \
   '        let work = spans.iter().filter(|s| kind_of(&s.kind) != SpanKind::Unknown);' \
   what_was_waited_is_not_worked

# ---- the page (dev-flow-seats.js, its title in dev-flow-shell.js; ws-static.test.cjs seats_*) ----
kp() { python3 -I scripts/knife.py apps/web/dist/dev-flow-seats.js "$1" "$2" \
         --expect-fail the_page_is_checked_without_a_browser \
         -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
kv() { python3 -I scripts/knife.py apps/web/dist/dev-flow-shell.js "$1" "$2" \
         --expect-fail the_page_is_checked_without_a_browser \
         -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# SEK15 it is read while folded
kp '    S.on = d.seats === true;' '    S.on = true;'
# SEK16 what could not be read keeps the rows read before
kp '      S.got = rows; S.bad' '      S.got = rows || S.got; S.bad'
# SEK17 another project's late answer is drawn
kp '      if (S.id !== id) return; // 讀的時候換了專案' '      if (!S.id) return;'
# SEK18 one that has reviews to do is said to have nothing to do
kp "    return n ? [TURN, ''] : [NONE, W.idle];" "    return n ? [NONE, W.idle] : [NONE, W.idle];"
# SEK19 one cut off is not among what waits for the person
kp "    if (st === 'waiting_callback') return [YOU," "    if (st === 'waiting_callback') return [STOP,"
# SEK20 all that was waited is put beside the estimate
kp 'if (Number(r.worked_ms) > 0) out.push(fill(W.before, { d: H.dur(r.worked_ms) }));' 'if (Number(r.task_ms) > 0) out.push(fill(W.before, { d: H.dur(r.task_ms) }));'
# SEK21 the names are read at every event
kp 'if (rows && rows.length && (S.ask || rows.some((r) => !own(S.names, r.seat)))) {' 'if (rows) {'
# SEK22 the ones cut off are counted among what waits: a number the station does not say
kv 'you = num(S.got.total), back = num(S.got.call_back);' 'you = num(S.got.total) + num(S.got.call_back), back = 0;'
# SEK23 of two things that wait for the person the first is picked for them
kv 'const g = hit.length === 1 && own(GO, d.kind)' 'const g = hit.length && own(GO, d.kind)'
# SEK24 the list is not read again when something moved
kv '      seen(true);' '      seen();'
# SEK25 a row that says its item is led to another item's
kv 'hit = d.item ? of : same;' 'hit = of.length ? of : same;'
# SEK26 a rollback that goes on is said to wait for the person
kp "return [NOT_YOURS.includes(String(r.why)) ? WAIT : YOU," "return [NOT_YOURS.includes('') ? WAIT : YOU,"
# SEK27 the names are not read again when it is opened: a seat's new name is not seen
kp "S.bad = ''; S.ask = true; draw();" "S.bad = ''; draw();"
# SEK28 a name that could not be read is said to be none
kp "(S.names[id] === '' ? W.someone : W.unread)" "(S.names[id] !== 0 ? W.someone : W.unread)"
# SEK29 which ones it is to review is not said
kp 'if (name) of.appendChild(' 'if (!name) of.appendChild('
# SEK30 one with no folder of its own is led to 等你, where it is not
kv "if (d.kind === 'no_copy_of_its_own') return" "if (d.kind === 'no_copy') return"
# SEK31 the keyboard's place is lost when the list is drawn again
kp 'if (to) to.focus(' 'if (to && !now) to.focus('
