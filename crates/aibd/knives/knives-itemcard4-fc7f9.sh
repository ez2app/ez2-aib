#!/usr/bin/env bash
# aib-knives: os=unix
# fc7f9 統一資訊卡 + Skill 版本歷史 + 從 git 讀入骨架(DECISION-itemcard-council-ebab8-1128 r1 §一 §六 §八;IFACE-itemcard-page-fc7f9-1128)
# 第 4 份(11-29 pv10 #904:一檔超過 crate knives 的時限,依序切開;刀的內容與順序不變)
# k / kc broken turn the_page_is_checked_without_a_browser (ws-static) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
kc() { python3 -I scripts/knife.py apps/web/dist/ws.css "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# SI4 套 img.src 前不再核
k 'if (icImgOk(d)) e.src = '\''data:image/svg+xml;base64,'\'' + d;' 'e.src = '\''data:image/svg+xml;base64,'\'' + d;'
# SI5 圖示資料直接寫進 HTML 字串
k '<img alt="" data-icimg="${esc(key)}" draggable="false"></span>`; } // 本人核准過' '<img alt="" src="data:image/svg+xml;base64,${C.icon_data}" draggable="false"></span>`; } // 本人核准過'
# SI6 核准過也不顯示
k 'if (icImgOk(C.icon_data)) { const key' 'if (false) { const key'
# SI7 沒有 act 也出鈕
k 'const btn = hasAct('\''item_icon_approve'\'') === true && kind && id && sha ?' 'const btn = kind && id && sha ?'
# SI8 沒過檢查的也給鈕
k 'if (typeof C.icon_svg_refused === '\''string'\'') return esc(' 'if (false) return esc('
# SI9 按指紋前不先給人看圖
k 'if (S.icAsk && S.icAsk.key === key && !S.icAsk.prev && first && icImgOk(first.preview)) {' 'if (false) {'
# SI10 預覽圖不核字元集
k '&& !S.icAsk.prev && first && icImgOk(first.preview)) {' '&& !S.icAsk.prev && first) {'
# SI11 預覽圖用完不清
k 'finally { IC_IMG.delete('\''pv:'\'' + key); render(); }' 'finally { render(); }'
# SI12 不帶 sha256(核准不綁這張圖)
k '{ kind, id, sha256: sha }, (t, sec, first)' '{ kind, id }, (t, sec, first)'
# SI14 沒有 act 也送
k 'if (hasAct('\''item_icon_approve'\'') !== true || (kind !== '\''plugin'\''' 'if ((kind !== '\''plugin'\'''
# SI15 icons_full 沒配字
k 'icons_full: '\''核准紀錄太多(超過 1 MB),這次沒存'\''' 'icons_full: '\'''\'''
# SI16 元素放進頁面後不套 img.src
k 'applySty(nd); applyIcImg(nd); }' 'applySty(nd); }'
# SI17 拒絕原因直接丟代號
k ''\''圖裡有不准的元素 '\'' + x.slice(8)' 'x'
# SI18 卡片沒有自帶圖示那一列
k 'esc(icRefused(C))) : '\'''\'', r('\''自帶圖示'\'', icSvgRow(C))].join('\'''\'');' 'esc(icRefused(C))) : '\'''\''].join('\'''\'');'
# SI19 指紋卡標題變成 act 名
k 'String(first.words || (FP_WHAT[type] ? FP_WHAT[type](body || {}, first)[0] : type))' 'String(first.words || type)'
# SI20 點鈕不送
k '{ const b = x.closest('\''[data-icsvg]'\''); if (b) { icSvgAsk(' '{ const b = null; if (b) { icSvgAsk('
# SI21 完成後沒重讀清單
k 'S.icAsk = { key, msg: r && r.nothing ? '\''這張圖已經核准過,照常顯示'\'' : '\''已核准,換上自帶圖示'\'' }; await reload();' 'S.icAsk = { key, msg: r && r.nothing ? '\''這張圖已經核准過,照常顯示'\'' : '\''已核准,換上自帶圖示'\'' };'
# SI22 自帶圖示 img 沒填滿方塊
kc '.icon.img img{width:100%;height:100%;object-fit:contain;display:block}' ''
# SI13 等指紋時可以再按一次
k '|| (S.icAsk && S.icAsk.busy)) return;' ') return;'
# NS1 會加入的檔沒上限
k 'files.slice(0, SKG_MAX).map(' 'files.map('
# NS2 略過的檔沒上限
k 'skip.slice(0, SKG_MAX).map(' 'skip.map('
# NS3 超過上限沒說另幾個
k '${fl}${more(files.length)}' '${fl}'
# NS4 版本清單沒讀完存檔鈕照樣可按
k 'else if (skvWait(E)) {' 'else if (false) {'
# NS5 版本清單沒讀完照樣送
k 'if (skvWait(E)) return; // f163c N4' '// f163c N4'
# NS6 讀版本中不算沒讀完
k '|| S.skv.name !== E.name || S.skv.loading));' '|| S.skv.name !== E.name));'
# NS7 版本清單讀不到不先講
k 'else if (E.mode === '\''edit'\'' && h && S.skv && S.skv.name === E.name && S.skv.err)' 'else if (false)'
# NS8 清單讀回來不重核存檔鈕
k 'render(); if (S.skEd && S.skEd.name === n && typeof skDlgCheck === '\''function'\'') skDlgCheck();' 'render();'
# GP1 宮格沒有欄數鈕
k '${v === '\''grid'\'' ? `<span class="ivsw ivcols"' '${false ? `<span class="ivsw ivcols"'
# GP2 欄數不記
k 'try { localStorage.setItem('\''aib.ws.cols.'\'' + tab, String(n)); }' 'try { }'
# GP3 欄數收壞值
k 'if (!IV_TABS.includes(tab) || !IV_COLS.includes(n)) return;' 'if (!IV_TABS.includes(tab)) return;'
# GP4 手機寬不壓成 2 欄
k 'const ivCols = (tab) => (ivNarrow() ? 2 : ivColsSaved(tab));' 'const ivCols = (tab) => (ivColsSaved(tab));'
# GP5 每頁不照欄數
k 'per = ivGet(tab) === '\''grid'\'' ? ivCols(tab) * IV_ROWS : IV_LIST' 'per = ivGet(tab) === '\''grid'\'' ? 12 : IV_LIST'
# GP6 切篩選不回第 1 頁
k 'let p = !P || P.sub !== sub ? 0 :' 'let p = !P ? 0 :'
# GP7 換欄數不保留第一項
k 'P.per !== per ? Math.floor(P.first / per) : P.p;' 'P.p;'
# GP8 頁碼越界
k 'p = Math.min(Math.max(0, Number(p) || 0), pages - 1);' 'p = Number(p) || 0;'
