#!/usr/bin/env bash
# aib-knives: os=any
# r46「傳訊息給 @席」那一列(b58db 12-19;Andy、9ad07 MOCK-send-row-seat r3):錨 ws.js 的 sndOf / sndMore / sndAt、r40-extra.css
# 每一把改壞一處，要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;後面寫守這一處的那一條
# 收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼
set -u
umask 022
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $1: $2" >&2; }; }
# SR1 平常就把人格與模型畫出來(r46_send_row_collapsed)
k ws.js '${esc(toolSeat(to.seat_id))}</u></span><span>${esc(z)}' '${esc(toolSeat(to.seat_id))}</u>${sndMore(to)}</span><span>${esc(z)}'
# SR2 舊畫面也跟著變(r46_send_row_old_page_same)
k ws.js "if (typeof AVC_ON !== 'function' || !AVC_ON() || !c ||" "if (typeof AVC_ON !== 'function' || !c ||"
# SR3 人格名沒跳脫(r46_send_row_one_open)
k ws.js '">${esc(avcName(s))}</b>' '">${avcName(s)}</b>'
# SR4 滑到下一列，上一列沒收(r46_send_row_one_open)
k ws.js "if (m) m.remove(); SND = null; }" "SND = null; }"
# SR5 封存的席不標(r46_send_row_one_open)
k ws.js '${isArch(s) ? `<em>' '${false ? `<em>'
# SR6 滑出這一框不收(r46_send_row_one_open)
k ws.js "if (e.pointerType !== 'touch' && !sndKeep()) sndAt(null);" "if (false) sndAt(null);"
# SR7 觸控手指一放開就收掉(r46_send_row_one_open)
k ws.js "if (e.pointerType !== 'touch' && !sndKeep())" "if (!sndKeep())"
# SR8 鍵盤停在上面，滑鼠經過別處就收(r46_send_row_one_open)
k ws.js "(SND.matches(':focus-visible') ||" "(false ||"
# SR9 點 @席 時整列也跟著展開(r46_send_row_cheap)
k ws.js "    if (x.closest('[data-sndto]')) return void sndAt(x);" "    if (x.closest('[data-sndto]')) sndAt(x);"
# SR10 日文提示少翻(r46_send_row_lang)
k ws.js "'この AI との個別の会話を開く'" "'開這位 AI 的個人對話'"
# SR11 那顆鈕加了動畫(r46_send_row_cheap)
k r40/r40-extra.css ".snd .sndgo{flex:none;" ".snd .sndgo{transition:all 1s;flex:none;"
# SR12 點標誌只換這一層，框還在共同對話 ⇒ ⌘Enter 送給全部人(r46_open_seat_moves_frame_too)
k ws.js "    if ((window.__SEATS || []).some((x) => x && x.id === c)) D.go(c);" "    return setMode(id);"
# SR13 框的清單沒有那一席，也叫框換 ⇒ 掉回共同對話(r46_open_seat_moves_frame_too)
k ws.js "    if ((window.__SEATS || []).some((x) => x && x.id === c)) D.go(c);" "    D.go(c);"
# SR14 沒換過去不說(r46_open_seat_moves_frame_too)
k ws.js "    if (D.cur !== c) { say(" "    if (false) { say("
# SR15 共用那一行改回只換這一層(r46_open_seat_every_button)
k ws.js "return openSeat(os.dataset.openseat);" "return setMode(os.dataset.openseat);"
# SR16 那一列重畫後，滑鼠還在上面也不補(r46_send_row_back_after_redraw)
k ws.js "if (el === SND && (!el || el.querySelector('.sndm'))) return;" "if (el === SND) return;"
# SR17 箭頭鈕的名字蓋掉「出錯」，讀螢幕聽不到(r46_send_row_button_says_state)
k ws.js "st.replace(/<[^>]*>/g, '')" "''"
# SR18 事件卡的「看這一席」只換這一層(r46_open_seat_every_button)
k ws.js "return seatById(go.dataset.go) ? openSeat(go.dataset.go) : setMode(go.dataset.go);" "return setMode(go.dataset.go);"
# SR19 兩層對不上時，共同對話那一層照樣接手送給全部(先紅在 r40_regen_equals_dist;後面還有 r46_group_send_only_when_shared)
k r40/chat-group40.js "if(typeof window.__seatMode==='function'&&window.__seatMode()!=='shared')return false;" ""
# SR20 沒挑過模型的席不看它自己報的，只剩品牌、沒有版號(r46_send_row_model_seen)
k ws.js "String(s.model || modelSeen(s) || '')" "String(s.model || '')"
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-r46-sendrow-b58db: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-r46-sendrow-b58db: 全咬"
