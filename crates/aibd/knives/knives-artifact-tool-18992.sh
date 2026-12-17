#!/usr/bin/env bash
# aib-knives: os=unix
# AT1–AT2 (18992 12-17; DESIGN-artifact-post-aibd, afb95 artifact MCP r1): claude's work and dgrs
# seats are given the artifact_post tool, a safe, host or site seat is not (aibd refuses those
# too: knives-artifact-input-18992.sh AI4). Broken, it turns its test red and still builds under
# -D warnings. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# AT1 a work / dgrs seat is not given the tool (reason: artifact_tool)
python3 -I scripts/knife.py crates/aibd/src/seats.rs '        allowed.push(ARTIFACT_TOOL);' '        allowed.push(VERIFY_TOOL);' \
  --expect-fail only_a_work_or_dgrs_seat_is_let_use_the_flow_tool \
  -- cargo test -p aibd --locked --lib seats::tests::only_a_work_or_dgrs_seat_is_let_use_the_flow_tool
# AT2 (afb95 REVIEW-r45-18992-top L4) every seat (safe, host, site) is given the tool
python3 -I scripts/knife.py crates/aibd/src/seats.rs '    if receipt_tool_for(mode) {' '    allowed.push(ARTIFACT_TOOL); if receipt_tool_for(mode) {' \
  --expect-fail only_a_work_or_dgrs_seat_is_let_use_the_flow_tool \
  -- cargo test -p aibd --locked --lib seats::tests::only_a_work_or_dgrs_seat_is_let_use_the_flow_tool
