#!/usr/bin/env bash
# aib-knives: os=unix
# 多帳號接力頁面(fc7f9 11-27;Andy 23:4x「同一品牌先登入好不同帳號、一個用盡自動接替,支援 OAuth / API Key」;DESIGN-multi-account-plugin-ebab8-1127 r1 + 3e53b PRE-READ):
# 第 2 份(11-29 #905:一檔超過 crate knives 的時限,依序切開;刀的內容與順序不變)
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

# AR32 驗證過期沒白話(刪除 / 改順序也會碰到,用中性字)
k 'ticket: '\''這次驗證過期或用過了,再按一次'\'',' 'ticketx: '\''這次驗證過期或用過了,再按一次'\'','
# AR33 重綁鈕看錯 act
k '&& RELOG_NAME[pv] && arHas('\''provider_relogin'\'');' '&& RELOG_NAME[pv] && arHas('\''acct_add'\'');'
# AR34 金鑰暫存過期沒說要再貼
k 'key_expired: '\''等太久了,API Key 只暫留 5 分鐘;要再貼一次 Key 重加'\'',' 'key_expiredx: '\''等太久了,API Key 只暫留 5 分鐘;要再貼一次 Key 重加'\'','
# AR35 金鑰過期沒回到輸入框
k 'try { kin.focus(); } catch (er) {' 'try { } catch (er) {'
# AR36 金鑰過期說兩次要再貼
k '(rc === '\''key_expired'\'' ? '\'''\'' : '\''(Key 沒留在頁面,要再貼一次)'\'')' ''\''(Key 沒留在頁面,要再貼一次)'\'''
# AR37 api_key:false 仍出 API Key 選項
k '${keyOk ? '\''<label>' '${true ? '\''<label>'
# AR38 api_key:false 仍送出金鑰
k 'if (!arKeyOk(pv)) { kin.value = '\'''\'';' 'if (false) { kin.value = '\'''\'';'
# AR39 舊形狀(沒有 api_key 欄)不出 API Key
k 'return !(P && P.api_key === false); }' 'return !!(P && P.api_key); }'
# AR40 key_format 沒白話
k 'key_format: '\''API Key 格式不對' 'key_formatx: '\''API Key 格式不對'
# AR41 key_store 沒白話
k 'key_store: '\''系統鑰匙圈存不進去' 'key_storex: '\''系統鑰匙圈存不進去'
# AR42 key_login_timeout 沒白話
k 'key_login_timeout: '\''Codex' 'key_login_timeoutx: '\''Codex'
# AR43 bad_acct_remove 沒白話
k 'bad_acct_remove: '\''這組帳號' 'bad_acct_removex: '\''這組帳號'
# AR44 加帳號錯誤表 key_helper 沒白話
k 'key_helper: '\''這一組 API Key 帳號的席開不了'\'',' 'key_helperx: '\''這一組 API Key 帳號的席開不了'\'','
# AR45 開席 key_helper 沒白話
k 'if (e.code === '\''key_helper'\'') return' 'if (e.code === '\''key_helperx'\'') return'
# AR76 框內又畫用量條(reason: ar_usage_bars_in_box)—— b58db 12-18 接手:12-15 起 arSlot 要用 achPick,achPick 不在 ar 那段測試切片裡,呼叫 arSlot 整支 vm 當掉、沒點名(引擎 NOT-FALLEN mutant_no_build);改成直接塞一條用量條的字,要咬的斷言不變
k '<span class="arst">${esc(st.w)}</span>${relog ?' '<span class="arst">${esc(st.w)}</span><span class="acq"><i>5小時</i><span class="acmb"><u class="on"></u></span><b>40%</b></span>${relog ?'
# AR77 動作沒收進 ⋯(常駐)
k 'const menu = A.menu === key && m.length ?' 'const menu = m.length ?'
# AR78 ⋯ 鈕不出
k '${m.length ? ` data-armenu="${esc(key)}" tabindex="0"' '${false ? ` data-armenu="${esc(key)}" tabindex="0"'
# AR79 ⋯ 點了不開
k 'function arMenuTog(key) { if (!S.ar) return; S.ar.menu = S.ar.menu === key ? '\'''\'' : key; render(); }' 'function arMenuTog(key) { if (!S.ar) return; S.ar.menu = '\'''\''; render(); }'
# AR80 說明常駐(沒收進 ⓘ)
k 'const info = A.info === pv ?' 'const info = true ?'
# AR81 ⓘ 點了不開
k 'S.ar.info = S.ar.info === b.dataset.arinfo ? '\'''\'' : b.dataset.arinfo;' 'S.ar.info = '\'''\'';'
# AR46 狀態:使用中認錯(不看是不是第一個可用)
k 'inUse && inUse.id === a.id ? { w: '\''使用中'\'', dot: '\''hg'\'' }' 'true ? { w: '\''使用中'\'', dot: '\''hg'\'' }'
# AR47 使用中不跳過到上限的
k 'return L.find((a) => a.state === '\''ok'\'' && !a.not_auto) || null;' 'return L[0] || null;'
# AR48 到上限沒寫幾點恢復(001c4 12-15 重錨:5fc2e8915b 改成 · 與跨日 M/D HH:MM)
k 'return { w: '\''到上限'\'' + (r ? '\'' · '\'' + (new Date(r * 1000).toDateString() === new Date(nowS * 1000).toDateString() ? arHm(r) : acMdHm(r * 1000)) + '\'' 恢復'\'' : '\'''\''), dot: '\''hr'\'' };' 'return { w: '\''到上限'\'', dot: '\''hr'\'' };'
# AR49 恢復時間取最早(兩格都滿要等最晚那格)
k 'return t.length ? Math.max(...t) : 0; }' 'return t.length ? Math.min(...t) : 0; }'
# AR50 恢復時間算進沒滿的那格
k 'x.used_pct >= 100 && Number(x.resets_at) > nowS).map(' 'Number(x.resets_at) > nowS).map('
# AR51 只有 1 組也出拖曳把手
k 'const grip = canMove ?' 'const grip = true ?'
# AR52 每組瀏覽器下拉不出
k '${relog ? arBrowserPick(pv, a, nm) : '\'''\''}' '${'\'''\''}'
# AR53 每組瀏覽器沒記
k 'if (v) localStorage.setItem(arBrKey(pv, a.id), v); else localStorage.removeItem(arBrKey(pv, a.id));' 'void 0;'
# AR54 每組瀏覽器沒送後端
k 'if (arHas('\''acct_browser'\'')) { try { await act('\''acct_browser'\'', { id: a.id, browser: v && v !== '\''page'\'' ? v : null }); }' 'if (false) { try { await act('\''acct_browser'\'', { id: a.id, browser: v && v !== '\''page'\'' ? v : null }); }'
# AR55 這個瀏覽器當 id 送後端
k 'browser: v && v !== '\''page'\'' ? v : null }); }' 'browser: v || null }); }'
# AR56 後端記的瀏覽器不讀
k 'return typeof a.browser === '\''string'\'' && L.some((x) => x.id === a.browser) ? a.browser : '\'''\'';' 'return '\'''\'';'
