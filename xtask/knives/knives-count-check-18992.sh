#!/usr/bin/env bash
# aib-xtask knife-count check knives KG1-KG30 (18992 12-13, DESIGN-knife-count r2 §3, r3): a knife that did not run, did
# not bite or is gone without a word is red. Each turns its own test red.
# Run by the "aib-xtask knives (macOS)" step in aibd.yml (one line runs xtask/knives/*.sh). Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kg() { python3 -I scripts/knife.py xtask/src/knife_count.rs "$1" "$2" --expect-fail "$3" \
       -- cargo test -p aib-xtask --locked "knife_count::tests::$3"; }
# KG1 the Windows step is no cell; KG2 a file of another step's is in one
kg '        ("rust", "crate knives (Windows)") => Some(Os::Windows),' \
   '        ("rust", "knives (Windows)") => Some(Os::Windows),' \
   each_file_is_in_the_cell_the_workflow_gives_it
kg '            if mine.is_some() {' '            if mine.is_some() || !f.is_empty() {' \
   each_file_is_in_the_cell_the_workflow_gives_it
# KG3 a file nobody runs; KG4 one two steps run; KG5 one that does not read
kg '                    out.wrong.push(format!("{f}: no step runs it"));' \
   '                    out.wrong.extend(Vec::<String>::new());' \
   a_file_of_no_cell_or_of_two_is_wrong
kg '    out.wrong.extend(twice);' '    out.wrong.extend(twice.into_iter().take(0));' \
   a_file_of_no_cell_or_of_two_is_wrong
kg '            out.wrong.extend(h.unread);' '            out.wrong.extend(h.unread.into_iter().take(0));' \
   a_file_of_no_cell_or_of_two_is_wrong
# KG6 not run, or run twice; KG7 no count; KG8 red; KG9 a limit and `unaffected`
kg '        if times != 1 {' '        if times > 9 {' \
   a_cell_is_right_only_when_each_file_ran_once_and_whole
kg '            wrong.push(format!("{os} {f}: {} counts, not one", said.len()));' '            let _ = said.len();' \
   a_cell_is_right_only_when_each_file_ran_once_and_whole
kg '                if !said.starts_with("rc=0 ") {' '                if !said.starts_with("rc=") {' \
   a_cell_is_right_only_when_each_file_ran_once_and_whole
kg '            } else if !said.starts_with("SKIPPED why=not_this_os")' '            } else if !said.starts_with("SKIPPED ") && !said.starts_with("not_run ")' \
   a_cell_is_right_only_when_each_file_ran_once_and_whole
# KG10 one that did not bite; KG11 fewer run than the file has; KG12 what the runner itself found wrong
kg '        if bit != total {' '        if bit > total {' \
   a_cell_is_right_only_when_each_file_ran_once_and_whole
kg '        if (total, controls) != (own.knives, own.controls) {' '        if (total, controls) > (own.knives, own.controls) {' \
   a_cell_is_right_only_when_each_file_ran_once_and_whole
kg '            wrong.push(format!("{os} {line}"));' '            let _ = line;' \
   a_cell_is_right_only_when_each_file_ran_once_and_whole
# KG13 a file with nothing in it
kg '        if own.knives + own.controls == 0 && !own.left {' '        if own.knives + own.controls == 0 && own.left {' \
   a_file_with_nothing_in_it_is_right_only_when_it_leaves_here
# KG14 fewer than said is no fault; KG15 lines do not add up; KG16 a line that does not read is passed over
kg '        if i64::try_from(less) != Ok(told) {' '        if i64::try_from(less).is_ok_and(|n| n > told && told == 0) {' \
   a_knife_less_is_said_to_the_number
kg '                    *out.entry((file.to_owned(), word(os))).or_insert(0) += n;' \
   '                    *out.entry((file.to_owned(), word(os))).or_insert(0) = n;' \
   a_knife_less_is_said_to_the_number
kg '            words.next().map(|_| (file, n))' '            Some((file, n))' \
   a_knife_less_is_said_to_the_number
# KG17 the other parent is what was before; KG18 what came in from main speaks too
kg '"HEAD^1^{commit}"' '"HEAD^2^{commit}"' \
   before_is_the_first_parent_and_only_its_own_commits_speak
kg '        "HEAD^1..HEAD^2"' '        "HEAD"' \
   before_is_the_first_parent_and_only_its_own_commits_speak
# KG19 a file that leaves is like any other with nothing in it
python3 -I scripts/knife.py xtask/src/knife_here.rs '    out.left = r.ended && out.knives == 0;' '    out.left = r.ended && out.knives > 0;' \
  --expect-fail uname_is_the_one_asked_for -- cargo test -p aib-xtask --locked knife_here::tests::uname_is_the_one_asked_for
# KG20 the first attempt stays; KG21 every attempt is a cell of its own
kg '        if last.get(cell).is_none_or(|(was, _)| *was < n) {' '        if last.get(cell).is_none_or(|(was, _)| *was > n) {' \
   a_cell_run_again_is_read_from_its_last_attempt
kg '    stem.rsplit_once("-a").and_then(of).unwrap_or((stem, 1))' '    stem.rsplit_once("-A").and_then(of).unwrap_or((stem, 1))' \
   a_cell_run_again_is_read_from_its_last_attempt
# KG22-KG26 (afb95 on fcbb4efd7e L2) the parts put together: a system whose cells left nothing; one said not to run
# that did; a commit before that does not read; fewer on a pull request; KG26 fewer on main is said only
kg '            (None, None) => wrong.push(format!("{os}: the cells left nothing")),' \
   '            (None, None) => println!("{os}: the cells left nothing"),' \
   every_part_is_put_together
kg '            (Some(_), Some(_)) => wrong.push(format!("{os}: said not to run, and it left lines")),' \
   '            (Some(_), Some(_)) => println!("{os}: said not to run, and it left lines"),' \
   every_part_is_put_together
kg '    wrong.extend(still);' '    wrong.extend(still.into_iter().take(0));' \
   every_part_is_put_together
kg '        wrong.extend(less);' '        wrong.extend(less.into_iter().take(0));' \
   every_part_is_put_together
kg '    if o.main {' '    if o.main && less.is_empty() {' \
   every_part_is_put_together
# KG27 the knives of a workflow's own lines; KG28 the files every system may run
kg '            .map(|(f, t)| scan_text(f, t).knives.len())' '            .map(|(f, t)| scan_text(f, t).unresolved.len())' \
   what_is_not_held_against_a_run_is_counted
kg '                if header == "any" {' '                if header == "all" {' \
   what_is_not_held_against_a_run_is_counted
# KG29 (afb95 12-13 L2) what this pull request mends is red all the same; KG30 what still does not read is said only
kg '        all.partition(|(_, f)| f.is_some() && !today.contains(f));' \
   '        all.partition(|(_, f)| f.is_none() && !today.contains(f));' \
   what_did_not_read_before_is_wrong_only_while_it_still_does_not
kg '        all.partition(|(_, f)| f.is_some() && !today.contains(f));' \
   '        all.partition(|(_, f)| f.is_some() || !today.contains(f));' \
   what_did_not_read_before_is_wrong_only_while_it_still_does_not
