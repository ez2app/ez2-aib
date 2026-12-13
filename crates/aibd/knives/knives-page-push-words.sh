#!/usr/bin/env bash
# aib-knives: os=any
# PW1-PW4: a computer that cannot push from the page (push_platform: Windows today) says so in the reader's language,
# with no path in it, and takes the button away; a refusal a person can put right leaves the button. All turn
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
k apps/web/dist/ws.js "return PUSH_PLAT[typeof askLang === 'function' ? askLang() : 'zh-TW'] || PUSH_PLAT['zh-TW'];" "return PUSH_PLAT['zh-TW'];"
# PW3 the button stays, to be pressed for nothing (red on push_windows_not_said)
k apps/web/dist/ws.js "rs === 'page_only' || rs === 'push_platform') S.pushOff" "rs === 'page_only') S.pushOff"
# PW4 any refusal takes the button away (red on push_button_gone_for_a_fixable_refusal)
k apps/web/dist/ws.js "rs === 'page_only' || rs === 'push_platform') S.pushOff" "rs === 'page_only' || rs) S.pushOff"
