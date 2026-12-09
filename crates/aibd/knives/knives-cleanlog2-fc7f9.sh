#!/usr/bin/env bash
# aib-knives: os=unix
# fc7f9 清理卡「清理 | 記錄」分頁 + 四級分段 + 紅級另走(ebab8 11-28 15:01 / 15:43;DECISION-cleanup-catalog-ebab8-1128 r1 r3;6770f DESIGN-cleanlog;3e53b PRE-READ-cleanlog-patrol CL2 / CL5 / L1 / L4)
# 第 2 份(11-29 pv10 #904:一檔超過 crate knives 的時限,依序切開;刀的內容與順序不變)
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
# CLR9 沒說打字在原生窗
k '親手打「紅色刪除」,再按指紋才會搬'\'')}</div>`;' ''\'')}</div>`;'
# CLP21 已不在垃圾桶算成已空出
k 'else if (st === '\''left'\'') o.left += v; }' 'else if (st === '\''left'\'') o.freed += v; }'
# CLP22 太大只讀一部分沒說
k 'if (L.cut) h +=' 'if (false) h +='
# CLP23 刪了會怎樣不翻封閉碼
k 'after: x.if_deleted ? CL_IFDEL[x.if_deleted] || CL_IFDEL.unknown : String(x.after || '\'''\'')' 'after: String(x.if_deleted || x.after || '\'''\'')'
# CLP24 只列的大小用了已清的量
k ': b.estimated) || 0); };' ': 0) || 0); };'
# CLP25 列沒有名字就空白
k 'const nmx = clNm(it) || id;' 'const nmx = String(it.name || '\'''\'') || id;'
# CLR10 紅級一批超過 5 項
k 'const clRedBatch = (O) => clRedPicked(O).slice(0, CL_RED_MAX);' 'const clRedBatch = (O) => clRedPicked(O);'
# CLR11 風險頁沒帶 aibd 的建議先做
k ', advice: String(x.advice || '\'''\'') }));' ' }));'
# CLR12 too_many_red 不翻字
k 'too_many_red: '\''紅色刪除一次最多 5 項，請分批送'\'', ' ''
# CLR13 沒說還有幾項要下一批
k '+ (left ? `；還有 ${left} 項個人資料勾著，再按「紅色刪除」送下一批` : '\'''\'');' '+ '\'''\'';'
# CLR14 風險頁列的不是這批
k 'L = all.slice(0, CL_RED_MAX), tot =' 'L = all, tot ='
# ADB1 沒設預設時沒有預設列
k 'const pad = L.some((m) => m.dflt) ? '\'''\'' :' 'const pad = true ? '\'''\'' :'
# ADB1b 預設列沒選中
k '${cur !== null && !cur ? '\''selected'\'' : '\'''\''}>${esc(pre + '\''它自己的預設模型'\'')}' '${'\'''\''}>${esc(pre + '\''它自己的預設模型'\'')}'
# ADB1c 每列都掛別名說明
k ': String(m.label || m.id).replace(/\([^()]*內建別名[^()]*\)$/, '\'''\'').slice(0, 80))' ': String(m.label || m.id).slice(0, 80))'
# ADB2 加購用量不翻
k 'seven_day_overage_included: '\''七天 · 加購用量'\'', ' ''
# ADB2b 長名字不截
k 'return t.length > 16 ? t.slice(0, 16) + '\''…'\'' : t; };' 'return t; };'
# ADB2c 名字欄壓到進度條
kc '.qws .qw>span{min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}' '.qws .qw>span{}'
# CLW1 why 碼沒翻寫原碼
k 'const clWhy = (w) => (w ? CLEAN_WHY[w] || '\''其他'\'' : '\'''\'');' 'const clWhy = (w) => (w ? CLEAN_WHY[w] || w : '\'''\'');'
# CLW2 綠收據樹不翻
k 'green_done: '\''收據綠、跑完的樹'\'', ' ''
# CLW3 記錄的 why 不走翻字
k 'const why = i && i.why ? esc(clWhy(i.why)) + '\'' · '\'' : '\'''\'';' 'const why = i && i.why ? esc(String(i.why)) + '\'' · '\'' : '\'''\'';'
# CLN1 垃圾桶 / 已空出的量取成估計值
k 's === '\''freed'\'' ? b.freed || b.trashed : s === '\''trash'\'' || s === '\''left'\'' ? b.trashed : b.estimated' 's === '\''freed'\'' ? b.estimated : s === '\''trash'\'' || s === '\''left'\'' ? b.estimated : b.estimated'
# LNX1 Linux 寫成 Finder
k '/^linux/.test(clOs()) ? '\''檔案管理員'\'' : '\''Finder'\''' 'false ? '\''檔案管理員'\'' : '\''Finder'\'''
# SPN1 Grok 印原碼
k 'const SP_NAME = { claude: '\''Claude'\'', codex: '\''Codex'\'', grok: '\''Grok'\'', copilot: '\''Copilot'\'', agy: '\''Antigravity'\'' };' 'const SP_NAME = { claude: '\''Claude'\'', codex: '\''Codex'\'', copilot: '\''Copilot'\'', agy: '\''Antigravity'\'' };'
# HST1 溫度點不跟等級
k '<span class="hd ${dot}"${lvl ? ` title="溫度${esc(lvW)}"` : '\'''\''}></span><span class="hn">溫度</span>' '<span class="hd"${lvl ? ` title="溫度${esc(lvW)}"` : '\'''\''}></span><span class="hn">溫度</span>'
# HST2 crit 不是紅
k '/^crit|critical|nogo|red/i.test(lvl) ? '\''hr'\''' '/critical|nogo|red/i.test(lvl) ? '\''hr'\'''
# HST3 等級寫原字
k 'const lvW = { ok: '\''正常'\'', warn: '\''偏熱'\'', hot: '\''熱'\'', crit: '\''過熱'\'', unknown: '\''讀不到'\'' }[lvl.toLowerCase()] || lvl;' 'const lvW = lvl;'
# CPN1 不是原生也當能用
k 'return !!f && f.kind === '\''native'\'';' 'return !!f;'
# CPN3 npm 版不寫 aibd 給的原因
k '${esc(f.why || SP_NPM_WHY(spName(f.name)))}' '${esc(SP_NPM_WHY(spName(f.name)))}'
# AGY1 登入卡沒有 Antigravity 名
k 'const RELOG_NAME = { claude: '\''Claude'\'', codex: '\''Codex'\'', grok: '\''Grok'\'', copilot: '\''Copilot'\'', agy: '\''Antigravity'\'' };' 'const RELOG_NAME = { claude: '\''Claude'\'', codex: '\''Codex'\'', grok: '\''Grok'\'', copilot: '\''Copilot'\'' };'
# CLW4 閒置 / 紅收據 48 小時碼沒翻
k ', idle_2h: '\''閒置超過 2 小時'\'', red_48h: '\''紅收據留滿 48 小時'\'' };' ' };'
# AGY2 Antigravity 沒寫是 Google 的
k 'grok: '\''xAI'\'', agy: '\''Google'\'' };' 'grok: '\''xAI'\'' };'
# LOD1 量測中寫成別的
k 'let v = '\''量測中'\'', tt = '\'''\'';' 'let v = '\'''\'', tt = '\'''\'';'
# LOD2 程式名不跳脫
k '<span class="hn">CPU 負載</span><span class="hv">${esc(v)}</span>' '<span class="hn">CPU 負載</span><span class="hv">${v}</span>'
# LOD3 字串 host 會拋錯(f163c r6 N1)
k 'if (H && typeof H === '\''object'\'' && '\''load'\'' in H) {' 'if (H && '\''load'\'' in H) {'
# LOD3b 舊 aibd 也出列
k 'if (H && typeof H === '\''object'\'' && '\''load'\'' in H) {' 'if (H && typeof H === '\''object'\'') {'
# 彙總:不咬的把數(上面每把已印 KNIFE-MISS 與錨點)
if [ -n "$KNIFE_MISS" ]; then echo "knives-cleanlog2-fc7f9: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-cleanlog2-fc7f9: 全咬"
