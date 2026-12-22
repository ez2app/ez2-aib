#!/usr/bin/env bash
# aib-knives: os=unix
# 「下一步」、誰能收、誰能審(乙線 12-23):crates/aibd/src/dev_flow_next.rs。每把弄壞一處,它自己那一條要紅。
# 從倉根跑。6 把,只重編 aibd 一個 crate(估:每把 1 到 3 分,全部 20 分內,還沒在 GitHub 量過)。
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kn() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_next.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib dev_flow_next::tests::; }
# NX1 外掛關著還會動:不管開關照樣答
kn '    let (_, wait) = waiting_answer(on, opened(), store, id)?;' \
   '    let (_, wait) = waiting_answer(true, opened(), store, id)?;' \
   nothing_is_said_with_the_plugin_off
# NX2 只有一位審查也往下走
kn '    if f.short > 0 {' '    if f.short > 0 && !f.written {' the_next_thing_goes_from_nothing_to_done
# NX3 開工後又做了一版草稿,就把人叫回草稿
kn '    if !f.begun {' '    if !f.begun || f.draft.is_some_and(|d| !d.1) {' a_later_draft_does_not_stop_the_work
# NX4 手做的項目被叫去沒有東西的組隊頁
kn '            (false, _, n) => (Next::ForYou, Some(n)),' '            (false, _, _) => (Next::MakeTeam, None),' \
   a_project_made_by_hand_is_at_its_items
# NX5 不能收整理的說成能收
kn '    (!meta.is_some_and(crate::dev_flow_talk::collects)).then_some(CANNOT_NOTE)' \
   '    meta.is_none().then_some(CANNOT_NOTE)' a_seat_that_cannot_collect_keeps_no_notes
# NX6 收整理的那一位不在了也不說
kn '    let why = if there { no_collect(meta) } else { Some(GONE) };' \
   '    let why = if there || meta.is_some() { no_collect(meta) } else { Some(GONE) };' \
   a_seat_that_cannot_collect_keeps_no_notes
echo "knives-dev-flow-next-1223: 全咬"
