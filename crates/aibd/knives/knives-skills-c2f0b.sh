#!/usr/bin/env bash
# aib-knives: os=unix
# K1–K5, K7 Skill 分頁 backend (DESIGN-skill-manage-ebab8-1127 r1; 3e53b PRE-READ-skill-manage r1, knives at
# its end; K6 is the page's, fc7f9): the fingerprint writes the kept text, overwriting needs the current sha,
# Windows device names are refused, a root that is a link is refused, the bin is outside the repo, and only
# aibd's own link is taken away. Every knife keeps the code warning-free (RUSTFLAGS -D warnings).
set -uo pipefail
umask 022
cd "$(git rev-parse --show-toplevel)" || exit 2
fail=0
sk() { python3 -I scripts/knife.py crates/aibd/src/skills_page.rs "$1" "$2" --expect-fail "skills_page::tests::$3" \
        -- cargo test -p aibd --locked --lib "skills_page::tests::$3" || fail=1; }
# K1 the press writes the text the page sends with the ticket, not the one kept at the ask
sk '        let text = &k.text;' '        let text = &body["text"].as_str().map_or(k.text.clone(), |s| s.as_bytes().to_vec());' the_kept_text_is_written_once_and_never_the_one_sent_with_the_ticket
# K2 base_sha is not needed over a SKILL.md that is there (a blind overwrite)
sk '        (Some(_), None) => Err((StatusCode::CONFLICT, "base_sha_needed")),' '        (Some(_), None) => Ok(false),' overwriting_needs_the_current_sha_at_the_ask_and_at_the_write
# K3 Windows device names are not refused
sk '        && !reserved_name(n)' '        && !reserved_name("")' names_are_checked_and_windows_device_names_refused
# K4 a skills root that is a link is followed
sk '    let root_meta = std::fs::symlink_metadata(p).map_err(|_| "no_folder")?;' '    let root_meta = std::fs::metadata(p).map_err(|_| "no_folder")?;' a_root_that_is_a_link_is_refused
# K5 the bin goes back inside the repo
sk '    let bin = home.join(".agents").join(".skills-trash");' '    let bin = source.join(".trash");' delete_moves_to_the_bin_outside_the_repo
# K7 any link in Claude's folder counts as aibd's
sk '    let points_here = std::fs::read_link(&link).is_ok_and(|t| same_place(&link, &t, &want));' '    let points_here = std::fs::read_link(&link).is_ok_and(|t| { let _ = same_place(&link, &t, &want); true });' an_old_copy_and_a_link_elsewhere_are_left_alone
exit "$fail"
