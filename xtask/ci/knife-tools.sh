#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
# The program the knife steps of a job start (`aib-knife scripts/knife.py FILE OLD NEW ...`,
# `aib-knife --in-place <knives.sh>`): built here, copied to $RUNNER_TEMP/knife-tools and put on the PATH
# of the steps that follow. Out of the tree on purpose: some knives build aib-knife again. No Python.
#
#   bash xtask/ci/knife-tools.sh        from the repo root; Windows: in Git's bash
set -euo pipefail
tmp=${RUNNER_TEMP:?no RUNNER_TEMP}
exe=""
case "$(uname -s)" in
  MINGW* | MSYS* | CYGWIN*) tmp=$(cygpath -u "$tmp") exe=.exe ;;
esac
dir=$tmp/knife-tools
cargo build -q --locked -p aib-knife
mkdir -p "$dir"
# a new file, not the old one written over: a copy left by an earlier try may still run
rm -f "$dir/aib-knife$exe"
cp "${CARGO_TARGET_DIR:-target}/debug/aib-knife$exe" "$dir/aib-knife$exe"
# it starts, and it reads rustc's words, before a knife step relies on it
"$dir/aib-knife$exe" scripts/knife-build.py --self-test
# GitHub reads the line as this system writes a path
if [ -n "$exe" ]; then dir=$(cygpath -w "$dir"); fi
printf '%s\n' "$dir" >> "${GITHUB_PATH:?no GITHUB_PATH}"
