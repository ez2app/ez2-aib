#!/usr/bin/env bash
# aib-knives: os=any
# PW1-PW6: a computer that cannot push, or open a pull request, from the page (Windows today) says so in the reader's
# language, with no path in it, and takes the button away; a refusal a person can put right leaves the button, and a
# missing token still shows the token card. All turn
# the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# PW1 aibd's own English line is shown instead (red on push_windows_not_said)
k apps/web/dist/ws.js "    get push_platform() {" "    get push_platform_off() {"
# PW2 every reader gets Chinese (red on push_windows_not_said en)
k apps/web/dist/ws.js "(T) => T[typeof askLang === 'function' ? askLang() : 'zh-TW'] || T['zh-TW'];" "(T) => T['zh-TW'];"
# PW3 the button stays, to be pressed for nothing (red on push_windows_not_said)
k apps/web/dist/ws.js "rs === 'page_only' || rs === 'push_platform') S.pushOff" "rs === 'page_only') S.pushOff"
# PW4 any refusal takes the button away (red on push_button_gone_for_a_fixable_refusal)
k apps/web/dist/ws.js "rs === 'page_only' || rs === 'push_platform') S.pushOff" "rs === 'page_only' || rs) S.pushOff"
# PW5 a computer that cannot open one is said to want a token (red on pr_windows_told_to_get_a_token)
k apps/web/dist/ws.js "get pr_open_unavailable() { return platSay(PR_PLAT); }" "pr_open_unavailable: '這台還沒有開 PR 的權杖'"
# PW6 a missing token is said to be a computer that cannot (red on pr_token_card_gone)
k apps/web/dist/ws.js "if (rs === 'pr_open_unavailable' && slug) S.ghTok" "if (rs === 'pr_open_unavailable' && false) S.ghTok"
