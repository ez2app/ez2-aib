#!/usr/bin/env bash
# aib-knives: os=unix
# fc7f9 統一資訊卡 + Skill 版本歷史 + 從 git 讀入骨架(DECISION-itemcard-council-ebab8-1128 r1 §一 §六 §八;IFACE-itemcard-page-fc7f9-1128)
# 第 5 份(11-29 pv10 #904:一檔超過 crate knives 的時限,依序切開;刀的內容與順序不變)
# k / kc broken turn the_page_is_checked_without_a_browser (ws-static) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
kc() { python3 -I scripts/knife.py apps/web/dist/ws.css "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# GP9 只有一頁也出分頁列
k 'const nav = pages > 1 ?' 'const nav = pages > 0 ?'
# GP10 第一頁上一頁可按
k 'data-icpg="${tab}:${p - 1}"${p ? '\'''\'' : '\'' disabled'\''}>' 'data-icpg="${tab}:${p - 1}">'
# GP11 宮格沒套欄數
k 'const ivGridCls = (tab) => '\''icgrid c'\'' + ivCols(tab);' 'const ivGridCls = (tab) => '\''icgrid'\'';'
# GP12 外掛不分頁
k '      for (const p of pg.items) h += plgRow(p);' '      for (const p of list) h += plgRow(p);'
# GP13 欄數鈕沒接
k 'if (m) ivColsSet(m[1], Number(m[2])); return; } }' 'return; } }'
# GP14 分頁鈕沒接
k 'if (m && !b.disabled) ivGo(m[1], Number(m[2])); return; } }' 'return; } }'
# GP15 字首不去 ez2- 前綴
k 't = t0.trim().replace(IC_PREFIX, '\'''\'') || t0,' 't = t0,'
# GP16 字首底色全同
k 'ici h${icHue(String(C.id || name || t0))}"' 'ici h0"'
# GP17 沒開關的卡空著
k ''\''other'\''])}">${esc(skState(x))}</span></span>`}' ''\''other'\''])}"></span></span>`}'
# GP18 指紋被拒露出原始代碼
k 'if (/^finger_(denied|expired|timeout)$/.test(String(e.code || e.reason || '\'''\'')))' 'if (false)'
# GP19 指紋沒過的字不會消失
k 'if (K.msg && /沒通過或取消了,什麼都沒改$/.test(K.msg) && K.msgT !== K.msg)' 'if (false)'
# GP20 4 欄 CSS 不見
kc '.icgrid.c4{grid-template-columns:repeat(4,minmax(0,1fr))}' ''
# GP21 字首第二色不見
kc '.icon.k-skill.ici.h1{background:#0e7490}' ''
# GP22 主機頁又加回宮格(Andy 17:23 只留清單)
k 'const IV_TABS = ['\''ext'\'', '\''theme'\'', '\''skill'\'', '\''login'\''];' 'const IV_TABS = ['\''ext'\'', '\''theme'\'', '\''skill'\'', '\''host'\'', '\''login'\''];'
# GP22b AI登入 不是可切的分頁
k 'const IV_TABS = ['\''ext'\'', '\''theme'\'', '\''skill'\'', '\''login'\''];' 'const IV_TABS = ['\''ext'\'', '\''theme'\'', '\''skill'\''];'
# GP23 本機版本不在滑鼠提示
k 'let h = `<div class="hrow main"${myVer ? ` title="版本 ${esc(myVer)}"` : '\'''\''}>' 'let h = `<div class="hrow main">'
# GP24 其他主機版本不在滑鼠提示
k 'const tip = [typeof x.version === '\''string'\'' && x.version ? '\''版本 '\'' + x.version : '\'''\'',' 'const tip = ['
# GP25 主機頁又出宮格切換鈕(Andy 17:23 只留清單)
k '<b>本機狀態</b>${fBlkCtrl('\''sys'\'')}' '<b>本機狀態</b>${typeof ivHtml === '\''function'\'' ? ivHtml('\''host'\'') : '\'''\''}${fBlkCtrl('\''sys'\'')}'
# GP26 AI登入不分頁
k 'const pg = grid && typeof ivPage === '\''function'\'' ? ivPage('\''login'\'', cards, '\''all'\'') : { items: cards, nav: '\'''\'' };' 'const pg = { items: cards, nav: '\'''\'' };'
# GP27 AI登入宮格卡沒用
k '      if (grid) {' '      if (false) {'
# GP28 AI登入沒切換鈕
k '<div class="thh"><b>AI 登入</b>${ivHtml('\''login'\'')}</div>' '<div class="thh"><b>AI 登入</b></div>'
# GP29 佈景卡不分頁
k 'const extra = sub === '\''on'\'' ? themeCardsHtml(tpg.items, grid) + tpg.nav : '\'''\'';' 'const extra = sub === '\''on'\'' ? themeCardsHtml(S.themeCards, grid) : '\'''\'';'
# GP30 存的欄數不驗(7 也照用)
k 'S.ivc[tab] = IV_COLS.includes(v) ? v : 3; }' 'S.ivc[tab] = v || 3; }'
# UG1 要求權限的技能預覽照樣出讀入鈕
k '${no ? '\'''\'' : `<div class="skfoot">' '${'\'''\'' ? '\'''\'' : `<div class="skfoot">'
# UG2 要求權限照樣送讀入
k '|| G.busy || (Array.isArray(G.p.refused_keys) && G.p.refused_keys.length)) return;' '|| G.busy) return;'
# UG3 預覽沒列來源
k 'const top = [skgFrom(so) ?' 'const top = [false ?'
# UG4 腳本數不講
k '        nsc ? `<div class="skgf warn">腳本 ${nsc} 個' '        0 ? `<div class="skgf warn">腳本 ${nsc} 個'
# UG5 同名資料夾不講
k 'P.name_taken === true || (icStr(P.folder)' 'false && (icStr(P.folder)'
# UG6 gitlab 寫成 github
k '(h === '\''gitlab'\'' || h === '\''gitlab.com'\'' ? '\''gitlab.com/'\'' :' '(false ? '\''gitlab.com/'\'' :'
# UG7 不是 git 來源也出查新版
k 'if (!local && skGit(x) && hasAct('\''skill_git_check'\'') === true)' 'if (!local && hasAct('\''skill_git_check'\'') === true)'
# UG8 沒有 act 也出查新版
k 'if (!local && skGit(x) && hasAct('\''skill_git_check'\'') === true)' 'if (!local && skGit(x))'
# UG9 本機改過不給選
k 'else if (R.local_changed === true) foot =' 'else if (false) foot ='
# UG10 新版要求權限照樣可更新
k '    if (rk.length) foot = `<div class="apin skrf">⚠️ 新版要求權限' '    if (false) foot = `<div class="apin skrf">⚠️ 新版要求權限'
# UG11 要求權限照樣送更新
k '|| typeof R.preview_id !== '\''string'\'' || (Array.isArray(R.refused_keys) && R.refused_keys.length)) return;' '|| typeof R.preview_id !== '\''string'\'') return;'
# UG12 更新沒帶現裝版雜湊
k 'expect_local_hash8: icStr(R.local_hash8) }' 'expect_local_hash8: '\'''\'' }'
