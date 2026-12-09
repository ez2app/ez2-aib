#!/usr/bin/env bash
# aib-knives: os=unix
# fc7f9 清理卡「清理 | 記錄」分頁 + 四級分段 + 紅級另走(ebab8 11-28 15:01 / 15:43;DECISION-cleanup-catalog-ebab8-1128 r1 r3;6770f DESIGN-cleanlog;3e53b PRE-READ-cleanlog-patrol CL2 / CL5 / L1 / L4)
# 第 12 份(11-29 pv10 #904:一檔超過 crate knives 的時限,依序切開;刀的內容與順序不變)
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
# AG9 瀏覽器鍵沒擋怪字(Andy 11-29 05:04 AI 登入宮格)
k 'if (!['\''claude'\'', '\''codex'\'', '\''gemini'\'', '\''copilot'\'', '\''grok'\''].includes(pv)) return; S.rlBrowser[pv] = String(v);' 'S.rlBrowser[pv] = String(v);'
# OW1 表內字詞沒查(08de5 IFACE-open-refused-why 11-29)
k 'if (r && Object.prototype.hasOwnProperty.call(OPEN_WHY, r)) return OPEN_WHY[r];' 'if (false) return OPEN_WHY[r];'
# OW2 表外字詞不寫字詞(08de5 IFACE-open-refused-why 11-29)
k '/^[a-z0-9_]{1,48}$/.test(r) ? '\''開不起來('\'' + r + '\'')'\'' : '\''開不起來'\''' 'false ? '\''開不起來('\'' + r + '\'')'\'' : '\''開不起來'\'''
# OW3 表外字詞不擋怪字(08de5 IFACE-open-refused-why 11-29)
k '/^[a-z0-9_]{1,48}$/.test(r) ? '\''開不起來('\'' + r + '\'')'\''' '/./.test(r) ? '\''開不起來('\'' + r + '\'')'\'''
# OW4 原型鍵當表內(08de5 IFACE-open-refused-why 11-29)
k 'if (r && Object.prototype.hasOwnProperty.call(OPEN_WHY, r)) return OPEN_WHY[r];' 'if (r && OPEN_WHY[r]) return OPEN_WHY[r];'
# OW5 重開表外不走 openWhy(08de5 IFACE-open-refused-why 11-29)
k 'RESTART_WHY[r] : r ? openWhy(r) : '\''接回條件不合'\''; }' 'RESTART_WHY[r] : r ? r : '\''接回條件不合'\''; }'
# OW6 開席沒讀 session_error(08de5 IFACE-open-refused-why 11-29)
k 'note += '\'';席建好了但程式沒開起來:'\'' + openWhy(r.session_error.why, r.session_error.message);' 'note += '\'''\'';'
# OW7 搭檔沒讀 session_error(08de5 IFACE-open-refused-why 11-29)
k 'g.ok = !(r.session_error && typeof r.session_error === '\''object'\'');' 'g.ok = true;'
# OW8 換舊筆鍵丟掉(08de5 IFACE-open-refused-why 11-29)
k 'replaces: typeof w.replaces === '\''string'\'' && w.replaces ? w.replaces : null,' 'replaces: null,'
# OW9 換舊筆鍵不驗型別(08de5 IFACE-open-refused-why 11-29)
k 'replaces: typeof w.replaces === '\''string'\'' && w.replaces ? w.replaces : null,' 'replaces: w.replaces || null,'
# OW10 版本表少一家(08de5 IFACE-open-refused-why 11-29)
k 'agy_version: '\''這台登記的 Antigravity 不是 AIB 驗過的版本;'\'' + SP_FIX, ' ''
# RS6 Codex 重設網址主機不比(ebab8 05:14 Andy 四網址正確)
k 'codex: '\''chatgpt.com'\'', copilot:' 'codex: '\''openai.com'\'', copilot:'
# OW11 無簽章列不醒目(ebab8 05:17)
kc '.spnosig{color:var(--gold);font-weight:700;font-size:inherit}' '.spnosig{}'
# OW12 確認框沒寫無簽章(3e53b 05:2x N1)
k '.filter((w) => !w.signer).map((w) =>' '.filter((w) => false).map((w) =>'
# OW13 已停的席不顯示上次被擋原因(08de5 feda50dc4a)
k '${seatModeTag(s.mode)}${rw}${repoTag(s)}' '${seatModeTag(s.mode)}${repoTag(s)}'
# OW14 在跑的席也顯示上次被擋
k 'const rw = !(se && se.state === '\''running'\'') && typeof s.start_refused_why' 'const rw = true && typeof s.start_refused_why'
# PRC1 種類不擋怪字(08de5 d632e01c3d 重設券 11-29)
k '/^[A-Za-z0-9_]{1,32}$/.test(x.kind) && Number.isInteger(x.count)' 'true && Number.isInteger(x.count)'
# PRC2 張數不設上限(08de5 d632e01c3d 重設券 11-29)
k 'x.count > 0 && x.count <= 50).slice(0, 50);' 'x.count > 0).slice(0, 50);'
# PRC3 名稱沒 esc(08de5 d632e01c3d 重設券 11-29)
k '<span class="aprci">${esc(nm)} × ${x.count}' '<span class="aprci">${nm} × ${x.count}'
# PRC4 沒 available 不加總(08de5 d632e01c3d 重設券 11-29)
k 'R.available : Math.min(50, L.reduce((a, x) => a + x.count, 0));' 'R.available : 0;'
# PRC5 原型鏈上的 codex 也算(08de5 d632e01c3d 重設券 11-29)
k 'Object.prototype.hasOwnProperty.call(P, '\''codex'\'') ? P.codex : null' 'P.codex'
# PRC6 券沒接進重設列(08de5 d632e01c3d 重設券 11-29)
k 'return (typeof resetCredits === '\''function'\'' ? resetCredits(k) : '\'''\'') + (h ?' 'return '\'''\'' + (h ?'
# PMS1 抬頭不加實際模型(08de5 f581e82143 model_seen 11-29)
k 's.model].filter(Boolean).join('\'' '\''), modelSeen(s)].filter(Boolean)' 's.model].filter(Boolean).join('\'' '\''), '\'''\''].filter(Boolean)'
# PMS2 實際模型不驗形狀(08de5 f581e82143 model_seen 11-29)
k '/^[A-Za-z0-9 ._()/-]{1,64}$/.test(s.model_seen) && s.model_seen !== s.model' 'true && s.model_seen !== s.model'
# PMS3 相同時寫兩次(08de5 f581e82143 model_seen 11-29)
k '&& s.model_seen !== s.model ? s.model_seen : '\'''\'');' '? s.model_seen : '\'''\'');'
# OW15 grok_compat_env 沒白話(08de5 0c7fa17e89)
k "    grok_compat_env: 'Grok 席要關掉別家設定的開關沒設齊(AIB 的問題),請聯絡我們', // 08de5 0c7fa17e89" ''
# COL1 左欄抬頭還是「左欄」(Andy 11-29 05:39 / 05:41)
k '<div class="box lcolhd"><b>${esc(uiW('\''col_l'\''))}</b>' '<div class="box lcolhd"><b>左欄</b>'
# COL2 繁中左欄抬頭字錯(Andy 11-29 05:39 / 05:41)
k 'col_l: '\''功能'\'', func: '\''模組'\'',' 'col_l: '\''左欄'\'', func: '\''模組'\'','
# COL3 那一塊沒改模組(Andy 11-29 05:39 / 05:41)
k 'col_l: '\''功能'\'', func: '\''模組'\'',' 'col_l: '\''功能'\'', func: '\''功能'\'','
# COL4 英文模組字缺(Andy 11-29 05:39 / 05:41)
k 'col_l: '\''Features'\'', func: '\''Modules'\'',' 'col_l: '\''Features'\'', func: '\''Features'\'','
# OW16 agy 外掛名字沒列(08de5 8dd67724f9 11-29)
k 'if (r === '\''agy_plugins'\'') { const N = agyPlugNames(msg); if (N.length)' 'if (r === '\''agy_plugins'\'') { const N = []; if (N.length)'
# OW17 外掛名字不驗白名單(08de5 8dd67724f9 11-29)
k '.filter((n) => /^[A-Za-z0-9._-]{1,64}$/.test(n)).slice(0, 8)' '.slice(0, 8)'
# OW18 外掛名字不限 8 個(08de5 8dd67724f9 11-29)
k '.test(n)).slice(0, 8) : []; }' '.test(n)) : []; }'
# OW19 開席沒把 message 帶進去(08de5 8dd67724f9 11-29)
k '程式沒開起來:'\'' + openWhy(r.session_error.why, r.session_error.message);' '程式沒開起來:'\'' + openWhy(r.session_error.why);'
# 彙總:不咬的把數(上面每把已印 KNIFE-MISS 與錨點)
if [ -n "$KNIFE_MISS" ]; then echo "knives-cleanlog12-fc7f9: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-cleanlog12-fc7f9: 全咬"
