#!/usr/bin/env bash
# aib-knives: os=unix
# 訊息內文的 markdown 顯示(9ad07 12-15,Andy「對話中顯示的是 markdown 語法」;ws.js mdHtml、r40 泡泡 window.__aibMd):
# 先整段 esc 再轉、原文的字不變成標籤或屬性、只用 class;套在單席、共同對話、r40 泡泡、討論串,預覽與輸入框不轉。
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs, md_*) red.
# os=unix: page_static runs node (Windows not_yet_windows_verified).
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kf() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
W=apps/web/dist/ws.js
# MD1 沒先 esc 就轉(reason: sf_lazy_open_renders_full —— 那支用真的 mdHtml 畫有 <b> 的全文,比 md_no_raw_tag 先紅)
kf apps/web/dist/ws.js "const mdHtml = (src) => mdBlocks(esc(src).replace(" "const mdHtml = (src) => mdBlocks(String(src == null ? '' : src).replace("
# MD2 行內碼把跳脫還原(reason: md_no_raw_tag)
kf apps/web/dist/ws.js '`<code class="md-c">${p.slice(1, -1)}</code>`' '`<code class="md-c">${p.slice(1, -1).replace(/&lt;/g, "<").replace(/&gt;/g, ">")}</code>`'
# MD3 ``` 區塊把跳脫還原(reason: md_no_raw_tag)
kf apps/web/dist/ws.js '<pre class="md-pre"><code>${code.join('"'"'\n'"'"')}</code></pre>' '<pre class="md-pre"><code>${code.join('"'"'\n'"'"').replace(/&lt;/g, "<")}</code></pre>'
# MD4 連結做成可點的 <a>(reason: md_heading_trim —— 那條也驗連結只留字，比 md_link_text_only 先跑)
kf apps/web/dist/ws.js "[^()\s]{0,2048}\)/gi, '\$1')" "[^()\s]{0,2048}\)/gi, '<a class=\"md-a\">\$1</a>')"
# MD5 粗體沒轉(reason: md_bold_escapes)
kf apps/web/dist/ws.js '(/\s$/.test(b) ? m : `<b class="md-b">${b}</b>`)' '(/\s$/.test(b) ? m : m)'
# MD6 行內碼排在粗體之後才切(碼裡的 ** 被轉)(reason: md_code_before_bold)
kf apps/web/dist/ws.js "const mdInline = (s) => s.split(/(\`[^\`\n]+\`)/)" "const mdInline = (s) => s.replace(/\*\*(?=\S)(.+?)\*\*/g, '<b class=\"md-b\">\$1</b>').split(/(\`[^\`\n]+\`)/)"
# MD7 標題沒轉(reason: md_heading_trim —— 比 md_heading 先跑)
kf apps/web/dist/ws.js '      if (hd && ht) { seg.push(' '      if (hd && ht && false) { seg.push('
# MD8 清單沒轉(reason: md_ul)
kf apps/web/dist/ws.js '      if (MD_UL.test(ln) || MD_OL.test(ln)) {' '      if ((MD_UL.test(ln) || MD_OL.test(ln)) && false) {'
# MD9 編號清單不照起始數字(reason: md_ol)
kf apps/web/dist/ws.js "\${num !== 1 ? \` start=\"\${num}\"\` : ''}" "\${num !== 1 ? '' : ''}"
# MD10 區塊之間多塞換行(pre-wrap 會多出空行)(reason: md_fence)
kf apps/web/dist/ws.js "out += (k && !g.b && !seg[k - 1].b ? '\n' : '') + g.h;" "out += (k ? '\n' : '') + g.h;"
# MD11 單席輸出卡改回純 esc(reason: md_seat_out)
kf apps/web/dist/ws.js '<div class="body">${mdHtml(text)}</div>' '<div class="body">${esc(text)}</div>'
# MD12 共同對話改回純 esc(reason: md_shared_thread)
kf apps/web/dist/ws.js "const body = typeof txt === 'string' ? mdHtml(txt) :" "const body = typeof txt === 'string' ? esc(txt) :"
# MD13 單席預覽列也轉(預覽要純文字)(reason: md_preview_and_input_plain)
kf apps/web/dist/ws.js '<span class="msg-pv">${esc(String(text).replace(' '<span class="msg-pv">${mdHtml(String(text).replace('
# MD14 r40 泡泡不走 markdown(reason: md_r40_bubble)
kf apps/web/dist/r40/chat-group40.js 'const body=(t)=>{let h=(window.__aibMd||E)(t).replace(ALLG,' 'const body=(t)=>{let h=E(t).replace(ALLG,'
# MD15 r40 搬法少了 C14(重搬會把泡泡改回去)(reason: md_r40_bubble)
kf apps/web/tools/r40-chat.mjs "\"const body=(t)=>{let h=(window.__aibMd||E)(t).replace(ALLG,\", 'C14'" "\"const body=(t)=>{let h=E(t).replace(ALLG,\", 'C14'"
# MD16 樣式少了 class(reason: md_css_classes)
kf apps/web/dist/ws.css '.md-b{font-weight:700}' '.md-x{font-weight:700}'
# MD17 轉出來的字帶 inline style(CSP 擋)(reason: page_csp_inline_style —— 既有的 CSP 守門先紅)
kf apps/web/dist/ws.js '`<div class="md-h md-h${Math.min(hd[1].length, 4)}">' '`<div class="md-h md-h${Math.min(hd[1].length, 4)}" style="">'
# MD18 標題換回會回溯的正規式(afb95 L1)(reason: md_no_slow_line)
kf apps/web/dist/ws.js '      const hd = /^(#{1,6})\s+(.*)$/.exec(ln);' '      const hd = /^(#{1,6})\s+(.+?)\s*#*\s*$/.exec(ln);'
# MD19 連結字數不設上限、也不排除 [(afb95 M1)(reason: md_no_slow_line)
kf apps/web/dist/ws.js '    .replace(/\[([^[\]\n]{1,200})\]\(' '    .replace(/\[([^\]\n]+)\]\('
# MD20 沒收尾的 ``` 也吃掉後面整則(afb95 N1)(reason: md_fence_unclosed)
kf apps/web/dist/ws.js '      if (/^\s*```/.test(ln) && lastClose > i) {' '      if (/^\s*```/.test(ln) && lastClose > -2) {'
# MD21 標題結尾的 # 沒去掉(reason: md_heading_trim)
kf apps/web/dist/ws.js "      while (ht.endsWith('#')) ht = ht.slice(0, -1);" "      while (ht.endsWith('#') && false) ht = ht.slice(0, -1);"
# MD22 表格不轉(Andy 12-18)(reason: md_table)
kf apps/web/dist/ws.js '      const al = mdTable(ln, L[i + 1]);' '      const al = null;'
# MD23 格數不一樣也當表格(reason: md_table_only_when_it_is)
kf apps/web/dist/ws.js ' || mdCells(hd).length !== d.length) return null;' ') return null;'
# MD24 多出來的格丟掉(reason: md_table_no_text_lost)
kf apps/web/dist/ws.js "c.push(c.splice(n - 1).join(' | '));" "c.splice(n);"
# MD25 格裡的字把跳脫還原(reason: md_no_raw_tag)
kf apps/web/dist/ws.js "|&lt;br ?\/?&gt;/gi, (m, c) => c || '<br>')" "|&lt;/gi, (m, c) => c || '<')"
# MD26 靠右 / 置中沒照冒號(reason: md_table_align)
kf apps/web/dist/ws.js "return d.map((x) => (x.endsWith(':') ?" "return d.map((x) => (x.endsWith('!') ?"
# MD27 清單沒有層次(reason: md_list_nested)
kf apps/web/dist/ws.js '(ind >= top.ind + 2 && st.length < 6)' '(ind >= top.ind + 99 && st.length < 6)'
# MD28 分隔線照原樣露出(reason: md_hr)
kf apps/web/dist/ws.js '      if (MD_HR.test(ln)) { seg.push(' '      if (MD_HR.test(ln) && false) { seg.push('
# MD29 萬用字元被當斜體(reason: md_stars_that_are_not_italic)
kf apps/web/dist/ws.js '\*([^\s*<./][^*\n<]{0,400})\*(?![\w*/.-])/g' '\*([^\s*<][^*\n<]{0,400})\*/g'
# MD30 引用不轉(reason: md_quote)
kf apps/web/dist/ws.js '      if (depth < 3 && MD_Q.test(ln)) {' '      if (depth < 0 && MD_Q.test(ln)) {'
# MD31 真人自己那一則的表頭照舊用深底(aeb5c M1)(reason: md_own_bubble_header)
kf apps/web/dist/ws.css '.me .md-c,.me .md-pre,.me .md-t th{background:' '.me .md-c,.me .md-pre{background:'
# MD32 年份開頭的句子變清單(reason: md_year_is_not_a_list)
kf apps/web/dist/ws.js 'MD_OL = /^\s*(\d{1,3})' 'MD_OL = /^\s*(\d{1,9})'
# MD33 行內碼裡的 | 也切格(reason: md_table_code_cell)
kf apps/web/dist/ws.js "      if (e > 0) { c += t.slice(k, e + 1)" "      if (e > t.length) { c += t.slice(k, e + 1)"
# MD36 空白行又去試每條規則、走行內轉換,一大段空行比 r44 慢約 2 倍(9ad07 r46 Windows 實量 listGap@32768 28 → 50–60 ms;reason: r46_md_blank_line_shortcut)
kf apps/web/dist/ws.js '      if (!ln.trim()) { seg.push({ b: false, h: ln }); i++; continue; }' '      if (false) { seg.push({ b: false, h: ln }); i++; continue; }'
echo "knives-md-render: 全咬"
