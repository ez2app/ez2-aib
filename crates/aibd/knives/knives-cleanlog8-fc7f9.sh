#!/usr/bin/env bash
# fc7f9 清理卡「清理 | 記錄」分頁 + 四級分段 + 紅級另走(ebab8 11-28 15:01 / 15:43;DECISION-cleanup-catalog-ebab8-1128 r1 r3;6770f DESIGN-cleanlog;3e53b PRE-READ-cleanlog-patrol CL2 / CL5 / L1 / L4)
# 第 8 份(11-29 pv10 #904:一檔超過 crate knives 的時限,依序切開;刀的內容與順序不變)
# k / kc broken turn the_page_is_checked_without_a_browser (ws-static) red.
# ebab8 / 90856 n=55 a1c:一把不咬不再停在那裡(set -e 讓後面 81 把沒跑)⇒ 每把都跑、最後彙總;有任何一把不咬 ⇒ 整檔 rc 1(判紅照舊)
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
# HM2 不認 on(ebab8 22:21 表單 / c2f0b dc6b0916e0 host_mode / 3e53b d1bc N1)
k 'if (C && C.host_mode === '\''on'\'') return false;' 'if (C && C.host_mode === '\''x'\'') return false;'
# SFN1 提示句不要 SHA256(ebab8 22:21 表單 / c2f0b dc6b0916e0 host_mode / 3e53b d1bc N1)
k '產簽核單給我審;簽核單要在畫面印出容器主機鑰匙的完整 SHA256,跑完' '產簽核單給我審,跑完'
# SR1 沒 act 也畫登記鈕(6770f 22:2x site_code / IFACE-site-first §二)
k 'if (s.why === '\''not_registered'\'' && sc && hasAct('\''site_first_register'\'') === true) {' 'if (s.why === '\''not_registered'\'' && sc) {'
# SR2 站碼不核形狀(6770f 22:2x site_code / IFACE-site-first §二)
k '    const sc = G && sfCodeOk(G.site_code, G) ? G.site_code : '\'''\'';' '    const sc = G && typeof G.site_code === '\''string'\'' ? G.site_code : '\'''\'';'
# SR3 送出多帶欄位(6770f 22:2x site_code / IFACE-site-first §二)
k 'await fingerAct('\''site_first_register'\'', { code: sc });' 'await fingerAct('\''site_first_register'\'', { code: sc, site_url: G.site_url });'
# SR4 錯誤不顯示(6770f 22:2x site_code / IFACE-site-first §二)
k '${R.err ? `<span class="trm bad">${esc(R.err)}</span>` : '\'''\''}</div></div>`; }' '</div></div>`; }'
# SR5 取消也報錯(6770f 22:2x site_code / IFACE-site-first §二)
k 'R.err = rc === '\''finger_cancel'\'' ? '\'''\'' :' 'R.err = rc === '\''x'\'' ? '\'''\'' :'
# SR6 登記鈕沒接(6770f 22:2x site_code / IFACE-site-first §二)
k '    if (x.closest('\''[data-gsfreg]'\'')) return sfReg();' '    if (x.closest('\''[data-gsfreg-x]'\'')) return sfReg();'
# SR7 驗證窗沒字(6770f 22:2x site_code / IFACE-site-first §二)
k '    site_first_register: (b) => ['\''把測試站 '\''' '    site_first_register_x: (b) => ['\''把測試站 '\'''
# NYW1 not_yet_windows 沒字(6770f 284d8ea527 夾具 / not_yet_windows)
k 'not_yet_windows: '\''這版 Windows 還不能,量過就開'\'', source_error: '\''AIB 這一項讀不到'\''' 'source_error: '\''AIB 這一項讀不到'\'''
# FX2 howto 不看 why(6770f 284d8ea527 夾具 / not_yet_windows)
k 'if (s.why === '\''no_receipt'\'') return' 'if (s.why !== '\''ok'\'') return'
# SR8 錯碼不翻白話(6770f IFACE-site-first r1 錯碼)
k 'Object.prototype.hasOwnProperty.call(SF_REG_WHY, rc) ? SF_REG_WHY[rc] +' 'false ? SF_REG_WHY[rc] +'
# SR9 錯碼不讀 body.reason(6770f IFACE-site-first r1 錯碼)
k 'const rc = e && (e.reason || e.code || (e.body && (e.body.reason || e.body.code))), fd' 'const rc = e && (e.reason || e.code), fd'
# SR10 錯碼表沒用 hasOwn(6770f IFACE-site-first r1 錯碼)
k 'typeof rc === '\''string'\'' && Object.prototype.hasOwnProperty.call(SF_REG_WHY, rc) ?' 'typeof rc === '\''string'\'' && SF_REG_WHY[rc] ?'
# SR11 欄位不附(6770f 382fd2404c 拒絕形狀 {code, field})
k '(rc === '\''site_receipt_bad'\'' && fd ? '\''(欄位 '\'' + fd + '\'')'\'' : '\'''\'')' ''\'''\'''
# SR12 欄位不核形狀(6770f 382fd2404c 拒絕形狀 {code, field})
k 'typeof e.body.field === '\''string'\'' && /^[a-z_.]{1,40}$/.test(e.body.field) ? e.body.field : '\'''\''' 'typeof e.body.field === '\''string'\'' ? e.body.field : '\'''\'''
# SR13 page_only 沒字(6770f 382fd2404c 拒絕形狀 {code, field})
k 'page_only: '\''只有這台 AIB 的內建頁能登記測試容器'\'', ' ''
# SSO1 送出別席的 seat_id(ebab8 22:39 已開席改帳號順序)
k 'await act('\''seat_acct_order'\'', { seat_id: s.seat_id, ids });' 'await act('\''seat_acct_order'\'', { seat_id: S.seats[0].seat_id, ids });'
# SSO2 改完沒重讀(ebab8 22:39 已開席改帳號順序)
k '    S.soSeat = null; await arLoad(true); // 改完(或被拒)一定重讀' '    S.soSeat = null; // 改完(或被拒)一定重讀'
# SSO3 歸檔的席也畫(ebab8 22:39 已開席改帳號順序)
k '    if (!s || isArch(s) || !SO_FAM.includes(k) || !soCan()) return '\'''\'';' '    if (!s || !SO_FAM.includes(k) || !soCan()) return '\'''\'';'
# SSO4 不是 Claude / Codex 也畫(ebab8 22:39 已開席改帳號順序)
k '    if (!s || isArch(s) || !SO_FAM.includes(k) || !soCan()) return '\'''\'';' '    if (!s || isArch(s) || !soCan()) return '\'''\'';'
# SSO5 沒寫下次才生效(ebab8 22:39 已開席改帳號順序)
k '<div class="apn sonext">改了下次換帳號時生效,不會打斷現在這一輪</div>' '<div class="apn sonext"></div>'
# SSO6 按到別席那格也送(ebab8 22:39 已開席改帳號順序)
k 'const A = S.soSeat; if (!A || A.seat !== box.dataset.soseat || A.busy) return true;' 'const A = S.soSeat; if (!A || A.busy) return true;'
# SSO7 別家的存檔也當這一位的(ebab8 22:39 已開席改帳號順序)
k 'return r && r.provider === k && Array.isArray(r.custom)' 'return r && Array.isArray(r.custom)'
# SSO8 沒改也出存檔鈕(ebab8 22:39 已開席改帳號順序)
k 'const save = S.ar && S.ar.d && now !== was ?' 'const save = S.ar && S.ar.d ?'
# SSO9 權限格沒放帳號順序(ebab8 22:39 已開席改帳號順序)
k '${msg}${typeof soSeatHtml === '\''function'\'' ? soSeatHtml(s) : '\'''\''}${ptLogHtml(s.seat_id)}' '${msg}${ptLogHtml(s.seat_id)}'
# SSO10 回到預設送空陣列(ebab8 22:39 已開席改帳號順序)
k 'const soIds = (A, k) => (A.so ? soList(A, k).map((a) => a.id) : null);' 'const soIds = (A, k) => (A.so ? soList(A, k).map((a) => a.id) : []);'
# SSO11 拒了不說原因(ebab8 22:39 已開席改帳號順序)
k 'catch (e) { m = { bad: true, text: '\''沒有存:'\'' + (soErr(e) || errText(e)) }; }' 'catch (e) { m = { bad: true, text: '\''沒有存'\'' }; }'
# RD1 預覽以外也讀(ebab8 22:39 換版補登卡)
k '    if (S.rdTried || !inPreview() || hasAct(SP_ADD) !== true) return;' '    if (S.rdTried || hasAct(SP_ADD) !== true) return;'
# RD2 每次畫都重讀(ebab8 22:39 換版補登卡)
k '    S.rdTried = true; if (!(S.sp && (S.sp.d || S.sp.busy))) spLoad();' '    if (!(S.sp && (S.sp.d || S.sp.busy))) spLoad();'
# RD3 can_add 不看(ebab8 22:39 換版補登卡)
k 'd.policy !== '\''loaded'\'' || d.can_add !== true || !W.length' 'd.policy !== '\''loaded'\'' || !W.length'
# RD4 清單空了卡還在(ebab8 22:39 換版補登卡)
k 'd.can_add !== true || !W.length || hasAct(SP_ADD) !== true) return '\'''\'';' 'd.can_add !== true || hasAct(SP_ADD) !== true) return '\'''\'';'
# RD5 卡不在等你決定(ebab8 22:39 換版補登卡)
k '${evBlkCtrl('\''dq'\'', true)}${typeof pnBtn === '\''function'\'' ? pnBtn() : '\'''\''}</div>${rd}${open ? prog + body : '\'''\''}</div>`;' '${evBlkCtrl('\''dq'\'', true)}${typeof pnBtn === '\''function'\'' ? pnBtn() : '\'''\''}</div>${open ? prog + body : '\'''\''}</div>`;'
# RD6 補登鈕沒接(ebab8 22:39 換版補登卡)
k '    if (x.closest('\''[data-rdadd]'\'')) { if (typeof spAdd === '\''function'\'') spAdd(); return; }' '    if (x.closest('\''[data-rdadd-x]'\'')) { if (typeof spAdd === '\''function'\'') spAdd(); return; }'
# 彙總:不咬的把數(上面每把已印 KNIFE-MISS 與錨點)
if [ -n "$KNIFE_MISS" ]; then echo "knives-cleanlog8-fc7f9: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-cleanlog8-fc7f9: 全咬"
