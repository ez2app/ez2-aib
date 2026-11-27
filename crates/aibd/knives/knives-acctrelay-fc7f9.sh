#!/usr/bin/env bash
# 多帳號接力頁面(fc7f9 11-27;Andy 23:4x「同一品牌先登入好不同帳號、一個用盡自動接替,支援 OAuth / API Key」;DESIGN-multi-account-plugin-ebab8-1127 r1 + 3e53b PRE-READ):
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
k '<b>${esc(a.label || (a.first ? '\''原本的登入'\'' : a.id))}</b>' '<b>${a.label || (a.first ? '\''原本的登入'\'' : a.id)}</b>'
# AR2 帶票重送仍帶 API Key(3e53b M2:Key 只送一次)
k 'fingerAct('\''acct_add'\'', body, undefined, () => { delete body.key; return {}; })' 'fingerAct('\''acct_add'\'', body, undefined, () => ({}))'
# AR3 Key 框送出後沒清
k '    kin.value = '\'''\''; // 框裡不留' '    // 框裡不留'
# AR4 舊 aibd 也去呼叫 acct_list
k 'if (!arHas('\''acct_list'\'')) return;' 'if (false) return;'
# AR5 第 1 組(原本的登入)出刪除鈕
k 'if (!a.first && arHas('\''acct_remove'\'')) b.push(' 'if (arHas('\''acct_remove'\'')) b.push('
# AR6 沒有 acct_remove 也出刪除鈕
k 'if (!a.first && arHas('\''acct_remove'\'')) b.push(' 'if (!a.first) b.push('
# AR7 沒有 acct_order 也出排序鈕
k 'if (arHas('\''acct_order'\'') && L.length > 1) b.push(' 'if (L.length > 1) b.push('
# AR8 刪除一按就送
k 'b.push(A.del === key ?' 'b.push(true ?'
# AR9 全部到上限沒說最快幾點恢復
k 'const full = P && P.all_full ?' 'const full = false ?'
# AR10 沒提醒服務條款
k '<div class="arnote">請確認 ${esc(nm)} 的服務條款是否允許多帳號;AIB 不替你判斷</div>' ''
# AR11 存了順序草稿沒清
k 'if (type === '\''acct_order'\'') delete S.ar.ord[pv];' ''
# AR12 順序被別人改過仍留舊草稿
k 'if ((e && ((e.body && e.body.reason) || e.reason)) === '\''order_changed'\'') delete S.ar.ord[pv];' ''
# AR13 排回原順序仍顯示存順序
k 'if (ids.join('\''\n'\'') === base.join('\''\n'\'')) delete S.ar.ord[pv]; else' 'if (false) delete S.ar.ord[pv]; else'
# AR14 OAuth 加帳號沒走重綁那條
k 'const r = await fingerAct(C ? C.type : '\''provider_relogin'\'', C ? C.body : { provider: pv }, ' 'const r = await fingerAct('\''provider_relogin'\'', { provider: pv }, '
# AR15 重綁某一組沒帶 account_id
k 'body: { provider: k.pv, account_id: a.id }, label:' 'body: { provider: k.pv }, label:'
# AR16 Key 形狀沒先驗
k 'if (!/^\S{20,300}$/.test(key))' 'if (false)'
# AR17 名稱空白也能加
k '    if (!label) { chk.textContent =' '    if (false) { chk.textContent ='
# AR18 驗證卡沒寫 Key 末 4 碼
k ''\''加入 '\'' + nm + '\'' API Key(…'\'' + l4 + '\'')'\''' ''\''加入 '\'' + nm + '\'' API Key'\'''
# AR19 拖到別家也能放
k 'if (f && t && f.pv === t.pv) e.preventDefault();' 'if (f && t) e.preventDefault();'
# AR20 API Key 那組也出重綁
k 'if (a.method !== '\''api_key'\'' && RELOG_NAME[pv] && arHas('\''provider_relogin'\'')) b.push(' 'if (RELOG_NAME[pv] && arHas('\''provider_relogin'\'')) b.push('
# AR21 有席在用沒說白話
k '  const AR_ERR = { in_use:' '  const AR_ERR = { in_usex:'
# AR23 接替紀錄的名稱當 HTML
k '換到「${esc(P.last_relay.to_label || '\'''\'')}」' '換到「${P.last_relay.to_label || '\'''\''}」'
# AR24 送完 arPend 沒清
k '    finally { delete body.key; S.arPend = null; S.ar.busy = false;' '    finally { delete body.key; S.ar.busy = false;'
# AR22 帳號列不能拖
kc '.arrow[draggable="true"]{cursor:grab}' '.arrow{cursor:grab}'
# AR25 不支援的家也出加帳號
k 'arHas('\''acct_add'\'') && (!P || P.supported !== false) ?' 'arHas('\''acct_add'\'') ?'
# AR26 守門設定不同沒說
k 'a.guard === '\''differs'\'' ? '\'' · 主設定改過' 'a.guard === '\''x'\'' ? '\'' · 主設定改過'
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
# AR32 驗證過期沒白話(刪除 / 改順序也會碰到,用中性字)
k 'ticket: '\''這次驗證過期或用過了,再按一次'\'',' 'ticketx: '\''這次驗證過期或用過了,再按一次'\'','
# AR33 重綁鈕看錯 act
k 'RELOG_NAME[pv] && arHas('\''provider_relogin'\'')) b.push(' 'RELOG_NAME[pv] && arHas('\''acct_add'\'')) b.push('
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
k 'key_helper: '\''這一組 API Key 帳號的席開不了'\'' };' 'key_helperx: '\''這一組 API Key 帳號的席開不了'\'' };'
# AR45 開席 key_helper 沒白話
k 'if (e.code === '\''key_helper'\'') return' 'if (e.code === '\''key_helperx'\'') return'
