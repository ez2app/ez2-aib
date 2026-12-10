#!/usr/bin/env bash
# aib-knives: os=unix
# 39ac5 浮動訊息貼輸入框 + 下一步自動送(Andy 12-08;5b560 派工、八點已定)
# k broken turn the_page_is_checked_without_a_browser (ws-static) red.
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.js: $1" >&2; }; }
# NX1 倒數還沒到 0 就送
k 'if (m.left <= 0) { if (ntLive(m)) ntFire(m);' 'if (ntLive(m) || m.left <= 0) { if (ntLive(m)) ntFire(m);'
# NX2 背景分頁下一步也停(定案:下一步照倒數)
k '(document.hidden && !ntLive(cur))' 'document.hidden'
# NX3 席又在忙 / 等決定照送
k ' || n.state === '\''busy'\'' || n.state === '\''decide'\'';' ';'
# NX4 下一步換了照送舊的
k 'ntNextOf(raw) !== m.next ||' 'false ||'
# NX5 雜湊用修剪後的字(aibd 比的是原文)
k 'next_sha256: await ntSha(raw)' 'next_sha256: await ntSha(m.next)'
# NX6 送過 / 取消過的同一句又自動送
k '    if (ntLockGet(m.seat, t, wa)) return false;' ''
# NX7 沒有 seat_next_send 也倒數要送
k ' || hasAct('\''seat_next_send'\'') !== true) return false;' ') return false;'
# NX8 送失敗還鎖著,下次同一句永遠不送
k 'ntLockSet(m, '\'''\''); m.res = '\''failed'\'';' 'm.res = '\''failed'\'';'
# NX9 送了不記鎖(別的分頁 / 重整後再送一次)
k 'else { ntLockSet(m, '\''sent'\''); try {' 'else { try {'
# NX10 不是 15 秒
k 'const NT_AUTO = 15000;' 'const NT_AUTO = 5000;'
# NX11 還在忙就把晚到的下一步升成自動送
k 'n.state !== '\''busy'\'' && n.state !== '\''decide'\'' && ntNextSet(m, n.next)' 'ntNextSet(m, n.next)'
# NX12 ✕ 不記取消
k 'if (ntLive(m)) ntLockSet(m, '\''cancel'\'');' ''
# NX13 開好的席給「打開」不給「派工給」
k 'm.kind === '\''open'\'' ? '\''give'\''' 'm.kind === '\''open'\'' ? '\''openSeat'\'''
# NX14 送完 / 過時的卡不走
k 'm.total = m.left = 2500;' 'm.total = m.left = 600000;'
# NX15 堆蓋到截圖 / 附圖那一列
k '(e.classList.contains('\''askbar'\'') || e.classList.contains('\''ctw'\''))' 'e.classList.contains('\''askbar'\'')'
# NX16 輸入框捲到畫面外還貼著它(堆跑到視窗外)
k ' || !(r.top < ch - 8 && r.top > 120)) {' ') {'
# NX17 墊高前沒釘住對話區(輸入框被推下去)
k 'tl.dataset.ntH = '\''1'\''; tl.style.height = getComputedStyle(tl).height;' 'tl.dataset.ntH = '\''1'\'';'
# NX18 最後一則走了墊高沒放開
k 'if (!NT.items.length) ntPad(document.getElementById('\''tl'\''), 0); };' '};'
# NX19 沒留 8 px
k 'Math.round(ch - top + 8)' 'Math.round(ch - top)'
# NX20 不跟輸入框一樣寬
k 'b.style.width = Math.round(r.width) + '\''px'\'';' 'b.style.width = '\'''\'';'
# NX21 退休(aeb5c 12-08,SPEC-notice-placement-5b560-1208):一般通知現在就是一律右下;反向那把(又貼輸入框要紅)是 knives-notice-place-aeb5c.sh N2
# NX22 貼輸入框時不是 0.25 秒緩升
k '{ duration: 250, easing: '\''ease-out'\'' }' '{ duration: 400, easing: '\''ease-out'\'' }'
# NX23 滿了把最舊(倒數中)那則收掉,不是收原本最新的
k 'if (NT.items.length >= NT_MAX) ntPark(NT.items.pop());' 'if (NT.items.length >= NT_MAX) ntPark(NT.items.shift());'
# NX24 七成放不下時把最新的收掉
k 'ntPark(NT.items.splice(NT.items.length - 2, 1)[0]);' 'ntPark(NT.items.pop());'
# NX25 七成放不下時收到只剩一則
k 'while (NT.items.length > 2 && box.offsetHeight' 'while (NT.items.length > 1 && box.offsetHeight'
# NX26 補回的接到最新那則後面(不照先後)
k 'while (i > 0 && (L[i - 1].q || 0) > (m.q || 0)) i--;' 'void 0;'
# NX27 DOM 順序不跟著排
k '    for (const e of want) { box.insertBefore(e, a ? a.nextSibling : box.firstChild); a = e; }' ''
# NX28 順序對也一直搬(打斷動畫)
k 'if (now.length === want.length && now.every((e, i) => e === want[i])) return;' ''
# NX29 重排從「還有 N 則」後面開始(正在退場的卡被擠到最下面)
k '    let a = now.length ? now[0].previousSibling : null;' '    let a = null;'

# NX30 aibd 拒「要本人」也放開鎖(下一張卡又倒數一次)
k "keep = Object.prototype.hasOwnProperty.call(NT_KEEP, rc) ? NT_KEEP[rc] : '';" "keep = '';"
# NX31 要本人的說成「沒送到」
k "next_needs_person: 'person'," "next_needs_person: 'stale',"
# NX32 卡上沒有「要你來做」那一句
k "m.res === 'person' ? 'person' : " ''
# NX33 超過 30 分鐘的下一步照倒數(送了被 aibd 拒 next_expired)
k 'if (at > 0 && Date.now() - at > NT_FRESH) return false;' ''

# NX34 /now 說要人做(next_person)也倒數
k "if (n && n.next_person === true && ntNextOf(n.next) === t) {" "if (false) {"
# NX35 鎖不帶寫入時間(同一句再寫一次不再送)
k "+ ntHash(next) + (at ? '.' + at : '');" "+ ntHash(next);"
# NX36 要你來做的卡沒有「打開 {s}」
k "(m.res === 'person' || m.res === 'held' ? k : '')" "''"
# NX37 送前查鎖不帶寫入時間
k 'else if (ntLockGet(m.seat, m.next, m.at)) m.res' 'else if (ntLockGet(m.seat, m.next)) m.res'

# NX38 /now 說已連續自動到上限(next_auto_held)也倒數
k "if (n && n.next_auto_held === true && ntNextOf(n.next) === t) {" "if (false) {"
# NX39 倒數中到了上限照送
k "    else if (n.next_auto_held === true) ntHeld(m);" ""
# NX40 aibd 回 next_auto_limit 也放開鎖(下一張卡又倒數)
k "next_auto_limit: 'held', " ""
# NX41 卡上沒有「已連續自動 5 次,等你按」
k "m.res === 'held' ? 'held' : " ""
# NX42 等你按的卡沒有「打開 {s}」(要打字給那一席才會再接續)
k "(m.res === 'person' || m.res === 'held' ? k : '')" "(m.res === 'person' ? k : '')"

# NX43 分頁藏起來時下一步照每次 200 毫秒扣(背景計時器被放慢,15 秒拖成幾十分鐘;afb95 L1)
k "dt = document.hidden && ntLive(cur) ? Math.min(NT_BG_STEP, gap) : Math.min(200, gap);" "dt = Math.min(200, gap);"
# NX44 席清單還沒讀到就清鎖(全部清掉;afb95 N2)
k "|| !Array.isArray(S.seats) || !S.seats.length) return 0;" ") return 0;"
# NX45 清到別的 localStorage(afb95 N2)
k "if (k && k.indexOf('aib.nt.next.') === 0 && (!keep.has(" "if (k && (!keep.has("
# NX46 每次讀 /now 都清(afb95 N2:十分鐘一次)
k "if (now - (NT.gcAt || 0) < NT_GC_GAP || " "if ("
# NX47 清鎖沒接上(afb95 N2)
k "    ntLockGc(Date.now());" ""
# NX48 現在還在的席的鎖也清掉(afb95 N2)
k "(!keep.has(k.slice(12).split('.')[0]) || ntLockOld(k, now))) drop.push(k);" "true) drop.push(k);"

# NX49 卡上的次數寫死 5(不讀設定)
k "return ntW(k).replace('{n}', String(n)).replace('{s}', who); }" "return ntW(k).replace('{n}', '5').replace('{s}', who); }"
# NX50 等你按的卡沒有「關掉上限」連結
k "if (m.res === 'held' && hasAct('next_auto_set') === true) { if (!lk) {" "if (false) { if (!lk) {"
# NX51 打開上限時送 0(等於沒開)
k "naSet(nao.checked ? (naOk(N.n) && N.n > 0 ? N.n : NA_DEF) : 0);" "naSet(0);"
# NX52 1–99 以外的次數照送
k "    if (!naOk(limit)) { N.msg = { bad: true, text: W.bad }; return render(); }" ""
# NX53 設定面板沒有這一格
k "\${naHtml()}\${tlHtml()}" "\${tlHtml()}"
# NX54 只有上限設定的 aibd 不出設定鈕
k " || hasAct(NA_ST) === true || hasAct(TL_ST) === true;" " || hasAct(TL_ST) === true;"
# NX55 預設次數不是 5
k "NA_DEF = 5;" "NA_DEF = 3;"
# NX56 用戶資料夾頁讀不到時說成「讀不到」(沒說要到這台自己的頁面)
k "N.off = rgCode(e) === 'page_only'; }" "N.off = false; }"
# NX57 卡上沒有上限也寫數字(0 次)
k "if (!(n > 0)) k = 'heldN';" "if (n == null) k = 'heldN';"

# NX59 要你做 / 已達上限的卡照 6–12 秒自己收
k 'const ntStay = (m) => !!(m && (m.res === '\''held'\'' || m.res === '\''person'\''));' 'const ntStay = (m) => false;'
# NX60 要你做的卡不留
k '(m.res === '\''held'\'' || m.res === '\''person'\'')' '(m.res === '\''held'\'')'
# NX61 留著的卡擋住其他卡倒數
k 'const ntCur = () => NT.items.find((x) => !ntStay(x));' 'const ntCur = () => NT.items[0];'
# NX62 人打字給那一席了卡還留著
k 'for (const x of NT.items.filter(ntStay)) if (!ntHeldOff(x) && ntStayGone(x)) ntDrop(x);' ''
# NX63 那一席又忙了卡還留著
k 'n && (n.state === '\''busy'\'' || ntNextOf(n.next) !== m.next)' 'n && (ntNextOf(n.next) !== m.next)'
# NX64 下一步換了卡還留著
k 'n.state === '\''busy'\'' || ntNextOf(n.next) !== m.next));' 'n.state === '\''busy'\''));'
# NX65 席不在了卡還留著
k '&& !seatById(m.seat)) return true;' '&& false) return true;'
# NX66 只剩留著的卡也每 100 毫秒跑一次
k 'if (!cur && now - NT.last < 1000) return;' 'if (false) return;'
# NX67 還在的席的舊鎖不清
k '|| ntLockOld(k, now))) drop.push(k);' ')) drop.push(k);'
# NX68 一小時就算舊
k 'const NT_GC_OLD = 24 * 3600 * 1000;' 'const NT_GC_OLD = 3600 * 1000;'
# NX69 沒帶時間的鎖也清
k 'return t > 0 && now - t > NT_GC_OLD;' 'return !(now - t <= NT_GC_OLD);'

kc() { python3 -I scripts/knife.py apps/web/dist/ws.css "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.css: $1" >&2; }; }
# NX58 到上限的卡變窄時下一步的字被擠成一字一行(說明句不換行)
kc '.nnext.held b,.nnext.person b{flex:1 1 100%}' '.nnext.held b,.nnext.person b{flex:none}'

# 彙總:不咬的把數(上面每把已印 KNIFE-MISS 與錨點)
if [ -n "$KNIFE_MISS" ]; then echo "knives-nstnext-39ac5: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-nstnext-39ac5: 全咬"
# NX70 改了 / 關掉上限,停在到上限的卡不回倒數(18992 #959 L1)
k 'for (const x of NT.items.filter(ntStay)) if (!ntHeldOff(x) && ntStayGone(x)) ntDrop(x);' 'for (const x of NT.items.filter(ntStay)) if (ntStayGone(x)) ntDrop(x);'
# NX71 /now 沒寫 next_auto_held(舊 aibd、剛被 409 擋)也當成解除(先紅在 nt_stay_409_left:409 後 /now 還沒這欄)
k 'n.next_auto_held !== false ||' 'n.next_auto_held === true ||'
# NX72 回倒數沒清 409 留下的鎖 ⇒ 倒數完只說送了、沒送
k "    ntLockSet(m, ''); m.res = ''; m.hn = null;" "    m.res = ''; m.hn = null;"
# NX73 卡上的次數讀現在的設定(改成 10 就寫 10 次)
k 'who, m.hn);' "who, typeof naLimit === 'function' ? naLimit() : null);"
# NX74 卡停下時沒記住那一刻的上限
k "m.hn = typeof naLimit === 'function' ? naLimit() : null; };" "m.hn = null; };"
