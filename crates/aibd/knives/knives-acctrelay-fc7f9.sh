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
k '<b class="arnm">${esc(name)}</b>' '<b class="arnm">${name}</b>'
# AR2 帶票重送仍帶 API Key(3e53b M2:Key 只送一次)
k 'fingerAct('\''acct_add'\'', body, undefined, () => { delete body.key; return {}; })' 'fingerAct('\''acct_add'\'', body, undefined, () => ({}))'
# AR3 Key 框送出後沒清
k '    kin.value = '\'''\''; // 框裡不留' '    // 框裡不留'
# AR4 舊 aibd 也去呼叫 acct_list
k 'if (!arHas('\''acct_list'\'')) return;' 'if (false) return;'
# AR5 第 1 組(原本的登入)出刪除鈕
k 'if (!a.first && arHas('\''acct_remove'\'')) m.push(' 'if (arHas('\''acct_remove'\'')) m.push('
# AR6 沒有 acct_remove 也出刪除鈕
k 'if (!a.first && arHas('\''acct_remove'\'')) m.push(' 'if (!a.first) m.push('
# AR7 沒有 acct_order 也出排序鈕
k 'const canMove = arHas('\''acct_order'\'') && L.length > 1;' 'const canMove = L.length > 1;'
# AR8 刪除一按就送
k 'const del = A.del === key ?' 'const del = true ?'
# AR9 全部到上限沒說最快幾點恢復
k 'const full = P && P.all_full ?' 'const full = false ?'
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
k 'const relog = a.method !== '\''api_key'\'' && RELOG_NAME[pv] && arHas('\''provider_relogin'\'');' 'const relog = RELOG_NAME[pv] && arHas('\''provider_relogin'\'');'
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
# AR76 框內又畫用量條
k '<span class="arst">${esc(st.w)}</span>${relog ?' '<span class="arst">${esc(st.w)}</span>${arSlot(a, '\''5h'\'', nowS)}${relog ?'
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
k 'return L.find((a) => a.state === '\''ok'\'') || null;' 'return L[0] || null;'
# AR48 到上限沒寫幾點恢復
k 'return { w: '\''到上限'\'' + (r ? '\'' '\'' + arHm(r) + '\'' 恢復'\'' : '\'''\''), dot: '\''hr'\'' };' 'return { w: '\''到上限'\'', dot: '\''hr'\'' };'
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
k '${relay ? '\'''\'' : pick + `<span class="acbtn">${btn}</span>`}' '${pick + `<span class="acbtn">${btn}</span>`}'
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
k '已執行。${o.why ? esc(o.why) : '\'''\''}' '已執行。'
# LH3 加帳號只加了一半當沒加
k 'if (r && r.__partial) {' 'if (false) {'
# LH4 一半的字變成沒有執行
k ''\''帳號「'\'' + String(C.label || '\'''\'') + '\''」已加入;瀏覽器登入沒開始:'\''' ''\''沒有執行:'\'''
# LH5 login_in_parent 舊字
k 'login_in_parent: '\''預覽版不開瀏覽器登入,請到正式版 AIB 的 AI 登入按重綁'\''' 'login_in_parent: '\''預覽裡的席用母版的登入:請到母版頁按重新登入'\'''
# LH6 不看 version 的 login_allowed
k 'return V && V.login_allowed === false ?' 'return false ?'
# LH7 不照 login_reason 寫
k 'relogWhy(String(V.login_reason || '\''login_in_parent'\''))' 'relogWhy('\''login_in_parent'\'')'
# LH8 標題列重綁不灰
k '(S.relog && !S.relog.done) || no ? '\''disabled'\'' : '\'''\''' '(S.relog && !S.relog.done) ? '\''disabled'\'' : '\'''\'''
# LH9 帳號列重綁不灰
k ''\'' disabled'\'' : (typeof loginNo === '\''function'\'' ? loginNo(pv) : '\'''\'') ? ` disabled title=' ''\'' disabled'\'' : false ? ` disabled title='
# LH10 加帳號 OAuth 不擋
k 'if ((typeof loginNo === '\''function'\'' ? loginNo(pv) : '\'''\'')) { chk.textContent' 'if (false) { chk.textContent'
# LH11 卡片沒有那一行白話
k '${note}${open ? lines + arHtml(k) : `<div class="acsum">${sum}</div>`}</div>`;' '${open ? lines + arHtml(k) : `<div class="acsum">${sum}</div>`}</div>`;'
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
k ': full + rows + save + lr + msg}</div>`;' ': full + rows + save + lr + msg}${fold ? rows : '\'''\''}</div>`;'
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
k '${m.length && typeof chvSpan === '\''function'\'' ? chvSpan(A.menu === key, '\''evchv archv'\'') : '\'''\''}</span>${menu}' '</span>${menu}'
# AR91 收起的列沒包成一行(下拉掉到第二行)
kc '.arrow .arline{flex:1 1 100%;min-width:0;display:flex;flex-wrap:nowrap;' '.arrow .arline{flex:1 1 100%;min-width:0;display:flex;flex-wrap:wrap;'
# AR92 被 … 切掉的字滑過看不到
k '<span class="arline" title="${esc([name, how, st.w, tip].filter(Boolean).join('\'' · '\''))}">' '<span class="arline">'
