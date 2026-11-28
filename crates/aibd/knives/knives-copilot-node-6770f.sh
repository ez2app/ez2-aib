#!/usr/bin/env bash
# aib-knives: os=unix   # the tests make links and fake executables (cfg(unix))
# CN1–CN8 (6770f; Andy 11-28 17:07「其他 ai 品牌…用他們原生的安裝」; 3e53b REVIEW-addai-08de5 末段 1–5):
# copilot as npm installs it opens only as copilot, with no signer, from npm's global folder of an
# official place, run as <official node> <entry> (never its #! line, which looks node up on PATH);
# claude / codex / grok are not let through as node files; the system window says it has no signer.
# Broken, each turns its test red and still builds under -D warnings. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file
an() { python3 -I scripts/knife.py crates/aibd/src/allowlist.rs "$1" "$2" --expect-fail "allowlist::tests::$3" \
  -- cargo test -p aibd --locked --lib "allowlist::tests::$3"; }
# CN1 (3e53b 4) a node file listed as claude (or with a signer) opens as copilot does
an '            .all(|e| e.name == "copilot" && e.signer.is_none())' '            .all(|e| e.name == "copilot" || e.signer.is_none()) // knife' copilot_runs_with_an_official_node_and_its_own_entry_only
# CN2 (3e53b 3) copilot's entry is taken outside npm's folder of the official places
an '    is_entry && under_one(real, &places.npm)' '    is_entry && (under_one(real, &places.npm) || !places.npm.is_empty()) // knife' copilot_runs_with_an_official_node_and_its_own_entry_only
# CN3 (3e53b 3) a node link leading out of the official places runs copilot
an '        if !under_one(&real, &places.node) {' '        if !under_one(&real, &places.node) && false { // knife' copilot_runs_with_an_official_node_and_its_own_entry_only
# CN4 copilot is started by its #! line (node looked up on PATH)
an '        || kind_of(&real, &head) != Kind::Node' '        || kind_of(&real, &head) == Kind::Node // knife' copilot_runs_with_an_official_node_and_its_own_entry_only
# CN5 the official node is not put in front of the entry
an '    Ok(std::iter::once(node)' '    Ok(std::iter::once(node).filter(|_| false) // knife' copilot_runs_with_an_official_node_and_its_own_entry_only
# CN6 copilot's npm entry is not copilot (its pin, its tools-off checks, its MCP list are skipped)
python3 -I scripts/knife.py crates/aibd/src/copilot_wire.rs \
  '    stem.eq_ignore_ascii_case("copilot") || is_copilot_entry(prog)' \
  '    stem.eq_ignore_ascii_case("copilot") || (is_copilot_entry(prog) && false) // knife' \
  --expect-fail copilot_wire::tests::copilot_s_npm_entry_is_copilot \
  -- cargo test -p aibd --locked --lib copilot_wire::tests::copilot_s_npm_entry_is_copilot
# CN7 (3e53b 2) the system window does not say copilot has no signer
python3 -I scripts/knife.py crates/aibd/src/session_policy_setup.rs \
  '        words.push_str(&format!("({NODE_WORDS})"));' \
  '        words.push_str(""); // knife' \
  --expect-fail session_policy_setup::tests::copilot_as_npm_installs_it_is_found_and_written_with_no_signer \
  -- cargo test -p aibd --locked --lib session_policy_setup::tests::copilot_as_npm_installs_it_is_found_and_written_with_no_signer
# CN8 (3e53b 3) the page finds copilot outside npm's folder of the official places
python3 -I scripts/knife.py crates/aibd/src/session_policy_setup.rs \
  '        } else if !allowlist::copilot_entry_in(&real, places) {' \
  '        } else if !allowlist::copilot_entry_in(&real, places) && false { // knife' \
  --expect-fail session_policy_setup::tests::copilot_as_npm_installs_it_is_found_and_written_with_no_signer \
  -- cargo test -p aibd --locked --lib session_policy_setup::tests::copilot_as_npm_installs_it_is_found_and_written_with_no_signer
