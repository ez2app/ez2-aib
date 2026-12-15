#!/usr/bin/env bash
# knife-disk-guard (001c4 12-15; afb95 REVIEW-ticket-ci-knife-disk r1 (i)): the first command of each knife
# step of the rust job. The self-hosted Mac's target grew to 61 GB inside one job (the job-completed hook empties
# the workspace after every job, so nothing is carried over): every knife step builds its own test executables.
# Over the limit ⇒ delete only the test executables in target/<profile>/deps (no .rlib / .rmeta / .d / .dylib, so
# the dependencies stay built). Cost: the next cargo test rebuilds each test target it needs again: an integration
# test re-compiles its own file, a crate's lib unit tests re-compile the whole crate (aibd: minutes).
# The path must be absolute; target a link, not a directory, or without the cargo marker fails the step (no
# `|| true`); no target at all is fine (afb95 M1).
set -euo pipefail
os="${RUNNER_OS:?RUNNER_OS unset}"
if [ "$os" != macOS ]; then echo "knife-disk-guard: $os, not used"; exit 0; fi
max_gb="${AIB_KNIFE_TARGET_MAX_GB:-40}"
case "$max_gb" in '' | *[!0-9]*) echo "::error::knife-disk-guard: AIB_KNIFE_TARGET_MAX_GB=$max_gb is not a whole number"; exit 1 ;; esac
ws="${GITHUB_WORKSPACE:?GITHUB_WORKSPACE unset}"
case "$ws" in /?*) ;; *) echo "::error::knife-disk-guard: GITHUB_WORKSPACE=$ws is not an absolute path"; exit 1 ;; esac
t="$ws/target"
if [ -L "$t" ]; then echo "::error::knife-disk-guard: $t is a link"; exit 1; fi
# no target yet (cache miss and this is the first step to call cargo): nothing to trim
if [ ! -e "$t" ]; then echo "knife-disk-guard: no $t yet, nothing to trim"; exit 0; fi
if [ ! -d "$t" ]; then echo "::error::knife-disk-guard: $t is not a directory"; exit 1; fi
if [ ! -f "$t/CACHEDIR.TAG" ]; then echo "::error::knife-disk-guard: $t/CACHEDIR.TAG missing (not a cargo target)"; exit 1; fi
s=$SECONDS
kb=$(du -skx "$t" | cut -f1)
echo "knife-disk-guard: target $((kb / 1048576)) GiB, limit $max_gb GiB (du $((SECONDS - s))s)"
if [ "$kb" -le $((max_gb * 1048576)) ]; then exit 0; fi
# depth 3 = target/<profile>/deps/<file>; -type f leaves links alone; a test executable has no dot in its name
n=$(find "$t" -mindepth 3 -maxdepth 3 -path "$t/*/deps/*" -type f -perm -u+x ! -name '*.*' -print -delete | wc -l)
kb2=$(du -skx "$t" | cut -f1)
echo "knife-disk-guard: deleted $((n)) test executables, target $((kb / 1048576)) -> $((kb2 / 1048576)) GiB"
