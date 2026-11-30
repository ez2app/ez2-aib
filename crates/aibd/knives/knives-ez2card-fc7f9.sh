#!/usr/bin/env bash
# fc7f9 Ez2 主機:貼測試碼卡(ebab8 11-30 15:08;IFACE-page-ez2-testcode-fc7f9):只顯示代號、三個唯讀動作、私鑰不送、不指到終端機
# k / kc broken turn the_page_is_checked_without_a_browser (ws-static) red.
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.js: $1" >&2; }; }
kc() { python3 -I scripts/knife.py apps/web/dist/ws.css "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.css: $1" >&2; }; }
# EZ1 沒有這個動作也畫入口
k 'hasAct('\''ez2_host_add'\'') !== true) return '\'''\'';' 'false) return '\'''\'';'
# EZ2 私鑰照樣送出
k 'if (ezPriv(E.code)) {' 'if (false) {'
# EZ3 不是憑證也送
k 'if (!code) { E.msg = { bad: true, text: ezErr('\''ez2_code_shape'\'') }; return render(); }' ''
# EZ4 加成功不清掉貼的碼
k 'E.code = '\'''\''; E.form = false;' 'E.form = false;'
# EZ5 原文錯誤直接顯示
k 'const ezWhy = (e) => ezErr(ezCodeOf(e));' 'const ezWhy = (e) => String((e && e.code) || '\'''\'');'
# EZ6 輸出不遮 IPv4
k '.replace(/\b\d{1,3}(?:\.\d{1,3}){3}\b/g, '\''〔…〕'\'')' ''
# EZ7 輸出不跳脫
k '${esc(R.text || ezW('\''empty'\''))}' '${R.text || ezW('\''empty'\'')}'
# EZ8 容器代號不核形狀就送
k 'if (!/^[a-z2-7]{8}$/.test(ct)) {' 'if (!ct) {'
# EZ9 清單收任何列
k 'r.hosts.filter(ezOk)' 'r.hosts.filter(Boolean)'
# EZ10 過期的卡鈕還能按
k 'dead = gone || noway;' 'dead = gone;'
# EZ11 拿掉不先問
k 'else if (k === '\''del'\'') { E.del = id; render(); }' 'else if (k === '\''del'\'') await ezRemove(id);'
# EZ12 沒接進主機區
k 'if (typeof ezHtml === '\''function'\'') m.th += ezHtml();' ''
# EZ13 按鈕沒接
k 'if (x.closest('\''[data-ez]'\'') && await ezClick(x)) return;' ''
# EZ14 打到一半重畫就掉
k 'S.ez[e.target.dataset.ezf] = e.target.value; return;' 'return;'
# EZ15 頁面又自己把碼接成一行(原文沒交 aibd)
k "startsWith('ssh-ed25519-cert-v01@openssh.com') ? t : '';" "startsWith('ssh-ed25519-cert-v01@openssh.com') ? t.split(/\\s+/).slice(0, 2).join(' ') : '';"
# EZ16 打開貼碼框不備鑰匙
k 'if (hasAct('\''ez2_host_key'\'') !== true) return;' 'return;'
# EZ17 動作名照舊寫法送
k 'ct_status: '\''ct-status'\'', disk' 'ct_status: '\''ct_status'\'', disk'
# EZ18 私鑰按加入前還留在框裡
k 'if (typeof ezTyped === '\''function'\'' && ezTyped(e.target)) return; ' ''
# EZ19 PuTTY 私鑰不認得
k '|PuTTY-User-Key-File|Private-Lines' ''
# EZ20 清了值卻沒清框
k 'el.value = '\'''\''; const E' 'const E'
# EZ21 沒登記指紋顯示成沒有成功
k 'owner_check_finger_not_enrolled: '\''owner_check_unavailable'\'', ' ''
# EZ22 移除寫得像要本人確認
k 'const r = await act('\''ez2_host_remove'\'', { id });' 'const r = await fingerAct('\''ez2_host_remove'\'', { id });'
# EZ23 有 Ez2 主機卡還寫「還沒有登記伺服器」
k 'F || H.list === null || ezAny ?' 'F || H.list === null ?'
# EZ24 指引遮罩蓋住 Ez2 主機區
k 'if (r && r.width && r.height) holes.push(gRect(r, 4));' ''
# EZ25 鈕高回到 21px
kc '.ezbox .k,.ezbox .go{min-height:44px;' '.ezbox .k,.ezbox .go{min-height:21px;'
# EZ26 太長的貼上也送
k 'return t.length <= 4096 &&' 'return t.length <= 8192 &&'
# EZ27 用量不出總和那一行
k "if (action === 'disk') R.disk = ezDisk(r.disk);" ''
# EZ28 上限沒給時寫成一個數字
k "d.cap === null ? ezW('dCapNone') :" "d.cap === null ? ezW('dCap', ezGB(0)) :"
# EZ29 讀不到的台數不說
k ".concat(d.unknown > 0 ? [ezW('dUnk', d.unknown)] : [])" ''
# EZ30 負數 / 非整數也當用量
k "Number.isSafeInteger(v) && v >= 0 ? v : null" "typeof v === 'number' ? v : null"
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-ez2card-fc7f9: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-ez2card-fc7f9: 全咬"
