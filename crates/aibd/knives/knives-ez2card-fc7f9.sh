#!/usr/bin/env bash
# aib-knives: os=unix
# fc7f9 Ez2 主機:貼測試碼卡(ebab8 11-30 15:08)+ r2 網站為主(第四題定稿第 6 / 10 / 11 節,Andy 11-30 23:0x 定案)+ 三面板設計稿 r2 定稿(Andy 12-02 00:48:每站即時用量、兩分頁、免密登入、用 AI 改這個站、80 / 95):私鑰不送、四個唯讀動作、網址才畫、方案未載明不猜、不指到終端機
# k / kc broken turn the_page_is_checked_without_a_browser (ws-static) red.
# 1/2:EZ1–EZ52。EZ53 起在 knives-ez2card-b-fc7f9.sh(一支 1372 s 對 1800 s 上限，拆兩支，不調上限;5b560 12-08)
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
# EZ6 none 當成 0 畫(未載明寫成數字)
k 'const ezVal = (v, fmt, none) => (ezNum(v) !== null ? fmt(v) : v === '"'"'none'"'"' ? none : ezW('"'"'unread'"'"'));' 'const ezVal = (v, fmt, none) => (ezNum(v) !== null ? fmt(v) : fmt(0));'
# EZ7 網站列不核網址(容器代號 / 標記會上畫面)
k 'domain: ezDom(x.domain), health' 'domain: String(x.domain || '"'"''"'"'), health'
# EZ8 唯讀動作不核名單
k 'if (!EZ_READ.includes(action) || ' 'if (false || '
# EZ9 清單收任何列
k 'r.hosts.filter(ezOk)' 'r.hosts.filter(Boolean)'
# EZ10 過期的卡鈕還能按
k 'dead = gone || noway;' 'dead = gone;'
# EZ11 移除不先問
k 'else if (k === '"'"'del'"'"') { E.menu = '"'"''"'"'; E.del = id; render(); }' 'else if (k === '"'"'del'"'"') { E.menu = '"'"''"'"'; await ezRemove(id); }'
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
# EZ17 免密登入在第 2 / 3 批前就能按
k 'const soon = (w) => `<button type="button" class="k ezsoon" disabled title=' 'const soon = (w) => `<button type="button" class="k ezsoon" title='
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
# EZ25 網站列高回到 21px
kc '.ezli{display:flex;align-items:center;gap:8px;width:100%;min-height:40px;' '.ezli{display:flex;align-items:center;gap:8px;width:100%;min-height:21px;'
# EZ26 太長的貼上也送
k 'return t.length <= 4096 &&' 'return t.length <= 8192 &&'
# EZ27 點開一列又去讀備份(設計稿 r2:點開只多按鈕列)
k 'if (R.open && !(R.got || {}).usage) await ezRead(id, '"'"'usage'"'"'); }' 'if (R.open) await ezRead(id, '"'"'backup'"'"'); }'
# EZ28 CPU 千分之一核當成百分比
k 'ezW('"'"'cpuCore'"'"', (u.cpu_used / 1000).toFixed(2))' 'Math.round(u.cpu_used) + '"'"'%'"'"''
# EZ29 方案到期日讀不到時寫成尚未設定(兩種字混在一起)
k ': P.term === '"'"'none'"'"' ? ezW('"'"'pUnset'"'"') : ezW('"'"'unread'"'"');' ': ezW('"'"'pUnset'"'"');'
# EZ30 負數 / 非數字也當用量(CPU -3% 上畫面)
k 'typeof v === '"'"'number'"'"' && isFinite(v) && v >= 0 ? v : null' 'typeof v === '"'"'number'"'"' ? v : null'
# EZ31 用量 80% 不提醒
k 'if (pct >= 80) { out.push(' 'if (pct >= 81) { out.push('
# EZ32 按了知道了還一直在
k 'const seen = ezSeen(); return out.filter((a) => !seen.has(a.id));' 'return out;'
# EZ33 每次重畫都再浮一次
k 'if (!E.pushed.has(a.id)) { E.pushed.add(a.id);' 'if (true) { E.pushed.add(a.id);'
# EZ34 提醒卡不畫在等你決定、也不算件數
k 'const top1 = rdc + ezal ? 1 : 0;' 'const top1 = rdc ? 1 : 0;'
# EZ35 授權快到期不提醒
k 'left !== null && left >= 0 && left <= 3 && day' 'left !== null && left >= 0 && left <= 2 && day'
# EZ36 動作表標寫入也照送
k 'a.name === name && a.writes === false &&' 'a.name === name &&'
# EZ37 沒有動作表也照送
k 'const ezCan = (h, name) => !!h &&' 'const ezCan = (h, name) => true || !!h &&'
# EZ38 太快(429)當成錯誤
k 'if (ezCodeOf(e) === '"'"'ez2_too_fast'"'"' && n < 3) {' 'if (false) {'
# EZ39 單站送不在名單上的網域
k '(EZ_SITE_ARG.includes(action) ? !known : extra !== undefined)' '(EZ_SITE_ARG.includes(action) ? !one : extra !== undefined)'
# EZ40 用量 95% 不變紅(Andy 00:48 門檻 80 / 95)
k 'const ezLv = (pct) => (pct >= 95 ? ' 'const ezLv = (pct) => (pct >= 96 ? '
# EZ41 用量 80% 不變黃
k ': pct >= 80 ? '"'"' warn'"'"' : '"'"''"'"');' ': pct >= 81 ? '"'"' warn'"'"' : '"'"''"'"');'
# EZ42 站碼不合也畫「用 AI 改這個站」(08de5 樣式)
k '!dead && typeof ssCode === '"'"'function'"'"' && ssCode(s.site_code) ?' '!dead && typeof ssCode === '"'"'function'"'"' ?'
# EZ43 讀不到的磁碟當 0 加進合計(f163c M1)
k 'if (v === null) unread++; else known += v;' 'known += v || 0;'
# EZ44 合計不寫至少
k 'const ezSumW = (S) => (S.unread ? ' 'const ezSumW = (S) => (false ? '
# EZ45 浮動那則沒帶 id(f163c L2)
k 'ntPush({ kind: '"'"'ez'"'"', id: a.id, title:' 'ntPush({ kind: '"'"'ez'"'"', title:'
# EZ46 按知道了不收浮動那則(f163c L2)
k 'if (typeof ntDropId === '"'"'function'"'"') ntDropId(v); }' ' }'
# EZ47 列上狀態看不出是主機(f163c L1)
k 'stRun: '"'"'主機運作中'"'"'' 'stRun: '"'"'執行中'"'"''
# EZ48 動作表在最上層時不發給每一台(c2f0b 6a6e0367c3)
k '.map((h) => (Array.isArray(h.actions) || !A ? h : Object.assign({}, h, { actions: A }))) : [];' ' : [];'
# EZ49 列上讀不到的用量寫成 0
k 'const ezPair = (u, c, gb = ezGB) => (ezNum(u) === null ? ezW('"'"'unread'"'"') :' 'const ezPair = (u, c, gb = ezGB) => (ezNum(u) === null ? '"'"'0.0 GB'"'"' :'
# EZ50 沒上限 / 讀不到也畫填色條
k 'const ezBar = (pct) => (pct === null ? '"'"'<div class="ezbar"></div>'"'"' :' 'const ezBar = (pct) => (pct === null ? '"'"'<div class="ezbar"><i class="p0"></i></div>'"'"' :'
# EZ51 點開不畫「用 AI 改這個站」的說明小字(Andy 00:45)
k '<div class="ezhelp">${esc(ezW(s.health === '"'"'stopped'"'"' ? '"'"'siteAiOff'"'"' : '"'"'aiEditH'"'"'))}</div>' ''
# EZ52 記憶體 / CPU 上限沒送值時寫死數字(Andy 01:06:不准頁面寫死 8 / 16)
k 'const capOf = (v, fmt) => (ezNum(v) ? fmt(v) : ' 'const capOf = (v, fmt) => (true ? fmt(16 * 2 ** 30) : '
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-ez2card-fc7f9: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-ez2card-fc7f9: 全咬"
