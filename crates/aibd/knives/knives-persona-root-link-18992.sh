#!/usr/bin/env bash
# aib-knives: os=unix
# PR (BUG-persona-path-symlink-5b560-1209; afb95 PREREAD-persona-root-symlink): a persona card under the vault root cards.json names, under any
# name and whether that root is a link or not, is written; a linked folder below the root, a linked card or a `..` part is still refused;
# the refusal's log names the card with the home folder as ~.
# Every mutant keeps the changed name in use, so it builds under -D warnings and only an assertion can catch it.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
p() { python3 -I scripts/knife.py crates/aibd/src/persona_write.rs "$1" "$2" --expect-fail "persona_write::tests::$3" -- cargo test -p aibd --locked --lib "persona_write::tests::$3"; }
# PR-K1 the card keeps the registry's linked root (the bug: every write refused as a link)
p '        .and_then(|p| under_real_root(&text, p));' '        .and_then(|p| under_real_root(&text, p).map(|_| p.to_path_buf()));' a_card_is_written_under_any_root_name_linked_or_not
# PR-K2 a linked folder below the root is let through
p '    if !same_path(&real, path) {' '    if !same_path(&real, path) && real.as_os_str().is_empty() {' below_a_linked_root_a_link_or_a_second_name_is_refused
# PR-K3 the whole card path is followed, not only the root (a link below the root becomes its target)
p '    Ok(real.join(rel))' '    Ok(std::fs::canonicalize(real.join(rel)).unwrap_or(real))' below_a_linked_root_a_link_or_a_second_name_is_refused
# PR-K4 the log keeps the home folder
p '        Some(rest) => format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display()),' '        Some(rest) => format!("~{}{}", std::path::MAIN_SEPARATOR, p.join(rest).display()),' the_log_writes_home_as_tilde
# PR-K5 a `..` (or no part at all) below the root is let through
p '    if !plain {' '    if !plain && rel.as_os_str().len() > 4096 {' only_plain_parts_below_the_root
# PR-K6 the home is matched as text, not whole parts (/Users/andyx read as ~x; aeb5c N1)
p '        .and_then(|h| p.strip_prefix(h).ok())' '        .and_then(|h| p.strip_prefix(h.parent().unwrap_or(h)).ok())' the_log_writes_home_as_tilde
