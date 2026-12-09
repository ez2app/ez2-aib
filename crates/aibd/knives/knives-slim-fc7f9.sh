#!/usr/bin/env bash
# aib-knives: os=unix
# 工作台瘦身(fc7f9 11-27;Andy 10:25 截圖「最上方那塊太佔位 / 新加測試主機沒出現」,20:0x「設計圖可以,開始做」= MOCK-slim-fc7f9-1127):
# 頂端等你決定一條、每件一行、按回答才出框;測試機 / 外掛 / 節省時間各一行、按看才列;樹只開目前這條路;測試機清單 30 秒重讀。
# k / kc broken turn the_page_is_checked_without_a_browser (ws-static) red; ks broken turns the_page_draws_savings_and_plugins_only_from_what_it_was_told (saved-blocks) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
kc() { python3 -I scripts/knife.py apps/web/dist/ws.css "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
ks() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_draws_savings_and_plugins_only_from_what_it_was_told \
  -- cargo test -p aibd --locked --test page_saved_blocks the_page_draws_savings_and_plugins_only_from_what_it_was_told; }
# SL1 等你決定預設又攤開
k 'const open = S.dqOpen === true;' 'const open = S.dqOpen !== false;'
# SL2 沒有件數也沒有席仍出一格
k 'if (!all && !S.dqDone.length && !prog && !present().length && !rd && !(typeof pnBtn === '\''function'\'' && pnBtn())) return '\'''\'';' 'if (false) return '\'''\'';'
# SL3 收起那行在做 / 閒數字對調
k '${busyN} 在做 / ${idleN} 閒' '${idleN} 在做 / ${busyN} 閒'
# SL4 每件又帶輸入框(不用按回答)
k '    if (S.dqAns === x.card) return dqFull(x);' '    return dqFull(x);'
# SL5 知道類也出回答鈕
k '${know ? '\'''\'' : `<button type="button" class="k g" data-dqans=' '${false ? '\'''\'' : `<button type="button" class="k g" data-dqans='
# SL6 攤開那件沒有收起
k '${later}<button type="button" class="k" data-dqans="">收起</button></div></div>`;' '${later}</div></div>`;'
# SL7 展開後只列 3 件
k '  const DQ_SHOW = 8;' '  const DQ_SHOW = 3;'
# SL8 展開鈕沒接上
k 'if (x.closest('\''[data-dqtoggle]'\'')) { S.dqOpen = S.dqOpen !== true; return render(); }' 'if (x.closest('\''[data-dqtoggle]'\'')) { S.dqOpen = S.dqOpen === false; return render(); }'
# SL11 一行題目不截斷
kc '.dq1 .dqq1{flex:1;min-width:0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;' '.dq1 .dqq1{flex:1;min-width:0;'
# TS1 按過加的開發機又自動攤開整張清單
k 'open = !!T.open; // 工作台瘦身' 'open = !!T.open || thWant(); // 工作台瘦身'
# TS2 有加過的機器又逐台列名字與位址
k '    if (!open && !T.see) return `<div class="thh thsum">' '    if (false) return `<div class="thh thsum">'
# TS3 一行的可跑收據算成全部
k 'esc(W.sum(kept.length, kept.filter((m) => m.pinned).length))' 'esc(W.sum(kept.length, kept.length))'
# TS4 列出來時沒有收起
k '    if (!open) h = h.replace(' '    if (false) h = h.replace('
# TS5 測試機清單不再重讀(新加的不出現)
k 'if (S.th && (S.th.list || S.th.err) && !S.th.loading && Date.now() - (S.th.at || 0) > 30000) thLoad();' 'if (false) thLoad();'
# TS8 讀失敗一次後不再自動重讀(f163c 4140ac02 N1)
k 'if (S.th && (S.th.list || S.th.err) && !S.th.loading' 'if (S.th && S.th.list && !S.th.loading'
# TS6 重讀後忘了看 / 加的狀態
k 'row: (S.th && S.th.row) || {}, open: !!(S.th && S.th.open), see: !!(S.th && S.th.see) }' 'row: (S.th && S.th.row) || {}, open: false, see: false }'
# TS7 一行的英文沒換
k "en: { sum: (k, p) => \`\${k} added · \${p} run receipts\`, see: 'Show'" "en: { sum: (k, p) => \`\${k} 台 · 可跑收據 \${p}\`, see: '看'"
# TR1 點樹上一項不收起別的
k 'if (row) { S.sel = row.dataset.node; S.open = treePath(S.sel);' 'if (row) { S.sel = row.dataset.node; treePath(S.sel).forEach((i) => S.open.add(i));'
# TR2 路徑少了自己
k 'k < 64; n = n.parent ? S.tree.get(n.parent) : null, k++) o.add(n.id);' 'k < 64; n = n.parent ? S.tree.get(n.parent) : null, k++) if (n.id !== id) o.add(n.id);'
# PL1 外掛又逐個列(紅叉一排)
ks '    if (!S.plgSee && !T.msg) return ' '    if (false) return '
# PL2 一行不算讀不到的
ks "nBad ? \`\${nBad} 個讀不到\` : ''" "''"
# PL3 一行不算不能跑的
ks "nStuck ? \`\${nStuck} 個不能跑\` : ''" "''"
# PL4 有問題時一行不標紅
ks "<span class=\"hv \${nBad || nStuck || T.r.switches_readable === false ? 'bad' : ''}\">" "<span class=\"hv\">"
# PL5 開關出錯時藏在一行裡
ks 'if (!S.plgSee && !T.msg) return' 'if (!S.plgSee) return'
# PL6 展開後沒有收起
ks '      h = head.replace('\''</div>'\'', `<button type="button" class="k" data-plgsee="0">收起 ${typeof chvSpan === '\''function'\'' ? chvSpan(true) : '\'''\''}</button></div>`);' '      h = head;'
# TT1 節省時間又出五格
ks '    if (S.tsSee === false) { const d = B.today;' '    if (false) { const d = B.today;'
# TT2 一行少了今天的數字
ks '`<b>⏱ 節省時間</b><span class="hv">今天 ${esc(tsDur(d.clock_ms))}</span>`' '`<b>⏱ 節省時間</b>`'
# TT3 今天沒數字也畫
ks "if (!d || typeof d.clock_ms !== 'number') return head + '<div class=\"thr hv\">讀不到省時數字</div>';" ""
# TT4 五格展開後沒有收起
ks "let h = head.replace('</div>', \`<button type=\"button\" class=\"k\" data-tssee=\"0\">收起 \${typeof chvSpan === 'function' ? chvSpan(true) : ''}</button></div>\`) + '<div class=\"tsb\">';" "let h = head + '<div class=\"tsb\">';"
# TS9 讀失敗後忘了看 / 加的狀態
k 'errText(e), at: Date.now(), row: {}, open: !!(S.th && S.th.open), see: !!(S.th && S.th.see) }' 'errText(e), at: Date.now(), row: {} }'
# TT5 節省時間預設又收成一行(Andy 21:0x 預設攤開三格)
ks 'if (S.tsSee === false) { const d = B.today; /*' 'if (!S.tsSee) { const d = B.today; /*'
