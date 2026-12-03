#!/usr/bin/env bash
# fc7f9 結束 AIB 鈕與狀態列(ebab8 12-03 16:20;aibd 08de5 197f9433de act aib_quit):沒有動作不出、先說明再送、送出才畫已結束、錯了照實寫
# k / kc broken turn the_page_is_checked_without_a_browser (ws-static) red.
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.js: $1" >&2; }; }
# AQ1 沒先看說明也送(少一道確認)
k 'if (Q.busy || !Q.ask || hasAct(AQ_ACT) !== true) return; // 沒先看過說明不送' 'if (Q.busy || hasAct(AQ_ACT) !== true) return; // knife'
# AQ2 第一下就直接結束
k "if (x.closest('[data-aqask]')) { const Q = S.aq || (S.aq = {}); if (!Q.busy) { Q.ask = true; Q.err = ''; } render(); return; }" "if (x.closest('[data-aqask]')) { const Q = S.aq || (S.aq = {}); Q.ask = true; await aqGo(); return; }"
# AQ3 aibd 沒有 aib_quit 也畫鈕
k "  function aqHtml() {
    if (hasAct(AQ_ACT) !== true) return '';" "  function aqHtml() {
    if (false) return '';"
# AQ4 被拒也當成已結束
k "try { const r = await act(AQ_ACT, {}); if (r && r.quitting === true) Q.done = true; else Q.err = aqW('odd'); } catch (e) { Q.err = errText(e); }" "try { await act(AQ_ACT, {}); Q.done = true; } catch (e) { Q.done = true; }"
# AQ5 錯誤字不畫
k "const msg = Q.err ? \`<div class=\"aerr\" role=\"alert\">\${esc(aqW('fail') + Q.err)}</div>\` : '';" "const msg = '';"
# AQ6 結束後頁面最上面沒有提示
k '${pvBar()}${aqGone()}${bootBar()}' '${pvBar()}${bootBar()}'
# AQ7 第二下的說明不說會停哪些
k "\${esc(aqW('ask'))}\${n ? esc(aqW('askN', n)) : ''}" "\${n ? '' : ''}"
[ -z "${KNIFE_MISS}" ]
