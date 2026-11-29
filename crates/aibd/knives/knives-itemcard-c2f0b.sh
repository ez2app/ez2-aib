#!/usr/bin/env bash
# aib-knives: os=unix
# IC1–IC8, SV1–SV8, E1–E8, SG1–SG15, UV2 UV2b UV4 統一資訊卡片 1+2 + Skill 版本歷史 (DECISION-itemcard-council-ebab8-1128 §六 1、2; 3e53b PRE-READ-item-card M1,
# GS1–GS3): a SKILL.md front matter takes only name / description / license / metadata, a pasted text
# too, a refused skill is not turned on and the list says why; the card's words are shown text and fall
# back user → en → the thing's own; hidden characters (M6) and a description over 1024 (GS37) are refused;
# versions (DECISION §八 §十, PRE-READ r3 SV2 SV3 SV6 SV7 SV8 SV9 SV11 SV12). Every knife keeps the code warning-free (RUSTFLAGS -D warnings).
set -uo pipefail
umask 022
cd "$(git rev-parse --show-toplevel)" || exit 2
fail=0
sk() { python3 -I scripts/knife.py crates/aibd/src/skills_page.rs "$1" "$2" --expect-fail "skills_page::tests::$3" \
        -- cargo test -p aibd --locked --lib "skills_page::tests::$3" || fail=1; }
ck() { python3 -I scripts/knife.py crates/aib-plugin/src/card.rs "$1" "$2" --expect-fail "card::tests::$3" \
        -- cargo test -p aib-plugin --locked --lib "card::tests::$3" || fail=1; }
# IC1 (GS1 GS2) a key outside the four is read as one of them
sk '        let Some(key) = FRONT_KEYS.iter().copied().find(|f| *f == k) else {' '        let Some(key) = FRONT_KEYS.iter().copied().find(|f| *f == k || !k.is_empty()) else {' a_front_matter_key_outside_the_four_is_refused_when_pasted
# IC2 (GS3) a pasted text is not held to the keys
sk '    checked(name, &n).map(|_| ()).map_err(|r| r.word())' '    checked(name, &n).map(|_| ()).or(Ok(()))' a_front_matter_key_outside_the_four_is_refused_when_pasted
# IC3 a refused skill is turned on
sk '        .map_err(|w| (StatusCode::CONFLICT, w.word()))' '        .or(Ok(()))' a_skill_with_a_refused_key_is_listed_with_why_and_not_turned_on
# IC4 the list does not say which key
sk '            Refused::Key(k) => format!("front_matter_key:{k}"),' '            Refused::Key(_k) => "front_matter_key".to_owned(),' a_skill_with_a_refused_key_is_listed_with_why_and_not_turned_on
# IC5 a direction control in a card title is taken
ck '            Some(s) if info::shown_text_ok(s, max) => {' '            Some(s) if !s.is_empty() || info::shown_text_ok(s, max) => {' card_words_that_would_draw_themselves_as_something_else_are_refused
# IC6 no fall back to en
ck '        let lang = [want, FALLBACK_LANG]' '        let lang = [want, want]' the_shown_words_fall_back_to_english_then_to_the_things_own
# IC7 (GS35 GS36) a hidden character is let through
sk '    if invisible_count(n) > 0 {' '    if invisible_count(n) > 0 && n.is_empty() {' hidden_characters_and_a_long_description_refuse_the_text
# IC8 (GS37) a description of any length is let through
sk '    if description_full(n).chars().count() > MAX_DESCRIPTION_TEXT {' '    if description_full(n).chars().count() > MAX_DESCRIPTION_TEXT * 2 {' hidden_characters_and_a_long_description_refuse_the_text
# SV1 (SV2) the revert writes the version file as it is at the press, not the bytes read at the ask
sk '        write_file(&dir, &k.text)?;' '        write_file(&dir, &std::fs::read(r.versions.join(&k.name).join(format!("v{v}.md"))).unwrap_or_default())?;' a_revert_writes_the_bytes_read_at_the_ask_as_a_new_version
# SV2 (SV9) no check that the text is still the one the ask saw
sk '        if current_sha(r, &k.name)? != cur {' '        if current_sha(r, &k.name)? != cur && cur.is_empty() {' of_two_reverts_at_once_the_second_is_refused
# SV3 (SV12) deleting a skill leaves its versions behind
sk '    crate::item_versions::move_all(&r.versions, name, &bin.join(format!("{to}.versions")))' '    Ok::<bool, &str>(false)' deleting_a_skill_moves_its_versions_to_the_bin
sv() { python3 -I scripts/knife.py crates/aibd/src/item_versions.rs "$1" "$2" --expect-fail "item_versions::tests::$3" \
        -- cargo test -p aibd --locked --lib "item_versions::tests::$3" || fail=1; }
# SV4 (SV6) the current version is deleted
sv '        return Err("current_kept");' '        let _ = "current_kept";' the_current_one_stays_and_a_changed_file_is_refused
# SV5 (SV7, L6) the last confirmed version is dropped like any other
sv '        let keep = [i.current, i.confirmed];' '        let keep = [i.current, i.current];' the_oldest_goes_but_never_the_last_confirmed_and_numbers_only_go_up
# SV6 (SV8, L7) a deleted number is given again
sv '    let v = i.next;' '    let v = i.versions.len() as u64 + 1;' the_oldest_goes_but_never_the_last_confirmed_and_numbers_only_go_up
# SV7 (SV3) a version file changed since is read as it is
sv '    if sha(&b) != want.sha256 {' '    if sha(&b) != want.sha256 && b.is_empty() {' the_current_one_stays_and_a_changed_file_is_refused
# SV8 (SV11) a link on the versions path is followed
sv '    d.ancestors().take(5).any(is_link)' '    d.ancestors().take(5).any(is_link) && d.as_os_str().is_empty()' a_link_on_the_versions_path_is_refused
# E1 (AUDIT-empty-finger #1) the same text is asked for again
sk '    if base == Some(full.as_str()) {' '    if base == Some(full.as_str()) && full.is_empty() {' nothing_to_do_asks_for_no_fingerprint
# E2 (#6) turning on what is on is asked for
sk '    if body["ticket"].is_null()' '    if body["ticket"].is_null() && body.is_null()' nothing_to_do_asks_for_no_fingerprint
# E3 (#8) sessions lowered already are asked for again
pf() { python3 -I scripts/knife.py crates/aibd/src/perf_page.rs "$1" "$2" --expect-fail "perf_page::tests::$3" \
        -- cargo test -p aibd --locked --lib "perf_page::tests::$3" || fail=1; }
pf '    let chosen: Vec<&Proc> = chosen.into_iter().filter(|p| !p.lowered).collect();' '    let chosen: Vec<&Proc> = chosen.into_iter().collect();' those_lowered_already_are_not_asked_for_again
# E4 (§五 2) an operation wired without saying whether it can ask for nothing
oo() { python3 -I scripts/knife.py crates/aibd/src/owner_ok.rs "$1" "$2" --expect-fail "owner_ok::tests::$3" \
        -- cargo test -p aibd --locked --lib "owner_ok::tests::$3" || fail=1; }
oo '    (crate::skills_page::OP_SAVE, Idle::Checked),' '    // knife: skill.save left out' every_wired_operation_says_whether_it_can_ask_for_nothing
# E5 (f163c REVIEW-itemcard L3) the 202 does not say the version a revert goes from
sk '        "from_v": from_v, "to_v": to_v, "v": to_v.or(from_v), "shown": shown})' '        "from_v": Value::Null, "to_v": to_v, "v": to_v.or(from_v), "shown": shown})' a_version_ask_says_its_numbers_and_the_list_what_goes_next
# E6 (fc7f9 r1 drop_next) the newest is named as the one dropped next
sv '    i.versions.iter().map(|x| x.v).find(|v| Some(*v) != keep)' '    i.versions.iter().map(|x| x.v).rev().find(|v| Some(*v) != keep)' the_oldest_goes_but_never_the_last_confirmed_and_numbers_only_go_up
# E7 (§十一) an icon off AIB's own list is said
ck '        .filter(|w| ICONS.contains(w))' '        .filter(|w| !w.is_empty())' an_icon_is_only_one_of_aibs_own
# E8 (§十一) the built-in perf-thermal names no icon
pg() { python3 -I scripts/knife.py crates/aibd/src/plugins_page.rs "$1" "$2" --expect-fail "plugins_page::tests::$3" \
        -- cargo test -p aibd --locked --lib "plugins_page::tests::$3" || fail=1; }
pg '        "icon":"thermo"}"#,' '        "icon":"thermometer"}"#,' every_builtin_plugin_reads
# SG1–SG14 作者自帶 SVG 圖示(Andy 09:3x;3e53b PRE-READ r5 M8 M9 L10 L11,其刀 IC1–IC14)
sg() { python3 -I scripts/knife.py crates/aib-plugin/src/svg.rs "$1" "$2" --expect-fail "svg::tests::$3" \
        -- cargo test -p aib-plugin --locked --lib "svg::tests::$3" || fail=1; }
ii() { python3 -I scripts/knife.py crates/aibd/src/item_icons.rs "$1" "$2" --expect-fail "item_icons::tests::$3" \
        -- cargo test -p aibd --locked --lib "item_icons::tests::$3" || fail=1; }
# SG1 (r5 IC1 IC3 IC4 IC7) an element off the list is taken
sg '        if !ELEMENTS.contains(&name) {' '        if name.is_empty() {' what_could_run_fetch_or_hide_is_refused
# SG2 (IC5) an href outside the drawing is taken
sg '        "href" | "xlink:href" if !local_ref(value) => return Err("href".into()),' '        "href" | "xlink:href" if value.is_empty() => return Err("href".into()),' what_could_run_fetch_or_hide_is_refused
# SG3 (IC5) javascript: / data: in a value is taken
sg '    if squeezed.contains("javascript:") || squeezed.contains("data:") {' '    if squeezed.starts_with("javascript:data:") {' what_could_run_fetch_or_hide_is_refused
# SG4 an entity in a value is read
sg "    if value.contains('&') {" '    if value.contains("&&") {' what_could_run_fetch_or_hide_is_refused
# SG5 (IC6) ENTITY / CDATA is read
sg '        if rest.starts_with("<!") {' '        if rest.starts_with("<!DOCTYPE") {' what_could_run_fetch_or_hide_is_refused
# SG6 (IC8) more than 32 KB is taken
sg '    if bytes.len() > MAX_BYTES {' '    if bytes.len() > MAX_BYTES * 2 {' too_big_too_many_too_deep_or_broken_is_refused
# SG7 (IC9) hidden characters are taken
sg '    if s.chars().any(is_invisible) {' '    if s.is_empty() && s.chars().any(is_invisible) {' what_could_run_fetch_or_hide_is_refused
# SG8 nesting past 32 is taken
sg '        if stack.len() + 1 > MAX_DEPTH {' '        if stack.len() > MAX_DEPTH {' too_big_too_many_too_deep_or_broken_is_refused
# SG9 (IC11) shown before the owner said yes
ii '            if load(store).is_ok_and(|l| is_approved(&l, item, &sha)) {' '            if load(store).is_ok_and(|l| is_approved(&l, item, &sha) || l.len() < 2) {' an_icon_is_shown_only_once_said_and_as_its_own_bytes
# SG10 (IC13) a yes for one item shows the same drawing in another
ii '            && a["id"] == item.id.as_str()' '            && a["id"].is_string()' a_yes_is_for_that_item_and_that_drawing_only
# SG11 (IC12) a changed drawing is still shown
ii '            && a["sha256"] == sha' '            && (a["sha256"] == sha || !sha.is_empty())' an_icon_is_shown_only_once_said_and_as_its_own_bytes
# SG12 (IC14) a ticket for one item does for another
ii '    if !approved(ticket, &a) {' '    if !approved(ticket, &a) && ticket.is_empty() {' a_yes_is_for_that_item_and_that_drawing_only
# SG13 (IC10) what is shown is not the file's own bytes
ii '                    json!(base64::engine::general_purpose::STANDARD.encode(&bytes)),' '                    json!(base64::engine::general_purpose::STANDARD.encode(sha.as_bytes())),' an_icon_is_shown_only_once_said_and_as_its_own_bytes
# SG14 the page's sha is not held to the file's
ii '    if body["sha256"].as_str().is_some_and(|s| s != sha) {' '    if body["sha256"].as_str().is_some_and(|s| s.is_empty()) {' a_yes_is_for_that_item_and_that_drawing_only
# SG15 (3e53b N2) a yes list past 1 MB is read
ii '        Ok(n) if n as u64 > MAX_STORE => Err((StatusCode::CONFLICT, "icons_full")),' '        Ok(n) if n as u64 > MAX_STORE * 2 => Err((StatusCode::CONFLICT, "icons_full")),' a_yes_list_past_its_cap_is_not_read
# UV2 (3e53b r6 1) a save / revert of a skill that is on does not say it turns it off
sk '        disables: entry(r, name) == Entry::Ours,' '        disables: entry(r, name) == Entry::Local,' changing_the_text_of_a_skill_that_is_on_turns_it_off
# UV2b the skill stays on after its text is changed
sk '            remove_link(&link).map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "link"))?;' '            let _ = &link;' changing_the_text_of_a_skill_that_is_on_turns_it_off
# UV4 (r6 L13) the version a save drops is not bound to the ask
sk '            "base_sha": base, "new": created, "drop": after.drop, "disables": after.disables}))' '            "base_sha": base, "new": created, "drop": Value::Null, "disables": after.disables}))' the_version_dropped_is_bound_to_the_ask
# SC1 (fc7f9 IFACE §10) a file under scripts/ with no ending is not counted (Windows has no execute bit)
sk '                .is_some_and(|c| c.as_os_str() == "scripts");' '                .is_some_and(|c| c.as_os_str() == "scripts-none");' each_listed_skill_has_its_card
# UV2c (3e53b REVIEW-r6 r2 L1) a failure to turn it off is passed over and the text written
sk '        let on = off_after_change(r, &k.name)?;' '        let on = off_after_change(r, &k.name).unwrap_or(true);' a_skill_that_cannot_be_turned_off_keeps_its_text
exit "$fail"
