#!/usr/bin/env bash
# aib-knives: os=unix
# 多帳號接力頁面(fc7f9 11-27;Andy 23:4x「同一品牌先登入好不同帳號、一個用盡自動接替,支援 OAuth / API Key」;DESIGN-multi-account-plugin-ebab8-1127 r1 + 3e53b PRE-READ):
# 第 4 份(11-29 #905:一檔超過 crate knives 的時限,依序切開;刀的內容與順序不變)
# 每顆鈕看各自的 act、名稱純文字、API Key 只送一次且頁面不留、只顯示末 4 碼、順序拖曳只改草稿、存順序 / 刪除 / 加入走本人驗證、第 1 組不能刪、提醒服務條款。
# k / kc broken turn the_page_is_checked_without_a_browser (ws-static) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
kc() { python3 -I scripts/knife.py apps/web/dist/ws.css "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }

# LH7 不照 login_reason 寫
k 'relogWhy(String(V.login_reason || '\''login_in_parent'\''))' 'relogWhy('\''login_in_parent'\'')'
# LH8 標題列重綁不灰
k '(S.relog && !S.relog.done) || no ? '\''disabled'\'' : '\'''\''' '(S.relog && !S.relog.done) ? '\''disabled'\'' : '\'''\'''
# LH9 帳號列重綁不灰
k ''\'' disabled'\'' : (typeof loginNo === '\''function'\'' ? loginNo(pv) : '\'''\'') ? ` disabled title=' ''\'' disabled'\'' : false ? ` disabled title='
# LH10 加帳號 OAuth 不擋
k 'if ((typeof loginNo === '\''function'\'' ? loginNo(pv) : '\'''\'')) { chk.textContent' 'if (false) { chk.textContent'
# LH11 卡片沒有那一行白話
k '${note}${open ? cardLines + arHtml(k) : `<div class="acsum">${cardSum}</div>`}${acuSyncRow(k, mine, nowS, openBtn)}</div>`;' '${open ? cardLines + arHtml(k) : `<div class="acsum">${cardSum}</div>`}${acuSyncRow(k, mine, nowS, openBtn)}</div>`;'
# LH12 標題列又把訊息擠在按鈕下
k 'relogHtml(k, true).replace(' 'relogHtml(k).replace('
# LH13 不能登入時點重新登入照樣跳指紋
k '&& !(typeof loginNo === '\''function'\'' ? loginNo(rlb.dataset.relogin) : '\'''\'')) return relogin(' ') return relogin('
# LH14 帳號列點重綁照樣跳指紋
k 'if (a && !(typeof loginNo === '\''function'\'' ? loginNo(k.pv) : '\'''\'') && !(S.relog' 'if (a && !(S.relog'
# AF1 預設不分 1 組 / 多組
k ': v === '\''0'\'' ? false : L.length < 2;' ': v === '\''0'\'' ? false : false;'
# AF2 不讀記住的收合
k 'const v = arLsGet('\''aib.acr.fold.'\'' + pv); return v === '\''1'\'' ? true' 'const v = null; return v === '\''1'\'' ? true'
# AF3 收合不記
k 'arLsSet('\''aib.acr.fold.'\'' + pv, fold ? '\''1'\'' : '\''0'\''); render(); }' 'render(); }'
# AF4 新狀況不自動打開
k 'if (news.some((x) => !seen.includes(x))) {' 'if (false) {'
# AF5 同樣狀況一直打開
k 'let seen = []; try { const v = JSON.parse(arLsGet('\''aib.acr.seen.'\'' + pv) || '\''[]'\'');' 'let seen = []; try { const v = JSON.parse('\''[]'\'');'
# AF6 狀況解除不記(同一件再發生不算新)
k 'if (news.length !== seen.length) arLsSet(' 'if (false) arLsSet('
# AF7 剛換組不算新狀況
k 'if (Number.isFinite(lr) && lr > 0) news.push('\''relay:'\'' + lr);' ''
# AF8 收合時沒有摘要
k '${fold ? arSum(pv, L, inUse) + msg :' '${fold ? msg :'
# AF9 收合鈕不見
k '${add}${fb}</div>${info}' '${add}</div>${info}'
# AF10 摘要沒有下一組
k 'next ? '\''下一組:'\'' + nm(next) : '\'''\''' ''\'''\'''
# AF11 到上限不亮黃點
k ': L.some((a) => a.state === '\''limit'\'') ? '\''hq'\'' : '\'''\'';' ': '\'''\'';'
# AF12 要重綁不亮紅點
k 'const dot = L.some((a) => a.state === '\''relogin'\'') ? '\''hr'\'' :' 'const dot = false ? '\''hr'\'' :'
# AF13 點收合鈕沒反應
k 'if (AR_NAME[pv]) arFoldSet(pv, b.getAttribute('\''aria-expanded'\'') === '\''true'\''); return; } }' 'return; } }'
# AF14 收合還是畫每組那一行
k ': full + reclaimNote + rows + save + lr + msg}</div>`;' ': full + reclaimNote + rows + save + lr + msg}${fold ? rows : '\'''\''}</div>`;'
# LH15 預覽版加帳號被拒寫成重綁的字
k '&& rc === '\''login_in_parent'\'' ? '\''帳號「'\''' '&& false ? '\''帳號「'\'''
# LH16 加帳號被拒後不重讀
k ': relogWhy(e) }; if (C && C.type === '\''acct_add'\'') arLoad(true); render(); }' ': relogWhy(e) }; render(); }'
# AR87 點下拉 / 按鈕也展開
k 'if (b && !x.closest('\''button, select, option, input, label, .armenu, .arsub, .argrip, .arbr'\'')) { arMenuTog' 'if (b) { arMenuTog'
# AR88 鍵盤開不了
k 'e.target.dataset.armenu && (e.key === '\''Enter'\'' || e.key === '\'' '\'')' 'e.target.dataset.armenu && (false)'
# AR89 aria-expanded 不跟著
k 'aria-expanded="${A.menu === key ? '\''true'\'' : '\''false'\''}" aria-label="${esc(name)}:點一下' 'aria-expanded="false" aria-label="${esc(name)}:點一下'
# AR90 列尾沒有箭頭
k '${m.length && typeof chvSpan === '\''function'\'' ? chvSpan(A.menu === key, '\''evchv archv'\'') : '\'''\''}</span>${amHtml}${miniHtml}${menu}' '</span>${amHtml}${miniHtml}${menu}'
# AR91 收起的列沒包成一行(下拉掉到第二行)
kc '.arrow .arline{flex:1 1 100%;min-width:0;display:flex;flex-wrap:nowrap;' '.arrow .arline{flex:1 1 100%;min-width:0;display:flex;flex-wrap:wrap;'
# AR92 被 … 切掉的字滑過看不到
k '<span class="arline" title="${esc([name, how, st.w, tip].filter(Boolean).join('\'' · '\''))}">' '<span class="arline">'
