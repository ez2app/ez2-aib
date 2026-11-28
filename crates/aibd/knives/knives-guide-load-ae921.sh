#!/usr/bin/env bash
# loadCore 背景載入 guideLoad 不擋第 3 步(ae921 11-28)
set -eu
umask 022
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# GLD1 loadCore 改回 await guideLoad() => loadcore_must_not_await_guide 紅
k 'if (!S.gBusy && (!S.gAt || Date.now() - S.gAt > 8000)) guideLoad().then(() => { if (!S.pair && !S.add) render(); }).catch(() => {});' 'if (!S.gBusy && (!S.gAt || Date.now() - S.gAt > 8000)) await guideLoad();'
# GLD2 loadCore 背景 guideLoad().then 拿掉 !S.add => loadcore_must_not_await_guide 紅
k 'guideLoad().then(() => { if (!S.pair && !S.add) render(); }).catch(() => {});' 'guideLoad().then(() => { if (!S.pair) render(); }).catch(() => {});'
# GLD3 guideLoad 拿掉 S.gBusy 去重 => guideload_inflight_dedup 紅
k 'if (S.gBusy) return S.gBusy;' 'if (false) return S.gBusy;'
