#!/usr/bin/env bash
# aib-knives: os=any
# OR1–OR31 (12-09, r10; DECISION-onerow): one row 「📸 截圖 | 待決 | 訊息 | 指令」. Hovering 📸 shows 打開螢幕錄製設定 (Mac, always;
# orange with ⚠ only once aibd said the permission is off) / 🎥 錄影 (grey, coming soon) / 🎨 取色 / 📎 附件, each with its shortcut (⌃⇧S / ⌃⇧V / ⌃⇧C by default):
# click the label, press the new keys; a clash or a key with no ⌃ ⌥ ⌘ is refused; kept by aibd (hotkeys_get / hotkeys_set) or, without
# them, only on this page. ⌃⇧V in a text box is left to the browser (paste as plain text). Favourites moved into the 「指令」 list.
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs) red on its own reason.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# OR1 the key read from e.key, which ⌥ on a Mac turns into a symbol (red on hotkey_from_event)
k apps/web/dist/ws.js "if (/^Key[A-Z]\$/.test(c)) k = c.slice(3).toLowerCase();" "if (/^Key[A-Z]\$/.test(c)) k = String(e.key).toLowerCase();"
# OR2 a bare letter (or Shift + letter) is taken as a shortcut and eats typing (red on hotkey_bad_combo_allowed)
k apps/web/dist/ws.js "    if (!/(^|-)[CAM]-/.test(v)) return '要加 '" "    if (false) return '要加 '"
# OR3 two buttons can share one shortcut (red on hotkey_bad_combo_allowed)
k apps/web/dist/ws.js "if (o !== k && hkGet(o) === v) return" "if (false) return"
# OR4 ⌥1–⌥5 (the 指令 shortcuts) can be taken (red on hotkey_bad_combo_allowed)
k apps/web/dist/ws.js "    if (HK_PAGE[v]) return" "    if (false) return"
# OR5 on an AIB without hotkeys_set the page sends it anyway and never says a reload loses it (red on branch_only_act_not_gated, the gate check before hotkey_saved_without_act)
k apps/web/dist/ws.js "    if (!ctHas('hotkeys_set')) { say(" "    if (false) { say("
# OR6 aibd refuses but the page keeps the new keys (red on hotkey_refused_kept)
k apps/web/dist/ws.js ".catch((e) => { undo(); const c = e" ".catch((e) => { const c = e"
# OR7 ⌃⇧V in the input is taken, plain-text paste stops working on Windows (red on hotkey_paste_plain_taken)
k apps/web/dist/ws.js "/-v\$/.test(v) && cmdTyping(e.target)) return false;" "/-v\$/.test(v) && false) return false;"
# OR8 the shortcuts fire on pages with no input (red on hotkey_taken_without_composer)
k apps/web/dist/ws.js "|| !document.getElementById('inp')) return false; // 只在有輸入框" ") return false; // 只在有輸入框"
# OR9 pressing Shift first ends the wait with no shortcut (red on hotkey_wait_ends_on_modifier)
k apps/web/dist/ws.js "      if (/^(Shift|Control|Alt|Meta|OS|CapsLock)\$/.test(e.key || '')) return true;" "      if (false) return true;"
# OR10 Esc is taken as the new key instead of cancelling (red on hotkey_esc_saved)
k apps/web/dist/ws.js "      if (e.key !== 'Escape') hkSet(k, hkOf(e));" "      hkSet(k, hkOf(e));"
# OR11 clicking elsewhere leaves the page waiting for keys (red on hotkey_wait_kept_on_click_away)
k apps/web/dist/ws.js "    if (HK.wait) { HK.wait = ''; render(); }" "    if (false) { HK.wait = ''; render(); }"
# OR12 ⌃⇧V (錄影, not ready) does nothing and says nothing (red on hotkey_rec_silent)
k apps/web/dist/ws.js "else { say('錄影即將開放'); render(); }" "else { render(); }"
# OR13 keys read back from aibd taken without a check (red on hotkey_load_trusts_bad)
k apps/web/dist/ws.js "typeof K[k] === 'string' && HK_RE.test(K[k]) && /(^|-)[CAM]-/.test(K[k]) && !hkSysBad(K[k])) HK.keys[k]" "typeof K[k] === 'string') HK.keys[k]"
# OR14 the settings button leaves the menu until a 📸 fails, so turning the permission off (or finding it after a reload) is not possible (red on perm_button_not_always)
k apps/web/dist/ws.js "const perm = ctHas('screen_permission_open') ? " "const perm = CT.permNeed && ctHas('screen_permission_open') ? "
# OR15 錄影 can be clicked before it is made (red on shot_pop_items)
k apps/web/dist/ws.js 'data-ct="rec" disabled title' 'data-ct="rec" title'
# OR16 the menu is always out, not only on hover (red on shot_pop_without_hover)
k apps/web/dist/ws.js "const hov = (!!S.shotHov || !!HK.wait) && !CT.shooting;" "const hov = !CT.shooting;"
# OR17 a capture that worked leaves the ⚠ in the menu (red on shot_perm_flag_not_kept)
k apps/web/dist/ws.js "      CT.permNeed = false; // 截得到" "      // 截得到"
# OR18 a favourite in the 指令 list is sent, not put in the input (red on cmd_fav_put_sent)
k apps/web/dist/ws.js "if (f) return cmdRun({ k: 'f', f," "if (f) return cmdRun({ k: 'b', b: 0, f,"
# OR19 pinned favourites shown twice, also in the ☆ 收藏 part (red on cmd_list_two_sections: the part counts 3, not 2)
k apps/web/dist/ws.js "const FV = (CT.favs || []).map((f, i) => ({ f, i })).filter((x) => !x.f.pinned)" "const FV = (CT.favs || []).map((f, i) => ({ f, i }))"
# OR20 「+ 把剛剛送出的這則加到收藏」 offered for a line already kept (red on cmd_fav_add_last_dup)
k apps/web/dist/ws.js "!(CT.favs || []).some((f) => f.text === CT.hist[0].text)" "true"
# OR21 the hover strips run off the window, the page scrolls sideways (red on float_clamp)
k apps/web/dist/ws.js "dx = q.right > hi ? Math.max(lo - q.left, hi - q.right) : q.left < lo ? lo - q.left : 0;" "dx = 0;"
# OR22 the 常用指令 strip back to 560px, only 4 short names show (red on float_strip_css)
k apps/web/dist/ws.css "max-width:min(820px,calc(100vw - 24px));overflow-x:auto;" "max-width:min(560px,calc(100vw - 32px));overflow-x:auto;"
# OR23 「↑ 叫回送出紀錄 · 貼上 / 拖入圖片也可」 lost with the second row (red on send_hint_lost_history_line)
k apps/web/dist/ws.js "  const sendHint = (w) => sendKey(w).replace(" "  const sendHint = (w) => sendKey(w) || sendKey(w).replace("
# OR24 at 420px 「指令」 drops to a second line again (red on onerow_wraps_narrow)
k apps/web/dist/ws.css "@media (max-width:520px){.rowb:has(> .shotw){flex-wrap:nowrap;gap:5px}" "@media (max-width:1px){.rowb:has(> .shotw){flex-wrap:nowrap;gap:5px}"
# OR25 the 指令 list never reads the sent history, 「+ 把剛剛送出的這則加到收藏」 never shows after a reload (red on cmd_hist_not_loaded)
k apps/web/dist/ws.js "    if (on && CT.hist == null && typeof ctHistLoad === 'function') ctHistLoad()" "    if (false && CT.hist == null && typeof ctHistLoad === 'function') ctHistLoad()"
# OR26 the strips are kept inside the window but not inside the middle panel, the 1280 strip covers the 事件 column (red on float_clamp)
k apps/web/dist/ws.js "const box = p.closest && p.closest('.box')," "const box = null,"
# OR27 ⌘C / Ctrl+V and the like can be set, copy and paste stop working in the input (red on hotkey_system_key_allowed)
k apps/web/dist/ws.js "    if (HK_SYS.has(v)) return hkShow(v)" "    if (false) return hkShow(v)"
# OR28 a Windows-key combination can be set, the system takes it first (red on hotkey_os_key_allowed)
k apps/web/dist/ws.js "    if (!hkMac() && /(^|-)M-/.test(v)) return 'Windows 鍵" "    if (false) return 'Windows 鍵"
# OR29 on a Mac ⌥ + letter alone can be set, it types ç and the like (red on hotkey_os_key_allowed)
k apps/web/dist/ws.js "    if (hkMac() && !/(^|-)[CM]-/.test(v)) return '⌥ 加字母" "    if (false) return '⌥ 加字母"
# OR30 the settings button wears ⚠ though aibd never said the permission is off (red on perm_button_not_always, the source pin before shot_pop_extra_buttons)
k apps/web/dist/ws.js "\${CT.permNeed ? '⚠ ' : ''}打開螢幕錄製設定</button>" "⚠ 打開螢幕錄製設定</button>"
# OR31 ⌘H / ⌘M (hide / minimize on a Mac, the page never sees them) can be set (red on hotkey_system_key_allowed)
k apps/web/dist/ws.js ".concat(['M-h', 'M-m'], [...'tnwqzij']" ".concat([], [...'tnwqzij']"
