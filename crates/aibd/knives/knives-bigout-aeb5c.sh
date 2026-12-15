#!/usr/bin/env bash
# aib-knives: os=unix
# B1–B11。太大被截斷的一筆工具結果(aeb5c 12-08;5b560 轉 Andy 附圖 md_f6cbbd977050d0e0:席窗攤開一大片 base64):
# 解析不了、又是被截斷(cut)或開頭 {"type": 的一行 ⇒ 收成一行灰字「一則工具結果太大(約 N KB),已截斷,不顯示」、點開最多 2 KB;
# 抓得到 tool_use_id ⇒ 那支工具列寫「結果太大」不再「執行中」;一般不是 JSON 的短行照舊。
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs, big_*) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# B1 被截斷的工具結果照舊整行攤開(紅在 big_tool_result_spilled)
k apps/web/dist/ws.js 'const b = !j && bigOut(it, p); if (b) rows.push(' 'const b = !j && bigOut(it, p); if (b && false) rows.push('
# B2 看不出是太大的一筆(cut 不認)(紅在 big_tool_result_spilled)
k apps/web/dist/ws.js 'if (p.cut === true || /^\s*\{"type":/.test(s)) {' 'if (/^\s*\{"type":/.test(s) && s.length < 100) {'
# B3 一般短行也被收起來(紅在 big_short_line_hidden)
k apps/web/dist/ws.js 'if (p.cut === true || /^\s*\{"type":/.test(s)) {' 'if (p.cut === true || /^\s*\{"type":/.test(s) || s.length > 0) {'
# B4 沒被截斷、只是開頭 {"type": 的壞行照舊攤開(紅在 big_json_start_not_folded)
k apps/web/dist/ws.js 'if (p.cut === true || /^\s*\{"type":/.test(s)) {' 'if (p.cut === true) {'
# B5 席窗裡那支工具一直「執行中」(紅在 big_tool_result_still_running)
k apps/web/dist/ws.js '      if (!j) { bigSet(RES, it, p); continue; }' '      if (!j) continue;'
# B6 工具列不寫「結果太大」(紅在 big_tool_result_still_running;001c4 12-15 重錨:aa71ce3cb9 加了「結果很長」那一支,整個 res.big 分支一起拿掉)
k apps/web/dist/ws.js ' : res.big ? `<span class="wkst soft">${res.big.tr ? '\''結果很長,下面點開讀全文'\'' : '\''結果太大'\''}</span>` : res.err ?' ' : res.err ?'
# B7 正在做什麼那一行照舊等著那支工具(紅在 big_tool_result_still_running)
k apps/web/dist/ws.js '      if (!lineJ(it, p)) bigSet(RES, it, p); // 太大' '      if (false) bigSet(RES, it, p); // 太大'
# B8 點開看的不只 2 KB(紅在 big_peek_not_2k)
k apps/web/dist/ws.js '  const BIG_PEEK = 2048;' '  const BIG_PEEK = 4096;'
# B9 點那一行沒反應(紅在 big_click_not_wired)
k apps/web/dist/ws.js "    const bo = x.closest('[data-bigout]'); if (bo && bo.dataset.bigout) {" "    const bo = null; if (bo && bo.dataset.bigout) {"
# B10 跑中那張卡(在想…)照舊印出原始 JSON 的頭(紅在 big_run_card_spilled)
k apps/web/dist/ws.js "        if (b) { pushLine({ cls: '', txt: '一則工具結果太大(' + bigWord(b)" "        if (b && false) { pushLine({ cls: '', txt: '一則工具結果太大(' + bigWord(b)"
# B11 點開工具列時「結果太大」被當 ▸ 轉成直的(紅在 big_label_turned)
k apps/web/dist/ws.css '.wkb.open .wkst:not(.run):not(.bad):not(.soft){transform:rotate(90deg)}' '.wkb.open .wkst:not(.run):not(.bad){transform:rotate(90deg)}'
