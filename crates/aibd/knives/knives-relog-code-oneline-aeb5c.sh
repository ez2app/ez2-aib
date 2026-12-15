#!/usr/bin/env bash
# aib-knives: os=any
# RC1–RC6 (aeb5c 12-09, 5b560 r8; 001c4 screenshot codex-list-light): at 1280 the AI login column is about 300px, the
# device code at 76px broke into 「ABC / D-1 / 234」 and every provider name was cut to 「C…」. The code inside a card is
# one line sized by the column; narrow cards write the name in full and move the browser menu to a second row.
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# RC1 the code may wrap again (red on relog_code_wraps_in_card)
k apps/web/dist/ws.css '.acrl .rlcode{white-space:nowrap;word-break:normal;' '.acrl .rlcode{white-space:normal;word-break:break-all;'
# RC2 the code goes back to the viewport-sized 44–76px (red on relog_code_font_not_by_width)
k apps/web/dist/ws.css 'font-size:clamp(14px,calc((min(100cqi,620px) - 48px) / 8.2),64px)' 'font-size:clamp(44px,12vw,76px)'
# RC3 the narrow-card rule loses to the base .acc .ach columns (the name is 「C…」 again; red on acc_name_cut_narrow)
k apps/web/dist/ws.css '@container (max-width: 360px){.acc div.ach{' '@container (max-width: 360px){.acc .ach{'
# RC4 the card is no container, so the narrow rule never applies (red on acc_name_cut_narrow)
k apps/web/dist/ws.css '.acc{container-type:inline-size}' '.acc{}'
# RC5 the name keeps its ellipsis in a narrow card (red on acc_name_cut_narrow)
k apps/web/dist/ws.css '.acc div.ach b,.acc div.ach .achn{overflow:visible;text-overflow:clip}' '.acc div.ach b,.acc div.ach .achn{overflow:hidden;text-overflow:ellipsis}'
# RC6 no fallback before the cqi size: a browser without container units drops the clamp and the code is 76px again (001c4 REVIEW-pr985 N1; red on relog_code_no_old_browser_floor)
k apps/web/dist/ws.css 'letter-spacing:.06em;font-size:26px;font-size:clamp(' 'letter-spacing:.06em;font-size:clamp('
echo "knives-relog-code-oneline: 全咬"
