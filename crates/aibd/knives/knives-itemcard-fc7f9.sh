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
# IC9 非 https 也做成連結
k 'link = /^https:\/\/[^\s"'\''<>]+$/.test(url) ?' 'link = /./.test(url) ?'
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
k 'wants.length ? r('\''想要的權限(沒給)'\'', esc(wants.join('\''、'\''))) : '\'''\''' ''\'''\'''
# SV1 版本鈕不看 act
k 'if (!local && hasAct('\''skill_versions'\'') === true) b.push(`<button type="button" class="k" data-skver=' 'if (!local) b.push(`<button type="button" class="k" data-skver='
# SV2 版本壞列沒濾
k 'const skvOk = (v) => v && Number.isInteger(Number(v.v)) && Number(v.v) > 0;' 'const skvOk = (v) => true;'
# SV3 台北時間錯
k 'new Date((x + 8 * 3600) * 1000)' 'new Date((x) * 1000)'
# SV4 滿 10 版沒講
k 'if (!V || !Array.isArray(V.list) || V.list.length < V.max) return null;' 'return null;'
# SV5 滿 10 版會擠掉現用版
k 'const old = V.list.filter((x) => x.current !== true).sort(' 'const old = V.list.filter((x) => true).sort('
# SV6 現用版可回退
k 'if (can('\''skill_version_revert'\'') && x.current !== true) b.push(' 'if (can('\''skill_version_revert'\'')) b.push('
# SV7 現用版可刪
k 'if (can('\''skill_version_delete'\'') && x.current !== true) b.push(V.del === v' 'if (can('\''skill_version_delete'\'')) b.push(V.del === v'
# SV8 刪版一按就刪
k 'b.push(V.del === v ? `<span class="skdel">刪掉 v${v}?不能救回</span>' 'b.push(true ? `<span class="skdel">刪掉 v${v}?不能救回</span>'
# SV9 版本內容沒 esc
k 'const skvShow = (t) => esc(String(t)).replace(' 'const skvShow = (t) => (String(t)).replace('
# SV10 隱形字元沒標
k '(c) => `<mark class="skinv">[U+${c.codePointAt(0).toString(16).toUpperCase()}]</mark>`);' '(c) => c);'
# SV11 差異方向反了
k 'else if (L[i + 1][j] >= L[i][j + 1]) out.push(['\''-'\'', A[i++]]); else out.push(['\''+'\'', B[j++]]);' 'else if (L[i + 1][j] >= L[i][j + 1]) out.push(['\''+'\'', A[i++]]); else out.push(['\''-'\'', B[j++]]);'
# SV12 回退沒走驗證
k 'try { const r = await fingerAct(type, { name: n, v }); S.sk.msg' 'try { const r = await act(type, { name: n, v }); S.sk.msg'
# SV13 回退卡沒帶雜湊
k 'hash8: icStr(x.hash8), drop: type === '\''skill_version_revert'\''' 'hash8: '\'''\'', drop: type === '\''skill_version_revert'\'''
# SV14 回退卡沒說會刪最舊
k '['\'''\'', '\''回退會產生新的一版'\'' + (P.drop ? '\'';最舊的 v'\'' + P.drop + '\'' 會刪掉,不能救回'\'' : '\'''\'')]' '['\'''\'', '\''回退會產生新的一版'\'']'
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
k '${sl ? `<b>略過的檔(${skip.length})</b>${sl}` : '\'''\''}' '${'\'''\''}'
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
