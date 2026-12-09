#!/usr/bin/env bash
# aib-knives: os=unix
# 打字卡(39ac5 12-07,9ad07 急件;Andy「整個打字輸入框一直很卡」):#inp 每鍵只記草稿與過濾 @ 清單,
# 「會送給」那行與送出鈕停打 150ms 才算,內容沒變不換 #tol。
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs, tol_*) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# K1 每鍵又直接算「會送給」
k \ \ \ \ if\ \(S.mode\ ===\ \'shared\'\ \|\|\ S.mode\ ===\ \'node\'\)\ refreshSoon\(S.mode\)\; \ \ \ \ if\ \(S.mode\ ===\ \'shared\'\ \|\|\ S.mode\ ===\ \'node\'\)\ refreshTo\(S.mode\)\;
# K2 沒等停打就算
k clearTimeout\(TOL.t\)\;\ TOL.t\ =\ setTimeout\( refreshTo\(kind\)\;\ TOL.t\ =\ setTimeout\(
# K3 內容沒變也換 #tol
k if\ \(o.outerHTML\ !==\ h\)\ o.outerHTML\ =\ h\; o.outerHTML\ =\ h\;
# K4 換了對話還照算
k if\ \(S.mode\ ===\ kind\)\ refreshTo\(kind\)\; refreshTo\(kind\)\;
# K5 按鍵送出看舊的送出鈕(aeb5c REVIEW-idle-cpu-4a2178deae L1)
k const\ go\ =\ \(\)\ =\>\ \{\ if\ \(TOL.t\ \&\&\ \(S.mode\ ===\ \'shared\'\ \|\|\ S.mode\ ===\ \'node\'\)\)\ \{\ clearTimeout\(TOL.t\)\;\ TOL.t\ =\ 0\;\ refreshTo\(S.mode\)\;\ \}\ const\ b const\ go\ =\ \(\)\ =\>\ \{\ const\ b
# K6 計時器跑完不歸零(之後每次按鍵送出都多算一次)
k TOL.t\ =\ setTimeout\(\(\)\ =\>\ \{\ TOL.t\ =\ 0\;\ if TOL.t\ =\ setTimeout\(\(\)\ =\>\ \{\ if
