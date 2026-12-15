#!/usr/bin/env bash
# aib-knives: os=any
# 對話區只換變了的那幾則(9ad07 12-15:Andy 的 AIB 主頁分頁 9.6G,#tl 每秒新增約 360 個節點;正式頁與 r40 對話框共用 ws.js)
# 每一把改壞 apps/web/dist/ws.js 一處,要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;
# 後面的 reason 是 ws-static 裡守這一處的那一條。收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼。
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
w() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.js: $1" >&2; }; }
# TP1 對話區又整塊換(串流進一則,舊的全部拆掉重建)(tl_stream_keeps_old_rows)
w "        if (lk && lk === T) tlPatch(o, n);" "        if (lk && lk === T) { for (const c of [...o.childNodes]) c.remove(); for (const c of [...n.childNodes]) o.appendChild(c); }"
# TP2 同樣 HTML 的兩則對到同一個舊節點(不從配對池拿掉)(tl_same_html_rows_pair_one_to_one)
w "if (L && L.length) seq.push(L.shift());" "if (L && L.length) seq.push(L[0]);"
# TP3 只比 HTML 不記原樣:新放進來的那則不記 __h,下一次又整條換(tl_stream_keeps_old_rows)
w "else { c.__h = k; seq.push(c); fresh++; }" "else { seq.push(c); fresh++; }"
# TP4 串流事件又每則都往後延 250ms 重畫(事件密時一秒好幾次)(tl_stream_redraw_once_per_second)
w "  function poke() { if (PUSH.t) return; PUSH.t = setTimeout(() => { PUSH.t = 0; PUSH.at = Date.now(); tick(); }, Math.max(250, POKE_GAP - (Date.now() - (PUSH.at || 0)))); }" "  function poke() { clearTimeout(PUSH.t); PUSH.t = setTimeout(() => tick(), 250); }"
# TP5 背景分頁的 workOut 計時器照樣拉、照樣重畫(work_pull_hidden_redraws)
w "    if (document.hidden) return; // 9ad07 12-15:背景分頁不拉、不重畫" "    // 9ad07 12-15:背景分頁不拉、不重畫"
# TP6 第一次整個換新時不記原樣,下一次每則又換一次(tl_first_render_tagged)
w "    if (t && !tlKept) for (const c of t.childNodes) if (c.__h == null) c.__h = tlKey(c);" "    if (false) for (const c of t.childNodes) if (c.__h == null) c.__h = tlKey(c);"
# TP7 重畫了沒記(效能監測的重畫次數永遠 0)(perf_wired)
w "    PERF.r++; // 效能監測:真的重畫了一次" "    // 效能監測:真的重畫了一次"
# TP8 門檻放掉:一分鐘重畫再多也不提示(perf_sample_over)
w "if (s.renders > PERF_MAX.renders) s.over.push('renders');" "if (s.renders > 1e9) s.over.push('renders');"
# TP9 每一筆不歸零,數字越積越大(不是這 60 秒內的)(perf_sample_window_resets)
w "    PERF.r0 = PERF.r; PERF.n0 = PERF.nodes;" "    PERF.n0 = PERF.nodes;"
# TP0 對照刀:只在一行註解後面加字,page_static 要照樣綠
cargo run -q --locked -p aib-xtask -- knife-control --name TP0 \
  --mark apps/web/dist/ws.js '// 量測用:重畫次數、換新幾則、留下幾則(監測與量測腳本讀)' \
  --run 'test the_page_is_checked_without_a_browser=1' --tail the_page_is_checked \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS TP0 對照刀不綠" >&2; }

if [ -n "$KNIFE_MISS" ]; then echo "knives-tl-patch-39ac5: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-tl-patch-39ac5: 全咬"
