#!/usr/bin/env bash
# aib-knives: os=unix
# fc7f9 網頁席的核准卡(Andy 11-29 09:08 / 09:30;08de5 DESIGN-auto-answer-2.0 r4;樣張 r4)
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
ki() { python3 -I scripts/knife.py apps/web/dist/index.html "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS index.html: $1" >&2; }; }
# OA1 高風險 / 看不清照卡上的時效全給
k 'if (strict) holds = holds.filter((h) => h === '\''once'\'');' 'if (false) holds = [];'
# OA2 時效不過白名單
k 'let holds = Array.isArray(f('\''holds'\'')) ? OA_HOLDS.filter((h) => f('\''holds'\'').includes(h)) : [];' 'let holds = Array.isArray(f('\''holds'\'')) ? f('\''holds'\'') : [];'
# OA3 看不到全部也給同意
k 'const allow = all ? a.holds.map(' 'const allow = true ? a.holds.map('
# OA4 全文長度不明當沒截
k 'const cut = !!raw && (len === null || len > oaLen(shownRaw));' 'const cut = !!raw && (len !== null && len > oaLen(shownRaw));'
# OA5 讀回的全文比 object_len 短也算看完
k '(typeof st.full === '\''string'\'' && a.len !== null && oaLen(st.full) >= a.len)' '(typeof st.full === '\''string'\'')'
# OA6 沒次數照樣可按
k 'btn(h, W.hold[h], i === 0, a.noLeft || !!st.busy)' 'btn(h, W.hold[h], i === 0, !!st.busy)'
# OA7 逾時還出鈕
k 'const over = oaExpired(a.expires), gone' 'const over = false, gone'
# OA8 卡號不檢查
k 'const id = OA_ID.test(base.card), expires' 'const id = true, expires'
# OA9 內容不過 esc
k '<pre class="wkr oaobj">${esc(full !== null ? full : a.obj)}' '<pre class="wkr oaobj">${(full !== null ? full : a.obj)}'
# OA10 控制 / 雙向字元照畫
k 'return OA_BAD.some((r) => n >= r[0] && n <= r[1]) ?' 'return false ?'
# OA11 卡走通用分支(讀卡上的 level / actions / text)
k 'if (oaKind(c)) { if (' 'if (false) { if ('
# OA12 等人卡出暫不處理
k 'if (x.card && !(x.oa && x.oa.waiting)) b.push(' 'if (x.card) b.push('
# OA13 席面板小框接核准卡
k '&& !oaKind(x) && !S.dismissed.has(x.card_id) && x.kind' '&& !S.dismissed.has(x.card_id) && x.kind'
# OA14 送沒列的時效
k '|| !a.holds.includes(choice) || !oaSeenAll(a, st)' '|| !oaSeenAll(a, st)'
# OA15 沒看全也送
k '|| !oaSeenAll(a, st) || a.noLeft || st.busy)) return;' '|| a.noLeft || st.busy)) return;'
# OA16 逾時還送
k 'if (st.done || oaExpired(a.expires) || a.gone) return;' 'if (st.done || a.gone) return;'
# OA17 aibd 沒列 act 照送
k 'if (hasAct('\''approval_answer'\'') !== true) return;' 'if (false) return;'
# OA18 展開不看 act
k 'if (hasAct('\''approval_object'\'') !== true) return;' 'if (false) return;'
# OA19 收回不看 act
k 'if (hasAct('\''approval_grant_revoke'\'') !== true) return;' 'if (false) return;'
# OA20 沒列 act 也畫鈕
k 'if (!closed && a.id && hasAct('\''approval_answer'\'') === true) {' 'if (!closed && a.id) {'
# OA21 202 的對照碼不檢查照貼
k 'if (FP_CODE_RE.test(given)) { st.code = given;' 'if (given) { st.code = given;'
# OA22 次數用完只寫原始錯誤
k 'return k ? W.err[k] : generic;' 'return generic;'
# OA23 動態列讀不到 open 裡的欄位
k 'f = (k) => (oaOwn(o, k) ? o[k] : c[k]);' 'f = (k) => c[k];'
# OA24 視窗不跟最新的卡
k 'S.card.ev = live || Object.assign({}, S.card.ev,' 'S.card.ev = S.card.ev || Object.assign({}, live,'
# OA25 點鈕沒接
k 'const b = x.closest('\''[data-oa]'\''); if (b) {' 'const b = null; if (b) {'
# OA26 縮放算式沒上限
k 'Math.max(1, Math.min(2, 1 + (avail - m.rest - 2) / m.max))' 'Math.max(1, 1 + (avail - m.rest - 2) / m.max)'
# OA31 同卡號換內容仍沿用舊的全文
k 'else if (v.sig !== sig) S.oa.delete(str(c.card_id));' 'else if (false) S.oa.delete(str(c.card_id));'
# OA32 同卡號兩張照樣給同意鈕
k 'const dup = oaDup(a.card), all = !dup && oaSeenAll(a, st);' 'const dup = false, all = oaSeenAll(a, st);'
# OA33 同卡號兩張照樣送同意
k 'if (choice !== '\''deny'\'' && (oaDup(card) || !a.holds.includes(choice) ||' 'if (choice !== '\''deny'\'' && (!a.holds.includes(choice) ||'
# RF1 確認卡不寫原因
k 'rf = !(e && e.pageMsg) && !FP_NO[rs] && typeof fpRefused === '\''function'\'' ? fpRefused(e) : null;' 'rf = null;'
# RF2 再按沒用的也叫他再按
k '(rf.again ? FP_REF_W.again[i] : FP_REF_W.no[i])' 'FP_REF_W.again[i]'
# RF3 卡上固定寫再按一次
k '${o.tail ? `<div class="fph">${esc(o.tail)}</div>` : '\'''\''}' '<div class="fph">要做再按一次。</div>'
# RF4 可以再按的清單失效
k 'again: FP_REF_AGAIN.includes(k), known: true' 'again: false, known: true'
# RF5 指紋自己的失敗也被改寫
k 'if (codes.some((c) => /^(finger_|owner_check_)/.test(c))) return null;' 'if (false) return null;'
# RF6 不認得的碼不帶原字
k 'return raw ? { why: FP_REF_W.other[i] + '\''('\'' + raw + '\'')'\'', again: true, known: false } : null;' 'return raw ? { why: FP_REF_W.other[i], again: true, known: false } : null;'
# RF7 原因碼不檢查字形
k 'typeof c === '\''string'\'' && /^[a-z_0-9]{1,48}$/.test(c));' 'typeof c === '\''string'\'');'
# RF8 開席紅字照舊寫不收欄位
k 'if (rf && rf.known) return rf.why; } // 本人確認卡與這條紅字同一句' '} // 本人確認卡與這條紅字同一句'
# GX1 還沒輪到的步驟把動作丟掉
k 'extra ? `<div class="gxb ${st === '\''ok'\'' ? '\''gx2'\'' : '\''gx3'\''}">${extra}</div>` : '\'''\'';' 'extra && st === '\''ok'\'' ? `<div class="gxb gx2">${extra}</div>` : '\'''\'';'
# GX2 做完的步驟動作不收
k '${st === '\''ok'\'' ? '\''gx2'\'' : '\''gx3'\''}' '${'\''gx3'\''}'
# GX3 檢查失敗不標紅
k 'return '\''fail'\'';' 'return st === '\''ok'\'' ? '\''ok'\'' : on ? '\''cur'\'' : '\''todo'\'';'
# GX4 檢查全好也標失敗
k 'H.r.hosts.some((h) => h && h.code !== '\''ok'\'')' 'H.r.hosts.some((h) => h)'
# GX5 做完的次要動作一直亮著
kc '@media (hover:hover){.gx2{opacity:0;max-height:0;' '@media (hover:hover){.gx2{opacity:1;max-height:99px;'
# GX6 鍵盤走到也看不到
kc '.gxs:hover .gx2,.gxs:focus-within .gx2{opacity:1;' '.gxs:hover .gx2{opacity:1;'
# GX7 觸控沒有常顯
kc '.gxb .k.g,.gxb a.k.g{min-height:44px}.gx2{opacity:1;max-height:none}' '.gxb .k.g,.gxb a.k.g{min-height:44px}'
# GX8 失敗那行又擠在鈕旁邊
kc '.gxb .row{display:block;' '.gxb .row{display:flex;'
# RF9 不認得的碼也寫「什麼都沒改」
k 'card.tail = rf.known ?' 'card.tail = true ?'
# RF10 5xx 當成認得的拒絕
k 'if (e.status === 0 || e.status >= 500) return' 'if (false) return'
# RF11 不確定時標題還寫沒有執行
k 'card.head = rf.known ? '\'''\'' :' 'card.head = true ? '\'''\'' :'
# AN1 節奏改回快的
k 'const GX_T = { step: 240, dur: 450,' 'const GX_T = { step: 60, dur: 450,'
# AN2 一次全開(不錯開)
k 'delay: d[i], easing: GX_T.ease' 'delay: 0, easing: GX_T.ease'
# AN3 高度不從 0 長
k 'const gxShut = (el) => ({ height: '\''0px'\'',' 'const gxShut = (el) => ({ height: '\''auto'\'','
# AN4 重畫後從頭播
k 'easing: GX_T.ease, fill: '\''backwards'\'' }).currentTime = gone;' 'easing: GX_T.ease, fill: '\''backwards'\'' }).currentTime = 0;'
# AN5 超過 8 項不加快
k 'room && n > 8)' 'room && n > 999)'
# AN6 收合不等動畫
k 'setTimeout(() => { S.gxClosing = false; set(false); render(); }, GX_T.close);' 'S.gxClosing = false; set(false); render();'
# AN7 減少動態照播
k 'if (!els.length || gxStill() ||' 'if (!els.length ||'
# AN8 指引點了不走動畫
k 'gxToggle('\''guide'\'', k, was, (on) => { O[k] = on; }); return; }' 'O[k] = !was; return render(); }'
# AN9 重畫後不接著跑
k 'if (typeof gxPlay === '\''function'\'' && S.gxa) queueMicrotask(gxPlay);' ''
# AN10 樹的列數到別的分支
k 'Number(e.dataset.depth) > Number(row.dataset.depth)' 'Number(e.dataset.depth) >= Number(row.dataset.depth)'
# CR1 不擋 dgrs 席
k 'String(s.mode || '\''safe'\'') !== '\''safe'\''' 'String(s.mode || '\''safe'\'') === '\''never'\'''
# CR2 重新確認過還擋著
k 'r.carried === true && r.reconfirmed !== true' 'r.carried === true'
# CR3 送出不停用
k '${S.sending || carryLock(s) ? '\''disabled'\'' : '\'''\''}>送出' '${S.sending ? '\''disabled'\'' : '\'''\''}>送出'
# CR4 原因不寫
k '</span></div>${carryNote(s)}' '</span></div>'
# CR5 能就地確認卻丟掉憑證
k 'S.carry.carried && S.carry.can) return carryReconfirm();' 'S.carry.carried && !S.carry.can) return carryReconfirm();'
# CR6 失敗當成功
k ': rpW('\''fail'\'') + errText(e); }' ': (C.carried = false, '\'''\''); }'
# CR7 開頁不問配對狀態
k '    if (S.carryBusy || S.pair ||' '    if (true || S.pair ||'
# CR8 舊字回來
k '按〔重新配對〕就好' '回母體那一頁再按一次'
# PL1 配對畫面不翻
k 'if (i < 0 || typeof t !== '\''string'\'') return t;' 'if (true) return t;'
# PL2 倒數不翻
k 'let o = t; for (const [re, f] of PAIR_LN) o = o.replace(re, (m, n) => f[i](n || '\'''\''));' 'let o = t;'
# PL3 換語言不重畫
k 'typeof askLang === '\''function'\'' ? askLang() : '\'''\'']);' ''\'''\'']);'
# PL4 預覽開門票那句又叫人回別頁
k '請照常打配對碼'\'' });' '請照常打配對碼(或回母體再按一次「打開」)'\'' });'
# PL5 較短的句子先換(長句被拆)
k '.sort((a, b) => b.length - a.length)' '.sort((a, b) => a.length - b.length)'
# OA27 一列改成會換行
kc '.eb .oarow{display:flex;flex-wrap:nowrap;' '.eb .oarow{display:flex;flex-wrap:wrap;'
# OA28 滑過不放大
kc '.eb .oarow .k:hover:not(:disabled){font-size:var(--oaz,24px)}' '.eb .oarow .k:hover:not(:disabled){}'
# OA29 減少動態照做動畫
kc '@media (prefers-reduced-motion:reduce){.eb .oarow .k{transition:none}}' '@media (prefers-reduced-motion:reduce){}'
# OA30 觸控不到 44
kc '.eb .oarow .k{min-height:44px;min-width:44px' '.eb .oarow .k{min-height:30px;min-width:44px'

# CR9 work 席的確認視窗又寫完全權限那句
k 'const CARRY_ACT = { dgrs: '\''type_dgrs'\'', work: '\''type_work'\'',' 'const CARRY_ACT = { dgrs: '\''type_dgrs'\'', work: '\''type_dgrs'\'','
# CR10 不認得的模式冒用完全權限的鍵
k 'CARRY_ACT[s.mode] : '\''type_seat'\'');' 'CARRY_ACT[s.mode] : '\''type_dgrs'\'');'
# CR11 舊 aibd 不認新鍵沒退回
k 'throw e; await ask({ act: '\''type_dgrs'\'' }); }' 'throw e; throw e; }'
# CR13 沒帶 seat_id
k '{ act: carryAct(s), seat_id: String(s.seat_id) }' '{ act: carryAct(s), seat: String(s.code) }'
# CR14 安全席也當被鎖的送
k 'body = carryLock(s) && s.seat_id ?' 'body = s && s.seat_id ?'
# CR15 席對不上的三個碼照一般錯誤寫
k '].some((c) => ['\''reconfirm_act_mismatch'\'',' '].some((c) => ['\''reconfirm_act_x'\'','
# CR12 別的拒絕也重問一次
k 'includes('\''reconfirm_act_unknown'\'')) throw e;' 'includes('\''reconfirm_act_unknown'\'') && false) throw e;'
# 彙總:不咬的把數(上面每把已印 KNIFE-MISS 與錨點)
if [ -n "$KNIFE_MISS" ]; then echo "knives-apprcard-fc7f9: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-apprcard-fc7f9: 全咬"
