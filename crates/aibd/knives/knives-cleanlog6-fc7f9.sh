#!/usr/bin/env bash
# aib-knives: os=unix
# fc7f9 清理卡「清理 | 記錄」分頁 + 四級分段 + 紅級另走(ebab8 11-28 15:01 / 15:43;DECISION-cleanup-catalog-ebab8-1128 r1 r3;6770f DESIGN-cleanlog;3e53b PRE-READ-cleanlog-patrol CL2 / CL5 / L1 / L4)
# 第 6 份(11-29 pv10 #904:一檔超過 crate knives 的時限,依序切開;刀的內容與順序不變)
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
# HR11 沒有主機不說(6770f IFACE-host-reach r0)
k 'r && r.state === '\''no_hosts'\'' ? `<div class="stn">${esc(R.none)}</div>` : r && r.state === '\''list_error'\''' 'r && r.state === '\''list_error'\'''
# HR12 不寫上次連得上的時間(6770f IFACE-host-reach r0)
k '`<span class="stn">${esc(R.last + new Date(at * 1000).toTimeString().slice(0, 5))}</span>` : '\'''\''' ''\'''\'' : '\'''\'''
# HR13 四語少 no_ssh 字(6770f IFACE-host-reach r0)
k 'no_ssh: '\''這台電腦沒有系統的 ssh 程式'\'', no_answer: '\''連不到' 'no_answer: '\''連不到'
# SOP1 舊 aibd 也出帳號區(08de5 IFACE-seat-account-order r1)
k '  const soCan = () => arHas('\''seat_acct_order'\'') && arHas('\''acct_list'\'');' '  const soCan = () => arHas('\''acct_list'\'');'
# SOP2 沒排到的不接後面(08de5 IFACE-seat-account-order r1)
k '    return a.concat(L.filter((x) => !a.includes(x)));' '    return a;'
# SOP3 重複的排兩次(08de5 IFACE-seat-account-order r1)
k 'if (x && !a.includes(x)) a.push(x); }' 'if (x) a.push(x); }'
# SOP4 別家的排法也套用(08de5 IFACE-seat-account-order r1)
k 'ids = A && A.so && A.so.k === k && Array.isArray(A.so.ids) ? A.so.ids : null;' 'ids = A && A.so && Array.isArray(A.so.ids) ? A.so.ids : null;'
# SOP5 第一版多收一家(08de5 IFACE-seat-account-order r1)
k '  const SO_FAM = ['\''claude'\'', '\''codex'\''];' '  const SO_FAM = ['\''claude'\'', '\''codex'\'', '\''grok'\''];'
# SOP6 沒寫排第一不保留額度(08de5 IFACE-seat-account-order r1)
k 'const facts = ['\''先用排第一的,它到上限才換下一組;排第一不等於替這一席保留額度'\''];' 'const facts = ['\''先用排第一的,它到上限才換下一組'\''];'
# SOP7 沒寫 API Key 另計費(08de5 IFACE-seat-account-order r1)
k '    if (O.some((a) => a.method === '\''api_key'\'')) facts.push('\''API Key 帳號照用量另外計費'\'');' '    if (O.some((a) => a.method === '\''api_key_x'\'')) facts.push('\''API Key 帳號照用量另外計費'\'');'
# SOP8 往前越過第一個(08de5 IFACE-seat-account-order r1)
k '    if (i < 0 || j < 0 || j >= ids.length || i === j) return false;' '    if (i < 0 || j >= ids.length || i === j) return false;'
# SOP9 回到預設沒清掉(08de5 IFACE-seat-account-order r1)
k 'if (!(A.so && A.so.k === k)) A.so = { k, ids: soAccts(k).map((a) => a.id) }; } else A.so = null;' 'if (!(A.so && A.so.k === k)) A.so = { k, ids: soAccts(k).map((a) => a.id) }; }'
# SOP10 沒選自訂也帶順序(08de5 IFACE-seat-account-order r1)
k '      if (A.so && A.so.k === pv.key && SO_FAM.includes(pv.key) && soCan()) body.account_order' '      if (SO_FAM.includes(pv.key) && soCan()) body.account_order'
# SOP11 讀完帳號不重畫開席視窗(08de5 IFACE-seat-account-order r1)
k '    if (S.ftab === '\''login'\'' || S.add || (S.pt && S.pt.seat)) render();' '    if (S.ftab === '\''login'\'' || (S.pt && S.pt.seat)) render();'
# SOP12 沒帳號資料不去讀(08de5 IFACE-seat-account-order r1)
k '    if (!S.ar || !S.ar.d) { arLoad(); return' '    if (!S.ar || !S.ar.d) { return'
# SOP13 第一個還能往前(08de5 IFACE-seat-account-order r1)
k ',第 ${i + 1} 位,共 ${O.length} 位;拖曳排序' ',第 ${i} 位,共 ${O.length} 位;拖曳排序'
# SOP14 外掛關著也給排(08de5 IFACE-seat-account-order r1)
k '    if (!S.ar.d.plugin_on || L.length < 2) return' '    if (L.length < 2) return'
# SOP15 拒絕碼沒白話(08de5 IFACE-seat-account-order r1)
k 'seat_order_duplicate: '\''同一組帳號排了兩次,重新排一次'\'', order_changed' 'order_changed'
# SOP16 帳號變了不重讀(08de5 IFACE-seat-account-order r1)
k 'if (soErr(e) === SO_ERR.order_changed) arLoad(true); }' 'if (soErr(e) === SO_ERR.order_changed) {} }'
# SOP17 沒寫只有用完才換、不主動切回(3e53b N1 / ebab8 21:58)
k '    facts.push('\''只有現在這個帳號用完才換;換的時候照順序從第一個能用的挑'\'');' '    facts.push('\'''\'');'
# SOP19 每列沒有用量條(ebab8 21:58 Andy「使用量與上限」)
k '${esc(st.w)}</span>${soUse(a, nowS)}</div>`;' '${esc(st.w)}</span></div>`;'
# SOP20 API Key 那列沒寫可能另計費
k '${a.method === '\''api_key'\'' ? '\''<em class="sobill">可能另計費</em>'\'' : '\'''\''}' '${'\'''\''}'
# SOP21 沒量的帳號不說為什麼(001c4 12-15 重錨:5fc2e8915b 在有量那邊加了 acStale,只拿掉沒量那句)
k '${soHasUse(a) ? acStale(a.usage) : '\''<i class="sonouse">這個帳號還沒開過席,看不到用量</i>'\''}' '${soHasUse(a) ? acStale(a.usage) : '\'''\''}'
# SOP22 不寫幾點重置
k 'return r ? `<i class="sorst">${esc(arHm(Number(r.resets_at)))} 重置</i>` : ' 'return false ? `<i class="sorst">${esc(arHm(Number(r.resets_at)))} 重置</i>` : '
# SOP18 開席拒絕不讀 reason(IFACE r2:400 invalid_request + reason)
k '  const soErr = (e) => { const c = [rgCode(e), e && e.code]' '  const soErr = (e) => { const c = [e && e.code]'
# HSB1 管理主機的席拒絕沒白話(c2f0b B3 3927a323ce)
k 'host_seat_alone: '\''管理主機的席要開在自己的資料夾:' 'host_seat_alone_x: '\''管理主機的席要開在自己的資料夾:'
# HSB2 夥伴鑰匙只剩一半沒白話(c2f0b B3 3927a323ce)
k 'partner_key_half: '\''夥伴鑰匙只剩公鑰、私鑰不見了;' 'partner_key_half_x: '\''夥伴鑰匙只剩公鑰、私鑰不見了;'
# HSB3 已交給夥伴照舊說名稱重複(c2f0b B3 3927a323ce)
k 'host_name_taken: '\''這台已經交給一位夥伴了'\''' 'host_name_taken: '\''名稱跟另一台重複'\'''
# HSB4 交管對象未到沒白話(c2f0b B3 3927a323ce)
k 'handoff_target_pending: '\''這一版還不能交:' 'handoff_target_pending_x: '\''這一版還不能交:'
# HSB5 管理主機的席照樣帶交接單送出(c2f0b B3)
k "    if (A.mode === 'host' && (hoPath || mpPath)) { A.msg = HS_WHY.host_seat_alone;" "    if (false && (hoPath || mpPath)) { A.msg = HS_WHY.host_seat_alone;"
# SRV1 伺服器也能勾給席(6770f 210c83ce9e 登記伺服器)
k 'L = (H.list || []).filter(hsGive), SV' 'L = (H.list || []), SV'
# SRV2 授權行不核形狀就畫(6770f 210c83ce9e 登記伺服器)
k '/.test(r.reach_line) ? { name: body.name, line: r.reach_line, open:' '/.test(r.reach_line) || typeof r.reach_line === '\''string'\'' ? { name: body.name, line: r.reach_line, open:'
# SRV3 不帶 from manual(6770f 210c83ce9e 登記伺服器)
k 'const body = { from: '\''manual'\'', name: String(F.name).trim(), hostname:' 'const body = { name: String(F.name).trim(), hostname:'
# SRV4 選填欄沒帶(6770f 210c83ce9e 登記伺服器)
k 'if (hk) body.hostkey = hk; if (rf) body.reach_from = rf;' 'if (hk) body.hostkey = hk;'
# SRV5 代號重複說成已交給夥伴(6770f 210c83ce9e 登記伺服器)
k '(hsCode(e) === '\''host_name_taken'\'' ? '\''代號跟另一台重複'\'' : hsWhy(e))' '(hsWhy(e))'
# 彙總:不咬的把數(上面每把已印 KNIFE-MISS 與錨點)
if [ -n "$KNIFE_MISS" ]; then echo "knives-cleanlog6-fc7f9: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-cleanlog6-fc7f9: 全咬"
