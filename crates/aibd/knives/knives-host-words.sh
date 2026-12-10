#!/usr/bin/env bash
# aib-knives: os=any
# HW1–HW5: the host card's last line says of the two grey buttons what they say themselves; the
# system window calls a test machine what the page calls it.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
r() { python3 -I scripts/knife.py crates/aibd/src/owner_ok.rs "$2" "$3" --expect-fail "$1" -- cargo test -p aibd --locked --lib "$1"; }
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# HW1 the line says the grey buttons work with a fingerprint (red on ez_foot_says_soon_as_the_buttons)
k "改動網站前要先按指紋。免密登入、清快取即將開放" "免密登入、清快取要按指紋,其他只能查看"
# HW2 the same in English (red on ez_foot_says_soon_as_the_buttons)
k "Passwordless sign-in and Clear cache: Coming soon" "Passwordless sign-in and Clear cache need it too"
# HW3 the window's top line says container again (red on words_not_plain)
r every_wired_operation_has_words '"交一台夥伴用的測試機給 AI 夥伴管"' '"交一台夥伴用的測試容器給 AI 夥伴管"'
# HW4 the window's sentence hides what the partner may do there
r the_window_says_what_is_done_until_when_and_no_object_can_say_it_instead '"把夥伴用的測試機 {at}交給 AI 夥伴管:夥伴能在那台跑任何指令(不是唯讀),' '"把夥伴用的測試機 {at}交給 AI 夥伴管:'
# HW5 a site a sheet made is called a test site (red on site_called_a_test_site)
r every_wired_operation_has_words '"登記開站簽核單建的容器"' '"登記開站時建的測試站"'
