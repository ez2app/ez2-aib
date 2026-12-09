#!/usr/bin/env bash
# aib-knives: os=unix
# loadCore 背景載入 guideLoad 不擋第 3 步(ae921 11-28)
set -eu
umask 022
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# GLD1 loadCore 改回 await guideLoad() => loadcore_must_not_await_guide 紅
k "if (!S.gInit || prevN !== nextN) { S.gInit = true; guideLoad(true).then(() => renderSoft()).catch(() => {}); }" "if (!S.gInit || prevN !== nextN) { S.gInit = true; await guideLoad(); }"
# GLD2 loadCore 背景 guideLoad().then 不走 renderSoft => loadcore_must_not_await_guide 紅
k "guideLoad(true).then(() => renderSoft()).catch(() => {}); } // 開頁" "guideLoad(true).then(() => render()).catch(() => {}); } // 開頁"
# GLD3 guideLoad 拿掉 S.gBusy 去重 => guideload_inflight_dedup 紅
k 'if (S.gBusy) return fresh === true' 'if (false) return fresh === true'
# GLD4 guideCur 跳過 checking / unsure 挑後面步驟 => guide_checking_must_not_skip 紅
k "const s = gSteps(P, id).find((x) => { const st = gState(x); return st !== 'ok' && st !== 'later'; });" "const s = gSteps(P, id).find((x) => gState(x) === 'bad');"
# GLD5 renderSoft 在 S.add 開著時仍叫 render() => rendersoft_must_skip_when_add_open 紅
k "if (S.pair || S.add || (S.upd && S.upd.dlg) || (typeof document !== 'undefined' && document.querySelector && document.querySelector('dialog[open]'))) {" "if (S.pair) {"
# GLD6 act() 輪詢類也觸發 guideLoad() => act_must_not_trigger_guide_on_poll 紅
k "if (GUIDE_ACTS.has(type) && S.gInit && typeof guideLoad === 'function')" "if (type !== 'guide_done' && S.gInit && typeof guideLoad === 'function')"
