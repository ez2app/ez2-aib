#!/usr/bin/env bash
# aib-knives: os=unix
# 收合鈕 .evfold 共用 inline SVG 折角箭頭 + 收合語意文字箭頭=0(ae921 11-28)
set -eu
umask 022
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# EVF1 evFoldBtn 改回文字箭頭 ▾/▴ => evfold_no_text_arrows 紅
k 'const evFoldBtn = (attr, id, fold, cls = '\''evfold'\'') => `<button type="button" class="${cls}" ${attr}="${esc(id)}" aria-expanded="${!fold}" aria-label="${fold ? '\''展開'\'' : '\''收合'\''}" title="${fold ? '\''展開'\'' : '\''收合'\''}">${CHV_SVG}</button>`;' 'const evFoldBtn = (attr, id, fold, cls = '\''evcb'\'') => `<button type="button" class="${cls}" ${attr}="${esc(id)}">${fold ? '\''▾'\'' : '\''▴'\''}</button>`;'
