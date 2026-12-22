#!/usr/bin/env bash
# aib-knives: os=unix
# 重新整理後 partial_undo 的批次寫一行白話(fc7f9 11-26,ebab8 03:0x):打開合併面板讀 merge_log 最近幾批,這一種的 partial_undo 列出沒還原的項、說明沒有再試鈕。
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs, 6770f merge block) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# PU1 (打開面板不讀)
k 'if (A.merge) mgPartLoad(k); ' ''
# PU2 (別種的批次也列)
k 'b && b.kind === kind && b.state === '\''partial_undo'\''' 'b && b.state === '\''partial_undo'\'''
# PU3 (還原了的也算沒還原)
k '.filter((x) => x && x.state === '\''done'\''); if (!left.length && !cut) return '\'''\'';' '.filter((x) => x); if (!left.length && !cut) return '\'''\'';'
# PU4 (寫 uid 不寫名字)
k 'n = pn.get(t) || t;' 'n = t;'
# PU5 (沒寫重新整理後沒有再試鈕)
k ': esc(mgT('\''這幾項現在還是合併後的樣子;重新整理後這裡沒有「再試一次」,要改回請到對應那一列自己改'\''))}</div>`;' ': '\'''\''}</div>`;'
# PU6 (清單畫面沒掛)
k '${mgPartHtml(kind)}${G.map((g, gi) =>' '${G.map((g, gi) =>'
# PU7 (沒找到畫面沒掛)
k '${mgPartHtml(kind)}<div class="apn">${esc(mgWait(kind) ||' '<div class="apn">${esc(mgWait(kind) ||'
# PU8 (韓文少一句)
k '"{when} 那次合併還原時,有 {n} 項沒還原:{list}": "{when} 병합을 되돌릴 때 {n}개 항목이 되돌려지지 않았습니다: {list}",' ''
# PU9 (merge_log 帶錯參數)
k 'act('\''merge_log'\'', { limit: 10 })' 'act('\''merge_log'\'', {})'
# MP10 重新整理後有 retry 也不出再試鈕(6770f DECISION §1)
k 'can = b.can_undo === true && Number.isInteger(rt) && rt > 0 && hasAct('\''merge_undo'\'') === true' 'can = false'
# MP11 再試鈕不看 can_undo(還原期限過了還出)
k 'can = b.can_undo === true && Number.isInteger(rt) && rt > 0' 'can = Number.isInteger(rt) && rt > 0'
# MP12 再試沒走本人驗證(fingerAct)
k 'try { await fingerAct('\''merge_undo'\'', { batch_id: id }); }' 'try { await act('\''merge_undo'\'', { batch_id: id }); }'
# MP13 再試完沒重讀 merge_log
k 'S.mgPartBusy = '\'''\''; mgPartLoad(kind);' 'S.mgPartBusy = '\'''\'';'
# MP14 再試鈕被 A.mx 擋住點不動
k 'const pr = x.closest('\''[data-apmgpretry]'\''); if (pr) { mgPartRetry(pr.dataset.apmgpk, pr.dataset.apmgpretry); return true; }' 'const pr = null;'
# MP15 再試鈕英日韓沒字(退回繁中)
k '"這幾項現在還是合併後的樣子;可以按「再試一次還原」,或到對應那一列自己改": "These items' '"x": "These items'
