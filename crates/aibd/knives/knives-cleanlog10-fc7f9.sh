#!/usr/bin/env bash
# aib-knives: os=unix
# fc7f9 清理卡「清理 | 記錄」分頁 + 四級分段 + 紅級另走(ebab8 11-28 15:01 / 15:43;DECISION-cleanup-catalog-ebab8-1128 r1 r3;6770f DESIGN-cleanlog;3e53b PRE-READ-cleanlog-patrol CL2 / CL5 / L1 / L4)
# 第 10 份(11-29 pv10 #904:一檔超過 crate knives 的時限,依序切開;刀的內容與順序不變)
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
# GP25 別張的結果也套(c2f0b picks5 回傳形狀)
k 'const key = body.kind + '\''/'\'' + body.id, c = r.item === key ? gpFind(key) : null;' 'const key = body.kind + '\''/'\'' + body.id, c = gpFind(key);'
# GP26 分類結果不套(c2f0b picks5 回傳形狀)
k 'c.my_tags = r.my_tags.filter((t) => typeof t === '\''string'\''); return true; }' 'return false; }'
# GP27 評分結果不套(c2f0b picks5 回傳形狀)
k 'c.my_rating = r.my_rating && typeof r.my_rating === '\''object'\'' ? r.my_rating : null; return true; }' 'return false; }'
# DRP1 回應不讀 dry_run(08de5 預覽試跑頁面)
k 'if (j && typeof j === '\''object'\'' && !Array.isArray(j) && typeof dryNote === '\''function'\'') dryNote(j);' 'if (false) dryNote(j);'
# DRP2 沒帶欄位就關色帶(08de5 預覽試跑頁面)
k '    if (S.dryRun === true && !S.dryAsk) { S.dryAsk = setTimeout(() => { S.dryAsk = null; dryCheck(); }, 3000); }' '    if (S.dryRun === true) { S.dryRun = false; }'
# DRP3 明說 false 不關(08de5 預覽試跑頁面)
k '    if (j.dry_run === false) { const was = S.dryRun === true; S.dryRun = false;' '    if (j.dry_run === false) { const was = S.dryRun === true;'
# DRP4 band 不濾隱形字(08de5 預覽試跑頁面)
k 'typeof j.band === '\''string'\'' && j.band.length <= 80 && !/[\p{Cc}\p{Cf}]/u.test(j.band)' 'typeof j.band === '\''string'\'''
# DRP5 沒 act 也問(08de5 預覽試跑頁面)
k 'async function dryCheck() { if (hasAct('\''dryrun_state'\'') !== true) return;' 'async function dryCheck() {'
# DRP6 開頁不問(08de5 預覽試跑頁面)
k 'if (typeof dryCheck === '\''function'\'' && inPreview()) dryCheck(); if (typeof ppFirst' 'if (typeof ppFirst'
# DRP7 試跑也輪詢(08de5 預覽試跑頁面)
k '    if (first.dry_run === true) {' '    if (false) {'
# DRP8 試跑結果卡不帶 would(08de5 預覽試跑頁面)
k '      fpcDone(card, true, '\'''\'', out.would && typeof out.would === '\''object'\'' ? out.would : {}); return out;' '      fpcDone(card, true, '\'''\''); return out;'
# DRP9 不支援的也送(08de5 預覽試跑頁面)
k '    if (S.dryRun === true && !DRY_ACTS.includes(type)) throw' '    if (false && S.dryRun === true && !DRY_ACTS.includes(type)) throw'
# DRP10 等到一半切試跑寫已執行(08de5 預覽試跑頁面)
k 'fpcDone(card, true, '\'''\'', dr ? (out.would && typeof out.would === '\''object'\'' ? out.would : {}) : null); return out; }' 'fpcDone(card, true, '\'''\'', null); return out; }'
# DRP11 試跑卡 4 秒就收(08de5 預覽試跑頁面)
k 'if (!(ok && o.would)) FPC.hide = setTimeout(' 'FPC.hide = setTimeout('
# DRP12 would 路徑不跳脫(08de5 預覽試跑頁面)
k 'return `<li>${esc(nm + ex)}</li>`; }).join('\'''\'');' 'return `<li>${nm + ex}</li>`; }).join('\'''\'');'
# DRP13 理由碼原樣顯示(08de5 預覽試跑頁面)
k 'ex = typeof rc === '\''string'\'' && /^[a-z_]{1,40}$/.test(rc) ? '\''('\'' + (DRY_WHY[rc] || rc) + '\'')'\''' 'ex = typeof rc === '\''string'\'' ? '\''('\'' + (DRY_WHY[rc] || rc) + '\'')'\'''
# DRP14 不截 10 項(08de5 預覽試跑頁面)
k 'a.slice(0, 10).map((x) =>' 'a.map((x) =>'
# DRP15 空清單沒白話(08de5 預覽試跑頁面)
k '    return parts || '\''<div class="fpdry"><b>這一次不會動到任何東西</b></div>'\'';' '    return parts;'
# DRP16 試跑卡寫已執行(08de5 預覽試跑頁面)
k '(o.would ? `<div class="fph"><b>試跑:沒有寫入。</b>' '(false ? `<div class="fph"><b>試跑:沒有寫入。</b>'
# DRP17 清理試跑改畫面(08de5 預覽試跑頁面)
k '      if (res && res.dry_run === true) { O.msg = DRY_MSG; render(); return; } // 試跑:畫面不動、不重讀主機' '      // knife DRP17'
# DRP18 501 沒白話(08de5 預覽試跑頁面)
k '  const OPT_ERR = { dry_run_unsupported: '\''試跑中,這個動作不會做'\'', already_lowered: '\''已經降過優先級'\'',' '  const OPT_ERR = {'
# GQ1 舊 aibd 也出(ebab8 23:10 Q3 三分頁)
k '    if (!C || !('\''my_rating'\'' in C) || !['\''plugin'\'', '\''skill'\'', '\''theme'\''].includes(C.kind)' '    if (!C || !['\''plugin'\'', '\''skill'\'', '\''theme'\''].includes(C.kind)'
# GQ2 三分頁堆滿未知(ebab8 23:10 Q3 三分頁)
k '    ].filter((x, i) => full || i < 3 || (x && !/:未知/.test(x))).join('\'''\'');' '    ].join('\'''\'');'
# GQ3 卡沒記下(ebab8 23:10 Q3 三分頁)
k '    (S.gpReg || (S.gpReg = {}))[gpKey(C)] = C;' '    S.gpReg = S.gpReg || {};'
# GQ4 找卡不看三分頁(ebab8 23:10 Q3 三分頁)
k 'return hit || (S.gpReg && S.gpReg[key]) || null; }' 'return hit || null; }'
# GQ5 套不上不重讀那一頁(ebab8 23:10 Q3 三分頁)
k 'const rl = body.kind === '\''skill'\'' ? skLoad : body.kind === '\''theme'\'' ? thLoad : body.kind === '\''plugin'\'' ? plgLoad : gpLoad;' 'const rl = gpLoad;'
# GQ6 詳情沒接(ebab8 23:10 Q3 三分頁)
k '<span class="pdv">—</span></div>'\''}</div>${typeof gpInHtml === '\''function'\'' ? gpInHtml(C) : '\'''\''}</div>`;' '<span class="pdv">—</span></div>'\''}</div></div>`;'
# GQ7 三分頁點擊沒接(ebab8 23:10 Q3 三分頁)
k '    if (x.closest('\''.gpwrap,.gpin'\'') && typeof gpClick' '    if (x.closest('\''.gpwrap'\'') && typeof gpClick'
# CSZ1 沒掃描清單寫 0 MB(ebab8 23:16)
k '(!sel.length ? '\''大小未知(這頁沒有掃描清單)'\'' : typeof optSize' '(false ? '\''大小未知(這頁沒有掃描清單)'\'' : typeof optSize'
# DRP19 試跑中途結束仍猜計畫(3e53b 9c971 N1)
k '      if (!(out && out.dry_run === true)) { fpcDone(card, false,' '      if (false) { fpcDone(card, false,'
# DRG1 試跑中進度樹 501 就丟錯(08de5 6e5aa L2)
k ' || e.status === 503 || e.reason === '\''dry_run_unsupported'\''))) throw e; } // 08de5' ' || e.status === 503))) throw e; } // 08de5'
# DRG2 試跑中開文件沒白話
k 'bad = r.status === 501 && j.reason === '\''dry_run_unsupported'\'' ?' 'bad = false ?'
# DRG3 主機清單搬出 allSettled
k 'soft(get('\''/api/v1/usage'\'', bopt)), soft(get('\''/api/v1/hosts'\'', bopt)),' 'soft(get('\''/api/v1/usage'\'', bopt)),'
# BRL1 Copilot 對照漏(ebab8 11-29 04:42 品牌 Logo)
k 'copilot: '\''copilot'\'', github: '\''copilot'\'', agy:' 'github: '\''copilot'\'', agy:'
# 彙總:不咬的把數(上面每把已印 KNIFE-MISS 與錨點)
if [ -n "$KNIFE_MISS" ]; then echo "knives-cleanlog10-fc7f9: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-cleanlog10-fc7f9: 全咬"
