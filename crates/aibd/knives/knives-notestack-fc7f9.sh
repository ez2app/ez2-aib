#!/usr/bin/env bash
# aib-knives: os=unix
# fc7f9 浮動訊息堆(Andy 11-29 樣張 andy-stack;11:2x「改成嚴格最舊先走」)
# k / kc broken turn the_page_is_checked_without_a_browser (ws-static) red.
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.js: $1" >&2; }; }
kc() { python3 -I scripts/knife.py apps/web/dist/ws.css "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.css: $1" >&2; }; }
# NS1 不是只有最舊那則在倒數(全部一起扣)
k 'm.left -= dt; ntBar(m);' 'NT.items.forEach((x) => { x.left -= dt; }); ntBar(m);'
# NS2 最新的先走
k 'const ntCur = () => NT.items.find((x) => !ntStay(x));' 'const ntCur = () => NT.items.slice().reverse().find((x) => !ntStay(x));'
# NS3 要本人決定的也進堆
k 'b.st !== '\''busy'\'' && b.st !== '\''decide'\''' 'b.st !== '\''busy'\'''
# NS4 確認卡出現不讓位
k 'yields = !!(typeof FPC === '\''object'\'' && FPC && FPC.cur) ||' 'yields = false ||'
# NS5 超過 3 則照放(Andy 12-08 改 3)
k 'const NT_MAX = 3;' 'const NT_MAX = 9;'
# NS6 補位插到最舊那頭
k 'ntSortIn(NT.items, NT.wait.shift());' 'NT.items.unshift(NT.wait.shift());'
# NS7 背景分頁照倒數(下一步自動送的卡除外,39ac5 12-08)
k 'if (yields || (document.hidden && !ntLive(cur)) ||' 'if (yields ||'
# NS8 滑鼠停著照倒數
k '(b && (b.matches('\'':hover'\'') ||' '(b && (false ||'
# NS9 睡醒一口氣扣掉
k ': Math.min(200, gap); NT.last = now;' ': gap; NT.last = now;'
# NS10 同內容疊成好幾則
k 'if (same) { same.n += 1;' 'if (false) { same.n += 1;'
# NS11 停留超過 12 秒
k 'Math.min(12, Math.max(6,' 'Math.min(60, Math.max(6,'
# NS12 第一次讀到就出一堆
k 'S.ntSeen = cur; ntNextFill(); if (!prev) return;' 'S.ntSeen = cur; ntNextFill(); if (!prev) { for (const id in cur) ntPush({ title: id }); return; }'
# NS13 停掉的說成做完
k 'else if (a && b.run && a.st === '\''busy'\''' 'else if (a && a.st === '\''busy'\'''
# NS14 有主機沒通也說全通
k 'L.every((h) => h && h.code === '\''ok'\'')' 'L.some((h) => h && h.code === '\''ok'\'')'
# NS15 叫回版號又記一筆
k 'text: sum || ntW('\''noSum'\''), log: !again });' 'text: sum || ntW('\''noSum'\'') });'
# NS16 事件欄沒有這些
k 'L.push(...ntRows().filter(' 'void (ntRows().filter('
# NS17 開好了在事件欄出兩次
k '!(x.kind === '\''open'\'' && !S.aslots)' 'true'
# NS18 席的變化沒接
k 'if (typeof ntSeats === '\''function'\'') ntSeats();' ''
# NS19 檢查連線沒接
k 'if (!H.err && typeof ntHosts === '\''function'\'') ntHosts(H.r);' ''
# NS20 版號點了沒反應
k 'if (L) ntVersion(L.v, L.sum, true); return; }' 'return; }'
# NS21 不是通知區(讀螢幕聽不到)
k 'b.setAttribute('\''aria-live'\'', '\''polite'\'');' ''
# NS22 每則都有倒數條
k 'm !== ntCur() || still;' 'still;'
# NS23 手機還在下面
kc '@media (max-width:700px){.nst{top:12px;bottom:auto;' '@media (max-width:700px){.nst{'
# NS24 讓位時還看得到
kc '.nst.yield{opacity:0;' '.nst.yield{opacity:1;'
# NS25 減少動態沒照做
kc '.nst,.nst.yield{transition:none;' '.nst{transition:none;'

# OV1 主機位址又截成一行省略號
kc '.hsdl dd{margin:0;min-width:0;overflow-wrap:anywhere;' '.hsdl dd{margin:0;min-width:0;white-space:nowrap;overflow-wrap:anywhere;'

# GH1 動畫中照收
k 'e.preventDefault(); e.stopImmediatePropagation(); return true;' 'return false;'
# GH2 鍵盤按的也吞
k 'if (!a || !e.detail ||' 'if (!a ||'
# GH3 到位以後還吞
k '(!S.gxClosing && !(performance.now() < a.end))) return false;' '(false)) return false;'
# GH4 卡頭也吞(收不回去)
k '!x.closest('\''.lcol'\'') || x.getBoundingClientRect().top < first.getBoundingClientRect().top) return false;' '!x.closest('\''.lcol'\'')) return false;'
# GH5 整頁都吞
k '!x.closest || !x.closest('\''.lcol'\'') ||' '!x.closest ||'
# GH6 收合中沒擋
k 'const a = S.gxClosing ? S.gxc : S.gxa;' 'const a = S.gxa;'
# GH7 沒掛在最前面攔
k 'gxHold(e); }, true);' 'gxHold(e); });'

# CS1 共同對話的送出鈕沒停用
k 'carryBlocked('\''shared'\'').length) ?' 'false) ?'
# CS2 項目的送出鈕沒停用
k 'carryBlocked('\''node'\'').length) ?' 'false) ?'
# CS3 沒叫誰、只有一席時漏掉
k 'const one = soleTarget(t, L); if (one) L = [one]; }' '}'
# CS4 只擋完全權限(沙盒、主機漏掉)
k '    return L.filter(carryLock);' '    return L.filter((x) => x.mode === '\''dgrs'\'');'
# CS5 項目 @all 算到不是成員的席
k 'L = L.filter((x) => mem.has(x.seat_id)); }' '}'
# CS6 停用了不寫原因
k 'if (CB.length) return carryToLine(CB);' ''
# CS7 打字後鈕沒跟著變
k 'if (b) b.disabled = !!S.sending || carryBlocked(kind).length > 0;' ''
# CS8 Enter / 直接呼叫照送
k 'if (carryBlocked(kind).length) return render(); }' '}'

# LC1 Claude 又沒校
kc '.lg .lgi-claude{transform:translate(-2.48%,-.47%)}' '.lg .lgi-claude{transform:none}'
# LC2 小圓的 Claude 沒校
kc '.lg.sm .lgi-claude{transform:translate(-3.02%,-.57%)}' '.lg.sm .lgi-claude{transform:none}'
# LC3 Grok 沒校
kc '.lg .lgi-grok{transform:translate(1.04%,0)}' '.lg .lgi-grok{transform:none}'

# NP1 蓋到右欄待決卡不讓
k '.rcol .ec.l1, .rcol .dqbox, ' ''
# NP2 不試右欄左邊
k 'for (const right of side > base ? [base, side] : [base])' 'for (const right of [base])'
# NP3 兩邊都蓋得到還硬放
k 'if (!hit(right)) {' 'if (true) {'
# NP4 動畫期間點擊穿到後面
k 'Date.now() >= g.until) return false;' 'Date.now() >= 0) return false;'
# NP5 動畫完沒有再擋 300 毫秒
k 'now + (ms || 0) + 300), l:' 'now + (ms || 0)), l:'
# NP6 沒掛上
k 'ntHold(e); }, true);' 'ntHold(e); });'
# NP7 席自己寫的字沒標來源
k '? ntW('\''says'\'') + (b.item || a.item)' '? (b.item || a.item)'
# NP8 蓋得到時照樣倒數、照樣顯示
k '!!(b && !held && !ntPlace(b));' 'false;'

# CC1 限安全席的拒絕又寫籠統的沒送到
k 'return CALL_LIMIT[c.failed_code][' 'return '\''沒送到'\''; void ['

# CC2 管主機席的拒絕沒有固定字
k '    host_seat_person_only: ['\''沒送到' '    host_seat_person_x: ['\''沒送到'

# 彙總:不咬的把數(上面每把已印 KNIFE-MISS 與錨點)
if [ -n "$KNIFE_MISS" ]; then echo "knives-notestack-fc7f9: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-notestack-fc7f9: 全咬"
