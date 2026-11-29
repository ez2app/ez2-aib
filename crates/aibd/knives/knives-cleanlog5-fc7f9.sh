#!/usr/bin/env bash
# fc7f9 清理卡「清理 | 記錄」分頁 + 四級分段 + 紅級另走(ebab8 11-28 15:01 / 15:43;DECISION-cleanup-catalog-ebab8-1128 r1 r3;6770f DESIGN-cleanlog;3e53b PRE-READ-cleanlog-patrol CL2 / CL5 / L1 / L4)
# 第 5 份(11-29 pv10 #904:一檔超過 crate knives 的時限,依序切開;刀的內容與順序不變)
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
# BT5 solo 仍帶品牌名
k 'pre = solo ? '\'''\'' : p.name + '\'' · '\'';' 'pre = p.name + '\'' · '\'';'
# BT6 換品牌不清模型
k 'if (nw) { A.provider = p.key; A.model = '\'''\''; }' 'if (nw) { A.provider = p.key; }'
# BT7 灰分頁也換掉送出品牌
k 'const p = providers().find((x) => x.key === k && x.open), nw' 'const p = providers().find((x) => x.key === k), nw'
# BT8 不記上次品牌
k 'localStorage.setItem('\''ws.lastProvider'\'', pv.key);' ''
# BT9 左右鍵不切
k '(i + (e.key === '\''ArrowRight'\'' ? 1 : -1) + K.length) % K.length;' 'i;'
# BT10 分頁不到 44px
kc 'flex:1 1 auto;min-height:44px;' 'flex:1 1 auto;min-height:30px;'
# BT11 預設模型列出現在別的品牌分頁(灰分頁也出)
k '${!tpGrey && pv ? `${modelLine(A, pv)}${(typeof apTip' '${pv ? `${modelLine(A, pv)}${(typeof apTip'
# BT12 登入卡又列所有品牌
k 'const tpLogin = tp && RELOG_NAME[tp.key] ? (tp.nl || A.needLogin === tp.key ?' 'const tpLogin = PV.filter((p) => p.nl && RELOG_NAME[p.key]).map((p) => addLoginCard(p.key)).join('\'''\'') || tp && RELOG_NAME[tp.key] ? (tp.nl || A.needLogin === tp.key ?'
# BT13 跨品牌那句不在分頁列下
k '    apHelpSink = ['\''<div class="apn">上面一排是這台 AIB 認得的 AI;灰的現在不能選,點它看原因</div>'\''];' '    apHelpSink = [];'
# BT14 分頁裡的次要登入鈕沒縮小
kc '.adlg .aptp .anfo+.anlc .k,.adlg .aptp .anfo+.anlc button{font-size:12px;' '.adlg .aptp .anfo+.anlc .k,.adlg .aptp .anfo+.anlc button{font-size:inherit;'
# BT15 灰品牌沒選時沒變淡
kc '.adlg .aptabs button.off:not(.on){opacity:.5;' '.adlg .aptabs button.off:not(.on){opacity:1;'
# BT16 灰品牌沒有不能選記號
kc '.adlg .aptabs button.off::before{content:"⊘ ";' '.adlg .aptabs button.off::before{content:"";'
# DM1 改回文字輸入
k 'return `<div class="adm">預設模型 ${ddHtml('\''dm'\'',' 'return `<div class="adm">預設模型 <input class="apq" data-dmin="1" value="">${ddHtml('\''dm'\'','
# DM2 可送出清單外的值
k 'if (v !== null && !(pv.models || []).some((m) => m && m.id === v)) { E.msg' 'if (false) { E.msg'
# DM3 沒清單也出 [改](退回自由輸入)
k 'if (!L.length) return `<div class="adm">預設模型:' 'if (false) return `<div class="adm">預設模型:'
# DM4 清單外的舊值照樣當選中可存
k 't: '\''目前:'\'' + v + '\''(不在清單裡,請改選)'\'', sel: true, off: true }]' 't: '\''目前:'\'' + v + '\''(不在清單裡,請改選)'\'', sel: true, off: false }]'
# DM5 選了不存
k 'A.dm = { p: pv.id, v: String(v || '\'''\'') }; return dmSave(!A.dm.v); }' 'A.dm = { p: pv.id, v: String(v || '\'''\'') }; return; }'
# DM6 灰分頁原因與登入句又重複
k 'tp.key ? tpGrey ? `<div class="apn anl">${addLoginCard(tp.key)}</div>` :' 'tp.key ? tpGrey ? `<div class="apn anl">這台的 ${esc(tp.name)} 還沒登入。${addLoginCard(tp.key)}</div>` :'
# SPP1 進度事件不收
k 'if (spProgEv(o)) { renderSoft(); continue; } }' 'if (false) { renderSoft(); continue; } }'
# SPP2 收任何名字(不照五家常數)
k '!SP_PROG_NAMES.includes(p.name) ||' ''
# SPP3 已驗不改字
k 'SP.prog[k] === '\''checked'\'' ? '\''✓ '\''' 'false ? '\''✓ '\'''
# SPP4 補登結束不收進度
k 'SP.busy = false; SP.prog = null; await spLoad();' 'SP.busy = false; await spLoad();'
# SPP5 不在補登中也畫進度
k 'const K = SP && SP.busy && SP.prog ?' 'const K = SP && SP.prog ?'
# SPP6 指引改了的事件又對不到
k '/"type":"guide[._]changed"/.test(blk)' '/guide_changed/.test(blk)'
# DMW1 後端清單外拒絕碼沒白話
k 'const MODEL_ERR = { default_model_not_listed: ' 'const MODEL_ERR = { default_model_not_listed_x: '
# HR1 沒有 host_reach act 也出檢查連線鈕(6770f IFACE-host-reach r0)
k '    if (!s || s.id !== '\''host_reach'\'' || hasAct('\''host_reach'\'') !== true || s.why === '\''after_add'\'') return '\'''\'';' '    if (!s || s.id !== '\''host_reach'\'' || s.why === '\''after_add'\'') return '\'''\'';'
# HR2 清單沒機器(after_add)也出鈕(6770f IFACE-host-reach r0)
k '    if (!s || s.id !== '\''host_reach'\'' || hasAct('\''host_reach'\'') !== true || s.why === '\''after_add'\'') return '\'''\'';' '    if (!s || s.id !== '\''host_reach'\'' || hasAct('\''host_reach'\'') !== true) return '\'''\'';'
# HR3 缺系統 ssh 跟缺鑰匙說同一句(6770f IFACE-host-reach r0)
k 'w = h.code === '\''no_key'\'' && h.missing === '\''ssh'\'' ? R.no_ssh : R[h.code]' 'w = R[h.code]'
# HR4 主機名稱不核形狀就畫(6770f IFACE-host-reach r0)
k '!/^[a-z0-9-]{1,32}$/.test(h.name) || !HR_CODES' '!HR_CODES'
# HR5 閘碼不核形狀就畫(6770f IFACE-host-reach r0)
k 'typeof h.gate_code === '\''string'\'' && /^[a-z_]{1,40}$/.test(h.gate_code) ? ' 'typeof h.gate_code === '\''string'\'' ? '
# HR6 host_reach 的 not_yet 借用導覽那句(6770f IFACE-host-reach r0)
k '      const why = st === '\''checking'\'' ? '\''檢查中…'\'' : st === '\''unsure'\'' ? gW('\''unsure'\'') : gWhy(s);' '      const why = st === '\''checking'\'' ? '\''檢查中…'\'' : st === '\''unsure'\'' ? gW('\''unsure'\'') : gWord('\''why'\'', s.why);'
# HR7 檢查連線鈕沒接點擊(6770f IFACE-host-reach r0)
k '    if (x.closest('\''[data-greach]'\'')) return hrCheck();' '    if (x.closest('\''[data-greach-x]'\'')) return hrCheck();'
# HR8 檢查中鈕沒停用(6770f IFACE-host-reach r0)
k 'data-greach="1" ${H.busy ? '\''disabled'\'' : '\'''\''}>' 'data-greach="1" >'
# HR9 檢查完不重讀指引(6770f IFACE-host-reach r0)
k '    H.busy = false; render(); guideLoad().then(() => render()).catch(() => {}); // 讀回 reach_at / 打勾' '    H.busy = false; render(); // 讀回 reach_at / 打勾'
# HR10 檢查失敗不說原因(6770f IFACE-host-reach r0)
k '    try { const r = await act('\''host_reach'\'', {}); H.r = r && typeof r === '\''object'\'' ? r : null; } catch (e) { H.err = errText(e); }' '    try { const r = await act('\''host_reach'\'', {}); H.r = r && typeof r === '\''object'\'' ? r : null; } catch (e) { H.err = '\'''\''; }'
# 彙總:不咬的把數(上面每把已印 KNIFE-MISS 與錨點)
if [ -n "$KNIFE_MISS" ]; then echo "knives-cleanlog5-fc7f9: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-cleanlog5-fc7f9: 全咬"
