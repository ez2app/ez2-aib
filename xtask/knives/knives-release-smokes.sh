#!/usr/bin/env bash
# aib-knives: os=unix
# The release's smokes are aib-verify's, not Python's (12-23): built after aibd and by itself, run on
# the built file and again on the uploaded one, red when they are. Each knife cuts one of those lines
# out of the workflow and `aib-xtask release-wf` (its test) must say so. Run from the repo root.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
wf() { python3 -I scripts/knife.py .github/workflows/aibd-release.yml "$1" "$2" \
         --expect-fail the_repo_passes_release_wf \
         -- cargo test -p aib-xtask --locked release_wf::tests::the_repo_passes_release_wf; }
# RS0 control: a comment of the workflow changes
cargo run -q --locked -p aib-xtask -- knife-control --name RS0 \
  --mark .github/workflows/aibd-release.yml '          # shipped aibd is built. Test only, never a release asset.' \
  --run 'test release_wf::tests::=1' \
  -- cargo test -p aib-xtask --locked release_wf::tests
# RS1 the smokes' program in one build with aibd: the shipped aibd's crates get its features too
wf '          cargo build --release --locked -p aibd -p aib-fixture-tree --target "$TARGET"' \
   '          cargo build --release --locked -p aibd -p aib-fixture-tree -p aib-verify --target "$TARGET"'
# RS2 it is not built
wf '          cargo build --release --locked -p aib-verify --target "$TARGET"' '          true'
# RS3 the built aibd is not asked
wf '          if "target/${TARGET}/release/aib-verify${EXE}" api-smoke "dist/${NAME}"; then' '          if true; then'
# RS4 an aibd without sessions passes
wf '/release/aib-verify${EXE}" sessions-smoke --require --fixture' '/release/aib-verify${EXE}" sessions-smoke --fixture'
# RS5 verify asks the built file's copy of the checkout, not the one downloaded
wf '          if "../fx/aib-verify${EXE}" api-smoke "./$NAME"; then' '          if "../fx/aib-verify${EXE}" api-smoke "../dist/$NAME"; then'
# RS6 verify has no program to ask with
wf '            target/${{ matrix.target }}/release/aib-verify${{ matrix.exe }}' '            target/${{ matrix.target }}/release/aib-verify.d'
# RS7 a change to the smokes does not run the workflow
wf '      - "crates/aib-verify/src/**"' '      - "crates/aib-verify/README.md"'
# RS8 the version is the first one in Cargo.toml, not the workspace's
wf '/^\[workspace\.package\]/,/^\[/s/^version *' '/^\[/,/^\[/s/^version *'
# RS9 a Cargo.toml that says no version is let through
wf '          [ -n "$ver" ] || {' '          [ -z "" ] || {'
# RS10 the verify job's `../fx/...` goes to aibd with its `..`: a good aibd is red there
python3 -I scripts/knife.py crates/aib-verify/src/smoke.rs '                out.pop();' '                out.push(c); // knife' \
  --expect-fail a_fixture_given_from_the_folder_beside_passes \
  -- cargo test -p aib-verify --locked --test smoke a_fixture_given_from_the_folder_beside_passes
# RS11 anything on stderr counts as "no such process"
python3 -I scripts/knife.py crates/aib-verify/src/smoke.rs 's.trim_start().starts_with("INFO:") && ' '!s.trim().is_empty() && ' \
  --expect-fail only_clear_words_of_tasklist_are_gone \
  -- cargo test -p aib-verify --locked only_clear_words_of_tasklist_are_gone
# RS12 what went wrong with the question counts as "no such process"
python3 -I scripts/knife.py crates/aib-verify/src/smoke.rs 'rows.iter().any(bad)' 'rows.iter().all(bad) && err == "x"' \
  --expect-fail only_clear_words_of_tasklist_are_gone \
  -- cargo test -p aib-verify --locked only_clear_words_of_tasklist_are_gone
