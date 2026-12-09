#!/usr/bin/env bash
# aib-knives: os=unix
# fc7f9 統一資訊卡 + Skill 版本歷史 + 從 git 讀入骨架(DECISION-itemcard-council-ebab8-1128 r1 §一 §六 §八;IFACE-itemcard-page-fc7f9-1128)
# 第 2 份(11-29 pv10 #904:一檔超過 crate knives 的時限,依序切開;刀的內容與順序不變)
# k / kc broken turn the_page_is_checked_without_a_browser (ws-static) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
kc() { python3 -I scripts/knife.py apps/web/dist/ws.css "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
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
