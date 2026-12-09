#!/usr/bin/env bash
# aib-knives: os=unix
# 合併「再試一次還原(N 項)」(fc7f9 11-26,ebab8 02:4x 定案;c2f0b 條件:每次新本人驗證、只在回應 retry > 0 且 can_undo 才出鈕;6770f 3e535ac478)。
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs, 6770f merge block) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# UR1 (retry 0 也出鈕)
k 'b.state === '\''partial_undo'\'' && rn ? (MG_RETRY' 'b.state === '\''partial_undo'\'' ? (MG_RETRY'
# UR2 (不看 can_undo)
k 'const ub = uw && b.can_undo && hasAct('\''merge_undo'\'') === true ?' 'const ub = uw && hasAct('\''merge_undo'\'') === true ?'
# UR3 (不記回應的 retry)
k 'M.done.retry = Number.isInteger(rt) && rt > 0 ? rt : 0;' 'M.done.retry = 0;'
# UR4 (還原後不重讀 can_undo)
k 'if (M.done.retry && M.done.log.state === '\''partial_undo'\'') mgLogPoll(A, batch, 0);' 'if (false) mgLogPoll(A, batch, 0);'
# UR5 (重試帶舊單號)
k 'await fingerAct('\''merge_undo'\'', { batch_id: batch }), rt' 'await fingerAct('\''merge_undo'\'', { batch_id: batch, ticket: M.done.ticket || '\''t0'\'' }), rt'
# UR6 (英文單複數)
k 'item${n === 1 ? '\'''\'' : '\''s'\''})`' 'items)`'
# UR7 (中文鈕字)
k '(n) => `再試一次還原(${n} 項)`' '(n) => `再試一次`'
# UR8 (日文鈕字)
k 'ja: (n) => `もう一度元に戻す(${n} 件)`' 'ja: (n) => `もう一度`'
# UR9 (韓文鈕字)
k 'ko: (n) => `다시 되돌리기(${n}개)`' 'ko: (n) => `다시`'
