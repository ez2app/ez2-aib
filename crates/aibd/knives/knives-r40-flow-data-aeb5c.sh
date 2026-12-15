#!/usr/bin/env bash
# aib-knives: os=any
# r40 流程層的資料(feat/r40b-flow-data-aeb5c-1215;DESIGN-r40-flowdata-aeb5c-1215 r1)
# 每一把改壞 apps/web/dist/r40/r40-flow-data.js 一處,要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;
# 後面的 reason 是 ws-static 裡守這一處的那一條。收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼。
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/r40/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS r40/$1: $2" >&2; }; }
# RF1 讀完換掉 R 物件:flow.js 手上那個還是空的(r40_flow_same_R)
k r40-flow-data.js 'for (const k of Object.keys(R)) if (k in o) R[k] = o[k];' 'Object.assign(api, { R: Object.assign({}, R, o) });'
# RF2 live 連閒著的任務也算「在這一站做」(r40_flow_live_station)
k r40-flow-data.js "&& r.dot === 'working') live" ') live'
# RF3 這個專案用的規章沒排第一(r40_flow_own_rulebook_first)
k r40-flow-data.js '.sort((a, b) => (b.id === mine) - (a.id === mine))' ''
# RF4 flow.js 比 meet40.js 先放(r40_flow_no_cred_boot)
k r40-flow-data.js "if (!mine()) { await boot('meet40.js'); await boot('flow.js'); }" "if (!mine()) { await boot('flow.js'); await boot('meet40.js'); }"
# RF5 任務照層數判，不照 task(r40_flow_task_by_flag)
k r40-flow-data.js "r.task ? '任務' : r.level === 1 ? '大項' : '小項'" "r.level === 3 ? '任務' : r.level === 1 ? '大項' : '小項'"
# RF6 過了 / 在這站對調(r40_flow_st_card)
k r40-flow-data.js 'x.passed_by ? 2 : x.now ? 1 : 0' 'x.passed_by ? 1 : x.now ? 2 : 0'
# RF7 編號差一，和 card.number 對不上(r40_flow_numbers)
k r40-flow-data.js "(up.no ? up.no + '.' : '') + (up.kids.length + 1)" "(up.no ? up.no + '.' : '') + (up.kids.length)"
# RF8 r40b 的假 git 頭又回來(r40_flow_no_r40b_records)
k r40-flow-data.js "green: DASH, spend: []" "green: '70f468f17', spend: []"
# RF0 對照刀:只加一行註解，要綠
cargo run -q --locked -p aib-xtask -- knife-control --name RF0 \
  --mark apps/web/dist/r40/r40-flow-data.js '// ---- 轉換(純函式，不碰網路;測試在 vm 裡用固定回答實跑) ----' \
  --run 'test the_page_is_checked_without_a_browser=1' --tail the_page_is_checked \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS RF0 對照刀不綠" >&2; }

# 彙總:不咬的把數(上面每把已印 KNIFE-MISS 與錨點)
if [ -n "$KNIFE_MISS" ]; then echo "knives-r40-flow-data-aeb5c: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-r40-flow-data-aeb5c: 全咬"
