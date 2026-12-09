#!/usr/bin/env bash
# aib-knives: os=unix
# 拖曳把手 2x3 點陣純 CSS 化(ae921 11-28)
set -eu
umask 022
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# DRG1 ws.js 塞回 ⋮⋮ 字元 => drag_dots_must_not_use_char 紅
k '<span class="evdrag argrip" aria-hidden="true"></span>' '<span class="evdrag argrip" aria-hidden="true">⋮⋮</span>'
