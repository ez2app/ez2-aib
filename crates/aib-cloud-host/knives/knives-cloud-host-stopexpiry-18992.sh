#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# SX1-SX12 (18992 12-10, DECISION-ssh-simple-first): a key's end cuts what is still open, once, at its own sites, though
# its line is gone; what may still be open is said and tried again. Each knife, put in, must turn its test red. Run from
# the repo root.
set -euo pipefail
k() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1.rs" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aib-cloud-host --locked "$4"; }
# SX1 cut again every minute
k stopexpiry '            None => paid(host, at, (tenant, site), &due.debts)' \
  '            None => paid(host, at, (tenant, site), &due.debts[..0]) // knife' \
  stopexpiry::tests::an_end_that_came_is_cut_once
# SX2 cut once only: who was being let in stays
k stopexpiry '    for round in 0..2 {' '    for round in 1..2 { // knife' \
  stopexpiry::tests::an_end_that_came_is_cut_once
# SX3 an end to come
k stopexpiry '        if *end > now {' '        if *end > now + 3600 { // knife' \
  stopexpiry::tests::nobody_is_cut_for_an_end_to_come_a_key_taken_away_or_another_site
# SX4 a key that was taken away
k stopexpiry '            if revoked || word("use")' '            if (revoked && false) || word("use")' \
  stopexpiry::tests::nobody_is_cut_for_an_end_to_come_a_key_taken_away_or_another_site
# SX5 a site the key is not at
k stopexpiry '        if !sites.iter().any(|s| s == site) {' '        if !sites.iter().any(|s| s == site) && false { // knife' \
  stopexpiry::tests::nobody_is_cut_for_an_end_to_come_a_key_taken_away_or_another_site
# SX6 a cut that failed is paid
k stopexpiry '                failed.insert(site, w);' '                failed.insert(site, w); failed.clear(); // knife' \
  stopexpiry::tests::what_may_still_be_open_is_said_and_tried_again
# SX7 a roster that does not read has no ends
k stopexpiry '            said.push(bad(tenant, "roster_unread"));' '            let _ = bad(tenant, "roster_unread"); // knife' \
  stopexpiry::tests::what_may_still_be_open_is_said_and_tried_again
# SX8 the timer does not ask for the ends when the stops cannot be read
k stopline '            return timer_said(stops, &cut_ended(host));' \
  '            return timer_said(stops.clone(), &if stops.is_ok() { cut_ended(host) } else { Vec::new() }); // knife' \
  sshkeycmd::tests::the_timer_cuts_an_end_though_the_list_does_not_read
# SX9 what cannot be written down has everybody cut every minute
k stopexpiry '        if debt.is_some() || its_minute || now.saturating_sub(*end) < 60 {' \
  '        if debt.is_some() || its_minute || now.saturating_sub(*end) < 60 || true { // knife' \
  stopexpiry::tests::an_end_that_cannot_be_written_down_is_not_cut_every_minute
# SX10 what cannot be written down waits up to ten minutes for its first cut
k stopexpiry '        if debt.is_some() || its_minute || now.saturating_sub(*end) < 60 {' \
  '        if debt.is_some() || its_minute || (now.saturating_sub(*end) < 60 && false) { // knife' \
  stopexpiry::tests::an_end_that_cannot_be_written_down_is_not_cut_every_minute
# SX11 the clock went back: the record of the first cut has the second one passed over
k stopexpiry '                out.unwritten |= !jump.is_some_and(|l| stopowed::forget(&l, at, of, &old));' \
  '                out.unwritten |= !jump.is_some_and(|_| old.since < u64::MAX); // knife' \
  stopexpiry::tests::an_end_that_comes_again_is_cut_again
# SX12 nothing is said in the minutes between the cuts
k stopexpiry '            } else if due.unwritten {' '            } else if due.unwritten && false { // knife' \
  stopexpiry::tests::an_end_that_cannot_be_written_down_is_not_cut_every_minute
