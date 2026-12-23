#!/usr/bin/env bash
# aib-xtask knife-groups knives: the groups the knives are run in on GitHub, and what is said of
# them. A knife must not be lost between two groups, and no time must not look like a hole.
# Run by the "aib-xtask knives (macOS)" step in aibd.yml (one line runs xtask/knives/*.sh).
# Run from the repo root. Each knife must turn its own test red.
#
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kng() { python3 -I scripts/knife.py xtask/src/knife_groups.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aib-xtask --locked "knife_groups::tests::$3"; }
# KNG1 a plan that lost a knife or has one twice is taken
kng $'        if want != have {\n            return Err(format!(' \
    $'        if false {\n            return Err(format!(' \
    a_plan_that_loses_a_knife_or_has_one_twice_is_refused
# KNG2 a plan that leaves a whole script out is taken
kng '            return Err(format!("the plan leaves out {path}"));' \
    '            continue;' \
    a_plan_that_loses_a_knife_or_has_one_twice_is_refused
# KNG3 a part that does not read as its own knives is run all the same
kng $'    if want != have {\n        return Err("it cannot be cut' \
    $'    if want != have && part.is_empty() {\n        return Err("it cannot be cut' \
    a_part_keeps_each_line_in_its_place_and_reads_as_its_own_knives
# KNG4 of another part's knife only its first line is taken out
kng '            lines[from - 1..to].fill("");' \
    '            lines[from - 1..to.min(*from)].fill("");' \
    a_part_keeps_each_line_in_its_place_and_reads_as_its_own_knives
# KNG5 a long script stays whole
kng '    let rows = if all <= WHOLE_MINS * 600 {' \
    '    let rows = if all <= WHOLE_MINS * 600_000 {' \
    a_long_script_is_cut_into_even_parts_and_a_short_one_is_not
# KNG6 a script nobody measured is taken to need no more than it looks
kng '            _ => (self.row(items) * 4 / 3, false),' \
    '            _ => (self.row(items), false),' \
    a_script_not_measured_is_taken_to_need_a_third_more_and_one_that_grew_its_share
# KNG7 a group may be over the cap
kng '        if g.iter().all(|g| load(g) <= cap) {' \
    '        if g.iter().any(|g| load(g) <= cap) {' \
    as_many_groups_as_the_time_asks_for_and_no_more
# KNG8 a hole is said to be no more than no time
kng '        if !(self.missed.is_empty() && self.not_judged.is_empty() && self.wrong.is_empty()) {' \
    '        if !(self.not_judged.is_empty() && self.wrong.is_empty()) {' \
    no_time_and_a_hole_are_two_reds
# KNG9 a knife nobody ran is left out of the count of those not reached
kng '                    [] | [Said::NotReached] => {' \
    $'                    [] => {}\n                    [Said::NotReached] => {' \
    no_time_and_a_hole_are_two_reds
# KNG10 a red control is green
kng '                    [Said::ControlGreen] if !knife => {}' \
    '                    [Said::ControlGreen | Said::ControlRed] if !knife => {}' \
    a_red_control_and_a_result_that_does_not_belong_are_never_green
# KNG11 a result of a knife not in the plan is not looked at
kng '            t.wrong.push(format!("{path} {name}: not in this plan"));' \
    '            let _ = (path, name);' \
    a_red_control_and_a_result_that_does_not_belong_are_never_green
# KNG12 a bite counts though its command was red by itself at the end
kng '                    [Said::Bit, Said::EndGreen] if knife => t.bit += 1,' \
    '                    [Said::Bit, Said::EndGreen | Said::EndRed] if knife => t.bit += 1,' \
    a_bite_counts_when_its_command_is_still_green_at_the_end
# KNG13 a bite not looked at again at the end counts
kng '                    [Said::Bit] if knife => {' \
    $'                    [Said::Bit] if knife => t.bit += 1,\n                    [Said::NotReached, Said::NotReached] if knife => {' \
    a_bite_counts_when_its_command_is_still_green_at_the_end
# KNG14 a group that waits is not said to wait
kng '            Job::Waits => "還在排隊，不是壞了；前面的跑完就會開始".into(),' \
    '            Job::Waits => t.verdict(),' \
    a_group_that_waits_is_said_to_wait_and_one_that_left_nothing_to_be_broken
# KNG15 results of another tree are counted
kng '            .or_else(|| one("樹", &self.tree, &of.tree))' \
    '' \
    results_of_another_commit_or_plan_are_not_counted_and_the_last_attempt_is
# KNG16 results of another commit are counted
kng '        one("提交", &self.commit, &of.commit)' \
    '        one("提交", &of.commit, &of.commit)' \
    results_of_another_commit_or_plan_are_not_counted_and_the_last_attempt_is
# KNG17 the first attempt counts, not the last
kng '            .is_none_or(|was| was.attempt < c.attempt)' \
    '            .is_none_or(|was| was.attempt > c.attempt)' \
    results_of_another_commit_or_plan_are_not_counted_and_the_last_attempt_is
# KNG18 a script half done is said to have run
kng '        if own.len() != n {' \
    '        if own.is_empty() {' \
    parts_are_added_up_for_the_counter_and_a_script_half_done_is_not_said_to_have_run
# KNG19 the zone is taken from two lines above
kng '        let above = line_of(&i.name)?.checked_sub(2)?;' \
    '        let above = line_of(&i.name)?.checked_sub(3)?;' \
    a_knife_that_asks_for_a_zone_is_run_after_the_others_and_looked_at_there
# KNG20 a knife that asks for a zone is run on the computer's own
kng '        by.entry(zones.get(n).cloned())' \
    '        by.entry(zones.get(n).cloned().filter(|_| false))' \
    a_knife_that_asks_for_a_zone_is_run_after_the_others_and_looked_at_there
# KNG21 what bit on its zone is looked at once more off it
kng '    bit.difference(&ended).copied().collect()' \
    '    bit.union(&ended).copied().collect()' \
    a_knife_that_asks_for_a_zone_is_run_after_the_others_and_looked_at_there
# KNG22 what stopped half way or ran nothing at the end is green by its exit
kng '            Noop::Green => Said::EndGreen,' \
    '            Noop::Green | Noop::NotSeenPassing(_) => Said::EndGreen,' \
    a_bite_counts_at_the_end_only_when_its_own_test_is_seen_passing
# KNG23 what said FAILED and left with 0 at the end is green
kng '            Noop::Green => Said::EndGreen,' \
    '            Noop::Green | Noop::Red => Said::EndGreen,' \
    a_bite_counts_at_the_end_only_when_its_own_test_is_seen_passing

echo "KNIVES-OK knife-groups 23"
