#!/usr/bin/env bash
# aib-knives: os=any
# AM1-AM15, AM0 (12-14): a seat of agy can be opened with one of the models agy itself lists, with their numbers. The list is asked off the
# request, one at a time and not at every look; a failure keeps the one there was; the page hears when it changed.
# Each, broken, turns the test it names red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
r() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" -- cargo test -p aibd --locked --lib "$4"; }
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# AM1 the id and the name are not split (red on agy_lines_read_wrong)
r crates/aibd/src/agy_models.rs "l.split_once('\\t')" "Some((l, l))" agy_models::tests::the_lines_agy_prints_are_its_models
# AM2 an id no open takes is listed (red on agy_lines_read_wrong)
r crates/aibd/src/model_list.rs "rows.filter(|(id, _)| id_ok(id))" "rows.filter(|(id, _)| !id.is_empty())" agy_models::tests::the_lines_agy_prints_are_its_models
# AM3 a model said twice is listed twice (red on agy_lines_read_wrong)
r crates/aibd/src/model_list.rs "out.iter().any(|(i, _)| i == id)" "out.iter().any(|(i, _)| i == id && i.is_empty())" agy_models::tests::the_lines_agy_prints_are_its_models
# AM4 no model line is an empty list, not no answer (red on list_made_up)
r crates/aibd/src/agy_models.rs "(!models.is_empty()).then(|| Own {" "(models.len() < 999).then(|| Own {" agy_models::tests::the_lines_agy_prints_are_its_models
# AM5 a failed asking is never over: no other one begins (red on asking_for_ever)
r crates/aibd/src/agy_models.rs "    k.asking = false;
    let Some(got) = got else {" "    let Some(got) = got else {" agy_models::tests::a_failed_asking_keeps_the_list_and_only_another_one_is_a_change
# AM6 the same list is told as a change at each asking (red on same_list_told_again)
r crates/aibd/src/agy_models.rs "k.list.as_ref().map(|l| &l.models) != Some(&got.models)" "k.list.as_ref() != Some(&got)" agy_models::tests::a_failed_asking_keeps_the_list_and_only_another_one_is_a_change
# AM7 two askings at once (red on two_at_once)
r crates/aibd/src/agy_models.rs "    !k.asking
        && k.asked" "    k.asked" agy_models::tests::it_is_not_asked_twice_at_once_nor_at_every_look
# AM8 agy is run at every look of a page (red on asked_at_every_look)
r crates/aibd/src/agy_models.rs "now.saturating_duration_since(at) >= FRESH" "now >= at" agy_models::tests::it_is_not_asked_twice_at_once_nor_at_every_look
# AM9 agy's list is not offered (red on agy_list_not_offered)
r crates/aibd/src/model_list.rs '"codex" | "agy" => match own {' '"codex" => match own {' model_list::tests::agys_own_list_is_offered_with_its_numbers
# AM10 when the list was read is not said (red on models_fetched_at)
r crates/aibd/src/model_list.rs 'if source == "codex_cache" || source == AGY_CLI {' 'if source == "codex_cache" {' model_list::tests::agys_own_list_is_offered_with_its_numbers
# AM11 the page does not hear that the list changed (red on agy_models_event_not_heard)
k apps/web/dist/ws.js "if (blk.includes('\"type\":\"models.changed\"')) mdlReread();" ""
# AM12 with the dialog open the new list is not drawn (red on agy_models_dialog_not_drawn)
k apps/web/dist/ws.js "S.version = v; if (S.add) render(); else renderSoft(); }" "S.version = v; renderSoft(); }"
# AM13 the page does not say where the list is from (red on agy_models_source_words)
k apps/web/dist/ws.js "p.msrc === 'agy_cli' ?" "p.msrc === 'agy_clix' ?"
# AM14 a time that cannot be read is shown as it is (red on agy_models_source_words)
k apps/web/dist/ws.js "(p.mat && !isNaN(new Date(p.mat)) ? '(' + new Date(p.mat).toTimeString()" "(p.mat ? '(' + new Date(p.mat).toTimeString()"
# AM15 the list floats and the row cuts it off: two models can be seen (red on agy_models_list_cut_off)
k apps/web/dist/ws.css ".adlg.ap .dd .ddm{position:static;" ".adlg.ap .dd .ddm{"
# AM0 the control: two comments changed, nothing may turn red
cargo run -q --locked -p aib-xtask -- knife-control --name AM0 \
  --mark apps/web/dist/ws.js "// 清單是 aibd 在背景問的:換了才來一個事件,這裡只重讀一次,不輪詢" \
  --mark apps/web/dist/ws.js "// 新增 AI 的視窗開著:馬上看得到新清單" \
  --run 'test the_page_is_checked_without_a_browser=1' --tail aibd \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser
