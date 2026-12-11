#!/usr/bin/env bash
# aib-knives: os=any
# GG1–GG2 (12-12, r25 實點 → 5b560):新手引導「開始用 Claude」的終點要指「新增 AI 夥伴」的「開」本身;
# 對話框裡「補登到開席設定」的鈕也是 .afoot .go、排在「開」前面,寫 .go 會先抓到它。
# Each, broken, turns its own test red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# GG1 the end of the route goes back to the first .afoot .go in the dialog (red on guide_go_not_spadd)
k apps/web/dist/ws.js "'.adlg.ap [data-apsub=\"life:0\"]', '.adlg.ap .afoot [data-addgo]'] }," "'.adlg.ap [data-apsub=\"life:0\"]', '.adlg.ap .afoot .go'] },"
# GG2 the add-programs button also carries data-addgo, so the route could land on it (red on guide_go_not_spadd)
k apps/web/dist/ws.js '<button type="button" class="go" data-spadd="1"' '<button type="button" class="go" data-addgo="1" data-spadd="1"'
