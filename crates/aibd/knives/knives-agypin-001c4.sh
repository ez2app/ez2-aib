#!/usr/bin/env bash
# aib-knives: os=any
# PN1–PN17 (001c4 12-12, DESIGN-agy-1529-addendum-001c4-1212): an agy seat runs AIB's own copy of the
# measured agy, in a folder nobody writes, so agy does not swap it; the user's own agy is not touched.
# Each, broken, turns its own test red. Run from the repo root. PN2, PN3 and PN7 need unix modes / links.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
pn() { python3 -I scripts/knife.py crates/aibd/src/agy_pin.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "$3"; }
se() { python3 -I scripts/knife.py crates/aibd/src/sessions.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "$3"; }
vw() { python3 -I scripts/knife.py crates/aibd/src/seats.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "$3"; }
# PN1 whatever agy the user has is copied, measured or not
pn '    verify_placed(row, from).ok()?;' \
   '    let _ = verify_placed(row, from);' \
   agy_pin::tests::the_measured_agy_is_copied_once_and_stays_when_the_users_own_moves_on
case "$(uname -s)" in Darwin | Linux)
# PN2 the folder of a new copy is left open: agy updates it within a minute
pn $'    std::fs::rename(new, dir)?;\n    close(dir)' \
   '    std::fs::rename(new, dir)' \
   agy_pin::tests::the_folder_the_copy_runs_from_is_closed_every_time
# PN3 a folder opened since is not closed again
pn '        return close(&dir).is_ok().then_some(fin);' \
   '        return Some(fin);' \
   agy_pin::tests::the_folder_the_copy_runs_from_is_closed_every_time
# PN7 a link in the place of the version's folder is run through
pn '    std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())' \
   '    std::fs::metadata(p).is_ok_and(|m| m.is_dir())' \
   agy_pin::tests::a_link_in_the_place_of_a_folder_is_not_followed
;; esac
# PN4 the copy is run without looking whether it is still the measured file
pn '    if own_folder(&dir) && verify_placed(row, &fin).is_ok() {' \
   '    if own_folder(&dir) && fin.exists() {' \
   agy_pin::tests::a_copy_that_is_no_longer_the_measured_file_is_made_again_or_not_run
# PN5 an older agy is told as a newer one
pn '    (nums(said)? > nums(measured)?).then(|| said.to_owned())' \
   '    (nums(said)? != nums(measured)?).then(|| said.to_owned())' \
   agy_pin::tests::only_a_higher_version_is_a_newer_one
# PN6 versions are compared as words (1.10.0 under 1.5.29)
pn '    (nums(said)? > nums(measured)?).then(|| said.to_owned())' \
   '    (nums(said).is_some() && nums(measured).is_some() && said > measured).then(|| said.to_owned())' \
   agy_pin::tests::only_a_higher_version_is_a_newer_one
# PN8 the gate runs the user's own agy
se '        crate::agy_pin::program_for_seat(Path::new(&real))' \
   '        Path::new(&real).to_path_buf()' \
   agy_pin::tests::the_gate_runs_the_pinned_one_and_the_view_tells_of_a_newer
# PN9 the page is never told of a newer one
vw '        v["provider_newer"] = newer;' \
   '        let _: serde_json::Value = newer;' \
   agy_pin::tests::the_gate_runs_the_pinned_one_and_the_view_tells_of_a_newer
# PN10–PN17: the person is told that a seat started again does not know what was said before.
# PN10 a seat whose earlier start only left the queue is told it starts without what was said
vw '    let heard = |s: &aib_store::SessionRow| !["cancelled", "failed"].contains(&s.state.as_str());' \
   '    let heard = |s: &aib_store::SessionRow| !s.state.is_empty();' \
   seats::tests::only_a_seat_that_ran_before_is_said_to_start_anew
# PN11 a seat of any brand is told so, one that goes on with its conversation too
vw 'const ANEW_BRANDS: &[&str] = &["agy", "copilot", "grok"];' \
   'const ANEW_BRANDS: &[&str] = &["agy", "copilot", "grok", "claude"];' \
   seats::tests::only_a_seat_that_ran_before_is_said_to_start_anew
case "$(uname -s)" in Darwin)
# PN12 the list keeps it to itself (the test is a macOS one)
python3 -I scripts/knife.py crates/aibd/src/seats.rs \
   '            v["restart_notice"] = serde_json::json!(notice);' \
   '            let _ = notice;' \
   --expect-fail a_seat_of_each_turn_brand_answers_after_it_is_started_again \
   -- cargo test -p aibd --locked --test seat_brand_restart a_seat_of_each_turn_brand_answers_after_it_is_started_again
;; esac
# PN13 the page does not draw it
python3 -I scripts/knife.py apps/web/dist/ws.js \
   '${seatAnew(s)}<div class="rowb">' \
   '<div class="rowb">' \
   --expect-fail the_page_is_checked_without_a_browser \
   -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser
# PN14 it is read off the process number, which an agy seat's row does not have (it never showed)
vw '    let heard = |s: &aib_store::SessionRow| !["cancelled", "failed"].contains(&s.state.as_str());' \
   '    let heard = |s: &aib_store::SessionRow| s.pid != 0;' \
   seats::tests::only_a_seat_that_ran_before_is_said_to_start_anew
# PN15 only an agy seat is told of, a copilot and a grok seat not
vw 'const ANEW_BRANDS: &[&str] = &["agy", "copilot", "grok"];' \
   'const ANEW_BRANDS: &[&str] = &["agy"];' \
   seats::tests::only_a_seat_that_ran_before_is_said_to_start_anew
# PN16 a grok seat alone is left out (afb95 receipt review N1: PN15 goes red at copilot first)
vw 'const ANEW_BRANDS: &[&str] = &["agy", "copilot", "grok"];' \
   'const ANEW_BRANDS: &[&str] = &["agy", "copilot"];' \
   seats::tests::only_a_seat_that_ran_before_is_said_to_start_anew
# PN17 one language says another sentence than the one Andy set on 12-13
python3 -I scripts/knife.py apps/web/dist/ws.js \
   'this AI starts a new conversation and does not remember' \
   'this AI starts a new conversation and may not remember' \
   --expect-fail the_page_is_checked_without_a_browser \
   -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser
