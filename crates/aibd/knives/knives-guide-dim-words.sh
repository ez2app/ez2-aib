#!/usr/bin/env bash
# aib-knives: os=any
# GD1–GD3 (12-12, Andy Windows 實測 → 5b560):新手期鎖住的格,那行字說「先跟聊天陪伴說一句話,就會全部打開」,四語各一句。
# Each, broken, turns its own test red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# GD1 the old words come back (red on guide_dim_marks)
k apps/web/dist/ws.js "dim: '先跟聊天陪伴說一句話，就會全部打開'" "dim: '完成「開始使用 AIB」後開放'"
# GD2 Japanese goes back to its old line, which never says how to open (red on guide_dim_says_how_to_open)
k apps/web/dist/ws.js "dim: 'まず「聊天陪伴」(おしゃべり相手)にひとこと話しかけると、すべて開きます'" "dim: '「AIB をはじめる」が終わると使えます'"
# GD3 Korean goes back to its old line, which never says how to open (red on guide_dim_says_how_to_open)
k apps/web/dist/ws.js "dim: '먼저 「聊天陪伴」(대화 친구)에게 한마디 하면 모두 열립니다'" "dim: '「AIB 시작하기」를 마치면 열립니다'"
