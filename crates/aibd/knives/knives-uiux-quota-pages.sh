#!/usr/bin/env bash
# aib-knives: os=any
# 額度用完，接著做(uiux 6A，只改頁面):錨 r40/r40-src.js、chat-boot.js、r40-aislots.js、r40-relay.js、r40-acct.js、shell.js、ws.js
# 每一把改壞一處，要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;括號裡是要紅的那一條
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# UQ1 aibd 估的時間寫成「恢復」(uiux_quota_guess_is_not_recovery)
k r40/r40-src.js "Math.abs(Number(x.resets_at) - Number(a.limited_until)) <= 300" "true"
# UQ2 舊的用量讀數也算那一家說的(uiux_quota_guess_is_not_recovery)
k r40/r40-src.js "(x.stale !== true || Number(x.used_pct) >= 100) && Math.abs(" "Math.abs("
# UQ3 時間過了還寫沒恢復(uiux_quota_back_or_why)
k r40/r40-src.js "if (back && back <= t) return null;" ""
# UQ4 已經可以用的帳號還說用完(uiux_quota_back_or_why)
k r40/r40-src.js "if (!atLimit(a)) return null;" ""
# UQ5 接力沒開，卻寫別組帳號的恢復時間(uiux_quota_earliest_only_with_relay)
k r40/r40-src.js "if (on && !why && e > t" "if (!why && e > t"
# UQ6 沒讀到帳號資料當成接力開著(uiux_quota_sure_time)
k r40/r40-src.js "let on = D ? !offWhy() : null" "let on = !offWhy()"
# UQ7 別種錯也說額度用完(uiux_quota_only_the_seat_that_hit_it)
k r40/chat-boot.js "x.err && x.err.why === 'provider_limit') LIM" "x.err && x.err.why) LIM"
# UQ8 恢復以後記號收不掉(uiux_quota_only_the_seat_that_hit_it)
k r40/chat-boot.js "LIM[code] = LIM[code] || nowMs; else delete LIM[code];" "LIM[code] = LIM[code] || nowMs;"
# UQ9 停在額度上還寫閒置中(uiux_quota_seat_word)
k r40/r40-aislots.js "t = q || GONE[r]" "t = GONE[r]"
# UQ10 在忙的席也寫額度用完(uiux_quota_seat_word)
k r40/r40-aislots.js "q = r === 'idle' && window.__seatFull" "q = window.__seatFull"
# UQ11 不知道幾點，寫成馬上恢復(uiux_quota_seat_word)
k r40/r40-aislots.js "if (!f.at) return '額度用完 · 還不知道幾點恢復';" ""
# UQ12 左欄的點還是閒置的顏色(uiux_quota_left_list)
k r40/shell.js "w.q?'warn':w.r" "w.r"
# UQ13 接力沒開還說會自己接著做(uiux_quota_says_who_goes_on)
k r40/r40-relay.js "    if (f.on) return !f.at" "    if (true) return !f.at"
# UQ14 付款有問題、登入失效也答應會恢復(uiux_quota_says_who_goes_on)
k r40/r40-relay.js "if (!f || f.why || (f.on" "if (!f || (f.on"
# UQ15 舊的那一行還留著「到時候」(uiux_quota_promise_only_on_last_row)
k r40/r40-relay.js "f: x0 === lastQ ? f : null" "f"
# UQ16 已經接著做，事件沒有收(uiux_quota_promise_only_on_last_row)
k r40/r40-relay.js "/^account\.re(lay|" "/^account\.re(lay|x"
# UQ17 那句沒送進去，卻說已經請它做(uiux_quota_not_told)
k r40/r40-relay.js "typed: p.typed !== false" "typed: true"
# UQ18 恢復後又用完，「改成現在換」不見(uiux_quota_held_after_resume)
k r40/r40-relay.js "&& (rs < 0 || f)) {" "&& rs < 0) {"
# UQ19 接力沒開那一行，恢復後還在(uiux_quota_relay_off_row)
k r40/r40-relay.js "if (f && f.on === false && cont(f)) out.push" "if (f && f.on !== null && cont(f)) out.push"
# UQ20 「打開多帳號接力」按了沒反應(uiux_quota_relay_off_row)
k r40/r40-relay.js "a.openLb('plug');" ""
# UQ21 都用完的卡還叫人去按 AI 登入(uiux_quota_card)
k r40/r40-relay.js "x.state === 'fail' && x.why === 'all_full' ? cont(x.f) : x.state === 'fail' ? whyText" "x.state === 'fail' ? whyText"
# UQ22 有上限的 Key 會花錢，沒有先說(uiux_quota_key_says_it_costs)
k r40/r40-acct.js "const spendLine = (r) => (r.cap &&" "const spendLine = (r) => (false &&"
# UQ23 不會自動用的 Key 也說會花錢(uiux_quota_key_says_it_costs)
k r40/r40-acct.js "r.cap.cap !== null && !r.cap.na && !why" "r.cap.cap !== null && !why"
# UQ24 沒設上限寫成「額度上限 \$0.00」(r42_acct_cap_line)
k r40/r40-acct.js "esc(w('used'))" "esc(w('capT'))"
# UQ25 重開頁面讀不回「已經接著做」那一行(r45_relay_hooked)
k ws.js "'account.relay_not_started', 'account.resumed']" "'account.relay_not_started']"
# UQ26 剛撞到時拿舊的帳號資料，說已經恢復(uiux_quota_old_reading_is_not_recovered)
k r40/r40-src.js "    if (old) return { at: 0, sure: false, on: null, why: '' };" ""
# UQ27 用完以後才開接力，卻說這一次也會自己接著做(uiux_quota_turned_on_too_late)
k r40/r40-src.js "{ on = false; late = true;" "{"
# UQ28 按了「這次不換」，卻寫別組帳號的恢復時間(uiux_quota_held_waits_for_its_own)
k r40/r40-src.js "e = !stay && all ?" "e = all ?"
# UQ29 都用完了、沒有倒數過，對話裡什麼都沒說(uiux_quota_all_full_row)
k r40/r40-relay.js "if (f && f.on && f.all && cont(f)" "if (false && f.on && f.all && cont(f)"
# UQ30 同一句「會自己接著做」寫兩次(uiux_quota_all_full_row)
k r40/r40-relay.js "&& cont(f) && !told && !c" "&& cont(f) && !c"
# UQ31 晚一點才讀到幾點恢復，右下的卡沒有補上(uiux_quota_card_updates)
k r40/r40-relay.js "FS = k; post(); redraw();" "FS = k; redraw();"
# UQ32 把上一次不用換的也算進停了多久(uiux_quota_pause_counts_this_time)
k r40/r40-relay.js "'nostart', 'notneeded', 'waitend'].includes" "'nostart'].includes"
# UQ33 歷史晚到，把以後的事寫在昨天那一行(uiux_quota_newest_by_time)
k r40/r40-relay.js ".slice(-20).sort(aft), c" ".slice(-20), c"
# UQ34 你傳了話，還說它停著不換(uiux_quota_held_after_resume)
k r40/r40-relay.js "      free(seat, t);" ""
# UQ35 滑過頭像的提示半句中文(uiux_quota_tip_lang)
k r40/chat-room40.js "(window.r40i18n?window.r40i18n.t(window.__seatState[id].t):window.__seatState[id].t)" "window.__seatState[id].t"
# UQ36 用完以後才開，都用完了也說等一下會自己換(uiux_quota_late_but_another_is_free)
k r40/r40-src.js "P.all_full === false;" "true;"
# UQ37 開了很久還沒換，還說等一下就換(uiux_quota_late_but_another_is_free)
k r40/r40-src.js "&& t - ONAT[k] < SOON_S" ""
# UQ38 還有別的帳號，卻叫你傳一句話(uiux_quota_soon_said)
k r40/r40-relay.js "if (f.soon) return SOON;" ""
# UQ39 按鈕旁邊的話不分還有沒有別的帳號(uiux_quota_soon_said)
k r40/r40-relay.js "(f.free ? '打開後" "(false ? '打開後"
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-uiux-quota-pages: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-uiux-quota-pages: 全咬"
