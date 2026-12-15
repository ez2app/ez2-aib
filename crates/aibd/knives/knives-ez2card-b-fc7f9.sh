#!/usr/bin/env bash
# aib-knives: os=unix
# fc7f9 Ez2 主機:貼測試碼卡(ebab8 11-30 15:08)+ r2 網站為主(第四題定稿第 6 / 10 / 11 節,Andy 11-30 23:0x 定案)+ 三面板設計稿 r2 定稿(Andy 12-02 00:48:每站即時用量、兩分頁、免密登入、用 AI 改這個站、80 / 95):私鑰不送、四個唯讀動作、網址才畫、方案未載明不猜、不指到終端機
# k / kc broken turn the_page_is_checked_without_a_browser (ws-static) red.
# 2/2:EZ53 起。EZ1–EZ52 在 knives-ez2card-fc7f9.sh(同上拆法)
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.js: $1" >&2; }; }
kc() { python3 -I scripts/knife.py apps/web/dist/ws.css "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.css: $1" >&2; }; }
# EZ53 用量一列都沒讀到時寫 0.0 GB(08de5 01:58:讀不到不是 0)
k 'const noUse = !zeroSites && !(((R.got || {}).usage || {}).usage || []).some((u) => u && ezDom(u.domain));' 'const noUse = false;'
# EZ54 沒有網站時不說一句
k ': `<div class="apn ezno">${esc(ezW('"'"'noSites'"'"'))}</div>`}' ': '"'"''"'"'}'
# EZ55 用量還在讀時就寫讀不到(f163c N1)
k '${ezW((R.ld || {}).usage ? '"'"'loading'"'"' : '"'"'unread'"'"')} / ' '${ezW('"'"'unread'"'"')} / '
# EZ56 永久刪除鈕在運作中的站也畫(Andy 02:10 只在已停止站列)
k '${s.health === '"'"'stopped'"'"' ? (ezCanRemove(h, s)' '${true ? (ezCanRemove(h, s)'
# EZ57 aibd plan_of 的 null 行一律寫讀不到(08de5 a546ea9c33 方案其他欄讀得到 = 尚未設定)
k '|| (v === null && planRead) ? ezW('"'"'pUnset'"'"')' '? ezW('"'"'pUnset'"'"')'
# EZ58 0 個站也寫讀不到(ebab8 02:11 定 0 GB)
k 'const zeroSites = Array.isArray(' 'const zeroSites = false && Array.isArray('
# EZ59 owner + zones 不畫開站鈕(ebab8 02:11 頁面側)
k '|| (h.role === '"'"'owner'"'"' && Array.isArray(h.site_ops.zones) && h.site_ops.zones.length > 0)' '|| false'
# EZ60 方案兩格沒標方案(c2f0b N1:每站 1 GB / 2 核,方案合計 16 GB / 8 核)
k 'pMem: '"'"'方案記憶體上限'"'"', pCpu: '"'"'方案 CPU 上限'"'"'' 'pMem: '"'"'記憶體上限'"'"', pCpu: '"'"'CPU 上限'"'"''
# EZ61 gate 拒絕照一般錯誤寫(3e53b:要寫主機還沒開放開站)
k 'L.err = L.code === '"'"'ez2_refused'"'"' ? ezW('"'"'siteRefused'"'"') : (mode === '"'"'remove'"'"'' 'L.err = (mode === '"'"'remove'"'"''
# EZ62 封存打錯網域也送指紋(3e53b SPEC P2)
k '&& String(L.archdom || '"'"''"'"').trim().toLowerCase() !== ' '&& false && String(L.archdom || '"'"''"'"').trim().toLowerCase() !== '
# EZ63 開站 Hello 前沒寫要做什麼(3e53b SPEC 殘餘)
k ': `${hello}<span class="ptact ezgo">' ': `<span class="ptact ezgo">'
# EZ64 封存沒有網域輸入框(3e53b SPEC P2)
k 'data-ezlc="archdom"' 'data-ezlc="x"'
# EZ65 套用時 gate 拒絕照一般錯誤寫(f163c N1)
k 'L.err = L.code === '"'"'ez2_refused'"'"' ? ezW('"'"'siteRefused'"'"') + '"'"' '"'"' + ezW('"'"'siteRefusedKey'"'"') : (L.mode === '"'"'remove'"'"'' 'L.err = (L.mode === '"'"'remove'"'"''
# EZ66 方案資料舊了也不重讀(ebab8 02:27:Andy 看到換表前的舊方案)
k '> 60e3) delete R.got.plan;' '> 60e3) void 0;'
# EZ67 目前方案比對分大小寫(表寫 pro 就不亮)
k 'nm.toLowerCase() === t.toLowerCase()' 'nm === t'
# EZ68 方案頁不列五個方案(Andy 02:30)
k '</b>${ezTiersHtml(nm)}' '</b>'
# EZ69 輪詢撞 429 就停(08de5 03:38)
k 'if (ezCodeOf(e) === '"'"'ez2_too_fast'"'"') continue; throw e;' 'throw e;'
# EZ70 apply 後不算同卡間隔
# (第二輪合併 08de5:ae921 golive 也有同一段 ⇒ 錨帶 L.confirm2 只認 apply 那處)
k 'L.confirm2 = false; ezLcSaveOp(id, op); R.at = Date.now();' 'L.confirm2 = false; ezLcSaveOp(id, op);'
# EZ71 輪詢上限縮回 3 分(3e53b N1)
k 'Date.now() - t0 < 900e3;) {' 'Date.now() - t0 < 180e3;) {'
# EZ72 forbidden 不照 reason 說(ebab8 03:4x)
k ': ezLcForbid(e) || ezWhy(e)); } // 套用時' ': ezWhy(e)); } // 套用時'
# EZ73 Hello 上限時間不驗格式就塞進字
k '/^\d{1,2}:\d{2}(:\d{2})?$/.test(B.retry_hms) ? ezW(' ' B.retry_hms ? ezW('
# EZ74 鑰匙壞時又回泛稱沒有權限(f163c L2)
k 'if (B.reason === '"'"'owner_check_unavailable'"'"') return ezW('"'"'siteOwnerOff'"'"');' ''
# EZ75 計畫有效期又只寫日期(Andy 12-02 04:2x)
k 'esc(ezW('"'"'siteExp'"'"', ezAt(L.plan.expires_at)' 'esc(ezW('"'"'siteExp'"'"', ezDay(L.plan.expires_at)'
# EZ76 套用時被拒不提鑰匙沒登記(Andy 12-02 04:3x Mac 被拒)
k 'ezW('"'"'siteRefused'"'"') + '"'"' '"'"' + ezW('"'"'siteRefusedKey'"'"') : (L.mode' 'ezW('"'"'siteRefused'"'"') : (L.mode'
# EZ77 running 站也能按永久刪除(只看 can_remove)
k 's.health === '"'"'stopped'"'"' && s.can_remove === true)' 's.can_remove === true)'
# EZ78 不看主機給的 can_remove(寫死開關,主機還沒有刪除功能也出鈕;3e53b)
k 'stopped'"'"' && s.can_remove === true);' 'stopped'"'"');'
# EZ79 aibd 沒有 remove act 也出鈕
k 'const ezCanRemove = (h, s) => hasAct('"'"'ez2_site_remove_plan'"'"') === true && ' 'const ezCanRemove = (h, s) => '
# EZ80 網域沒打完也送指紋
k 'if (L.mode === '"'"'remove'"'"' && !ezRmTyped(L)) {' 'if (false) {'
# EZ81 確認鈕沒打完網域也亮
k '${L.busy || !ezRmTyped(L) ? '"'"' disabled'"'"' : '"'"''"'"'}' '${L.busy ? '"'"' disabled'"'"' : '"'"''"'"'}'
# EZ82 套用不走 fingerAct
k 'const r = await fingerAct('"'"'ez2_site_lifecycle_apply'"'"',' 'const r = await act('"'"'ez2_site_lifecycle_apply'"'"','
# EZ83 不認得的碼原樣印
k 'const ezRmErr = (c) => ezRmW(c) || ezRmT('"'"'_'"'"');' 'const ezRmErr = (c) => ezRmW(c) || String(c);'
# EZ84 刪除停半路寫成功
k 'ezW('"'"'siteRmHalf'"'"', op.operation_id, ezRmStep(op.code))' 'ezW('"'"'siteRemoved'"'"', op.domain)'
# EZ85 開站 / 封存 / 刪除後不重讀用量(Andy 04:33 / 04:35)
k '{ delete R.got.sites; delete R.got.usage; }' '{ delete R.got.sites; }'
# EZ86 apply 直接回的 code 沒帶進結果
k 'code: typeof r.code === '"'"'string'"'"' ? r.code : undefined, ' ''
# EZ87 已停止的站「用 AI 改這個站」還能按(ebab8 05:36 A)
k 'const ai = bind ? '"'"''"'"' : s.health === '"'"'stopped'"'"' ?' 'const ai = bind ? '"'"''"'"' : false ?'
# EZ88 已停止站的說明字還在教怎麼用 AI 改(ebab8 05:27)
k 'ezW(s.health === '"'"'stopped'"'"' ? '"'"'siteAiOff'"'"' : '"'"'aiEditH'"'"')' 'ezW('"'"'aiEditH'"'"')'
# EZ89 本人確認字不照平台(Mac 只說 Touch ID、Windows 只說 Windows Hello;ebab8 05:27)
k 'ezPlat(EZ_W[ezLang()][k]' '(EZ_W[ezLang()][k]'
# EZ90 worker_not_started 也寫成「沒有刪完」(6770f c7dc834d85:這時站沒被動到)
k 'op.code === '"'"'worker_not_started'"'"' ? ezW('"'"'siteRmNoStart'"'"', op.operation_id) :' 'false ? 0 :'
# EZ92 上線鈕不看主機每站的 can_golive(ebab8 12:20 / 6770f golive_not_ready)
k 'ezDom(x.domain) === ezDom(dom) && x.can_golive === true);' 'ezDom(x.domain) === ezDom(dom));'
# EZ93 沒有主機 yes 也照送上線
k 'if (!L || !D || L.busy || !ezCanGo(R, D.domain)) return;' 'if (!L || !D || L.busy || hasAct('"'"'ez2_site_golive'"'"') !== true) return;'
# EZ94 aibd 認得 golive 就當自有網域 www 開放
k 'const ezCanWww = (h) => !!(h && h.site_ops && h.site_ops.custom_domain === true) ||' 'const ezCanWww = (h) => hasAct('"'"'ez2_site_golive'"'"') === true || !!(h && h.site_ops && h.site_ops.custom_domain === true) ||'
# EZ95 啟用本人驗證不說會跳兩次 Hello(Andy 02:58 以為第二次是錯;原 2b602605e6 的 EZ69,疊 pv14 改號)
k 'okBusy: '"'"'會跳兩次 Windows Hello：' 'okBusy: '"'"'請在系統視窗按 Windows Hello：'
# EZ97 封存期限天數又多印一次粗體(f163c 03:0x;原 e80b06f9b7 的 EZ70,疊 pv14 改號)
k '<div class="apn ezret">${esc(ezW('"'"'siteArchRet'"'"', S0.retention_days))}</div>' '<div class="apn ezret">${esc(ezW('"'"'siteArchRet'"'"', S0.retention_days))}<b>${S0.retention_days}</b></div>'
# EZ96 worker_silent 當成一般停半路(6770f 2d9e874b29:不知道刪到哪;原 a6ee2aeb8a 的 EZ91,疊 pv14 改號)
k 'op.code === '"'"'worker_silent'"'"' ? ezW('"'"'siteRmSilent'"'"', op.operation_id) :' ''
# EZ98 主機卡三層:組內改用最早到期那張(動作 / 提醒跟錯碼)
k '(b.expires_at > a.expires_at ? b : a)' '(b.expires_at < a.expires_at ? b : a)'
# EZ99 主機卡三層:不分組(同方案兩張碼又畫兩張卡)
k ''"'"'g:'"'"' + h.group.key : '"'"'c:'"'"' + String(h && h.id)' ''"'"'c:'"'"' + String(h && h.id) : '"'"'c:'"'"' + String(h && h.id)'
# EZ100 主機卡三層:磁碟提醒 id 不帶組鍵(兩個方案擠成一則、按掉一組連另一組也關;f163c M1)
k '`ez:${GR.grouped ? GR.key : h.id}:use:${lv}`' '`ez:${GR.grouped ? '"'"'host'"'"' : h.id}:use:${lv}`'
# EZ101 主機卡三層:方案名(主機給的字)不跳脫就上畫面(f163c N1)
k '<b class="hscn">${esc(G ? ezGroupTitle(G) : ezName(h))}</b>' '<b class="hscn">${G ? ezGroupTitle(G) : esc(ezName(h))}</b>'
# EZ102 主機卡三層:不用 aibd 給的 actor(6770f 22:53)
k 'const pick = actor || (owners.length' 'const pick = (owners.length'
# EZ103 主機卡三層:頁面已讀到的方案名不用、一直等下一次 list
k 'const rd = ezReadName(G.primary), st' 'const rd = null, st'
# EZ104 主機卡三層:沒 actor 時 viewer 到期較晚也當主碼
k 'owners = live.filter((h) => h.role === '"'"'owner'"'"');' 'owners = live;'
# 彙總:不咬的把數
if [ -n "$KNIFE_MISS" ]; then echo "knives-ez2card-b-fc7f9: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-ez2card-b-fc7f9: 全咬"
