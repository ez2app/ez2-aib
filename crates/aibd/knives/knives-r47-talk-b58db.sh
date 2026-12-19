#!/usr/bin/env bash
# aib-knives: os=any
# r47 AI 互傳「全不設限」頁面(b58db 12-19;DESIGN-r47-talk-perm-page r3 五 P1);錨 r40-owner.js / r40-raise.js / r40-set.js / ws.js / r40-extra.css / r40-i18n.js
# 每一把改壞一處，要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;後面寫先紅的那一條
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# NM1 鈕上沒有號碼(r47_ask_under_last_text)
# TL1 設定頁不認全不設限(r47_tl_unlimited_read)
k r40/r40-set.js "TL_LV = ['standard', 'wide', 'off', 'unlimited'];" "TL_LV = ['standard', 'wide', 'off'];"
# TL2 帶著數字也當全不設限(r47_tl_odd_still_standard)
k r40/r40-set.js "['seat_per_hour', 'cabin_per_hour', 'round_limit', 'thread_quiet_limit'].every((k) => r[k] === null)" 'true'
# TL3 讀不到就沒有「回到標準」(r40_set_talk_limit)
k r40/r40-set.js 'TL.bad && !TL.off && has(TL_SET) ?' 'false ?'
# TL4 aibd 說不能選也畫第四顆(r47_tl_offered)
k r40/r40-set.js "|| un || (d.offered && R))" '|| true)'
# TL5 存不進去當失敗(r47_tl_closed_not_kept)
k r40/r40-set.js "TL.msg = c === 'talk_limit_closed_not_kept' ? { bad: false, text: TLW.notKept } : { bad: true" 'TL.msg = { bad: true'
# TL6 全不設限走舊的那條、沒有帶時刻(r47_tl_second_send)
k r40/r40-set.js "if (level === 'unlimited') { TL.msg = null;" 'if (false) { TL.msg = null;'
# TL7 第二次不帶 at、until(r47_tl_second_send)
k r40/r40-owner.js 'Object.assign({ type }, body, kept, { ticket })' 'Object.assign({ type }, body, { ticket })'
# TL8 少 until 還是去問人(r47_tl_no_until_not_sent)
k r40/r40-owner.js 'if (first[k] == null) throw' 'if (false) throw'
# TL9 帶單那一次斷線沒有記下來,當成沒開成(r47_tl_lost_then_on)
k r40/r40-owner.js 'throw Object.assign(e, { ticketed: true, until });' 'throw e;'
# TL10 斷線重讀是舊的就讓人再按(r47_tl_lost_then_on)
k r40/r40-raise.js "st.held = true; tell({ bad: true, text: '不確定" "drop(); tell({ bad: true, text: '不確定"
# TL11 事件來了還停在「目前還沒有開成」(r47_tl_lost_then_on)
k r40/r40-raise.js 'if (hold && isOn(raw, Date.now()) && raw.until >= hold.want) settled();' ''
# TL12 到期了鈕也不還原(r47_tl_lost_then_off)
k r40/r40-raise.js 'const good = await load(); if (!hold) return; drop();' 'const good = await load(); if (!hold) return;'
# TL13 aibd 明確說不行也當斷線(r47_tl_said_no)
k r40/r40-raise.js "(!e.code || e.code === 'internal' || /^HTTP 5/.test(e.code))" 'true'
# TL14 別的框說一聲也重讀(r47_tl_mark_follows)
k r40/r40-raise.js 'if (!w || e.source !== w || !e.data' 'if (!e.data'
# TL15 事件來了標記不重讀(r47_tl_lost_then_on)
k r40/r40-raise.js 'if (e.data.r40tl === 1) load();' ''
# TL16 過了到期時刻標記還在(r47_tl_mark_past_until)
k r40/r40-raise.js 'Number.isFinite(r.until) && r.until * 1000 > now;' 'Number.isFinite(r.until);'
# TL17 過了到期時刻一直重讀(r47_tl_mark_past_until)
k r40/r40-raise.js ' && stale !== raw.until)' ')'
# TL18 外框晚載好就沒有卡(r47_tl_cards_late_frame)
k r40/r40-raise.js 'if (!gotCards) take(r && r.slots);' ''
# TL19 卡的先後亂掉(r47_tl_cards_late_frame)
k r40/r40-raise.js '.sort((a, b) => KINDS.indexOf(a.kind) - KINDS.indexOf(b.kind))' ''
# TL20 aibd 沒給的動作也畫(r47_tl_card_buttons)
k r40/r40-raise.js "if (c.acts.includes('later')) L.push" 'L.push'
# TL21 卡上的字當網頁碼(r47_tl_card_words_plain)
k r40/r40-raise.js '<b>${esc(c.item)}</b>' '<b>${c.item}</b>'
# TL22 數字變了收起的卡又彈出來(r47_tl_card_fold)
k r40/r40-raise.js 'L = next; if (next.some' 'L = next; folded.clear(); if (next.some'
# TL23 整艙停發那條展開時兩張一起展開(r47_tl_card_fold)
k r40/r40-raise.js "|| !!(up && !up.hidden && up.querySelector('.hltc:not(.ok)'))" ''
# TL24 看這兩席:兩次都看同一席(r47_tl_card_acts)
k r40/r40-raise.js 'st.see[id] = !st.see[id];' ''
# TL25 404 留著卡(r47_tl_card_acts)
k r40/r40-raise.js "{ gone.add(id); if (k === 'go')" "{ if (k === 'go')"
# TL26 舊 aibd 也去問(r47_tl_old_aibd)
k r40/r40-raise.js 'if (!A.act || !has(ST)) return' 'if (!A.act) return'
# TL27 整艙停發那一份混進別種(r47_tl_slots_two_fields)
k ws.js "c && TALK_K.includes(c.kind)" 'c'
# TL28 事件來了不告訴外框(r40_frame_flag)
k ws.js "if (R40_FRAME && blk.includes('\"talk.limit.set\"'))" 'if (false)'
# TL29 看這兩席:誰送的都收(r47_tl_frame_wired)
k ws.js 'e.origin === location.origin && e.source === parent && e.data && typeof e.data' 'e.data && typeof e.data'
# TL30 舊頁:帶著數字也算(r47_tl_legacy_read)
k ws.js "['seat_per_hour', 'cabin_per_hour', 'round_limit', 'thread_quiet_limit'].every((k) => r[k] === null)" 'true'
# TL31 舊頁:少 until 還是去問人(r47_tl_legacy_open)
k ws.js 'if (f.at == null || f.until == null) throw' 'if (false) throw'
# TL32 舊頁:斷線寫成沒改成(r47_tl_legacy_open)
k ws.js "un ? tlW('unsure') :" ''
# TL33 很窄的時候標記沒有鈕(r47_tl_mark_narrow)
k r40/r40-extra.css '.tlk .tlkn{display:block;' '.tlk .tlkn{'
# TL34 少一句翻譯(r47_tl_lang)
k r40/r40-i18n.js "    '再看另一席': ['See the other one', 'もう一方を見る', '다른 자리 보기']," ''
# TL35 設定頁數字格白底看不清(r47_set_number_readable)
k r40/r40-extra.css '#r40set input[type=number]{background:var(--bg);color:var(--text);' '#r40set input[type=number]{'
# TL36 外框捲軸是白的(r47_shell_scrollbar_not_white)
k r40/r40-extra.css ':root{scrollbar-color:var(--dim) transparent}' ''
# TL37 已經開著再延長、斷線讀到舊的就說開好了(r47_tl_extend_lost)
k r40/r40-raise.js ' && raw.until >= hold.want)' ')'
# TL38 最後一次讀不到也說沒有開成(r47_tl_last_read_fails)
k r40/r40-raise.js "!good ? '讀不到 AIB,不確定有沒有開成。' :" ''
# TL39 讀取不回就一直等(r47_tl_read_hangs)
k r40/r40-raise.js "const t = setTimeout(() => no(new Error('slow')), 10000);" 'const t = 0;'
# TL40 讀到一半事件來了不補讀(r47_tl_read_again)
k r40/r40-raise.js 'if (reading) { again = true; return reading; }' 'if (reading) return reading;'
# TL41 頂列回到標準後還在等(r47_tl_std_ends_wait)
k r40/r40-raise.js 'drop(); got(r);' 'got(r);'
# TL42 設定頁回到標準後還在等(r47_tl_std_ends_wait)
k r40/r40-set.js 'if (window.r40talk) window.r40talk.drop();' ''
# TL43 標誌包進一層後量不到,分頁不收(r47_tl_top_fit)
k r40/shell.js "mk&&mk.dataset.s!=='4'?mk:H?.querySelector('.brandt')" 'null'
# TL44 標記放不下也不退(r47_tl_top_fit)
k r40/shell.js 'for(let k=1;mk&&wide&&k<3&&over();k++)TF(k);' ''
# TL45 收完分頁還放不下就疊著(r47_tl_top_fit)
k r40/shell.js 'for(let k=3;mk&&wide&&k<5&&over();k++)TF(k);' ''
# TL46 等本人確認時還能按別檔(r47_tl_asking_locks)
k r40/r40-set.js 'if (window.r40talk && window.r40talk.asking()) return;' ''
# TL47 存不進去但已經關了,還在等(r47_tl_std_ends_wait)
k r40/r40-raise.js "if (c === 'talk_limit_closed_not_kept') drop();" ''
# TL48 不知道這張單簽到幾點(r47_tl_extend_lost)
k r40/r40-owner.js 'more.kept = kept;' 'more.kept = null;'
# TL49 aibd 說成了就信,不看到期時刻(r47_tl_ok_but_old)
k r40/r40-raise.js ' || r.until < want()) throw' ') throw'
# TL50 標記重畫完不重量(r47_tl_refit_on_change)
k r40/r40-raise.js $'n.__h = h;\n      if (typeof topFit === \'function\') topFit();' 'n.__h = h;'
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-r47-talk-b58db: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-r47-talk-b58db: 全咬"
