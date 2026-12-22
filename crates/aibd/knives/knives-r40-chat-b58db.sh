#!/usr/bin/env bash
# aib-knives: os=any
# r40 對話層(feat/r40-data-b58db-1215;b58db):每一把改壞 apps/web/dist 一處,要讓 page_static 的
# the_page_is_checked_without_a_browser(跑 ws-static)變紅;後面的 reason 是 ws-static 裡守這一處的那一條。
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼。
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
kp() { python3 -I scripts/knife.py "apps/web/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# CK1 @ 選單的整頁 MutationObserver 又一直掛著(r40_perf_at_observer_always_on;9ad07 page-perf)
k r40/r40-chat-data.js 'atWatch(AS.open); }); };' 'atWatch(true); }); };'
# CK2 分隔室簽章又放 ws.js 頭像 HTML 長度(r40_perf_room_sig_html_length)
k r40/chat-room40.js "src[s.id].querySelector('.lg')?.className||''" 'src[s.id].innerHTML.length'
# CK3 分隔室每 400ms 重設同一個 title(r40_perf_room_title_every_tick)
k r40/chat-room40.js '{const t=tip(b.dataset.rs);if(b.title!==t)b.title=t}' 'b.title=tip(b.dataset.rs);'
# CK4 共同對話又每 2 秒整串讀(r40_perf_thread_pull_every_2s)
k r40/r40-chat-data.js 'document.hidden ? 30000 : 8000' 'document.hidden ? 15000 : 2000'
# CK5 後開好的席沒補進成員(r40_late_seat_not_member;9ad07 急件 to_not_a_member)
k r40/r40-chat-data.js 'if (missing().length) openThread(SE).catch(' 'if (false) openThread(SE).catch('
# CK6 @ 選單補 @seat_<16 碼>(r40_at_menu_shows_seat_id)
k ws.js 'return nm && present().filter((y) => atName(y) === nm).length === 1 ? nm : k; };' 'return nm && !/\s/.test(nm) && present().filter((y) => atName(y) === nm).length === 1 ? nm : k; };'
# CK7 選單多選規則壞掉:選了一位還留著「全部」(r40_at_pick_rules)
k r40/r40-chat-data.js "else { AS.sel.delete('all'); AS.sel.has(k)" "else { AS.sel.has(k)"
# CK8 沒有 thread_react 的 aibd 又假裝按到(r40_react_fakes_a_click;c6ddcbd046 後錨跟著改)
k r40/chat-group40.js "window.__r40React(v.slice(0,i),v.slice(i+1));return}card(null);if(window.__wsSay){window.__wsSay('這個功能還沒接上:表情選了不會存,別人也看不到','err');return}" "window.__r40React(v.slice(0,i),v.slice(i+1));return}card(null);"
# CK9 回覆不帶 reply_to(r40_reply_to_not_sent)
k r40/r40-chat-data.js 'if (r) b.reply_to = r.id;' 'if (false) b.reply_to = r.id;'
# CK10 資源曲線讀不到又留空黑框(r40_gauge_empty_box)
k r40/chat-gauge13.js "if(!s.length&&!d){" "if(false&&!d){"
# CK11 接回失敗開頁就往回讀 1,500 筆事件(perf_rejoin_reads_events_at_boot;9ad07 12-15 ⌘R 慢 A)
k ws.js 'if (EVR.cur < 0 && !EVR.go) {' 'if (false) {'
# CK12 工作樹事件開頁就往回讀(perf_worktree_reads_events_at_boot)
k ws.js 'if (WTR.cur < 0 && !WTR.go) {' 'if (false) {'
# CK13 segKnown 又自己另打一次 version(perf_version_asked_twice;C)
k ws.js 'Promise.resolve(S.verP).then(() => (S.version === undefined ?' 'Promise.resolve(null).then(() => (S.version === undefined ?'
# CK14 上次看過分段也還是等 version(perf_seg_waits_version;C)
k ws.js '      if (segSS()) return true;' '      if (false) return true;'
# CK15 開頁又 no-store 重抓 ws.js 當基準(perf_ws_js_downloaded_twice / r40_filesig_from_root;D)
k ws.js "{ cache: base ? 'force-cache' : 'no-store'" "{ cache: 'no-store'"
# CK16 開頁每席又讀最後 500 行(perf_first_screen_reads_500_lines;B)
k ws.js "      const r = await segGet(segBase(id) + '?limit=' + SEG_FIRST + outMb());" "      const r = await segGet(segBase(id) + '?limit=' + SEG_N + outMb());"
# CK17 表情在本頁先改、不等讀串(r40_react_changed_locally;18992 §2)
k r40/r40-chat-data.js "emoji: e, on }); if (window.__r40Poke) window.__r40Poke(); }" "emoji: e, on }); m.rx = []; }"
# CK18 沒有已讀時間又拿現在頂替(r40_read_time_is_now;§5)
k r40/r40-chat-data.js 't = (a && Date.parse(a)) || -1;' 't = (a && Date.parse(a)) || Date.now();'
# CK19 aibd 的 rx 沒轉成 r40b 的樣子(r40_rx_not_mapped)
k r40/r40-chat-data.js 'if (Array.isArray(p.rx) && p.rx.length) m.rx' 'if (false) m.rx'
# CK20 已讀名單沒時間時又畫成時間(r40_read_time_is_now)
k r40/chat-group40.js $'<time>${t>0?hm(t):\'時間不明\'}</time>' '<time>${hm(t)}</time>'
# CK21 對話框頭像不走下方那排的 seatTap(r40_avatar_click_not_shared;9ad07 12-15 Andy)
k r40/chat-group40.js "(window.__seatTap||window.__dlg.go)(b.dataset.gzgo);" "window.__dlg.go(b.dataset.gzgo);"
# CK22 連點兩下不開數據與設定(r40_avatar_double_click)
k r40/chat-room40.js "if(tap.t&&tap.id===id){clearTimeout(tap.t);tap={};parent.postMessage" "if(false){clearTimeout(tap.t);tap={};parent.postMessage"
# CK23 aibd 有 events_tail 也照舊二分法找尾巴(perf_events_tail_not_used;18992 R1)
k ws.js "return evCap('events_tail') && evCap('events_types') ? (lim ? segGet : get)(" "return false ? (lim ? segGet : get)("
# CK24 工作樹那圈的種類清單漏一種(perf_worktree_types_cover_loop)
k ws.js "'account.relay_forced', 'seat.merge_unsafe', 'account.relay_countdown'," "'account.relay_forced', 'account.relay_countdown',"
# CK25 開會卡每次讀串都打一次 councils(r40_meeting_read_every_time)
k r40/r40-chat-data.js "    if (cid in MT) return MT[cid] || null;" "    if (false) return MT[cid] || null;"
# CK26 遇事不決的問題又畫成「系統」(r40_council_not_mapped;afb95 §4)
k r40/r40-chat-data.js "m.kind = 'ask'; m.from_seat = 'andy';" "m.kind = 'ask';"
# CK27 @ 清單關著也每次重建(perf_atpop_built_closed;aeb5c M2)
k ws.js $'${S.atOpen ? \'>\' + atItems(P) : \'hidden>\'}' $'${S.atOpen ? \'>\' : \'hidden>\'}${atItems(P)}'
# CK28 用量上限的貼文沒換字(r40_usage_limit_words;18992 7b7579b28f)
k r40/r40-chat-data.js "if (p.auto === 'turn_failed' && p.usage_limit && typeof p.usage_limit === 'object') m.body" "if (false) m.body"
# CK29 溫度還有兩格(🌡 小工具沒拿掉)(r40_widget_temp_one;Andy 12-15 熱度與溫度是同一個)
k r40/widgets/r40-widgets.js "['temp', '溫度']]) reg({" "['temp', '熱度']]) reg({"
# CK30 沒裝的小工具也畫出來(r40_widget_not_installed_shown)
k r40/widgets/r40-widgets.js "(installed ? installed.has(id) : BUILTIN.includes(id))" "true"
# CK31 預設不是固定記憶體、空間(r40_widget_place;Andy 12-15)
k r40/widgets/r40-widgets.js "const DEF = () => ({ v: 2, fix: ['g:mem', 'g:disk'], line: ['nixie-clock', 'calendar', 'g:cpu', 'g:temp'], open: false });" "const DEF = () => ({ v: 2, fix: ['nixie-clock', 'calendar'], line: ['g:temp'], open: false });"
# CK32 拖曳改用 HTML5 拖放(r40_widget_chromium_only;三家瀏覽器)
k r40/widgets/r40-widgets.js "document.addEventListener('pointercancel'," "document.addEventListener('dragend',"
# CK33 空間警戒線不是 20G(r40_widget_disk_warn_20g)
k r40/widgets/r40-widgets.js "Number(m[1]) < 20" "Number(m[1]) < 10"
# CK34 收合段壓到中間的 ▲(r40_widget_covers_pull)
k r40/widgets/r40-widgets.js "left = u && u.width && u.right < g.right ? u.right + 8 :" "left = false ? 0 :"
# CK35 溫度 warn(有人在用)也當警告亮出來(r40_widget_temp_warn_is_hint;Andy 12-15)
k r40/widgets/r40-widgets.js "if (k === 'temp' && tLv()) return tLv() === 'hot' || tLv() === 'crit' || tLv() === 'critical';" "if (k === 'temp' && tLv()) return tLv() !== 'ok';"
# CK36 thermal 說 unknown 還加點(r40_temp_from_thermal;thermal.rs level_name)
k r40/r40-chat-data.js "&& lv && lv !== 'unknown') { resPush('temp'," "&& lv) { resPush('temp',"
# CK37 aibd 沒有天氣也照樣給 weather(畫出「天氣讀不到」)(r40_widget_wx_drawn_without_backend;9ad07 12-15)
k r40/widgets/r40-widgets.js "WXOK = !(e && e.status === 404);" "WXOK = true;"
# CK38 氣象單位沒回應又寫成籠統的讀不到(r40_widget_wx_error_words;001c4 none / http / key)
k r40/widgets/calendar.js "W.err === 'http' ? U('wxhttp') : U('wxerr')" "U('wxerr')"
# CK39 acct_list 的時窗名(name five_hour / seven_day)又讀不到(acct_usage_name_not_read;18992 7f9ee9eb7c)
k ws.js "const winIs = (x, w) => !!x && (x.window === w || x.name === WIN_NAME[w]);" "const winIs = (x, w) => !!x && x.window === w;"
# CK40 舊用量不寫「M/D HH:MM 量的」(acct_stale_not_said)
k ws.js "filter((x) => x && x.stale === true)" "filter((x) => false)"
# CK41 只有每週的方案又畫空的 5 小時格(acct_no_five_hour_said)
k ws.js "const acNo5h = (L) => !achPick(L, '5h') && L.some((x) => x && x.name === 'seven_day');" "const acNo5h = (L) => false;"
# CK42 到上限不看 limited_until(acct_limited_until_not_said)
k ws.js "r = lu > nowS ? lu : arReset(a, nowS);" "r = arReset(a, nowS);"
# CK43 到期不顯示 aibd 說的 expires_said(acct_expires_said_not_shown)
k ws.js "const exp = expW ? expW : am" "const exp = false ? expW : am"
# CK44 帳號接力那行不照 aibd 的 said 寫(ar_relay_said_not_shown;afb95 N2)
k ws.js "typeof P.last_relay.said === 'string' && P.last_relay.said ? P.last_relay.said : ''" "''"
# CK45 AI 登入把「剩多少」寫成用了多少(r40_acct_rows)
k r40/r40-acct.js "Math.round(100 - w.used_pct)" "Math.round(w.used_pct)"
# CK46 AI 登入到上限不看 limited_until(r40_acct_rows)
k r40/r40-acct.js "r = lu > nowS ? lu :" "r = false ? lu :"
# CK47 AI 登入跟 shell.js 誰先載完沒接好(r40_acct_load_race)
k r40/r40-data.js "if (window.r40acct) acctHook(); else window.__r40acctHook = acctHook;" "if (window.r40acct) acctHook();"
# CK48 本人驗證不等 tickets 說過了就帶單重送(r40_owner_flow)
k r40/r40-owner.js "else if (st !== 'approved') continue;" ""
# CK49 驗證窗按拒絕還在等(r40_owner_denied)
k r40/r40-owner.js "else if (st === 'denied' || st === 'expired') throw" "else if (st === 'expired') throw"
# CK50 金鑰留在輸入框(r40_acct_key_kept)
k r40/r40-acct.js "let key = String(kin.value || '').trim(); kin.value = '';" "let key = String(kin.value || '').trim();"
# CK51 單擊頭像 / 左欄找不到真的 ws.js 席鈕(完整 seat_id)⇒ 沒換到那一席(r40_go_full_seat_id;Andy 12-15 r40r)
k r40/chat-frame40.js '.pp [data-openseat^="seat_${id}"]' '.pp [data-openseat="seat_${id}"]'
# CK52 關閉本席不先跳確認窗就送(r40_seat_power_no_confirm)
k r40/r40-seat.js "if (k === 'open' || k === 'close') ask(k);" "if (k === 'open' || k === 'close') { ask(k); run(k); }"
# CK53 在跑的席也亮「開啟本席」(r40_seat_power_lit)
k r40/r40-seat.js "const B = btns(), st = B.find(isStop), go = B.find(isGo);" "const B = btns(), st = null, go = B.find(isGo);"
# CK54 API Key 那組也出「重綁」(r40_acct_relogin_rows)
k r40/r40-acct.js "const rl = a.method !== 'api_key' && RL[pv] ?" "const rl = RL[pv] ?"
# CK55 貼回的登入碼留在輸入框(r40_acct_oauth_code_kept)
k r40/r40-acct.js "let c = String(i.value || '').trim(); i.value = '';" "let c = String(i.value || '').trim();"
# CK56 不是 https 的登入網址也照開(r40_acct_oauth_bad_url)
k r40/r40-acct.js "const okUrl = (u) => (typeof u === 'string' && /^https:\\/\\/[a-z0-9.-]+\\//i.test(u) ? u : '');" "const okUrl = (u) => String(u || '');"
# CK57 曲線一分鐘才量一次(展開看不到它動;r40_gauge_not_live;Andy 12-15 r40r)
k r40/r40-chat-data.js "host(); setInterval(host, 10000);" "host(); setInterval(host, 60000);"
# CK58 真量測又走 r40b 的重播(r40_gauge_not_live)
k r40/chat-gauge13.js "const x=REC.live?raw(k,t):raw(k,(t+REC.span)%REC.span);" "const x=raw(k,(t+REC.span)%REC.span);"
# CK59 沒有前幾名也畫「最吃記憶體的」空標題(r40_gauge_demo_words)
k r40/chat-gauge13.js '${T&&T.length?`<h5>' '${T?`<h5>'
# CK60 刪除又收回 ⌄ 選單(展開看不到;ar_delete_direct;Andy 12-15)
k ws.js "const direct = A.del === key || A.dis === key ? '' :" "const direct = true ? '' :"
# CK61 r40 AI 登入主帳號也出刪除(r40_acct_delete_direct)
k r40/r40-acct.js "const del = !a.first ? {" "const del = true ? {"
# CK62 r40 刪除不先確認就送(r40_acct_delete_no_confirm)
k r40/r40-acct.js "    rmAt = r.del;" "    rmAt = r.del; rmGo();"
# CK63 停用的帳號照 state limit 寫成「到上限」(ar_disable_buttons;18992 42e4ee1177)
k ws.js "    if (Number(a.disabled_at) > 0) { const d = Number(a.disabled_at); return { w: '已停用 · '" "    if (false) { const d = Number(a.disabled_at); return { w: '已停用 · '"
# CK64 停用確認窗不說在用它的 AI 什麼時候才斷(ar_disable_confirm_words)
k ws.js '現在有 ${using} 位 AI 在用它:只停用不停席,它們${when}。' '現在有 ${using} 位 AI 在用它。'
# CK65 r40 按緊急停用不先確認就送(r40_acct_disable_dry;錨跟著 dzAsk 的寫法改,001c4 12-16 指出舊錨找不到)
k r40/r40-acct.js "dzDraw(); dzDry(); const b = box.querySelector('[data-r40dzno]');" "dzAt.loading = false; dzGo(); const b = box.querySelector('[data-r40dzno]');"
# CK66 r40 停用的帳號還出「緊急停用」而不是「重新啟用」(r40_acct_disable_rows)
k r40/r40-acct.js '(r.dz.off ? `<button type="button" data-r40en=' '(false ? `<button type="button" data-r40en='
# CK67 這一輪的用量沒畫在最後一張文字卡(turn_usage_not_on_last_card;18992 081c57d44b,Andy 12-15)
k ws.js "        if (tuOn && lastTx) lastTx.tu = tuOn;" "        if (false) lastTx.tu = tuOn;"
# CK68 OAuth 帳號也畫成鑰匙(turn_usage_tool_only_turn;12-16 起帳號方案是 🎫)
k ws.js "oauth: '🎫'" "oauth: '🔑'"
# CK69 沒有用量也畫「✨ 0」(turn_usage_drawn_without_it)
k ws.js "    if (!fresh && !hit) return '';" ""
# CK70 收起的卡那一行沒有 token(turn_usage_on_folded_card;9ad07 12-15)
k ws.js $'${open ? \'\' : tuHtml(tu)}<span class="msg-chv"' '<span class="msg-chv"'
# CK71 aibd 有 output_max_bytes 也不帶(out_max_bytes_first;18992 435d715767 R2)
k ws.js "output_max_bytes === true ? '&max_bytes=' + OUT_MB : ''" "output_max_bytes === 'x' ? '&max_bytes=' + OUT_MB : ''"
# CK72 往下讀停在中間(more_after)就不接著讀(out_max_bytes_after_goes_on)
k ws.js "if (L.length < SEG_N && !(r.more_after === true && L.length)) break;" "if (L.length < SEG_N) break;"
# CK73 讀全文那一行也帶 max_bytes ⇒ 又拿到截過的(out_truncated_line_reads_whole)
k ws.js "'?after=' + (n - 1) + '&limit=1');" "'?after=' + (n - 1) + '&limit=1' + outMb());"
# CK74 截掉的那一行當成「太大不顯示」(out_truncated_row)
k ws.js "    if (p.truncated === true) {" "    if (false) {"
# CK75 同名在後面的組又列一次(slash_four_groups;Andy 12-15 經 9ad07,18992 3e013bea95 seat_skills)
k ws.js "const k = x.name.toLowerCase(); if (seen.has(k) || nhas(k)) return; seen.add(k); arr.push(x);" "const k = x.name.toLowerCase(); if (nhas(k)) return; seen.add(k); arr.push(x);"
# CK76 打別名篩不到(slash_own_alias_filter)
k ws.js " || (Array.isArray(al) && al.some((a) => String(a).toLowerCase().includes(q)));" ";"
# CK77 這一席沒說過也寫成「沒有另外的 skill」(slash_own_not_said)
k ws.js "    if (O.every((o) => o.list == null)) return" "    if (false) return"
# CK78 共同對話 @ 了席也不列它們的 skill(slash_own_shared_targets)
k ws.js "    return [...new Set(T.map((s) => s && s.seat_id).filter(Boolean))];" "    return [];"
# CK79 啟用技能的卡又說「所有 Claude 席之後都會照做」(sk_words_claim_aib_seats;9ad07 12-15,18992 實量 AIB 開的席讀不到)
k ws.js "['', skTruth(b.on, b.name)]]]," "['', b.on ? '所有 Claude 席之後都會照這份指令做' : skTruth(b.on, b.name)]]],"
# CK80 舊 aibd 沒 origin 時內建的也算自訂(slash_four_groups;18992 c9c962dac5)
k ws.js "x.kind === 'builtin' ? 'claude' : 'custom');" "'custom');"
# CK81 最近使用列出現在沒有的(slash_recent_gone_not_listed)
k ws.js ".map((n) => by.get(n.toLowerCase())).filter((x) => x && hit(x))" ".map((n) => by.get(n.toLowerCase()) || { name: n, g: 'a', description: '' }).filter((x) => x && hit(x))"
# CK82 同名先給品牌、不先給 AIB(slash_four_groups:自訂 → AIB → 品牌)
k ws.js "for (const o of ['custom', 'aib', 'claude'])" "for (const o of ['custom', 'claude', 'aib'])"
# CK83 codex 席合計自己加、不用供應商給的 total(turn_usage_codex_total;18992 483d4a94cd)
k ws.js "(nn(u.total) || k[0] + k[1]) - hit" "(k[0] + k[1]) - hit"
# CK84 codex 席 hover 寫成快取讀 / 寫(沒有「其中」)(turn_usage_codex_total)
k ws.js "    const parts = cx ?" "    const parts = false ?"
# CK85 送出紀錄又最新在最上面(hist_newest_at_bottom;Andy 12-15 經 9ad07)
k ws.js "}).reverse().join('');" "}).join('');"
# CK86 送出紀錄又露 seat_ 全碼(hist_no_seat_full_code)
k ws.js "return { w: '@' + code, tip: sx ? '@' + seatName(sx) : '' };" "return { w: '@' + id, tip: '' };"
# CK87 清空又連加了星的一起刪(hist_clear_keeps_starred)
k ws.js "if (h && typeof h.text === 'string' && !ctHistKeep(h) && h.n != null)" "if (h && typeof h.text === 'string' && h.n != null)"
# CK88 清空不先確認(hist_keys_and_clicks)
k ws.js "ctFavLoad().then(() => { CT.histConf = true; render(); }); return; }" "ctHistClear(); return; }"
# CK89 開選單不先從 aibd 讀最近使用(slash_recent_from_aibd;18992 9a2f31c540)
k ws.js "    if (!SL.open) slRecLoad().then(() => { if (SL.open) slPaint(); });" ""
# CK90 選了不寫回 aibd(slash_recent_saved)
k ws.js "    if (ctHas('slash_recent_set')) act('slash_recent_set', { names: SL.rec })" "    if (false) act('slash_recent_set', { names: SL.rec })"
# CK91 SKILL 面板 skill_list 不留一分鐘,每次重畫都讀(r40_skill_list_not_kept_a_minute;9ad07 q_a94dedd4112c7e7e)
k r40/r40-skill.js "if (!force && ST.d && Date.now() - ST.at < TTL) return Promise.resolve(ST.d);" ""
# CK92 開關沒走本人驗證 / 少了實話那一行(r40_skill_toggle)
k r40/r40-skill.js "(on ? '啟用技能 ' : '關閉技能 ') + n, [['', truth(on, n)]]);" "(on ? '啟用技能 ' : '關閉技能 ') + n);"
# CK93 舊 aibd 沒有 skill_list 卻畫成讀不到,不照原本那段(r40_skill_old_aibd_not_todo)
k r40/r40-skill.js "    if (ST.err === 'old') return null;" ""
# CK94 SKILL 面板沒掛上(r40_skill_not_hooked)
k r40/r40-data.js "if (window.r40skill) skillHook(); else window.__r40skillHook = skillHook;" "if (window.r40skill) skillHook();"
# CK95 本人驗證窗丟掉頁面給的實話行(r40_owner_more_lines)
k r40/r40-owner.js ".concat(typeof more === 'function' ? more(first) : Array.isArray(more) ? more : [])" ""
# CK96 對話框的「/」不跟 SKILL 面板共用那一份(slash_not_shared_with_r40_skill)
k ws.js "    const PK = slShared();" "    const PK = null;"
# CK97 aibd 說 AIB 開的 AI 讀得到(seat_plugins)時,確認窗還寫「讀不到」(sk_words_ignore_seat_plugins;18992 6b18f27661)
k ws.js "const sp = typeof S !== 'undefined' && !!S && !!S.version && !!S.version.capabilities && S.version.capabilities.seat_plugins === true," "const sp = false,"
# CK98 r40 SKILL 面板同上(r40_skill_ignores_seat_plugins)
k r40/r40-skill.js "return !!(v && v.capabilities && v.capabilities.seat_plugins === true);" "return false;"
# CK99 清空在新 aibd 還逐筆刪(hist_clear_not_one_request;18992 18de1207aa keep_starred)
k ws.js "if (r && typeof r.kept === 'number') { if (r.backup === 'not_cleared') say(ctK('bk'), 'err'); return; } }" "}"
# CK100 舊 aibd 回 400 就停,不照逐筆刪(hist_clear_keeps_starred)
k ws.js "if (!(e && e.status === 400)) { say('沒清成:' + errText(e), 'err'); return; } }" "say('沒清成:' + errText(e), 'err'); return; }"
# CK101 新增技能擋名字少了清單裡已有的(r40_skill_new_bad_name_allowed;9ad07 12-15)
k r40/r40-skill.js "    if (ST.d && ST.d.list.some((x) => x.name === name)) return" "    if (false) return"
# CK102 驗證窗不對照 aibd 的 sha8(r40_skill_new_not_ws_flow)
k r40/r40-skill.js "a8 && a8 !== h ? '⚠️ 跟頁面上的 ' + h + ' 不一樣,按取消' : '啟用時' + truth(true, o.name)" "'啟用時' + truth(true, o.name)"
# CK103 沒存成窗不開回來,打的字丟掉(r40_skill_new_not_ws_flow)
k r40/r40-skill.js "      edOpen();" "      ED.busy = false;"
# CK104 主機列不照 reach.code 寫狀態(r40_host_rows;9ad07 R40_TODO lb.host)
k r40/r40-host.js "    if (c === 'ok') return ['● ' + (at ? '上次連得上 · ' + when(at) : '連得上'), 'ok'];" ""
# CK105 網站沒排在它所在的伺服器底下(r40_host_rows)
k r40/r40-host.js "const [s, c] = step(h), mine = sites.filter((x) => x.via === h.id);" "const [s, c] = step(h), mine = [];"
# CK106 「主機」那顆的驚嘆號不照真的連不上(r40_host_warn_not_real)
k r40/r40-host.js "for (const n of down) LBH.push([n, '連不上', 'bad', '', []]);" ""
# CK107 檢查連線的結果沒用上(r40_host_check_not_used)
k r40/r40-host.js "G.r = r && typeof r === 'object' ? r : null; G.t = Date.now();" "G.t = 0;"
# CK108 登記伺服器不擋網域名(r40_host_add_checks)
k r40/r40-host.js "    if (!ipOk(F.addr)) return WHY.host_addr_not_ip;" ""
# CK109 主機面板沒掛上(r40_host_not_hooked)
k r40/r40-data.js "if (window.r40host) hostHook(); else window.__r40hostHook = hostHook;" "if (window.r40host) hostHook();"
# CK110 安裝時間沒放進 VN(r40_upd_vn_not_real;9ad07 R40_TODO ver.at)
k r40/r40-upd.js "if (ST.VN) { const a = installedAt(v); if (a) ST.VN.at = a; }" ""
# CK111 aibd 說不亮(light none)也當有新版(r40_upd_light_rules)
k r40/r40-upd.js "['green', 'yellow'].includes(i.light) ? i.light : ''; if (!kind) return null;" "['green', 'yellow'].includes(i.light) ? i.light : 'green';"
# CK112 發版頁網址不核形狀(r40_upd_dialog_not_ws)
k r40/r40-upd.js "url: typeof i.url === 'string' && UPD_URL.test(i.url) ? i.url : ''" "url: typeof i.url === 'string' ? i.url : ''"
# CK113 升級不走本人驗證 / 不問 update_status(r40_upd_apply_flow)
k r40/r40-upd.js "paint(); poll(D, 450); }" "paint(); }"
# CK114 升級窗沒換成真的(r40_upd_not_hooked)
k r40/r40-data.js "upDlg = window.r40upd.dlg;" ""
# CK115 GitHub 面板沒寫「—」、假裝已連(r40_gh_rows;9ad07 R40_TODO lb.gh)
k r40/r40-gh.js $'<span class="st dim">${todo(\'lb.gh.repo\')}</span>' '<span class="st ok">● 已連</span>'
# CK116 倉名不先正規化(r40_gh_repo_name_not_ws)
k r40/r40-gh.js $'const norm = (v) => String(v || \'\').replace(REPO_DASH, \'-\')' $'const norm = (v) => String(v || \'\').replace(/^$/, \'-\')'
# CK117 權杖留在輸入框(r40_gh_token_kept)
k r40/r40-gh.js "let token = String(inp.value || '').trim(); inp.value = '';" "let token = String(inp.value || '').trim();"
# CK118 GitHub 面板沒掛上(r40_gh_not_hooked)
k r40/r40-data.js "if (window.r40gh) ghHook(); else window.__r40ghHook = ghHook;" "if (window.r40gh) ghHook();"
# CK119 權限頁的開關不照這一位現在的權限(r40_perm_not_real;9ad07 R40_TODO perm.switch)
k r40/r40-perm.js "const known = AIBD.includes(k), on = !!(N && known && N.items[k])," "const known = AIBD.includes(k), on = true,"
# CK120 底不同的模板也能按(r40_perm_templates)
k r40/r40-perm.js "const no = diff && !canSw();" "const no = false;"
# CK121 套用後說已生效、不照 aibd 回的(r40_perm_apply)
k r40/r40-perm.js "if (r && r.pending_restart) return tr(" "if (false) return tr("
# CK122 存常用不擋模式名(r40_perm_save)
k r40/r40-perm.js "|| Object.values(MODE).includes(nm) ||" "||"
# CK123 權限頁沒換成真的(r40_perm_not_hooked)
k r40/r40-data.js "perm = window.r40perm.open;" ""
# CK124 重點色不照存的那一個亮(r40_look_body;9ad07 R40_TODO theme.more)
k r40/r40-look.js $'\'dark\')) : L.accent;' $'\'dark\')) : \'gold\';'
# CK125 重點色沒寫到 <html>(reason: r40_look_body —— 第一個條件就讀 root.dataset.accent === 'blue';r45_look_builtin_unchanged 也讀 data-accent。r40_look_apply 守的是下一把的「換回金色要拿掉」)
k r40/r40-look.js "if (P.accent) h.dataset.accent = P.accent; else delete h.dataset.accent;" ""
# CK125b 換回金色(預設)時 <html> 留著舊的 data-accent,畫面還是藍(reason: r40_look_apply —— _apply({accent:'gold'}) 之後 'accent' 不能還在 dataset;9ad07 TOOL-page-knife-own 12-18 原本 CK125 點這條但它不紅)
k r40/r40-look.js "if (P.accent) h.dataset.accent = P.accent; else delete h.dataset.accent;" "if (P.accent) h.dataset.accent = P.accent;"
# CK126 對話框不跟外框換(r40_look_frame_follows)
k r40/r40-look.js "addEventListener('storage', (e) => { if (e.key === KEY) { apply(read()); paint(); } });" ""
# CK127 藍沒換 --gold(r40_look_css)
k r40/r40-extra.css ":root[data-accent=blue]{--gold:#4da6ff;" ":root[data-accent=blue]{--x:#4da6ff;"
# CK128 佈景面板沒掛上(r40_look_not_hooked)
k r40/r40-data.js "if (window.r40look) lookHook(); else window.__r40lookHook = lookHook;" "if (window.r40look) lookHook();"
# CK129 收回網站鑰匙不先問一次(r40_host_take_asks;9ad07 (6) 站容器收回)
k r40/r40-host.js "    if (ST.rdel === c.id) return" "    if (false) return"
# CK130 收回不走本人驗證 / 不送 id(r40_host_take_flow)
k r40/r40-host.js "const r = await window.r40owner.act('managed_host_remove', { id }," "const r = await window.r40owner.act('managed_host_remove', {},"
# CK131 收回沒成功不照 ws.js 說原因(r40_host_take_why)
k r40/r40-host.js "ST.msg = '沒有拿掉:' + ((window.r40owner.said(e)) || RM_WHY[c] || c || '連不上');" "ST.msg = '沒有拿掉:' + (c || '連不上');"
# CK132 Ez2 主機那一行沒有打開整頁的鈕(r40_host_ez_full;9ad07 (6) 走 A)
k r40/r40-host.js "const ezLink = (t) => (has('ez2_host_list') || has('ez2_host_add') ?" "const ezLink = (t) => (false ?"
# CK133 整頁沒放 Ez2 那一框(r40_host_ez_full)
k r40/r40-host.js "<iframe class=\"r40ezf\" data-r40ezf title=\"Ez2 主機\" src=\"ez2.html\"></iframe>" ""
# CK134 ez2.html 的 ws.js 不只畫 Ez2 那一盒(r40_ez_page)
k ws.js "  const R40_EZ = R40_FRAME && document.documentElement.dataset.part === 'ez2';" "  const R40_EZ = false;"
# CK135 打開整頁不接 Ez2 那一框(r40_ez_page)
k r40/r40-data.js "if (k === 'host') window.r40host.full();" ""
# CK141 藍沒配 39ac5 的 --gold3(r40_look_accent_set;9ad07 佈景補色)
k r40/r40-extra.css "#4da6ff;--gold2:#8ac2ff;--gold3:#3596e7;" "#4da6ff;--gold2:#8ac2ff;"
# CK142 小工具列的框線寫死金色(r40_look_accent_set)
k r40/widgets/r40-widgets.css ".cbadd,.hb .hbadd{font:inherit;color:inherit;background:none;border:1px dashed var(--gold3,#c9982f);" ".cbadd,.hb .hbadd{font:inherit;color:inherit;background:none;border:1px dashed #c9982f;"
# CK143 舊頁帳號框的幾位在用不照 seat_running 數(ar_using_seat_running;9ad07 12-15 舊頁客戶還在用)
k ws.js "    if (SR && typeof SR === 'object' && Object.keys(SR).length) return Object.values(SR).filter((v) => v === a.id || (a.first && v === pv + ':first')).length;" "    if (false) return 0;"
# CK144 停用確認的在用位數不照 seat_running(ar_using_seat_running)
k ws.js "      const using = arUsing(pv, a);" "      const using = Number(a.seats_using) > 0 ? Number(a.seats_using) : 0;"
# CK145 r40 幾位在用不照 seat_running 數(r40_acct_using_seat_running)
k r40/r40-acct.js "    if (SR) return Object.values(SR).filter((v) => v === a.id || (a.first && v === pv + ':first')).length;" "    if (false) return 0;"
# CK146 又多一條獨立的線(r40_widget_one_bar;Andy 12-15 只留一條)
k r40/widgets/r40-widgets.js "    arrow.after(lineEl, bar, fixEl, add);" "    (window.__dlg.hd).append(lineEl, bar, fixEl, add);"
# CK147 曲線格讀不到還出現(r40_widget_unreadable_shown;CPU 讀不到不掛)
k r40/widgets/r40-widgets.js "(!!gText(k) && gText(k) !== '—') : !!gText(k)), warn:" "(!!gText(k) && gText(k) !== '—') : true), warn:"
# CK148 收起時收合段照樣畫(r40_widget_unreadable_shown)
k r40/widgets/r40-widgets.js "ln = open ? P.line.filter((id) => shows(id) && !lit.includes(id)) : [];" "ln = P.line.filter((id) => shows(id) && !lit.includes(id));"
# CK149 箭頭不記住(r40_widget_place)
k r40/widgets/r40-widgets.js "  function setOpen(on) { if (P.open === on) return; P.open = on; save(); paint(); }" "  function setOpen(on) { if (P.open === on) return; P.open = on; paint(); }"
# CK150 拖完放開又開出曲線面板(r40_widget_drag_zones)
k r40/widgets/r40-widgets.js "if (drag.moved && e.target.closest && e.target.closest('.gs,.cbpal')) { e.stopPropagation(); e.preventDefault(); }" "if (false) { }"
# CK151 原本只收曲線的 ＞ 還在(r40_widget_one_bar)
k r40/widgets/r40-widgets.css ".gs>.gf,.gs>.gw{display:none}" ".gs>.gw{display:none}"
# CK152 上下月的格子又被 ws.css 的 .o 蓋成灰色圓(r40_widget_cal_look;Andy 12-15 行事曆定稿)
k r40/widgets/r40-widgets.css ".cbcaldlg .ez2cal-c,.cbcaldlg .ez2cal-c.o{border:0;" ".cbcaldlg .ez2cal-c{border:0;"
# CK153 今天整格紅(r40_widget_cal_look)
k r40/widgets/r40-widgets.css ".cbcaldlg .ez2cal-c.today{background:var(--cbtint);box-shadow:inset 0 0 0 2px var(--gold,#e8b93a)}" ".cbcaldlg .ez2cal-c.today{box-shadow:inset 0 0 0 2px var(--gold,#e8b93a)}"
# CK154 過了的恢復日也標(r40_widget_cal_keys)
k r40/widgets/r40-widgets.js "const u = Number(a.limited_until); if (u > nowS) back.push(" "const u = Number(a.limited_until); if (u > 0) back.push("
# CK155 沒有 Key 也標每月歸零(r40_widget_cal_keys_no_key)
k r40/widgets/r40-widgets.js "    if (CAL.key && d === 1) L.push(" "    if (d === 1) L.push("
# CK156 點沒紀錄的日子什麼都不寫(r40_widget_cal_day)
k r40/widgets/r40-widgets.js "    if (!L.length) box.append(el('div', 'cbnone', '這一天沒有紀錄'));" ""
# CK157 照搬那支沒開日子標記的口(r40_widget_cal_hooks)
k r40/widgets/calendar.js "if (opt.mark) { const mk = opt.mark(yy, mm, dd) || [];" "if (false) { const mk = [];"
# CK158 舊 aibd 沒有 cpu 欄位也當有(r40_cpu_from_host;18992 709f361cbb)
k r40/r40-chat-data.js "      } else RES.cpuOn = false;" "      } else RES.cpuOn = true;"
# CK159 used_pct 是 null 也加一個點(畫成 0)(r40_cpu_from_host)
k r40/r40-chat-data.js "if (Number.isFinite(v)) resPush('cpu'," "if (true) resPush('cpu',"
# CK160 第一次有點不請外框重畫(CPU 那格永遠沒曲線)(r40_cpu_from_host)
k r40/r40-chat-data.js "parent.postMessage({ r40resfill: 1 }, location.origin);" "void 0;"
# CK161 外框不轉 {res}(r40_cpu_refill)
k r40/r40-data.js "CW.f.contentWindow.postMessage({ res: (r && r.value) || 'real' }, location.origin); }" "}"
# CK162 limited_until 還沒到但 state ok 的那組照樣寫剩幾 %(r40_acct_held_is_limit;9ad07 12-15 到上限照實)
k r40/r40-acct.js "if (a.state === 'limit' || left === 0 || Number(a.limited_until) > nowS) {" "if (a.state === 'limit' || left === 0) {"
# CK163 舊頁把 regain 還沒到的那組寫成待命(ar_held_is_limit)
k ws.js "if (a && a.state === 'ok' && Number(a.limited_until) > nowS) a.state = 'limit'; return L; }" "return L; }"
# CK164 沒有 /api/v1/budget 就不讀 /api/v1/thermal(溫度讀不到)(r40_temp_from_thermal;9ad07 12-15)
k r40/r40-chat-data.js "    if (!budgetOk && thermOk) {" "    if (false) {"
# CK165 溫度顏色不照 aibd 等級(r40_widget_temp_warn_is_hint)
k r40/widgets/r40-widgets.css ".gs .cbc[data-tl=\"2\"] .g{--gc:#ff6257}" ".gs .cbc[data-tl=\"2\"] .g{}"
# CK166 以前存的 🌡 溫度沒併進曲線那格(r40_widget_bad_prefs)
k r40/widgets/r40-widgets.js "(x === 'temperature' ? 'g:temp' : x)" "x"
# CK167 藍沒配 39ac5 的膠囊底 --gold-cap(頁籤 / 小工具列底還是金棕)(r40_look_accent_set;9ad07 12-15 佈景變數 dd2e56014)
k r40/r40-extra.css "#01182d;--gold-hov:#132435;--gold-cap:#0a1218;" "#01182d;--gold-hov:#132435;"
# CK168 綠沒配 --gold-arrow(▲ 還是金色)(r40_look_accent_set)
k r40/r40-extra.css ";--gold-arrow:#68d39a}" "}"
# CK169 淺色藍的深字沒換(還是深金)(r40_look_css)
k r40/r40-extra.css "#fff;--gold-ink:#fff;--gold-tx:#1a56a8}" "#fff;--gold-ink:#fff}"
# CK170 算力來源小標不照實際上色(到上限 / 快用完也畫綠)(r40_src_tag_kinds;9ad07 SPEC-host-plugin-seat-source A)
k r40/r40-src.js "const st = atLimit(a) ? 'lim' : away || nearLimit(a) ? 'warn' : 'ok';" "const st = 'ok';"
# CK171 讀不到這一席的來源還留一個空小標的位子不藏(r40_src_unknown_hidden)
k r40/r40-src.js 'if (!x) return `<span class="r40src" data-r40src="${esc(id)}" hidden></span>` + bdg(id);' $'if (!x) return \'<span class="r40src"></span>\' + bdg(id);'
# CK172 指定那組到上限、暫用下一組不出警告色(r40_src_pinned_away)
k r40/r40-src.js "const away = !!P && (P.state === 'pin_full' || P.state === 'pin_gone');" "const away = false;"
# CK173 選「預設」不送 id:null(r40_src_pin_act;18992 seat_acct_pin)
k r40/r40-src.js "ids ? { ids } : { id: id || null }" "ids ? { ids } : { id }"
# CK176 aibd 說 level full 還畫成能用(r40_src_level)
k r40/r40-src.js "const atLimit = (a) => a.level ? a.level === 'full' || " "const atLimit = (a) => a.level ? false || "
# CK185 有 level 還自己用 % 算顏色(r40_src_level_only;9ad07 12-15「有 level 就用 level」)
k r40/r40-src.js "const nearLimit = (a) => { if (a.level) return a.level === 'near'; " "const nearLimit = (a) => { if (a.level === 'near') return true; "
# CK174 點兩下小標漏給頭像(打開本席)(r40_src_click_eaten)
k r40/r40-src.js "  for (const k of ['click', 'dblclick', 'pointerdown', 'mousedown']) window.addEventListener(k, onClick, true);" "  window.addEventListener('click', onClick, true);"
# CK175 外框沒載 r40-src.js(r40_src_hooked)
k r40/r40-data.js "sc.src = 'r40-src.js';" "sc.src = '';"
# CK177 主機外掛自己 fetch(沒走 ctx;規格 §7 狗糧)(r40_host_plugin_only_ctx;9ad07 SPEC-host-plugin-seat-source B)
k r40/widgets/aib-host/aib-host.js "const S = window.__r40Slots; if (!S) return;" "const S = window.__r40Slots; if (!S) return; fetch('/api/v1/x');"
# CK178 共用 rAF 不限 30 fps(r40_hostbar_one_raf;效能守則 4)
k r40/widgets/r40-slots.js "if (t - rafLast >= 33) {" "if (true) {"
# CK179 狀態燈改回每格改 SVG 屬性(會重新排版)(r40_hostbar_anim_compositor;效能守則 5;r45 風扇拿掉後 39ac5 改錨在狀態燈)
k r40/widgets/aib-host/aib-host.js "for (const e of A.lamps) e.style.opacity = lo;" "for (const e of A.lamps) e.setAttribute('opacity', lo);"
# CK180 連不上的主機不畫成暗灰(r40_host_states)
k r40/widgets/aib-host/aib-host.js "(!h || h.state === 'offline' ? 'off' :" "(!h ? 'off' :"
# CK181 「確認清理」假裝能按(真的刪還沒接上)(r40_host_clean_not_faked)
k r40/widgets/aib-host/aib-host.js "data-hpl=\"clean\" disabled title" "data-hpl=\"clean\" title"
# CK182 ctx.act 不擋清單外的動作(r40_hostbar_ctx_rules;規格 §3.1)
k r40/widgets/r40-slots.js "if (!perm.includes(type)) return Promise.reject(" "if (false) return Promise.reject("
# CK183 小工具列不載插槽(主機列不出現)(r40_hostbar_loaded)
k r40/widgets/r40-widgets.js "sl.src = 'widgets/r40-slots.js';" "sl.src = '';"
# CK184 極光顏色每一格都換(沒分段)(r40_host_aurora_steps)
k r40/widgets/aib-host/aib-host.js "const t = Math.round(Math.min(1, ld / 100) * 20) / 20, f = (x) => Math.round(x);" "const t = Math.min(1, ld / 100), f = (x) => x;"
# CK186 不認得的 why 碼直接印給人看(r40_host_r4_shapes;18992 r4 §8)
k r40/widgets/aib-host/aib-host.js "return h.kind === 'ez2' ? String(w) : ''; };" "return String(w); };"
# CK187 門檻還帶主機送(全機一份，不帶 host)(r40_host_limits_global)
k r40/widgets/aib-host/aib-host.js "ctx.act('host_limits_get', {})" "ctx.act('host_limits_get', { host: k })"
# CK188 心跳只送一次，不在 45 秒內重送(r40_hostbar_watch;plugin_watch)
k r40/widgets/r40-slots.js "if (vis) w.t = setTimeout(() => beat(id), 40000);" "if (vis) w.t = 0;"
# CK189 還沒有讀數(waiting)畫成正常(r40_host_states)
k r40/widgets/aib-host/aib-host.js "h.state === 'waiting' ? 'wait' : " ""
# CK190 外掛權限字缺 hosts.read(plg_perm_four_lang)
k ws.js "'hosts.read': '讀其他主機的狀態', " ""
# CK191 要看一眼(🟠)的也預設勾(r40_space_local_panel)
k r40/widgets/r40-space.js "if (x && x.id && !x.in_use && !x.done && lv(x.level) <= 2) S.pick[String(x.id)] = true;" "if (x && x.id && !x.in_use && !x.done && lv(x.level) <= 3) S.pick[String(x.id)] = true;"
# CK192 不能清(🔴)的還能勾(r40_space_local_panel)
k r40/widgets/r40-space.js "off = x.in_use || x.done || l === 4;" "off = x.in_use || x.done;"
# CK193 沒勾停席也能勾接續(r40_acct_disable_rejoin_gate;afb95 / 18992 1493ca73d9)
k r40/r40-acct.js "const canRe = !!(D && D.rejoin_can) && z.stop;" "const canRe = !!(D && D.rejoin_can);"
# CK194 確認窗沒照 dry 的 said 逐行印(r40_acct_disable_dry;afb95 N2)
k r40/r40-acct.js $'      : said.map((l) => `<p>${esc(l)}</p>`).join(\'\')' $'      : \'\''
# CK195 停用後手上有測試機的席沒顯眼列出(r40_acct_disable_flow;18992 q_616e 1)
k r40/r40-acct.js '${ST.lease && ST.lease.length ? ' '${false ? '
# CK196 開席錯誤 account_book_unread 沒有字(open_why_account_book_unread)
k ws.js "    account_book_unread: ['讀不到帳號紀錄,這次沒開席', " "    account_book_unread_x: ['讀不到帳號紀錄,這次沒開席', "
# CK197 讀回的不是 png / jpeg / webp / gif(例:SVG)也照畫(r40_media_read;COUNCIL 5 條件 E)
k r40/r40-chat-data.js 'if (!/^image\/(png|jpeg|webp|gif)$/.test(b.type))' 'if (!/^image\//.test(b.type))'
# CK198 同一張圖讀兩次(r40_media_read)
k r40/r40-chat-data.js "    if (MSTATE.get(id) !== 'wait') return; MSTATE.set(id, 'load');" "    MSTATE.set(id, 'load');"
# CK199 圖被收回(404 media_not_found)沒說「這張圖已經不在了」(r40_media_read)
k r40/r40-chat-data.js "r.status === 404 && c === 'media_not_found' ? IMG_GONE" "false ? IMG_GONE"
# CK200 貼文的 media_meta 沒讀(單張圖照固定格,不是真實比例;r40_media_ratio,9ad07 12-16)
k r40/r40-chat-data.js "metaOf(p.media_meta); m.imgs" "m.imgs"
# CK201 長寬比算反(r40_media_ratio)
k r40/r40-chat-data.js "return r >= 1 ? [max, Math.max(min, Math.round(max / r))]" "return r < 1 ? [max, Math.max(min, Math.round(max / r))]"
# CK202 停用後「誰拿著測試機」讀 /api/v1/hosts 的 owner,不是 seat(r40_acct_disable_flow,18992 12-16)
k r40/r40-acct.js "const o = h && bare(h.seat);" "const o = h && bare(h.owner);"
# CK203 卡住提醒在門檻內就亮(r40_stuck_judge;COUNCIL-r40-chat-next6 2 條件 B)
k r40/widgets/stuck-alert/stuck-alert.js "if (!base || now - base < th) return null;" "if (!base) return null;"
# CK204 撞到額度上限沒亮(r40_stuck_judge)
k r40/widgets/stuck-alert/stuck-alert.js "if (lim) return { level: 'alert'" "if (false && lim) return { level: 'alert'"
# CK205 亮的角標沒有原因字(r40_stuck_judge)
k r40/widgets/stuck-alert/stuck-alert.js "glyph: '!', title: '開不起來' }" "glyph: '!', title: '' }"
# CK206 角標的 title 當 HTML 放(r40_badge_frame;規格 r5 §2.3)
k r40/widgets/r40-badge.js "'<': '&lt;'" "'<': '<'"
# CK207 卡住提醒自己開計時器(r40_stuck_no_own_timer;規格 r5「不准自己開計時器」)
k r40/widgets/stuck-alert/stuck-alert.js "const off2 = ctx.minute(run);" "const off2 = ((t) => () => clearInterval(t))(setInterval(run, 60000));"
# CK208 角標樣子沒變也重畫(r40_badge_frame;閒置 0 次重畫)
k r40/widgets/r40-badge.js "if (e.innerHTML !== h) { e.innerHTML = h; n++; }" "{ e.innerHTML = h; n++; }"
# CK209 第三方也能掛 seat-badge(r40_badge_frame;r5 只給第一方)
k r40/widgets/r40-badge.js "if (!d || !BUILTIN.includes(d.id) || d.slot !== 'seat-badge'" "if (!d || d.slot !== 'seat-badge'"
# CK210 重新整理後不讀 acct_list 的 lease_left(r40_acct_lease_after_reload;18992 d6151f7da9)
k r40/r40-acct.js "if (a && Array.isArray(a.lease_left)) for" "if (a && Array.isArray(a.lease_left_x)) for"
# CK211 lease_left 的席對不到測試機也列(r40_acct_lease_after_reload;對不到就不顯示)
k r40/r40-acct.js "return h.length ? leaseLine(x, h) : '';" "return leaseLine(x, h);"
# CK212 本人確認改用登入密碼不用先看說明(r40_set_owner_method;舊頁 omSet 照舊要按兩次)
k r40/r40-set.js "else if (set && m === 'biometry' && O.ask) act =" "else if (false) act ="
# CK213 Windows 本人確認方式沒寫去哪改(r40_set_owner_method)
k r40/r40-set.js "if (m === 'windows_hello') now += OM.winHow;" "if (false) now += OM.winHow;"
# CK214 別頁改本人確認方式被擋沒說只有內建頁能改(r40_set_owner_method)
k r40/r40-set.js "page_only: 'pageOnly' };" "page_only_x: 'pageOnly' };"
# CK215 設定頁沒接 r40-set 那一塊(r40_set_wiring;產生器規則 S32)
kp tools/r40-split.mjs "'S32');" "'S32x');"
# CK216 自動接續上限收 100 次(r40_set_next_auto;aibd 只收 0–99)
k r40/r40-set.js "const naOk = (n) => Number.isInteger(n) && n >= 0 && n <= 99;" "const naOk = (n) => Number.isInteger(n) && n >= 0;"
# CK217 自動接續上限打開時沒有次數格(r40_set_next_auto)
k r40/r40-set.js "const num = on ? " "const num = false ? "
# CK218 別頁改自動接續上限被擋沒說只能在這台改(r40_set_next_auto)
k r40/r40-set.js "N.off = codeOf(e) === 'page_only'; }" "N.off = false; }"
# CK219 AI 互傳上限檔位跟數字對不上也照畫(r40_set_talk_limit;舊頁 tlTake 不猜)
k r40/r40-set.js "if (!c || !rd || (r.level === 'off') !== (n === null)) return null;" "if (!c || !rd) return null;"
# CK220 AI 互傳上限沒寫整艙與 40 輪仍在(r40_set_talk_limit)
k r40/r40-set.js "esc(TLW.keep.replace('{c}'" "esc(''.replace('{c}'"
# CK221 AI 互傳上限送不認得的檔位(r40_set_talk_limit)
k r40/r40-set.js "if (TL.busy || !has(TL_SET) || !TL_LV.includes(level)) return;" "if (TL.busy || !has(TL_SET)) return;"
# CK222 結束 AIB 沒先開警告窗就送(r40_set_quit;舊頁 aqGo 要先看過說明)
k r40/r40-set.js "if (Q.busy || !Q.ask || !has(AQ_ACT)) return;" "if (Q.busy || !has(AQ_ACT)) return;"
# CK223 結束 AIB 沒收到回答也說「已結束」並關頁(r40_set_quit;要寫「可能已經結束」、不關頁)
k r40/r40-set.js "if (done) aqEnd(false, false); else if (lost) aqEnd(false, true);" "if (done || lost) aqEnd(false, false);"
# CK224 結束後沒告訴同一台其他 AIB 分頁(r40_set_quit)
k r40/r40-set.js "if (!fromOther && typeof BroadcastChannel === 'function')" "if (false && typeof BroadcastChannel === 'function')"
# CK225 開預覽沒帶 sha256(同意沒綁這一版;r40_set_previews)
k r40/r40-set.js "sha256: String(x.sha256 || ''), consent: true, idempotency_key: idem() }, '開預覽「'" "consent: true, idempotency_key: idem() }, '開預覽「'"
# CK226 關預覽沒先講會停幾席(r40_set_previews)
k r40/r40-set.js '`裡面開著的 ${n} 席會全部停下`' $'\'裡面開著的席會全部停下\''
# CK227 預覽區自己也畫預覽清單(r40_set_previews)
k r40/r40-set.js "if (PV.zone || !PV.L) return '';" "if (!PV.L) return '';"
# CK228 開著的預覽也能下架(r40_set_previews)
k r40/r40-set.js "if (x.running) { PV.msg = { bad: true, text: '先關掉再下架' }; return repaint(); }" "if (false) { return repaint(); }"
# CK229 打開預覽的網址不核是不是本機(r40_set_previews)
k r40/r40-set.js "const openTab = (u) => { if (u && LOCAL.test(u))" "const openTab = (u) => { if (u)"
# CK230 外掛設定沒帶 expected_revision(r40_plug_settings;18992 plugin_settings 要帶)
k r40/r40-plug.js "{ type: 'plugin_settings_set', id, expected_revision: P.d.revision, patch }" "{ type: 'plugin_settings_set', id, patch }"
# CK231 外掛設定範圍外也送(r40_plug_settings)
k r40/r40-plug.js "if (!psOk(f, v)) { P.msg" "if (false) { P.msg"
# CK232 外掛設定 409 沒重讀(r40_plug_settings)
k r40/r40-plug.js "if (c === 'revision_conflict') await psLoad(id);" "if (false) await psLoad(id);"
# CK233 改好設定沒叫外掛重讀(r40_plug_settings)
k r40/r40-plug.js "if (window.r40badge && window.r40badge.reload) window.r40badge.reload(id);" "if (false) window.r40badge.reload(id);"
# CK234 結束 AIB 的 health 迴圈沒擋重複進入(r40_set_quit_once;afb95 REVIEW-batch-1216 N3)
k r40/r40-set.js "if (Q.asking) return;" ";"
# CK235 seat-watch 讀不到(403)沒告訴外掛,當成沒資料(r40_stuck_unreadable;規格 r6 §7)
k r40/widgets/r40-badge.js "W.err = e && e.status === 404 ? null : { code: 'unreadable', status: (e && e.status) || 0 };" "W.err = null;"
# CK236 卡住提醒讀不到時不標,畫成沒卡住(r40_stuck_unreadable)
k r40/widgets/stuck-alert/stuck-alert.js "ctx.badge.all(err ? {" "ctx.badge.all(false ? {"
# CK237 整個外掛一個角標沒畫到每個頭像(r40_stuck_unreadable)
k r40/widgets/r40-badge.js "if (M.has('*')) { out.push(M.get('*'));" "if (false) { out.push(M.get('*'));"
# CK238 舊 aibd(404)也標讀不到(r40_stuck_unreadable)
k r40/widgets/r40-badge.js "e.status === 404 ? null" "false ? null"
# CK239 卡住提醒的串流沒帶 types,別種事件也收(r40_badge_stream_types;18992 f48c3b72bf)
k r40/widgets/r40-badge.js "let r = await open(W.old ? STREAM_OLD : STREAM_NEW);" "let r = await open(STREAM_OLD);"
# CK240 回 400 沒退回只帶 cursor 的寫法(r40_badge_stream_types)
k r40/widgets/r40-badge.js "if (!W.old && r.status === 400) { W.old = true; r = await open(STREAM_OLD); }" "if (false) { W.old = true; }"
# CK241 退回舊寫法後重連又先試新的(r40_badge_stream_types)
k r40/widgets/r40-badge.js "await open(W.old ? STREAM_OLD : STREAM_NEW)" "await open(STREAM_NEW)"
# CK242 串流改用 from=now:舊 aibd 忽略它、從 0 重播全部(r40_badge_stream_types)
k r40/widgets/r40-badge.js "STREAM_NEW = '/api/v1/events/stream?cursor=9007199254740991&types=seat.watch'" "STREAM_NEW = '/api/v1/events/stream?types=seat.watch&from=now'"
# CK243 卡住提醒自己讀時鐘(r40_stuck_no_own_timer;規格 r6 §2.3,aeb5c 測試座)
k r40/widgets/stuck-alert/stuck-alert.js "if (now) last = now; now = last;" "now = now || Date.now();"
# CK244 搬到 aibd 之後沒刪瀏覽器的 key(r40_widget_prefs_aibd;9ad07 12-16 page_prefs chatbar / wx)
k r40/widgets/r40-widgets.js "try { await pfPut(n, was); take(was); lsDrop(keys); }" "try { await pfPut(n, was); take(was); }"
# CK245 新 aibd 版面還寫 localStorage(r40_widget_prefs_aibd)
k r40/widgets/r40-widgets.js "const save = () => { if (PF.chatbar.srv) return pfSave(" "const save = () => { if (false) return pfSave("
# CK246 新 aibd 天氣城市還寫 localStorage(r40_widget_prefs_aibd)
k r40/widgets/r40-widgets.js "WXP[k] = id; if (PF.wx.srv) return pfSave(" "WXP[k] = id; if (false) return pfSave("
# CK247 aibd 已經有了,這台的舊 key 沒刪(r40_widget_prefs_aibd)
k r40/widgets/r40-widgets.js "{ take(j.value); lsDrop(keys); return true; }" "{ take(j.value); return true; }"
# CK248 存的時候 409 沒重讀 revision(r40_widget_prefs_aibd)
k r40/widgets/r40-widgets.js "F.rev = (await pfGet(n)).revision; return pfPut(n, value);" "throw e;"
# CK249 讀不到(舊 aibd)也當成新路,不存瀏覽器(r40_widget_prefs_aibd)
k r40/widgets/r40-widgets.js "try { j = await pfGet(n); } catch (e) { return false; }" "try { j = await pfGet(n); } catch (e) { j = { value: {}, revision: 0 }; }"
# CK250 主機列搬到 aibd 之後沒刪瀏覽器的 key(r40_hostbar_prefs_aibd;9ad07 12-16 page_prefs hostbar)
k r40/widgets/r40-slots.js "try { await pfPut(was); lsDrop(); }" "try { await pfPut(was); }"
# CK251 新 aibd 主機列還寫 localStorage(r40_hostbar_prefs_aibd)
k r40/widgets/r40-slots.js "if (PF.srv) return pfSave(Object.assign({ open: P.open," "if (false) return pfSave(Object.assign({ open: P.open,"
# CK252 aibd 已經有了,這台的舊 key 沒刪(r40_hostbar_prefs_aibd)
k r40/widgets/r40-slots.js "{ take(j.value); lsDrop(); return true; }" "{ take(j.value); return true; }"
# CK253 存的時候 409 沒重讀 revision(r40_hostbar_prefs_aibd)
k r40/widgets/r40-slots.js "PF.rev = (await pfGet()).revision; return pfPut(value);" "throw e;"
# CK254 舊 aibd 被當成新路(r40_hostbar_prefs_aibd)
k r40/widgets/r40-slots.js "try { j = await pfGet(); } catch (e) { return false; }" "try { j = await pfGet(); } catch (e) { j = { value: {}, revision: 0 }; }"
# CK255 重點色、字大小不搬的決定沒記在 R40_TODO(r40_todo_look_sync;9ad07 12-16)
k r40/r40-data.js "    'look.sync': {" "    'look.syncx': {"
# CK256 核准送的不是畫面上那份 sha(r40_skill_accept;18992 技能「甲」skill_accept 綁按下那一刻的雜湊)
k r40/r40-skill.js "await ST.act({ type: 'skill_accept', name: x.name, sha: OK.sha });" "await ST.act({ type: 'skill_accept', name: x.name });"
# CK257 核准窗沒列刪掉的檔(r40_skill_accept)
k r40/r40-skill.js "for (const p of O.keys()) out.push(['刪掉', p]);" ";"
# CK258 409 skill_changed 沒重讀、沒請人再看(r40_skill_accept)
k r40/r40-skill.js "if (c === 'skill_changed') { okClose();" "if (false) { okClose();"
# CK259 same 也標「看過,帶進席」(r40_skill_accept)
k r40/r40-skill.js "ok = cs === 'newer' || cs === 'new'" "ok = !!cs"
# CK260 打開技能沒帶 sha(r40_skill_accept;9ad07 定 2)
k r40/r40-skill.js "if (on && carryOf(x)) b.sha = x.carry.now_sha;" ";"
# CK261 核准走了本人驗證(r40_skill_accept;Andy 原話:本人頁按一下就進席)
k r40/r40-skill.js "await ST.act({ type: 'skill_accept'," "await window.r40owner.act('skill_accept', {}, ''), await ST.act({ type: 'skill_accept',"
# CK262 格名字色不推到 4.5:1(r40_slotpal_contrast;9ad07 DESIGN-r40-ai-slots §4)
k r40/r40-slotpal.js "while (worst(text) < AIM && k < 1)" "while (false)"
# CK263 只對一種底算對比(r40_slotpal_contrast)
k r40/r40-slotpal.js "under: ['#f4f5f7', '#ffffff'], alpha: 0.16" "under: ['#ffffff'], alpha: 0.16"
# CK264 透明度超出 14–20%(r40_slotpal_contrast)
k r40/r40-slotpal.js "under: ['#0c0d10', '#15171c'], alpha: 0.18" "under: ['#0c0d10', '#15171c'], alpha: 0.3"
# CK265 自訂色分不出來也不提示(r40_slotpal_custom)
k r40/r40-slotpal.js "if (d.tileVsUnder < 1.08) w.push(" "if (false) w.push("
# CK266 會動的圖示沒有 reduced-motion 停動畫(r40_slotpal_icons)
k r40/r40-slotpal.js "@media (prefers-reduced-motion:reduce){*{animation:none!important}}" ""
# CK267 圖示線條色不核就放進 SVG(r40_slotpal_icons)
k r40/r40-slotpal.js "const c = typeof color === 'string' && HEX.test(color) ? color : '#e9e6dc';" "const c = String(color);"
# CK268 「AI 在做什麼」那排沒有卡住提醒的角標位子(r40_rooms_badge)
#   這把切的是產生出來的 dist,先撞到 r40_regen_equals_dist。源頭驗法(b58db 12-16):把 r40-chat.mjs C30 的替換字改成不插角標 → 跑 r40-chat.mjs 重產 → r40-regen 回 ok → ws-static 紅的只有 r40_rooms_badge(驗完還原)
k r40/chat-room40.js "b.append(i,c);{const g=window.parent.r40badge&&window.parent.r40badge.html(s.id);if(g)b.insertAdjacentHTML('beforeend',g)}" "b.append(i,c);"
# CK269 角標沒對齊頭像格(r40_rooms_badge)
k r40/r40-extra.css ".rmb>.r40bdg{right:calc(50% - var(--d) / 2 - 6px);top:-5px}" ""
# CK270 打「遇事不決」又跳回「還沒接上」(r40_council_start_says_todo)
k r40/r40-chat-data.js "if (/遇事不決/.test(body || '')) { cnOpen(String(body || '').trim(), imgs.length); return; }" "if (/遇事不決/.test(body || '')) say();"
# CK271 每按一次「開始」換一個 idem_key(重送開兩場)(r40_council_body)
k r40/r40-chat-data.js "summarizer: full(sum), idem_key: CN.idem };" "summarizer: full(sum), idem_key: cnId() };"
# CK272 一次請 8 位也送(r40_council_limits)
k r40/r40-chat-data.js "if (who.length < CN_MIN || who.length > CN_MAX) return cnMsg(" "if (!who.length) return cnMsg("
# CK273 不是成員時不補就放棄(r40_council_errors)
k r40/r40-chat-data.js "if (e && e.code === 'not_a_member') { MEM.clear(); await openThread(SE); b.thread_id = tid; r = await act(b); } else throw e;" "throw e;"
# CK274 取消就把打的字丟掉(r40_council_cancel_loses_text)
k r40/r40-chat-data.js "if (back && v) { const i = document.getElementById('inp');" "if (false) { const i = document.getElementById('inp');"
# CK275 結論卡不分「同意了 / 要改 / 不改」(r40_meeting_not_mapped)
k r40/r40-chat-data.js "kb.agreed ? '同意了:' + String(kb.agreed).trim() : ''," "'',"
# CK276 結論貼文照登 go / revise / stop 英文字(r40_council_sum_words)
k r40/r40-chat-data.js "m.body = m.body.replace(/^結論:(go|revise|stop)\b/, (x, v) => '結論:' + VERDICT[v]);" ""
# CK277 seat:seat: 重複前綴認不出是哪一席(r40_council_sum_words)
k r40/r40-chat-data.js "replace(/^(seat:)+/, '')" "replace(/^seat:/, '')"
# CK278 沒選項目也硬要選(item 必填)(r40_council_item_optional)
k r40/r40-chat-data.js "    if (item) b.item = item;" "    b.item = item;"
# CK279 舊 aibd 說 item 必填時不打開選單(r40_council_item_optional)
k r40/r40-chat-data.js "if (adv && !adv.open) adv.open = true; cnMsg(" "cnMsg("
# CK280 AI 貼的圖放大時沒有「<席名> 貼的圖」那一條(r40_seat_img_no_label)
#   這把切產生出來的 dist,會先撞 r40_regen_equals_dist;源頭驗法同 CK268:r40-chat.mjs C33 換回原字 → 重產 → 只紅 r40_seat_img_no_label(b58db 12-16 驗過)
k r40/chat-group40.js ")貼的圖</p>" ")</p>"
# CK281 別人泡泡裡的引用放那一席的縮圖(r40_seat_img_other_bubble)
#   同 CK280,源頭驗法:C31 換回原字 → 重產 → 只紅 r40_seat_img_other_bubble
k r40/chat-group40.js "r.imgs?.length&&(sid(r)==='andy'||sid(r)===id)?" "r.imgs?.length?"
# CK282 按了「照結論開工」不重讀會議(畫面還是兩顆鈕)(r40_council_review_buttons)
k r40/r40-chat-data.js "finally { RV_BUSY.delete(cid); delete MT[cid]; sig = ''; pull(); }" "finally { RV_BUSY.delete(cid); }"
# CK283 waiting_you 不出鈕(r40_council_review_state)
k r40/r40-chat-data.js "const rv = { waiting_you: 'ask', you_ok: 'ok', you_back: 'back' }" "const rv = { you_ok: 'ok', you_back: 'back' }"
# CK284 開會卡下面沒接選擇(r40_council_review_buttons)
#   切產生出來的 chat-group40.js,先撞 r40_regen_equals_dist;源頭驗法同 CK268:C34 換回原字 → 重產 → 只紅 r40_council_review_buttons
k r40/chat-group40.js "+((window.__r40Review&&window.__r40Review(m))||'')" ""
# CK285 aibd 貼的「你決定:…」(council_kind review)當成一般泡泡(r40_council_review_line)
k r40/r40-chat-data.js "else if (ck === 'review') { m.kind = 'review';" "else if (ck === 'nope') { m.kind = 'review';"
# CK286 review 那一則沒畫成系統小字(r40_council_review_line)
#   切產生出來的 chat-group40.js,先撞 r40_regen_equals_dist;源頭驗法同 CK268:C35 換回原字 → 重產 → 只紅 r40_council_review_line
k r40/chat-group40.js "if(m.kind==='review'){rows.push(" "if(m.kind==='nope'){rows.push("
# CK287 already_reviewed 只說「沒送出」不照實說(r40_council_review_already)
k r40/r40-chat-data.js "already_reviewed: '這場已經決定過了" "already_reviewed_x: '這場已經決定過了"
# CK288 按鈕字回到舊的「照結論走」(r40_council_review_buttons vm)
k r40/r40-chat-data.js ">照結論開工</button>" ">照結論走</button>"
# CK289 system:aibd 代貼的作者又畫成「AI system」像一位 AI(r40_system_post_is_aib)
#   切產生出來的 chat-group40.js,先撞 r40_regen_equals_dist;源頭驗法同 CK268:C36a 換回原字 → 重產 → 只紅 r40_system_post_is_aib
k r40/chat-group40.js "id==='system'?'AIB':(seat(id)" "(seat(id)"
# CK290 按「照結論開工」順便把開會卡收成一行(只 stopPropagation,同在 document 捕獲的 chat-group40 照樣收泡泡)(r40_council_review_no_fold)
k r40/r40-chat-data.js 'e.preventDefault(); e.stopImmediatePropagation();' 'e.preventDefault(); e.stopPropagation();'
# CK291 頁面的 sha256 前 16 少印成 12 碼,跟系統指紋視窗對不起來(r40_consent_sha16)
k r40/r40-consent.js 'esc(sha.slice(0, 16))' 'esc(sha.slice(0, 12))'
# CK292 長的全文不收,整張攤開(r40_consent_long_folds)
k r40/r40-consent.js 'full = n <= LONG_LINES && p.text.length <= LONG_CHARS ? pre' 'full = true ? pre'
# CK293 檢查沒過(lint.ok false)也寫成「檢查通過」(r40_consent_lint)
k r40/r40-consent.js 'const head = l.ok === true ?' 'const head = l ?'
# CK294 看不見的字(方向控制 U+202E 等)照原樣藏在全文裡(r40_consent_hidden_and_escaped)
k r40/r40-consent.js 'const show = (s) => esc(s).replace(HIDDEN,' 'const show = (s) => esc(s).replace(/(?!)/g,'
# CK295 舊 aibd 回 404 還接串流、一直讀(r40_consent_404_stops)
k r40/r40-consent.js 'if (s === 404 || s === 403 || s === 401) {' 'if (s === 403 || s === 401) {'
# CK296 畫面鎖住時簽核單全文還留在畫面上(r40_consent_locked_hides)
k r40/r40-consent.js 'if (!L.length || locked()) {' 'if (!L.length) {'
# CK297 一時讀不到(500)就把正在看的單清掉(r40_consent_500_keeps)
k r40/r40-consent.js '// 其他(一時讀不到):畫面照舊' 'ST.list = []; paint(); // 其他(一時讀不到):畫面照舊'
# CK298 r40-data.js 沒載 r40-consent.js(r40_consent_wired)
k r40/r40-data.js "cs.src = 'r40-consent.js';" "cs.src = 'r40-consent-x.js';"
# CK299 回到每 3 秒定時讀(R2 / R13;9ad07 12-16)(r40_consent_no_timer_poll)
k r40/r40-consent.js 'read().then(() => listen());' 'read().then(() => listen()); setInterval(read, 3000);'
# CK300 欄從畫面最上面開始,蓋住頂列的分頁、鎖、語言鈕(r40_consent_below_bars)
k r40/r40-consent.js 'const top = h ? Math.max(0, Math.round(h.getBoundingClientRect().bottom)) + 8 : 12;' 'const top = 12;'
# CK301 事件 consent.pending 來了不再讀(r40_consent_event_paint)
k r40/r40-consent.js 'drop(String(m.payload.id)); else read();' 'drop(String(m.payload.id));'
# CK302 目的超過 80 字不提醒「指紋視窗會拒收」(r40_consent_too_long)
k r40/r40-consent.js "len(purp) > MAX.purpose && ['purpose', MAX.purpose]" "false && ['purpose', MAX.purpose]"
# CK303 不是簽核單 / 讀不到(sha256 null)也畫「sha256 格式不對」(r40_consent_why)
k r40/r40-consent.js "(p.sha256 == null && why ? '' :" "(false ? '' :"
# CK304 張數沒算 more(超過 20 張的)(r40_consent_more)
k r40/r40-consent.js '${esc(W.count(L.length + ST.more))}</h3>' '${esc(W.count(L.length))}</h3>'
# CK305 consent.done 來了不拿掉那張(r40_consent_done_drops)
k r40/r40-consent.js "const L = ST.list.filter((p) => String(p.id) !== id);" "const L = ST.list.filter((p) => String(p.id) !== id + 'x');"
# CK306 aibd 給了 too_long(指紋視窗量的)還自己量(r40_consent_too_long_from_aibd)
k r40/r40-consent.js "      : 'too_long' in p ? []" "      : false ? []"
# CK307 看不見的字的正規式拿掉 u 旗標(\p{…} 失效、BMP 以外比不到)(afb95 M3;r40_consent_hidden_u_flag)
k r40/r40-consent.js ']/gu;' ']/g;'
# CK308 看不見的字少了 Cc 這一類(r40_consent_hidden_classes)
k r40/r40-consent.js '\p{Cc}' '\u{1}'
# CK309 看不見的字少了 Cf 這一類(先撞 r40_consent_hidden_and_escaped 的 U+202E;r40_consent_hidden_classes 也會紅)
k r40/r40-consent.js '\p{Cf}' '\u{1}'
# CK310 看不見的字少了 Zl 這一類(r40_consent_hidden_classes)
k r40/r40-consent.js '\p{Zl}' '\u{1}'
# CK311 看不見的字少了 Zp 這一類(r40_consent_hidden_classes)
k r40/r40-consent.js '\p{Zp}' '\u{1}'
# CK312 看不見的字少了 Co 這一類(r40_consent_hidden_classes)
k r40/r40-consent.js '\p{Co}' '\u{1}'
# CK313 看不見的字少了 Cn 這一類(r40_consent_hidden_classes)
k r40/r40-consent.js '\p{Cn}' '\u{1}'
# CK314 看不見的字少了 Cs 這一類(r40_consent_hidden_classes)
k r40/r40-consent.js '\p{Cs}' '\u{1}'
# CK315 看不見的字少了 Zs 這一類(r40_consent_hidden_classes)
k r40/r40-consent.js '\p{Zs}' '\u{1}'
# CK316 看不見的字少了 invisible_extra 的 \u{34f}(r40_consent_hidden_classes)
k r40/r40-consent.js '\u{34f}' '\u{1}'
# CK317 看不見的字少了 invisible_extra 的 \u{115f}(r40_consent_hidden_classes)
k r40/r40-consent.js '\u{115f}' '\u{1}'
# CK318 看不見的字少了 invisible_extra 的 \u{1160}(r40_consent_hidden_classes)
k r40/r40-consent.js '\u{1160}' '\u{1}'
# CK319 看不見的字少了 invisible_extra 的 \u{17b4}(r40_consent_hidden_classes)
k r40/r40-consent.js '\u{17b4}' '\u{1}'
# CK320 看不見的字少了 invisible_extra 的 \u{17b5}(r40_consent_hidden_classes)
k r40/r40-consent.js '\u{17b5}' '\u{1}'
# CK321 看不見的字少了 invisible_extra 的 \u{180b}-\u{180f}(r40_consent_hidden_classes)
k r40/r40-consent.js '\u{180b}-\u{180f}' '\u{1}'
# CK322 看不見的字少了 invisible_extra 的 \u{2800}(r40_consent_hidden_classes)
k r40/r40-consent.js '\u{2800}' '\u{1}'
# CK323 看不見的字少了 invisible_extra 的 \u{3164}(r40_consent_hidden_classes)
k r40/r40-consent.js '\u{3164}' '\u{1}'
# CK324 看不見的字少了 invisible_extra 的 \u{fe00}-\u{fe0f}(r40_consent_hidden_classes)
k r40/r40-consent.js '\u{fe00}-\u{fe0f}' '\u{1}'
# CK325 看不見的字少了 invisible_extra 的 \u{ffa0}(r40_consent_hidden_classes)
k r40/r40-consent.js '\u{ffa0}' '\u{1}'
# CK326 看不見的字少了 invisible_extra 的 \u{e0100}-\u{e01ef}(r40_consent_hidden_classes)
k r40/r40-consent.js '\u{e0100}-\u{e01ef}' '\u{1}'
# CK327 不是簽核單的請求(not_sign)又畫紅框叫他取消(aeb5c M2;先撞 r40_consent_why,r40_consent_not_sign_no_red 也紅)
k r40/r40-consent.js "if (why === 'not_sign') return notSign(p, id);" "if (false) return notSign(p, id);"
# CK328 簽核單欄又疊回 z-index 30,蓋住對話窗的「一起開啟」(aeb5c M1;r40_consent_below_dialogs)
k r40/r40-extra.css 'overflow:auto;z-index:6;' 'overflow:auto;z-index:30;'
# CK329 kind 認得的 not_sign 也寫成「認不得」(r40_consent_not_sign_no_red)
k r40/r40-consent.js '${esc(W.nsTitle[p.kind] ? W.nsKnown : W.nsNull)}' '${esc(W.nsNull)}'
# CK330 請求檔讀不到(why=unreadable,沒有 kind)又畫紅框叫他取消(先撞 r40_consent_why,r40_consent_unreadable_grey 也紅)
k r40/r40-consent.js "if (why === 'unreadable' && p.kind == null && p.sha256 == null) return" "if (false) return"
# CK331 誰送的又露出原本的 seat id(9ad07 12-16;r40_consent_who_name)
k r40/r40-consent.js 'return a && a.n ? `${a.n} · ${c}` : W.whoUnknown;' 'return a && a.n ? `${a.n} · ${c}` : String(seat);'
# CK332 AI 名單讀到後不重畫簽核單欄,「誰送的」一直是「另一位 AI」(r40_consent_who_repaint)
k r40/r40-data.js 'if (window.r40consent) window.r40consent.paint(); // 簽核單欄' 'if (false) window.r40consent.paint(); // 簽核單欄'
# CK333 簽核單欄一有單就整欄展開,蓋住頁面內容(9ad07 12-16 第二輪;r40_consent_pill_default)
k r40/r40-consent.js 'small: true, open: new Set()' 'small: false, open: new Set()'
# CK334 清空後下一張單進來自己展開(r40_consent_pill_default)
k r40/r40-consent.js 'if (!L.length) ST.small = true; // 清空了' 'if (!L.length) ST.small = false; // 清空了'
# CK335 收著的那一顆回到右上角,蓋住頁面工具列的「新專案名稱 / 新增」(r40_consent_pill_bottom_left)
k r40/r40-extra.css '.r40cs.small{left:12px;right:auto;top:auto;' '.r40cs.small{'
# CK336 收著的那一顆不找空的角落,壓到能按的東西也不換位置(r40_consent_pill_spot)
k r40/r40-consent.js '      if (!n) return k;' '      if (!n) return SPOTS[0];'
# CK337 頁面自己的指紋確認(.pmsys)開著時簽核單欄還蓋在它上面(r40_consent_hidden_under_dialogs)
k r40/r40-extra.css 'body:has(.pmsys) #r40cs,body:has(.ov) #r40cs{display:none!important}' 'body:has(.ov) #r40cs{display:none!important}'
# CK338 ✨ 把快取讀也算進去(Andy 12-16:✨ 只算這一輪新算的;turn_usage_not_on_last_card、turn_usage_fresh_and_cache)
k ws.js "k[0] + k[1] + k[3];" "k[0] + k[1] + k[2] + k[3];"
# CK339 快取讀是 0 也寫「+ ⚡ 0」(turn_usage_tool_only_turn)
k ws.js "hit ? ' + ⚡ ' + tuNum(hit) : ''" "' + ⚡ ' + tuNum(hit)"
# CK340 codex 的 ✨ 沒扣掉其中快取(turn_usage_codex_total)
k ws.js "k[0] + k[1]) - hit) : k[0]" "k[0] + k[1])) : k[0]"
# CK341 認不得的付費方式(含還沒接的 AIB 算力)也猜一個圖示(turn_usage_codex_total、turn_usage_bill_icon)
k ws.js "TU_BILL[A.method] : '';" "TU_BILL[A.method] : '🔮';"
# CK342 滑過少了 ✨ / ⚡ 是什麼那一行(turn_usage_not_on_last_card)
k ws.js "cost && !cx ? cost : '', what].filter(Boolean)" "cost && !cx ? cost : ''].filter(Boolean)"
# CK343 請求檔讀不到又說「會被退回,不會跳指紋視窗」(afb95 N8:可能只是還沒寫完,runner 晚點讀得到仍會跳窗;r40_consent_unreadable_grey)
k r40/r40-consent.js "unreadable: '讀不到這個請求;如果跳出指紋視窗,先按取消。'," "unreadable: '讀不到這個請求檔,會被退回,不會跳指紋視窗。',"
# CK344 欄頭「…就在指紋視窗按取消」沒有簽核單也寫(aeb5c L1;r40_consent_hint_only_with_sheet)
k r40/r40-consent.js '${L.some(sheet) ? `<p class="r40cs-hint">' '${true ? `<p class="r40cs-hint">'
# CK345 認不得的原因又直接秀代碼(aeb5c L2;r40_consent_kind_why_words)
k r40/r40-consent.js 'W.kwSay[p.kind_why] : W.kwElse)' 'p.kind_why : p.kind_why)'
# CK346 沒對照到的代碼也照秀(r40_consent_kind_why_words)
k r40/r40-consent.js "not_allowed: '這一版不收這種請求'," "not_allowed: 'not_allowed',"
# CK347 每一席的顏色不看 seat_id(都同一色;r41_seat_color_hash)
k r40/r40-chat-data.js "h ^= h >>> 16; return (h >>> 0) % 12;" "h ^= h >>> 16; return 0;"
# CK348 淺色佈景沒有自己那一套,深色的淺色字放在白底上(r41_seat_color_contrast)
k r40/r40-extra.css ":root[data-theme=light]{--sc0:#77001e;" ":root[data-theme=lightx]{--sc0:#77001e;"
# CK349 色盤裡混一個在深底上看不清的(r41_seat_color_contrast)
k r40/r40-extra.css ":root{--sc0:#fe707a;--sc1:#ffc1a2;--sc2:#d79700;" ":root{--sc0:#fe707a;--sc1:#ffc1a2;--sc2:#5a3f00;"
# CK350 泡泡左邊沒有那一條 3px 的顏色線(r41_seat_color_wired)
k r40/r40-extra.css ".gz-b.sc{box-shadow:inset 3px 0 0 var(--c)}" ".gz-b.sc{}"
# CK351 對話框的名字 / 頭像還是照進來的順序挑色(r41_seat_color_wired)
k r40/chat-group40.js "(window.r40color&&window.r40color.css(id))||COL[" "COL["
# CK352 「AI 在做什麼」的五碼沒有那一席的顏色(r41_seat_color_wired)
k r40/chat-room40.js "if(v){c.className='sc';" "if(false){c.className='sc';"
# CK353 收起的一行名字沒有那一席的顏色(r41_seat_color_wired)
k r40/chat-group40.js '<b data-st="--c:${col(id)}">${E(name(id))}</b>' '<b>${E(name(id))}</b>'
# CK354 連點兩下時第一下也開了個別對話(對話框頭像換掉,第二下點不到;r40_avatar_double_click)
k r40/chat-room40.js "tap={};parent.postMessage({panel:id},location.origin);return}" "tap={};window.__dlg.go(id);parent.postMessage({panel:id},location.origin);return}"
# CK355 單擊等太久(超過 250ms;r40_avatar_double_click)
k r40/chat-room40.js "window.__dlg.go(id)},250)}}" "window.__dlg.go(id)},400)}}"
# CK356 鍵盤進不去設定窗(Shift+Enter;r40_avatar_shift_enter)
k r40/chat-room40.js "if(e.key!=='Enter'||!e.shiftKey||e.isComposing)return;" "return;"
# CK357 0 台主機又整條藏起來，連 ＋ 都沒有(9ad07 r41 #8;r41_hostbar_zero_hosts)
k r40/widgets/r40-slots.js 'return !!(d && s && s.ok && pluginOn(d.id)); },' 'return !!(d && s && s.ok && pluginOn(d.id) && HB.keys.length); },'
# CK358 0 台時那行灰字不出現(r41_hostbar_zero_hosts)
k r40/widgets/r40-slots.js 'HB.none.hidden = !z0;' 'HB.none.hidden = true;'
# CK359 每一席的顏色退回純雜湊，同時在線的席又會撞色(9ad07 q_f8bfec8f;r41_seat_color_no_clash)
k r40/r40-chat-data.js 'if (SC.srv) { if (scTake(c))' 'if (false) { if (scTake(c))'
# CK360 12 色都用了不拿最少的那一色(r41_seat_color_no_clash)
k r40/r40-chat-data.js 'for (let i = 1; i < 12; i++) if (n[i] < n[b]) b = i;' 'for (let i = 1; i < 12; i++) if (n[i] <= n[b]) b = i;'
# CK361 409 不重讀再送，別的分頁配過的又撞(r41_seat_color_prefs)
k r40/r40-chat-data.js 'if (e.status !== 409 || n >= 3) {' 'if (true) {'
# CK362 AIB 算力那一輪不畫 🔮(aib_compute;9ad07 q_6303b68c;turn_usage_bill_icon)
k ws.js "const TU_BILL = { oauth: '🎫', api_key: '🔑', aib_compute: '🔮' };" "const TU_BILL = { oauth: '🎫', api_key: '🔑' };"
# CK363 預覽裡灰字還叫人按 ＋ 加主機(9ad07 q_6303b68c;r41_hostbar_preview_words)
k r40/widgets/r40-slots.js 'const hbNone = () => hbSay(HB.pv ? HB_PV : HB_NONE);' 'const hbNone = () => hbSay(HB_NONE);'
# CK364 預覽裡按「加一台」照樣開加主機(r41_hostbar_preview_words)
k r40/widgets/r40-slots.js 'if (HB.pv) { if (window.__r40Todo)' 'if (false) { if (window.__r40Todo)'
# CK365 外掛面板重畫時把第二大腦庫那一格重掛(掃到一半的進度會斷;9ad07 #13;r41_card_slot)
k r40/r40-plug.js 'const c = CARD.get(id); if (!c) return null; if (c.el) return c.el;' 'const c = CARD.get(id); if (!c) return null;'
# CK366 slot card 的 ctx.act 不擋沒宣告的動作(r41_card_slot)
k r40/r40-plug.js "if (!perm.includes(type)) return no('not_permitted'); if (!window.r40owner)" "if (!window.r40owner)"
# CK367 庫不能用時沒有那兩個大鈕(r41_brainlib_screens)
k r40/widgets/aib-brain-lib/aib-brain-lib.js "if (S.mode === 'view') h += bad ?" "if (S.mode === 'view') h += false ?"
# CK368 按停止不叫 brain_lib_scan_stop(r41_brainlib_scan_stop)
k r40/widgets/aib-brain-lib/aib-brain-lib.js "if (s.id) try { await ctx.act('brain_lib_scan_stop'" "if (false) try { await ctx.act('brain_lib_scan_stop'"
# CK369 後端還沒有時寫成錯誤，不寫「—」和還沒接上(r41_brainlib_screens)
k r40/widgets/aib-brain-lib/aib-brain-lib.js 'catch (e) { if (old(e)) S.old = true; else S.err = said(e); }' 'catch (e) { S.err = said(e); }'
# CK370 沒有大小的庫寫成 0 B(r41_brainlib_scan_use)
k r40/widgets/aib-brain-lib/aib-brain-lib.js "const num = (v) => { if (v == null || v === '') return null; const n = Number(v);" "const num = (v) => { const n = Number(v);"
# CK371 連結(link:true)的庫照樣能按「用這個」(18992 q_47735a57;r41_brainlib_scan_use)
k r40/widgets/aib-brain-lib/aib-brain-lib.js '+ (x.link === true ?' '+ (false ?'
# CK372 預覽裡 403 preview_no_library_change 沒寫那句(r41_brainlib_18992_fields)
k r40/widgets/aib-brain-lib/aib-brain-lib.js "if (c === 'preview_no_library_change') return t('preview');" "if (false) return t('preview');"
# CK373 設過的庫沒有「回到預設的庫」(use {path:null};r41_brainlib_18992_fields)
k r40/widgets/aib-brain-lib/aib-brain-lib.js $'${mineOf(S.st) ? rs + \' \' : \'\'}' $'${false ? rs + \' \' : \'\'}'
# CK374 不再一直顯示來源與 set_at(afb95 V3;r41_brainlib_afb95_fields)
k r40/widgets/aib-brain-lib/aib-brain-lib.js 'const meta = `<p class="bl-line bl-dim bl-src">' $'const meta = \'\' && `<p class="bl-line bl-dim bl-src">'
# CK375 這台不能簽(can_sign false)還給掃描 / 新開(afb95 條件一;r41_brainlib_afb95_fields)
k r40/widgets/aib-brain-lib/aib-brain-lib.js 'if (S.st.can_sign === false) {' 'if (false) {'
# CK376 換過金鑰(owner_set_unverified)沒有「再確認一次」(afb95 條件二;r41_brainlib_afb95_fields)
k r40/widgets/aib-brain-lib/aib-brain-lib.js "if (S.mode === 'view' && S.st.why === 'owner_set_unverified' && S.st.path) h +=" "if (false) h +="
# CK377 路徑太長(window_too_long)沒寫原因(r41_brainlib_afb95_fields)
k r40/widgets/aib-brain-lib/aib-brain-lib.js "const ERRW = ['window_too_long', " "const ERRW = ["
# CK378 18992 的拒絕碼(library_*)沒照字寫，變成通用的「沒有完成」(r41_brainlib_refusals)
k r40/widgets/aib-brain-lib/aib-brain-lib.js "'not_owner', 'library_path_link', 'library_is_home', 'library_outside_home', 'library_protected', 'library_exists'];" "'not_owner'];"
# CK379 新開撞到已存在的夾，沒有原地「用這個」(r41_brainlib_refusals)
k r40/widgets/aib-brain-lib/aib-brain-lib.js "S.exists = e && e.code === 'library_exists' && type === 'brain_lib_create' ? path : '';" "S.exists = '';"
# CK380 框裡改過路徑，「用這個」還送舊的路徑(r41_brainlib_refusals)
k r40/widgets/aib-brain-lib/aib-brain-lib.js "if (v === S.exists) take('brain_lib_use', S.exists);" "if (true) take('brain_lib_use', S.exists);"
# CK381 confirm none 時「回到預設」旁沒有說這台沒有本人確認方式(afb95 附錄 3;r41_brainlib_afb95_fields)
k r40/widgets/aib-brain-lib/aib-brain-lib.js "S.st.confirm === 'none' ?" "false ?"
# CK382 簽核單欄不看 <html lang>,永遠繁中(R22;r40_consent_four_lang_en)
k r40/r40-consent.js "return WS[L] || WS[L.slice(0, 2)] || WZ;" "return WZ;"
# CK383 en 少一個認不得的原因(鍵跟繁中對不上;r40_consent_four_lang_keys)
k r40/r40-consent.js "claude_flag: 'The Claude plugin command" "claude_flag_: 'The Claude plugin command"
# CK384 畫的時候不重挑語言(r40_consent_four_lang_en / _follow)
k r40/r40-consent.js "    W = pickW(); // 照" "    W = WZ; // 照"
# CK385 張數寫死「張」(r40_consent_four_lang_en)
k r40/r40-consent.js '${esc(W.count(L.length + ST.more))}</h3>' '${L.length + ST.more} 張</h3>'
# CK386 句號寫死「。」(r40_consent_four_lang_en)
k r40/r40-consent.js '${esc(W.noText)}${esc(W.stop)}' '${esc(W.noText)}。'
# CK387 換語言不重畫(r40_consent_four_lang_follow)
k r40/r40-consent.js "attributeFilter: ['lang'] });" "attributeFilter: ['dir'] });"
# CK388 看不見的字的滑過說明寫死繁中(r40_consent_four_lang_en)
k r40/r40-consent.js 'title="${esc(W.hid)}">' 'title="看不見的字">'
# CK389 頭像提示 Shift+Enter 那句只有繁中(C41b;r40_consent_four_lang_tip)
k r40/chat-room40.js "Click to open its own chat; double-click" "點一下開個別對話; double-click"
# CK390 路徑太長的字寫死上限數字(afb95 N1:上限在 aibd,字裡不寫數;r41_brainlib_afb95_fields)
k r40/widgets/aib-brain-lib/aib-brain-lib.js "The path is too long for" "The path is too long (over 80 characters) for"
# CK391 品牌圖整頁量測開 /(配好會跳 r40,量到 0 張;measure_tests_stay_on_old_home)
kp test/logo-measure.test.cjs "srv.address().port + '/?home=1';" "srv.address().port + '/';"
# CK392 設定窗開的選來源窗,關掉不回設定窗(r40_src_panel_row_opens_same_menu)
k r40/r40-src.js "const b = BACK; BACK = null; if (typeof b === 'function') b(); }" "const b = BACK; BACK = null; }"
# CK393 設定窗那一格點了不帶回程(r40_src_panel_row_opens_same_menu)
k r40/r40-src.js "open(rw.dataset.r40srcrow, ROWBACK); return; }" "open(rw.dataset.r40srcrow); return; }"
# CK394 設定窗沒有「算力來源」那一格(S54;r40_src_panel_row_hooked)
k r40/shell.js "r40src.row?r40src.row(o.code,panel)" "r40src.row?r40src.row(o.code)"
# CK395 讀不到帳號時那一格寫空白、不寫「—」(r40_src_panel_row)
k r40/r40-src.js $'<em>${esc(tr(\'算力來源\'))}</em><b>—</b></button>' $'<em>${esc(tr(\'算力來源\'))}</em><b></b></button>'
# CK396 算力來源的英文表少一個鍵(R22;r40_r22_every_key / r40_src_four_lang)
k r40/r40-src.js "'算力來源': 'Compute source'" "'算力來源 ': 'Compute source'"
# CK397 算力來源不看 <html lang>,永遠繁中(R22;r40_src_four_lang)
k r40/r40-src.js "return TR[l] ? l : TR[l.split('-')[0]] ? l.split('-')[0] : ''; };" "return ''; };"
# CK398 認同不看 aibd 的 capabilities,舊 aibd 也能按(r40_agree_old_aibd_grey)
k r40/r40-chat-data.js "canAgree = Array.isArray(t) && t.includes('agree');" "canAgree = true;"
# CK399 舊 aibd 退回認同時說成「這個表情不能用」(r40_agree_words)
k r40/r40-chat-data.js "c === 'emoji_not_allowed' ? agT('這一版 aibd 還不能認同') :" "c === 'emoji_not_allowed' ? '' :"
# CK400 自己說的話也畫認同(C45a;r40_agree_hooked)
k r40/chat-group40.js '${!me&&window.__r40Agree?window.__r40Agree.btn(m)' '${window.__r40Agree?window.__r40Agree.btn(m)'
# CK401 已認同的那顆不亮、再按也不會取消(r40_agree_button / r40_agree_sends_react)
k r40/r40-chat-data.js "const on = (m.rx || []).some((r) => r[0] === 'agree' && r[1] === 'andy');" "const on = false;"
# CK402 認同的英文表少一個鍵(R22;r40_agree_four_lang)
k r40/r40-chat-data.js "'認同': 'Agree'" "'認同 ': 'Agree'"
# CK403 誰認同的卡片又寫成「認同 N 位認同」(9ad07;r40_agree_card_words)
k r40/r40-chat-data.js "head: (n) => agT('{n} 位認同', { n })," "head: (n) => agT('認同 {n} 位認同', { n }),"
# CK404 認同的字不看這個框的 <html lang>(R22;r40_agree_four_lang)
k r40/r40-chat-data.js "X = AG_TR[l] || AG_TR[l.split('-')[0]]," "X = null,"
# CK405 對話框換語言,認同的字不重畫(r40_agree_lang_redraw)
k r40/r40-chat-data.js "new MutationObserver(() => { sig = ''; if (window.__r40Poke) window.__r40Poke(); }).observe(document.documentElement, { attributes: true, attributeFilter: ['lang'] });" "0;"
# CK406 沒空白的「甲/乙」不拆(Andy 12-17 待決每則都有鈕;need_split_jia_yi)
k ws.js "const tight = optSlash(t); if (tight.length) return tight;" "const tight = [];"
# CK407 路徑、網址、檔名被拆成選項(need_split_path_date_url)
k ws.js 'if (!/[\/／]/.test(w) || /^[\/／~]|[\/／]$|:\/\/|[.:\\]/.test(w)) continue;' 'if (!/[\/／]/.test(w)) continue;'
# CK408 「修法甲/乙」整段當第一個選項(need_split_jia_yi)
k ws.js 'if (P[0].length > L && /[\u3400-\u9fff]/.test(P[0])) P[0] = P[0].slice(-L);' "0;"
# CK409 「A 或 B」不拆(need_split_huo)
k ws.js "if (huo.length >= 2 && huo.length <= 4) {" "if (false) {"
# CK410 拆不出選項的決定卡沒有 好 / 不要(need_decide_card_no_buttons)
k ws.js "const opts = (c && c.rec ? ['照建議'] : []).concat(def ? [needW('yes'), needW('no')] : got);" "const opts = (c && c.rec ? ['照建議'] : []).concat(got);"
# CK411 狀態列給的選項沒排第一(need_decide_now_options_first)
k ws.js "const got0 = optionsOf(q, nOpt && nOpt.some((x) => typeof x === 'string' && x.trim()) ? nOpt : c && c.options);" "const got0 = optionsOf(q, c && c.options);"
# CK412 預設那一列沒有「晚點再說」(need_decide_card_no_buttons)
k ws.js $'${def ? later : \'\'}</div>' '</div>'
# CK413 沒卡槽的「晚點再說」按了沒收起來(need_dlater_unhooked)
k ws.js "if (dlt) { const n = nowOf(dlt.dataset.dlater); if (n) S.answered[dlt.dataset.dlater] = n.updated_at; return render(); }" "if (dlt) return;"
# CK414 不認得題型的被問卡出了 aibd 會退的鈕(afb95 M1;need_ask_no_buttons)
k ws.js $'return `<span class="askm">${esc(W.odd)}</span><button' $'return `<button type="button" class="k" data-askq="好" data-acard="${esc(x.card)}">好</button><button'
# CK415 預設鈕的字不看語言(R22;need_def_lang_not_read)
k ws.js "const needW = (k) => { const T = NEED_DEF[typeof askLang === 'function' ? askLang() : 'zh-TW'] || NEED_DEF['zh-TW']; return T[k]; };" "const needW = (k) => NEED_DEF['zh-TW'][k];"
# CK416 被問卡沒有「晚點再說」(need_ask_no_buttons)
k ws.js $'data-later="${esc(x.card)}" title="${esc(needW(\'laterT\'))}"' $'title="${esc(needW(\'laterT\'))}"'
# CK417 認同鈕的 title 不包 agE(afb95 N4;r40_agree_btn_escaped)
k r40/r40-chat-data.js $'title="${agE(on ? agT(\'取消認同\') : agT(\'認同這一句\'))}"' $'title="${on ? agT(\'取消認同\') : agT(\'認同這一句\')}"'
# CK418 認同鈕的字不包 agE(afb95 N4;r40_agree_btn_escaped)
k r40/r40-chat-data.js $'>${agE(on ? agT(\'已認同\') : agT(\'認同\'))}<' $'>${on ? agT(\'已認同\') : agT(\'認同\')}<'
# CK419 品牌圖量測找不到新版面的 AI 登入(只找舊左欄分頁;measure_logo_new_home)
kp test/logo-measure.test.cjs $'document.querySelector(\'[data-ftab="login"]\') || document.querySelector(\'[data-nptab="set"]\')' $'document.querySelector(\'[data-ftab="login"]\')'
# CK420 網站清單量測回去量舊首頁(那裡沒有網站清單;measure_meters_on_ez2_page)
kp test/meters-measure.test.cjs "PAGE = '/r40/ez2.html';" "PAGE = '/index.html';"
# CK421 決定卡的「回答」寫死中文(9ad07 舊字四語;need_card_words_four_lang)
k ws.js $'data-aseat="${esc(s.seat_id)}">${esc(needW(\'ans\'))}</button>' $'data-aseat="${esc(s.seat_id)}">回答</button>'
# CK422 被問卡的抬頭寫死中文(need_ask_head_four_lang)
k ws.js $'const askRow = (x, W) => `<div class="askr"><span class="askt"><b>${esc(needW(\'head\'))}</b>' $'const askRow = (x, W) => `<div class="askr"><span class="askt"><b>等你決定</b>'
# CK423 回到預設還送 null,不送 default_path(18992 #13;r41_brainlib_default_path)。r42 起只在能簽的機器送 default_path(aeb5c M1),錨點跟著;原本另擬的 CK509 同一刀併進來
k r40/widgets/aib-brain-lib/aib-brain-lib.js "take('brain_lib_use', S.st && S.st.can_sign === false ? null : defP());" "take('brain_lib_use', null);"
# CK424 unchanged 當成換了(r41_brainlib_unchanged)
k r40/widgets/aib-brain-lib/aib-brain-lib.js "S.msg = same ? t('same') : toDef ?" "S.msg = toDef ?"
# CK425 confirm none 鈕沒灰(r41_brainlib_confirm_words)
k r40/widgets/aib-brain-lib/aib-brain-lib.js "const dis = () => (S.busy || noCf() ? ' disabled' : '');" "const dis = () => (S.busy ? ' disabled' : '');"
# CK426 confirm password 沒寫「會問登入密碼」(r41_brainlib_confirm_words)
k r40/widgets/aib-brain-lib/aib-brain-lib.js "c === 'password' ? t('cf_password') :" "c === 'password' ? t('ask') :"
# CK427 沒寫「預設是 X」(r41_brainlib_default_path)
k r40/widgets/aib-brain-lib/aib-brain-lib.js $'${defP() ? ` <span class="bl-dim bl-defp">${esc(t(\'defIs\', defP()))}</span>` : \'\'}' ''
# CK428 外掛權限字少了 files.read.home(r41_plugin_perm_words_brainlib)
k ws.js "'files.read.home': '讀你的個人資料夾(只讀)', " "'x': '', "
# CK429 待決鈕的字又被 .k 的 nowrap 擠住(afb95 N2a;need_button_words_not_cut)
k ws.css ".dcd .chip,.dcd .ans .k,.askbar .askb .k{white-space:normal;" ".dcd .chip,.dcd .ans .k,.askbar .askb .k{white-space:nowrap;"
# CK430 決定卡答題不帶 card_id(afb95 N2b;need_decision_answer_card_id)
k ws.js "Object.assign(seat ? { seat_id: seat } : {}, { answer: text, card_id: card })" "Object.assign(seat ? { seat_id: seat } : {}, { answer: text })"
# r41 修(9ad07 12-17):換語系後面板認不出來不重畫;每一把拿掉看 LBC 那一段 ⇒ 英文 aria-label 比不到(r41_panel_redraw_other_lang)。CK431–443 在 r42 兩條分支
# CK444 r40-acct.js 只比中文 aria-label(reason: r42_acct_repaint_other_lang)
k r40/r40-acct.js "if (p.id === 'lbp' && typeof LBC !== 'undefined') return LBC === k;" "if (false) return LBC === k;"
# CK445 r40-host.js 只比中文 aria-label(reason: r41_panel_redraw_other_lang)
k r40/r40-host.js "if (p.id === 'lbp' && typeof LBC !== 'undefined') return LBC === k;" "if (false) return LBC === k;"
# CK446 r40-gh.js 只比中文 aria-label(reason: r41_panel_redraw_other_lang)
k r40/r40-gh.js "if (p.id === 'lbp' && typeof LBC !== 'undefined') return LBC === k;" "if (false) return LBC === k;"
# CK447 r40-look.js 只比中文 aria-label(reason: r41_panel_redraw_other_lang)
k r40/r40-look.js "if (p.id === 'lbp' && typeof LBC !== 'undefined') return LBC === k;" "if (false) return LBC === k;"
# CK448 r40-skill.js 只比中文 aria-label(reason: r41_panel_redraw_other_lang)
k r40/r40-skill.js "if (p.id === 'lbp' && typeof LBC !== 'undefined') return LBC === k;" "if (false) return LBC === k;"
# CK449 r40-plug.js 只比中文 aria-label(reason: r41_panel_redraw_other_lang)
k r40/r40-plug.js "if (p.id === 'lbp' && typeof LBC !== 'undefined') return LBC === k;" "if (false) return LBC === k;"
# CK450 整頁(.lbfull)不收四語表裡的譯字(r41_panel_redraw_other_lang)
k r40/r40-plug.js "return l === zh || (Array.isArray(T) && T.includes(l));" "return l === zh;"
# CK453 confirm 不是 none 也出「這台沒有本人確認方式」(放過頭;afb95 附錄 13;r41_brainlib_afb95_fields)。CK451–452 在 r42 lbplace 分支
k r40/widgets/aib-brain-lib/aib-brain-lib.js "S.st.confirm === 'none' ?" "S.st.confirm !== 'fingerprint' ?"
# CK431 不能簽又沒有庫時沒有唯讀掃描(9ad07 12-17 實走;r42_brainlib_cant_sign_scan)
k r40/widgets/aib-brain-lib/aib-brain-lib.js "        else if (bad) h +=" "        else if (false) h +="
# CK432 不能簽時掃描結果還給「用這個」(r42_brainlib_cant_sign_scan)
k r40/widgets/aib-brain-lib/aib-brain-lib.js $'S.st && S.st.can_sign === false ? \'\' : `<button' '`<button'
# CK442 不能簽的分支多給 make / pick(afb95 REVIEW-r42-brainlib-scan N1;r42_brainlib_cant_sign_scan;建議編號 CK433 已被 r42 帳號接力分支用掉)
k r40/widgets/aib-brain-lib/aib-brain-lib.js ': `<div class="bl-two"><button type="button" class="bl-big" data-bl="scan"${S.busy' ': `${two()}<div class="bl-two"><button type="button" class="bl-big" data-bl="scan"${S.busy'
# CK443 Windows 上不能簽的人照樣出掃描鈕(afb95 N2;r42_brainlib_cant_sign_scan)
k r40/widgets/aib-brain-lib/aib-brain-lib.js ': onWin() ? `<p class' ': false ? `<p class'
# CK433 AI 登入的往前 / 往後 / 拖曳不見了(9ad07 12-17 r42 帳號接力;r42_acct_order_buttons;CK431–432 在 r42 大腦庫分支)
k r40/r40-acct.js "const mvOk = (r) => has('acct_order')" "const mvOk = (r) => false && has('acct_order')"
# CK434 存順序送的不是排好的那一份(r42_acct_order_save)
k r40/r40-acct.js "{ provider: pv, ids: ids.slice() }, w('ordWhat'" "{ provider: pv, ids: ids.slice().reverse() }, w('ordWhat'"
# CK435 order_changed 不丟掉沒存的順序(r42_acct_order_changed)
k r40/r40-acct.js "if (c === 'order_changed') delete ST.ord[pv];" "if (c === 'x') delete ST.ord[pv];"
# CK436 Key 額度行把已用 / 上限寫反(r42_acct_cap_line)
k r40/r40-acct.js 'b>$${c.spent.toFixed(2)} / $${c.cap.toFixed(2)} (' 'b>$${c.cap.toFixed(2)} / $${c.spent.toFixed(2)} ('
# CK437 acct_key_cap 送錯帳號代號(r42_acct_cap_send)
k r40/r40-acct.js "const body = { id: r.mv.id }; if (v !== undefined)" "const body = { id: r.mv.pv }; if (v !== undefined)"
# CK438 舊 aibd 沒有 acct_key_cap 也出「設額度」(r42_acct_old_aibd_no_order_cap;r43 錨點跟著 capOk 多核 r40owner)
k r40/r40-acct.js "const capOk = (r) => has('acct_key_cap') && r.cap && !!window.r40owner;" "const capOk = (r) => r.cap && !!window.r40owner;"
# CK439 新加的字不跟 <html lang>(r42_acct_four_lang)
k r40/r40-acct.js "return l.startsWith('en') ? 1 :" "return l.startsWith('xx') ? 1 :"
# CK440 別處加 / 刪帳號後還留著舊的沒存順序(r42_acct_order_drop_on_change)
k r40/r40-acct.js "if (o.length !== ids.length || ids.some((id) => !o.includes(id)) || o.join" "if (o.join"
# CK441 (收掉:r42 整合到 8cc9fffdf8 時 r40-acct 的 aiOpen 併進 r41 的 lbIs,同一道由 CK444 咬;r42_acct_repaint_other_lang 也跟著紅)
# CK451 看不到左欄再回來，面板沒放回(LBC 還在、up 沒加回;39ac5 WALK-r41f1e;r42_lbp_back_after_hidden)。CK444–450 在 r41 面板認法那顆
k r40/shell.js "height:Math.max(0,h)+'px'});if(LBC)p.classList.add('up')}" "height:Math.max(0,h)+'px'})}"
# CK452 回到對話不重算面板位置(#app 換內容不叫 lbQ;r42_lbp_back_after_hidden)
k r40/shell.js $'new MutationObserver(()=>{if(LBC&&!$(\'#lbp\')?.classList' $'new MutationObserver(()=>{if(false&&!$(\'#lbp\')?.classList'
# CK454 「刪除」按鈕寫死中文,en / ja 不換(9ad07 12-17 實走 46fc88a4ae;r42_acct_rm_lang)
k r40/r40-acct.js $'color:var(--red)">${esc(w(\'rm\'))}</button>' $'color:var(--red)">刪除</button>'
# CK455 aibd 的 spent_said 照原樣中文,en / ja 不換(9ad07 12-17 實走 46fc88a4ae;r42_acct_spent_said_lang)
k r40/r40-acct.js 'SAID[c.said] ? w(SAID[c.said]) : c.said, sd' 'c.said, sd'
# CK456 認不出的 spent_said 被吞掉,不原樣顯示(r42_acct_spent_said_lang)
k r40/r40-acct.js 'w(SAID[c.said]) : c.said, sd' "w(SAID[c.said]) : '', sd"
# CK457 spent_code local_count 不照這一語寫(新 aibd;18992 195e17085b;r42_acct_spent_code)
k r40/r40-acct.js "c.code === 'local_count' ? w('spentLocal')" "c.code === 'local_count' ? c.said"
# CK458 spent_code null 還是寫出 spent_said(r42_acct_spent_code)
k r40/r40-acct.js "c.code === null ? '' : SAID" "c.code === null ? c.said : SAID"
# CK459 舊頁 expires_code 不看，照 expires_said(r42_ws_expires_spent_code)
k ws.js "expW = EXPW[a.expires_code] || (typeof" "expW = (typeof"
# CK460 舊頁 + 舊 aibd(沒 expires_code)不再照 expires_said 原字(r42_ws_expires_spent_code)
k ws.js "? a.expires_said : '');" "? '' : '');"
# CK461 舊頁 spent_code local_count 不用頁面自己的字(r42_ws_expires_spent_code)
k ws.js "a.spent_code === 'local_count' ? '本機累計，不是帳單'" "a.spent_code === 'local_count' ? a.spent_said"
# CK462 舊頁 + 舊 aibd(沒 spent_code)不再照 spent_said 原字(r42_ws_expires_spent_code)
k ws.js "typeof a.spent_said === 'string' ? a.spent_said : ''; // r42 spent_code" "typeof a.spent_said === 'string' ? '' : ''; // r42 spent_code"
# CK463 舊頁帳號接力不看 label_kind,預設名「主帳號」不換語(18992 195e17085b;r42_ws_label_kind)
k ws.js "(a && a.label_kind === 'default' && typeof acctLabel === 'function' ? acctLabel(a)" "(false && typeof acctLabel === 'function' ? acctLabel(a)"
# CK464 舊 aibd(沒 label_kind)不再照 label 原字(列名與接力那一行掉成「原本的登入」/ 空;ah_relay 先紅;r42_ws_label_kind)
k ws.js "typeof acctLabel === 'function' ? acctLabel(a) : a && a.label);" "typeof acctLabel === 'function' ? acctLabel(a) : '');"
# CK465 接力那一行不看 from_label_kind(r42_ws_label_kind)
k ws.js "label_kind: P.last_relay.from_label_kind }" "label_kind: P.last_relay.from_kind }"
# CK466 列上的名字不走 arLb,還是寫 label 原字(r42_ws_label_kind)
k ws.js "nowS), name = arLb(a) || (a.first" "nowS), name = a.label || (a.first"
# CK467 算力來源不看 label_kind,預設名「主帳號」不換語(18992 195e17085b;r42_src_label_kind)
k r40/r40-src.js "(o && o.label_kind === 'default' ? tr('主帳號')" "(false ? tr('主帳號')"
# CK468 舊 aibd(沒 label_kind)不再照 label 原字(r42_src_label_kind)
k r40/r40-src.js "? tr('主帳號') : o && o.label);" "? tr('主帳號') : '');"
# CK469 指定的那組(seat_pinned)不看 label_kind(r42_src_label_kind)
k r40/r40-src.js "pn = P ? lbOf(P) ||" "pn = P ? P.label ||"
# CK470 四語表少了「主帳號」(en 還是中文;r42_src_label_kind)
k r40/r40-src.js "'主帳號': 'Main account', " ""
# CK475 刪除確認窗標題寫死中文(r42 第 3 項 9ad07 12-17;r42_acct_rm_dialog_lang)
k r40/r40-acct.js $'${esc(w(\'rmT\', { n: r.n }))}' $'刪除 ${esc(r.n)}'
# CK476 停用確認窗「一併停下」寫死中文(r42_acct_dz_dialog_lang)
k r40/r40-acct.js $'> ${esc(w(\'dzStop\'))}</label>' '> 一併停下正在用它的席</label>'
# CK477 刪除結果寫死中文(r42_acct_rm_dialog_lang)
k r40/r40-acct.js "ST.msg = w('rmDone', { p: N, l: d.label });" "ST.msg = '已刪除 ' + N + ' 帳號「' + d.label + '」';"
# CK478 錯誤字不照語系拿(r42_acct_err_lang)
k r40/r40-acct.js "pk(LWHY[c]) || pk(WHY[c])" "LWHY[c] || WHY[c]"
# CK479 忙什麼用中文頓號接(r42_acct_dz_dialog_lang)
k r40/r40-acct.js "b.join(w('sep'))" "b.join('、')"
# CK480 測試機那一行不照語系(r42_acct_dz_dialog_lang)
k r40/r40-acct.js "w('leaseL', {" "w('leaseLx', {"
# CK471 停著的 AI 那一列退回透明底(Andy 12-17「要非常明顯」;r42_stop_loud)
k r40/r40-extra.css "border-radius:12px;background:#c62828;color:#fff;" "border-radius:12px;background:none;color:#fff;"
# CK472 滑過退成面板色(.wr:hover 蓋掉紅底;r42_stop_loud)
k r40/r40-extra.css ".wr.r40stop:hover,.wr.r40stop:focus-visible{background:#e53935;color:#fff}" ""
# CK473 主機列被對話框重畫拿掉後不在同一輪放回(Andy 12-17「一會兒出現、一會兒消失」;r42_hostbar_back_same_tick)
k r40/widgets/r40-slots.js "!HB.root.hidden && !HB.root.isConnected) HB.place(); })" "!HB.root.hidden && !HB.root.isConnected) void 0; })"
# CK474 只看最上層，不看裡面(輸入框那一段在深處被換掉時不觸發;r42_hostbar_back_same_tick)
k r40/widgets/r40-slots.js ".observe(document.documentElement, { childList: true, subtree: true });" ".observe(document.documentElement, { childList: true });"
# CK490 席窗頂牌「數據與設定」表裡沒有,en / ja 照中文(Andy 12-17「這個翻譯再看一下那些要修」;r42_i18n_seat_view)。CK482–489 留給同一天別的分支
k r40/r40-i18n.js "    '數據與設定': ['Stats & settings'," "    '數據與設定 ': ['Stats & settings',"
# CK491 席窗事件列「✓ 這一回合做完 · 」不換(時間在另一個 span,文字節點只到「 · 」;r42_i18n_seat_view)
k r40/r40-i18n.js "    '✓ 這一回合做完 ·': ['✓ Round done ·'," "    '✓ 這一回合做完 ··': ['✓ Round done ·',"
# CK492 主機面板「還沒檢查」表裡沒有,en / ja 照中文(Andy 12-17 r41 截圖;r42_i18n_hosts)
k r40/r40-i18n.js "    '還沒檢查': ['Not checked yet'," "    '還沒檢查 ': ['Not checked yet',"
# CK493 主機小窗「測試機 · 連不上」第一段照留,種類不換(r42_i18n_hosts)
k r40/r40-i18n.js "    ['測試機 · {x}', [" "    ['測試機 ·· {x}', ["
# CK494 行事曆膠囊的星期寫死繁中(Andy 12-17 en / ja 截圖「12/17 週四」;r42_i18n_copy_and_date)
k r40/widgets/r40-widgets.js "new Intl.DateTimeFormat(L, { weekday: 'short' })" "new Intl.DateTimeFormat('zh-TW', { weekday: 'short' })"
# CK495 換語言後膠囊不重畫,要等下一分鐘(r42_i18n_copy_and_date)
k r40/widgets/r40-widgets.js "if (lo) lo.observe(document.documentElement, { attributes: true, attributeFilter: ['lang'] });" "void 0;"
# CK496 「複製」鈕 en / ja 照中文(r42_i18n_copy_and_date)
k r40/r40-i18n.js "    '複製': ['Copy'," "    '複製 ': ['Copy',"
# CK481 滑過用量那一行不說 🎫 / 🔑 / 🔮 是什麼(Andy 12-17;r42_tu_bill_said)
k ws.js "bill ? BILLW[A.method] + (A.method === 'aib_compute' ? '' : ':' + whoN) : whoN;" "whoN;"
# CK497 每輪用量滑過的多行說明不逐行換,en / ja 還是中文(Andy 12-17 🎫;r42_tu_tip_lang)
k ws.js "    const tip = [parts.join(' · '), who, cost && !cx ? cost : '', what].filter(Boolean).map(tT).join('\\n');" "    const tip = [parts.join(' · '), who, cost && !cx ? cost : '', what].filter(Boolean).join('\\n');"
# CK498 存帳號順序改走 ST.act、不經本人驗證(afb95 REVIEW-r42-integ N2;9ad07 派;r42_acct_order_save)
k r40/r40-acct.js "const x = await window.r40owner.act('acct_order', { provider: pv, ids: ids.slice() }, w('ordWhat', { p: N, x: lab.join(' → ') }));" "const x = await ST.act({ type: 'acct_order', provider: pv, ids: ids.slice() });"
# CK499 ws.js 不告訴外框哪一席在排隊,左欄照舊寫「閒置中」(aeb5c;9ad07 派;r42_left_queued)
k ws.js "return !!(s && !isLegacy(s) && queuedOf(s)); };" "return false; };"
# CK500 「排隊中」en / ja 照中文(r42_left_queued)
k r40/r40-i18n.js "    '排隊中': ['Queued'," "    '排隊中 ': ['Queued',"
# CK501 流光不停(3 輪改成一直跑,耗電;Andy 12-17「要能節能」;r42_tk_curve)
k r40/r40-extra.css ".tkc.go .tl3{animation:tkFlow 2.4s 1.1s linear 3}" ".tkc.go .tl3{animation:tkFlow 2.4s 1.1s linear infinite}"
# CK502 減少動態時照樣跑動畫(r42_tk_curve)
k r40/r40-extra.css "@media (prefers-reduced-motion:reduce){.tkc .tl2" "@media (prefers-reduced-motion:no-preference){.tkc .tl2"
# CK503 窗開著時每次重畫都重讀用量(變成輪詢;r42_tk_curve)
k r40/r40-data.js "if (opening && TKS[c] !== 'load') tkLoad(c);" "if (TKS[c] !== 'load') tkLoad(c);"
# CK504 沒有每小時用量的舊 aibd 一律寫「剛開的席位」,不寫「—」(r42_tk_curve)
k r40/r40-data.js "if (!tkCan()) return DASH + ' ' + tr('這版 AIB 還沒有每小時用量');" "if (!tkCan()) return '';"
# CK505 外掛管理按開，主機列不跟著馬上重讀(等下一輪取樣 / 心跳;9ad07 r42 派 3;r42_plugin_set_tells_slots)
k r40/r40-plug.js "if (r && r.state === 'ok') slotsAll().forEach((SL) => {" "if (false) slotsAll().forEach((SL) => {"
# CK506 開了不重讀資料流(r42_plugin_on_rereads_now)
k r40/widgets/r40-slots.js "for (const s of STREAMS.values()) if (s.id === id) { s.on = on; if (s.subs.size) pull(s); }" "for (const s of STREAMS.values()) if (s.id === id) { s.on = on; }"
# CK507 一開始讀到「關」的外掛清單不更新，開了還是當關(r42_plugin_on_rereads_now)
k r40/widgets/r40-slots.js "if (installed) installed.set(id, on);" "if (installed) installed.has(id);"
# CK508 不能簽的機器按「回到預設」照送 default_path(一律被拒;aeb5c M1;ws-static 先紅在 r41_brainlib,r42_brainlib_reset_cannot_sign 也守)
k r40/widgets/aib-brain-lib/aib-brain-lib.js "take('brain_lib_use', S.st && S.st.can_sign === false ? null : defP());" "take('brain_lib_use', defP());"
# CK509 併進 CK423(同一刀:能簽的機器也送 null)
# CK510 不能簽又沒有確認方式時「回到預設」灰掉(aeb5c M1;ws-static 先紅在 r41_brainlib,r42_brainlib_reset_cannot_sign 也守)
k r40/widgets/aib-brain-lib/aib-brain-lib.js $'if (mineOf(S.st)) h += `<button type="button" class="bl-link" data-bl="reset"${S.busy ? \' disabled\' : \'\'}>' $'if (mineOf(S.st)) h += `<button type="button" class="bl-link" data-bl="reset"${dis()}>'
# CK511 不能簽被拒只寫「只能用預設」,沒講沒有改動(aeb5c N1;ws-static 先紅在 r41_brainlib,r42_brainlib_refused_says_unchanged 也守)
k r40/widgets/aib-brain-lib/aib-brain-lib.js "if (c === 'owner_cannot_sign') return t('defOnlyNo');" "if (c === 'owner_cannot_sign') return t('defOnly');"
# CK512 數字不照頁面語言,英文頁還寫「55 萬」(shell.js 是產生的檔，先紅在 r40_regen_equals_dist;r42_tk_num_lang 也守)
k r40/shell.js "if(l&&!/^zh/i.test(l))try{" "if(false)try{"
# CK513 Token 消耗那一塊的字不在翻譯表(r42_tk_words_lang)
k r40/r40-i18n.js "['開席以來 · {x} 起', [" "['開席以來 ‧ {x} 起', ["
# CK514 只找外框的 __r40Slots,主機列在 chat.html 那一框找不到(測試機 r42pre 實走;r42_plugin_set_tells_slots,shell / chat 兩個環境那條 r42_plugin_set_reaches_chat_frame 也獨立紅)
k r40/r40-plug.js "add(window); for (const f of document.querySelectorAll('iframe')) add(f.contentWindow); return L;" "add(window); return L;"
# CK515 日文 / 韓文數字是 43.5万 / 124만,{n} 只吃阿拉伯數字 ⇒ 那一行沒換(先紅在 r41_i18n_table_whole;r42_tk_words_lang 也守)
k r40/r40-i18n.js "['輸出 {x} · 新輸入 {y} · 另外重讀 {z}', [" "['輸出 {x} · 新輸入 {y} · 另外重讀 {n}', ["
# CK521 設定窗又出「換模型」(上面 AI 模型那格就能換;Andy 12-17;r42_sp_buttons_simple)
k r40/r40-seat.js "if (isStop(x) || isGo(x) || isMsw(x)) b.remove();" "if (isStop(x) || isGo(x)) b.remove();"
# CK522 開發用的鈕沒收進「更多」(r42_sp_buttons_simple)
k r40/r40-seat.js "else if (isDev(x)) { more.push(b); b.remove(); }" "else if (false) { more.push(b); b.remove(); }"
# CK523 開啟 / 關閉出錯那一顆(在跑卻給開啟;r42_sp_buttons_simple)
k r40/r40-seat.js "spa.insertAdjacentHTML('beforeend', s.run" "spa.insertAdjacentHTML('beforeend', !s.run"
# CK529 英文又寫「1 AIs」(P 換完不改單數;aeb5c r42pre N;r42_en_plural)
k r40/r40-i18n.js "      return sing(out, i);" "      return out;"
# CK530 「<b>1</b> 位 AI」數字在前一格時沒改單數(r42_en_plural_split_node)
k r40/r40-i18n.js $'if (pv && String(pv.textContent || \'\').trim() === \'1\') out = out.replace(SG1, \'$1$2\');' $'if (false) out = out.replace(SG1, \'$1$2\');'
# CK531 上方 AI 頁又把排隊中的席算成在跑(shell.js 產生檔，先紅在 r40_regen_equals_dist;r42_ai_page_queued 也守)
k r40/shell.js "const q=a.s.filter(qd).length,n=onCount(a)-q,m=a.s.length;" "const q=0,n=onCount(a),m=a.s.length;"
# CK532 排隊中那幾句不在翻譯表(r42_ai_page_queued_lang)
k r40/r40-i18n.js "['{n} 排隊中 / 共 {m} 席', [" "['{n} 排隊 / 共 {m} 席', ["
# CK533 下方「AI 在做什麼」排隊的席又寫成閒置(chat-room40 產生檔;r42_rooms_queued、r40_regen_equals_dist)
k r40/chat-room40.js "function want(s,i){if(window.__seatQueued?.(s.id))return" "function want(s,i){if(0)return"
# CK534 閒置格不再數排隊幾位(reason: r42_rooms_queued —— 它切出 live 那段直接跑,要 ['idle','閒置中',1];r40_regen_equals_dist 只是產生檔對不上的通用那條)
k r40/chat-room40.js "const q=r==='idle'&&by[r]?by[r].filter((x)=>window.__seatQueued?.(x.id)).length:0;" "const q=0;"
# CK535 排隊變了不重畫(重畫鍵少了排隊)(reason: r42_rooms_queued —— 它斷言重畫鍵含 L.map((x)=>window.__seatQueued?.(x.id)?1:0))
k r40/chat-room40.js "JSON.stringify([open,size,L.map((x)=>window.__seatQueued?.(x.id)?1:0).join(''),SV?" "JSON.stringify([open,size,SV?"
# CK545 「· 排隊 n」又併進格名，左欄非排隊的席讀成「閒置中 · 排隊 2」(aeb5c REVIEW-r42n3 M;reason: r42_left_col_no_queue_word —— 9ad07 TOOL-page-knife-own 12-18:原本整段 return 換掉,測試切 live 的錨點不見、語法不通,點名那條沒跑到;改成錨點留著、只在 return 前把排隊併進格名)
k r40/chat-room40.js ":0;return [r,n,q]});" ":0;if(q)n+=' · 排隊 '+q;return [r,n,q]});"
# CK546 左欄排隊的席沒寫排隊中(同一條測試的另一個方向)(reason: r42_left_col_no_queue_word —— 它切出 shell sst 直接跑,排隊的席要 ['load','排隊中'];r42_left_queued 也讀)
k r40/shell.js "if(CW?.f.contentWindow?.__seatQueued?.(o.code))return['load','排隊中'];" ""
# CK547 閒置格標題不再寫「· 排隊 n」(r42_left_col_no_queue_word)
k r40/chat-room40.js ".replace('<b>',q?'<i class=" ".replace('<b>',0?'<i class="
# CK548 AI 頁「這位的席位」排隊的又寫在跑(aeb5c REVIEW-r42n3 N;r42_ai_seats_queued)
k r40/r40-stop.js "const tag = x.on && queued(x.id) ?" "const tag = false ?"
# CK549 設定「席位」那格排隊的寫使用中(r42_ai_seat_field_queued)
k r40/shell.js "s?(qd(s)?'排隊中':s.on?" "s?(false?'排隊中':s.on?"
# CK550 選席位清單排隊的寫使用中(r42_ai_seat_field_queued)
k r40/shell.js "qd(x)?'排隊中':x.on?'使用中'" "false?'排隊中':x.on?'使用中'"
# CK551 「· 排隊 n」不在翻譯表(en / ja / ko 留中文;r42_rooms_queued_lang)
k r40/r40-i18n.js "['· 排隊 {n}', [" "['· 排隊候 {n}', ["
# CK524 舊 aibd(沒有 seat_brand_set)也送、或在頁面上假裝換了(r42_brand_old_aibd_no_switch)
k r40/r40-brand.js "if (!can() || !window.r40owner) return say(" "if (!window.r40owner) return say("
# CK525 換品牌不走本人驗證(改走一般 act;r42_brand_switch_owner_check)
k r40/r40-brand.js "const r = await window.r40owner.act('seat_brand_set', { seat_id: sid, brand: b }," "const r = await Promise.resolve('seat_brand_set', { seat_id: sid, brand: b },"
# CK526 被拒照樣把畫面改成新品牌(r42_brand_refused_unchanged)
k r40/r40-brand.js "const c = codeOf(e), O = window.r40owner," "o.c.brand = b; const c = codeOf(e), O = window.r40owner,"
# CK527 被拒沒寫「沒有改動」(r42_brand_refused_unchanged)
k r40/r40-brand.js "tr('沒有改動:{w}', { w: (NOT[c] && tr(NOT[c]))" "tr('{w}', { w: (NOT[c] && tr(NOT[c]))"
# CK528 設定窗沒有 AI 品牌那格(shell.js 是產生的檔，先紅在 r40_regen_equals_dist;r42_brand_row_hooked 也守)
k r40/shell.js $'${[\'brand\',\'model\',\'brain\',\'role\'].map(f=>fd(c,f))' $'${[\'model\',\'brain\',\'role\'].map(f=>fd(c,f))'
# CK516 花錢上限改走 ST.act(放寬不會叫本人確認窗;r43 Andy「照建議」/ afb95;r42_acct_cap_send)
k r40/r40-acct.js "try { const x = await window.r40owner.act('acct_key_cap', body, w('capWhat', { n: nm }));" "try { const x = await ST.act(Object.assign({ type: 'acct_key_cap' }, body));"
# CK517 反方向：收緊(aibd 200 loosen:false)也當成沒確認、不存(r43_cap_tighten_saves)
k r40/r40-acct.js "if (x && x.done === false) throw Object.assign(new Error('owner_check_pending')" "if (x && x.loosen !== true) throw Object.assign(new Error('owner_check_pending')"
# CK518 被拒沒寫「沒有改動」(r43_cap_refused_says_unchanged)
k r40/r40-acct.js "capNo: ['沒有改動，額度沒存:{w}'," "capNo: ['額度沒存:{w}',"
# CK519 確認窗又另外畫 aibd 沒給的「改前 —」(r46_cap_loosen_rows_from_aibd)
k r40/r40-acct.js "w('capWhat', { n: nm }));" "w('capWhat', { n: nm }), [['改前', '—']]);"
# CK520 沒有 r40owner 也給「設額度」(會繞過本人確認;r43_cap_no_owner_no_button)
k r40/r40-acct.js "const capOk = (r) => has('acct_key_cap') && r.cap && !!window.r40owner;" "const capOk = (r) => has('acct_key_cap') && r.cap;"
# CK538 body 多送 aibd 不收的欄位(18992 定案:多一個就 400 bad_seat_brand;r42_brand_switch_owner_check)
k r40/r40-brand.js "{ seat_id: sid, brand: b }, tr('把 {n}" "{ seat_id: sid, brand: b, idem_key: 'x' }, tr('把 {n}"
# CK539 aibd 回 done:false 也當成換好了(r43_brand_final_shape)
k r40/r40-brand.js "if (!r || r.done === false) throw" "if (!r) throw"
# CK540 交接摘要是 aibd 整理的，沒寫明(r43_brand_final_shape)
k r40/r40-brand.js "r.handoff === 'aibd_summary' ? tr(" "false ? tr("
# CK541 只認 acts 清單，不認 capabilities.seat_brand_set:true(r43_brand_final_shape)
k r40/r40-brand.js "(C.seat_brand_set === true ||" "(false ||"
# CK542 換之後才失敗(brand_start_failed)把 back 讀反(back:false 也說回到原本的;r43_brand_stopped_says_stopped)
k r40/r40-brand.js "(bd.back === true ? FULL.bsf_back : FULL.bsf_stopped)" "(bd.back !== false ? FULL.bsf_back : FULL.bsf_stopped)"
# CK552 先停了席才失敗的又寫成「沒有改動」(那一位其實停著;r43_brand_stopped_says_stopped)
k r40/r40-brand.js "text: f ? tr(f) : tr('沒有改動:{w}'" "text: false ? tr(f) : tr('沒有改動:{w}'"
# CK553 停不確定(stop_unconfirmed)沒叫人看停止卡(r43_brand_stopped_says_stopped)
k r40/r40-brand.js "    stop_unconfirmed: '沒有換品牌;這一位可能停著，看它的停止卡'," "    stop_unconfirmed_x: '沒有換品牌;這一位可能停著，看它的停止卡',"
# CK543 名稱太長或有特殊符號、驗證窗寫不下，沒說先改名稱(18992 定案;r43_cap_refused_says_unchanged)
k r40/r40-acct.js "window_text_too_long: ['名稱太長或有特殊符號，驗證窗寫不下;先改名稱再放寬'" "window_text_too_long: ['驗證窗放不下'"
# CK544 驗證窗沒確認(owner_check_not_approved)只吐代號(r43_cap_refused_says_unchanged)
k r40/r40-acct.js "    owner_check_not_approved: ['驗證窗沒有確認'," "    owner_check_not_approved_x: ['驗證窗沒有確認',"
# CK536 小尺寸自訂格右邊留白又被蓋回 8px,格名壓到 ⠿(r43_slot_grip_small_clickable)
k r40/r40-extra.css ".rm.z-s .rmcu{padding-right:26px}" ".rm.z-s .rmcu{}"
# CK537 ⠿ 沒疊在格名上面，點到的是格名(reason: r43_slot_grip_small_clickable)
k r40/r40-extra.css ".rm .rmcu .rmh{position:absolute;z-index:1;" ".rm .rmcu .rmh{position:absolute;"
# CK554 首句沒打進去也不給重送(afb95 r2 L1;r43_brand_resend_first_line)
k r40/r40-brand.js "const rs = r.first_line === false &&" "const rs = false &&"
# CK555 重送首句沒用 seat_input 送那一行(r43_brand_resend_first_line)
k r40/r40-brand.js "act('seat_input', { seat_id: n.resend.sid, text: n.resend.line }" "act('seat_input', { seat_id: n.resend.sid, text: '' }"
# CK556 沒有 summary_line 也出重送鈕(r43_brand_resend_first_line)
k r40/r40-brand.js "typeof r.summary_line === 'string' && r.summary_line ?" "true ?"
# CK557 讀不到交接單檔(handoff_unreadable_on_brand)只吐代號(r43_brand_stopped_says_stopped)
k r40/r40-brand.js "    handoff_unreadable_on_brand: '新品牌" "    handoff_unreadable_x: '新品牌"
# CK558 「升成受信任」又留在設定窗外面(r43 L2;r42_sp_buttons_simple)
k r40/r40-seat.js "b.matches('[data-sendback],[data-rcpask],[data-trust]')" "b.matches('[data-sendback],[data-rcpask]')"
# CK559 右上「使用中,不倒數」不在翻譯表(r43 N1;r43_lock_active_lang)
k r40/r40-i18n.js "    '使用中,不倒數': [" "    '使用中，不倒數': ["
# CK560 沒 shown 時「改前」又寫頁面自己記的品牌 / 模型(afb95 REVIEW-r43-integ N1;r43_brand_no_shown_no_before)
k r40/r40-brand.js "[[tr('改前'), tr('讀不到，以驗證窗為準')]," "[[tr('改前'), bName(was) + ' · ' + mName(was, o.c.model)],"
# CK607 更新的「檢查時間」又寫成 UTC,不是這台的本地時間(reason: r40_upd_vn_not_real —— 預期值改由頁面 vm 的 vmLocal 算之後,它還是要抓得到「不是本地時間」;afb95 附錄 25 T1)。這台時區是 UTC 時這把會活下來(本地 = UTC);12-18 量:Mac 與 三台測試機都是 Asia/Taipei
# knife-zone: Asia/Taipei
k r40/r40-upd.js "pad(d.getHours()) + ':' + pad(d.getMinutes());" "pad(d.getUTCHours()) + ':' + pad(d.getMinutes());"
# CK608 AI 登入「用完了 · 何時恢復」的時刻又寫成 UTC(reason: r40_acct_held_is_limit —— 同 CK607,afb95 附錄 25 T1;停用時刻 r40_acct_disable_rows 用同一個 hm 也會紅)。這台時區是 UTC 時這把會活下來
# knife-zone: Asia/Taipei
k r40/r40-acct.js "const hm = (sec) => { const d = new Date(sec * 1000); return String(d.getHours())" "const hm = (sec) => { const d = new Date(sec * 1000); return String(d.getUTCHours())"
# CK609 暫設 TZ 的檢查還原時停在 UTC(Windows 上 delete TZ 的樣子),之後用本地時間的預期全偏(reason: ws_static_tz_back_to_system —— ws-static 檔尾自我檢查;afb95 附錄 25 T2)。這台時區本來就是 UTC 時這把會活下來
# knife-zone: Asia/Taipei
kp test/ws-static.test.cjs "else if (SYS_TZ) process.env.TZ = SYS_TZ;" "else if (SYS_TZ) process.env.TZ = 'UTC';"
# CK610 淺色下行事曆裡的年份框、「今天 / 本週」欄又只翻成淺底、字還是淺色(淺底淺字,對比約 1.1;aeb5c 測試機實走、9ad07 定「整塊留深底」)(reason: r45_pv3_light_keep_dark_whole)
k r40/r40-extra.css ':root[data-theme=light] .artlay .artbox{background:var(--panel)}' ':root[data-theme=light] .artlay .artbox{background:var(--panel)}:root[data-theme=light] .cbcaldlg .ez2cal input,:root[data-theme=light] .cbsched,:root[data-theme=light] .cbcaldlg .ez2cal-dt .tag{background:var(--panel2)}'
# CK626 /model 選單又只寫別名(fable fable),看不到數字版號(reason: r45_cmd_model_version_shown —— Andy 12-18「沒有帶出數字版號,這非常重要」)
k r40/r40-cmd.js "const v = m && m.id ? verOf(s, m.id) : '';" "const v = '';"
# CK627 哪一家不照這一席:copilot 也有同名 id,先對到別家就查不到版號(reason: r45_cmd_model_version_shown)
k r40/r40-cmd.js "return (row && typeof row.provider === 'string' && row.provider) || " "return "
# CK628 外框拿不到時不退回原名字,選單和「已送出」那行寫成怪字(reason: r45_cmd_enter —— 沒外框的頁(舊測試的 mk)先錯;r45_cmd_model_no_frame_keeps_label 同一件事排在後面)
k r40/r40-cmd.js "    } catch (e) { return ''; }" "    } catch (e) { return '?'; }"
# CK629 單席對話也畫上共同對話的框(reason: r45_group_marker_not_on_seat;改的是產生檔,r40_regen_equals_dist 也會紅)
k r40/chat.css ".box.ctr:has(>.frh:not(.one))>.send{margin-top:24px;" ".box.ctr:has(>.frh)>.send{margin-top:24px;"
# CK630 共同對話那行字沒寫「房裡的 AI 都看得到」,本人以為有 @ 別席就看不到(reason: r45_group_marker_words_true —— afb95 REVIEW-r45pv7 M1)
k r40/chat.css '>.send::before{content:"● 共同對話 · 房裡的 AI 都看得到 · 沒有 @ 叫全部回、有 @ 只叫 @ 到的回"}' '>.send::before{content:"● 共同對話 · 沒有 @ 叫全部回、有 @ 只叫 @ 到的回"}'
# CK631 英文畫面那行還是中文(英文那條不見)(reason: r45_group_marker_four_languages)
k r40/chat.css ':root:lang(en) .box.ctr:has(>.frh:not(.one))>.send::before{content:"● Group chat · every AI here can read it · no @ asks all to reply; with @ only those you @"}' ''
# CK632 那行字用重點色:淺色、奶油底上淡金字讀不清(reason: r45_group_marker_box)
k r40/chat.css "font-weight:600;color:var(--text);pointer-events:none;" "font-weight:600;color:var(--gold);pointer-events:none;"
# CK633 「回到最新」又比右上 CPU / 溫度膠囊胖(回到 38 px)(reason: r45_back_cap_same_height —— Andy 12-18「這一顆太胖了」)
k r40/widgets/r40-widgets.css ".aibback{height:32px;min-height:32px;font-size:12px}" ".aibback{height:38px;min-height:38px;font-size:12px}"
# CK634 只壓高度、箭頭圓還是 38 px:圓凸出膠囊、看起來變扁(reason: r45_back_cap_scaled_not_squashed)
k r40/widgets/r40-widgets.css ".aibback>i{width:32px;height:32px}" ".aibback>i{width:38px;height:38px}"
# CK635 箭頭圖示沒跟著縮,在小一號的圓裡塞滿(reason: r45_back_cap_scaled_not_squashed)
k r40/widgets/r40-widgets.css ".aibback svg{width:15px;height:15px}" ".aibback svg{width:18px;height:18px}"
# CK656 日文那行少了「全員読めます」那段(三個外語有一語少就紅)(reason: r45_group_marker_can_read_four_languages —— afb95 M1;改的是產生檔,r40_regen_equals_dist 也會紅)
k r40/chat.css "共同チャット · ここの AI は全員読めます · @ なし" "共同チャット · @ なし"
# CK700 Enter 的 /model 又當一句話送給 CLI(真 CLI 不換)(reason: r45_cmd_enter —— aeb5c VERIFY-r45-pv7-model M4,Andy 15:18)
k r40/r40-cmd.js "if (c.name === 'model') { e.preventDefault(); e.stopImmediatePropagation(); modelCmd(s, c); return; }" "if (c.name === 'model') { return; }"
# CK701 整行打完按送出鈕,/model 沒攔下,當訊息送出(reason: r45_cmd_model_not_a_message —— M4)
k r40/r40-cmd.js "if (s && c && c.name === 'model') { e.preventDefault();" "if (false) { e.preventDefault();"
# CK702 選定之後沒有走 seat_model_set(reason: r45_cmd_model_version_shown —— M4:跟席位設定同一條)
k r40/r40-cmd.js "X.cmdSet(s, brandOf(s, m.id), m.id).then(" "Promise.resolve(null).then("
# CK703 別家(要重新啟動)也從對話框直接換(reason: r45_cmd_model_set_paths —— M4:重新啟動 + 指紋走席位設定的確認窗)
k r40/r40-model.js "if (!live(b)) return { text: tr('{b} 換模型要重新啟動這一位;請在席位設定換', { b }), bad: true };" "if (false) return { text: '', bad: true };"
# CK704 不看這一席自己的清單,不在清單的也送(aibd 會改走重新啟動)(reason: r45_cmd_model_set_paths —— M4)
k r40/r40-model.js "if (!L || !L.some((x) => x && (x.value === m || x.resolvedModel === m))) return" "if (false) return"
# CK705 沒換成那一行不標 warn,看起來像換好了(reason: r45_cmd_model_not_a_message —— M4)
k r40/r40-cmd.js "if (r && r.text) fin(r.text, r.bad ? 'warn' : '');" "if (r && r.text) say(s, r.text, '');"
# CK692 連按兩次開著,/compact 等指令第一下就寫「已送出」(其實沒送)(reason: r45_cmd_enter_twice —— aeb5c VERIFY-r45-pv7 M3,Andy 撞到)
k r40/r40-cmd.js "const sends = e.metaKey || e.ctrlKey || !enter2On() ||" "const sends = true || e.metaKey || e.ctrlKey || !enter2On() ||"
# CK694 /compact 等其他指令第一下照寫「已送出」(reason: r45_cmd_enter_twice —— M3 其他斜線指令同一條)
k r40/r40-cmd.js "if (!sends) return later(); // /compact" "if (false) return later(); // /compact"
# CK695 不看輸入框旁那個勾,一律當沒開(reason: r45_cmd_enter_twice —— 勾著時第一下就說已送出)
k r40/r40-cmd.js "return c ? c.checked === true : true;" "return false;"
# CK696 重讀 /version 沒擋重複,同一刻按兩次就問兩次(reason: r45_ver_refresh —— aeb5c VERIFY-r45-pv7-model M2)
k r40/r40-data.js "api.verRefresh = () => verP || (verP = " "api.verRefresh = () => (verP = "
# CK697 重讀到新版號卻沒重算 MODELS,左欄 / 席位設定下拉還是舊字、要 ⌘R(reason: r45_ver_refresh —— M2)
k r40/r40-data.js "if (ch && typeof MODELS === 'object' && MODELS) { models(MODELS, ve);" "if (ch && typeof MODELS === 'object' && MODELS) {"
# CK698 打開 /model 選單不請外框重讀(reason: r45_ver_refresh_callers —— M2:Andy 15:18 那張四列沒數字)
k r40/r40-cmd.js "if (R && typeof R.verRefresh === 'function') R.verRefresh().then(" "if (R && typeof R.verRefreshX === 'function') R.verRefresh().then("
# CK699 席位設定換模型成功後不重讀(reason: r45_ver_refresh_callers —— M2)
k r40/r40-model.js "window.r40data.verRefresh().catch(() => {}); // M2:換過去" "void 0; // M2:換過去"
# CK706 對話框 /model 換好之後不重讀 /version(reason: r45_ver_refresh_after_cmd_model —— M2 + M4)
k r40/r40-model.js "window.r40data.verRefresh().catch(() => {}); // M2:對話框" "void 0; // M2:對話框"
# CK715 清單裡有同名 custom 的 model,就改照字送給 CLI(reason: r45_slash_only_listed —— afb95 PREREVIEW-pv8 S2:頁面自己攔的先判)
k r40/r40-cmd.js "if (c.name === 'model') { e.preventDefault(); e.stopImmediatePropagation(); modelCmd(s, c); return; }" "if (c.name === 'model' && known(s, c.name) !== true) { e.preventDefault(); e.stopImmediatePropagation(); modelCmd(s, c); return; }"
# CK716 清單到了、沒有這個名字也照送(會被當一般文字丟給模型)(reason: r45_slash_only_listed —— 18992 FACTS:清單外的被當文字)
k r40/r40-cmd.js "if (known(s, c.name) === false && !clrHere(s, c)) {" "if (false) {"
# CK717 /heapdump 照送(會在席的家目錄桌面寫大檔)(reason: r45_slash_only_listed —— 9ad07)
k r40/r40-cmd.js "const OFF = { heapdump: '這個指令在這裡不開放' };" "const OFF = {};"
# CK718 送出後那行寫成「已執行」(reason: r45_slash_only_listed —— afb95 S5)
k r40/r40-cmd.js "say(s, '已把 /' + c.name + ' 交給這一席;有沒有照做,看它的回覆')" "say(s, '/' + c.name + ' 已執行')"
# CK719 按送出鈕的路不看清單(reason: r45_slash_only_listed —— 跟 Enter 同一條)
k r40/r40-cmd.js "        if (blocked(s, c)) {" "        if (false) {"
# CK720 名字或別名帶空白 / 隱形字元的列也收(reason: r45_slash_list_names —— afb95 S3)
k r40/r40-model.js "if (ns.every(okName)) ns.forEach(" "ns.forEach("
# CK721 名字不轉小寫,/Clear 對不到 clear(reason: r45_slash_list_names —— S3 小寫正規化)
k r40/r40-model.js "N.add(n.toLowerCase())" "N.add(n)"
# CK722 超過 64 字的名字也收(reason: r45_slash_list_names —— afb95 S4)
k r40/r40-model.js "n.length > 0 && n.length <= 64 &&" "n.length > 0 &&"
# CK723 「已交給」那行少了外語(reason: r45_slash_lines_four_languages —— 9ad07 四語)
k r40/r40-i18n.js "['── 已把 /{x} 交給這一席;有沒有照做,看它的回覆 ──', [" "['── 已把 /{x} 交給這一席X;有沒有照做,看它的回覆 ──', ["
# CK707 ⌘R 後對不到別名列就寫原始 id,不看預設實際用的那一版(reason: r45_ver_name_after_reload —— aeb5c VERIFY-r45-pv7-model L(a))
k r40/r40-data.js "return d && str(d.model_id) && d.model_id === m && str(d.version_label) ?" "return false ?"
# CK708 重讀到新版號,開著的席那格不跟著重算(reason: r45_ver_name_after_reload —— L(a))
k r40/r40-data.js "o.model = modelName(o.brand, o.mid); } catch" "void 0; } catch"
# CK709 找不到這一席時 differs 又回 false,shell 只在頁面上改字、不送也不說(reason: r40_model_ask_only_when_changed —— aeb5c VERIFY-r45-pv7-model L(b))
k r40/r40-model.js "if (!o || !o.c) return true;" "if (!o || !o.c) return false;"
# CK710 找不到這一席時 ask 默默收掉(reason: r45_model_pick_never_silent —— L(b),Andy r44 連選兩次沒反應)
k r40/r40-model.js "if (!o || !o.c) { note = { code: here()," "if (!o || !o.c) { return; note = { code: here(),"
# CK711 上一次還在送時再選,默默收掉(reason: r45_model_pick_never_silent —— L(b))
k r40/r40-model.js "if (busy) { note = { code: o.code," "if (busy) { return; note = { code: o.code,"
# CK712 開始那一行寫不出名字也不重讀,要 ⌘R(reason: r45_ver_miss_rereads_once —— aeb5c VERIFY-r45-pv7-model M2 補完)
k ws.js "if (j.model && mw === String(j.model) && typeof verMiss === 'function') verMiss(j.model); rows.push(" "rows.push("
# CK713 每次畫都重讀(沒擋同一個 id)(reason: r45_ver_miss_rereads_once —— 不輪詢)
k ws.js "if (!m || VER_MISS.has(m)) return; VER_MISS.add(m);" "if (!m) return;"
# CK714 只重讀這一頁,外框(左欄、席位設定)不跟著(reason: r45_ver_miss_rereads_once)
k ws.js "if (R && typeof R.verRefresh === 'function') R.verRefresh().catch(() => {}); } catch (e) { /* 外框讀不到" "} catch (e) { /* 外框讀不到"
# CK724 /heapdump 在清單裡沒灰掉(reason: slash_heapdump_grey —— 9ad07 預覽 8)
k ws.js "const SL_OFF = new Set(['heapdump']);" "const SL_OFF = new Set([]);"
# CK725 點了灰掉的 /heapdump 照樣放進輸入框(reason: slash_heapdump_grey)
k ws.js "    if (SL_OFF.has(String(name).toLowerCase())) return; // 灰掉的不放進輸入框" "    // 灰掉的不放進輸入框"
# CK684 勾選項又同時畫圓點和 ☑(reason: r46_md_task_one_mark —— aeb5c VERIFY-r45-pv7 M1)
k ws.css ".md-ul li.md-chk{list-style:none}" ""
# CK685 勾選項沒帶 md-chk,圓點拿不掉(reason: md_list_task —— 舊的清單形狀那條先紅;r46_md_task_one_mark 同一件事排在後面)
k ws.js $'h += `<li${box ? \' class="md-chk"\' : \'\'}>' 'h += `<li>'
# CK726 光棒那組沒標 cur(第二階不亮)(reason: slash_three_tone_group —— Andy 12-18 三階底色)
k ws.js '<div class="slgrp${sel >= off && sel < off + Xs.length ? '"' cur'"' : '"''"'}" role="group"' '<div class="slgrp" role="group"'
# CK727 每組都標 cur(三階分不出來)(reason: slash_three_tone_group)
k ws.js '${sel >= off && sel < off + Xs.length ? '"' cur'"' : '"''"'}' ' cur'
# CK728 第二階沒寫底色(reason: slash_three_tone_css)
k ws.css '.slpop .slgrp.cur{background:var(--sl2);box-shadow:inset 4px 0 0 var(--gold2)}' '.slpop .slgrp.cur{}'
# CK729 第三階跟第二階一樣深(reason: slash_three_tone_css)
k ws.css 'color-mix(in srgb,var(--text) 22%,var(--panel))' 'color-mix(in srgb,var(--text) 14%,var(--panel))'
# CK730 hover 又自己上色:滑鼠那列和鍵盤那列兩列第三階(reason: slash_three_tone_css —— 只亮一列,9ad07 預覽 8)
k ws.css '.slpop .slr.on{background:var(--sl3)}' '.slpop .slr.on,.slpop .slr:hover{background:var(--sl3)}'
# CK731 對不到 / 只對到一部分時選單又預選第一列(連按兩次 Enter 就換成人沒打的模型)(reason: r45_cmd_model_miss_no_preselect —— 預覽 8 M-a,aeb5c p5-outoflist)
k r40/r40-cmd.js "open(s, H.length ? H : L, miss(c.arg, H.length), true);" "open(s, H.length ? H : L, miss(c.arg, H.length));"
# CK732 沒選(-1)按 Enter 也送第一列(reason: r45_cmd_model_miss_no_preselect)
k r40/r40-cmd.js "if (!P || !(k >= 0)) return;" "if (!P) return; k = Math.max(0, k);"
# CK733 只對到一部分(fab)也當成對到、直接換(reason: r45_cmd_model_miss_no_preselect —— S3 完整相等)
k r40/r40-cmd.js "    const E = exact(c.arg, L);" "    const E = match(c.arg, L);"
# CK734 選單開著時打字過濾,光棒留在舊位置(reason: r45_cmd_model_miss_no_preselect)
k r40/r40-cmd.js "P.sel = E.length === 1 ? P.items.indexOf(E[0]) : c.arg ? -1 : Math.min(P.sel, P.items.length - 1);" "P.sel = Math.max(0, Math.min(P.sel, P.items.length - 1));"
# CK735 對不到那句沒寫怎麼做(reason: r45_cmd_enter)
k r40/r40-cmd.js "用 ↑↓ 選一個再按 Enter,或到席位設定換。這一席可選:'" "這一席可選:'"
# CK736 完整名字改成開頭一樣也算(reason: r45_cmd_model_miss_no_preselect)
k r40/r40-cmd.js ".concat(fam(m)).some((x) => x && x === k)" ".concat(fam(m)).some((x) => x && x.startsWith(k))"
# CK737 只打 /model 按 Enter 開的選單又預選第一列(連按兩次 Enter 就換成人沒選的模型)(reason: r45_cmd_model_bare_no_preselect —— 9ad07 M-a 續)
k r40/r40-cmd.js "      open(s, L, '', true); return;" "      open(s, L); return;"
# CK738 打「/model 」(input)開的選單又預選第一列(reason: r45_cmd_model_bare_no_preselect)
k r40/r40-cmd.js "open(s, models(s).list, '', true);" "open(s, models(s).list);"
# CK739 第二階退回幾乎看不出來的 6%(reason: slash_three_tone_css —— 9ad07 看 aeb5c q4 兩張:第二階分不出)
k ws.css '.slpop{--sl2:color-mix(in srgb,var(--text) 14%,var(--panel));' '.slpop{--sl2:color-mix(in srgb,var(--text) 6%,var(--panel));'
# CK740 第三階那一列的字沒提亮(底變亮後灰字對比掉到 2 多)(reason: slash_three_tone_css)
k ws.css '.slpop .slr.on .slkind{color:var(--text)}' '.slpop .slr.on .slkind{}'
# CK741 滑鼠把光棒移到別組時,第二階(組底色 + 左邊色條)沒跟過去(reason: r45_menu_one_lit)
k ws.js "g.classList.toggle('cur', g.contains(r))" "g.classList.toggle('cur', false)"
# CK762 「現在用的 / 已經是」退回 id 直接比(換過之後存完整 id 的席對不到,選回現在那個會再送一次)(reason: r45_cmd_model_cur_same —— 預覽 8 C6,aeb5c C5)
k r40/r40-cmd.js "same = (x, y) => x === y || !!(R && typeof R.sameVer" "same = (x, y) => x === y || false && !!(R && typeof R.sameVer"
# CK763 沒指定模型的席不標預設實際用的那一版(reason: r45_cmd_model_cur_same)
k r40/r40-cmd.js "    return !!d && same(m.id, d);" "    return false;"
# CK764 預設那一列沒寫「預設」(reason: r45_cmd_model_cur_same)
k r40/r40-cmd.js $'${cur ? \'● 現在用的\' : \'● 現在用的(預設)\'}' '● 現在用的'
# CK765 打字對上現在那一版又送一次 seat_model_set(reason: r45_cmd_model_cur_same)
k r40/r40-cmd.js "if (E.length === 1) { const m = E[0]; if (isCur(s, m, M.cur)) say(" "if (E.length === 1) { const m = E[0]; if (m.id === M.cur) say("
# CK766 舊的換模型按鈕(ws.js msw)「現在用的」退回 id 直接比(reason: r45_model_cur_same_elsewhere)
k ws.js "if (!cur) return false; if (id === cur) return true; try {" "if (!cur) return false; return id === cur; try {"
# CK767 模型挑選窗換過的席沒有一格亮(reason: r45_model_cur_same_elsewhere —— r40-split S57)
k r40/shell.js $'${v===PK.v||(PK.f===\'model\'&&window.r40data&&r40data.sameVer&&' '${v===PK.v||(false&&window.r40data&&r40data.sameVer&&'
# CK768 淺底(淺色 / 奶油)第三階沒加深,第二→三階擠在一起(reason: slash_three_tone_css —— 9ad07 C5 三張真截圖)
k ws.css ':root[data-theme=light] .slpop{--sl3:color-mix(in srgb,var(--gold) 24%,color-mix(in srgb,var(--text) 28%,var(--panel)))}' ''
# CK769 金條退回 3px --gold(淺底幾乎看不到)(reason: slash_three_tone_css)
k ws.css 'box-shadow:inset 4px 0 0 var(--gold2)}' 'box-shadow:inset 3px 0 0 var(--gold)}'
# CK770 「在開發」退回一般段落,不是自己捲的橫框(reason: r45_pv_dialog_fits —— Andy 12-18「中間的說明,改成橫框置中,可捲軸下拉」)
k r40/r40-set.js '<div class="r40pvwh" role="region" tabindex="0" aria-label="在開發什麼">在開發:' '<p>在開發:'
# CK771 確認窗不限高,內容一長就超出畫面、按鈕點不到(reason: r45_pv_dialog_fits)
k r40/r40-extra.css '.ov>.sys{max-height:calc(100vh - 36px' '.ov>.sys{min-height:calc(100vh - 36px'
# CK772 橫框不自己捲(reason: r45_pv_dialog_fits)
k r40/r40-extra.css 'max-height:min(28vh,220px);overflow-y:auto;overscroll-behavior:contain;scrollbar-width:thin;width:100%' 'max-height:min(28vh,220px);overflow-y:visible;overscroll-behavior:contain;scrollbar-width:thin;width:100%'
# CK773 按鈕跟著一起被壓縮、擠出畫面(reason: r45_pv_dialog_fits)
k r40/r40-extra.css '.sys[data-r40pvdlg]>.acts{flex:none}' '.sys[data-r40pvdlg]>.acts{flex:1}'
# CK774 五條提醒不能捲(reason: r45_pv_dialog_fits)
k r40/r40-extra.css '.sys[data-r40pvdlg] .r40pvl{flex:1 1 auto;min-height:4em;overflow-y:auto' '.sys[data-r40pvdlg] .r40pvl{flex:1 1 auto;min-height:4em;overflow-y:visible'
# CK775 舊頁(ws.js #pvdlg)的「在開發」不限高(reason: r45_pv_dialog_fits)
k ws.css '.pvd .pvwh{max-height:min(28vh,220px);overflow-y:auto' '.pvd .pvwh{max-height:none;overflow-y:auto'
# CK776 新的捲動區沒登記(reason: sc_css_not_listed)
k ws.js "'.perflog', '.pvwh']" "'.perflog']"
# CK777 橫框的 aria-label 沒四語(reason: r45_pv_dialog_fits)
k r40/r40-i18n.js "'在開發什麼': ['What is being built', " "'在開發什麼x': ['What is being built', "
# CK778 兩個別名對到同一個 model_id 也算同一個:席在 opus 選 opus[1m] 寫「已經是」不送、席位設定灰掉(reason: r45_samever_alias_clash —— afb95 M1)
k r40/r40-data.js 'return a === id(y) && L.filter((z) => z.model_id === a).length < 2; };' 'return a === id(y); };'
# CK779 對到兩列還算同一個(reason: r45_samever_alias_clash)
k r40/r40-data.js '.filter((z) => z.model_id === a).length < 2; };' '.filter((z) => z.model_id === a).length < 3; };'
# CK780 聊天框 /model 換好,外框左欄與設定那格不跟著變(要 ⌘R)(reason: r45_model_switch_syncs_frame —— aeb5c 走 C6 第 1、2 點)
k r40/r40-model.js 'seatModel(sid, m); chatReload(); // C7 第五顆' '// C7 第五顆'
# CK781 席位設定換好,聊天框那一席不跟著變(/model「已經是」不對)(reason: r45_model_switch_syncs_frame)
k r40/r40-model.js 'o.model = colName(a.b, m); seatModel(sid, m); };' 'o.model = colName(a.b, m); };'
# CK782 設定窗那格(o.c,第一次開設定窗做出來後一直沿用)不改 ⇒ 還寫舊的(reason: r45_model_switch_syncs_frame)
k r40/r40-model.js 'if (o.c && o.c.model !== m) { o.c.model = m; ch = true; }' ''
# CK783 人格卡的席不改(reason: r45_model_switch_syncs_frame)
k r40/r40-model.js '=== c5) && x.m !== m) { x.m = m; ch = true; }' '=== c5) && x.m !== m) { ch = true; }'
# CK784 設定點一樣的(資料舊了)又變回「沒反應也沒字」(reason: r45_model_switch_syncs_frame —— aeb5c 第 3 點)
k r40/r40-model.js 'if (!d && b === o.c.brand) { note' 'if (false) { note'
# CK785 聊天框交回來的 seats 又回頭改聊天框(來回)(reason: r45_model_switch_syncs_frame)
k r40/r40-model.js 'seatModel(String(x.seat_id), x.model, false)' 'seatModel(String(x.seat_id), x.model, true)'
# CK786 席位設定換完不請聊天框重讀 seats(reason: r45_model_switch_syncs_frame)
k r40/r40-model.js 'arm(); chatReload();' 'arm();'
# CK787 聊天框讀到 seats 不交給外框(別的分頁換的跟不上)(reason: r45_model_switch_syncs_frame)
k ws.js 'M.sync(S.seats.map(' 'M.sync([].map('
# CK788 聊天框那一席改了不重畫(reason: r45_model_switch_syncs_frame)
k ws.js 's.model = m; render(); };' 's.model = m; };'
# CK789 /model 選單滑鼠移動不搶光棒(畫面亮的跟 Enter 送的不是同一列)(reason: r45_menu_one_lit —— 9ad07 預覽 8,FACTS 第 1 點)
k r40/r40-cmd.js "document.addEventListener('mousemove', hover, true);" "document.addEventListener('mouseover', hover, true);"
# CK790 /model 選單座標沒變的 mousemove(捲動 / 重畫補發的)也搶光棒:鍵盤移過去又被滑鼠位置搶回(reason: r45_menu_one_lit)
k r40/r40-cmd.js 'same = e.clientX === mx && e.clientY === my;' 'same = false;'
# CK791 斜線清單座標沒變的 mousemove 也搶光棒(reason: r45_menu_one_lit)
k ws.js 'same = SL.mx === e.clientX && SL.my === e.clientY;' 'same = false;'
# CK792 /model 選單 hover 又自己上色(兩列同時亮)(reason: r45_menu_one_lit)
k r40/r40-extra.css '.cmdpop .cmdr.on{background:var(--cm3)}' '.cmdpop .cmdr.on,.cmdpop .cmdr:hover{background:var(--cm3)}'
# CK793 深色光棒退回寫死的色碼(reason: r45_menu_one_lit —— 顏色只用佈景變數)
k r40/r40-extra.css '.cmdpop{--cm3:color-mix(in srgb,var(--gold) 16%' '.cmdpop{--x:#3a2f12;--cm3:color-mix(in srgb,var(--gold) 16%'
# CK794 default 那一列也算進「幾列對到」:opus 永遠兩列對到、永遠標不出現在用的(reason: r45_samever_default_row —— 18992 實測 claude 2.1.351)
k r40/r40-data.js ".filter((z) => z && z.id !== 'default')" '.filter((z) => z)'
# CK795 預設席(aibd 回 model null ⇒ '')被當成沒資料跳過:被拒後左欄停在 sonnet 到重新整理(reason: r45_model_sync_back_to_default —— afb95 C8 M1,aeb5c 實走重現)
k r40/r40-model.js "if (!sid || typeof m !== 'string') return false;" 'if (!sid || !m) return false;'
# CK796 聊天框交過來的空 model 不往下送(reason: r45_model_sync_back_to_default)
k r40/r40-model.js "typeof x.model === 'string' && seatModel(" 'x.model && seatModel('
# CK797 同步改名字時用去掉「最新」的句子用名字:釘 haiku 的席被拒後回 Haiku,少了「· 最新」(reason: r45_model_sync_name_latest —— aeb5c C8 對照組)
k r40/r40-model.js 'o.mid = m; o.model = colName(o.brand, m); ch = true;' 'o.mid = m; o.model = nameOf(o.brand, m); ch = true;'
# CK798 左欄 / 設定那格只比前 5 碼:前 5 碼一樣的別席換了也跟著變(reason: r45_model_sync_full_id —— afb95 N2)
k r40/r40-model.js 'const f = full(o.code); if (f ? f !== sid : o.code !== c5) continue;' 'if (o.code !== c5) continue;'
# CK799 人格卡的席只比前 5 碼(reason: r45_model_sync_full_id)
k r40/r40-model.js '(full(x.id) ? full(x.id) === sid : x.id === c5)' 'x.id === c5'
# CK800 cli_list 補的列算成真型號:claude 的挑選窗只剩那一列,預設與 fable / opus / sonnet / haiku 都不見(reason: r45_models_cli_list_appended —— 9ad07 C9 (d))
k r40/r40-data.js "L = A0.filter((m) => m.source !== 'cli_list'), real" 'L = A0, real'
# CK801 cli_list 的列沒加進挑選窗(席正在用的型號沒有自己的列)(reason: r45_models_cli_list_appended)
k r40/r40-data.js '.concat(cli.map((m) => [String(m.id), verLabel(m)]))' ''
# CK802 預設模型下拉也列 cli_list 的列(選了 aibd 回 400 default_model_not_listed)(reason: r45_models_cli_list_appended —— 18992 / afb95 N2)
k ws.js 'filter((m) => m && m.id && !m.cli);' 'filter((m) => m && m.id);'
# CK803 /model 座標只在選單開著時記:選單出現在停著的滑鼠底下,補發的 mousemove 把 sel 從 -1 搶成滑鼠下那一列,不預選破了(reason: r45_menu_one_lit —— afb95 C9 審 M1)
k r40/r40-cmd.js 'const first = mx === null, same' 'if (!P || !pop) return; const first = false, same'
# CK804 斜線清單同上:補發的 mousemove 把光棒從第 0 列搶走(reason: r45_menu_one_lit)
k ws.js 'const first = SL.mx == null, same' 'if (!SL.open) return; const first = false, same'
# CK742 這個帳號不能用的列沒灰(reason: r46_models_of_rows —— 18992 DESIGN-model-rows-per-account r2,afb95 M4:頁面灰、點不到)
k r40/r40-model.js "m.unavailable === true ? tr(MO_WHY[m.why] || MO_WHY.not_available) : '', m.unavailable === true]" "'', false]"
# CK743 沒記到帳號也照 models_of 列(空清單,人沒得選)(reason: r46_models_of_rows —— 18992 r2 補:沒帳號紀錄照 /version 列、不灰)
k r40/r40-model.js "if (!r || !r.account) return base;" "if (!r) return base;"
# CK744 舊 aibd 沒有 models_of 也去問(reason: r46_models_of_rows)
k r40/r40-model.js "if (!b || !moHas()) return null;" "if (!b) return null;"
# CK745 每畫一次挑選窗就問一次(不是 8 秒內不重讀)(reason: r46_models_of_rows —— 18992 r2 第 3 點)
k r40/r40-model.js "Date.now() - o.at >= 8000" "Date.now() - o.at >= 0"
# CK746 回來的品牌跟問的不同也照用(reason: r46_models_of_rows)
k r40/r40-model.js "|| r.brand !== b) return;" ") return;"
# CK747 開著的席也只問品牌(新席的帳號),不是這一席跑的帳號(reason: r46_models_of_ask —— afb95 M3 不借新席的帳號)
k r40/r40-model.js "return sid ? 'seat:' + sid : 'brand:' + b;" "return 'brand:' + b;"
# CK748 挑選窗的模型列不從 mRows 來(照舊 MODELS,不分帳號)(reason: r46_models_of_pick_hooked —— r40-split S57)
k r40/shell.js "...MODELS[b]&&(window.r40model&&r40model.mRows?r40model.mRows(" "...MODELS[b]&&(false&&r40model.mRows?r40model.mRows("
# CK749 不能用的列沒標 off / aria-disabled(reason: r46_models_of_pick_hooked —— S58)
k r40/shell.js $'${st===\'不能用\'?\' off" aria-disabled="true\':\'\'}' ''
# CK750 點不能用的列照樣選(reason: r46_models_of_pick_hooked —— S59)
k r40/shell.js "if(PK&&PK.f==='model'&&[...document.querySelectorAll('#pop .tile.off')]" "if(false&&[...document.querySelectorAll('#pop .tile.off')]"
# CK751 不能用的列看起來跟一般列一樣(reason: r46_models_of_pick_hooked)
k r40/r40-extra.css ".pop .tile.off{opacity:.5;cursor:default}" ".pop .tile.off{}"
# CK752 /model 選單點灰的列照樣送 seat_model_set(reason: r46_cmd_model_off —— afb95 M4:頁面不送)
k r40/r40-cmd.js "    if (m.unavailable) { offSay(s, m); return; }" ""
# CK753 打字完整對上灰的列照樣送(reason: r46_cmd_model_off)
k r40/r40-cmd.js "if (E.length === 1 && E[0].unavailable) { offSay(s, E[0]); return; }" ""
# CK754 灰的列沒標 off / aria-disabled(reason: r46_cmd_model_off)
k r40/r40-cmd.js $'${m.unavailable ? \' off" aria-disabled="true\' : \'\'}' ''
# CK755 這一席帳號的清單讀完,開著的選單不重畫(第一次開永遠不灰)(reason: r46_cmd_model_off)
k r40/r40-cmd.js "if (b) X.mReady(b, s).then(" "if (false) X.mReady(b, s).then("
# CK756 /model 的列不照這一席的帳號(reason: r46_cmd_model_off)
k r40/r40-cmd.js "const R = X.mRows(b, s, " "const R = null && X.mRows(b, s, "
# CK757 外框沒有每帳號清單時,把 /version 新席帳號的「不能用」套到這一席(reason: r46_cmd_model_off —— 18992 r2:舊的 unavailable 只給舊路)
k r40/r40-cmd.js "m && m.unavailable ? Object.assign({}, m, { unavailable: false }) : m" "m"
# CK758 名字尾巴的括號段不去掉,「Opus 5.5 (1M)」不算 opus 家族(reason: r46_cmd_family_brackets —— 9ad07 N1)
k r40/r40-cmd.js "for (let i = 0; i < 4 &&" "for (let i = 0; i < 0 &&"
# CK759 灰的列那一行少了外語(reason: r46_cmd_model_lang)
k r40/r40-i18n.js "['── /model {x}:{y};沒有送出 ──', [" "['── /model {x}:{y};沒有送出了 ──', ["
# CK760 對話框給完整席號時當成品牌問(拿到新席帳號的清單)(reason: r46_models_of_ask)
k r40/r40-model.js '(/^seat_[0-9a-f]{16}$/.test(seat) ? seat : full(seat))' "full(seat)"
# CK761 mReady 不等這一次讀完就說好了(對話框選單拿不到灰)(reason: r46_models_of_ask)
k r40/r40-model.js "return o ? o.p.then(() => {}, () => {}) : Promise.resolve(); }" "return Promise.resolve(); }"
# CK805 /doctor 還在 NOT_HERE 裡攔下(18992 實測 doctor 會交給模型)(reason: r46_slash_measured)
k r40/r40-cmd.js "  const NOT_HERE = { color:" "  const NOT_HERE = { doctor: '', color:"
# CK806 /fast 沒攔,照送(從 AIB 送會回這裡不能用)(reason: r46_slash_measured)
k r40/r40-cmd.js "focus: '', fast: '', 'terminal-setup'" "focus: '', 'terminal-setup'"
# CK807 aibd 回 slash_refused 時頁面寫「沒送出:slash_refused」(露代號)(reason: r46_slash_measured)
k ws.js "=== 'slash_refused') return '這個指令不能從 AIB 打給 AI;什麼都沒送出';" "=== 'slash_refused_x') return '';"
# r46 「AI 登入」每列「編輯」(Andy 12-18「為什麼 沒有編輯?」;9ad07):改名 acct_label、重綁用的瀏覽器 acct_browser
# CK815 「編輯」鈕不見了(reason: r46_acct_edit_button)
k r40/r40-acct.js 'edOk(r) ? `<button type="button" data-r40ed=' 'false ? `<button type="button" data-r40ed='
# CK816 開編輯不收設額度的框(兩個框疊在同一列)(reason: r46_acct_edit_open)
k r40/r40-acct.js "ST.edB = ST.edB0 = r.ed.br; ST.capAt = ''; ST.capV = '';" "ST.edB = ST.edB0 = r.ed.br;"
# CK817 名稱沒動也送(aibd 的預設名「主帳號」被存成本人取的名,之後不再跟語系)(reason: r46_acct_edit_unchanged_not_sent)
k r40/r40-acct.js "nameCh = has('acct_label') && name !== String(ST.edV0 || '').trim()," "nameCh = has('acct_label'),"
# CK818 改名送錯帳號代號(reason: r46_acct_edit_rename_send)
k r40/r40-acct.js "{ type: 'acct_label', id, label: name }" "{ type: 'acct_label', id: r.mv.pv, label: name }"
# CK819 41 個字也送(reason: r46_acct_edit_len_refused)
k r40/r40-acct.js "Array.from(name).length <= 40)) {" "Array.from(name).length <= 400)) {"
# CK820 名稱長度照 UTF-16 數(40 字裡有表情符號被擋;aibd 照碼點數)(reason: r46_acct_edit_len_code_points)
k r40/r40-acct.js "!(Array.from(name).length >= 1 && Array.from(name).length <= 40)" "!(name.length >= 1 && name.length <= 40)"
# CK821 名稱被拒還接著送瀏覽器(reason: r46_acct_edit_refused)
k r40/r40-acct.js "if (brCh && !bad) {" "if (brCh) {"
# CK822 被拒的原因露代號(不走四語表)(reason: r46_acct_edit_refused)
k r40/r40-acct.js "return W[c] ? w(c) : lwhy(c); };" "return lwhy(c); };"
# CK823 選「這個頁面的瀏覽器」送成空字(aibd 只收 null)(reason: r46_acct_edit_browser_null)
k r40/r40-acct.js "browser: ST.edB || null });" "browser: ST.edB });"
# CK824 API Key 的列也出瀏覽器那一格(它不重綁)(reason: r46_acct_edit_browser_only_relink_rows)
k r40/r40-acct.js "has('acct_browser') && !!(r && r.rl) && Array.isArray(ST.brs);" "has('acct_browser') && Array.isArray(ST.brs);"
# CK825 aibd 記的瀏覽器這台找不到就不列(選單掉回第一項,一存就被換掉)(reason: r46_acct_edit_browser_kept)
k r40/r40-acct.js "if (L && ST.edB && !L.some((x) => x.id === ST.edB)) L.push(" "if (false) L.push("
# CK826 瀏覽器被拒還把框收掉(reason: r46_acct_edit_refused)
k r40/r40-acct.js "if (!bad) edShut();" "edShut();"
# CK827 「編輯」不跟 <html lang>(reason: r46_acct_edit_four_lang)
k r40/r40-acct.js "edit: ['編輯', 'Edit', '編集', '편집']" "edit: ['編輯', '編輯', '編輯', '編輯']"
# CK828 瀏覽器清單收進壞的項(沒有 name 的)(reason: r46_acct_edit_browser_pick)
k r40/r40-acct.js "ST.brs = b.browsers.filter((x) => x && typeof x.id === 'string' && typeof x.name === 'string');" "ST.brs = b.browsers.filter((x) => x);"
# CK829 沒存成的原因寫回清單最底下(離編輯框很遠,看不到;9ad07 12-18)(reason: r46_acct_edit_refused;r46_acct_edit_why_in_box 也紅)
k r40/r40-acct.js "if (bad) { ST.edErr = said.join(w('semi')); ST.msg = ''; } else {" "if (false) { ST.edErr = said.join(w('semi')); ST.msg = ''; } else {"
# CK830 主帳號的框少了「改名後不再跟語系」那一行,或每一列都寫(reason: r46_acct_edit_default_hint)
k r40/r40-acct.js "dfl: a.label_kind === 'default' };" "dfl: false };"
k r40/r40-acct.js "dfl: a.label_kind === 'default' };" "dfl: true };"
# CK831 花錢上限確認窗的列名不換語言(標題照 aibd 的中文;reason: r46_cap_rows_four_lang)
k r40/r40-owner.js "first.shown.map((x) => [kt(String((x && x.k) || ''))," "first.shown.map((x) => [(String((x && x.k) || '')),"
# CK835 列的值也拿去換(帳號取名叫「上限」就被改掉;reason: r46_cap_rows_four_lang)
k r40/r40-owner.js "String((x && x.v) || '')])" "kt(String((x && x.v) || ''))])"
# CK836 有結果了，「送出中…」那一行還留著(r45_cmd_model_not_a_message)
k r40/r40-cmd.js "fin = (t, k) => { w.text = t; w.kind = k;" "fin = (t, k) => { say(s, t, k);"
# CK837 「最近使用」少了日文(先紅在 r41_i18n_table_whole;後面還有 r46_slash_recent_lang)
k r40/r40-i18n.js "['Recently used', '最近使ったもの'," "['Recently used', '',"
# CK808 打字 /clear 成功後還留著「等它回」(清空不會有回覆)(reason: r46_clear_typed_page —— 18992 DESIGN-conversation-reset r5)
k ws.js '    delete S.wait[id]; // 清空不會有回覆' '    // 清空不會有回覆'
# CK809 /clear 被拒(409)時頁面露代號、不寫白話(reason: r46_clear_typed_page)
k ws.js 'if (m) { e.pageMsg = m; clrSay(seatId, m, true); }' 'if (false) { e.pageMsg = m; clrSay(seatId, m, true); }'
# CK810 claude 席打 /clear 還寫「已交給這一席」(其實是 aibd 照交接單清空)(reason: r46_clear_typed_cmd)
k r40/r40-cmd.js '    if (clrHere(s, c)) return; // r46' '    // r46'
# CK811 codex 席的 /new 也當成清空(不寫已交給、不擋清單外)(reason: r46_clear_typed_cmd —— 18992 N3)
k r40/r40-cmd.js "clrOn() && brandOf(s, '') === 'claude'" 'clrOn()'
# CK812 /clearx 也當成 /clear(reason: r46_clear_typed_page)
k ws.js 'const CLR_RE = /^\s*\/(clear|reset|new)(\s|$)/i;' 'const CLR_RE = /^\s*\/(clear|reset|new)/i;'
# CK813 第一句沒送進去也把交接單標成用掉(那份其實還在板上)(reason: r46_clear_typed_page)
k ws.js "if (r.first_line !== false && typeof h.at === 'string')" "if (typeof h.at === 'string')"
# CK814 卡片答案打 /clear 被拒時頁面露代號(reason: r46_clear_typed_page)
k ws.js "=== 'clear_not_a_card_answer') return" "=== 'clear_not_a_card_answer_x') return"
# CK832 aibd 沒列 typed_clear 也當成會照交接單清空(對話被清掉、畫面一句話都沒有;reason: r46_clear_no_capability_as_before)
k r40/r40-cmd.js "&& clrOn() && brandOf(s, '')" "&& brandOf(s, '')"
# CK833 讀不到是哪一家也當成 claude(reason: r46_clear_no_capability_as_before —— afb95 L1)
k r40/r40-cmd.js "brandOf(s, '') === 'claude';" "['', 'claude'].includes(brandOf(s, ''));"
# CK834 能力不是 true 也算有(reason: r46_clear_typed_page)
k ws.js 'S.version.capabilities.typed_clear === true' 'S.version.capabilities.typed_clear'
# CK842 按送出鈕送 /clear 又先寫「已交給」(aeb5c L1;reason: r46_clear_typed_button)
k r40/r40-cmd.js "if (!clrHere(s, c)) handed(s, c);" "handed(s, c);"
# CK843 同一份交接單重送也寫「開了新的一段」(aeb5c L2;reason: r46_clear_typed_page)
k ws.js "if (r.replayed === true) {" "if (false) {"
# CK844 帶附件打 /clear 沒擋:清了對話又丟附件(afb95 L2;reason: r46_clear_keeps_attachments)
k ws.js "if (typeof clrFiles === 'function') clrFiles(seatId, text); if (CT.att" "if (CT.att"
# CK845 別家的席帶附件打 /clear 也擋(reason: r46_clear_keeps_attachments)
k ws.js "if (!s || pvKey(s.provider) !== 'claude') return;" "if (!s) return;"
# CK636 草稿暫存預設秒數不是 3(reason: r46_draft_saved_after_pause —— 先紅;r46_draft_secs_setting 排在後面 —— 9ad07「預設 3 秒、設定 1–30」)
k ws.js "DS_SECS_KEY)); } catch (e) { /* 讀不到用預設 */ } return Number.isInteger(v) && v >= 1 && v <= 30 ? v : 3;" "DS_SECS_KEY)); } catch (e) { /* 讀不到用預設 */ } return Number.isInteger(v) && v >= 1 && v <= 30 ? v : 5;"
# CK637 一打字就存、不等停手(reason: r46_draft_saved_after_pause —— Andy「打完字停下來的 n 秒內」)
k ws.js "DS.t = setTimeout(() => dsSave(m), dsSecs() * 1000);" "dsSave(m);"
# CK638 再打字沒取消前一個排著的存檔(一直打會一直存)(reason: r46_draft_saved_after_pause)
k ws.js "if (!DRAFTS_HERE) return; clearTimeout(DS.t); if (DS.t" "if (!DRAFTS_HERE) return; if (DS.t"
# CK639 只存在分頁卻寫「已儲存」(reason: r46_draft_saved_after_pause —— 9ad07「字照實…不寫『已儲存』」)
k ws.js "saved: '{t} · {w} 已暫存(這個分頁)'" "saved: '{t} · {w} 已儲存'"
# CK640 像密碼的那一行也存進分頁(reason: r46_draft_secret_line_not_kept)
k ws.js "const keep = t.split('\n').filter((l) => { if (SECRETISH.test(l)) { secret += 1; return false; } return true; })" "const keep = t.split('\n').filter((l) => true)"
# CK641 全都像密碼時,上一份舊草稿還留著(reason: r46_draft_all_secret_none)
k ws.js "if (!keep.trim()) { draftStore.drop(m); say1(dsW('none')" "if (!keep.trim()) { say1(dsW('none')"
# CK642 分頁存不了也不說(reason: r46_draft_store_fail_said)
k ws.js "if (!draftStore.put(m, keep, at)) {" "if (!draftStore.put(m, keep, at) && false) {"
# CK643 送出成功後暫存的草稿沒刪,重新整理又冒出來(reason: r46_draft_dropped_on_send)
k ws.js "DS.t = 0; } draftStore.drop(m); }" "DS.t = 0; } }"
# CK644 送出成功那一行沒叫 dsSent(reason: r46_draft_wiring)
k ws.js "if (!S.drafts[dk]) dsSent(dk); }" "if (!S.drafts[dk]) void dk; }"
# CK645 重新整理後蓋掉輸入框已有的字(reason: r46_draft_not_over_typed)
k ws.js "if (!String(S.drafts[m] || '').trim()) { S.drafts[m] = x.t;" "if (true) { S.drafts[m] = x.t;"
# CK646 「已還原」每換一次對話就說一次(reason: r46_draft_restore_told_once)
k ws.js "if (!r) return; delete DS.rest[m]; say(" "if (!r) return; say("
# CK647 Ez2 主機那一框也排存檔(reason: r46_draft_not_in_ez2_frame)
k ws.js "function dsArm(m) { if (!DRAFTS_HERE) return;" "function dsArm(m) {"
# CK648 換到那個對話時不說還原了(reason: r46_draft_wiring)
k ws.js "S.hint = ''; dsTell(m);" "S.hint = '';"
# CK649 打字沒排存檔(reason: r46_draft_wiring)
k ws.js "    dsArm(S.mode === 'shared' ? 'shared' : S.mode); // r46" "    void (S.mode); // r46"
# CK650 英文那份混了中文(reason: r46_draft_four_languages)
k ws.js "saved: '{t} · {w} saved for now (this tab)'" "saved: '{t} · {w} 已暫存 (this tab)'"
# CK651 aibd 給了版號也不寫(reason: r46_model_version_label —— Andy「沒有帶出數字版號，這非常重要」)
k ws.js "label: ((v, i) => (v ? v + (i && i !== v ? '(' + i + ')' : '') : ''))" "label: ((v, i) => '')"
# CK652 版號跟 id 一樣時寫兩次(reason: r46_model_version_label)
k ws.js "(v ? v + (i && i !== v ? '(' + i + ')' : '') : '')" "(v ? v + (i ? '(' + i + ')' : '') : '')"
# CK653 設定頁收 0 秒(reason: r46_draft_secs_page)
k r40/r40-set.js "const drOk = (n) => Number.isInteger(n) && n >= 1 && n <= 30;" "const drOk = (n) => Number.isInteger(n) && n >= 0 && n <= 30;"
# CK654 存設定那支收超過 30 秒(reason: r46_draft_secs_same_key)
k r40/r40-data.js "draftSecsSave: (n) => { if (!(Number.isInteger(n) && n >= 1 && n <= 30)) return false;" "draftSecsSave: (n) => { if (!(Number.isInteger(n) && n >= 1 && n <= 99)) return false;"
# CK655 時間的月份少一(reason: r46_draft_restored_empty_box)
k ws.js "d.getFullYear() + '-' + p(d.getMonth() + 1)" "d.getFullYear() + '-' + p(d.getMonth())"
# CK657 共同對話裡打 /login 照樣送給全部 AI(reason: r46_nothere_shared_blocked —— 9ad07 (d)「共同對話也攔…不送給任何 AI」)
k r40/r40-cmd.js "const sh = !s && typeof window.__seatMode === 'function' && window.__seatMode() === 'shared';" "const sh = false;"
# CK658 對話那一行沒有去處鈕,「AI 登入」點不到(reason: r46_nothere_go_button —— Andy「一樣要能 點擊帶到 AI登入 設定頁」)
k r40/r40-cmd.js "(g && canGo() ?" "(false && canGo() ?"
# CK659 去處鈕按了沒反應(reason: r46_nothere_go_button)
k r40/r40-cmd.js "if (g) { e.preventDefault(); goTo(g.getAttribute('data-cmdgo')); return; }" "if (g) { e.preventDefault(); return; }"
# CK660 只打 / 就把這裡不能用的六個全列出來擋眼(reason: r46_nothere_menu_list)
k r40/r40-cmd.js "const k = String(q || '').toLowerCase(); return k ?" "const k = String(q || '').toLowerCase(); return true ?"
# CK661 選單的灰列變成能選、Enter 放進框(reason: r46_nothere_menu_grey)
k ws.js '<div class="slr off" role="option" aria-disabled="true" aria-selected="false"><b>' '<div class="slr" role="option" data-slpick="${esc(x.name)}"><b>'
# CK662 選單沒有「這裡不能用」那組,打 /log 看不到 /login(reason: r46_nothere_grey_drawn —— Andy「/login 應該一樣要帶出 /login 但灰階」)
k ws.js 'aria-label="skill 清單">${body}${nh}${L.length' 'aria-label="skill 清單">${body}${L.length'
# CK663 共同對話裡攔下了卻沒畫那一行說明(reason: r46_nothere_shared_row_drawn)
k ws.js "actRows(), typeof window !== 'undefined' && window.__r40Cmd ? window.__r40Cmd.rows('shared') : []).sort(" "actRows()).sort("
# CK664 AI 登入已開著再按去處鈕,反而收起來(reason: r46_lb_open_once)
k r40/r40-acct.js "    if (typeof LBC !== 'undefined' && LBC === k && document.querySelector('#lbp.up')) return true;" "    if (false) return true;"
# CK665 去處鈕可以開左下任何一格(不只兩個去處)(reason: r46_lb_open_once)
k r40/r40-acct.js "if (!LB_GO.includes(k) || typeof lbOpen !== 'function') return false;" "if (typeof lbOpen !== 'function') return false;"
# CK666 灰列的說明英文畫面還是中文(reason: r46_nothere_four_languages)
k r40/r40-i18n.js "'這裡不能用 · 改用左下的 AI 登入': [" "'這裡不能用 · 改用左下的AI登入': ["
# CK667 灰列後面沒寫改去哪裡(reason: r46_nothere_menu_list)
k r40/r40-cmd.js "const GO_HINT = { ai: '改用左下的 AI 登入'," "const GO_HINT = { ai: '',"
# CK668 灰列跟可選的一樣亮,看不出不能選(reason: r46_nothere_grey_drawn)
k r40/r40-extra.css ".slpop .slr.off>b{opacity:.65}" ""
# CK669 顏色的去處還寫不存在的「設定 → 外觀」(reason: r45_cmd_enter —— r40 沒有那一頁,顏色在左下「佈景」)
k r40/r40-cmd.js "color: '要換顏色請按左下「佈景」'" "color: '要換顏色請到「設定 → 外觀」'"
# CK846 /color 在可選的和灰的兩組各列一次(reason: r46_nothere_listed_once)
k ws.js "if (seen.has(k) || nhas(k)) return;" "if (seen.has(k)) return;"
# CK847 共同對話打 /login 按送出鈕,照樣送給全部 AI(reason: r46_nothere_shared_send_button)
k r40/r40-cmd.js "      if (nope(s, c)) { e.preventDefault();" "      if (s && nope(s, c)) { e.preventDefault();"
# CK670 附件上限不看 aibd 回報,永遠 4(reason: r46_att_max_from_aibd —— Andy「截圖上限開放至8張」;9ad07「頁面以 aibd 回報的上限為準」)
k ws.js "const attMax = () => { const a = attCap(); return a ? a.max : ATT_OLD; };" "const attMax = () => ATT_OLD;"
# CK671 設定頁改了上限,對話框還照舊的數字(不看外框)(reason: r46_att_max_from_aibd)
k ws.js "a = attCapOf(R && R._ver); } catch (e) { a = null; }" "a = null; } catch (e) { a = null; }"
# CK672 舊 aibd 沒報也當 8(它只收 4,送出整封被擋)(reason: attach_media_rules —— 舊的接線檢查先紅;r46_att_max_from_aibd 同一件事排在後面)
k ws.js "const ATT_OLD = 4, ATL_SET" "const ATT_OLD = 8, ATL_SET"
# CK673 一次貼太多張只出一行字、不跳小窗(reason: r46_att_every_over_opens —— 先紅;att_max_counts_text 排在後面 —— Andy「如果超過，要跳出限置頁可設定」)
k ws.js "if (good.length > room) { say1(attFull()); attOver(good.length - room); }" "if (good.length > room) { say1(attFull()); }"
# CK674 小窗沒說這次幾個沒放進來(reason: r46_att_over_dialog)
k ws.js '${ATL.miss ? `<p>${esc(' '${false ? `<p>${esc('
# CK675 小窗收超出範圍的數字照送(reason: r46_att_set_inline)
k ws.js "if (!(Number.isInteger(v) && v >= lo && v <= a.ceiling)) { ATL.val" "if (false) { ATL.val"
# CK676 小窗改好了,外框與這一框還是舊數字(reason: r46_att_set_inline)
k ws.js "{ const a = attCapOf(v); if (a) a.max = n; }" "{ }"
# CK677 aibd 回 too_many_attachments 時不跳小窗、不換數字(reason: r46_att_every_over_opens)
k ws.js "if (rgCode(e) === 'too_many_attachments') {" "if (false) {"
# CK678 設定頁收超出範圍的數字照送(reason: r46_att_settings_page)
k r40/r40-set.js "if (!(Number.isInteger(v) && v >= lo && v <= a.ceiling)) { AT.msg" "if (false) { AT.msg"
# CK679 舊 aibd 的設定頁寫錯數字(reason: r46_att_settings_page)
k r40/r40-set.js "fill(ATW.old, AT_OLD)" "fill(ATW.old, 8)"
# CK680 「前往設定」換了頁卻沒捲到附件上限(reason: r46_att_open_set)
k r40/r40-acct.js $'const el = /^r40[a-z]{1,8}$/.test(String(id || \'\')) ? document.getElementById(id) : null;' "const el = null;"
# CK681 小窗標題英文畫面還是中文(reason: r46_att_four_languages)
k r40/r40-i18n.js "['一次最多 {n} 個', [" "['一次最多 {n} 個 ', ["
# CK682 小窗不是對話框(讀屏軟體不知道要先處理它)(reason: r46_att_over_dialog)
k ws.js 'role="dialog" aria-modal="true" aria-labelledby="atlh"' 'role="region" aria-labelledby="atlh"'
# CK683 附件列那行說明又寫死 4 個(reason: r46_att_max_from_aibd)
k ws.js '最多 ${attMax()} 個)</span>' '最多 4 個)</span>'
# CK840 共同對話第 5 張以後的圖不見了也不說(reason: r46_group_images_follow_limit)
k r40/r40-chat-data.js "const all = c.imgs || [], most = typeof window.__attMax === 'function' ? window.__attMax() : 4," "const all = c.imgs || [], most = 4,"
# CK841 超過上限的圖直接丟掉(reason: r46_group_images_follow_limit)
k r40/r40-chat-data.js "for (const k of rest) if (window.__compose) window.__compose.add(k);" ""
# CK686 拿掉窄畫面短句那段 @media,窄畫面又回到長句、「看得到」後面被省略號吃(reason: r46_group_marker_short_true —— aeb5c L1;改的是產生檔,r40_regen_equals_dist 也會紅)
k r40/chat.css "@media (max-width:800px){" "@media (max-width:1px){x"
# CK687 中文短句換回不實的「有 @ 只送給」(reason: r40_regen_equals_dist —— 先紅;r46_group_marker_short_true 排在後面 —— afb95 M1:有 @ 那句別的 AI 一樣讀得到)
k r40/chat.css "沒 @ 叫全部回、有 @ 只叫到的" "沒 @ 送全部、有 @ 只送給他"
# CK688 英文短句前段太長,360px 時「can read」也被省略號吃(reason: r40_regen_equals_dist —— 先紅;r46_group_marker_short_fits_360 排在後面 —— afb95 L1 條件 2,算的寬度、不是量的)
k r40/chat.css "Group chat · every AI can read · no @ asks all" "Group chat in this shared room with all the seats · every AI can read · no @ asks all"
# CK689 韓文短句「없으면」後面夾一個零寬空白(看得到那段不動;寫成樣式表自己的跳脫 \200B,檔裡沒有真的隱形字元)(reason: r40_regen_equals_dist —— 抓到的是這一條;r46_group_marker_no_hidden_chars 只認真的字元,看不到跳脫 —— afb95 L1 條件 3)
k r40/chat.css "@ 없으면 모두, @ 하면 그 AI만" "@ 없으면\\200B 모두, @ 하면 그 AI만"
# CK690 不知道版號的別名列又寫回長句(reason: r40_models_catalog_labels —— 先紅;r40_r22_model_menu 排在後面 —— 18992 r46 模型列:只寫別名 + 一小句)
k r40/r40-data.js "return tr('{a} · 還不知道版號'" "return tr('{a}(還沒有夥伴說過它是哪一版)'"
# CK691 英文那一小句沒翻(reason: r40_r22_every_key —— 先紅;r40_r22_model_menu 排在後面 —— 四語)
k r40/r40-data.js "'{a} · 還不知道版號': '{a} · version not known yet'" "'{a} · 還不知道版號x': '{a} · version not known yet'"
# CK848 共同對話打 /login 攔下了卻看不到說明(那一行被群組那一層蓋著)(reason: r46_nothere_shared_said)
k r40/r40-cmd.js "if (sh && typeof window.__wsSay === 'function') window.__wsSay(m, 'err');" ""
# CK849 灰的那一列淡兩次,字看不見(reason: r46_nothere_grey_drawn)
k r40/r40-extra.css ".slpop .slr.off{cursor:default;opacity:1}" ".slpop .slr.off{cursor:default}"
# CK850 共同對話超過 aibd 的上限時,圖丟掉、字照送(reason: r46_group_too_many_puts_back —— afb95 L1)
k r40/r40-chat-data.js "if (tooMany(e)) throw e; if (e" "if (e"
# CK851 超過上限後頁面還照舊的數字(reason: r46_group_too_many_puts_back)
k r40/r40-chat-data.js "if (mx && window.__attSet) window.__attSet(mx);" ""
# CK852 整句沒送,字也沒放回輸入框(reason: r46_group_too_many_puts_back)
k r40/r40-chat-data.js "textBack(); putBack(c.re);" "putBack(c.re);"
# CK853 字放回時跑進現在開著的那一席(reason: r46_shared_back_not_in_seat)
k ws.js "const here = S.mode === 'shared', i = here ?" "const here = true, i = here ?"
# CK854 圖沒送出的原因露代號(reason: r40_grp_img_fail_drops_text —— 舊的那條先紅;r46_group_image_why_plain 同一件事排在後面)
k r40/r40-chat-data.js "'沒連上 AIB' : 'AIB 沒收下'; };" "'沒連上 AIB' : c; };"
# CK855 圖沒送出就不見了(reason: r40_grp_img_fail_drops_text —— 舊的那條先紅;r46_group_image_why_plain 排在後面)
k r40/r40-chat-data.js "只送了字;圖還在輸入框'; putBack();" "只送了字;圖還在輸入框';"
# CK856 先送了 8 個卻寫「沒放進來」(reason: r46_group_images_follow_limit —— afb95 L2;人會重貼重送)
k r40/r40-chat-data.js "window.__attOver(rest.length, imgs.length);" "window.__attOver(rest.length);"
# CK857 小窗不說先送了幾個(reason: r46_att_over_shared_says_sent)
k ws.js "ATL.sent = Number.isInteger(sent) && sent > 0 ? sent : 0;" "ATL.sent = 0;"
# CK858 打 /login 框下還寫「會送給全部」(reason: r46_nothere_no_send_all_hint —— afb95 N1)
k r40/r40-chat-data.js "!String(v).match(AT) && !cmdOff(v);" "!String(v).match(AT);"
# CK859 送出失敗的紅字,停手 3 秒後被「已暫存」蓋掉(reason: r46_draft_keeps_error_said —— aeb5c M1)
k ws.js "const say1 = dsQuiet(m) ? () => {} : say;" "const say1 = say;"
# CK860 人換到別的對話,「某某 已暫存」寫在這一個的框下(reason: r46_draft_keeps_error_said —— afb95 N2)
k ws.js "const dsQuiet = (m) => S.mode !== m || " "const dsQuiet = (m) => "
# CK861 甲打完 3 秒內換到乙打字,甲的沒存(reason: r46_draft_switch_saves_both —— aeb5c L1)
k ws.js "if (DS.t && DS.m !== m) dsSave(DS.m);" ""
# CK862 共同對話送出後馬上重新整理,送過的那句又回到框裡(reason: r46_draft_emptied_dropped_now —— aeb5c L2)
k ws.js "{ draftStore.drop(m); return; } DS.t = setTimeout" "{ } DS.t = setTimeout"
# CK863 淺色的去處鈕字太淡(reason: r46_nothere_grey_drawn —— aeb5c L3)
k r40/r40-extra.css ":root[data-theme=light] .cmdgo{color:var(--gold-tx,#8a6300)" ":root[data-theme=light] .cmdgo{color:var(--gold)"
# CK864 整句沒送、放回時少了「回覆某一句」,再按就送給全部(reason: r46_group_reply_put_back —— afb95 L3)
k r40/r40-chat-data.js "textBack(); putBack(c.re);" "textBack(); putBack();"
# CK865 只有圖的沒送,也少了回覆(reason: r46_group_reply_put_back)
k r40/r40-chat-data.js "if (c.re && window.__compose && window.__compose.back) window.__compose.back(c.re, []);" ""
# CK866 連不上 AIB 時,共同對話的字不見(reason: r46_group_any_fail_puts_back —— afb95 N6)
k r40/r40-chat-data.js "putBack(c.re, !!imgNote); textBack(); say();" "say();"
# CK867 附件拿完了,「附件一次最多 N 個」還掛著(reason: r46_att_note_gone_after_close —— aeb5c L3)
k ws.js "if (CT.note && CT.note === ATL.note) { CT.note = ''; render(); }" ""
# CK868 附件說明那一行在淺色太淡(reason: r46_att_note_gone_after_close)
k r40/r40-extra.css ":root[data-theme=light] .ctn:not(.ctmiss){color:var(--gold-tx,#8a6300)}" ""
# 彙總:不咬的把數(上面每把已印 KNIFE-MISS 與錨點);放在最後,前面每一把都算到(舊的在 :150,之後加的刀沒咬也不會讓檔案失敗)
if [ -n "$KNIFE_MISS" ]; then echo "knives-r40-chat-b58db: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-r40-chat-b58db: 全咬"
