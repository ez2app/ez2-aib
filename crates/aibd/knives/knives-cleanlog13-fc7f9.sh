#!/usr/bin/env bash
# aib-knives: os=unix
# fc7f9 清理卡「清理 | 記錄」分頁 + 四級分段 + 紅級另走(ebab8 11-28 15:01 / 15:43;DECISION-cleanup-catalog-ebab8-1128 r1 r3;6770f DESIGN-cleanlog;3e53b PRE-READ-cleanlog-patrol CL2 / CL5 / L1 / L4)
# 第 13 份(11-29 pv10 #904:一檔超過 crate knives 的時限,依序切開;刀的內容與順序不變)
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
# BN1 頂列鈕還叫多席工作台(Andy 05:42 / 05:44)
k ''\''zh-TW'\'': { brand: '\''AIB 多 AI 工作區'\'',' ''\''zh-TW'\'': { brand: '\''多席工作台'\'','
# BN2 英文名沒改(Andy 05:44 全改)
k 'en: { brand: '\''AIB Multi-AI Workspace'\'',' 'en: { brand: '\''Multi-Seat'\'','
# BN3 分頁標題沒改(Andy 05:44 全改)
ki '<title>AIB 多 AI 工作區</title>' '<title>多席工作台</title>'
# LGA1 分頁鈕沒垂直置中(Andy 11-29 05:52 logo 跑位)
kc '.adlg .aptabs button{display:inline-flex;align-items:center;justify-content:center;gap:6px;line-height:1.2}' '.adlg .aptabs button{line-height:1.2}'
# LGA2 方框又只換右框(Andy 11-29 05:52 logo 跑位)
kc '.aptabs .lg.sm,.seg .lg{width:20px;height:20px;margin:0;padding:0;vertical-align:middle;border:1px solid rgba(255,255,255,.18);flex:none}' '.aptabs .lg.sm,.seg .lg{flex:none}'
# LGA3 ⊘ 帶空白跑位(Andy 11-29 05:52 logo 跑位)
kc '.adlg .aptabs button.off::before{content:"⊘";font-size:.9em;line-height:1;flex:none}' '.adlg .aptabs button.off::before{flex:none}'
# RND1 頭像又變方底圓角(Andy 11-29 05:54 / 05:56)
kc 'border-color:rgba(255,255,255,.18);border-radius:50%;aspect-ratio:1 / 1;box-sizing:border-box}' 'border-color:rgba(255,255,255,.18);border-radius:6px;aspect-ratio:1 / 1;box-sizing:border-box}'
# RND2 新增夥伴列頭像方角(Andy 11-29 05:54 / 05:56)
kc '.apmav.lg{width:26px;height:26px;border-radius:50%;' '.apmav.lg{width:26px;height:26px;border-radius:8px;'
# WS1 打開工作台(Andy 11-29 05:54 / 05:56)
k 'progStart('\''打開工作區'\'', LOAD,' 'progStart('\''打開工作台'\'', LOAD,'
# WS2 配對好了正在打開工作台(Andy 11-29 05:54 / 05:56)
k '<span>配對好了,正在打開工作區…</span>' '<span>配對好了,正在打開工作台…</span>'
# MV1 下拉沒帶實際 id(08de5 0d2bf29e8a seen_id 11-29)
k '+ (typeof m.seen_id === '\''string'\'' && m.seen_id !== m.id' '+ (false && m.seen_id !== m.id'
# MV2 實際 id 不驗形狀(08de5 0d2bf29e8a seen_id 11-29)
k '&& /^[A-Za-z0-9 ._()/-]{1,64}$/.test(m.seen_id) ? '\'' · '\'' + m.seen_id : '\'''\''),' '? '\'' · '\'' + m.seen_id : '\'''\''),'
# MV3 相同 id 也寫兩次(08de5 0d2bf29e8a seen_id 11-29)
k 'typeof m.seen_id === '\''string'\'' && m.seen_id !== m.id && /^' 'typeof m.seen_id === '\''string'\'' && /^'
# MV4 seen 列用了 aibd 的 label(08de5 0d2bf29e8a seen_id 11-29)
k '|| (m.source === '\''seen'\'' ? m.id : String(m.label' '|| (false ? m.id : String(m.label'
# MV5 seen 列沒標用過(ebab8 06:00)
k 'used: m.used === true || m.source === '\''seen'\'', unavailable: m.unavailable === true }))' 'used: m.used === true, unavailable: m.unavailable === true }))'
# TQ1 額度用完仍寫回合出錯(ebab8 11-29 06:06 供應商額度)
k 'const tw = j.is_error ? turnWhy(j.why, bn) : '\'''\'';' 'const tw = '\'''\'';'
# TQ2 表外字詞當表內(ebab8 11-29 06:06 供應商額度)
k 'typeof w === '\''string'\'' && Object.prototype.hasOwnProperty.call(TURN_WHY, w) ? TURN_WHY[w](nm) : '\'''\'';' 'typeof w === '\''string'\'' && TURN_WHY[w] ? String(TURN_WHY[w](nm)) : '\'''\'';'
# TQ3 原始行沒收進細節(ebab8 11-29 06:06 供應商額度)
k 'if (tw && errAt.length) {' 'if (false) {'
# TQ4 沒附官方頁鈕(ebab8 11-29 06:06 供應商額度)
k '${tw && j.why === '\''provider_quota'\'' && typeof resetRow === '\''function'\'' ? resetRow(bk, bn) : '\'''\''}' '${'\'''\''}'
# TQ5 上一回合的 stderr 混進來(ebab8 11-29 06:06)
k '        errAt = [];' '        ;'
# TQ6 被砍回合的 stderr 併進下一回合(3e53b N2;001c4 12-15 重錨:0661332a65 在同一處加了 lastTx = null,只拿掉 errAt 那一段)
k '{ errAt = []; lastTx = null; const mw = ' '{ lastTx = null; const mw = '
# BNM1 抬頭又寫 Agy(f163c N / ebab8 11-29 06:11)
k 'agy: '\''Antigravity'\'', grok: '\''Grok'\'', copilot: '\''Copilot'\'' }; // f163c N' 'agy: '\''Agy'\'', grok: '\''Grok'\'', copilot: '\''Copilot'\'' }; // f163c N'
# BNM2 原型鍵當品牌名(f163c N / ebab8 11-29 06:11)
k 'return Object.prototype.hasOwnProperty.call(BRAND_NAME, k) ? BRAND_NAME[k] :' 'return BRAND_NAME[k] ? BRAND_NAME[k] :'
# LGB1 圖又用 % 高度撐(codex 28×36)(Andy 11-29 06:12 / ebab8 MEASURE-logo-n61b)
kc '.lg .lgi-codex{padding:0}' '.lg .lgi-codex{width:128%;height:128%;max-width:none}'
# LGB2 圖不絕對置中(Andy 11-29 06:12 / ebab8 MEASURE-logo-n61b)
kc '.lg .lgi{position:absolute;inset:0;width:100%;height:100%;' '.lg .lgi{width:64%;height:64%;'
# LGB3 頭像外環跟著內容變高(Andy 11-29 06:12 / ebab8 MEASURE-logo-n61b)
kc '.pp .ppi:not(.hov):not(:focus-within){width:30px;height:30px;box-sizing:border-box;overflow:hidden}' '.pp .ppi:not(.hov):not(:focus-within){}'  # aeb5c 12-09:hover 改成 .hov(席位圈不再一直彈)
# LGB4 外環裡又一圈內框(Andy 11-29 06:12 / ebab8 MEASURE-logo-n61b)
kc '.pp .ppi .lg.bn{border-color:transparent}' '.pp .ppi .lg.bn{}'
# LGB5 小號 codex 又放大(Andy 11-29 06:12 / ebab8 MEASURE-logo-n61b)
kc '.lg.sm .lgi-codex{padding:0}' '.lg.sm .lgi-codex{width:150%;height:150%}'
# Andy 11-29 06:53:全收 / 全開 / 回預設 四語,六顆鈕讀字典
# FB1 繁中「全收」字錯
k 'fold_all: '\''全收'\'', open_all: '\''全開'\'', reset_lay: '\''回預設'\'',' 'fold_all: '\''收'\'', open_all: '\''全開'\'', reset_lay: '\''回預設'\'','
# FB2 英文三顆鈕沒譯
k 'fold_all: '\''Collapse all'\'', open_all: '\''Expand all'\'', reset_lay: '\''Reset'\'',' 'fold_all: '\''全收'\'', open_all: '\''Expand all'\'', reset_lay: '\''Reset'\'','
# FB3 韓文少了滑過提示
k 'reset_lay_t: '\''기본 순서와 펼침 상태로 되돌리기'\'',' 'reset_lay_t: '\'''\'','
# FB4 左欄的全收鈕寫死中文
k 'data-lfoldall="1" title="${esc(uiW('\''fold_all_t'\''))}">${esc(uiW('\''fold_all'\''))}</button>' 'data-lfoldall="1" title="全部收合">全收</button>'
# FB5 事件欄的回預設鈕寫死中文
k 'data-evreset="1" title="'\'' + esc(uiW('\''reset_lay_t'\'')) + '\''">'\'' + esc(uiW('\''reset_lay'\'')) + '\''</button>'\''' 'data-evreset="1" title="恢復預設順序與展開狀態">回預設</button>'\'''
# pushcard-r2 重做(ebab8 11-29 06:54 精簡版;08de5 win4 窗的順序):指紋卡跟系統窗同順序、名字截 8
# PGWO1 新增模板卡的名字沒截
k '['\''權限模板'\'', fpCut(b.name, FP_NAME_SHOWN)], ['\''開的項目'\'', ptWords(b.items) || '\''什麼都不開'\'', true]]],' '['\''權限模板'\'', b.name], ['\''開的項目'\'', ptWords(b.items) || '\''什麼都不開'\'', true]]],'
# PGWO2 改模板卡標題又放名字
k 'return ['\''改權限模板'\'', [['\''底'\''' 'return ['\''改權限模板「'\'' + b.name + '\''」'\'', [['\''底'\'''
# PGWO3 套用卡的模板名沒截
k '['\''模板'\'', o ? fpCut(o.name, FP_NAME_SHOWN) : b.tpl_uid]' '['\''模板'\'', o ? o.name : b.tpl_uid]'
# 彙總:不咬的把數(上面每把已印 KNIFE-MISS 與錨點)
if [ -n "$KNIFE_MISS" ]; then echo "knives-cleanlog13-fc7f9: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-cleanlog13-fc7f9: 全咬"
