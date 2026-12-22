#!/usr/bin/env bash
# aib-knives: os=unix
# The one knife step's own knives (S66-loop, DESIGN-knives-loop-ebb36-1117 r0 "刀(本張自己的)"; 7b81e 11-17):
# each knife takes one rule of crates/aib-knife/run-knives.sh away and must turn its own test in
# xtask/src/run_knives.rs red. Run by the "crate knives" step like every crates/*/knives/*.sh.
# Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
set -eu
rk() { python3 -I scripts/knife.py crates/aib-knife/run-knives.sh "$1" "$2" \
         --expect-fail "$3" -- cargo test -p aib-xtask --locked "$3"; }
# RK1 a script for another OS runs anyway
rk '    *) [ "$want_os" = "$here" ] && ok=1 || ok=0 ;;' '    *) ok=1 ;; # knife: every OS is this one' \
  the_scripts_of_the_job_run_and_the_other_os_is_skipped
# RK2 a script of another job runs in this one (it would run twice: here and in its own job)
rk '  [ "$want_job" = "$job" ] || continue' '  [ "$want_job" = "$job" ] || true # knife: any job' \
  the_scripts_of_the_job_run_and_the_other_os_is_skipped
# RK3 the watchdog never fires: a script over its limit runs to its end and reads as green
rk '    if [ $((SECONDS - start)) -ge $((limit * per_min)) ]; then' '    if false; then # knife: no limit' \
  a_script_over_its_limit_is_killed_with_its_children_and_red
# RK4 no process group of its own: the kill reaches the script but not the children it left
rk '  set -m' '  : # knife: no process group' \
  a_script_over_its_limit_is_killed_with_its_children_and_red
# RK5 one red script stops the rest
rk '    [ "$rc" = 0 ] || bad+=("$f")' '    [ "$rc" = 0 ] || { bad+=("$f"); break; } # knife: stop at the first red' \
  one_red_script_does_not_stop_the_others_and_the_run_is_red
# RK6 a bad header is printed but the run stays green
rk $'    echo "KNIVES-HEADER-BAD $f: $broken"\n    bad+=("$f")' '    echo "KNIVES-HEADER-BAD $f: $broken" # knife: not red' \
  a_bad_header_and_a_job_with_no_script_are_red
# RK7 a job with no script at all reads as clean (a broken glob would)
rk 'if [ "$mine" = 0 ]; then' 'if false; then # knife' \
  a_bad_header_and_a_job_with_no_script_are_red
# RK8 an env header leaks into every later script
rk '  envs=()' '  : # knife: envs never reset' \
  an_env_header_reaches_only_its_own_script
# S88-split shards (f1fae 11-20; Andy 11-20 00:2x "刀步拆平行那條直接做")
# RK9 every shard runs every script (N cells would run each script N times)
rk '  if [ $(((turn - 1) % shard_n + 1)) != "$shard_k" ]; then' '  if false; then # knife: no shard' \
  shards_take_turns_over_the_scripts_that_run_here_and_together_run_each_once
# RK10 turns are counted over the job's scripts of every OS: a script that cannot run here takes a turn
rk '  here_ok=$((here_ok + 1))' '  here_ok=$mine # knife: other OS takes a turn' \
  shards_take_turns_over_the_scripts_that_run_here_and_together_run_each_once
# RK11 a shard that ran nothing reads as clean (more cells than scripts would hide a lost script)
rk 'if [ "$shard_n" != 1 ] && [ "$ran" = 0 ]; then' 'if false; then # knife' \
  a_shard_that_gets_no_script_is_red_and_a_shard_not_k_of_n_is_refused
# RK12 a shard that is not k/N is read as "all"
rk '  exit 2' '  shard_k=1 shard_n=1 # knife: anything is all' \
  a_shard_that_gets_no_script_is_red_and_a_shard_not_k_of_n_is_refused
# RK13 k above N is taken (4/3 runs nothing instead of being refused)
rk ' && [ "${BASH_REMATCH[1]}" -le "${BASH_REMATCH[2]}" ]; then' '; then # knife: no k <= N' \
  a_shard_that_gets_no_script_is_red_and_a_shard_not_k_of_n_is_refused
# RK14 the shard reaches the scripts it runs
rk '  unset AIB_KNIVES_SHARD' '  : # knife: kept' \
  the_scripts_do_not_see_the_shard
# N-run-knives-miss-red (f1fae 11-20; 5d33a M): a knife that did not bite is red whatever its script returned
# RK15 a script that returns 0 over a MISSES / INVALID / "pattern found" line stays green
rk '    if [ "$rc" = 0 ] && [ "$missed" != 0 ]; then' '    if false; then # knife: only the rc counts' \
  a_script_that_returns_0_over_a_knife_that_missed_is_red
# RK16 nothing is kept of the script's output: no line is ever counted
rk $'  missed=$(grep -Ec \'^KNIFE(-BUILD)? .*: (MISSES|INVALID|pattern found )\' "$out")' '  missed=0 # knife: not read' \
  a_script_that_returns_0_over_a_knife_that_missed_is_red
# RK17 only knife.py's lines are read: a compile-time knife (knife-build.py prints KNIFE-BUILD) that missed stays green
rk "'^KNIFE(-BUILD)? .*: (MISSES|INVALID|pattern found )'" "'^KNIFE .*: (MISSES|INVALID|pattern found )'" \
  a_script_that_returns_0_over_a_knife_that_missed_is_red
# Shards by time (Andy 11-22): AIB_KNIVES_PLAN names each script's cell, AIB_KNIVES_LIST prints what would run
# RK18 the plan is read and not used: the cells take turns in name order as before
rk '        turn=${plan_k[$pi]}' '        turn=$here_ok # knife: the plan is not used' \
  a_plan_names_each_scripts_cell_and_the_cells_together_run_each_once
# RK19 a script the plan does not name is in no cell at all, and no cell says so
rk '    if [ "$turn" = 0 ]; then' '    if false; then # knife: not red' \
  a_script_that_runs_here_and_is_not_in_the_plan_is_red_in_every_cell
# RK20 a cell number above N is taken (that script would run in no cell)
rk ' && [ "${BASH_REMATCH[1]}" -le "$shard_n" ]; then' '; then # knife: any k' \
  a_plan_that_is_not_read_or_not_understood_is_refused
# RK21 a plan that cannot be read is no plan: the run goes on without one
rk '  [ -r "$plan_file" ] || { echo "AIB_KNIVES_PLAN=$plan_file cannot be read"; exit 2; }' '  : # knife: not checked' \
  a_plan_that_is_not_read_or_not_understood_is_refused
# RK22 list mode runs the scripts
rk '  if [ -n "$list_only" ]; then' '  if false; then # knife: list mode runs' \
  list_mode_prints_the_scripts_that_would_run_here_and_runs_none
# RK23 the plan and the list reach the scripts (a knife that runs this file under test would use them)
rk 'unset AIB_KNIVES_LIST AIB_KNIVES_PLAN' ': # knife: kept' \
  the_scripts_do_not_see_the_plan_or_the_list
# E3: AIB_KNIVES_ONLY_OS keeps only the listed header oses (the Linux / macOS cells split the scripts)
# RK24 the list is read and not used: every cell runs every script of its OS (a script would run twice)
rk '    *) ok=0 ;;' '    *) ;; # knife: the list is not used' \
  only_os_keeps_the_listed_oses_and_does_not_reach_the_scripts
# RK25 the list reaches the scripts
rk 'AIB_SKIP_FILES AIB_KNIVES_ONLY_OS' 'AIB_SKIP_FILES # knife: kept' \
  only_os_keeps_the_listed_oses_and_does_not_reach_the_scripts
# With AIB_KNIVES_RUNNER not set the scripts are run by an aib-knife (12-23), not by bash
# RK26 the first aib-knife on PATH is taken, also one in the tree
rk '      "$PWD"/* | "$tree"/*) ;;' '      "$PWD"/no) ;; # knife: one in the tree' \
  with_nothing_set_an_aib_knife_out_of_the_tree_runs_the_scripts
# RK27 there is none on PATH and bash runs them
rk '  if [ -z "$runner" ]; then' '  if false; then # knife: none is built' \
  with_nothing_set_an_aib_knife_out_of_the_tree_runs_the_scripts
# RK28 the word bash is taken for a path
rk 'if [ "$runner" = bash ]; then' 'if false; then # knife' \
  with_nothing_set_an_aib_knife_out_of_the_tree_runs_the_scripts
# RK29 a list needs a program: one is built where nothing is run
rk 'elif [ -z "$runner" ] && [ -z "$list_only" ]; then' 'elif [ -z "$runner" ]; then # knife' \
  with_nothing_set_an_aib_knife_out_of_the_tree_runs_the_scripts
# RK30 the one built here is left behind
rk ' ${built:+"$built"}' '' with_nothing_set_an_aib_knife_out_of_the_tree_runs_the_scripts
# RK31 a link on PATH that leads back into the tree is taken
rk '    real=$(cd "$(dirname "$at")" 2>/dev/null && pwd -P)/' '    real=$at # knife: the name, not the place' \
  with_nothing_set_an_aib_knife_out_of_the_tree_runs_the_scripts
# RK32 a link to the program is taken, wherever it leads
rk '    [ ! -L "$at" ] || real=""' '    : # knife: a link is taken' \
  with_nothing_set_an_aib_knife_out_of_the_tree_runs_the_scripts
# RK33 the runner asked for may be a link into the tree
rk '  [ ! -L "$runner" ] ||' '  true ||' a_runner_in_the_tree_or_not_there_is_refused
# RK34 its folder may be one
rk '    "$(pwd -P)"/*) echo' '    "$(pwd -P)"/no) echo' a_runner_in_the_tree_or_not_there_is_refused
