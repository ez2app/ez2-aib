#!/usr/bin/env bash
# aib-knives: os=unix
# AI 開發流程的頁(FLOW 1.1b,做法 r2 第 6、7 節;R15、R23):apps/web/dist/dev-flow.js,從外掛頁打開。
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs, devflow_*) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kf() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# DFP1 專案名稱(用戶的字)當 HTML 放進頁面
kf dev-flow.js "nm.textContent = String(p.name || '');" "nm.innerHTML = String(p.name || '');"
# DFP2 外掛關著(409 plugin_off)沒說關著,當成讀不到
kf dev-flow.js "      else if (r.status === 409 && r.code === 'plugin_off') draw('plugin_off');" ""
# DFP3 事件串流來了 dev_flow.project.created 不重讀清單
kf dev-flow.js "if (/^data:/m.test(blk) && blk.includes('\"type\":\"' + EV_CREATED + '\"')) poke();" ""
# DFP4 另開計時器每 2 秒重讀(輪詢)
kf dev-flow.js "function poke() { clearTimeout(PUSH.t); PUSH.t = setTimeout(load, 250); }" "function poke() { clearTimeout(PUSH.t); PUSH.t = setTimeout(load, 250); } setInterval(load, 2000);"
# DFP5 (2.4.5 B) 合回會帶進誰的沒寫名字
kf dev-flow.js "    if (names.length) out.unshift(fill(W.m_brings, { names: names.join('、') }));" ""
# DFP6 合回了卻沒記下來,頁面不說
kf dev-flow.js "    if (b.recorded === false) out.push(W.m_unkept);" ""
# DFP7 不認得的代號直接寫上畫面
kf dev-flow.js "return W[own(MERGE_WHY, code) ? MERGE_WHY[code] : 'm_bad'];" "return own(MERGE_WHY, code) ? W[MERGE_WHY[code]] : code;"
# DFP8 (aeb5c 4fb4b121a4598a96 L1) 沒等到結果,寫成沒有合回
kf dev-flow.js "    if (!status || status >= 500) return W.m_unsure;" "    if (status === 501) return W.m_unsure;"
# DFP9 (L4) 別位 AI 改寫的,叫寫這一項的那位重交
kf dev-flow.js "    if (redone.some((x) => x.own !== false)) out.push(W.m_rewritten);" "    if (redone.length) out.push(W.m_rewritten);"
# DFP11 (r10b) 會帶進還沒審過的,按之前不說、合回照亮
kf dev-flow.js "    if (on.length || why.length) return true;" "    if (on.length && why.length) return true;"
# DFP12 (r10b, afb95 L1) 會帶進沒記錄的提交,合完才說
kf dev-flow.js "      d.appendChild(el('summary', '', fill(W.m_unseen, { n })));" ""
# DFP10 (L2) 這裡合不了,頁面不說
kf dev-flow.js "      else if (v.not_here === true) li.appendChild(el('span', 'dfst bad', W.m_not_here));" ""
