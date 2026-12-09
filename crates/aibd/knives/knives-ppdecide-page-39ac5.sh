#!/usr/bin/env bash
# aib-knives: os=unix
# 人格提案進「等你決定」(39ac5 12-07;9ad07 派,Andy 回了四次「同意」找不到核准鈕):有提案在等就在「等你決定」頂端出卡,
# 一張一件、一顆「核准(按指紋)」;清單自己定時讀(推送接著時 tick 不跑)、收到 persona_propose.* 事件就重讀;點擊不限加夥伴視窗開著。
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs, pp_*) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kf() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# P1 件數沒算人格提案
kf ws.js '+ top1 + ppq.n, rest' '+ top1, rest'
# P2 「等你決定」不畫提案卡
kf ws.js '    return { n: L.length, h: L.map(ppDqCard).join('"''"') + msg };' '    return { n: L.length, h: msg };'
# P3 過期的提案還列著
kf ws.js "!(Number(p.expires_at) > 0) || Number(p.expires_at) * 1000 > Date.now()" 'true'
# P4 開頁不讀(只在打開「我的 AI 夥伴」時讀)
kf ws.js "  function ppFirst() { const P = S.pp; if (!(P && (P.at || P.busy))) ppRead(); }" "  function ppFirst() { }"
# P5 讀到一半又來事件 ⇒ 漏讀
kf ws.js "    if (P.busy) { P.again = true; return; }" "    if (P.busy) return;"
# P6 tick 沒叫開頁那一次
kf ws.js "      if (typeof ppFirst === 'function') ppFirst();" ''
# P7 收到提案事件不重讀
kf ws.js "if (blk.includes('\"persona_propose.') && typeof ppRead === 'function') ppRead();" ''
# P8 核准鈕只在加夥伴視窗開著時有用
kf ws.js "    { const ppo = x.closest('[data-ppok]'); if (ppo) return ppApprove(ppo.dataset.ppok);" "    { const ppo = null; if (ppo) return ppApprove(ppo.dataset.ppok);"
# P9 用戶資料夾頁一直重讀
kf ws.js " if (rgCode(e) === 'persona_built_in_page_only') P.off = true;" ''
# P10 改了什麼直接攤開
kf ws.js 'open = !!(S.ppDiff && S.ppDiff[rid]);' 'open = true;'
# P11 核准鈕的字不寫要驗證
kf ws.js "fpSay : (t) => t)('核准(按指紋)')" "fpSay : (t) => t)('核准')"
# P12 推送斷線又接上不重讀
kf ws.js "      if (PUSH.up) { if (typeof ppRead === 'function') ppRead(); }" "      if (PUSH.up) { }"
# P13 分頁回到前景不重讀
kf ws.js "  document.addEventListener('visibilitychange', () => { if (!document.hidden && typeof ppRead === 'function') ppRead(); });" ''
# P14 又加回定時輪詢
kf ws.js "  function ppFirst() {" "  function ppTick() { setInterval(ppRead, 15000); } function ppFirst() {"
# P15 推送第一次接上不讀(開頁後 aibd 安靜就一直沒有卡;aeb5c REVIEW-ppdecide-ea3390dabd M1)
kf ws.js " else if (typeof ppFirst === 'function') ppFirst();" ";"
# P16 拿到版本時不讀(推送先接上、版本後到 ⇒ 開頁沒有卡)
kf ws.js " dryCheck(); if (typeof ppFirst === 'function') ppFirst(); })" " dryCheck(); })"
# P17 等你決定的人格提案卡,夥伴寫的理由沒跳脫(別人的字直接進頁面)
kf ws.js "\${esc(String(p.why || ''))}" "\${String(p.why || '')}"
# P18 差異收著也能直接按核准(afb95 #959 M1:指紋窗沒有差異,沒看就寫回)
kf ws.js "\${open ? 'data-ppok' : 'data-ppsee'}" 'data-ppok'
# P19 攤開了還是按不動核准
kf ws.js "\${open ? 'data-ppok' : 'data-ppsee'}" 'data-ppsee'
# P20 收著時按核准沒接線(按了沒反應)
kf ws.js "      const pps = x.closest('[data-ppsee]'); if (pps) { (S.ppDiff = S.ppDiff || {})[pps.dataset.ppsee] = true; return render(); }" ''
# P21 攤開後鈕字沒換成「看過了,核准」
kf ws.js "fpSay : (t) => t)('看過了,核准(按指紋)')" "fpSay : (t) => t)('核准(按指紋)')"
