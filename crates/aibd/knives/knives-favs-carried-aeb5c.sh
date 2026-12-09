#!/usr/bin/env bash
# aib-knives: os=any
# PC1–PC7 (aeb5c 12-09, 5b560 r8; 9ad07 REVIEW-pr976 L2): a page whose pairing was carried over an aibd update gets
# pair_carried on fav_list / send_history_list; it says 「要重新配對才看得到…都還在」 and opens the 〔重新配對〕 banner
# instead of drawing an empty list (which looks exactly like 「升級後收藏不見」). Other read errors stay quiet. Each,
# broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# PC1 the favourites panel shows the empty list again (red on carried_favs_look_empty)
k apps/web/dist/ws.js "catch (e) { if (ctCarried(e)) CT.favErr = ctCarriedSay(e, '收藏');" 'catch (e) { if (false) CT.favErr = "";'
# PC2 the send history shows 「還沒有送出過」 again (red on carried_history_looks_empty)
k apps/web/dist/ws.js "catch (e) { if (ctCarried(e)) CT.histErr = ctCarriedSay(e, '送出紀錄');" 'catch (e) { if (false) CT.histErr = "";'
# PC3 no 〔重新配對〕 banner (red on carried_no_repair_banner)
k apps/web/dist/ws.js "try { if (typeof errText === 'function') errText(e); } catch (_) {" 'try { } catch (_) {'
# PC4 every read error says 「重新配對」 (red on carried_word_on_other_errors)
k apps/web/dist/ws.js "const ctCarried = (e) => !!e && ['reason', 'code'].some((k) => e[k] === 'pair_carried' ||" "const ctCarried = (e) => !!e && ['reason', 'code'].some((k) => true ||"
# PC5 the pair_carried empty history is cached: after repairing, reopening still shows it until a reload (9ad07 REVIEW-pr983 L1; red on carried_empty_cached)
k apps/web/dist/ws.js '    if (CT.hist && !CT.histErr) return CT.hist;' '    if (CT.hist) return CT.hist;'
# PC6 same for favourites (red on carried_empty_cached)
k apps/web/dist/ws.js '    if (CT.favs && !CT.favErr) return CT.favs;' '    if (CT.favs) return CT.favs;'
# PC7 a good list is read again on every open (red on good_list_read_again)
k apps/web/dist/ws.js '    if (CT.favs && !CT.favErr) return CT.favs;' '    if (CT.favs && false) return CT.favs;'
