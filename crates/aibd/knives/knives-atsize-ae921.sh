#!/usr/bin/env bash
# aib-knives: os=unix
# 訊息泡泡 @ 與 @all 選單 @ 共用 --lg-sm 且去掉外圓框(ae921 11-28)
set -eu
umask 022
kc() { python3 -I scripts/knife.py apps/web/dist/ws.css "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# AT1 .at 與 .allg 退回寫死 12px + 圓框 => at_size_must_match_lg_sm 紅
kc '.atpop .allg{background:none;border:0;border-radius:0;color:var(--gold2);font-weight:700;font-size:var(--lg-sm);line-height:1}' '.atpop .allg{background:color-mix(in srgb,var(--gold) 22%,transparent);color:var(--gold2);border:1px solid var(--gold2);font-weight:700}'
