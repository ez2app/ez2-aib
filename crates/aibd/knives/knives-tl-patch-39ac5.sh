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
# p <apps/web/dist 底下的檔> <錨> <改成>:共用的 aib-page.js 與各頁程式(片 5b)
p() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# TP1 對話區又整塊換(串流進一則,舊的全部拆掉重建)(tl_stream_keeps_old_rows)
w "        if (lk && lk === T) tlPatch(o, n);" "        if (lk && lk === T) { for (const c of [...o.childNodes]) c.remove(); for (const c of [...n.childNodes]) o.appendChild(c); }"
# TP2 同 key 的列不就地改,整則換新(串流中的那則每個字都換一次節點)(tl_stream_only_new_and_live_rows)
w "      if (old && old.nodeType === c.nodeType && (c.nodeType !== 1 || old.tagName === c.tagName)) {" "      if (false) {"
# TP3 不認訊息 id,只靠序號配(前面補進更早的,後面每列都被改一遍)(tl_cap_drop_front_no_moves 先咬;tl_prepend_keeps_rows)
w "const k = a('data-mkey') || a('data-k') || a('data-pid') || a('data-th') || a('data-tlmore');" "const k = null;"
# TP4 串流事件又每則都往後延 250ms 重畫(事件密時一秒好幾次)(tl_stream_redraw_once_per_second)
w "  function poke() { if (PUSH.t) return; PUSH.t = setTimeout(() => { PUSH.t = 0; PUSH.at = Date.now(); tick(); }, Math.max(250, POKE_GAP - (Date.now() - (PUSH.at || 0)))); }" "  function poke() { clearTimeout(PUSH.t); PUSH.t = setTimeout(() => tick(), 250); }"
# TP5 背景分頁的 workOut 計時器照樣拉、照樣重畫(work_pull_hidden_redraws)
w "    if (document.hidden) return; // 9ad07 12-15:背景分頁不拉、不重畫" "    // 9ad07 12-15:背景分頁不拉、不重畫"
# TP6 第一次整個換新時不記原樣,下一次每則又換一次(tl_first_render_tagged)
w "    if (t && !tlKept) for (const c of t.childNodes) if (c.__h == null) c.__h = tlKey(c);" "    if (false) for (const c of t.childNodes) if (c.__h == null) c.__h = tlKey(c);"
# TP7 重畫了沒記(效能監測的重畫次數永遠 0)(perf_wired)
w "    PERF.r++; // 效能監測:真的重畫了一次" "    // 效能監測:真的重畫了一次"
# TP8 拿掉(片 5:門檻改由 aibd 判,頁面不再自己比;提示改看 aibd 回的 over,見 TP42)
# TP9 每一筆不歸零,數字越積越大(不是這 60 秒內的)(perf_sample_window_resets_null_not_zero)
w "    PERF.r0 = PERF.r; PERF.n0 = PERF.nodes;" "    PERF.n0 = PERF.nodes;"
# TP10 r40 群組清單蓋住時照樣重畫底下的時間線(tl_hidden_not_redrawn)
w "    if (TLM.hide) { TLM.skipped++; return 0; }" "    if (false) { TLM.skipped++; return 0; }"
# TP11 背景分頁照樣整頁重畫(tl_bg_hidden_cap_wired)
w "    if (typeof document !== 'undefined' && document.hidden) { S.bgDirty = true; return; }" "    if (false) { S.bgDirty = true; return; }"
# TP12 共同對話不設上限,幾千則全畫(tl_bg_hidden_cap_wired)
w "    return tlCap('shared', foldMsgList(allRows, 'shared'));" "    return foldMsgList(allRows, 'shared').join('');"
# TP13 有輸入框的那一塊,HTML 跟上次一樣就不碰:送出後框留原字、送出鈕一直灰(box_siblings_with_inputs_rebuilt)
w "if (!fkHasCtl(n) && o.__h === h" "if (o.__h === h"
# TP14 沒 key 的列不掛前一則有 key 的列:上限從前面掉一則時整串搬(tl_cap_drop_front_no_moves)
w "    const at = plain ? '' : '@' + (seen.get('\\u0000') || '');" "    const at = '';"
# TP15 「回到最新」鈕每次重畫拿掉再補(tl_end_button_stays_last)
w " && !(c.nodeType === 1 && c.getAttribute('data-tlend') != null)) c.remove();" ") c.remove();"
# TP16 整頁那幾層又整塊換新(左右欄、頭像列、選單每次重建)(page_siblings_paired_not_rebuilt)
w "if (!fkCtl(c)) pool.set(k, c); }" "}"
# TP17 別的程式塞進來的節點每次重畫拿掉(r40 疊層拿掉再放回)(page_siblings_paired_not_rebuilt)
w "if (fkOwn(c) || (kids && !kids.has(c) && !nks.has(k))) { fo.add(c); continue; }" ""
# TP18 監測新增節點只算最上層、不算子孫(perf_wired)
w "for (const x of m.addedNodes) n += 1 + (x.getElementsByTagName ? x.getElementsByTagName('*').length : 0);" "for (const x of m.addedNodes) n += 1;"
# TP19 被別的程式改過的節點不改回來(只比上次畫的 HTML)(page_siblings_paired_not_rebuilt)
w " && o.outerHTML === o.__l) continue;" ") continue;"
# TP20 共同對話又先把全部列組成 HTML 再交 tlCap 切(shared_rows_lazy)
w "        return () => r.mk(open); // 交函式給 tlCap" "        return r.mk(open); // 交函式給 tlCap"
# TP21 往上看時重畫,不把畫面最上面那一則放回原位(tl_reading_up_anchor_and_new_count / tl_kept_no_scroll_write)
w "    if (Math.abs(d) >= 1) { t.scrollTop += d; tlScrolled.y = t.scrollTop; }" "    if (false) { t.scrollTop += d; tlScrolled.y = t.scrollTop; }"
# TP22 「回到最新」不寫新進來幾則(tl_reading_up_anchor_and_new_count)
w "tlEndPaint(b, S.tlFree ? tlNewN(t) : 0, S.tlFree ? tlNewBy(t) : []);" "tlEndPaint(b, 0, S.tlFree ? tlNewBy(t) : []);"
# TP26 往上看時錨在只露一截的那則(它變矮,正在讀的那則就被推走)(tl_anchor_row_starting_in_view)
w "      if (r.top >= top - 1) return part && r.top >= tr.bottom ? part : a;" "      return a;"
# TP27 背景讀回來的 renderSoft 又每次馬上畫(同一格叫幾次畫幾次)(rendersoft_one_per_frame)
w "    if (renderSoft.q) return;" "    return renderSoftNow();"
# TP28 render() 不取消排著的 renderSoft(畫完下一格又畫一次)(render_cancels_queued_soft)
w "    if (renderSoft.q) { if (renderSoft.raf) cancelAnimationFrame(renderSoft.q); else clearTimeout(renderSoft.q); renderSoft.q = 0; } // 排著的 renderSoft 這次一起畫掉" "    // 排著的 renderSoft 這次一起畫掉"
# TP29 收件匣先回來就先畫一次,下面那批回來再畫一次(inbox_waits_for_bg_batch)
w "        if (!S.bgBusy) renderSoft(); // 第 4 片" "        renderSoft(); // 第 4 片"
# TP30 r40 對話框又畫看不到的左右欄(r40_frame_no_side_cols)
w '      ? `<div class="upper">${ctrPanel}</div>`' '      ? `<div class="upper"><div class="lcol"></div>${ctrPanel}</div>`'
# TP31 r40 對話框又畫看不到的頂列(r40_frame_no_side_cols)
w "    const topBar = useNewUi || R40_FRAME ? '' :" "    const topBar = useNewUi ? '' :"
# TP32 換窗 / 第一次畫完那一次重畫又算進「一分鐘新增」(perf_full_wired)
w "    perfFull(t, tlKept, pfTl0);" "    // perfFull"
# TP33 第一次進席分批讀回來的那幾次又算進去(perf_full_redraw_not_counted)
w "    if (now - PERF.vkAt < PERF_FULL_MS || (t && !tlKept)" "    if ((t && !tlKept)"
# TP34 監測又不分整頁重畫,全部算(perf_wired)
w "if (PERF.full || Date.now() - PERF.vkAt < PERF_FULL_MS) PERF.fullN += n; else PERF.nodes += n;" "PERF.nodes += n;"
# TP35 GET 讀回來一樣也算資料變了(輪詢每次都畫)(tick_data_gen_counts_changes)
w "DATA_TICK.test(path) && DATA.last.get(path) !== tx)" "DATA_TICK.test(path) && true)"
# TP36 tick 收尾不管資料變沒變都畫(tick_skips_when_nothing_changed)
w "if (force || again || !S.paired || DATA.gen !== g0 || tickSig() !== st0 || Date.now() - DATA.drawAt > 30000) render(); else DATA.skip++;" "render();"
# TP23 席窗往上看時,新的一段進來,原本開著的最新一段照樣收(sf_reading_up_keeps_open)
w "if (was[scope] && was[scope] !== newest) { if (S.tlFree) foldKeep(O, was[scope]); else delete O[was[scope]]; }" "if (was[scope] && was[scope] !== newest) { delete O[was[scope]]; }"
# TP24 回到最新不還原往上看時留開的段(sf_back_to_end_folds_kept)
w "  function foldUnkeep(O) { if (S.tlFree || !S.msgKeep) return;" "  function foldUnkeep(O) { return;"
# TP25 共同對話往上看時,原本開著的最新一則照樣收(fold_keep_wired_three)
w "      if (LM[scope] && LM[scope] !== lastKey) { if (S.tlFree) foldKeep(MO, LM[scope]); else delete MO[LM[scope]];" "      if (LM[scope] && LM[scope] !== lastKey) { delete MO[LM[scope]];"
# TP37 效能報告又包成 { sample: s }(§17.1 要攤平)(branch_only_act_not_gated;aibd 有這個 act 後是 perf_send_flat)
w "act('page_perf_report', s).then(" "act('page_perf_report', { sample: s }).then("
# TP38 量不到記憶體寫 0(§18.1 要 null)(perf_sample_window_resets_null_not_zero)
w "heap_mb: mem ? perfCap(mem.usedJSHeapSize / 1048576, 65536) : null," "heap_mb: mem ? perfCap(mem.usedJSHeapSize / 1048576, 65536) : 0,"
# TP39 不支援 longtask 的瀏覽器卡住次數寫 0(perf_sample_window_resets_null_not_zero)
w "long_tasks: lt ? perfCap(PERF.lt - PERF.lt0, 100000) : null," "long_tasks: lt ? perfCap(PERF.lt - PERF.lt0, 100000) : 0,"
# TP40 多送整串 UA(§18.1 不送;aibd 會回 field_not_allowed)(perf_sample_keys_17_1)
w "probe: null, browser: br[0], browser_major: br[1]," "probe: null, browser: br[0], browser_major: br[1], ua: String(w.navigator && w.navigator.userAgent),"
# TP41 請求不帶 X-AIB-Tab(18992 B6 分不出分頁)(perf_tab_header)
w "    if (t) h['X-AIB-Tab'] = TAB; //" "    if (0) h['X-AIB-Tab'] = TAB; //"
# TP42 aibd 回不認得的名字,提示把欄位名直接放上畫面(aib_page_perf → aib_page_note_from_over、perf_note_from_aibd_over;那一行在共用的 aib-page.js)
p aib-page.js "(over || []).map((k) => s.names[k] || s.other)" "(over || []).map((k) => s.names[k] || k)"
# TP43 重畫花的時間沒量(render_ms 永遠 0)(perf_wired)
w "    PERF.rms += perfNow() - pfT0;" "    PERF.rms += 0;"
# TP44 Edge 被當成 Chrome(perf_browser_from_ua;判法在共用的 aib-page.js)
p aib-page.js "if (/Edg(?:e|A|iOS)?\/\d/.test(u)) return ['edge'" "if (/Edg(?:e|A|iOS)?\/\d/.test('')) return ['edge'"
# TP45 共用 tabH 不加 X-AIB-Tab(perf_tab_only_with_credential)
p aib-page.js "const tabH = (h) => { if (h && h.Authorization) h['X-AIB-Tab'] = TAB; return h; };" "const tabH = (h) => h;"
# TP46 外框讀資料又不帶分頁號(perf_tab_every_credentialed_fetch)
p r40/r40-data.js "    const r = await fetch(p, { headers: tabH({ Authorization: 'Bearer ' + tok() }), cache: 'no-store' });" "    const r = await fetch(p, { headers: { Authorization: 'Bearer ' + tok() }, cache: 'no-store' });"
# TP47 開發流程的事件串流不帶分頁號(perf_tab_every_credentialed_fetch)
p dev-flow.js "const h = tabH({ Accept: 'text/event-stream', Authorization: 'Bearer ' + token() });" "const h = { Accept: 'text/event-stream', Authorization: 'Bearer ' + token() };"
# TP48 外框不送效能報告(aib_page_perf → aib_page_started_on_shell_and_flow)
p r40/r40-data.js "      if (typeof AIB_PAGE === 'object' && AIB_PAGE) AIB_PAGE.perfStart({ tok, draw: 'draw' });" "      void 0;"
# TP49 外框 / 流程頁的 draw 包了卻不數次數(aib_page_perf → aib_page_reports_flat)
p aib-page.js "finally { P.r++; P.rms += now() - t0; }" "finally { P.rms += now() - t0; }"
# TP50 aibd 沒有 page_perf_report 也照送(aib_page_perf → aib_page_old_aibd_not_sent)
p aib-page.js "if (!P.acts.includes('page_perf_report')) return null;" "if (false) return null;"
# TP51 ws.js 不用同一頁共用的分頁號、自己另產一個(perf_tab_shared_with_ws)
w "  const TAB = PG ? PG.TAB : (() => {" "  const TAB = (() => {"
# TP52 主頁把 aib-page.js 放到後面才載(ws.js 讀不到)(perf_aib_page_loaded_first)
p index.html '<script src="aib-page.js"></script>' '<script src="aib-page.js" defer></script>'
# TP53 r40 對話框裡照樣畫 Ez2 那盒、發 ez2_host_list(r40_frame_no_ez2)
w "document.documentElement.dataset.frame === 'r40' && document.documentElement.dataset.part !== 'ez2') return '';" "document.documentElement.dataset.frame === 'r40-off' && document.documentElement.dataset.part !== 'ez2') return '';"
# TP54 r40 主機整頁(data-part=ez2)也被擋成空的(r40_frame_no_ez2)
w "document.documentElement.dataset.frame === 'r40' && document.documentElement.dataset.part !== 'ez2') return '';" "document.documentElement.dataset.frame === 'r40') return '';"
# TP55 r40 框塞進來的空位 .gzs 又被整框照位置換掉(r40_morph_keeps_frame_nodes)
w "const oc = [...o.childNodes].filter((c) => !fkOwn(c)), nc = [...n.childNodes];" "const oc = [...o.childNodes], nc = [...n.childNodes];"
# TP56 逐層配又把 r40 框的節點當成要拿掉的(r40_merge_keeps_frame_nodes)
w "const k = tlRowKey(c, so); if (fkOwn(c) || (kids && !kids.has(c) && !nks.has(k))) { fo.add(c); continue; }" "const k = tlRowKey(c, so); if (kids && !kids.has(c) && !nks.has(k)) { fo.add(c); continue; }"
# TP57 r40 框整頁一字不差也照樣重畫(r40_render_same_skips)
w "el.firstElementChild === renderSame.f) { renderSame.n++; return; }" "el.firstElementChild === renderSame.f) { renderSame.n++; }"
# TP58 r40 框又放整個艙的席(r40_render_same_skips)
w "    const P = R40_FRAME ? present().filter(inRoom) : present(); //" "    const P = present(); //"
# TP0 對照刀:只在一行註解後面加字,page_static 要照樣綠
cargo run -q --locked -p aib-xtask -- knife-control --name TP0 \
  --mark apps/web/dist/ws.js '// 量測用:重畫次數、換新 / 原封不動 / 就地改了幾列(監測與量測腳本讀)' \
  --run 'test the_page_is_checked_without_a_browser=1' --tail the_page_is_checked \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS TP0 對照刀不綠" >&2; }

if [ -n "$KNIFE_MISS" ]; then echo "knives-tl-patch-39ac5: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-tl-patch-39ac5: 全咬"
