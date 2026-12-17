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
k aib-page.js "      T().onDown(false, b); // 有回應 = 連得上" "      // 拿掉"
# RL8 配對畫面自己的 pair/status 401 也被接走(relogin_pair_paths_untouched)
k aib-page.js "if (!path || path.startsWith('/api/v1/pair/')) return F0(u, i);" "if (!path) return F0(u, i);"
# RL9 按「重新配對」沒把草稿收進分頁(relogin_drafts_kept)
k aib-page.js "if (Object.keys(keep).length) w.sessionStorage.setItem(KEEP_KEY," "if (false) w.sessionStorage.setItem(KEEP_KEY,"
# RL10 子框遇到只停自己，最外框沒蓋、別框照跑(relogin_child_frame_covers_top)
k aib-page.js "onLost() { eachA(w, (a) => a.lost1()); paintLost(); }," "onLost() { A.lost1(); paintLost(); },"
# RL11 配對畫面(還沒有憑證)就把草稿拿走,配好換到的那一頁拿不到(b58db 12-18 實走;relogin_ws_drafts)
k ws.js "if (!token()) return; const kd = AIB_PAGE.kept('ws.drafts');" "const kd = AIB_PAGE.kept('ws.drafts');"
# RL12 留在首頁配好時不拿回草稿(relogin_ws_drafts)
k ws.js "        keptBack(); // 留在這一頁:配好才拿回草稿(重新配對前留的)" "        // 拿掉"
# SW1 經過的 /api/v1/version 不看,換了版外框還停在舊畫面(swap_waits_send_keeps_draft)
k aib-page.js "r.clone().json().then((v) => T().onVer(v), () => null);" "r.clone().json().then(() => null, () => null);"
# SW2 正在送出也直接換,送到一半斷掉(swap_waits_send_keeps_draft)
k aib-page.js "    if (busy) { setTimeout(swapNow, 500); return; }" "    if (false) { setTimeout(swapNow, 500); return; }"
# SW3 只是 aibd 重開(版本沒變)也換畫面(swap_restart_same_version_stays)
k aib-page.js "const id = [v.version, v.local_label, v.preview_version].map(" "const id = [v.version, v.local_label, v.preview_version, v.instance_id].map("
# SW4 換畫面前沒收草稿(swap_waits_send_keeps_draft)
k aib-page.js "    stash(); w.location.reload();" "    w.location.reload();"
# SW5 斷線接回不讀版本,要等別處剛好讀才換(swap_recheck_after_reconnect)
k aib-page.js "paintBar(); if (!on && b) w.fetch('/api/v1/version'," "paintBar(); if (false) w.fetch('/api/v1/version',"
# SW6 對話框沒登記「正在送出」,換畫面不等(swap_ws_busy_registered)
k ws.js "AIB_PAGE.busy('ws.sending', () => !!S.sending);" "AIB_PAGE.busy('ws.sending_off', () => !!S.sending);"
# SW7 首頁也自動換(它有自己的「重新載入」;swap_home_page_not_auto)
k aib-page.js "if (id === AUTH.ver || AUTH.swap || !/^\/r40\//.test(w.location.pathname)) return;" "if (id === AUTH.ver || AUTH.swap) return;"
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-relogin-b58db: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-relogin-b58db: 全咬"
