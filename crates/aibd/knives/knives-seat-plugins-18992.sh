#!/usr/bin/env bash
# aib-knives: os=unix
# XP1–XP17 (18992 12-15; XP14–XP17 afb95 12-16 M2 plugins/ kept to the two plugins' skills only; XP13 capabilities.seat_plugins 9ad07 12-15; XP12 the bundled table, 001c4 97f1a662a; XP11 9ad07 12-15 a plain folder there is on too; Andy via 9ad07 12-15, DESIGN-seat-plugin-skills-18992-1215 r1): before a
# claude seat starts aibd copies the skills on now (aibd's own link, or a plain folder there) and its own into
# two read-only plugins; one turned off goes, a copy changed after aibd wrote it is held and
# written again, a source changed is written again, a skill with a link is not given, no skill
# adds no flag, the old copies kept are the newest, both starts give the folder.
# os=unix: the read-only modes and the link test are unix (Windows not_yet_windows_verified).
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
K=crates/aibd/src/seat_plugins.rs
R=crates/aibd/src/revive.rs
# the test names written out: the knife contract reads only $1..$9
on_() { python3 -I scripts/knife.py crates/aibd/src/seat_plugins.rs "$1" "$2" \
  --expect-fail seat_plugins::tests::only_the_skills_turned_on_are_given_and_one_turned_off_goes \
  -- cargo test -p aibd --locked --lib seat_plugins::tests::only_the_skills_turned_on_are_given_and_one_turned_off_goes; }
held_() { python3 -I scripts/knife.py crates/aibd/src/seat_plugins.rs "$1" "$2" \
  --expect-fail seat_plugins::tests::a_changed_copy_is_held_and_a_changed_source_written_again \
  -- cargo test -p aibd --locked --lib seat_plugins::tests::a_changed_copy_is_held_and_a_changed_source_written_again; }
link_() { python3 -I scripts/knife.py crates/aibd/src/seat_plugins.rs "$1" "$2" \
  --expect-fail seat_plugins::tests::a_skill_with_a_link_is_not_given_and_no_skill_adds_no_flag \
  -- cargo test -p aibd --locked --lib seat_plugins::tests::a_skill_with_a_link_is_not_given_and_no_skill_adds_no_flag; }
table_() { python3 -I scripts/knife.py crates/aibd/src/seat_plugins.rs "$1" "$2" \
  --expect-fail seat_plugins::tests::aibds_own_skills_are_their_table_sha \
  -- cargo test -p aibd --locked --lib seat_plugins::tests::aibds_own_skills_are_their_table_sha; }
start_() { python3 -I scripts/knife.py crates/aibd/src/revive.rs "$1" "$2" \
  --expect-fail seat_plugins::tests::both_starts_of_a_claude_seat_give_the_plugins \
  -- cargo test -p aibd --locked --lib seat_plugins::tests::both_starts_of_a_claude_seat_give_the_plugins; }
# XP1 a link elsewhere in ~/.claude/skills taken as on (reason: not_only_on)
on_ '            skills_page::Entry::Empty | skills_page::Entry::Other => continue,' '            skills_page::Entry::Empty => continue, skills_page::Entry::Other => r.claude.join(&n),'
# XP11 the person's own folder in ~/.claude/skills not given (reason: not_only_on)
on_ '            skills_page::Entry::Local => r.claude.join(&n),' '            skills_page::Entry::Local => continue,'
# XP2 a skill turned off still given (reason: off_still_given)
on_ '        } else if !wanted.contains_key(&name) {' '        } else if !wanted.contains_key(&name) && false {'
# XP3 no skill, a flag all the same (reason: flag_with_none)
on_ '    (n > 0).then(|| root.join(PLUGINS))' '    (n > 0 || root.exists()).then(|| root.join(PLUGINS))'
# XP4 a copy changed after aibd wrote it not held (reason: change_not_held)
held_ '            if now.as_ref() != kept.get(name) {' '            if now.as_ref() != kept.get(name) && false {'
# XP5 a source changed, the old copy kept (reason: source_change_not_given)
held_ '            } else if now.as_deref() == Some(want.as_str()) {' '            } else if now.as_deref() == Some(want.as_str()) || true {'
# XP6 the copy writable (reason: not_read_only)
held_ '    let mode = if is_dir { 0o555 } else { 0o444 };' '    let mode = if is_dir { 0o755 } else { 0o644 };'
# XP7 a link in a skill followed (reason: link_followed)
link_ '            if !m.is_file() || m.len() > MAX_FILE {' '            if (!m.is_file() && !m.file_type().is_symlink()) || m.len() > MAX_FILE {'
# XP8 the tree not the page's own, so the table's SHA is not what is checked (reason: tree_differs)
table_ '        .map(|(p, b)| format!("{p}\0{}\n", skills_page::sha(b)))' '        .map(|(p, b)| format!("{p}\n{}\n", skills_page::sha(b)))'
# XP9 the newest old copies removed (reason: newest_pruned)
table_ '    for p in names.iter().take(over) {' '    for p in names.iter().rev().take(over) {'
# XP10 a restart without the plugins (reason: start_without_plugins)
start_ '        crate::seat_plugins::add_flag(&mut argv, dir.as_deref());' '        crate::seat_plugins::add_flag(&mut argv, dir.as_deref().filter(|_| false));'
# XP12 a bundled skill's text not its table row (reason: table_sha)
table_ '        tree: "348dbd66408f67d969ecb1ebab4ad9890cb3852cf98e0831e9816db23fa8ca1b",' '        tree: "348dbd66408f67d969ecb1ebab4ad9890cb3852cf98e0831e9816db23fa8ca1x",'
# XP13 the version does not say it (reason: not_said_in_version)
python3 -I scripts/knife.py crates/aibd/src/workspace.rs '            "seat_plugins": true,' '            "seat_plugins": false,' \
  --expect-fail seat_plugins::tests::both_starts_of_a_claude_seat_give_the_plugins \
  -- cargo test -p aibd --locked --lib seat_plugins::tests::both_starts_of_a_claude_seat_give_the_plugins
# the shape test (afb95 REVIEW-seat-plugins-09b3551323 M2)
shape() { python3 -I scripts/knife.py crates/aibd/src/seat_plugins.rs "$1" "$2" \
  --expect-fail seat_plugins::tests::the_plugins_folder_holds_the_two_plugins_skills_only \
  -- cargo test -p aibd --locked --lib seat_plugins::tests::the_plugins_folder_holds_the_two_plugins_skills_only; }
# XP14 another plugin under plugins/ kept (reason: odd_plugin_part_kept)
shape '        if !(n == AIB || n == USER) || !is_dir(&p) {' '        if !(n == AIB || n == USER || n == "evil") || !is_dir(&p) {'
# XP15 a plugin's hooks / MCP / commands kept (reason: odd_plugin_part_kept)
shape '            if !(m == "skills" || m == ".claude-plugin") || !is_dir(&q) {' '            if !(m == "skills" || m == ".claude-plugin" || m.starts_with(".") || m == "hooks" || m == "commands") || !is_dir(&q) {'
# XP16 an extra file or a linked plugin.json kept (reason: odd_plugin_part_kept / linked_plugin_json_kept)
shape '                    if f != "plugin.json" || !plain {' '                    if f != "plugin.json" && !plain {'
# XP17 the shape not kept before a sync (reason: odd_plugin_part_kept)
shape '    match keep_shape(&root) {' '    match keep_shape(&root.join("x")) {'
# XP18 a shape not kept still given (afb95 REVIEW-rv2-9cabd3aba8 N1; reason: given_with_shape_not_kept)
shape $'"seat_plugins shape not kept: no --plugin-dir");\n            return None;' $'"seat_plugins shape not kept: no --plugin-dir");\n            let _ = &e;'
# XP19 a link is followed when a folder is removed (afb95 REVIEW-r44-winbuild L1; reason: link_target_emptied)
python3 -I scripts/knife.py crates/aibd/src/seat_plugins.rs $'    let m = std::fs::symlink_metadata(p)?;\n    if !m.is_dir() {\n        if m.is_file() {' $'    let m = std::fs::metadata(p).or_else(|_| std::fs::symlink_metadata(p))?;\n    if !m.is_dir() {\n        if m.is_file() {' \
  --expect-fail seat_plugins::tests::a_folder_with_links_goes_and_what_they_point_at_stays \
  -- cargo test -p aibd --locked --lib seat_plugins::tests::a_folder_with_links_goes_and_what_they_point_at_stays
