#!/usr/bin/env bash
# aib-knives: os=unix
# aib-test on many lanes (12-23): every guard that keeps a run beside others from counting for more than it is, taken
# out, must turn its own test red. The same rules as in knives-01-aib-test.sh. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kl() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" -- cargo test -p aib-test --locked --lib "$4"; }
kt() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" -- cargo test -p aib-test --locked --test lanes "$4"; }
# AL0 control: a comment changes, every test of the lanes stays green
cargo run -q --locked -p aib-xtask -- knife-control --name AL0 \
  --mark crates/aib-test/src/run/lanes.rs '/// One that is to be made again alone.' \
  --run 'test run::lanes::tests::=20' \
  -- cargo test -p aib-test --locked --lib run::lanes::tests::
# AL1 a followed file that moves is not seen by those that go on
kl crates/aib-test/src/run/lanes.rs '                    l.moved |= moved;' '                    l.moved |= moved && false;' a_followed_file_that_moves_sends_all_that_run_back
# AL2 another commit is no change
kl crates/aib-test/src/run/lanes.rs 'e.strip_prefix("# branch.oid ")' 'e.strip_prefix("# branch.none ")' another_commit_is_no_green_for_those_that_ran_then
# AL3 a git that says nothing says that nothing moved
kl crates/aib-test/src/run/lanes.rs 'let moved = go.watch.moves(files, &on_now) || dumb;' 'let moved = go.watch.moves(files, &on_now) || (dumb && false);' without_an_answer_of_git_nobody_runs_beside_another
# AL4 without git's first answer they run beside each other all the same
kl crates/aib-test/src/run/lanes.rs '            if now.is_some() {' '            if now.is_some() || to - n > 1 {' without_an_answer_of_git_nobody_runs_beside_another
# AL7 what it read and is not so any more is let through
kl crates/aib-test/src/run/lanes.rs 'if lane.moved || !hints.unsteady.is_empty() => {' 'if lane.moved => {' what_it_read_changed_beside_it
# AL13 one that did not keep to itself goes by unnoticed
kl crates/aib-test/src/run/lanes.rs '        if hints.strays {' '        if hints.strays && false {' a_green_beside_one_that_nobody_sees_through_is_none
# AL14 a followed file that it was seen to change is only something out of its order
kl crates/aib-test/src/run/lanes.rs '_ if !own.is_empty() => {' '_ if !own.is_empty() && n > 99 => {' one_that_writes_the_same_once_more_is_no_green
# AL17 nobody hears that a followed file moved
kl crates/aib-test/src/run/lanes.rs 'if !open.is_empty() {' 'if !open.is_empty() && false {' a_followed_file_that_moves_sends_all_that_run_back
# AL18 a red one beside others is red
kl crates/aib-test/src/run/lanes.rs '_ if row.why == "stopped" => self.end(' '_ if row.why == "stopped" || state == State::Miss => self.end(' red_together_and_green_alone_is_said_and_kept
# AL19 red together and green alone goes without a word
kl crates/aib-test/src/run/lanes.rs '            row.together = a.why.into();' '            row.together = String::new();' red_together_and_green_alone_is_said_and_kept
# AL20 that green is used again
kl crates/aib-test/src/run/lanes.rs '                row.cannot.push(RED_TOGETHER.into());' '' red_together_and_green_alone_is_said_and_kept
# AL21 it is not kept that it has to run alone
kl crates/aib-test/src/run/lanes.rs '                self.keep_alone(item);' '                if a.n == usize::MAX { self.keep_alone(item); }' red_together_and_green_alone_is_said_and_kept
# AL22 it runs alone for ever, whatever its file says
kl crates/aib-test/src/run/lanes.rs '        id == item.id' '        !id.is_empty()' red_together_and_green_alone_is_said_and_kept
# AL23 out of time beside others is out of time
kl crates/aib-test/src/run/lanes.rs '_ if row.why == "stopped" => self.end(' '_ if row.why == "stopped" || row.why == "timed-out" => self.end(' out_of_time_beside_others_is_asked_alone
# AL24 a new one begins before the last is judged
kl crates/aib-test/src/run/lanes.rs '                if now.ended() {' '                if now.ended() && false {' nobody_begins_before_what_has_ended_is_judged
# AL77 with the first red the last: one more is begun before that is known
kl crates/aib-test/src/run/lanes.rs 'while now.on() < go.lanes && !now.ended() {' 'while now.on() < go.lanes {' the_first_red_counts_when_it_is_red_alone
# AL25 a new one begins beside one that was red
kl crates/aib-test/src/run/lanes.rs 'let red = go.opts.stop == Stop::FirstRed && ' 'let red = go.opts.stop == Stop::FirstRed && false && ' the_first_red_counts_when_it_is_red_alone
# AL26 a red one that is red alone stops nothing
kl crates/aib-test/src/run/lanes.rs '            self.halt.get_or_insert("first-red");' '' the_first_red_counts_when_it_is_red_alone
# AL27 after the first red the others are asked all the same
kl crates/aib-test/src/run/lanes.rs 'let (done, strays) = if go.may_begin() {' 'let (done, strays) = if go.may_begin() || true {' one_that_is_not_asked_alone_any_more_is_no_answer
# AL28 a thread that broke stops nothing
kl crates/aib-test/src/run/lanes.rs 'go.halt.get_or_insert(LANE_LOST);' 'let _ = &go.halt;' a_lane_that_breaks_leaves_nothing_behind
# AL29 the green before it stands when a thread broke
kl crates/aib-test/src/run/lanes.rs '(State::NoRun.code().into(), LANE_LOST.into());' '(State::NoRun.code().into(), "not-started".into());' a_lane_that_breaks_leaves_nothing_behind
# AL30 a stop is not heard between two
kt crates/aib-test/src/run/lanes.rs 'if self.halt.is_none() && aib_sys::stop::asked() {' 'if self.halt.is_none() && aib_sys::stop::asked() && false {' a_stop_is_heard_before_the_next_one_begins
# AL31 a stop in the run that counts leaves the green before it
kt crates/aib-test/src/run/lanes.rs 'if state != State::Bit && row.why == "stopped" {' 'if state != State::Bit && row.why == "stopped" && false {' a_stop_in_the_run_that_counts_is_no_answer
# AL32 the run that counts has a name of its own in the record
kt crates/aib-test/src/run/lanes.rs '        row.go.clone_from(&a.begun.go);' '' a_stop_in_the_run_that_counts_is_no_answer
# AL33 those known to need it run beside others
kl crates/aib-test/src/run/lanes.rs '|| self.runs_alone(item)' '|| (self.runs_alone(item) && false)' red_together_and_green_alone_is_said_and_kept
# AL34 one file may be named twice
kt crates/aib-test/src/run/lanes.rs '        no_twins(items)?;' '        if lanes > 99 { no_twins(items)?; }' a_round_of_many_ends_like_any_other
# AL35 the end of a round does not hear of what was used again
kt crates/aib-test/src/run/lanes.rs '                State::Reused => self.used.push((item.clone(), opts.level)),' '                State::Reused => {}' a_round_of_many_ends_like_any_other
# AL36 the end of a round does not hear of what was run
kt crates/aib-test/src/run/lanes.rs '                _ => self.ran.push((opts.level, row.clone())),' '                _ => {}' a_round_of_many_ends_like_any_other
# AL37 red out of its order is red
kt crates/aib-test/src/run.rs 'out_of_order |= state == State::Miss && ' 'out_of_order |= state == State::Miss && false && ' what_does_not_hold_at_the_end_is_run_on_many_lanes_too
# AL38 after the first red the end looks on
kt crates/aib-test/src/run.rs 'if !out_of_order && (red || !all_begun) {' 'if !out_of_order && (red || !all_begun) && false {' what_does_not_hold_at_the_end_is_run_on_many_lanes_too
# AL50 a followed file that nobody changed again is only told
kl crates/aib-test/src/run/lanes.rs '            if who.contains(&d.n) {' '            if who.contains(&d.n) && false {' a_followed_file_that_nobody_changed_is_no_green
# AL53 what stands as it was before is blamed on somebody
kl crates/aib-test/src/run/lanes.rs 'if now.as_ref().is_some_and(|now| now.get(f) == was) {' 'if now.as_ref().is_some_and(|now| now.get(f) == was) && false {' a_followed_file_that_moves_sends_all_that_run_back
# AL54 git that says nothing at the end says that all is as it was
kl crates/aib-test/src/run/lanes.rs 'now.as_ref().is_some_and(|now| now.get(f) == was)' 'now.as_ref().is_none_or(|now| now.get(f) == was)' without_an_answer_of_git_nobody_runs_beside_another
# AL55 the green is told before it is known who changed the file
kl crates/aib-test/src/run/lanes.rs 'if done.0 == State::Bit && go.watch' 'if done.0 == State::Bit && false && go.watch' a_followed_file_that_nobody_changed_is_no_green
# AL56 in a folder of a git project nobody knows who changed a file
kl crates/aib-test/src/run/lanes.rs 'let name = self.name_here(f)?;' 'let name = self.name_here(f).map(|_| f.to_owned())?;' who_changed_a_file_is_found_in_a_folder_of_a_git_project_too
# AL57 one that strayed the last time runs beside others again
kl crates/aib-test/src/run/lanes.rs '|| r.cannot.iter().any(' '|| r.cannot.iter().take(0).any(' what_nobody_sees_through_runs_beside_nobody_the_next_time
# AL58 a release runs beside others
kl crates/aib-test/src/run/lanes.rs 'opts.level == Level::Release || ' '(opts.level == Level::Release && false) || ' what_nobody_sees_through_runs_beside_nobody_the_next_time
# AL71 one that put a file back left it changed
kt crates/aib-test/src/run/lanes.rs 'own.retain(|f| other(&watch.first, &watch.last, f));' 'own.retain(|f| other(&watch.first, &watch.last, f) || true);' two_that_both_put_a_file_back_are_no_red
# AL74 Node's own folders of a program that it starts
kt crates/aib-test/hook/record.cjs "if (writesAtEnd(o) && sameNode(f, o)) cannot('writes-outside');" "" what_writes_by_another_door_says_so
# AL75 a handle that was opened to read changes the file all the same
kt crates/aib-test/hook/record.cjs "if (!opened.get(this.fd)) cannot('writes-outside');" "" what_writes_by_another_door_says_so
# AL76 where a report is written, and when
kt crates/aib-test/hook/record.cjs "set(v) { cannot('writes-outside');" "set(v) {" what_writes_by_another_door_says_so
# AL70 a signal to another test is nothing
kt crates/aib-test/hook/record.cjs "if (!mine.has(Math.abs(Number(pid)))) cannot('signal');" "" a_signal_of_another_test_is_no_green
# AL78 one that was never run runs beside others
kt crates/aib-test/src/run/lanes.rs 'last.map_or(!new_ones, ' 'last.map_or(new_ones, ' each_runs_in_its_place
# AL85 all are asked once more after one changed a followed file, on many lanes
kt crates/aib-test/src/run.rs '&& round > 0 && !settled;' '&& round > 0 && (!settled || round > 0);' a_followed_file_changed_at_the_end_stays_red
# AL86 and on one
kt crates/aib-test/src/run.rs '&& !whole_again && !settled {' '&& !whole_again && (!settled || round > 0) {' a_followed_file_changed_at_the_end_stays_red
# AL87 one whose record has no word for it is taken for one that keeps to itself
kt crates/aib-test/src/run.rs 'if trace::outside(&String::from_utf8_lossy(&text), dir, &root) {' 'if trace::outside(&String::from_utf8_lossy(&text), dir, &root) && false {' each_runs_in_its_place
# AL88 an empty setting is a folder
kt crates/aib-test/hook/record.cjs "return String(all.at(-1) ?? '') !== atFirst[n];" "return String(all.at(-1)) !== atFirst[n];" what_writes_by_another_door_says_so
# AL90 the same at the end of a round
kt crates/aib-test/src/run.rs '(round == 0 && !r.passed()' '(round == 0 && false && !r.passed()' red_in_its_place_stays_red
# AL92 another test is what the one before it was
kl crates/aib-test/src/run/lanes.rs 'r.id != item.id || ' '(r.id != item.id && false) || ' red_together_and_green_alone_is_said_and_kept
# AL93 a green beside one that hung is a green: it ended before
kl crates/aib-test/src/run/lanes.rs 'if h.waits.remove(&n) && short {' 'if h.waits.remove(&n) && short && false {' out_of_time_beside_others_is_asked_alone
# AL94 and after
kl crates/aib-test/src/run/lanes.rs 'State::Bit if lane.cut_short => now' 'State::Bit if lane.cut_short && n > 99 => now' out_of_time_beside_others_is_asked_alone
# AL95 one that hung did something unseen
kl crates/aib-test/src/trace.rs '(blinds(why) && !cut_short)' '(blinds(why) || cut_short)' what_keeps_to_itself
# AL96 one that does not run here makes the others red
kt crates/aib-test/src/run.rs ' && r.why != "not-here")' ')' red_in_its_place_stays_red
# AL97 nobody says why some are not counted
kt crates/aib-test/src/run/lanes.rs 'if !std::mem::replace(&mut go.told, true) {' 'if !std::mem::replace(&mut go.told, true) && false {' used_again_too_early_is_taken_back
# AL98 one lost waits to be asked alone, and finds what the others did
kt crates/aib-test/src/run/lanes.rs '                match go.strange {' '                match go.strange && false {' out_of_its_order_is_no_red_and_no_green
# AL99 a green that ran beside one that strayed is one
kl crates/aib-test/src/run/lanes.rs 'match h.waits.contains(&n) {' 'match h.waits.contains(&n) && false {' a_green_beside_one_that_nobody_sees_through_is_none
# AL100 more are begun after one strayed
kt crates/aib-test/src/run/lanes.rs 'self.halt.get_or_insert(OUT_OF_ORDER);' 'let _ = &self.halt;' it_is_given_up_once
# AL101 one that strays while others run is what it is
kl crates/aib-test/src/run/lanes.rs '            _ if go.strange => {' '            _ if go.strange && n > 99 => {' a_green_beside_one_that_nobody_sees_through_is_none
# AL102 what was told green behind it stays
kt crates/aib-test/src/run/lanes.rs 'let Some((_, was)) = go.out[m].take_if(|_| green) else {' 'let Some((_, was)) = go.out[m].take_if(|_| green && m > 99) else {' used_again_too_early_is_taken_back
# AL103 one that strays only when it runs alone goes by unnoticed
kt crates/aib-test/src/run/lanes.rs 'if strays && done.1.why != "changed-project" {' 'if strays && false && done.1.why != "changed-project" {' a_green_before_one_that_writes_alone_is_taken_back
# AL104 the next round begins beside each other again
kt crates/aib-test/src/run/lanes.rs 'lanes > 1 && !once(i) && ' 'lanes > 1 && (!once(i) || lanes > 0) && ' it_is_given_up_once
# AL105 after one round that was given up all are one after another
kt crates/aib-test/src/run/lanes.rs 'left.remove(f);' 'left.get(f);' it_is_given_up_once
# AL106 a red one is asked again after a round was given up
kt crates/aib-test/src/run.rs "break 'all; // nobody is asked after this" "" a_red_before_the_stray_is_not_asked_away
# AL107 a folder of the project is one of its own
kl crates/aib-test/src/trace.rs '"made" if l.n.as_deref() == Some("temp") =>' '"made" if l.n.as_deref() != Some("x") =>' what_keeps_to_itself
# AL108 where a link in it leads is not looked at
kl crates/aib-test/src/trace.rs 'let its = names.iter().all(' 'let its = names.iter().take(1).all(' what_keeps_to_itself
# AL109 a file with more names is one of its own
kl crates/aib-test/src/trace.rs 'if !its || l.m {' 'if !its {' what_keeps_to_itself
# AL110 a folder where others make theirs is only read
kl crates/aib-test/src/trace.rs 'if !its && !names.iter().all(here) {' 'if !its && !names.iter().all(here) && false {' what_keeps_to_itself
# AL111 its own report is something it did
kl crates/aib-test/src/trace.rs 'is_none_or(|p| p.starts_with(&ours))' 'is_none_or(|p| p.starts_with(&ours) && false)' what_keeps_to_itself
# AL112 other letters, another file
kl crates/aib-test/src/trace.rs 'PathBuf::from(p.to_string_lossy().to_lowercase());' 'p.to_owned();' what_keeps_to_itself
# AL113 a word that says that it writes is none
kl crates/aib-test/src/trace.rs 'why == WRITES || why == PORT' '(why == WRITES && false) || why == PORT' what_keeps_to_itself
# AL114 a port by its number is nothing
kl crates/aib-test/src/trace.rs 'why == WRITES || why == PORT' 'why == WRITES || (why == PORT && false)' what_keeps_to_itself
# AL115 what was used again before the round was given up stands unasked
kt crates/aib-test/src/run.rs '                if lost {' '                if lost && round > 99 {' lost_ones_end_the_round
# AL116 one that was given up holds back all others
kt crates/aib-test/src/run/lanes.rs 'let once = |i: &Item| left.contains(i.file.as_str());' 'let once = |i: &Item| left.contains(i.file.as_str()) || !left.is_empty();' it_is_given_up_once
# AL117 a green of a round that was given up stands on what is there now
kt crates/aib-test/src/run.rs 'self.settle(&mut ran); // first: it goes by' '// it goes by' a_green_of_a_round_that_was_given_up_stands_on_what_was_there
