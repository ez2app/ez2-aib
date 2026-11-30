#!/usr/bin/env bash
# fc7f9 Ez2 主機:貼測試碼卡(ebab8 11-30 15:08)+ r2 網站為主(第四題定稿第 6 / 10 / 11 節,Andy 11-30 23:0x 定案):私鑰不送、四個唯讀動作、網址才畫、方案未載明不猜、不指到終端機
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
# EZ17 登入後台在第 2 / 3 批前就能按
k 'class="go" disabled title=' 'class="go" title='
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
# EZ27 讀不到的備份寫成沒有備份
k '(bk.day === '"'"'none'"'"' ? ezW('"'"'bakNone'"'"') : ezW('"'"'unread'"'"'))' 'ezW('"'"'bakNone'"'"')'
# EZ28 CPU 千分之一核當成百分比
k 'ezW('"'"'cpuCore'"'"', (u.cpu_used / 1000).toFixed(2))' 'Math.round(u.cpu_used) + '"'"'%'"'"''
# EZ29 方案到期日讀不到時寫成方案未載明(兩種字混在一起)
k 'termW = term || (P.term === '"'"'none'"'"' ? ezW('"'"'pNone'"'"') : ezW('"'"'unread'"'"'))' 'termW = term || ezW('"'"'pNone'"'"')'
# EZ30 負數 / 非數字也當用量(CPU -3% 上畫面)
k 'typeof v === '"'"'number'"'"' && isFinite(v) && v >= 0 ? v : null' 'typeof v === '"'"'number'"'"' ? v : null'
# EZ31 用量 80% 不提醒
k 'if (pct >= 80) out.push(' 'if (pct >= 81) out.push('
# EZ32 按了知道了還一直在
k 'const seen = ezSeen(); return out.filter((a) => !seen.has(a.id));' 'return out;'
# EZ33 每次重畫都再浮一次
k 'if (!E.pushed.has(a.id)) { E.pushed.add(a.id);' 'if (true) { E.pushed.add(a.id);'
# EZ34 提醒卡不畫在等你決定、也不算件數
k 'const rd = rdc + ezal;' 'const rd = rdc;'
# EZ35 授權快到期不提醒
k 'left !== null && left >= 0 && left <= 3 && day' 'left !== null && left >= 0 && left <= 2 && day'
# EZ36 動作表標寫入也照送
k 'a.name === name && a.writes === false &&' 'a.name === name &&'
# EZ37 沒有動作表也照送
k 'const ezCan = (h, name) => !!h &&' 'const ezCan = (h, name) => true || !!h &&'
# EZ38 太快(429)當成錯誤
k 'if (ezCodeOf(e) === '"'"'ez2_too_fast'"'"' && n < 3) {' 'if (false) {'
# EZ39 單站送不在名單上的網域
k '(action === '"'"'site'"'"' ? !known : extra !== undefined)' '(action === '"'"'site'"'"' ? !one : extra !== undefined)'
# EZ40 這次沒量寫成連不上
k 'ezW(si.domain ? '"'"'webSkip'"'"' : '"'"'unread'"'"')' 'ezW('"'"'webDown'"'"')'
# EZ41 憑證 14 天內到期不標黃
k 'sslLeft !== null && sslLeft < 14 ?' 'sslLeft !== null && sslLeft < 0 ?'
# EZ42 逾時寫成連不上
k 'w.code === '"'"'timeout'"'"' ? ezW('"'"'webTimeout'"'"') : ezW('"'"'webDown'"'"')' 'ezW('"'"'webDown'"'"')'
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
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-ez2card-fc7f9: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-ez2card-fc7f9: 全咬"
