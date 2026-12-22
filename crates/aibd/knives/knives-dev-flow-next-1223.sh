#!/usr/bin/env bash
# aib-knives: os=unix
# 「下一步」、誰能收、誰能審(乙線 12-23):crates/aibd/src/dev_flow_next.rs。每把弄壞一處,它自己那一條要紅。
# 從倉根跑。24 把,只重編 aibd 一個 crate(雲端 4 核每把約 1 分,全部約 24 分;還沒在 GitHub 量過)。
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kn() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_next.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_next::tests::; }
kx() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_next.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_api::tests::next::; }
# NX1 外掛關著還會動:不管開關照樣答
kn '    let (_, wait) = waiting_answer_at(on, opened(), store, &around.places, id)?;' \
   '    let (_, wait) = waiting_answer_at(true, opened(), store, &around.places, id)?;' \
   nothing_is_said_with_the_plugin_off
# NX2 只有一位審查也往下走
kn '    if f.short > 0 {' '    if f.short > 9 {' the_next_thing_goes_from_nothing_to_done
# NX3 開工後又做了一版草稿,就把人叫回草稿
kn '    if !f.begun {' '    if !f.begun || f.draft.is_some_and(|d| !d.1) {' a_later_draft_does_not_stop_the_work
# NX4 手做的項目被叫去沒有東西的組隊頁
kn '            (false, _, n) => (Next::ForYou, Some(n)),' '            (false, _, _) => (Next::MakeTeam, None),' \
   a_project_made_by_hand_is_at_its_items
# NX12 手做的還沒有人寫,說成 AI 自己在走
kn '            (false, _, 0) if f.tasks > 0 => (Next::AssignWriter, Some(f.tasks)),' '' a_project_made_by_hand_is_at_its_items
# NX5 不能收整理的說成能收
kn '    (!meta.is_some_and(crate::dev_flow_brand::works_the_flow)).then_some(CANNOT_NOTE)' \
   '    meta.is_none().then_some(CANNOT_NOTE)' a_seat_that_cannot_collect_keeps_no_notes
# NX6 停著的那一位說成能收
kn '        (true, false) => Some(STOPPED),' '        (true, false) => no_collect(meta),' \
   a_seat_that_cannot_collect_keeps_no_notes
# NX7 沒在做也說「正在拆」
kn '                    Breaker::Idle => Next::AskBreaker,' '                    Breaker::Idle => Next::Breaking,' \
   the_next_thing_goes_from_nothing_to_done
# NX8 缺審查蓋掉等你的事
kn '    if f.waiting > 0 {' '    if f.waiting > 0 && f.short == 0 {' the_next_thing_goes_from_nothing_to_done
# NX9 手做的也叫人確認怎麼試
kx '        .filter(|i| broken && tried(i) && !locked(i))' '        .filter(|i| tried(i) && !locked(i))' \
   a_tree_made_by_hand_is_not_asked_to_confirm_its_tests
# NX10 做完的任務還說缺審查
kx '        if db.done(t).map_err(read_failed)? {' '        if db.done(t).is_err() {' a_task_that_is_done_wants_no_reviewer
# NX11 負責拆解的停了還說在
kx '(!around.up(&s)).then_some(STOPPED)' 'None' \
   a_seat_that_does_not_run_is_said_as_stopped
# NX13 輪到的那一位停著,還說 AI 自己在走
kx '    if f.stopped > 0 {' '    if f.stopped > 9 {' a_stopped_seat_whose_turn_it_is_is_said
# NX14 不知道誰在跑(給的不是這台電腦現在的位子)
kx 'waiting_answer_at(on, opened(), store, &around.places, id)?;' \
   'waiting_answer_at(on, opened(), store, &Places::default(), id)?;' what_waits_for_the_person_is_counted_as_its_list_does
# NX15 寫的人收起來了,沒有人說
kx '    if f.writer_gone > 0 {' '    if f.writer_gone > 9 {' a_task_whose_writer_was_put_away_wants_another
# NX16 排隊中的那一位也叫人再請一次
kx '        Some(s) if around.queues(s) => Breaker::Queued,' '' a_breaker_that_waits_for_a_place_is_not_asked_again
# NX17 再啟動會先做別的專案的事,沒說
kx '        if !up {' '        if !up && s.seat_id.is_empty() {' what_a_stopped_seat_has_elsewhere_is_said
# NX18 草稿改了版,下一步還帶人去舊的拆解
kx '            Some((_, true)) if !f.items || f.outdated => {' '            Some((_, true)) if !f.items => {' \
   an_older_drafts_breakdown_begins_nothing
ks() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_split.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_; }
# NX19 舊的拆解照樣拿來開工(後端不擋)
ks '    match outdated(db, project).map_err(read_failed)? {' \
   '    match outdated(db, project).map_err(read_failed)?.filter(|_| false) {' \
   an_older_drafts_breakdown_begins_nothing
# NX20 開工之後又確認一版草稿,把正在做的停掉
ks '        Some(v) if !db.started(project)? => Some(v),' '        Some(v) => Some(v),' \
   a_draft_after_the_work_began_stops_nothing
# NX21 先驗收的那一項沒合回,還說全部做完
kn '    if f.done && f.merge_left > 0 {' '    if f.done && f.merge_left > 9 {' the_next_thing_goes_from_nothing_to_done
# NX22 停著的照「等你」的清單數:放幾天的專案又說 AI 自己在走
kx '    let stopped = called_stopped(&db, &around.places, &named, there, &tasks);' '    let stopped = called_stopped(&db, &around.places, &named, |s| listed > 0 && there(s), &tasks);' a_stopped_seat_whose_turn_it_is_is_said
kd() { python3 -I scripts/knife.py "crates/aibd/src/$1.rs" "$2" "$3" --expect-fail "$4" -- cargo test -p aibd --locked --lib "$1::"; }
# NX23 交不出拆解的也讓它加進討論
kd dev_flow_split '    if cannot_work(cx.store, &b.seat) {' '    if false {' only_the_breaker_hands_in_the_breakdown
# NX24 換了收整理的人,沒有信叫它
kd dev_flow_talk '        letter: Some(letter),' '        letter: Some(letter).filter(|_| false),' a_collector_can_collect_and_is_told_the_project
echo "knives-dev-flow-next-1223: 全咬"
