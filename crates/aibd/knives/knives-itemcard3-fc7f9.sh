#!/usr/bin/env bash
# aib-knives: os=unix
# fc7f9 統一資訊卡 + Skill 版本歷史 + 從 git 讀入骨架(DECISION-itemcard-council-ebab8-1128 r1 §一 §六 §八;IFACE-itemcard-page-fc7f9-1128)
# 第 3 份(11-29 pv10 #904:一檔超過 crate knives 的時限,依序切開;刀的內容與順序不變)
# k / kc broken turn the_page_is_checked_without_a_browser (ws-static) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
kc() { python3 -I scripts/knife.py apps/web/dist/ws.css "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# EF1 沒改字也能按存
k 'if (skSame(E, o)) { d.querySelector('\''[data-skchk]'\'').textContent = '\''沒有改動,不用存'\''; d.querySelector('\''[data-sksave]'\'').disabled = true; }' 'if (false) { d.querySelector('\''[data-skchk]'\'').textContent = '\''沒有改動,不用存'\''; d.querySelector('\''[data-sksave]'\'').disabled = true; }'
# EF2 沒改字按存仍叫指紋
k 'if (skSame(E, o)) { d.querySelector('\''[data-skchk]'\'').textContent = '\''沒有改動,不用存'\''; return; }' 'if (false) { d.querySelector('\''[data-skchk]'\'').textContent = '\''沒有改動,不用存'\''; return; }'
# EF3 沒改字的判斷壞掉
k 'const skSame = (E, o) => !!(E && o && E.mode === '\''edit'\'' && typeof E.orig === '\''string'\'' && o.text === E.orig);' 'const skSame = (E, o) => false;'
# EF4 沒記原文
k 'if (!isNew) S.skEd.orig = String(o.text || '\'''\'');' 'if (!isNew) S.skEd.orig = undefined;'
# EF5 aibd 回沒事可做仍說已存
k 'skSay(r && (r.nothing === true || r.unchanged === true) ? '\''沒有改動,沒有存(也沒叫驗證)'\'' :' 'skSay(false ? '\''沒有改動,沒有存(也沒叫驗證)'\'' :'
# SV33 回退卡不認 aibd 的 sha8
k 'fh = typeof F.hash8 === '\''string'\'' ? F.hash8 : typeof F.sha8 === '\''string'\'' ? F.sha8 : '\'''\'',' 'fh = typeof F.hash8 === '\''string'\'' ? F.hash8 : false ? F.sha8 : '\'''\'','
# SV34 刪版卡不認 aibd 的 sha8
k 'first && typeof first.sha8 === '\''string'\'' ? first.sha8 : '\'''\'', h8 = fh || P.hash8;' 'false ? first.sha8 : '\'''\'', h8 = fh || P.hash8;'
# SV35 版本清單檔壞了沒白話
k 'versions_index: '\''版本清單檔壞了' 'versions_indexx: '\''版本清單檔壞了'
# IV1 名單外的圖示名也畫(原型鏈)
k 'nm = Object.prototype.hasOwnProperty.call(IC_ICONS, C.icon) ? C.icon : '\'''\'';' 'nm = C.icon in IC_ICONS ? C.icon : '\'''\'';'
# IV2 作者給的圖示字直接當 SVG
k '<path d="${IC_ICONS[nm]}"/>' '<path d="${C.icon}"/>'
# IV3 字首沒 esc
k 'aria-hidden="true">${esc(/[a-z]/.test(ch) ? ch.toUpperCase() : ch)}</span>`;' 'aria-hidden="true">${(/[a-z]/.test(ch) ? ch.toUpperCase() : ch)}</span>`;'
# IV4 字首切半個字(emoji)
k 'ch = Array.from(t.trim())[0] || '\''?'\'';' 'ch = t.trim()[0] || '\''?'\'';'
# IV5 字首沒取標題
k 'const t0 = icPick(C, '\''title'\'').text || String(name || '\'''\''),' 'const t0 = String(name || '\'''\''),'
# IV6 種類顏色不看 card.kind
k 'k = IC_KIND[C.kind] ? C.kind : IC_KIND[kind] ? kind : '\''skill'\'',' 'k = IC_KIND[kind] ? kind : '\''skill'\'','
# IV7 大圖示沒加 big
k 'const cls = '\''icon k-'\'' + k + (big ? '\'' big'\'' : '\'''\'');' 'const cls = '\''icon k-'\'' + k;'
# IV8 排法亂值不退直列
k 'S.iv[tab] = v === '\''grid'\'' ? '\''grid'\'' : '\''list'\''; }' 'S.iv[tab] = v || '\''list'\''; }'
# IV9 排法沒記
k 'try { localStorage.setItem('\''aib.ws.view.'\'' + tab, v); } catch (_) { /* 存不了:這次有效 */ } render(); }' 'render(); }'
# IV10 排法收任何分頁名
k 'if (!IV_TABS.includes(tab) || (v !== '\''list'\'' && v !== '\''grid'\'')) return;' 'if (v !== '\''list'\'' && v !== '\''grid'\'') return;'
# IV11 排法收任何值
k 'if (!IV_TABS.includes(tab) || (v !== '\''list'\'' && v !== '\''grid'\'')) return;' 'if (!IV_TABS.includes(tab)) return;'
# IV13 切換鈕沒標目前
k 'aria-pressed="${v === '\''grid'\''}"' 'aria-pressed="false"'
# IV14 SKILL 分頁沒切換鈕
k '<span class="sknote">改動不會自動推上共用倉</span>${ivHtml('\''skill'\'')}' '<span class="sknote">改動不會自動推上共用倉</span>'
# IV15 選宮格仍畫直列
k 'return (ivGet('\''skill'\'') === '\''grid'\'' ? skGrid(g.items) : g.items.map(skRow).join('\'''\'')) + g.nav;' 'return (g.items.map(skRow).join('\'''\'')) + g.nav;'
# IV16 宮格點了沒詳情
k 'det = S.skInfo === n ? `<div class="icdet"' 'det = false ? `<div class="icdet"'
# IV17 宮格標題當 HTML
k 'title="${esc(s0 + tail)}">${esc(show + tail)}</b>`; };' 'title="${esc(s0 + tail)}">${show + tail}</b>`; };'
# IV18 宮格簡述當 HTML
k '${icTtl(t, clash, same, n)}<span class="ics1">${esc(sm)}</span></button>${!local' '${icTtl(t, clash, same, n)}<span class="ics1">${sm}</span></button>${!local'
# IV19 宮格開關不看 act
k '${!local && hasAct('\''skill_toggle'\'') === true ? `<span class="icsw">' '${!local ? `<span class="icsw">'
# IV20 直列沒圖示
k '<span class="hd ${on ? '\''hg'\'' : '\'''\''}"></span>${icIcon(x.card, '\''skill'\'', n)}<span class="hn">' '<span class="hd ${on ? '\''hg'\'' : '\'''\''}"></span><span class="hn">'
# IV21 被拒的技能在宮格也能啟用
k '${dis}${!on && rf ? '\'' disabled title="'\'' + esc(rf) + '\''"'\'' : '\'''\''}>${on ? '\''關閉'\'' : '\''啟用'\''}' '${dis}>${on ? '\''關閉'\'' : '\''啟用'\''}'
# IV22 圖示名單跟後端對不上(少一個)
k 'console: '\''M4 17l6-6-6-6M12 19h8'\'', ' ''
# IV23 詳情不在被點那張那一排下(格子不 dense)
kc '.icgrid{display:grid;grid-auto-flow:row dense;' '.icgrid{display:grid;'
# IV24 詳情沒佔滿一排
kc '.icdet{grid-column:1/-1;' '.icdet{'
# IV25 宮格鈕不是 2×2 小格
k '<rect x="9" y="9" width="5" height="5" rx="1"/></svg></button>' '</svg></button>'
# SI1 base64 字元集不核
k '&& /^[A-Za-z0-9+/]+={0,2}$/.test(d); // IC16' '; // IC16'
# SI2 長度不是 4 的倍數也收
k '&& d.length % 4 === 0 &&' '&&'
# SI3 圖示資料沒有上限
k 'd.length <= 48000 && ' ''
