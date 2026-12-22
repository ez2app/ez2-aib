#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow, 開工前試跑 (crates/aibd/src/dev_flow_try.rs, 2026-12-23): before a team is opened the
# person hears that the project's tests cannot run in a writer's sandbox, not after the work is
# done. A false "it starts" and a false "it does not" are both held, and so is what is run at all.
# Each knife breaks one protection and must turn its own test red. Run from the repo root.
# What is judged is here; what is run, who may ask and the page are in knives-dev-flow-try-run-1223.sh.
set -euo pipefail
umask 022
kt() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_try.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_try::tests::; }

# DTR1 the plugin off, and programs are run all the same
kt '    let db = gate(on, opened)?;' '    let db = gate(on || !on, opened)?;' \
   the_plugin_off_runs_nothing_and_the_project_says_what_is_tried
# DTR2 one that does not start is told as one that does
kt '        Ok(code) => return (NO_START, Some(code)),' '        Ok(code) => return (STARTS, Some(code)),' \
   a_program_that_does_not_start_is_said_with_its_code
# DTR3 the other way: one that starts is told as one that does not
kt '        Ok(0) => {}' '        Ok(1) => {}' \
   a_program_that_does_not_start_is_said_with_its_code
# DTR4 one that fails only with its output where claude keeps it is not told
kt '        Ok(code) => (MAY_NOT_START, Some(code)),' '        Ok(code) => (STARTS, Some(code)),' \
   a_program_that_does_not_start_is_said_with_its_code
# DTR5 a program of the person's own folder, which a seat does not read, is run
kt '    let own = |p: &Path| home.is_some_and(|h| p.starts_with(h));' \
   '    let own = |p: &Path| home.is_some_and(|h| p == h);' \
   a_program_that_does_not_start_is_said_with_its_code
# DTR6 and so is one a link leads there to
kt ' || at.canonicalize().is_ok_and(|p| own(&p))' '' \
   a_program_a_link_leads_home_to_is_not_run
# DTR7 Windows, where claude has no sandbox, is told as Linux short of a tool
kt '        "windows" => Err(NOT_ON_WINDOWS),' '        "windows" => Err(TOOLS_MISSING),' \
   every_system_says_what_sandbox_it_has
# DTR8 Linux without socat is taken as a system that has the sandbox
kt '            (Some(b), Some(_)) => Ok(Fence::Linux(b)),' '            (Some(b), _) => Ok(Fence::Linux(b)),' \
   every_system_says_what_sandbox_it_has
# DTR9 a system with no sandbox goes on with nothing said
kt '    let go = fence.is_none() && ' '    let go = ' \
   it_goes_on_unasked_only_when_a_test_can_run
# DTR10 none of them starts and it goes on with nothing said
kt '.iter().any(|(_, s, _)| *s == STARTS)' '.iter().any(|(_, s, _)| !s.is_empty())' \
   it_goes_on_unasked_only_when_a_test_can_run
# DTR23 the other way: one that starts is not enough, and a project that can be tested is told
#       that its work will not pass
kt '.iter().any(|(_, s, _)| *s == STARTS)' '.iter().all(|(_, s, _)| *s == STARTS)' \
   it_goes_on_unasked_only_when_a_test_can_run
# DTR17 the caller may name what is run
kt '#[serde(deny_unknown_fields)]' '' \
   the_plugin_off_runs_nothing_and_the_project_says_what_is_tried

# DTR24 `npm test`, which a work seat may not run, is taken for node
kt '        "npm" if RUNS.contains(&next) => Some("npm"),' '        "npm" if RUNS.contains(&next) => Some(NODE),' \
   what_is_tried_is_the_command_the_tests_name
# DTR25 the other way: a program a sentence only names is taken for one the tests need
kt '        "python" | "python3" if file => Some("python3"),' '        "python" | "python3" if file || next != "-" => Some("python3"),' \
   what_is_tried_is_the_command_the_tests_name
# DTR26 what is not known is not said: node is tried and taken for the project's own
kt '    let known = !programs.is_empty();' '    let known = programs.len() < 99;' \
   what_is_tried_is_the_command_the_tests_name
# DTR27 one that did not end in time is told as one that does not start
kt '        Err(why) => return (why, None),' '        Err(_) => return (NO_START, None),' \
   a_program_that_does_not_start_is_said_with_its_code
# DTR28 a task put aside still asks for its tests
kt '        .filter(|i| i.skip_at.is_none() && !aside.contains(&i.id))' '        .filter(|i| i.skip_at.is_none() || aside.contains(&i.id))' \
   the_plugin_off_runs_nothing_and_the_project_says_what_is_tried

# DTR0 the control: a change to a comment only must leave every one of these tests green (R18)
cargo run -q --locked -p aib-xtask -- knife-control --name DTR0 \
  --mark crates/aibd/src/dev_flow_try.rs '/// Whether a work seat may run `program` at all.' \
  --run 'test dev_flow_try::tests::=11' \
  -- cargo test -p aibd --locked --lib dev_flow_try::tests::
