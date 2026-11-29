#!/usr/bin/env bash
# aib-knives: job=aibd-knives
# SB1-SB4 (6770f 11-29; 3e53b on ec1d48f842): an undo puts back a seat's switch that was written pending and made, leaves
# alone one never made, and the undo asks seat_back for every seat step. Each knife, put in, must turn the test red.
# Run from the repo root.
set -eo pipefail
set -eu
T=a_seat_switch_left_pending_goes_back_when_its_row_is_there
sb() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "merge_plan::tests::$T" \
         -- cargo test -p aibd --locked --lib "merge_plan::tests::$T"; }
# SB1 a pending step that was made stays (the gap as it was)
sb crates/aibd/src/merge_plan.rs \
   '        (StepState::Done | StepState::Pending, true) => SeatBack::Restore,' \
   '        (StepState::Done, true) => SeatBack::Restore, (StepState::Pending, true) => SeatBack::Skip, // knife'
# SB2 a pending step never made is listed as switched
sb crates/aibd/src/merge_plan.rs \
   '        (StepState::Undone, _) | (StepState::Pending, false) => SeatBack::Skip,' \
   '        (StepState::Undone, _) => SeatBack::Skip, (StepState::Pending, false) => SeatBack::Switched, // knife'
# SB3 the undo looks at done steps only again
sb crates/aibd/src/merge_acts.rs \
   '            "seat_next_persona" => {' \
   '            "seat_next_persona" if state == StepState::Done => { // knife'
# SB4 a row that cannot be read is skipped without a word (3e53b L1)
sb crates/aibd/src/merge_acts.rs \
   '                            settle(false, || false, &s.target, &mut kept_changed);
                        }
                        continue;' \
   '                            let _ = &mut kept_changed; // knife
                        }
                        continue;'
