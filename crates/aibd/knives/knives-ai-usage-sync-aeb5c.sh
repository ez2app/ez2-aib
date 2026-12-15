#!/usr/bin/env bash
# aib-knives: os=any
# SY1–SY13 (aeb5c 12-09, 5b560 r8 ③, Andy 「過期:117h」): every AI login card says when its limits were fetched (fetched_at,
# else observed_at), turns orange past 30 min with 「按同步」, and has 「⟳ 同步上限」 only when aibd lists
# account_usage_refresh; unavailable / 429 say why and keep the old numbers marked old. Each, broken, turns
# the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# SY1 a 117 h old number is not orange (red on usage_old_not_orange)
k apps/web/dist/ws.js 'age = at ? Math.max(0, nowS - Math.floor(at / 1000)) : null, old = !noQuota && (age === null || age > ACU_OLD);' 'age = at ? Math.max(0, nowS - Math.floor(at / 1000)) : null, old = !noQuota && (age === null);'
# SY2 a fresh fetched_at hides an old observed_at: hours-old numbers say 「剛剛」 and lose the orange (9ad07 REVIEW-usage-refresh-ed7e85188d M1; red on usage_old_hidden_by_fetch)
k apps/web/dist/ws.js 'const t = Date.parse(String((r && (r.observed_at || r.fetched_at)) ||' 'const t = Date.parse(String((r && (r.fetched_at || r.observed_at)) ||'
# SY3 the button shows on an aibd without the act (red on usage_sync_btn_without_act)
k apps/web/dist/ws.js 'const y = (S.acuSync && S.acuSync[k]) || {}, can = acuCanSync() && !noQuota,' 'const y = (S.acuSync && S.acuSync[k]) || {}, can = !noQuota,'
# SY4 「unavailable」 is not told apart from ok (red on usage_unavailable_as_new)
k apps/web/dist/ws.js "      if (r && r.state === 'ok' && Array.isArray(r.rows)) {" '      if (r) {'
# SY5 a 429 does not hold the button (red on usage_rate_not_waited)
k apps/web/dist/ws.js "        y.until = Date.now() + sec * 1000; y.msg = '剛同步過,'" "        y.until = 0; y.msg = '剛同步過,'"
# SY6 a refresh wipes the other providers' rows (red on usage_sync_rows_not_replaced)
k apps/web/dist/ws.js 'keep = ((S.acu && S.acu.rows) || []).filter((x) => x.engine !== eng);' 'keep = [];'
# SY7 the button only rereads the old files instead of asking aibd to fetch (red on usage_sync_click_not_wired)
k apps/web/dist/ws.js "if (sy) { acuSync(String(sy.dataset.acusync)); return; } }" 'if (sy) { acuLoad(true); return; } }'
# SY8 the device code goes back to hard white and vanishes on the light theme (red on relog_code_white_on_light)
k apps/web/dist/ws.css 'border:2px solid var(--rlb);color:var(--text);user-select:all;' 'border:2px solid var(--rlb);color:#fff;user-select:all;'
# SY9 the light theme keeps the dark-theme orange #f0a04a, about 2.1:1 on white (001c4 REVIEW-pr981 N1; red on usage_old_light_unreadable)
k apps/web/dist/ws.css ':root[data-theme="light"] .acsync .acsym.bad{color:#9a5600}' ':root[data-theme="light"] .acsync .acsym.bad{color:#f0a04a}'
# SY10 「這次取不到」 is left out of the light rule and stays pale (red on usage_old_light_unreadable)
k apps/web/dist/ws.css ',:root[data-theme="light"] .acsync .acsym.bad{color:#9a5600}' '{color:#9a5600}'
# SY11 no_open_seat falls into the generic 「這次取不到」 (18992 ed7e85188d; red on usage_no_open_seat_generic)
k apps/web/dist/ws.js "      } else if (r && r.state === 'no_open_seat') {" "      } else if (r && r.state === 'no_open_seat_x') {"
# SY12 gemini / copilot / grok are told 「沒開著的席」 though their seats never report limits (red on usage_no_quota_said_no_seat)
k apps/web/dist/ws.js "y.msg = ACU_NO_QUOTA.includes(k) ?" "y.msg = false ?"
# SY13 source none still stamps the old numbers with the top-level time (red on usage_source_none_stamped_now)
k apps/web/dist/ws.js "const stamp = r.source !== 'none' && r.fetched_at ?" "const stamp = r.fetched_at ?"
