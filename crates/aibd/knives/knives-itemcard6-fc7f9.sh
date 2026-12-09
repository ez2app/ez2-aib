#!/usr/bin/env bash
# aib-knives: os=unix
# fc7f9 統一資訊卡 + Skill 版本歷史 + 從 git 讀入骨架(DECISION-itemcard-council-ebab8-1128 r1 §一 §六 §八;IFACE-itemcard-page-fc7f9-1128)
# 第 6 份(11-29 pv10 #904:一檔超過 crate knives 的時限,依序切開;刀的內容與順序不變)
# k / kc broken turn the_page_is_checked_without_a_browser (ws-static) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
kc() { python3 -I scripts/knife.py apps/web/dist/ws.css "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# UG13 新腳本不標
k '${x.script ? '\'' · '\'' + (x.status === '\''added'\'' ? '\''新腳本'\'' : '\''腳本'\'') : '\'''\''}' '${x.script ? '\'' · 腳本'\'' : '\'''\''}'
# UG14 SKILL.md 不比差異
k 'const md = skvDiff(String(R.skill_md_old || '\'''\''), String(R.skill_md_new || '\'''\''), 2)' 'const md = []'
# UG15 換掉內容後不講停用
k '(wasOn && r && r.on === false ? '\'';已停用,看過再到清單啟用'\'' : '\'''\'')' '('\'''\'')'
# UG16 aibd 會刪最舊那句被頁面蓋掉
k 'if (skX.length) { const dropIn' 'if (false) { const dropIn'
# UG17 git 卡不用 aibd shown
k 'if (/^skill_/.test(type) && !/^skill_git_/.test(type) && FP_WHAT[type] && first && first.shown) first' 'if (/^skill_/.test(type) && FP_WHAT[type] && first && first.shown) first'
# UG18 保留我的照樣送
k 'S.sku = null; skSay('\''保留你的 '\'' + n' 'skuGo(); skSay('\''保留你的 '\'' + n'
# UG19 新的錯誤字沒配
k 'front_matter_key: '\''AIB 不收要求權限的技能(SKILL.md 開頭有 allowed-tools 這類設定)'\'',' 'front_matter_kex: '\'''\'','
# UG21 已經最新不講
k 'msg: r && r.same === true ? '\''已經是最新('\'' + icStr(r.sha8) + '\'',剛剛查過)'\'' :' 'msg: false ? '\'''\'' :'
# UG20 回退後不講停用
k 'Number(r.dropped_v) ? '\'';最舊的 v'\'' + Number(r.dropped_v) + '\'' 已刪掉'\'' : '\'''\'') + skOffSay(wasOn, r);' 'Number(r.dropped_v) ? '\'';最舊的 v'\'' + Number(r.dropped_v) + '\'' 已刪掉'\'' : '\'''\'');'
# GP31 標題不去前綴
k 'const icShort = (t) => { const s0 = String(t || '\'''\'').trim(); return s0.replace(IC_PREFIX, '\'''\'') || s0; };' 'const icShort = (t) => { const s0 = String(t || '\'''\'').trim(); return s0; };'
# GP32 前綴只去一層(ez2-aib- 剩 aib-)
k '/^(?:(?:ez2app|ez2|aib2|aib)[-_ .]+)+/i' '/^(?:(?:ez2app|ez2|aib2|aib)[-_ .]+)/i'
# GP33 說明整段不取第一行
k 'String(s || '\'''\'').split(/\r?\n/).map((x) => x.trim()).find(Boolean) || '\'''\'';' 'String(s || '\'''\'').trim();'
# GP34 沒說明時空著不寫種類
k 'icLine1(x.description) || '\''技能'\'';' 'icLine1(x.description) || '\'''\'';'
# GP35 SKILL 宮格沒用去前綴標題
k '${icIcon(x.card, '\''skill'\'', n, true)}${icTtl(t, clash, same, n)}' '${icIcon(x.card, '\''skill'\'', n, true)}<b class="ict1">${esc(t)}</b>'
# GP36 外掛宮格標題不去前綴
k '${icIcon(iconFor(card, nm), '\''plugin'\'', nm, true)}${typeof icTtl === '\''function'\'' ? icTtl(ttl, clash, same, nm) : `<b class="ict1">${esc(ttl)}</b>`}' '${icIcon(iconFor(card, nm), '\''plugin'\'', nm, true)}${false ? icTtl(ttl, clash, same, nm) : `<b class="ict1">${esc(ttl)}</b>`}'
# GP37 外掛沒說明時空著
k 'icLine1((card && typeof icPick === '\''function'\'' ? icPick(card, '\''summary'\'').text : '\'''\'') || plgSum(p)) || '\''外掛'\''' 'icLine1((card && typeof icPick === '\''function'\'' ? icPick(card, '\''summary'\'').text : '\'''\'') || plgSum(p)) || '\'''\'''
# GP38 佈景宮格標題不去前綴
k '${ico}${typeof icTtl === '\''function'\'' ? icTtl(ttl, clash, same, id) : `<b class="ict1">${esc(ttl)}</b>`}' '${ico}${false ? icTtl(ttl, clash, same, id) : `<b class="ict1">${esc(ttl)}</b>`}'
# GP39 佈景說明不取第一行
k 'sm = typeof icLine1 === '\''function'\'' ? icLine1(sm0) || '\''佈景'\'' : sm0;' 'sm = sm0;'

# GP40 去前綴撞名照樣顯示短名
k 'show = clash && clash.has(r.toLowerCase()) ? s0 : r, tail' 'show = r, tail'
# GP41 SKILL 宮格沒算撞名
k ', clash = icClash(allT), same = icSame(allT);' ', clash = icClash([]), same = icSame(allT);'
# GP42 外掛宮格沒帶撞名
k 'typeof icTtl === '\''function'\'' ? icTtl(ttl, clash, same, nm) : `<b class="ict1">${esc(ttl)}</b>`}<span class="ics1">${esc(sm)}</span></button>${btn' 'typeof icTtl === '\''function'\'' ? icTtl(ttl) : `<b class="ict1">${esc(ttl)}</b>`}<span class="ics1">${esc(sm)}</span></button>${btn'
# GP43 佈景宮格沒帶撞名
k '${ico}${typeof icTtl === '\''function'\'' ? icTtl(ttl, clash, same, id) :' '${ico}${typeof icTtl === '\''function'\'' ? icTtl(ttl) :'
# GP44 git 讀入的技能第二行沒寫來源
k 'sm = gsrc || icLine1(icPick(x.card, '\''summary'\'').text)' 'sm = icLine1(icPick(x.card, '\''summary'\'').text)'
# GP45 標題相同沒補資料夾名(SKILL)
k ', clash = icClash(allT), same = icSame(allT);' ', clash = icClash(allT), same = null;'
# GP46 標題相同時補的不是資料夾名
k 'tail = same && id && same.has(s0.toLowerCase()) && String(id).toLowerCase() !== s0.toLowerCase() ? '\'' ('\'' + String(id) + '\'')'\'' : '\'''\'';' 'tail = '\'''\'';'
# GP47 自架 git 主機的 .com 被砍掉
k 'const h = icStr(o && o.host).toLowerCase(), w = [icStr' 'const h = icStr(o && o.host).toLowerCase().replace(/\.(com)$/, '\'''\''), w = [icStr'
# SD1 差異不帶上下文
k 'const k = Number.isInteger(ctx) && ctx > 0 ? ctx : 0, keep' 'const k = 0, keep'
# SD2 省略行不寫幾行
k 'if (keep[x]) { if (skip && k) out.push(['\''…'\'', skip + '\'' 行沒改'\'']);' 'if (keep[x]) { if (false) out.push(['\''…'\'', skip + '\'' 行沒改'\'']);'
# SD3 不帶 ctx 也插省略行
k 'if (keep[x]) { if (skip && k) out.push' 'if (keep[x]) { if (skip) out.push'
# SD4 版本比對沒帶 2 行
k 'const D = skvDiff(r.text, c.text, 2), rows' 'const D = skvDiff(r.text, c.text), rows'
# SD5 查新版沒帶 2 行
k 'String(R.skill_md_new || '\'''\''), 2), mdh' 'String(R.skill_md_new || '\'''\'')), mdh'
# GP48 資料夾名只差大小寫也補
k 'String(id).toLowerCase() !== s0.toLowerCase() ?' 'String(id) !== s0 ?'
# SD6 結尾沒改的不標
k 'if (skip && k && out.length) out.push(['\''…'\'', skip + '\'' 行沒改'\'']); // 3e53b' 'if (false) out.push(['\''…'\'', skip + '\'' 行沒改'\'']); // 3e53b'
# SD7 版本比對多出的行還寫行差異
k '(D.length - 400) + '\'' 行沒顯示'\''' '(D.length - 400) + '\'' 行差異'\'''
# SD8 查新版多出的行還寫行差異
k '(md.length - 400) + '\'' 行沒顯示'\''' '(md.length - 400) + '\'' 行差異'\'''
