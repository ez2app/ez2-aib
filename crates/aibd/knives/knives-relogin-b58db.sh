#!/usr/bin/env bash
# aib-knives: os=any
# 頁面開著時配對失效 → 整頁「重新配對」+ 草稿留住;連不上另一條(b58db 12-17;9ad07 插件，真人遇到「整個卡死」):錨 aib-page.js 的 fetch 那一層、ws.js 草稿那幾行
# 每一把改壞一處，要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;後面寫守這一處的那一條
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# RL1 拿掉 401 處理：配對失效也照原樣交回、不蓋整頁(relogin_polling_stops / relogin_panel)
k aib-page.js "if (r.status !== 401) { if (b && r.ok) AUTH.ok = true; return r; }" "{ if (b && r.ok) AUTH.ok = true; return r; }"
# RL2 403 也當 401(relogin_not_for_403_404_single)
k aib-page.js "if (r.status !== 401) { if (b && r.ok) AUTH.ok = true; return r; }" "if (r.status !== 401 && r.status !== 403) { if (b && r.ok) AUTH.ok = true; return r; }"
# RL3 失效後輪詢沒停，照樣送(relogin_polling_stops)
k aib-page.js "    if (AUTH.lost) return never();" "    if (false) return never();"
# RL4 對話框的草稿沒交出去，配好回來字不見(relogin_ws_drafts)
k ws.js "    AIB_PAGE.keep('ws.drafts', () => {" "    AIB_PAGE.keep('ws.drafts_off', () => {"
# RL5 單一支 act 的 401 不問 pair/status 就判失效(relogin_not_for_403_404_single)
k aib-page.js "if (!gone) return r; T().onLost();" "T().onLost();"
# RL6 開頁第一次 401 也蓋整頁(r40 toPair 不再直接去配對;relogin_boot_401_passes)
k aib-page.js "if (!b || !seen() || AUTH.lost) return r;" "if (!b || AUTH.lost) return r;"
# RL7 連得上之後「連不上」那條不收(relogin_down_is_not_401)
k aib-page.js "      T().onDown(false); // 有回應 = 連得上" "      // 拿掉"
# RL8 配對畫面自己的 pair/status 401 也被接走(relogin_pair_paths_untouched)
k aib-page.js "if (!path || path.startsWith('/api/v1/pair/')) return F0(u, i);" "if (!path) return F0(u, i);"
# RL9 按「重新配對」沒把草稿收進分頁(relogin_drafts_kept)
k aib-page.js "if (Object.keys(keep).length) w.sessionStorage.setItem(KEEP_KEY," "if (false) w.sessionStorage.setItem(KEEP_KEY,"
# RL10 子框遇到只停自己，最外框沒蓋、別框照跑(relogin_child_frame_covers_top)
k aib-page.js "onLost() { eachA(w, (a) => a.lost1()); paintLost(); }," "onLost() { A.lost1(); paintLost(); },"
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-relogin-b58db: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-relogin-b58db: 全咬"
