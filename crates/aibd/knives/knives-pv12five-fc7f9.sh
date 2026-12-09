#!/usr/bin/env bash
# aib-knives: os=unix
# fc7f9 pv12 樣張五段(Andy 11-29「五段 可以」):管主機角標與席碼、停下的原因列、管主機重開卡、站容器收回、停掉的席「再啟動」
# k broken turn the_page_is_checked_without_a_browser (ws-static) red.
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.js: $1" >&2; }; }
# SR1 每一席都畫管主機角標
k 'const srHost = (s) => !!s && s.mode === '\''host'\'';' 'const srHost = (s) => !!s;'
# SR2 停不乾淨也能按再啟動
k '${stuck ? '\''disabled'\'' : '\'''\''}>${esc(srW('\''again'\''))}</button>${note' '>${esc(srW('\''again'\''))}</button>${note'
# SR3 管主機席停下沒有原因列
k '(srHost(s) || srLowered(s))).slice(0, 6)' '(srLowered(s))).slice(0, 6)'
# SR4 調低後停下沒有原因列
k '(srHost(s) || srLowered(s))).slice(0, 6)' '(srHost(s))).slice(0, 6)'
# SR5 開了新的一段還說是調低停的
k 'S.lowered[s.seat_id] === String((lastSession(s.seat_id) || {}).id || '\'''\''));' '!!s);'
# SR6 沒停也記成停了
k 'if (!(r && r.restart_asks_owner && r.stopped)) return; S.lowered' 'if (!r) return; S.lowered'
# SR7 管主機卡沒講之後不逐條問
k '['\'''\'', srW('\''aNoAsk'\''), true], ' ''
# SR8 別的席也套管主機卡
k 'if (!srHost(s)) return null;' 'if (!s) return null;'
# SR9 管主機席重開卡沒接上
k '(typeof srHostCard === '\''function'\'' && srHostCard('\''restart'\'', b)) || ' ''
# SR10 原因列沒畫進頁面
k '${pp}${stopLines()}' '${pp}'
# SR11 停掉的席右邊還是停止鈕
k 'const stop = se && (se.state === '\''running'\'' || se.state === '\''pending'\'') ? `' 'const stop = se ? `'
# SR12 狀態印內部代碼
k ': srStuck(s) ? srStuckSay(s) : srW('\''stopped'\'');' ': se.state;'
# SR13 調低回應不說已停下
k 'if (r && r.restart_asks_owner && r.stopped) return typeof srW' 'if (false) return typeof srW'
# SR14 沒有 via 的站容器不畫
k 'const rows = SV.length || loose ? SV.map(hsCardHtml).join('\'''\'') + loose :' 'const rows = SV.length || loose ? SV.map(hsCardHtml).join('\'''\'') :'
# SR15 有 via 的站容器沒掛在伺服器下
k '${hsSites().filter((c) => c.via === h.id).map(hsSiteHtml).join('\'''\'')}' ''
# SR16 收回不先問
k 'if (H.rdel === c.id) return' 'if (false) return'
# SR17 不收回按了沒反應
k 'if (x.closest('\''[data-hsrdelno]'\'')) { H.rdel = '\'''\''; render(); return true; }' ''
# SR18 同名席沒有席碼
k 'return i > 0 ? `<small class="ppcode">' 'return false ? `<small class="ppcode">'
# SR19 左欄不自己讀主機清單
k 'S.hs.ld = true; hsLoad().finally(' 'S.hs.ld = true; Promise.resolve().finally('

# SR20 停不乾淨沒有鈕可按(3e53b M1)
k '<span class="srcol">${srRestop(s)}<button' '<span class="srcol"><button'
# SR21 還有活著的程序卻說等一下
k 'return v ? srW('\''stuckLeft'\'', v) : srW('\''stuck'\'');' 'return srW('\''stuck'\'');'
# SR22 調低停下的列沒寫要按指紋
k 's.mode === '\''dgrs'\'' || srLowered(s) ? srW('\''finger'\'')' 's.mode === '\''dgrs'\'' ? srW('\''finger'\'')'
# SR23 叫 node 沒關背景編譯(#907 退出死結)
python3 -I scripts/knife.py crates/aibd/tests/page_tree.rs '.arg("--no-concurrent-sparkplug")' '.arg("--no-warnings")' \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS page_tree.rs sparkplug" >&2; }
# SR24 席回話了指引不重讀(Andy 11-30 卡在「去說一句」)
k 'if (added > 0 && typeof guideNudge === '\''function'\'') guideNudge();' ''
# SR25 每一批輸出都排一次重讀
k 'if (S.gNudge || !gFirstWaiting()) return;' 'if (!gFirstWaiting()) return;'
# SR26 正在讀的那一次沒等(拿舊結果就算了)
k 'S.gNudge = null; guideLoad(true)' 'S.gNudge = null; guideLoad()'
# SR27 重讀後旗標沒清
k 'S.gNudge = null; guideLoad(true)' 'guideLoad(true)'
# SR28 解鎖那一步拿寫入前就發出的舊讀取(Andy 11-30 要點兩次)
k 'await guideLoad(true); render();' 'await guideLoad(); render();'
# SR29 要新的也併到路上那一次
k 'return fresh === true ? S.gBusy.then(() => guideLoad()) : S.gBusy;' 'return S.gBusy;'
# SR30 寫完的動作拿舊讀取
k 'typeof guideLoad === '\''function'\'') guideLoad(true).then(() => renderSoft()).catch(() => {});' 'typeof guideLoad === '\''function'\'') guideLoad().then(() => renderSoft()).catch(() => {});'

# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-pv12five-fc7f9: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-pv12five-fc7f9: 全咬"
