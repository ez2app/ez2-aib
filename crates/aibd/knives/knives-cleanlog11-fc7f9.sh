#!/usr/bin/env bash
# aib-knives: os=unix
# fc7f9 清理卡「清理 | 記錄」分頁 + 四級分段 + 紅級另走(ebab8 11-28 15:01 / 15:43;DECISION-cleanup-catalog-ebab8-1128 r1 r3;6770f DESIGN-cleanlog;3e53b PRE-READ-cleanlog-patrol CL2 / CL5 / L1 / L4)
# 第 11 份(11-29 pv10 #904:一檔超過 crate knives 的時限,依序切開;刀的內容與順序不變)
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
# BRL2 Antigravity 對照漏(ebab8 11-29 04:42 品牌 Logo)
k 'agy: '\''agy'\'', antigravity: '\''agy'\'', gemini: '\''agy'\'' };' 'antigravity: '\''agy'\'', gemini: '\''agy'\'' };'
# BRL3 不用官方檔(ebab8 11-29 04:42 品牌 Logo)
k '    if (src) return `<img class="lgi lgi-${k}" src="${src}" alt="" draggable="false">`;' '    if (false) return `<img class="lgi lgi-${k}" src="${src}" alt="" draggable="false">`;'
# BRL4 Antigravity 沒接官方檔(ebab8 11-29 04:53)
k '    agy: '\''data:image/png;base64,' '    agz: '\''data:image/png;base64,'
# BRL5 查不到就當 Claude(ebab8 11-29 04:42 品牌 Logo)

# BRL6 頭像沒接標誌(ebab8 11-29 04:42 品牌 Logo)

# BRL7 新增夥伴分頁沒標誌(ebab8 11-29 04:42 品牌 Logo)
k '${typeof brandBox === '\''function'\'' ? brandBox(p.key) : '\'''\''}${esc(p.name)}</button>`' '${esc(p.name)}</button>`'
# BRL8 權限視窗席清單仍寫死(ebab8 11-29 04:42 品牌 Logo)
k '${typeof brandBox === '\''function'\'' ? brandBox(x.provider, '\''apmav'\'') :' '${false ? brandBox(x.provider, '\''apmav'\'') :'
# BRL9 兩家同一格(ebab8 11-29 04:42 品牌 Logo)
k '  const BRAND = { claude: '\''bc'\'', codex: '\''bx'\'', agy: '\''bg'\'', grok: '\''bk'\'', copilot: '\''bp'\'' };' '  const BRAND = { claude: '\''bc'\'', codex: '\''bx'\'', agy: '\''bg'\'', grok: '\''bk'\'', copilot: '\''bc'\'' };'
# BRL10 對照取到原型(3e53b a0939 N1)
k 'return Object.prototype.hasOwnProperty.call(PV_KEY, x) ? PV_KEY[x] : '\'''\''; }; // 3e53b' 'return PV_KEY[x] || '\'''\''; }; // 3e53b'
# BRL5 查不到就當 Claude(改到單一入口)
k '  function seatAvatar(s) { return brandAvatar(s && s.provider); }' '  function seatAvatar(s) { return brandAvatar((s && s.provider) || '\''claude'\''); }'
# BRL6 頭像沒接標誌
k 'aria-label="${esc(tip)}">${av.mark}${isLegacy(s) ?' 'aria-label="${esc(tip)}">${isLegacy(s) ?'
# BRL11 席位頭像繞過單一入口
k '    const av = seatAvatar(s), b = av.cls;' '    const av = brandAvatar(s.provider), b = av.cls;'
# BRL12 入口不給官方圖
k '  const brandAvatar = (p) => { const k = pvKey(p); return { key: k, cls: BRAND[k] || '\''bn'\'', mark: brandMark(k) }; };' '  const brandAvatar = (p) => { const k = pvKey(p); return { key: k, cls: BRAND[k] || '\''bn'\'', mark: brandMark('\'''\'') }; };'
# DD1 選單關著也列清單(ebab8 11-29 04:47 品牌分頁重做)
k 'const open = S.dd === key && !dis, cur' 'const open = !dis, cur'
# DD2 選中那項沒標(ebab8 11-29 04:47 品牌分頁重做)
k 'class="ddo${o.sel ? '\'' on'\'' : '\'''\''}" aria-selected="${!!o.sel}"' 'class="ddo" aria-selected="false"'
# DD3 灰的那項也能選(ebab8 11-29 04:47 品牌分頁重做)
k '    const o = x.closest('\''[data-ddpick]'\''); if (o) { if (!o.disabled) {' '    const o = x.closest('\''[data-ddpick]'\''); if (o) { if (true) {'
# DD4 點別處不收(ebab8 11-29 04:47 品牌分頁重做)
k '    if (S.dd && !x.closest('\''.dd'\'')) { S.dd = null; render(); }' '    if (false) { S.dd = null; render(); }'
# DD5 選了沒交給 ddPick(ebab8 11-29 04:47 品牌分頁重做)
k 'S.dd = null; ddPick(k, o.dataset.ddv); render(); ddFocus(k, false);' 'S.dd = null; render(); ddFocus(k, false);'
# DD6 選單裡上下鍵不動(ebab8 11-29 04:47 品牌分頁重做)
k '(i + (e.key === '\''ArrowDown'\'' ? 1 : -1) + n) % n;' 'i;'
# HL1 說明沒收(照畫在分頁裡)(ebab8 11-29 04:47 品牌分頁重做)
k 'if (Array.isArray(apHelpSink)) { apHelpSink.push(h); return '\'''\''; } return h;' 'return h;'
# HL2 說明預設展開(ebab8 11-29 04:47 品牌分頁重做)
k '${S.apHelp ? `<div class="aphx">${apH.join('\'''\'')}</div>` : '\'''\''}</div>`;' '${`<div class="aphx">${apH.join('\'''\'')}</div>`}</div>`;'
# HL3 席位面板也被收走(ebab8 11-29 04:47 品牌分頁重做)
k '} finally { apH = apHelpSink || []; apHelpSink = null; }' '} finally { apH = apHelpSink || []; }'
# SG1 拖曳不看右鍵(ebab8 11-29 04:47 品牌分頁重做)
k 'if (!g || (e.pointerType === '\''mouse'\'' && e.button !== 0)) return;' 'if (!g) return;'
# SG2 把手沒擋觸控捲動(ebab8 11-29 04:47 品牌分頁重做)
kc '.sorow .sogrip{touch-action:none;' '.sorow .sogrip{'
# SG3 把手上下鍵方向反了(ebab8 11-29 04:47 品牌分頁重做)
k 'if (soPut(A, id, i + (e.key === '\''ArrowDown'\'' ? 1 : -1))) { render(); soGripFocus(A, id); }' 'if (soPut(A, id, i + (e.key === '\''ArrowDown'\'' ? -1 : 1))) { render(); soGripFocus(A, id); }'
# RS1 網址主機不比對(Andy 11-29 04:58 重設券鈕)
k '    if (!e || e[0] !== RESET_HOST[k] || !/^[a-z0-9.-]+$/.test(e[0])' '    if (!e || !/^[a-z0-9.-]+$/.test(e[0])'
# RS2 路徑可帶查詢字串(Andy 11-29 04:58 重設券鈕)
k '|| !/^\/[a-z0-9/_-]*$/.test(e[1])) return '\'''\'';' '|| !/^\/[a-z0-9/_?=-]*$/.test(e[1])) return '\'''\'';'
# RS3 新分頁沒擋 opener(Andy 11-29 04:58 重設券鈕)
k 'target="_blank" rel="noopener noreferrer">到 ${esc(name)} 官方頁' 'target="_blank">到 ${esc(name)} 官方頁'
# RS5 品牌分頁沒接鈕(Andy 11-29 04:58 重設券鈕)
k '+ apQuota(p) + (typeof resetRow === '\''function'\'' && typeof pvKey === '\''function'\'' ? resetRow(pvKey(p.id), p.name) : '\'''\'');' '+ apQuota(p);'
# AG2 燈只靠顏色(字形一樣)(Andy 11-29 05:04 AI 登入宮格)
k 'full: ['\''已達上限'\'', '\''!'\''], relog: ['\''要重登'\'', '\''↻'\''],' 'full: ['\''已達上限'\'', '\''●'\''], relog: ['\''要重登'\'', '\''●'\''],'
# AG3 詳情畫在格子裡(不在宮格下方)(Andy 11-29 05:04 AI 登入宮格)
k '${pg.items.join('\'''\'')}</div>${grid ? acgDetail : '\'''\''}${pg.nav}' '${pg.items.join('\'''\'')}${grid ? acgDetail : '\'''\''}</div>${pg.nav}'
# AG4 同時展開多家(Andy 11-29 05:04 AI 登入宮格)
k 'S.acuGrid = S.acuGrid === k ? null : k; render();' 'S.acuGrid = k; render();'
# AG5 長提示跑回格子(Andy 11-29 05:04 AI 登入宮格)
k '<span class="acgi">${typeof brandBox === '\''function'\'' ? brandBox(k) : '\'''\''}<span class="acgd' '${note}<span class="acgi">${typeof brandBox === '\''function'\'' ? brandBox(k) : '\'''\''}<span class="acgd'
# AG6 名字沒截斷會撐格(Andy 11-29 05:04 AI 登入宮格)
kc '.acgn{max-width:100%;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;' '.acgn{'
# AG7 宮格瀏覽器回原生 select(Andy 11-29 05:04 AI 登入宮格)
k '${typeof ddHtml === '\''function'\'' ? `<span class="acgbl">重綁用</span>${ddHtml(' '${false ? `<span class="acgbl">重綁用</span>${ddHtml('
# AG8 宮格第三家又叫 Gemini(Andy 11-29 05:04 AI 登入宮格)
k '['\''gemini'\'', '\''Antigravity'\'']' '['\''gemini'\'', '\''Gemini'\'']'
# 彙總:不咬的把數(上面每把已印 KNIFE-MISS 與錨點)
if [ -n "$KNIFE_MISS" ]; then echo "knives-cleanlog11-fc7f9: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-cleanlog11-fc7f9: 全咬"
