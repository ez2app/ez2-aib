#!/usr/bin/env bash
# aib-knives: os=unix
# fc7f9 新版提示與升級視窗(Andy 11-30;08de5 r3):呼吸光圈 + 標記 + 卡;比對、步驟、備份、指紋確認;不放指令
# k / kc broken turn the_page_is_checked_without_a_browser (ws-static) red.
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.js: $1" >&2; }; }
kc() { python3 -I scripts/knife.py apps/web/dist/ws.css "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.css: $1" >&2; }; }
# UP1 沒有新版也出提示
k 'if (!i || i.disabled || i.newer !== true ||' 'if (!i ||'
# UP2 任何網址都給連
k "url: typeof i.url === 'string' && UPD_URL.test(i.url) ? i.url : ''" "url: String(i.url || '')"
# UP3 版本說明當 HTML 畫
k '<pre>${esc(updPlain(v.notes))}</pre>' '<pre>${updPlain(v.notes)}</pre>'
# UP4 舊 aibd 也出確認鈕
k 'const has = hasAct('\''update_apply'\'') === true,' 'const has = true,'
# UP5 備份預設不勾
k 'S.upd.dlg = { backup: true,' 'S.upd.dlg = { backup: false,'
# UP6 升級不經本人
k "await fingerAct('update_apply'," "await act('update_apply',"
# UP7 沒寫還沒有程式簽章
k '<div class="uver">${esc(updW('\''verify'\''))} · ${esc(updW('\''noPw'\''))}</div>' ''
# UP8 重啟中連不上就停了
k '/* 重啟中連不上是預期的,繼續問 */' 'D.busy = false; return;'
# UP9 每次心跳都問
k 'if (S.upd.at && Date.now() - S.upd.at < UPD_EVERY) return;' ''
# UP10 開著升級視窗還播打字
k '!(S.upd && S.upd.dlg) && !(document.querySelector' '!(document.querySelector'
# UP11 減少動態還在呼吸
kc '.brandt.big.hasnew .btype{animation:none;' '.brandt.big.hasnew .btype{'
# UP12 按升級沒反應
k "if (x.closest('[data-updopen]')) { updOpen(); return true; }" ''

# UP13 看不見的控制字照畫
k '<pre>${esc(updPlain(v.notes))}</pre>' '<pre>${esc(String(v.notes))}</pre>'
# UP14 不認得的步驟代號也畫
k '.filter((id) => UPD_PLAN.includes(id)).map(' '.map('
# UP15 版本由頁面送(3e53b M1)
k 'await fingerAct('\''update_apply'\'', { backup: D.backup === true });' 'await fingerAct('\''update_apply'\'', { version: '\''x'\'', backup: D.backup === true });'
# UP16 沒有本人確認方式也出鈕
k 'way = has ? updWay(D.own) : '\'''\'', can = has && !!way,' 'way = has ? updWay(D.own) : '\'''\'', can = has,'
# UP17 Windows 的鈕字還寫指紋
k 'd.method === '\''windows_hello'\'' ? '\''goHello'\''' 'd.method === '\''windows_hello'\'' ? '\''goTouch'\'''
# UP18 呼吸不停在暗處(亮完掉回)
kc '@keyframes brbreath{0%,85.714%,100%{' '@keyframes brbreath{0%,100%{'
# UP19 Esc 關不掉
k 'e.key === '\''Escape'\'' && S.upd' 'e.key === '\''Esc'\'' && S.upd'
# UP20 說明沒標沒簽章
k '${L.some((v) => v.signed !== true) ? `' '${false ? `'
# UP21 有簽章的說明也標沒簽章
k 'L.some((v) => v.signed !== true)' 'true'
# UP22 看過還在亮
k 'updSeen(n) ? '\'' updseen'\'' : '\'''\''' ''\'''\'''
# UP23 每次停上去都再告訴 aibd
k 'if (!n || updSeen(n)) return;' 'if (!n) return;'
# UP24 更新的版本號也當看過
k '(S.upd.seenVer === n.latest ||' '(!!S.upd.seenVer ||'
# UP25 開升級視窗不算看過
k 'updMarkSeen(); S.upd.dlg = {' 'S.upd.dlg = {'
# UP26 紅點不呼吸
kc 'animation:brdot 4.2s ease-in-out infinite}' '}'
# UP27 看過紅點還在
kc '.brandt.hasnew.updseen .bnew{display:none}' '.brandt.hasnew.updseen .bnew{opacity:1}'
# UP28 不理 aibd 記得的看過
k 'S.upd.info.seen === true &&' 'false &&'
# UP29 停上去就當看過
k 'document.addEventListener('\''click'\'', (e) => { if (typeof updOnBrand' '['\''pointerover'\'', '\''click'\''].forEach((t) => document.addEventListener(t, (e) => { if (typeof updOnBrand === '\''function'\'') updOnBrand(e); })); document.addEventListener('\''x'\'', (e) => { if (typeof updOnBrand'
# UP30 重畫後開著的卡消失
k '${updHold() ? '\'' hold'\'' : '\'''\''}' ''
# UP31 移開了卡還不收
k 'h.classList.remove('\''hold'\'');' ';'
# UP32 hold 的卡不顯示
kc '.brandt.hasnew.hold .ucard,' ''
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-updnotice-fc7f9: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-updnotice-fc7f9: 全咬"
