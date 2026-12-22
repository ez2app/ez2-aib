#!/usr/bin/env bash
# aib-knives: os=unix
# 自動走完整流程(乙線 12-23):crates/aibd/tests/dev_flow_whole.rs。每把弄壞流程的一處,整段路要走不完、那一條要紅。
# 從倉根跑,要 node 和 git。7 把,每把重編 aibd 加走到卡住(停 30 秒沒動就算卡住),雲端 4 核每把約 2 到 3 分,全部約 20 分;還沒在 GitHub 量過。
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kw() { python3 -I scripts/knife.py "crates/aibd/src/$1" "$2" "$3" \
         --expect-fail a_project_is_walked_from_the_first_word_to_done_and_nobody_is_called_by_hand \
         -- cargo test -p aibd --locked --test dev_flow_whole; }
# WF1 叫人的信寄不出去:沒有信,AI 就不該動
kw dev_flow_desk.rs '    let cell = more.cell.as_str();' \
   '    if !k.item.is_empty() { return None; } let cell = more.cell.as_str();'
# WF2 第二位審查沒人開,沒有人說
kw dev_flow_next.rs '    if f.short > 0 {' '    if f.short > 9 {'
# WF3 外掛關著的那一段,打開就自己補寄:本人沒按「再叫一次」
#   (原本這把是「先驗收的沒合回」。那件事現在「等你」和「下一步」兩邊都會說,弄壞一邊照樣走得完;兩邊各有刀:DLT43、NX21)
kw dev_flow_desk.rs '        if row.why == CALL_WHY_WAS_OFF {' '        if row.why == CALL_WHY_WAS_OFF && row.id.is_empty() {'
# WF4 拆解的信寫了 AI 沒有的工具名稱
kw dev_flow_split.rs '再 do=breakdown(就是 {BREAKDOWN_SUBMIT})一次交' '再用 {BREAKDOWN_SUBMIT} 一次交'
# WF5 寫到一半停著的那一位,沒有人說
kw dev_flow_next.rs '    if f.stopped > 0 {' '    if f.stopped > 9 {'
# WF6 換了收整理的人,沒有人叫它看前面談過的
kw dev_flow_talk.rs '        letter: Some(letter),' '        letter: Some(letter).filter(|_| false),'
# WF7 開人開到一半外掛關掉了,還接著開下一位
kw dev_flow_team_open.rs '        let one = plugin_on().then(|| sent(st.clone(), page, body));' \
   '        let one = Some(sent(st.clone(), page, body));'
echo "knives-dev-flow-whole-1223: 全咬"
