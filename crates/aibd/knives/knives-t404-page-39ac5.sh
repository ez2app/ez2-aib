#!/usr/bin/env bash
# aib-knives: os=unix
# 少打沒用的請求(39ac5 12-07,9ad07 急件 PERF-idle-cpu-39ac5-1207-r2):私訊串 404 記 5 分鐘不再讀、頁面自己寄信就清;
# 收件匣清單 404 一次就停到重整(單封信的 404 不算)。以前每輪每席各打一次 404,不存在的 /api/v1/inbox 每分鐘約 25 次。
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs, t404_* / inbox_*) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# T1 串 404 不記
k 'if (e && e.status === 404) { T404.set(k, Date.now()); return null; }' 'if (e && e.status === 404) { return null; }'
# T2 404 記錄永不過期
k 'if (at && Date.now() - at < T404_MS) return null;' 'if (at) return null;'
# T3 自己寄信不清
k "message_send') T404.clear();" "message_send') void 0;"
# T4 收件匣 404 不停
k '{ INBOX.off = true; return null; }' '{ return null; }'
# T5 收件匣任何錯都停
k 'if (e && e.status === 404) { INBOX.off = true;' 'if (e) { INBOX.off = true;'
# T6 每席串改回直接讀
k "      const r = await threadGet(threadId(S.me, 'seat:' + id));" "      const r = await soft(get('/api/v1/threads/' + encodeURIComponent(threadId(S.me, 'seat:' + id))));"
# T7 串流收到信件 / 私訊事件不清 404 記錄(aeb5c REVIEW-idle-cpu L1)
k "/.test(blk) && typeof T404 !== 'undefined') T404.clear();" "/.test(blk) && typeof T404 !== 'undefined') void 0;"
# T8 什麼事件都清(清太寬,404 記錄等於沒用)
k 'if (/"type":"(message|dm|thread|talk)[._]/.test(blk) && typeof T404' 'if (/"type":"(message|dm|thread|talk|session|seat)[._]/.test(blk) && typeof T404'
