#!/usr/bin/env bash
# aib-knives: os=unix
# 多帳號接力頁面(fc7f9 11-27;Andy 23:4x「同一品牌先登入好不同帳號、一個用盡自動接替,支援 OAuth / API Key」;DESIGN-multi-account-plugin-ebab8-1127 r1 + 3e53b PRE-READ):
# 第 3 份(11-29 #905:一檔超過 crate knives 的時限,依序切開;刀的內容與順序不變)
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

# AR57 後端記的瀏覽器不在表上也用
k '&& L.some((x) => x.id === a.browser) ? a.browser : '\'''\'';' '? a.browser : '\'''\'';'
# AR58 重綁不用這組的瀏覽器
k 'label: a.label || a.id, browser: arBrowserNow(k.pv, a) }; if (S.ar) S.ar.menu = '\'''\'';' 'label: a.label || a.id }; if (S.ar) S.ar.menu = '\'''\'';'
# AR59 relogin 不看這組的瀏覽器
k 'const brw = C && C.browser ? C.browser : rlBrowserNow(pv);' 'const brw = rlBrowserNow(pv);'
# AR60 加帳號選的瀏覽器沒用
k 'label, browser: bv || rlBrowserNow(pv), keepBrowser: bv };' 'label, browser: rlBrowserNow(pv), keepBrowser: bv };'
# AR61 加帳號選的瀏覽器沒送後端
k 'if (bv && bv !== '\''page'\'' && arHas('\''acct_browser'\'')) body.browser = bv;' 'if (false) body.browser = bv;'
# AR62 加帳號送瀏覽器給舊後端
k 'if (bv && bv !== '\''page'\'' && arHas('\''acct_browser'\'')) body.browser = bv;' 'if (bv && bv !== '\''page'\'') body.browser = bv;'
# AR63 改名沒改也送
k 'if (label === String(a.label || '\'''\'')) { S.ar.ren = '\'''\'';' 'if (false) { S.ar.ren = '\'''\'';'
# AR64 改名空白也送
k 'if (!label) { S.ar.msg[pv] = '\''名稱要寫(只給你自己看)'\''; return render(); }' ''
# AR65 改名沒去多餘空白
k 'const label = String(raw || '\'''\'').replace(/\s+/g, '\'' '\'').trim();' 'const label = String(raw || '\'''\'');'
# AR66 沒有 acct_label 也出改名
k 'if (arHas('\''acct_label'\'')) m.push(' 'if (true) m.push('
# AR67 改名框把名稱當 HTML
k 'value="${esc(typeof A.renV === '\''string'\'' ? A.renV : a.label || '\'''\'')}">' 'value="${typeof A.renV === '\''string'\'' ? A.renV : a.label || '\'''\''}">'
# AR68 刪除確認沒寫哪一組
k '確定刪除「${esc(name)}」?' '確定刪除?'
# AR69 守門警告沒顯示
k '${guard ? `<div class="arsub arwarn">⚠️ ${esc(guard)}</div>` : '\'''\''}' '${'\'''\''}'
# AR70 有帳號接力時標題列仍有瀏覽器與重綁
k '<span class="acs">${esc(relay ? achRelayWord(k) : st)}</span>${pick}<span class="acbtn">${btn}</span></div>' '<span class="acs">${esc(relay ? achRelayWord(k) : st)}</span></div>'
# AR71 帳號接力開關看錯(外掛關也當開)
k 'S.ar && S.ar.d && S.ar.d.plugin_on && arAccts(pv).L.length);' 'S.ar && S.ar.d && arAccts(pv).L.length);'
# AR72 舊後端也當有帳號接力
k 'const arOn = (pv) => !!(arHas('\''acct_list'\'') &&' 'const arOn = (pv) => !!(true &&'
# AR73 把手不是點陣
k '<span class="evdrag argrip" aria-hidden="true"></span>' '<span class="argrip" aria-hidden="true">⋮⋮</span>'
# AR74 改名後端說沒變仍說已改
k 'S.ar.msg[pv] = r && r.nothing === true ? '\''名稱沒變,沒有存'\'' :' 'S.ar.msg[pv] = false ? '\''名稱沒變,沒有存'\'' :'
# AR75 改名不合沒白話
k 'bad_acct_label: '\''名稱不能用' 'bad_acct_labelx: '\''名稱不能用'
# AR82 改名框打的字沒記
k 'if (e.target.dataset && e.target.dataset.arrenv && S.ar) { S.ar.renV = e.target.value; return; }' ''
# AR83 改名框重畫用舊名蓋回
k 'typeof A.renV === '\''string'\'' ? A.renV : a.label || '\'''\''' 'a.label || '\'''\'''
# AR84 改名框重畫掉焦點
k 'if (arf) { const ri = document.querySelector('\''[data-arrenv]'\'');' 'if (false) { const ri = document.querySelector('\''[data-arrenv]'\'');'
# AR85 改名存完沒清打的字
k 'S.ar.ren = '\'''\''; S.ar.renV = null;' 'S.ar.ren = '\'''\'';'
# AR86 刪帳號卡沒寫代號
k '[['\''代號'\'', String(b.id || '\'''\''), true], ['\'''\'', '\''這組的登入'\''' '[['\'''\'', '\''這組的登入'\'''
# LH1 409 + done:true 當失敗(卡寫什麼都沒改)
k 'if (e && e.body && e.body.done === true) {' 'if (false) {'
# LH2 綠卡不寫後半原因
k '${esc(o.did || '\''已執行。'\'')}${o.why ? esc(o.why) : '\'''\''}' '${esc(o.did || '\''已執行。'\'')}'
# LH3 加帳號只加了一半當沒加
k 'if (r && r.__partial) {' 'if (false) {'
# LH4 一半的字變成沒有執行
k ''\''帳號「'\'' + String(C.label || '\'''\'') + '\''」已加入;瀏覽器登入沒開始:'\''' ''\''沒有執行:'\'''
# LH5 login_in_parent 舊字
k 'login_in_parent: '\''預覽版不開瀏覽器登入,請到正式版 AIB 的 AI 登入按重綁'\''' 'login_in_parent: '\''預覽裡的席用母版的登入:請到母版頁按重新登入'\'''
# LH6 不看 version 的 login_allowed
k 'return V && V.login_allowed === false ?' 'return false ?'
