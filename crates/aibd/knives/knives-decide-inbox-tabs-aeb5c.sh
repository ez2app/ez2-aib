#!/usr/bin/env bash
# aib-knives: os=any
# TB1–TB12 (aeb5c 12-09, r9-1; 5b560 MOCK-decide-tab + MOCK-cmdbar, Andy 截圖 md_3e2679d2963006a2): the seat window's button row has
# 「等你決定 (n)」 and 「待審訊息 (n)」 (was 「讀信」); a tab opens its list floating above (or below when there is no room), closed by
# clicking it again, clicking outside or Esc; 0 is grey, a change flashes once (not while the page is still loading); when the stack
# of cards above the input does not fit it folds into the tab instead of being squeezed over the toolbar.
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# TB1 a 0 count looks like any other (red on tab_zero_hidden_or_not_gray)
k apps/web/dist/ws.js "class=\"bt tab t\${k} \${n ? 'has' : 'zero'}" "class=\"bt tab t\${k} \${n ? 'has' : 'has'}"
# TB2 the count flashes while the page is still loading (red on tab_flash_on_load)
k apps/web/dist/ws.js 'o.at = Date.now() - o.t0 < TAB_QUIET ? 0 : Date.now();' 'o.at = Date.now();'
# TB3 a change never flashes (red on tab_no_flash_on_change)
k apps/web/dist/ws.js "    if (o.n !== n) { o.n = n; o.at" "    if (false) { o.n = n; o.at"
# TB4 the flash never ends (red on tab_flash_never_ends)
k apps/web/dist/ws.js 'return o.at && Date.now() - o.at < TAB_FL ?' 'return o.at && Date.now() - o.at < 1e12 ?'
# TB5 「等你決定」 opens an empty list (red on need_tab_list_empty)
k apps/web/dist/ws.js "<div class=\"tpb\">\${n ? L.map((c) =>" "<div class=\"tpb\">\${false ? L.map((c) =>"
# TB6 「待審訊息」 opens without the mail (red on inbox_tab_list_empty)
k apps/web/dist/ws.js ": n ? L.map(cinbRowH).join('') + '<button" ": false ? L.map(cinbRowH).join('') + '<button"
# TB7 the list always opens above, off the top on a short window (red on tab_pop_off_top)
k apps/web/dist/ws.js 'top = up >= TAB_POP_MIN || up >= dn;' 'top = true;'
# TB8 clicking the tab again does not close it (red on tab_click_not_wired)
k apps/web/dist/ws.js 'S.tabPop = S.tabPop === k ? null : k; return render();' 'S.tabPop = k; return render();'
# TB9 clicking outside leaves it open (red on tab_outside_not_closing)
k apps/web/dist/ws.js "    if (S.tabPop && !x.closest('.tabpop')) { S.tabPop = null; render(); }" "    if (S.tabPop && false) { S.tabPop = null; render(); }"
# TB10 Esc only works while the focus is inside #app (red on tab_esc_not_on_document)
k apps/web/dist/ws.js "if (t) t.focus(); }, true); // capture" "if (t) t.focus(); }, false); // capture"
# TB11 a folded stack is drawn anyway, squeezed over the toolbar (red on needs_fold_ignored)
k apps/web/dist/ws.js '    if (!L.length || S.needsFold) return msg ?' '    if (!L.length) return msg ?'
# TB12 a lone card is squeezed into whatever is left instead of folding (red on needs_squeezed_not_folded)
k apps/web/dist/ws.js 'if (h < NEED_FOLD_MIN) return needsFoldNow(back);' 'if (h < -1e9) return needsFoldNow(back);'
echo "knives-decide-inbox-tabs: 全咬"
