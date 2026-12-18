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
k ws.js "if (DRAFTS_HERE) AIB_PAGE.keep('ws.drafts', () => {" "if (DRAFTS_HERE) AIB_PAGE.keep('ws.drafts_off', () => {"
# RL5 單一支 act 的 401 不問 pair/status 就判失效(relogin_not_for_403_404_single)
k aib-page.js "if (!gone) return r; T().onLost();" "T().onLost();"
# RL6 開頁第一次 401 也蓋整頁(r40 toPair 不再直接去配對;relogin_boot_401_passes)
k aib-page.js "if (!b || !seen() || AUTH.lost) return r;" "if (!b || AUTH.lost) return r;"
# RL7 連得上之後「連不上」那條不收(relogin_down_is_not_401)
k aib-page.js "      T().onDown(false, b); // 有回應 = 連得上" "      // 拿掉"
# RL8 配對畫面自己的 pair/status 401 也被接走(relogin_pair_paths_untouched)
k aib-page.js "if (!path || path.startsWith('/api/v1/pair/')) return F0(u, i);" "if (!path) return F0(u, i);"
# RL9 按「重新配對」沒把草稿收進分頁(relogin_drafts_kept)
k aib-page.js "try { if (Object.keys(p.keep).length) w.sessionStorage.setItem(KEEP_KEY," "try { if (false) w.sessionStorage.setItem(KEEP_KEY,"
# RL10 子框遇到只停自己，最外框沒蓋、別框照跑(relogin_child_frame_covers_top)
k aib-page.js "onLost() { eachA(w, (a) => a.lost1()); paintLost(); }," "onLost() { A.lost1(); paintLost(); },"
# RL11 配對畫面(還沒有憑證)就把草稿拿走,配好換到的那一頁拿不到(b58db 12-18 實走;relogin_ws_drafts)
k ws.js "if (!token()) return; const kd = AIB_PAGE.kept('ws.drafts');" "const kd = AIB_PAGE.kept('ws.drafts');"
# RL12 留在首頁配好時不拿回草稿(relogin_ws_drafts)
k ws.js "        keptBack(); // 留在這一頁:配好才拿回草稿(重新配對前留的)" "        // 拿掉"
# SW1 經過的 /api/v1/version 不看,換了版外框還停在舊畫面(swap_waits_send_keeps_draft)
k aib-page.js "r.clone().json().then((v) => T().onVer(v), () => null);" "r.clone().json().then(() => null, () => null);"
# SW2 正在送出也直接換,送到一半斷掉(swap_waits_send_keeps_draft)
k aib-page.js "try { if (f()) busy = true; }" "try { f(); }"
# SW3 只是 aibd 重開(版本沒變)也換畫面(swap_restart_same_version_stays)
k aib-page.js "const id = [v.version, v.local_label, v.preview_version].map(" "const id = [v.version, v.local_label, v.preview_version, v.instance_id].map("
# SW4 換畫面前沒收草稿(swap_waits_send_keeps_draft)
k aib-page.js "function swapGo() { stash(); w.location.reload(); }" "function swapGo() { w.location.reload(); }"
# SW5 斷線接回不讀版本,要等別處剛好讀才換(swap_recheck_after_reconnect)
k aib-page.js "paintBar(); if (!on && b) w.fetch('/api/v1/version'," "paintBar(); if (false) w.fetch('/api/v1/version',"
# SW6 對話框沒登記「正在送出」,換畫面不等(swap_ws_busy_registered)
k ws.js "AIB_PAGE.busy('ws.sending', () =>" "AIB_PAGE.busy('ws.sending_off', () =>"
# SW7 首頁也自動換(它有自己的「重新載入」;swap_home_page_not_auto)
k aib-page.js "if (id === AUTH.ver || AUTH.swap || !/^\/r40\//.test(w.location.pathname)) return;" "if (id === AUTH.ver || AUTH.swap) return;"
# RL13 對話框的草稿不看像不像密碼,整行照留(relogin_ws_secret_lines_dropped / relogin_full_chain_drafts)
k ws.js "const keepL = t.split('\n').filter((l) => { if (SECRETISH.test(l)) {" "const keepL = t.split('\n').filter((l) => { if (false) {"
# RL14 沒留的段數沒交給 aib-page.js,畫面不說(relogin_ws_secret_lines_dropped)
k ws.js "return { v: Object.keys(o).length ? o : null, secret };" "return { v: Object.keys(o).length ? o : null, secret: 0 };"
# RL15 aib-page.js 不數像密碼沒留的段數(relogin_secret_said_before_button)
k aib-page.js "secret += Math.max(0, Math.floor(v.secret));" ""
# RL16 太長的草稿默默不留、不說(relogin_too_long_said)
k aib-page.js "} else long += 1;" "}"
# RL17 整頁說明沒寫「有幾段沒留」,按了才發現(relogin_secret_said_before_button)
k aib-page.js "if (held) { const q = d.createElement('p');" "if (false) { const q = d.createElement('p');"
# RL18 「先回去複製」按了只收起來,上方沒有「重新配對」可按(relogin_copy_first_bar)
k aib-page.js "m.addEventListener('click', () => { b.hidden = true; AUTH.held = true; paintBar(); });" "m.addEventListener('click', () => { b.hidden = true; });"
# RL19 淺色主題也是深色那一套(relogin_light_theme)
k aib-page.js 'return /^(light|cream)$/.test(t) ? COL.light : COL.dark;' 'return COL.dark;'
# RL20 逾時(TimeoutError)也算連不上(relogin_timeout_not_down)
k aib-page.js "e && e.name === 'TypeError') T().onDown(true);" "e && e.name !== 'AbortError') T().onDown(true);"
# RL21 開頁不刪過期的草稿,要等有人來拿(relogin_expired_cleared_on_load)
k aib-page.js "if (j !== null && !(j && typeof j === 'object' && j.v && Date.now() - Number(j.at) < KEEP_MS)) w.sessionStorage.removeItem(KEEP_KEY); }" "if (false) w.sessionStorage.removeItem(KEEP_KEY); }"
# RL22 同一把憑證同時的 401 各問一次 pair/status(relogin_probe_per_credential)
k aib-page.js "let q = AUTH.probe.get(b);" "let q = AUTH.probe.get('one');"
# RL23 Ez2 主機那一框沒載 aib-page.js,配對失效、換版都不管(perf_aib_page_loaded_first)
k r40/ez2.html '<script src="../aib-page.js"></script>' ''
# SW8 有像密碼的草稿也自動換,那幾段就沒了(swap_secret_holds)
k aib-page.js "if (AUTH.plan.secret || AUTH.plan.long) { AUTH.hold = 'held'; paintBar(); return; }" "if (false) { AUTH.hold = 'held'; paintBar(); return; }"
# SW9 一直忙就一直等,不給「現在換」(swap_busy_60s_button)
k aib-page.js "if (!AUTH.hold && Date.now() - AUTH.busyAt >= BUSY_MS) { AUTH.hold = 'busy'; paintBar(); }" "if (false) { AUTH.hold = 'busy'; paintBar(); }"
# SW10 只看送出中;標註、上傳中、貼了沒送的附件不算忙(swap_ws_busy_registered / swap_ws_busy_kinds)
k ws.js "!!S.sending || !!ANN.el || CT.att.some((a) => a && a.busy) || attCount() > 0" "!!S.sending"
# SW11 停住了但上方那一條沒有「現在換」(swap_secret_holds)
k aib-page.js "else if (AUTH.swap && AUTH.hold) {" "else if (false) {"
# RL24 Ez2 主機那一框也登記、也拿草稿,先載入就把對話框的拿走(aeb5c 複審 89985fc737 N;relogin_ez2_frame_no_drafts)
k ws.js "const DRAFTS_HERE = !(typeof document" "const DRAFTS_HERE = true || !(typeof document"
# RL25 對話框看到 build 換了就自己 reload,丟草稿、跳回共同對話(aeb5c M1;r45_build_change_frame_hands_to_top)
k ws.js "S.__reloading = true; newBuild(); }" "S.__reloading = true; try { location.reload(); } catch (_) { /* ignore */ } }"
# RL26 交給自己這一框不交外框:外框沒收到這框的草稿,框自己換(r45_build_change_frame_hands_to_top)
k aib-page.js "function newBuild() { return T().onBuild() === true; }" "function newBuild() { return A.onBuild() === true; }"
# RL27 外框不在 / 不是 r40:reload 前沒收草稿(r45_build_change_solo_stashes_first)
k ws.js "    try { if (P && P._auth && typeof P._auth.stash === 'function') P._auth.stash(); } catch (e) { /* 收不到照樣換,不卡在舊頁 */ }" ""
# RL28 外框叫不動就丟錯、卡在舊頁(r45_build_change_threw;本來 r45_build_change_top_stuck_still_swaps 那幾步)
k ws.js "try { if (P && typeof P.newBuild === 'function' && P.newBuild()) return; } catch (e) { /* 叫不動:自己換 */ }" "if (P && typeof P.newBuild === 'function' && P.newBuild()) return;"
# RL29 兩框都看到換版 ⇒ 外框換兩次(一次換版只走一次;r45_build_change_frame_hands_to_top)
k aib-page.js "      if (!AUTH.swap) { AUTH.swap = true; AUTH.busyAt = 0; paintBar(); swapNow(); }" "      AUTH.swap = true; AUTH.busyAt = 0; AUTH.hold = ''; paintBar(); swapNow();"
# RL30 停在哪一席沒留,換完回到共同對話(relogin_ez2_frame_no_drafts)
k ws.js "    if (DRAFTS_HERE) AIB_PAGE.keep('ws.where', () => (typeof S.mode === 'string' && /^seat_/.test(S.mode) ? S.mode : null));" ""
# RL31 留了那一席但沒放回(r45_build_change_back_to_seat)
#   39ac5 r45 M3:放回搬進 whereBackTry;單獨開 ws.js 那頁照舊直接換,刀改砍那一行(刀的意思不變)
k ws.js "    if (!R40_FRAME) { S.mode = wb; S.whereBack = ''; return; }" "    if (!R40_FRAME) { S.whereBack = ''; return; }"
# RL32 有像鑰匙的行還是自己換,不等真人按(r45_build_change_held_once)
k aib-page.js "    if (AUTH.plan.secret || AUTH.plan.long) { AUTH.hold = 'held'; paintBar(); return; }" "    if (AUTH.plan.long) { AUTH.hold = 'held'; paintBar(); return; }"
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-relogin-b58db: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-relogin-b58db: 全咬"
