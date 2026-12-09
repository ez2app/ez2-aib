#!/usr/bin/env bash
# aib-knives: os=unix
# fc7f9 清理卡「清理 | 記錄」分頁 + 四級分段 + 紅級另走(ebab8 11-28 15:01 / 15:43;DECISION-cleanup-catalog-ebab8-1128 r1 r3;6770f DESIGN-cleanlog;3e53b PRE-READ-cleanlog-patrol CL2 / CL5 / L1 / L4)
# 第 4 份(11-29 pv10 #904:一檔超過 crate knives 的時限,依序切開;刀的內容與順序不變)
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
# CSK9 已掃數超過總數
k 'return { done: Math.min(n(p.steps_done), tot), total: tot, now, dirs };' 'return { done: n(p.steps_done), total: tot, now, dirs };'
# CSK10 掃完了還畫進度
k 'if (!p || p.state !== '\''scanning'\'' || !(tot >= 0 && tot < 1e6)) return null;' 'if (!p || !(tot >= 0 && tot < 1e6)) return null;'
# CSK11 這版沒有進度 act 也一直問
k 'while (S.opt === O && O.loading && hasAct(CL_PROG) === true && typeof setTimeout' 'while (S.opt === O && O.loading && typeof setTimeout'
# CSK12 開清理視窗沒問進度
k 'if (kind === '\''clean'\'') { O.n0 = await clN0(); clProg(O); }' 'if (kind === '\''clean'\'') { O.n0 = await clN0(); }'
# CSK14 現在掃哪又印規則 id
k 'const now = p.now_kind ? clKind(p.now_kind) : CL_STAGE[p.stage] || '\'''\'';' 'const now = p.now || '\'''\'';'
# CSK15 開發快取段不寫看了幾個資料夾
k 'const dirs = p.stage === '\''build'\'' && n(p.build_dirs_max) > 0 ?' 'const dirs = false ?'
# CSK16 另一份在掃時不等就報錯
k 'if (busy(e) && (await clWaitOther(O)) && S.opt === O) { O.n0 = await clN0(); return scan(); }' 'if (false) { O.n0 = await clN0(); return scan(); }'
# CSK17 等另一份時 done 了還在等
k 'if (!p || p.state !== '\''scanning'\'') return true;' 'if (!p) return true;'
# CSK18 已看資料夾數超過上限
k 'seen: Math.min(n(p.build_dirs), n(p.build_dirs_max))' 'seen: n(p.build_dirs)'
# CSK19 別頁的掃描也畫成這次的
k 'if (typeof n0 === '\''number'\'' && Number(p.scan_no) !== n0 + 1) return null;' 'if (false) return null;'
# CSK21 紅級段又寫成個人資料(6770f 19:56)
k '(k === '\''red'\'' ? '\''標出要確認的大項目'\'' : CLEAN_WHY[k] || '\''其他'\'')' '(k === '\''red'\'' ? '\''個人資料'\'' : CLEAN_WHY[k] || '\''其他'\'')'
# CSK22 送掃描前沒讀編號
k '{ O.n0 = await clN0(); clProg(O); }' '{ clProg(O); }'
# CSK23 等完另一份沒重讀編號
k '{ O.n0 = await clN0(); return scan(); }' '{ return scan(); }'
# CSK24 準備中(步數 0)也畫空進度條
k '${O.prog.total ? `<progress max=' '${true ? `<progress max='
# CSK25 不認得的分類碼印出來
k 'CLEAN_WHY[k] || '\''其他'\''); // now_kind' 'CLEAN_WHY[k] || k); // now_kind'
# CSK26 準備中又寫成正在掃
k ': esc(O.prog.now || '\''掃描中'\'')}</div>' ': '\''正在掃:'\'' + esc(O.prog.now)}</div>'
# CSK27 紅級段 stage 字又寫個人資料
k "red: '標出要確認的大項目', done: '完成' };" "red: '找個人資料', done: '完成' };"
# SPF9 灰列下一步又跟重新安裝同名(fc7f9 20:0x 預覽:印 [object Promise])
k '  function spNextStep(key) {' '  function spFix(key) {'
# DUP1 用量小圖跟校正曲線又同名(後者蓋前者)
k '  function sparkPct(L) {' '  function spark(L) {'
# CSK28 沒有上限的段又寫最多再 0 秒(6770f / f163c N3)
k '${O.prog.dirs.left > 0 ? `,最多再' '${true ? `,最多再'
# A403a 沿用配對的 403 又只寫通用錯
k "if (rc === 'registry_built_in_page_only') return" "if (false) return"
# A403b 配對沒確認完的 403 又只寫通用錯
k "if (rc === 'act_needs_a_paired_page') return" "if (false) return"
# SPL1 讀開席設定時補登框位置又什麼都不寫
k 'if (!d) return SP && SP.busy ?' 'if (!d) return false ?'
# SPL2 讀不到又整塊不見、不說原因
k 'SP.err = e && e.status === 404 ? '\'''\'' : errText(e); return null;' 'return null;'
# SPL3 舊 aibd 404 也寫讀不到
k 'SP.err = e && e.status === 404 ? '\'''\'' : errText(e);' 'SP.err = errText(e);'
# SPR1 簽章是留存的、重驗中卻沒註明(08de5 b4717a3847 N2)
k "\${d.signatures_rechecking === true ? '(先前確認" "\${false ? '(先前確認"
# AGF1 只看登入檔也叫他再登入
k "p.reason === 'not_logged_in' && p.login_check === 'file_only');" "p.reason === 'not_logged_in' && false);"
# AGF2 只看登入檔仍出登入鈕
k "p.reason === 'not_logged_in') && !fo, fo, open:" "p.reason === 'not_logged_in'), fo, open:"
# AGF3 只看登入檔時把登入鈕整個拿掉(真的沒登入的人沒得按)
k "p.fo && RELOG_NAME[p.key] ? '。<small" "false ? '。<small"
# AGF4 只看登入檔那家登入完不算在加夥伴裡
k "p.key === pv && (p.nl || p.fo))));" "p.key === pv && (p.nl || false))));"
# AGF5 次要登入鈕沒縮小
kc '.anop .anfo+.anlc .k,.anop .anfo+.anlc button{font-size:12px;' '.anop .anfo+.anlc .k,.anop .anfo+.anlc button{font-size:inherit;'
# BT1 拿掉品牌過濾:下拉又列全部品牌
k 'ddHtml('\''addp'\'', tp.name + '\'' 用哪一個模型'\'', apPvItems(tp, pv, A))' 'ddHtml('\''addp'\'', tp.name + '\'' 用哪一個模型'\'', [].concat(...PV.map((p) => apPvItems(p, pv, A))))'
# BT2 灰品牌分頁開著仍可按開
k '|| !A.plan || tpGrey ? '\''disabled'\'' : '\'''\''' '|| !A.plan ? '\''disabled'\'' : '\'''\'''
# BT3 doAdd 不擋灰品牌分頁
k 'if (A.pvTab && !PV.some((p) => p.key === A.pvTab && p.open)) { A.msg' 'if (false) { A.msg'
# BT4 單一模型也出下拉
k ': apPvN(tp) > 1 ? `<div class="adm apmdl">' ': apPvN(tp) > 0 ? `<div class="adm apmdl">'
# 彙總:不咬的把數(上面每把已印 KNIFE-MISS 與錨點)
if [ -n "$KNIFE_MISS" ]; then echo "knives-cleanlog4-fc7f9: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-cleanlog4-fc7f9: 全咬"
