#!/usr/bin/env bash
# aib-knives: os=unix
# 長文附件(39ac5 12-07,B42 NOTE-long-paste-9ad07-1207、001c4 DESIGN-b42-long-paste r0;Andy「多字變成文件檔?」):
# 貼上超過 8 KB / 200 行、拖 .txt / .md / .html ⇒ 附件塊;送出經 text_put 存進那一席的 附件/,再跟附圖同一條 media 交給席;
# 輸入框不再無聲截斷;沒有 text_put 整封擋下、說清楚;NUL 頁面先去掉。
# Each, broken, turns the_page_is_checked_without_a_browser (apps/web/test/ws-static.test.cjs, b42_*) red.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# P1 門檻放寬成 16 KB
k 'u8len(t) > PASTE_BIG' 'u8len(t) > PASTE_BIG * 2'
# P2 長文照樣貼進輸入框
k 'txtOk(sendKindOf(e.target))) { e.preventDefault(); S.drafts' 'txtOk(sendKindOf(e.target))) { S.drafts'
# P3 aibd 沒有 text_put 也照送
k "if (!ctHas('text_put')) throw new Error(" 'if (false) throw new Error('
# P4 再按送出又存一份
k 'for (const t of CT.txt) if (!t.id) {' 'for (const t of CT.txt) {'
# P5 送出後長文附件沒清
k ' CT.txt = CT.txt.filter((x) => !sentT.includes(x));' ''  # 合 #964 後只清這次送出的那幾份(aeb5c)
# P6 輸入框又無聲截斷
k 'rows="2" placeholder="只對' 'rows="2" maxlength="32768" placeholder="只對'
# P7 超過 32 KB 不改附件(送出被 aibd 擋)
k 'if (typed && u8len(typed) > SEND_MAX' 'if (false && typed && u8len(typed) > SEND_MAX'
# P8 檔名沒跳脫
k "esc(t.name || '貼上的長文')" "(t.name || '貼上的長文')"
# P9 圖和長文分開算上限
k 'if (CT.att.length + CT.txt.length + (CT.fil || []).length >= attMax()) { attOver(1); return false; }' 'if (CT.txt.length >= attMax()) { attOver(1); return false; }'
# P10 拖檔副檔名只比開頭(a.txt.exe 也收)
k 'const TXT_FILE = /\.(txt|md|markdown|html?)$/i;' 'const TXT_FILE = /\.(txt|md|markdown|html?)/i;'
# P11 NUL 沒先去掉(aibd 會 400 text_has_nul)
k "    text = String(text).replace(/\\u0000/g, '');" '    text = String(text);'
# P12 加圖只算圖(先附長文再加圖,長文被默默丟掉;aeb5c REVIEW-b42 M1)
k 'if (ANN.slot == null && CT.att.length + CT.txt.length + (CT.fil || []).length >= attMax()) {' 'if (ANN.slot == null && CT.att.length >= attMax()) {'
# P13 超過 4 個不擋、照截(aeb5c M1)
k "if (CT.att.length + CT.txt.length + (CT.fil || []).length > attMax()) {" 'if (false) {'
# P14 aibd 沒有 text_put 也轉附件(8–32 KB 原本送得出的變送不出;aeb5c M2)
k "const txtOk = (kind) => ctHas('text_put') && kind === 'seat' &&" 'const txtOk = (kind) => kind === '"'"'seat'"'"' &&'
# P15 共同對話 / 討論串 / 舊席也轉附件(附件送不出、字也不在框裡;aeb5c M2)
k "const txtOk = (kind) => ctHas('text_put') && kind === 'seat' &&" "const txtOk = (kind) => ctHas('text_put') &&"
# P16 貼上不看 txtOk
k 'if (t && pasteBig(t) && txtOk(sendKindOf(e.target))) {' 'if (t && pasteBig(t)) {'
# P17 吞掉貼上時沒說剪貼簿還在(aeb5c L2)
k "if (!txtAdd(t, '')) CT.note += '(剪貼簿裡的內容還在)';" "txtAdd(t, '');"
