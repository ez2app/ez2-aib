#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow 2.1, the rulebooks (流程規章; FLOW 2.1 做法 r2, 18992 r1 L1-L4 N1, aeb5c r2 L1-L2):
# what may be sent (crates/aibd/src/dev_flow_rulebook.rs), who may send it and what the AI reads
# (crates/aibd/src/dev_flow_api.rs, crates/aibd/src/dev_flow_steps.rs), and the versions kept
# (crates/aib-store/src/flow.rs, version 7). Each knife breaks one rule and must turn its own test
# red (scripts/knife.py: BITES only when the named test is among the failed); each still builds
# under RUSTFLAGS=-Dwarnings. Run from the repo root. Picked up by the crate-knives job (job rust,
# the default), as knives-dev-flow-rules-9ad07.sh.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# literal paths, not "$F": xtask knife-anchors fills only $1..$9 of a function; one function a file
kb() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_rulebook.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
ka() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_api.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
kd() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_steps.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::; }
ks() { python3 -I scripts/knife.py crates/aib-store/src/flow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-store --locked --lib flow::tests::; }
kg() { python3 -I scripts/knife.py crates/aibd/src/guard.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --test dev_flow_settings_guard; }

# DRB1 (§3, aeb5c r2 L1) fixed is not decided by the kind: 寫程式 reads as movable, so moved before
# 寫做法 it is not fixed_cell_moved
kb '    FIXED_ORDER.contains(&kind)' \
   '    kind != "code" && FIXED_ORDER.contains(&kind)' \
   write_the_code_moved_before_the_plan_is_fixed_cell_moved
# DRB2 (§3, aeb5c r2 L1) no "each fixed kind once": two 寫程式 cells are only cell_key_twice
kb '    fixed_once(cells)?;' \
   '    let _ = fixed_once;' \
   two_write_the_code_cells_are_fixed_cell_moved
# DRB3 (§3) the fixed cells' order is not checked: 寫程式 before 寫做法 is taken
kb '    fixed_in_order(cells)?;' \
   '    let _ = fixed_in_order;' \
   write_the_code_moved_before_the_plan_is_fixed_cell_moved
# DRB4 (§3) a review before 領任務 is taken
kb '    reviews_in_range(cells)' \
   '    let _ = reviews_in_range; Ok(())' \
   a_fixed_cell_stays_and_a_review_moves_only_between_plan_and_lookback
# DRB5 (§3, M2) a key changing its kind from the version read is taken
kb '    kinds_kept(cells, before)?;' \
   '    let _ = (kinds_kept, before);' \
   a_fixed_cell_stays_and_a_review_moves_only_between_plan_and_lookback
# DRB6 (18992 L4) a cell key with capitals and a dash is taken
kb '            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'"'"'_'"'"')' \
   '            .all(|b| b != b'"'"'/'"'"')' \
   a_fixed_cell_stays_and_a_review_moves_only_between_plan_and_lookback
# DRB7 (M2) a key used twice is taken
kb '    keys_once(cells)?;' \
   '    let _ = keys_once;' \
   a_fixed_cell_stays_and_a_review_moves_only_between_plan_and_lookback
# DRB8 (18992 L3) 25 cells are taken
kb '    if cells.len() > CELLS_MAX || aib_store::flow::cells_json(cells).len() > CELLS_JSON_MAX {' \
   '    if cells.len() > CELLS_MAX + 1 || aib_store::flow::cells_json(cells).len() > CELLS_JSON_MAX {' \
   a_line_of_201_characters_and_25_cells_are_refused
# DRB9 (§2) a line of 201 characters is taken
kb '    (1..=LINE_MAX).contains(&s.chars().count()) && !s.trim().is_empty() && !s.chars().any(odd)' \
   '    (1..=LINE_MAX + 1).contains(&s.chars().count()) && !s.trim().is_empty() && !s.chars().any(odd)' \
   a_line_of_201_characters_and_25_cells_are_refused
# DRB10 (aeb5c r2 L1, R29) a cell's unknown key (fixed) is not unknown_field, its own reason
kb '        if e.to_string().starts_with("unknown field") {' \
   '        if false && e.to_string().starts_with("unknown field") {' \
   a_cell_sent_with_fixed_is_unknown_field
# DRB11 (aeb5c r2 L2) ai_lang taken by case, not exactly one of the four codes
kb '        LANGS.iter().position(|l| *l == code).map(Lang)' \
   '        LANGS.iter().position(|l| l.eq_ignore_ascii_case(code)).map(Lang)' \
   ai_lang_takes_the_four_codes_and_is_an_event
# DRB12 (§2, R24) a seat's token changes the rules
ka '        FlowAct::RulebookEdit => WhoMay::PageOnly,' \
   '        FlowAct::RulebookEdit => WhoMay::PageAndSeat,' \
   a_seat_changes_neither_the_rules_nor_the_ai_lang
# DRB13 (aeb5c r2 L2) a seat's token sets the AI's language
ka '        FlowAct::AiLangSet => WhoMay::PageOnly,' \
   '        FlowAct::AiLangSet => WhoMay::PageAndSeat,' \
   a_seat_changes_neither_the_rules_nor_the_ai_lang
# DRB14 (aeb5c r1 M1) the preview takes a language of the page's
ka '    query_ok(q, &["project"])?;' \
   '    query_ok(q, &["project", "lang"])?;' \
   the_preview_is_in_the_projects_ai_lang_and_takes_no_language
# DRB15 (§2, 2.1 做法 §2) the words the AI reads are the latest version's no more (version 1's)
ka '        .rulebook_version(rulebook, None)?' \
   '        .rulebook_version(rulebook, Some(1))?' \
   a_changed_line_of_write_the_code_is_what_the_ai_reads_next
# DRB16 (§2) a new version has no event
ka '        journal_new(&db, cx.store, FlowTable::RulebookVersions, &row.id);' \
   '        let _ = &row.id;' \
   the_change_event_carries_the_sha_of_the_kept_text
# DRB17 (aeb5c r2 L2) setting the ai_lang has no event
ka '        journal_new(&db, cx.store, FlowTable::Settings, &row.id);' \
   '        let _ = &row.id;' \
   ai_lang_takes_the_four_codes_and_is_an_event
# DRB18 (§2, 2.1 做法 §2) the step gives the AI its own words only, not the cell's rules
kd '            prompt.push_str(text);' \
   '            let _ = text;' \
   a_changed_line_of_write_the_code_is_what_the_ai_reads_next
# DRB19 (18992 L1) the base version is not compared: a second page on the same base writes too
ks '            if latest.version != v.base_version {' \
   '            if false && latest.version != v.base_version {' \
   two_changes_on_the_same_base_write_one_version
# DRB20 (18992 L2) the SHA-256 is not of the text kept
ks '        sha256: sha256_hex(&cells_json),' \
   '        sha256: sha256_hex(&cells_json.to_uppercase()),' \
   version_1_of_general_is_the_constant_and_a_version_6_file_gets_it
# DRB21 (18992 N1) version 1 is not the whole constant
ks '    let first_cells = builtin_json(BUILTIN_GENERAL);' \
   '    let first_cells = builtin_json(&BUILTIN_GENERAL[..6]);' \
   version_1_of_general_is_the_constant_and_a_version_6_file_gets_it
# DRB22 (§2) 取消還原 with no 還原預設 before it copies the version before all the same
ks '                    let before = if latest.note == NOTE_RESTORE {' \
   '                    let before = if latest.version > 1 {' \
   two_changes_on_the_same_base_write_one_version
# DRB23 (aeb5c 2.1 碼審 r1 L1, 18992 L3) the 16 KiB of the cells as kept is not counted: four times it is taken
kb '    if cells.len() > CELLS_MAX || aib_store::flow::cells_json(cells).len() > CELLS_JSON_MAX {' \
   '    if cells.len() > CELLS_MAX || aib_store::flow::cells_json(cells).len() > CELLS_JSON_MAX * 4 {' \
   sixteen_kib_of_cells_is_taken_and_one_byte_more_is_too_big
# DRB24 (aeb5c 2.1 碼審 r1 N2, r1 M1) a line with both key and text reads as its key
kb '        (Some(k), None) => Ok(Line::Key(k)),' \
   '        (Some(k), _) => Ok(Line::Key(k)),' \
   a_line_of_both_an_unknown_word_or_kind_and_a_41_character_key_are_refused
# DRB25 (aeb5c 2.1 碼審 r1 N2) a key no built-in sentence has is taken
kb '        Line::Key(k) if words(k).is_some() => Ok(()),' \
   '        Line::Key(k) if words(k).is_some() || !k.is_empty() => Ok(()),' \
   a_line_of_both_an_unknown_word_or_kind_and_a_41_character_key_are_refused
# DRB26 (aeb5c 2.1 碼審 r1 N2) a kind not in the catalog is taken. Since FLOW 2.3 the cell check
# and the graph's own check both ask aib_core::graph::spec, so the knife is there (one of the two
# alone would leave the other answering cell_kind_unknown)
python3 -I scripts/knife.py crates/aib-core/src/graph.rs '    CATALOG.iter().find(|k| k.kind == kind)' \
   '    CATALOG.iter().find(|k| k.kind == kind).or(CATALOG.first())' \
   --expect-fail a_line_of_both_an_unknown_word_or_kind_and_a_41_character_key_are_refused \
   -- cargo test -p aibd --locked --lib dev_flow_api::tests::
# DRB27 (aeb5c 2.1 碼審 r1 N2, 18992 L4) a cell key of 41 characters is taken
kb '    (1..=KEY_MAX).contains(&key.len())' \
   '    (1..=KEY_MAX + 1).contains(&key.len())' \
   a_line_of_both_an_unknown_word_or_kind_and_a_41_character_key_are_refused
# DRB28 (18992 2.1 碼審 r1 N1) a seat's token reads the dev-flow routes (the project's settings)
kg '            || (path == ACT && *req.method() == Method::POST);' \
   '            || (path == ACT && *req.method() == Method::POST) || path.starts_with("/api/v1/dev-flow/");' \
   a_projects_settings_are_read_by_the_page_and_never_by_a_seat

# DRB29 (18992 2.3 M2) a failure the steps do not follow is kept
kb '        if !exit_joined(&c.kind) && c.exits.fail.as_ref().is_some_and(|f| *f != usual) {' \
   '        if exit_joined(&c.kind) && c.exits.fail.as_ref().is_some_and(|f| *f != usual) {' \
   what_the_steps_do_not_follow_is_refused
# DRB30 (18992 2.3 L1) a kind the steps walk past is kept
kb '        if !own && !KINDS.contains(&c.kind.as_str()) {' \
   '        if !own && c.kind.is_empty() && !KINDS.contains(&c.kind.as_str()) {' \
   what_the_steps_do_not_follow_is_refused

# DRB0 the control: a change to a comment only must leave every rulebook test green (R18)
python3 -I - crates/aibd/src/dev_flow_rulebook.rs <<'PY'
import subprocess, sys
f = sys.argv[1]
old = "/// Each fixed kind once."
names = [
    "general_reads_as_five_fixed_cells_and_two_reviews_and_no_review_says_so",
    "a_changed_line_of_write_the_code_is_what_the_ai_reads_next",
    "an_old_base_version_is_409_with_the_latest_and_one_version_is_written",
    "a_seat_changes_neither_the_rules_nor_the_ai_lang",
    "a_line_of_201_characters_and_25_cells_are_refused",
    "restore_is_version_1_and_undo_is_the_version_before",
    "the_same_key_again_is_the_same_version_and_other_cells_conflict",
    "a_cell_sent_with_fixed_is_unknown_field",
    "write_the_code_moved_before_the_plan_is_fixed_cell_moved",
    "two_write_the_code_cells_are_fixed_cell_moved",
    "a_fixed_cell_stays_and_a_review_moves_only_between_plan_and_lookback",
    "the_preview_is_in_the_projects_ai_lang_and_takes_no_language",
    "ai_lang_takes_the_four_codes_and_is_an_event",
    "the_change_event_carries_the_sha_of_the_kept_text",
    "the_page_reads_the_preview_and_makes_none",
    "sixteen_kib_of_cells_is_taken_and_one_byte_more_is_too_big",
    "a_line_of_both_an_unknown_word_or_kind_and_a_41_character_key_are_refused",
]
orig = open(f, encoding="utf-8").read()
if orig.count(old) != 1:
    print("KNIFE DRB0 control: pattern not found once; nothing changed"); sys.exit(2)
try:
    open(f, "w", encoding="utf-8").write(orig.replace(old, old + " (control)", 1))
    p = subprocess.run(["cargo", "test", "-p", "aibd", "--locked", "--lib", "dev_flow_api::tests::"],
                       capture_output=True, text=True)
finally:
    open(f, "w", encoding="utf-8").write(orig)
out = p.stdout + p.stderr
oks = {ln.split()[1] for ln in out.splitlines()
       if ln.startswith("test dev_flow_api::tests::") and ln.rstrip().endswith(" ok")}
ran = sum(1 for n in names if f"dev_flow_api::tests::{n}" in oks)
ok = p.returncode == 0 and ran == len(names)
print(f"KNIFE DRB0 control: {'GREEN' if ok else 'RED'} rc={p.returncode} ran_ok={ran}")
sys.exit(0 if ok else 1)
PY
