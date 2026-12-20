#!/usr/bin/env bash
# aib-knives: os=unix
# 多帳號接力頁面(fc7f9 11-27;Andy 23:4x「同一品牌先登入好不同帳號、一個用盡自動接替,支援 OAuth / API Key」;DESIGN-multi-account-plugin-ebab8-1127 r1 + 3e53b PRE-READ):
# 第 1 份(11-29 #905:一檔超過 crate knives 的時限,依序切開;刀的內容與順序不變)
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

# AR1 帳號名稱當 HTML 畫
k '<b class="arnm" title="${esc(name)}">${esc(name)}</b>' '<b class="arnm" title="${esc(name)}">${name}</b>'
# AR2 帶票重送仍帶 API Key(3e53b M2:Key 只送一次)
k 'fingerAct('\''acct_add'\'', body, undefined, () => { delete body.key; return {}; })' 'fingerAct('\''acct_add'\'', body, undefined, () => ({}))'
# AR3 Key 框送出後沒清
k '    kin.value = '\'''\''; // 框裡不留' '    // 框裡不留'
# AR4 舊 aibd 也去呼叫 acct_list
k 'if (!arHas('\''acct_list'\'')) return;' 'if (false) return;'
# AR5 第 1 組(原本的登入)出刪除鈕(001c4 12-15 重錨:18949e63e0 把刪除鈕從 ⌄ 選單搬到常開的那一行)
k '${!a.first && arHas('\''acct_remove'\'') ? ' '${arHas('\''acct_remove'\'') ? '
# AR6 沒有 acct_remove 也出刪除鈕(001c4 12-15 重錨,同 AR5)
k '${!a.first && arHas('\''acct_remove'\'') ? ' '${!a.first ? '
# AR7 沒有 acct_order 也出排序鈕
k 'const canMove = arHas('\''acct_order'\'') && L.length > 1;' 'const canMove = L.length > 1;'
# AR8 刪除一按就送
k 'const del = A.del === key ?' 'const del = true ?'
# AR9 全部到上限沒說最快幾點恢復(001c4 12-15 重錨:c88de4d8ce 在前面加了 all_disabled 分支;只拿掉 all_full 這一支)
k ': P && P.all_full ? `<div class="arfull">全部帳號都到上限' ': false ? `<div class="arfull">全部帳號都到上限'
# AR10 沒提醒服務條款
k '請確認 ${esc(nm)} 的服務條款是否允許多帳號;AIB 不替你判斷。' ''
# AR11 存了順序草稿沒清
k 'if (type === '\''acct_order'\'') delete S.ar.ord[pv];' ''
# AR12 順序被別人改過仍留舊草稿
k 'if ((e && ((e.body && e.body.reason) || e.reason)) === '\''order_changed'\'') delete S.ar.ord[pv];' ''
# AR13 排回原順序仍顯示存順序
k 'if (ids.join('\''\n'\'') === base.join('\''\n'\'')) delete S.ar.ord[pv]; else' 'if (false) delete S.ar.ord[pv]; else'
# AR14 OAuth 加帳號沒走重綁那條
k 'const r = await fingerAct(C ? C.type : '\''provider_relogin'\'', C ? C.body : { provider: pv }, ' 'const r = await fingerAct('\''provider_relogin'\'', { provider: pv }, '
# AR15 重綁某一組沒帶 account_id
k 'body: { provider: arPv(k.pv), account_id: a.id }, label:' 'body: { provider: arPv(k.pv) }, label:'
# AR16 Key 形狀沒先驗
k 'if (!/^\S{20,300}$/.test(key))' 'if (false)'
# AR17 名稱空白也能加
k '    if (!label) { chk.textContent =' '    if (false) { chk.textContent ='
# AR18 驗證卡沒寫 Key 末 4 碼
k ''\''加入 '\'' + nm + '\'' API Key(…'\'' + l4 + '\'')'\''' ''\''加入 '\'' + nm + '\'' API Key'\'''
# AR19 拖到別家也能放
k 'if (f && t && f.pv === t.pv) e.preventDefault();' 'if (f && t) e.preventDefault();'
# AR20 API Key 那組也出重綁
k 'const relog = a.method !== '\''api_key'\'' && RELOG_NAME[pv] && arHas('\''provider_relogin'\'');' 'const relog = RELOG_NAME[pv] && arHas('\''provider_relogin'\'');'
# AR21 有席在用沒說白話
k '  const AR_ERR = { in_use:' '  const AR_ERR = { in_usex:'
# AR23 接替紀錄的名稱當 HTML
# (r42 b58db 12-17:「換到」那一段改走 arLb 讀 to_label_kind,錨點跟著;咬的還是名稱當 HTML)
k '換到「${esc(arLb({ label: P.last_relay.to_label, label_kind: P.last_relay.to_label_kind }) || '\'''\'')}」' '換到「${arLb({ label: P.last_relay.to_label, label_kind: P.last_relay.to_label_kind }) || '\'''\''}」'
# AR24 送完 arPend 沒清
k '    finally { delete body.key; S.arPend = null; S.ar.busy = false;' '    finally { delete body.key; S.ar.busy = false;'
# AR22 帳號列不能拖
kc '.arrow[draggable="true"]{cursor:grab}' '.arrow{cursor:grab}'
# AR25 不支援的家也出加帳號
k 'arHas('\''acct_add'\'') && (!P || P.supported !== false) ?' 'arHas('\''acct_add'\'') ?'
# AR26 守門設定不同沒說
k 'a.guard === '\''differs'\'' ? '\''主設定改過' 'a.guard === '\''x'\'' ? '\''主設定改過'
# AR27 每家上限沒白話
k 'too_many: '\''每家最多 8 組帳號'\'',' 'too_manyx: '\''每家最多 8 組帳號'\'','
# AR28 加帳號的 url 稍後才有就失敗
k 'for (let i = 0; !url && r && r.login_id && C && i < 20; i++)' 'for (let i = 0; false; i++)'
# AR29 選 OAuth 時 Key 欄還看得到(label 的 flex 蓋過 hidden)
kc '.skform label[hidden]{display:none}' '.skform label[hidden]{}'
# AR30 接替時間當字串解析(後端送秒數 ⇒ NaN:NaN)
k 'typeof P.last_relay.at === '\''number'\'' ? P.last_relay.at : Date.parse' 'false ? P.last_relay.at : Date.parse'
# AR31 接替時間解析不出仍畫
k 'const lr = Number.isFinite(lrAt) && lrAt > 0 ?' 'const lr = P && P.last_relay ?'
