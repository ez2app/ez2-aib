#!/usr/bin/env bash
# aib-knives: os=any
# r40 流程層的資料(feat/r40b-flow-data-aeb5c-1215;DESIGN-r40-flowdata-aeb5c-1215 r1)
# 每一把改壞 apps/web/dist/r40 的 r40-flow-data.js、r40-flow-core.js(39ac5 12-15 從 r40-flow-data.js 抽出的共用轉換)或 flow.js 一處,要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;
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
k r40-flow-core.js "&& r.dot === 'working') live" ') live'
# RF3 這個專案用的規章沒排第一(r40_flow_own_rulebook_first)
k r40-flow-data.js '.sort((a, b) => (b.id === mine) - (a.id === mine))' ''
# RF4 flow.js 比 meet40.js 先放(r40_flow_no_cred_boot)
k r40-flow-data.js "if (!mine()) { await boot('meet40.js'); await boot('flow.js'); }" "if (!mine()) { await boot('flow.js'); await boot('meet40.js'); }"
# RF5 任務照層數判，不照 task(r40_flow_task_by_flag)
k r40-flow-core.js "r.task ? '任務' : r.level === 1 ? '大項' : '小項'" "r.level === 3 ? '任務' : r.level === 1 ? '大項' : '小項'"
# RF6 過了 / 在這站對調(r40_flow_st_card)
k r40-flow-core.js 'x.passed_by ? 2 : x.now ? 1 : 0' 'x.passed_by ? 1 : x.now ? 2 : 0'
# RF7 編號差一，和 card.number 對不上(r40_flow_numbers)
k r40-flow-core.js "(up.no ? up.no + '.' : '') + (up.kids.length + 1)" "(up.no ? up.no + '.' : '') + (up.kids.length)"
# RF8 r40b 的假 git 頭又回來(r40_flow_no_r40b_records)
k r40-flow-data.js "green: DASH, spend: []" "green: '70f468f17', spend: []"
# RF9 百分比又照十站算(r40_flow_steps_real_stations;flow.js 由 r40-flow.mjs F6 產)
k flow.js 'a.length*R.cols.length]' 'a.length*10]'
# RF10 「程式寫完」照第 3 站，不照規章裡寫程式那一站(r40_flow_station_by_role)
k flow.js 'wrote=i=>full(i,r40flow.si.code)' 'wrote=i=>full(i,2)'
# RF11 r40b 十站的動詞寫死回來(r40_flow_no_ten_station_words)
k flow.js 'DO=R.cols.slice()' "DO=['寫做法','審做法','寫程式','審程式','用 Mac 測試','故意弄壞來試','用 Windows 測試','用 Linux 測試','看真的畫面','等你試']"
# RF12 站的角色照位置猜，不照 kind(r40_flow_station_roles)
k r40-flow-data.js "const code = k.indexOf('code'), ro = k.indexOf('review_other')" 'const code = 2, ro = 4'
# RF13 讀完沒設 si,flow.js 的角色全是 -1(r40_flow_si_after_load)
k r40-flow-data.js 'si: roles(B), stage: stage(waitB)' 'stage: stage(waitB)'
# RF14 r40flow.dash 收下 TODO 表沒有的鍵(r40_flow_dash)
k r40-flow-data.js "if (!TODO[key]) throw new Error('r40flow.dash:TODO 表沒有 ' + key); " ''
# RF15 el() 不收元素，可按的「—」變成 [object HTMLSpanElement](r40_flow_dash_used)
k flow.js 'if(x&&x.nodeType)e.append(x);else e.textContent=x' 'e.textContent=x'
# RF16 時間紀錄的篩選鈕又寫死 r40b 的席名(r40_flow_no_r40b_seats)
k flow.js "const W=['',...new Set(R.seats.map(s=>s[0]).filter(Boolean))]" "const W=['','Andy','18992','aeb5c','afb95','001c4']"
# RF17 沒有預計時「預計一共 NaN 時」(r40_flow_eta_no_nan)
k flow.js "el('span','r dim',(v=>typeof v===\"number\"&&isFinite(v))(e[2])?hm(e[2]):'—')" "el('span','r dim',hm(e[2]))"
# RF18 現在在哪一站又寫死在「開發」(r40_flow_stage_real)
k flow.js 's=demo?demo.s:!cur?r40flow.stage:leaves(cur).every(x=>state(x)===3)?5:r40flow.stage' 's=demo?demo.s:!cur?4:leaves(cur).every(x=>state(x)===3)?5:4'
# RF19 「正在試用」什麼都沒做完也寫(r40_flow_stage_real)
k flow.js "r40flow.anyDone?'正在試用':''" "'正在試用'"
# RF20 站先看 station_now 不看 at(手做的項目會停在「草稿」;r40_flow_stage)
k r40-flow-data.js 'has(waitB.at) ? STAGE[waitB.at] : has(waitB.station_now)' 'has(waitB.station_now) ? STAGE[waitB.station_now] : has(waitB.at)'
# RF21 前面的站沒走過也標走過(r40_flow_stage_real)
k flow.js '(demo?k<s:k<s&&r40flow.walked.includes(k))' '(k<s)'
# RF0 對照刀:只加一行註解，要綠
cargo run -q --locked -p aib-xtask -- knife-control --name RF0 \
  --mark apps/web/dist/r40/r40-flow-data.js '// ---- 轉換(純函式，不碰網路;測試在 vm 裡用固定回答實跑) ----' \
  --run 'test the_page_is_checked_without_a_browser=1' --tail the_page_is_checked \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS RF0 對照刀不綠" >&2; }

# 彙總:不咬的把數(上面每把已印 KNIFE-MISS 與錨點)
if [ -n "$KNIFE_MISS" ]; then echo "knives-r40-flow-data-aeb5c: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-r40-flow-data-aeb5c: 全咬"
