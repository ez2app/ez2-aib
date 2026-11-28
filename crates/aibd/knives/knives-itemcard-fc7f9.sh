#!/usr/bin/env bash
# fc7f9 統一資訊卡 + Skill 版本歷史 + 從 git 讀入骨架(DECISION-itemcard-council-ebab8-1128 r1 §一 §六 §八;IFACE-itemcard-page-fc7f9-1128)
# k / kc broken turn the_page_is_checked_without_a_browser (ws-static) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
kc() { python3 -I scripts/knife.py apps/web/dist/ws.css "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# IC1 使用者語系作者字沒用上
k 'if (icStr(M[L])) return { text: icStr(M[L]), how: '\'''\'' };' 'if (false) return { text: icStr(M[L]), how: '\'''\'' };'
# IC2 譯文沒標機器翻譯
k 'how: t.by === '\''hand'\'' ? '\''hand'\'' : '\''machine'\'' };' 'how: t.by === '\''hand'\'' ? '\''hand'\'' : '\'''\'' };'
# IC3 沒退回 en
k 'if (icStr(M.en)) return { text: icStr(M.en), how: '\'''\'' };' 'if (false) return { text: icStr(M.en), how: '\'''\'' };'
# IC4 標題可能空白
k 'return { text: key === '\''title'\'' ? icStr(C.name) : '\'''\'', how: '\'''\'' };' 'return { text: '\'''\'', how: '\'''\'' };'
# IC5 標題沒 esc
k 'return `<span class="ict">${esc(t.text || name)}${t.how ?' 'return `<span class="ict">${(t.text || name)}${t.how ?'
# IC6 簡述沒 esc
k '${sum ? `<i class="aw">${esc(sum)}' '${sum ? `<i class="aw">${(sum)}'
# IC7 同名不同源看不出來源
k '${from ? `<span class="icfrom">${esc(from)}</span>` : '\'''\''}' '${'\'''\''}'
# IC8 沒卡時舊列變了
k 'if (!icObj(card)) return `${esc(name)}<i class="aw">${esc(desc || '\'''\'')}</i>`;' 'if (!icObj(card)) return `${esc(name)}`;'
# IC9 非 https 也給複製
k 'link = url ? esc(url) + (/^https:\/\/[^\s"'\''<>]+$/.test(url) ?' 'link = url ? esc(url) + (/./.test(url) ?'
# IC10 作者名沒 esc
k 'r('\''作者'\'', esc(icStr(A.by)))' 'r('\''作者'\'', (icStr(A.by)))'
# IC11 權限沒標作者自述
k 'r('\''權限(作者自述)'\'', esc(perms))' 'r('\''權限'\'', esc(perms))'
# IC12 兩塊合成一塊
k '<div class="icb"><b>AIB 量到的</b>' '<div class="icb"><b>作者寫的</b>'
# IC13 腳本數沒講
k ''\''(含腳本 '\'' + n(M.scripts) + '\'' 個,AIB 不執行)'\''' ''\'''\'''
# IC14 本機改過沒標
k 'M.local_changed === true ? r('\''本機改過'\'',' 'false ? r('\''本機改過'\'','
# IC15 想要的權限沒列
k 'wants.length ? r('\''要求的權限'\'', esc('\''AIB 不收要求權限的技能('\'' + wants.join('\''、'\'') + '\'')'\'')) : '\'''\''' ''\'''\'''
# SV1 版本鈕不看 act
k 'if (!local && hasAct('\''skill_versions'\'') === true) b.push(`<button type="button" class="k" data-skver=' 'if (!local) b.push(`<button type="button" class="k" data-skver='
# SV2 版本壞列沒濾
k 'const skvOk = (v) => v && Number.isInteger(Number(v.v)) && Number(v.v) > 0;' 'const skvOk = (v) => true;'
# SV3 版本時間不是這台時區
k '${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`; }; // 3e53b r3' '${p(d.getDate())} ${p(d.getUTCHours())}:${p(d.getMinutes())}`; }; // 3e53b r3'
# SV4 滿 10 版沒講
k 'if (!V || !Array.isArray(V.list) || V.list.length < V.max) return null;' 'return null;'
# SV5 自己算時會擠掉最後確認版
k 'const lc = skvLastOk(V), old = V.list.filter((x) => x.current !== true && Number(x.v) !== lc).sort(' 'const lc = skvLastOk(V), old = V.list.filter((x) => x.current !== true).sort('
# SV6 現用版可回退
k 'if (can('\''skill_version_revert'\'') && x.current !== true) b.push(' 'if (can('\''skill_version_revert'\'')) b.push('
# SV7 現用版可刪
k 'if (can('\''skill_version_delete'\'') && x.current !== true) b.push(V.del === v' 'if (can('\''skill_version_delete'\'')) b.push(V.del === v'
# SV8 刪版一按就刪
k 'b.push(V.del === v ? `<span class="skdel">刪掉 v${v}?不能救回</span>' 'b.push(true ? `<span class="skdel">刪掉 v${v}?不能救回</span>'
# SV9 版本內容沒 esc
k 'const skvShow = (t) => esc(String(t)).replace(' 'const skvShow = (t) => (String(t)).replace('
# SV10 隱形字元沒標
k '(c) => `<mark class="skinv">[U+${c.codePointAt(0).toString(16).toUpperCase()}]</mark>`); // 全用' '(c) => c); // 全用'
# SV11 差異方向反了
k 'else if (L[i + 1][j] >= L[i][j + 1]) all.push(['\''-'\'', A[i++]]); else all.push(['\''+'\'', B[j++]]);' 'else if (L[i + 1][j] >= L[i][j + 1]) all.push(['\''+'\'', A[i++]]); else all.push(['\''-'\'', B[j++]]);'
# SV12 回退沒走驗證
k 'try { const r = await fingerAct(type, { name: n, v }); S.sk.msg' 'try { const r = await act(type, { name: n, v }); S.sk.msg'
# SV13 回退卡沒帶雜湊
k 'hash8: icStr(x.hash8), drop: type === '\''skill_version_revert'\''' 'hash8: '\'''\'', drop: type === '\''skill_version_revert'\'''
# SV14 回退卡沒說會刪最舊
k ': '\''回退會產生新的一版'\'' + (P.drop ? '\'';最舊的 v'\'' + P.drop + '\'' 會刪掉,不能救回'\'' : '\'''\'')]]]; }, //' ': '\''回退會產生新的一版'\'']]]; }, //'
# SV15 存檔卡沒說會刪最舊
k 'if (Number(P.drop) > 0) r[1].push(' 'if (false) r[1].push('
# SV16 存檔沒帶要刪的版
k 'if (dv) S.skPend.drop = Number(dv.v); }' 'if (false) S.skPend.drop = Number(dv.v); }'
# SV17 版本錯誤沒白話
k 'current_kept: '\''現用版不能刪,先回退到別版'\''' 'current_keptx: '\''現用版不能刪,先回退到別版'\'''
# SV18 找不到的版本也送
k 'const x = V.list.find((y) => Number(y.v) === v), cur = skvCur(V); if (!x) return;' 'const x = V.list.find((y) => Number(y.v) === v) || {}, cur = skvCur(V);'
# GI1 沒 act 也掛 git 讀入
k 'if (!d || typeof d.querySelector !== '\''function'\'' || hasAct('\''skill_git_preview'\'') !== true) return;' 'if (!d || typeof d.querySelector !== '\''function'\'') return;'
# GI2 http 也送
k 'if (!/^https:\/\/[^\s/@]+\/\S+$/.test(url)) {' 'if (!/^https?:\/\/[^\s/@]+\/\S+$/.test(url)) {'
# GI3 子資料夾 .. 也送
k 'if (/(^|\/)\.\.(\/|$)/.test(sub)) {' 'if (false) {'
# GI4 子資料夾頭尾斜線沒去
k 'const url = v('\''url'\''), sub = v('\''sub'\'').replace(/^\/+|\/+$/g, '\'''\'');' 'const url = v('\''url'\''), sub = v('\''sub'\'');'
# GI5 預覽全文沒 esc
k '<pre class="skvpre">${skvShow(String(P.skill_md || '\'''\''))}</pre>' '<pre class="skvpre">${String(P.skill_md || '\'''\'')}</pre>'
# GI6 檔名沒 esc
k '`<div class="skgf">${esc(String((f && f.path) || '\'''\''))}' '`<div class="skgf">${(String((f && f.path) || '\'''\''))}'
# GI7 略過的檔沒列
k '${sl ? `<b>略過的檔(${skip.length})</b>${sl}${more(skip.length)}` : '\'''\''}' '${'\'''\''}'
# GI8 腳本沒標
k '${f && f.script ? '\'' · 腳本(不執行)'\'' : '\'''\''}' '${'\'''\''}'
# GI9 加入沒走驗證
k 'const r = await fingerAct('\''skill_git_add'\'', { preview_id: G.p.preview_id });' 'const r = await act('\''skill_git_add'\'', { preview_id: G.p.preview_id });'
# GI10 加入多送了內容
k 'fingerAct('\''skill_git_add'\'', { preview_id: G.p.preview_id })' 'fingerAct('\''skill_git_add'\'', { preview_id: G.p.preview_id, card: G.p.card })'
# GI11 git 錯誤沒白話
k 'url_private: '\''這個網址指到本機或內網,不讀'\''' 'url_privatex: '\''這個網址指到本機或內網,不讀'\'''
# GI12 新增框沒掛 git 讀入
k '    if (isNew) skgMount(d); // 定稿' '    if (false) skgMount(d); // 定稿'
# IC16 卡片樣式沒了
kc '.icard{display:grid;grid-template-columns:repeat(auto-fit,minmax(240px,1fr));' '.icard{display:block;grid-template-columns:repeat(auto-fit,minmax(240px,1fr));'
# IC17 來源小標被撐成整列
kc '.hn .ictag,.hn .icfrom{display:inline-block;width:auto;' '.hn .ictag,.hn .icfrom{display:block;width:auto;'
# IC18 來源網址做成可跳的連結
k '<button type="button" class="k sm2" data-iccopy="${esc(url)}">' '<a href="${esc(url)}" data-iccopy="${esc(url)}">'
# IC19 權限物件沒認
k 'icObj(x) ? (x.known === false ? '\''未知('\'' + String(x.word || '\'''\'') + '\'')'\'' : PW[x.word] || String(x.word || '\'''\''))' 'icObj(x) ? String(x)'
# IC20 refused 沒列
k 'icRefused(C) ? r('\''不能啟用'\'', esc(icRefused(C))) : '\'''\'', r('\''自帶圖示'\'', icSvgRow(C))].join('\'''\'');' ''\'''\'', r('\''自帶圖示'\'', icSvgRow(C))].join('\'''\'');'
# IC22 refused 列上沒講
k 'const rf = icRefused(x.card || { refused: x.refused }), more = (rf ?' 'const rf = '\'''\'', more = (rf ?'
# IC23 front_matter_key 原因沒拆
k 'return m ? '\''開頭有不准的設定 '\'' + m[1] + '\''(會讓技能拿到額外權限)'\'' : IC_REFUSED[r] || r; }' 'return IC_REFUSED[r] || r; }'
# SV19 aibd drop_next 沒照
k 'if (Number(V.dropNext) > 0) return V.list.find(' 'if (false) return V.list.find('
# SV20 容量滿沒白話
k 'versions_full: '\''這份技能的版本總容量滿了' 'versions_fullx: '\''這份技能的版本總容量滿了'
# SV21 存檔卡沒說所有席都讀說明
k 'r[1].push(['\'''\'', '\''說明(description)所有席每次對話開頭都會讀到'\'']); return r; }; }' 'return r; }; }'
# SK37 貼上隱形字元照收
k 'if (SK_INVIS.test(o.text) || (o.desc && SK_INVIS.test(o.desc))) return' 'if (false) return'
# SK38 BOM 不分開頭
k '|(?!^)\uFEFF|' '|\uFEFF|'
# SK39 說明超過 1024 照收
k 'if (o.desc !== undefined && Array.from(o.desc).length > 1024) return' 'if (false) return'
# SK40 零寬連接字沒擋
k '[\u200B-\u200F\u202A-\u202E\u2060-\u2064\u2066-\u2069]|(?!^)' '[\u200B-\u200F\u202A-\u202E\u2066-\u2069]|(?!^)'
# GI13 front_matter_key 沒白話
k 'front_matter_key: '\''開頭有不准的設定(例 allowed-tools、hooks)' 'front_matter_keyx: '\''開頭有不准的設定(例 allowed-tools、hooks)'
# SV22 最後確認版取錯(取最小)
k 'return c.length ? Math.max(...c) : 0; }; // c2f0b' 'return c.length ? Math.min(...c) : 0; }; // c2f0b'
# SV23 confirmed 沒認
k '(x) => x.last_confirmed === true || x.confirmed === true).map(' '(x) => x.last_confirmed === true).map('
# SV24 external 沒講
k 'const ext = V.external ? '\''<div class="apin skrf">' 'const ext = false ? '\''<div class="apin skrf">'
# SV25 回退卡不看 aibd 的 from_v
k 'from = fv || P.from, h8 = fh || P.hash8,' 'from = P.from, h8 = fh || P.hash8,'
# SV26 回退卡不看 aibd 的 hash8
k 'from = fv || P.from, h8 = fh || P.hash8, odd' 'from = fv || P.from, h8 = P.hash8, odd'
# SV27 回退卡不一樣沒警告
k '['\'''\'', odd ? '\''⚠️ 跟頁面上的版本 / 雜湊不一樣(別處剛改過),按取消重新讀'\'' :' '['\'''\'', false ? '\''⚠️ 跟頁面上的版本 / 雜湊不一樣(別處剛改過),按取消重新讀'\'' :'
# SV28 刪版卡不看 aibd 的 hash8
k 'h8 = fh || P.hash8; return ['\''刪除技能 '\''' 'h8 = P.hash8; return ['\''刪除技能 '\'''
# SV29 刪版卡不一樣沒警告
k '['\'''\'', fh && P.hash8 && fh !== P.hash8 ? '\''⚠️ 跟頁面上的雜湊不一樣' '['\'''\'', false ? '\''⚠️ 跟頁面上的雜湊不一樣'
# SV30 version_changed 沒白話
k 'version_changed: '\''這一版的檔案被改過' 'version_changedx: '\''這一版的檔案被改過'
# SV31 current 沒白話
k 'current: '\''這一版已經是現用版,不用回退'\''' 'currentx: '\''這一版已經是現用版,不用回退'\'''
# SV32 存檔沒講新版號 / 刪掉的版
k '+ (r && Number(r.dropped_v) > 0 ? '\'';最舊的 v'\'' + Number(r.dropped_v) + '\'' 已刪掉'\'' : '\'''\'') + skOffSay(wasOn, r) + '\''· 改動不會自動推上共用倉'\''' '+ skOffSay(wasOn, r) + '\''· 改動不會自動推上共用倉'\'''
# IC24 refused card 沒白話
k 'card: '\''開頭 metadata 底下的卡片欄位有不收的字'\'', no_text:' 'cardx: '\''開頭 metadata 底下的卡片欄位有不收的字'\'', no_text:'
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
# SI4 套 img.src 前不再核
k 'if (icImgOk(d)) e.src = '\''data:image/svg+xml;base64,'\'' + d;' 'e.src = '\''data:image/svg+xml;base64,'\'' + d;'
# SI5 圖示資料直接寫進 HTML 字串
k '<img alt="" data-icimg="${esc(key)}" draggable="false"></span>`; } // 本人核准過' '<img alt="" src="data:image/svg+xml;base64,${C.icon_data}" draggable="false"></span>`; } // 本人核准過'
# SI6 核准過也不顯示
k 'if (icImgOk(C.icon_data)) { const key' 'if (false) { const key'
# SI7 沒有 act 也出鈕
k 'const btn = hasAct('\''item_icon_approve'\'') === true && kind && id && sha ?' 'const btn = kind && id && sha ?'
# SI8 沒過檢查的也給鈕
k 'if (typeof C.icon_svg_refused === '\''string'\'') return esc(' 'if (false) return esc('
# SI9 按指紋前不先給人看圖
k 'if (S.icAsk && S.icAsk.key === key && !S.icAsk.prev && first && icImgOk(first.preview)) {' 'if (false) {'
# SI10 預覽圖不核字元集
k '&& !S.icAsk.prev && first && icImgOk(first.preview)) {' '&& !S.icAsk.prev && first) {'
# SI11 預覽圖用完不清
k 'finally { IC_IMG.delete('\''pv:'\'' + key); render(); }' 'finally { render(); }'
# SI12 不帶 sha256(核准不綁這張圖)
k '{ kind, id, sha256: sha }, (t, sec, first)' '{ kind, id }, (t, sec, first)'
# SI14 沒有 act 也送
k 'if (hasAct('\''item_icon_approve'\'') !== true || (kind !== '\''plugin'\''' 'if ((kind !== '\''plugin'\'''
# SI15 icons_full 沒配字
k 'icons_full: '\''核准紀錄太多(超過 1 MB),這次沒存'\''' 'icons_full: '\'''\'''
# SI16 元素放進頁面後不套 img.src
k 'applySty(nd); applyIcImg(nd); }' 'applySty(nd); }'
# SI17 拒絕原因直接丟代號
k ''\''圖裡有不准的元素 '\'' + x.slice(8)' 'x'
# SI18 卡片沒有自帶圖示那一列
k 'esc(icRefused(C))) : '\'''\'', r('\''自帶圖示'\'', icSvgRow(C))].join('\'''\'');' 'esc(icRefused(C))) : '\'''\''].join('\'''\'');'
# SI19 指紋卡標題變成 act 名
k 'String(first.words || (FP_WHAT[type] ? FP_WHAT[type](body || {}, first)[0] : type))' 'String(first.words || type)'
# SI20 點鈕不送
k '{ const b = x.closest('\''[data-icsvg]'\''); if (b) { icSvgAsk(' '{ const b = null; if (b) { icSvgAsk('
# SI21 完成後沒重讀清單
k 'S.icAsk = { key, msg: r && r.nothing ? '\''這張圖已經核准過,照常顯示'\'' : '\''已核准,換上自帶圖示'\'' }; await reload();' 'S.icAsk = { key, msg: r && r.nothing ? '\''這張圖已經核准過,照常顯示'\'' : '\''已核准,換上自帶圖示'\'' };'
# SI22 自帶圖示 img 沒填滿方塊
kc '.icon.img img{width:100%;height:100%;object-fit:contain;display:block}' ''
# SI13 等指紋時可以再按一次
k '|| (S.icAsk && S.icAsk.busy)) return;' ') return;'
# NS1 會加入的檔沒上限
k 'files.slice(0, SKG_MAX).map(' 'files.map('
# NS2 略過的檔沒上限
k 'skip.slice(0, SKG_MAX).map(' 'skip.map('
# NS3 超過上限沒說另幾個
k '${fl}${more(files.length)}' '${fl}'
# NS4 版本清單沒讀完存檔鈕照樣可按
k 'else if (skvWait(E)) {' 'else if (false) {'
# NS5 版本清單沒讀完照樣送
k 'if (skvWait(E)) return; // f163c N4' '// f163c N4'
# NS6 讀版本中不算沒讀完
k '|| S.skv.name !== E.name || S.skv.loading));' '|| S.skv.name !== E.name));'
# NS7 版本清單讀不到不先講
k 'else if (E.mode === '\''edit'\'' && h && S.skv && S.skv.name === E.name && S.skv.err)' 'else if (false)'
# NS8 清單讀回來不重核存檔鈕
k 'render(); if (S.skEd && S.skEd.name === n && typeof skDlgCheck === '\''function'\'') skDlgCheck();' 'render();'
# GP1 宮格沒有欄數鈕
k '${v === '\''grid'\'' ? `<span class="ivsw ivcols"' '${false ? `<span class="ivsw ivcols"'
# GP2 欄數不記
k 'try { localStorage.setItem('\''aib.ws.cols.'\'' + tab, String(n)); }' 'try { }'
# GP3 欄數收壞值
k 'if (!IV_TABS.includes(tab) || !IV_COLS.includes(n)) return;' 'if (!IV_TABS.includes(tab)) return;'
# GP4 手機寬不壓成 2 欄
k 'const ivCols = (tab) => (ivNarrow() ? 2 : ivColsSaved(tab));' 'const ivCols = (tab) => (ivColsSaved(tab));'
# GP5 每頁不照欄數
k 'per = ivGet(tab) === '\''grid'\'' ? ivCols(tab) * IV_ROWS : IV_LIST' 'per = ivGet(tab) === '\''grid'\'' ? 12 : IV_LIST'
# GP6 切篩選不回第 1 頁
k 'let p = !P || P.sub !== sub ? 0 :' 'let p = !P ? 0 :'
# GP7 換欄數不保留第一項
k 'P.per !== per ? Math.floor(P.first / per) : P.p;' 'P.p;'
# GP8 頁碼越界
k 'p = Math.min(Math.max(0, Number(p) || 0), pages - 1);' 'p = Number(p) || 0;'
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
