#!/usr/bin/env bash
# aib-knives: os=unix
# GS1–GS2 (fc7f9 12-02; ebab8 12:20, 6770f golive_not_ready): the gate's `golive <domain> <code>
# yes|no` line becomes the row's can_golive, true only on yes; the page shows the go-live
# button only then. Each rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file and test target
gs() { python3 -I scripts/knife.py crates/aibd/src/ez2_host.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "ez2_host::tests::$3"; }
# GS1 the golive line is not read: can_golive never comes, the button stays "not open yet" for ever
gs '        ("golive", "can_golive"),' '' the_golive_line_gives_can_golive_only_on_yes
# GS2 any word reads as yes: a host that says no still lights the button
gs '                r[flag] = json!(can == "yes");' '                r[flag] = json!(!can.is_empty());' the_golive_line_gives_can_golive_only_on_yes
