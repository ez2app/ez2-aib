#!/usr/bin/env bash
# fc7f9 清理卡「清理 | 記錄」分頁 + 四級分段(ebab8 11-28 15:01 派工;DECISION-cleanup-catalog-ebab8-1128 r1;3e53b PRE-READ-cleanlog-patrol-3e53b-1128 CL2 / CL5 / L1 / L4)
# k / kc broken turn the_page_is_checked_without_a_browser (ws-static) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
kc() { python3 -I scripts/knife.py apps/web/dist/ws.css "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# CLP1 沒有 clean_log 也出記錄分頁
k 'if (O.kind === '\''clean'\'' && hasAct('\''clean_log'\'') === true) {' 'if (O.kind === '\''clean'\'') {'
# CLP2 讀記錄不看 act 有沒有
k 'if (!O || O.kind !== '\''clean'\'' || hasAct('\''clean_log'\'') !== true) return;' 'if (!O || O.kind !== '\''clean'\'') return;'
# CLP3 清空垃圾桶那列又加一次總量
k 'for (const r of L.runs) { if (!r || r.kind === '\''empty'\'') continue;' 'for (const r of L.runs) { if (!r) continue;'
# CLP4 總數不分這台 / 其他主機
k 'const o = r.host ? b : a;' 'const o = a;'
# CL5 搬進垃圾桶被算成已空出
k 'if (i.state === '\''trash'\'') o.trash += v; else if (i.state === '\''freed'\'') o.freed += v;' 'o.freed += v;'
# CLP5 讀不懂的列沒顯示
k 'if (L.bad > 0) h +=' 'if (false) h +='
# CLP6 讀不到記錄還畫 0 MB
k 'if (L.err && !L.runs.length) return h +' 'if (false) return h +'
# CLP7 後端分兩邊的總數不用
k 'if (T && T.this && typeof T.this === '\''object'\'') {' 'if (false) {'
# CLP8 再載入沒帶游標
k 'more ? { range: L.rng, limit: 20, before: L.next }' 'more ? { range: L.rng, limit: 20 }'
# CL2 記錄路徑不跳脫
k 'return `<div class="cldi"><span class="p">${dot}${esc(String((i && i.path) || '\'''\''))}</span>' 'return `<div class="cldi"><span class="p">${dot}${String((i && i.path) || '\'''\'')}</span>'
# CLP9 主機標籤不跳脫
k '${r.host ? `<span class="cltag host">${esc(String(r.host))}</span>` : '\'''\''}' '${r.host ? `<span class="cltag host">${String(r.host)}</span>` : '\'''\''}'
# CLP10 狀態不明寫成已空出
k 'i && i.state === '\''freed'\'' ? '\''<span class="st-e">已空出</span>'\'' : '\''<span class="hv">狀態不明</span>'\''' ''\''<span class="st-e">已空出</span>'\'''
# CLP11 要看一眼 / 個人資料也預設勾
k '&& !(it.level >= 3)) picks[String(it.id)] = true;' ') picks[String(it.id)] = true;'
# CLP12 個人資料送去清
k 'const pickedItems = (O.items || []).filter((it) => it && it.id && O.picks && O.picks[String(it.id)] && !it.in_use && !it.done && it.level !== 4);' 'const pickedItems = (O.items || []).filter((it) => it && it.id && O.picks && O.picks[String(it.id)] && !it.in_use && !it.done);'
# CLP13 個人資料勾選框可按
k '${lock || it.in_use || it.done || O.busy ? '\''disabled'\'' : '\'''\''}' '${it.in_use || it.done || O.busy ? '\''disabled'\'' : '\'''\''}'
# CLP14 不認得的等級被預設勾
k 'n === 4 ? n : 3; };' 'n === 4 ? n : 1; };'
# CLP15 舊版 aibd 全變不勾
k 'level: lvOn ? clLv(x.level) : 1,' 'level: lvOn ? clLv(x.level) : 3,'
# CLP16 沒寫含幾項要看一眼
k '${lookN ? `，含 ${lookN} 項要看一眼` : '\'''\''}' '${'\'''\''}'
# CLP17 清單不收合
k 'op = allOpen || !!open[id];' 'op = true;'
# CLP18 四級順序亂
k 'for (const lv of [1, 2, 3, 4]) {' 'for (const lv of [4, 3, 2, 1]) {'
# CLP19 打開鈕不看 act
k 'if (!O || hasAct('\''clean_reveal'\'') !== true) return;' 'if (!O) return;'
# CLP20 清單列名不跳脫
k '<span class="nm">${esc(nmx)}</span>' '<span class="nm">${nmx}</span>'
# CLR1 不打字也能刪
k 'if (!R || R.busy || R.typed !== CL_RED_WORD || !clRedOn()) return;' 'if (!R || R.busy || !clRedOn()) return;'
# CLR2 刪除鈕不看打字
k '${ok && !R.busy && L.length ? '\'''\'' : '\''disabled'\''}' '${!R.busy && L.length ? '\'''\'' : '\''disabled'\''}'
# CLR3 打的字沒送給 aibd 核對
k '{ ids: L.map((it) => String(it.id)), typed: R.typed }' '{ ids: L.map((it) => String(it.id)) }'
# CLR4 紅色刪除沒走本人確認
k 'const res = await fingerAct('\''clean_red_apply'\'',' 'const res = await act('\''clean_red_apply'\'','
# CLR5 紅級跟其他級混批
k '(O.items || []).filter((it) => it && it.level === 4 && O.picks' '(O.items || []).filter((it) => it && O.picks'
# CLR6 打字框收貼上
k 'if (ev !== '\''beforeinput'\'' || /^insertFrom(Paste|Drop|PasteAsQuotation)$/.test(String(e.inputType || '\'''\''))) e.preventDefault();' 'if (false) e.preventDefault();'
# CLR7 打字時刪除鈕不跟著變
k 'if (b) b.disabled = S.opt.red.typed !== CL_RED_WORD ||' 'if (b) b.disabled = false ||'
# CLR8 風險頁名稱不跳脫
k '<b>${esc(String(it.name || it.path || it.id))}</b><span>${clSize(it.bytes)}</span>' '<b>${String(it.name || it.path || it.id)}</b><span>${clSize(it.bytes)}</span>'
# CLR9 風險頁沒寫能否救回
k '['\''能否救回'\'', '\''先搬進 AIB 垃圾桶，7 天內可救回;要立刻空出空間得再按「立刻清空垃圾桶」,清空後就救不回'\'']' '['\''能否救回'\'', '\'''\'']'
# CLR10 沒有 act 也能勾紅級
k 'lock = lv === 4 && !clRedOn(),' 'lock = false,'
# CLR11 紅色刪除送了一般確認鈕
k 'if (O.kind === '\''clean'\'' && O.red) return h + clRedHtml(O) + '\''</div>'\'';' 'if (false) return h + clRedHtml(O) + '\''</div>'\'';'
