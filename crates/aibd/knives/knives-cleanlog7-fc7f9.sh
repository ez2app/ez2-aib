#!/usr/bin/env bash
# fc7f9 清理卡「清理 | 記錄」分頁 + 四級分段 + 紅級另走(ebab8 11-28 15:01 / 15:43;DECISION-cleanup-catalog-ebab8-1128 r1 r3;6770f DESIGN-cleanlog;3e53b PRE-READ-cleanlog-patrol CL2 / CL5 / L1 / L4)
# 第 7 份(11-29 pv10 #904:一檔超過 crate knives 的時限,依序切開;刀的內容與順序不變)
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
# SRV9 複製鈕沒接(6770f 210c83ce9e 登記伺服器)
k 'if (x.closest('\''[data-hscopy]'\'')) { const R = H.reach;' 'if (x.closest('\''[data-hscopy-x]'\'')) { const R = H.reach;'
# SRV10 授權行沒說由簽核單放(6770f 210c83ce9e 登記伺服器)
k '由開站簽核單放上去(要本人驗證),AI 不會自己連過去放' 'AI 不會自己連過去放'
# SRV6 位址不核 IP(6770f 210c83ce9e 登記伺服器)
k '    if (!hsIp(addr)) return HS_WHY.host_addr_not_ip;' '    // knife SRV6'
# SRV7 代號不核形狀(6770f 210c83ce9e 登記伺服器)
k '    if (!/^[a-z0-9][a-z0-9-]{0,31}$/.test(name)) return HS_WHY.bad_name;' '    // knife SRV7'
# SRV8 出口 IP 不核(6770f 210c83ce9e 登記伺服器)
k '    if (from && !hsIp(from)) return HS_WHY.bad_reach_from;' '    // knife SRV8'
# SF1 B3/B4 列不畫子列(6770f IFACE-site-first r0 §三)
k '      if (s.id === '\''host_handoff'\'' || s.id === '\''site_first'\'') out.push(sfHtml(s, S.guide));' '      if (s.id === '\''host_handoff_x'\'') out.push(sfHtml(s, S.guide));'
# SF3 站網址不核形狀(6770f IFACE-site-first r0 §三)
k '/^https:\/\/[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?(?:\.[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?)+$/.test(G.site_url)' '/./.test(G.site_url)'
# SF4 沒到 ok 也出站網址(6770f IFACE-site-first r0 §三)
k '    if (s.why === '\''ok'\'' && u) return' '    if (u) return'
# SF5 複製鈕沒接(6770f IFACE-site-first r0 §三)
k '    if (x.closest('\''[data-gsfcopy]'\'')) return sfCopy();' '    if (x.closest('\''[data-gsfcopy-x]'\'')) return sfCopy();'
# SF6 Windows 不說還不能(6770f IFACE-site-first r0 §三)
k 's.why === '\''no_seat'\'' && typeof hsWinWait === '\''function'\'' && hsWinWait() ?' 'false ?'
# SF7 路線直接點進管理主機(6770f IFACE-site-first r0 §三)
k '    open_host_seat: { to: ['\''[data-add="1"]'\''] },' '    open_host_seat: { to: ['\''[data-add="1"]'\'', '\''.adlg [data-addm=host]'\''] },'
# SF8 B3/B4 借用通用字(6770f IFACE-site-first r0 §三)
k 'no_container: '\''還沒有可以交出去的測試容器(先完成「第一個網站」)'\'', ' 'no_container_x: '\''還沒有可以交出去的測試容器(先完成「第一個網站」)'\'', '
# SF9 複製失敗也說已複製(6770f IFACE-site-first r0 §三)
k 'S.gsfCopied = true; } catch (e) { S.gsfCopied = false; }' 'S.gsfCopied = true; } catch (e) { S.gsfCopied = true; }'
# SV1 指引不直接開表(ebab8 22:1x 登記一台伺服器一個入口兩處叫)
k '    if ((k === '\''add_server'\'' || k === '\''add_host'\'') && typeof srvOpen === '\''function'\'' && srvOpen()) return true;' '    if ((k === '\''x'\'') && typeof srvOpen === '\''function'\'' && srvOpen()) return true;'
# SV2 左欄不畫伺服器區(ebab8 22:1x 登記一台伺服器一個入口兩處叫)
k '      th: (typeof srvHtml === '\''function'\'' ? srvHtml() : '\'''\'') + testHostHtml(),' '      th: testHostHtml(),'
# SV3 左欄混進測試機(ebab8 22:1x 登記一台伺服器一個入口兩處叫)
k 'const H = S.hs, SV = (H.list || []).filter((h) => h.kind === '\''server'\''), T =' 'const H = S.hs, SV = (H.list || []), T ='
# SV4 開表不展開左欄(ebab8 22:1x 登記一台伺服器一個入口兩處叫)
k 'lm.host = false; fm.th = false; lSave();' 'lSave();'
# SV5 結果畫兩處(ebab8 22:1x 登記一台伺服器一個入口兩處叫)
k '${H.at !== '\''rail'\'' ? msg : '\'''\''}`);' '${msg}`);'
# SV6 對話框也畫左欄的表(ebab8 22:1x 登記一台伺服器一個入口兩處叫)
k 'const form = !hsHas('\''add'\'') ? '\'''\'' : H.f && H.at !== '\''rail'\'' ? hsFormHtml(H)' 'const form = !hsHas('\''add'\'') ? '\'''\'' : H.f ? hsFormHtml(H)'
# SV7 新鈕沒接(ebab8 22:1x 登記一台伺服器一個入口兩處叫)
k '    if (x.closest('\''[data-srvnew]'\'')) return srvOpen();' '    if (x.closest('\''[data-srvnew-x]'\'')) return srvOpen();'
# SV8 沒 act 也畫(ebab8 22:1x 登記一台伺服器一個入口兩處叫)
k '    if (!hsHas('\''add'\'')) return '\'''\''; // 沒有 managed_host_add 就整區不畫' '    if (false) return '\'''\''; // 沒有 managed_host_add 就整區不畫'
# AS1 拿掉 add_server 路線(6770f 030a5ffbf1 / 3e53b 12d499e9dc L1 L2 / ebab8 22:17)
k '    add_server: { to: ['\''[data-lrailgo="host"]'\'', '\''[data-srvnew="1"]'\''] },' '    add_server_x: { to: ['\''[data-lrailgo="host"]'\'', '\''[data-srvnew="1"]'\''] },'
# AS2 add_server 不開登記表(6770f 030a5ffbf1 / 3e53b 12d499e9dc L1 L2 / ebab8 22:17)
k '    if ((k === '\''add_server'\'' || k === '\''add_host'\'') && typeof srvOpen' '    if ((k === '\''add_host'\'') && typeof srvOpen'
# AS3 add_server 沒字(6770f 030a5ffbf1 / 3e53b 12d499e9dc L1 L2 / ebab8 22:17)
k 'add_host: '\''加一台主機'\'', add_server: '\''加一台主機'\'', open_host_seat' 'add_host: '\''加一台主機'\'', open_host_seat'
# RL1 from 段又寫死要(6770f 030a5ffbf1 / 3e53b 12d499e9dc L1 L2 / ebab8 22:17)
k '(?:,from="[0-9A-Fa-f:.]{2,45}")? ssh-ed25519' ',from="[0-9A-Fa-f:.]{2,45}" ssh-ed25519'
# RL2 沒 from 不說不限來源(6770f 030a5ffbf1 / 3e53b 12d499e9dc L1 L2 / ebab8 22:17)
k 'line: r.reach_line, open: !/,from="/.test(r.reach_line) }' 'line: r.reach_line, open: false }'
# RL3 欄位又叫出口 IP(6770f 030a5ffbf1 / 3e53b 12d499e9dc L1 L2 / ebab8 22:17)
k 'aria-label="這台的 tailnet 位址" autocomplete' 'aria-label="這台電腦的出口 IP" autocomplete'
# RL4 不說不用自己貼(6770f 030a5ffbf1 / 3e53b 12d499e9dc L1 L2 / ebab8 22:17)
k '。不用你自己貼到哪裡;「複製這一行」是給寫簽核單的 AI 夥伴用的</div>' '</div>'
# FM1 欄位沒標籤(ebab8 22:21 表單 / c2f0b dc6b0916e0 host_mode / 3e53b d1bc N1)
k '<span class="hsl">${lab}${opt ?' '<span class="hsl">${opt ?'
# FM2 tailnet 沒標選填(ebab8 22:21 表單 / c2f0b dc6b0916e0 host_mode / 3e53b d1bc N1)
k '${hsFl('\''這台的 tailnet 位址'\'', true,' '${hsFl('\''這台的 tailnet 位址'\'', false,'
# FM3 說明不放欄位下方(ebab8 22:21 表單 / c2f0b dc6b0916e0 host_mode / 3e53b d1bc N1)
k '${help ? `<small class="hsh">${help}</small>` : '\'''\''}</label>`;' '</label>`;'
# FM4 說明又併成一大塊(ebab8 22:21 表單 / c2f0b dc6b0916e0 host_mode / 3e53b d1bc N1)
k '<ul class="hsnote"><li>只登記給「檢查連線」用:AI 不能在它上面跑指令、不能交給夥伴</li><li>' '<div class="apn">只登記給「檢查連線」用:AI 不能在它上面跑指令、不能交給夥伴</li><li>'
# FM5 清單名稱跟位址黏一起(ebab8 22:21 表單 / c2f0b dc6b0916e0 host_mode / 3e53b d1bc N1)
k '<span class="hn"><b>${esc(h.name)}</b></span><span class="hv">${esc(hsLine(h))}</span>' '<span class="hn">${esc(h.name)}${esc(hsLine(h))}</span><span class="hv"></span>'
# HM1 不認 not_yet_windows(ebab8 22:21 表單 / c2f0b dc6b0916e0 host_mode / 3e53b d1bc N1)
k 'if (C && C.host_mode === '\''not_yet_windows'\'') return true;' 'if (C && C.host_mode === '\''x'\'') return true;'
# 彙總:不咬的把數(上面每把已印 KNIFE-MISS 與錨點)
if [ -n "$KNIFE_MISS" ]; then echo "knives-cleanlog7-fc7f9: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-cleanlog7-fc7f9: 全咬"
