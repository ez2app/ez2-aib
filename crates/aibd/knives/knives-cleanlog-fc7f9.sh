#!/usr/bin/env bash
# fc7f9 清理卡「清理 | 記錄」分頁 + 四級分段 + 紅級另走(ebab8 11-28 15:01 / 15:43;DECISION-cleanup-catalog-ebab8-1128 r1 r3;6770f DESIGN-cleanlog;3e53b PRE-READ-cleanlog-patrol CL2 / CL5 / L1 / L4)
# k / kc broken turn the_page_is_checked_without_a_browser (ws-static) red.
# ebab8 / 90856 n=55 a1c:一把不咬不再停在那裡(set -e 讓後面 81 把沒跑)⇒ 每把都跑、最後彙總;有任何一把不咬 ⇒ 整檔 rc 1(判紅照舊)
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.js: $1" >&2; }; }
kc() { python3 -I scripts/knife.py apps/web/dist/ws.css "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.css: $1" >&2; }; }
ki() { python3 -I scripts/knife.py apps/web/dist/index.html "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS index.html: $1" >&2; }; }
# CLP1 沒有 clean_log 也出記錄分頁
k 'if (O.kind === '\''clean'\'' && hasAct('\''clean_log'\'') === true) {' 'if (O.kind === '\''clean'\'') {'
# CLP2 讀記錄不看 act 有沒有
k 'if (!O || O.kind !== '\''clean'\'' || hasAct('\''clean_log'\'') !== true) return;' 'if (!O || O.kind !== '\''clean'\'') return;'
# CLP3 清空垃圾桶那筆又加一次總量
k 'if (r.kind === '\''empty'\'' || r.kind === '\''empty_auto'\'') continue; // 清空垃圾桶' 'if (false) continue; // 清空垃圾桶'
# CLP4 總數不分這台 / 其他主機
k 'const o = clOther(r) ? b : a;' 'const o = a;'
# CL5 搬進垃圾桶被算成已空出
k 'else if (st === '\''trash'\'') o.trash += v; else if (st === '\''freed'\'') o.freed += v;' 'else if (st === '\''trash'\'') o.freed += v; else if (st === '\''freed'\'') o.freed += v;'
# CLP5 讀不懂的列沒顯示
k 'if (L.bad > 0) h +=' 'if (false) h +='
# CLP6 讀不到記錄還畫 0 MB
k 'if (L.err && !L.runs.length) return h +' 'if (false) return h +'
# CLP7 aibd 給的總數不用
k 'const T = L.tot, part = !(T && T.this);' 'const T = L.tot, part = true;'
# CLP8 再載入沒帶 before
k 'more ? { range: L.rng, before: L.next } : { range: L.rng }' 'more ? { range: L.rng } : { range: L.rng }'
# CLP8b 還有更多卻不出再載入鈕
k 'L.next = r && r.more === true && last && last.event ? String(last.event) : '\'''\'';' 'L.next = '\'''\'';'
# CLP8c 巡查只列的算進清量
k 'if (st === '\''listed'\'') o.listed += v; else if (st === '\''trash'\'')' 'if (st === '\''listed'\'') o.freed += v; else if (st === '\''trash'\'')'
# CLP8d 收 unix 秒當毫秒
k '(at < 1e12 ? at * 1000 : at)' '(at)'
# CL2 記錄路徑不跳脫
k '<span class="p">${dot}${esc(String((i && i.path) || '\'''\''))}</span>' '<span class="p">${dot}${String((i && i.path) || '\'''\'')}</span>'
# CLP9 主機標籤不跳脫
k '${clOther(r) ? `<span class="cltag host">${esc(String(r.host))}</span>` : '\'''\''}' '${clOther(r) ? `<span class="cltag host">${String(r.host)}</span>` : '\'''\''}'
# CLP9b 這台也貼主機標籤
k 'const clOther = (r) => !!(r && r.host && r.host !== '\''this'\'');' 'const clOther = (r) => !!(r && r.host);'
# CLP10 狀態不明寫成已空出
k 's0 === '\''freed'\'' ? '\''<span class="st-e">已空出</span>'\'' : s0 === '\''left'\'' ?' 'true ? '\''<span class="st-e">已空出</span>'\'' : s0 === '\''left'\'' ?'
# CLP10b 略過原因不翻
k '（${esc(clSkipWhy(rs))}）`; }' '（${esc(String(rs))}）`; }'
# CLP11 要看一眼 / 個人資料也預設勾
k '&& !(it.level >= 3)) picks[String(it.id)] = true;' ') picks[String(it.id)] = true;'
# CLP12 個人資料混進一般確認
k 'const pickedItems = (O.items || []).filter((it) => it && it.id && O.picks && O.picks[String(it.id)] && !it.in_use && !it.done && it.level !== 4);' 'const pickedItems = (O.items || []).filter((it) => it && it.id && O.picks && O.picks[String(it.id)] && !it.in_use && !it.done);'
# CLP13 沒有 act 也能勾個人資料
k '${lock || it.in_use || it.done || O.busy ? '\''disabled'\'' : '\'''\''}' '${it.in_use || it.done || O.busy ? '\''disabled'\'' : '\'''\''}'
# CLP14 不認得的等級被預設勾
k 'n === 4 ? n : 3; };' 'n === 4 ? n : 1; };'
# CLP15 舊版 aibd 全變不勾
k 'level: lvOn ? clLv(x.level) : 1,' 'level: lvOn ? clLv(x.level) : 3,'
# CLP16 沒寫含幾項要看一眼
k '${lookN ? `，含 ${lookN} 項要看一眼` : '\'''\''}' '${'\'''\''}'
# CLP17 清單不收合
k 'op = allOpen || !!open[id];' 'op = true;'
# CLP18 四級順序亂
k 'for (const lv of [1, 2, 3, 4]) {' 'for (const lv of [4, 3, 2, 1]) {'
# CLP19 打開鈕不看 act
k 'if (!O || hasAct('\''clean_reveal'\'') !== true) return;' 'if (!O) return;'
# CLP20 清單列名不跳脫
k '<span class="nm">${esc(nmx)}</span>' '<span class="nm">${nmx}</span>'
# CLR1 沒有 clean_apply_red 也送
k 'if (!R || R.busy || !clRedOn()) return;' 'if (!R || R.busy) return;'
# CLR2 紅級混了別級一起送
k '(O.items || []).filter((it) => it && it.level === 4 && O.picks' '(O.items || []).filter((it) => it && O.picks'
# CLR3 紅色刪除沒走本人確認
k 'const res = await fingerAct('\''clean_apply_red'\'',' 'const res = await act('\''clean_apply_red'\'','
# CLR4 紅級送了頁面字串
k '{ ids: L.map((it) => String(it.id)) }, () => { if (S.opt === O && O.red === R)' '{ ids: L.map((it) => String(it.id)), phrase: '\''紅色刪除'\'' }, () => { if (S.opt === O && O.red === R)'
# CLR5 風險頁名稱不跳脫
k '<b>${esc(clNm(it))}</b>' '<b>${clNm(it)}</b>'
# CLR6 風險頁沒寫能否救回
k '['\''能否救回'\'', '\''先搬進 AIB 垃圾桶，7 天內可救回;要立刻空出空間得再按「立刻清空垃圾桶」,清空後就救不回'\'']' '['\''能否救回'\'', '\'''\'']'
# CLR7 沒有 act 也能勾紅級
k 'lock = lv === 4 && !clRedOn(),' 'lock = false,'
# CLR8 風險頁被一般清單蓋掉
k 'if (O.kind === '\''clean'\'' && O.red) return h + clRedHtml(O) + '\''</div>'\'';' 'if (false) return h + clRedHtml(O) + '\''</div>'\'';'
# CLR9 沒說打字在原生窗
k '親手打「紅色刪除」,再按指紋才會搬'\'')}</div>`;' ''\'')}</div>`;'
# CLP21 已不在垃圾桶算成已空出
k 'else if (st === '\''left'\'') o.left += v; }' 'else if (st === '\''left'\'') o.freed += v; }'
# CLP22 太大只讀一部分沒說
k 'if (L.cut) h +=' 'if (false) h +='
# CLP23 刪了會怎樣不翻封閉碼
k 'after: x.if_deleted ? CL_IFDEL[x.if_deleted] || CL_IFDEL.unknown : String(x.after || '\'''\'')' 'after: String(x.if_deleted || x.after || '\'''\'')'
# CLP24 只列的大小用了已清的量
k ': b.estimated) || 0); };' ': 0) || 0); };'
# CLP25 列沒有名字就空白
k 'const nmx = clNm(it) || id;' 'const nmx = String(it.name || '\'''\'') || id;'
# CLR10 紅級一批超過 5 項
k 'const clRedBatch = (O) => clRedPicked(O).slice(0, CL_RED_MAX);' 'const clRedBatch = (O) => clRedPicked(O);'
# CLR11 風險頁沒帶 aibd 的建議先做
k ', advice: String(x.advice || '\'''\'') }));' ' }));'
# CLR12 too_many_red 不翻字
k 'too_many_red: '\''紅色刪除一次最多 5 項，請分批送'\'', ' ''
# CLR13 沒說還有幾項要下一批
k '+ (left ? `；還有 ${left} 項個人資料勾著，再按「紅色刪除」送下一批` : '\'''\'');' '+ '\'''\'';'
# CLR14 風險頁列的不是這批
k 'L = all.slice(0, CL_RED_MAX), tot =' 'L = all, tot ='
# ADB1 沒設預設時沒有預設列
k 'const pad = L.some((m) => m.dflt) ? '\'''\'' :' 'const pad = true ? '\'''\'' :'
# ADB1b 預設列沒選中
k '${cur !== null && !cur ? '\''selected'\'' : '\'''\''}>${esc(pre + '\''它自己的預設模型'\'')}' '${'\'''\''}>${esc(pre + '\''它自己的預設模型'\'')}'
# ADB1c 每列都掛別名說明
k ': String(m.label || m.id).replace(/\([^()]*內建別名[^()]*\)$/, '\'''\'').slice(0, 80))' ': String(m.label || m.id).slice(0, 80))'
# ADB2 加購用量不翻
k 'seven_day_overage_included: '\''七天 · 加購用量'\'', ' ''
# ADB2b 長名字不截
k 'return t.length > 16 ? t.slice(0, 16) + '\''…'\'' : t; };' 'return t; };'
# ADB2c 名字欄壓到進度條
kc '.qws .qw>span{min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}' '.qws .qw>span{}'
# CLW1 why 碼沒翻寫原碼
k 'const clWhy = (w) => (w ? CLEAN_WHY[w] || '\''其他'\'' : '\'''\'');' 'const clWhy = (w) => (w ? CLEAN_WHY[w] || w : '\'''\'');'
# CLW2 綠收據樹不翻
k 'green_done: '\''收據綠、跑完的樹'\'', ' ''
# CLW3 記錄的 why 不走翻字
k 'const why = i && i.why ? esc(clWhy(i.why)) + '\'' · '\'' : '\'''\'';' 'const why = i && i.why ? esc(String(i.why)) + '\'' · '\'' : '\'''\'';'
# CLN1 垃圾桶 / 已空出的量取成估計值
k 's === '\''freed'\'' ? b.freed || b.trashed : s === '\''trash'\'' || s === '\''left'\'' ? b.trashed : b.estimated' 's === '\''freed'\'' ? b.estimated : s === '\''trash'\'' || s === '\''left'\'' ? b.estimated : b.estimated'
# LNX1 Linux 寫成 Finder
k '/^linux/.test(clOs()) ? '\''檔案管理員'\'' : '\''Finder'\''' 'false ? '\''檔案管理員'\'' : '\''Finder'\'''
# SPN1 Grok 印原碼
k 'const SP_NAME = { claude: '\''Claude'\'', codex: '\''Codex'\'', grok: '\''Grok'\'', copilot: '\''Copilot'\'', agy: '\''Antigravity'\'' };' 'const SP_NAME = { claude: '\''Claude'\'', codex: '\''Codex'\'', copilot: '\''Copilot'\'', agy: '\''Antigravity'\'' };'
# HST1 溫度點不跟等級
k '<span class="hd ${dot}"${lvl ? ` title="溫度${esc(lvW)}"` : '\'''\''}></span><span class="hn">溫度</span>' '<span class="hd"${lvl ? ` title="溫度${esc(lvW)}"` : '\'''\''}></span><span class="hn">溫度</span>'
# HST2 crit 不是紅
k '/^crit|critical|nogo|red/i.test(lvl) ? '\''hr'\''' '/critical|nogo|red/i.test(lvl) ? '\''hr'\'''
# HST3 等級寫原字
k 'const lvW = { ok: '\''正常'\'', warn: '\''偏熱'\'', hot: '\''熱'\'', crit: '\''過熱'\'', unknown: '\''讀不到'\'' }[lvl.toLowerCase()] || lvl;' 'const lvW = lvl;'
# CPN1 不是原生也當能用
k 'return !!f && f.kind === '\''native'\'';' 'return !!f;'
# CPN3 npm 版不寫 aibd 給的原因
k '${esc(f.why || SP_NPM_WHY(spName(f.name)))}' '${esc(SP_NPM_WHY(spName(f.name)))}'
# AGY1 登入卡沒有 Antigravity 名
k 'const RELOG_NAME = { claude: '\''Claude'\'', codex: '\''Codex'\'', grok: '\''Grok'\'', copilot: '\''Copilot'\'', agy: '\''Antigravity'\'' };' 'const RELOG_NAME = { claude: '\''Claude'\'', codex: '\''Codex'\'', grok: '\''Grok'\'', copilot: '\''Copilot'\'' };'
# CLW4 閒置 / 紅收據 48 小時碼沒翻
k ', idle_2h: '\''閒置超過 2 小時'\'', red_48h: '\''紅收據留滿 48 小時'\'' };' ' };'
# AGY2 Antigravity 沒寫是 Google 的
k 'grok: '\''xAI'\'', agy: '\''Google'\'' };' 'grok: '\''xAI'\'' };'
# LOD1 量測中寫成別的
k 'let v = '\''量測中'\'', tt = '\'''\'';' 'let v = '\'''\'', tt = '\'''\'';'
# LOD2 程式名不跳脫
k '<span class="hn">CPU 負載</span><span class="hv">${esc(v)}</span>' '<span class="hn">CPU 負載</span><span class="hv">${v}</span>'
# LOD3 字串 host 會拋錯(f163c r6 N1)
k 'if (H && typeof H === '\''object'\'' && '\''load'\'' in H) {' 'if (H && '\''load'\'' in H) {'
# LOD3b 舊 aibd 也出列
k 'if (H && typeof H === '\''object'\'' && '\''load'\'' in H) {' 'if (H && typeof H === '\''object'\'') {'
# LOD4 沒有最吃的程式
k 'if (t) { const pc = num(t.pct)' 'if (false) { const pc = num(t.pct)'
# LOD5 沒說百分比是占整台
k 'if (pc != null) tt = pc + '\''% 是占整台 CPU'\''; }' '}'
# SPA1 can_add false 也出補登鈕
k 'if (!(d.policy === '\''loaded'\'' && d.can_add === true && W.length && hasAct(SP_ADD) === true)) return msg;' 'if (!(d.policy === '\''loaded'\'' && W.length && hasAct(SP_ADD) === true)) return msg;'
# SPA2 沒有 act 也出鈕
k '&& W.length && hasAct(SP_ADD) === true)) return msg;' '&& W.length)) return msg;'
# SPA3 路徑不跳脫
k '<span class="sppath" title="${esc(w.path)}">(${esc(spPath(w.path))})</span>' '<span class="sppath" title="${esc(w.path)}">(${spPath(w.path)})</span>'
# SPA4 沒寫現有的不動
k '只加上面這幾個,現有的不動。' '只加上面這幾個。'
# SPA5 拒絕碼不翻
k 'text: Object.prototype.hasOwnProperty.call(SP_ADD_ERR, rc) ? SP_ADD_ERR[rc] : errText(e) };' 'text: errText(e) };'
# SPA6 補登鈕沒接
k 'if (S.add && x.closest('\''[data-spadd]'\'')) { spAdd(); return; }' 'if (S.add && x.closest('\''[data-spadd]'\'')) { return; }'
# SPA7 開不了席的視窗沒有補登
k '${spAddHtml()}${S.sp && S.sp.d && spNeed(S.sp.d) ? spCard(S.sp) :' '${S.sp && S.sp.d && spNeed(S.sp.d) ? spCard(S.sp) :'
# SPA8 選品牌的視窗沒有補登
k '${guideTourLine()}${spAddHtml()}' '${guideTourLine()}'
# SPA9 結果字被藏
k 'const msg = SP.amsg ? `<div class="${SP.amsg.bad ? '\''aerr'\'' : '\''aok'\''}"' 'const msg = false ? `<div class="${SP.amsg.bad ? '\''aerr'\'' : '\''aok'\''}"'
# AGY3 Antigravity 沒說會上網搜尋
k 'if (!(pv && (pv.key === '\''agy'\'' || pv.id === '\''agy'\''))) return base;' 'return base;'
# AGY4 不能上網沒換掉
k '|| base.includes('\''不能上網'\'') ? AGY_WEB' '? AGY_WEB'
# SPA10 有簽章的列沒寫官方簽章
k '${w.signer ? `<small>官方簽章${' '${w.signer ? `<small>${'
# CIN1 上限字又寫秒數
k ''\'','\'' + t.slice(0, 5) + '\'' 後再試'\''' ''\'','\'' + t + '\'' 後再試'\'''
# CIN2 結果字又黏在鈕後面
kc '.rlmsg{display:block;margin-top:4px}' '.rlmsg{margin-top:4px}'
# CIN3 開不了席的標題沒有下一步
k ''\''先登入下面任一家 AI,就能開始加夥伴。'\''' ''\''這台現在開不了任何 AI,所以不能加席。'\'''
# CIN4 教學格又寫已登入
k 'claude: '\''裝好 Claude 並登入'\''' 'claude: '\''找到 Claude 並已登入'\'''
# CIN5 開席被擋又寫已過期
k ''\'' 還沒登入,席沒有開。按下面「登入 '\''' ''\'' 沒登入或已過期,席沒有開。按下面「登入 '\'''
# SPF1 灰列下一步不分是不是它都指到補登鈕
k '&& hasAct(SP_ADD) === true && inW) return' ') return'
# SPF2 這版沒有補登 act 也叫人按鈕
k 'd.can_add === true && hasAct(SP_ADD) === true && inW)' 'd.can_add === true && inW)'
# SPF3 沒找到程式又寫成要加設定
k 'if (d && d.policy === '\''loaded'\'' && Array.isArray(d.would_add)) return '\''AIB' 'if (false) return '\''AIB'
# SPF4 灰列又只寫這台沒設定
k '(p.why === '\''這台沒設定'\'' ? '\'' · '\'' + spNextStep(p.key) : '\'''\'')' ''\'''\'''
# SPF5 下拉下面那行沒接上
k '${tabs}${spNote(PV)}${tp ?' '${tabs}${tp ?'
# SPF6 一家都開不了的視窗沒寫下一步
k ': p.why === '\''這台沒設定'\'' ? '\''。怎麼辦:'\'' + esc(spNextStep(p.key)) : '\'''\''}' ': '\'''\''}'
# SPF7 下拉下面那行把沒裝的也列進來
k 'filter((p) => !p.open && p.why === '\''這台沒設定'\'')' 'filter((p) => !p.open)'
# SPF8 在補登清單裡但按不了又寫沒找到
k 'if (d && inW) return' 'if (false) return'
# CSK1 略過清單預設又整段展開
k 'op = O.skipOpen === true,' 'op = true,'
# CSK2 點了不會收合 / 展開
k 'S.opt.skipOpen = !S.opt.skipOpen; return render();' 'return render();'
# CSK3 正在用的版本又印碼
k 'current: '\''正在用的版本'\'', ' 'current: '\''current'\'', '
# CSK4 太大沒量又印碼
k 'too_big_not_measured: '\''太大，來不及量'\'',' 'too_big_not_measured: '\''too_big_not_measured'\'','
# CSK5 不認得的碼直接印出來
k '(r ? CLEAN_SKIP[r] || '\''其他原因'\'' :' '(r ? CLEAN_SKIP[r] || r :'
# CSK6 Mac 上也說 Windows 只量 npm
k 'if (O.winUnmeasured && /^win/.test(clOs())) h +=' 'if (O.winUnmeasured) h +='
# CSK7 路徑又擠成一行
k '<li><span class="clskp">' '<span class="clskp">'
# CSK8 掃描中不畫進度
k 'if (O.loading) return h + (O.prog ?' 'if (O.loading) return h + (false ?'
# CSK9 已掃數超過總數
k 'return { done: Math.min(n(p.steps_done), tot), total: tot, now, dirs };' 'return { done: n(p.steps_done), total: tot, now, dirs };'
# CSK10 掃完了還畫進度
k 'if (!p || p.state !== '\''scanning'\'' || !(tot >= 0 && tot < 1e6)) return null;' 'if (!p || !(tot >= 0 && tot < 1e6)) return null;'
# CSK11 這版沒有進度 act 也一直問
k 'while (S.opt === O && O.loading && hasAct(CL_PROG) === true && typeof setTimeout' 'while (S.opt === O && O.loading && typeof setTimeout'
# CSK12 開清理視窗沒問進度
k 'if (kind === '\''clean'\'') { O.n0 = await clN0(); clProg(O); }' 'if (kind === '\''clean'\'') { O.n0 = await clN0(); }'
# CSK14 現在掃哪又印規則 id
k 'const now = p.now_kind ? clKind(p.now_kind) : CL_STAGE[p.stage] || '\'''\'';' 'const now = p.now || '\'''\'';'
# CSK15 開發快取段不寫看了幾個資料夾
k 'const dirs = p.stage === '\''build'\'' && n(p.build_dirs_max) > 0 ?' 'const dirs = false ?'
# CSK16 另一份在掃時不等就報錯
k 'if (busy(e) && (await clWaitOther(O)) && S.opt === O) { O.n0 = await clN0(); return scan(); }' 'if (false) { O.n0 = await clN0(); return scan(); }'
# CSK17 等另一份時 done 了還在等
k 'if (!p || p.state !== '\''scanning'\'') return true;' 'if (!p) return true;'
# CSK18 已看資料夾數超過上限
k 'seen: Math.min(n(p.build_dirs), n(p.build_dirs_max))' 'seen: n(p.build_dirs)'
# CSK19 別頁的掃描也畫成這次的
k 'if (typeof n0 === '\''number'\'' && Number(p.scan_no) !== n0 + 1) return null;' 'if (false) return null;'
# CSK21 紅級段又寫成個人資料(6770f 19:56)
k '(k === '\''red'\'' ? '\''標出要確認的大項目'\'' : CLEAN_WHY[k] || '\''其他'\'')' '(k === '\''red'\'' ? '\''個人資料'\'' : CLEAN_WHY[k] || '\''其他'\'')'
# CSK22 送掃描前沒讀編號
k '{ O.n0 = await clN0(); clProg(O); }' '{ clProg(O); }'
# CSK23 等完另一份沒重讀編號
k '{ O.n0 = await clN0(); return scan(); }' '{ return scan(); }'
# CSK24 準備中(步數 0)也畫空進度條
k '${O.prog.total ? `<progress max=' '${true ? `<progress max='
# CSK25 不認得的分類碼印出來
k 'CLEAN_WHY[k] || '\''其他'\''); // now_kind' 'CLEAN_WHY[k] || k); // now_kind'
# CSK26 準備中又寫成正在掃
k ': esc(O.prog.now || '\''掃描中'\'')}</div>' ': '\''正在掃:'\'' + esc(O.prog.now)}</div>'
# CSK27 紅級段 stage 字又寫個人資料
k "red: '標出要確認的大項目', done: '完成' };" "red: '找個人資料', done: '完成' };"
# SPF9 灰列下一步又跟重新安裝同名(fc7f9 20:0x 預覽:印 [object Promise])
k '  function spNextStep(key) {' '  function spFix(key) {'
# DUP1 用量小圖跟校正曲線又同名(後者蓋前者)
k '  function sparkPct(L) {' '  function spark(L) {'
# CSK28 沒有上限的段又寫最多再 0 秒(6770f / f163c N3)
k '${O.prog.dirs.left > 0 ? `,最多再' '${true ? `,最多再'
# A403a 沿用配對的 403 又只寫通用錯
k "if (rc === 'registry_built_in_page_only') return" "if (false) return"
# A403b 配對沒確認完的 403 又只寫通用錯
k "if (rc === 'act_needs_a_paired_page') return" "if (false) return"
# SPL1 讀開席設定時補登框位置又什麼都不寫
k 'if (!d) return SP && SP.busy ?' 'if (!d) return false ?'
# SPL2 讀不到又整塊不見、不說原因
k 'SP.err = e && e.status === 404 ? '\'''\'' : errText(e); return null;' 'return null;'
# SPL3 舊 aibd 404 也寫讀不到
k 'SP.err = e && e.status === 404 ? '\'''\'' : errText(e);' 'SP.err = errText(e);'
# SPR1 簽章是留存的、重驗中卻沒註明(08de5 b4717a3847 N2)
k "\${d.signatures_rechecking === true ? '(先前確認" "\${false ? '(先前確認"
# AGF1 只看登入檔也叫他再登入
k "p.reason === 'not_logged_in' && p.login_check === 'file_only');" "p.reason === 'not_logged_in' && false);"
# AGF2 只看登入檔仍出登入鈕
k "p.reason === 'not_logged_in') && !fo, fo, open:" "p.reason === 'not_logged_in'), fo, open:"
# AGF3 只看登入檔時把登入鈕整個拿掉(真的沒登入的人沒得按)
k "p.fo && RELOG_NAME[p.key] ? '。<small" "false ? '。<small"
# AGF4 只看登入檔那家登入完不算在加夥伴裡
k "p.key === pv && (p.nl || p.fo))));" "p.key === pv && (p.nl || false))));"
# AGF5 次要登入鈕沒縮小
kc '.anop .anfo+.anlc .k,.anop .anfo+.anlc button{font-size:12px;' '.anop .anfo+.anlc .k,.anop .anfo+.anlc button{font-size:inherit;'
# BT1 拿掉品牌過濾:下拉又列全部品牌
k 'ddHtml('\''addp'\'', tp.name + '\'' 用哪一個模型'\'', apPvItems(tp, pv, A))' 'ddHtml('\''addp'\'', tp.name + '\'' 用哪一個模型'\'', [].concat(...PV.map((p) => apPvItems(p, pv, A))))'
# BT2 灰品牌分頁開著仍可按開
k '|| !A.plan || tpGrey ? '\''disabled'\'' : '\'''\''' '|| !A.plan ? '\''disabled'\'' : '\'''\'''
# BT3 doAdd 不擋灰品牌分頁
k 'if (A.pvTab && !PV.some((p) => p.key === A.pvTab && p.open)) { A.msg' 'if (false) { A.msg'
# BT4 單一模型也出下拉
k ': apPvN(tp) > 1 ? `<div class="adm apmdl">' ': apPvN(tp) > 0 ? `<div class="adm apmdl">'
# BT5 solo 仍帶品牌名
k 'pre = solo ? '\'''\'' : p.name + '\'' · '\'';' 'pre = p.name + '\'' · '\'';'
# BT6 換品牌不清模型
k 'if (nw) { A.provider = p.key; A.model = '\'''\''; }' 'if (nw) { A.provider = p.key; }'
# BT7 灰分頁也換掉送出品牌
k 'const p = providers().find((x) => x.key === k && x.open), nw' 'const p = providers().find((x) => x.key === k), nw'
# BT8 不記上次品牌
k 'localStorage.setItem('\''ws.lastProvider'\'', pv.key);' ''
# BT9 左右鍵不切
k '(i + (e.key === '\''ArrowRight'\'' ? 1 : -1) + K.length) % K.length;' 'i;'
# BT10 分頁不到 44px
kc 'flex:1 1 auto;min-height:44px;' 'flex:1 1 auto;min-height:30px;'
# BT11 預設模型列出現在別的品牌分頁(灰分頁也出)
k '${!tpGrey && pv ? `${modelLine(A, pv)}${(typeof apTip' '${pv ? `${modelLine(A, pv)}${(typeof apTip'
# BT12 登入卡又列所有品牌
k 'const tpLogin = tp && RELOG_NAME[tp.key] ? (tp.nl || A.needLogin === tp.key ?' 'const tpLogin = PV.filter((p) => p.nl && RELOG_NAME[p.key]).map((p) => addLoginCard(p.key)).join('\'''\'') || tp && RELOG_NAME[tp.key] ? (tp.nl || A.needLogin === tp.key ?'
# BT13 跨品牌那句不在分頁列下
k '    apHelpSink = ['\''<div class="apn">上面一排是這台 AIB 認得的 AI;灰的現在不能選,點它看原因</div>'\''];' '    apHelpSink = [];'
# BT14 分頁裡的次要登入鈕沒縮小
kc '.adlg .aptp .anfo+.anlc .k,.adlg .aptp .anfo+.anlc button{font-size:12px;' '.adlg .aptp .anfo+.anlc .k,.adlg .aptp .anfo+.anlc button{font-size:inherit;'
# BT15 灰品牌沒選時沒變淡
kc '.adlg .aptabs button.off:not(.on){opacity:.5;' '.adlg .aptabs button.off:not(.on){opacity:1;'
# BT16 灰品牌沒有不能選記號
kc '.adlg .aptabs button.off::before{content:"⊘ ";' '.adlg .aptabs button.off::before{content:"";'
# DM1 改回文字輸入
k 'return `<div class="adm">預設模型 ${ddHtml('\''dm'\'',' 'return `<div class="adm">預設模型 <input class="apq" data-dmin="1" value="">${ddHtml('\''dm'\'','
# DM2 可送出清單外的值
k 'if (v !== null && !(pv.models || []).some((m) => m && m.id === v)) { E.msg' 'if (false) { E.msg'
# DM3 沒清單也出 [改](退回自由輸入)
k 'if (!L.length) return `<div class="adm">預設模型:' 'if (false) return `<div class="adm">預設模型:'
# DM4 清單外的舊值照樣當選中可存
k 't: '\''目前:'\'' + v + '\''(不在清單裡,請改選)'\'', sel: true, off: true }]' 't: '\''目前:'\'' + v + '\''(不在清單裡,請改選)'\'', sel: true, off: false }]'
# DM5 選了不存
k 'A.dm = { p: pv.id, v: String(v || '\'''\'') }; return dmSave(!A.dm.v); }' 'A.dm = { p: pv.id, v: String(v || '\'''\'') }; return; }'
# DM6 灰分頁原因與登入句又重複
k 'tp.key ? tpGrey ? `<div class="apn anl">${addLoginCard(tp.key)}</div>` :' 'tp.key ? tpGrey ? `<div class="apn anl">這台的 ${esc(tp.name)} 還沒登入。${addLoginCard(tp.key)}</div>` :'
# SPP1 進度事件不收
k 'if (spProgEv(o)) { renderSoft(); continue; } }' 'if (false) { renderSoft(); continue; } }'
# SPP2 收任何名字(不照五家常數)
k '!SP_PROG_NAMES.includes(p.name) ||' ''
# SPP3 已驗不改字
k 'SP.prog[k] === '\''checked'\'' ? '\''✓ '\''' 'false ? '\''✓ '\'''
# SPP4 補登結束不收進度
k 'SP.busy = false; SP.prog = null; await spLoad();' 'SP.busy = false; await spLoad();'
# SPP5 不在補登中也畫進度
k 'const K = SP && SP.busy && SP.prog ?' 'const K = SP && SP.prog ?'
# SPP6 指引改了的事件又對不到
k '/"type":"guide[._]changed"/.test(blk)' '/guide_changed/.test(blk)'
# DMW1 後端清單外拒絕碼沒白話
k 'const MODEL_ERR = { default_model_not_listed: ' 'const MODEL_ERR = { default_model_not_listed_x: '
# HR1 沒有 host_reach act 也出檢查連線鈕(6770f IFACE-host-reach r0)
k '    if (!s || s.id !== '\''host_reach'\'' || hasAct('\''host_reach'\'') !== true || s.why === '\''after_add'\'') return '\'''\'';' '    if (!s || s.id !== '\''host_reach'\'' || s.why === '\''after_add'\'') return '\'''\'';'
# HR2 清單沒機器(after_add)也出鈕(6770f IFACE-host-reach r0)
k '    if (!s || s.id !== '\''host_reach'\'' || hasAct('\''host_reach'\'') !== true || s.why === '\''after_add'\'') return '\'''\'';' '    if (!s || s.id !== '\''host_reach'\'' || hasAct('\''host_reach'\'') !== true) return '\'''\'';'
# HR3 缺系統 ssh 跟缺鑰匙說同一句(6770f IFACE-host-reach r0)
k 'w = h.code === '\''no_key'\'' && h.missing === '\''ssh'\'' ? R.no_ssh : R[h.code]' 'w = R[h.code]'
# HR4 主機名稱不核形狀就畫(6770f IFACE-host-reach r0)
k '!/^[a-z0-9-]{1,32}$/.test(h.name) || !HR_CODES' '!HR_CODES'
# HR5 閘碼不核形狀就畫(6770f IFACE-host-reach r0)
k 'typeof h.gate_code === '\''string'\'' && /^[a-z_]{1,40}$/.test(h.gate_code) ? ' 'typeof h.gate_code === '\''string'\'' ? '
# HR6 host_reach 的 not_yet 借用導覽那句(6770f IFACE-host-reach r0)
k 'st === '\''unsure'\'' ? gW('\''unsure'\'') : gWhy(s);' 'st === '\''unsure'\'' ? gW('\''unsure'\'') : gWord('\''why'\'', s.why);'
# HR7 檢查連線鈕沒接點擊(6770f IFACE-host-reach r0)
k '    if (x.closest('\''[data-greach]'\'')) return hrCheck();' '    if (x.closest('\''[data-greach-x]'\'')) return hrCheck();'
# HR8 檢查中鈕沒停用(6770f IFACE-host-reach r0)
k 'data-greach="1" ${H.busy ? '\''disabled'\'' : '\'''\''}>' 'data-greach="1" >'
# HR9 檢查完不重讀指引(6770f IFACE-host-reach r0)
k '    H.busy = false; render(); guideLoad().then(() => render()).catch(() => {}); // 讀回 reach_at / 打勾' '    H.busy = false; render(); // 讀回 reach_at / 打勾'
# HR10 檢查失敗不說原因(6770f IFACE-host-reach r0)
k '    try { const r = await act('\''host_reach'\'', {}); H.r = r && typeof r === '\''object'\'' ? r : null; } catch (e) { H.err = errText(e); }' '    try { const r = await act('\''host_reach'\'', {}); H.r = r && typeof r === '\''object'\'' ? r : null; } catch (e) { H.err = '\'''\''; }'
# HR11 沒有主機不說(6770f IFACE-host-reach r0)
k 'r && r.state === '\''no_hosts'\'' ? `<div class="stn">${esc(R.none)}</div>` : r && r.state === '\''list_error'\''' 'r && r.state === '\''list_error'\'''
# HR12 不寫上次連得上的時間(6770f IFACE-host-reach r0)
k '`<span class="stn">${esc(R.last + new Date(at * 1000).toTimeString().slice(0, 5))}</span>` : '\'''\''' ''\'''\'' : '\'''\'''
# HR13 四語少 no_ssh 字(6770f IFACE-host-reach r0)
k 'no_ssh: '\''這台電腦沒有系統的 ssh 程式'\'', no_answer: '\''連不到' 'no_answer: '\''連不到'
# SOP1 舊 aibd 也出帳號區(08de5 IFACE-seat-account-order r1)
k '  const soCan = () => arHas('\''seat_acct_order'\'') && arHas('\''acct_list'\'');' '  const soCan = () => arHas('\''acct_list'\'');'
# SOP2 沒排到的不接後面(08de5 IFACE-seat-account-order r1)
k '    return a.concat(L.filter((x) => !a.includes(x)));' '    return a;'
# SOP3 重複的排兩次(08de5 IFACE-seat-account-order r1)
k 'if (x && !a.includes(x)) a.push(x); }' 'if (x) a.push(x); }'
# SOP4 別家的排法也套用(08de5 IFACE-seat-account-order r1)
k 'ids = A && A.so && A.so.k === k && Array.isArray(A.so.ids) ? A.so.ids : null;' 'ids = A && A.so && Array.isArray(A.so.ids) ? A.so.ids : null;'
# SOP5 第一版多收一家(08de5 IFACE-seat-account-order r1)
k '  const SO_FAM = ['\''claude'\'', '\''codex'\''];' '  const SO_FAM = ['\''claude'\'', '\''codex'\'', '\''grok'\''];'
# SOP6 沒寫排第一不保留額度(08de5 IFACE-seat-account-order r1)
k 'const facts = ['\''先用排第一的,它到上限才換下一組;排第一不等於替這一席保留額度'\''];' 'const facts = ['\''先用排第一的,它到上限才換下一組'\''];'
# SOP7 沒寫 API Key 另計費(08de5 IFACE-seat-account-order r1)
k '    if (O.some((a) => a.method === '\''api_key'\'')) facts.push('\''API Key 帳號照用量另外計費'\'');' '    if (O.some((a) => a.method === '\''api_key_x'\'')) facts.push('\''API Key 帳號照用量另外計費'\'');'
# SOP8 往前越過第一個(08de5 IFACE-seat-account-order r1)
k '    if (i < 0 || j < 0 || j >= ids.length || i === j) return false;' '    if (i < 0 || j >= ids.length || i === j) return false;'
# SOP9 回到預設沒清掉(08de5 IFACE-seat-account-order r1)
k 'if (!(A.so && A.so.k === k)) A.so = { k, ids: soAccts(k).map((a) => a.id) }; } else A.so = null;' 'if (!(A.so && A.so.k === k)) A.so = { k, ids: soAccts(k).map((a) => a.id) }; }'
# SOP10 沒選自訂也帶順序(08de5 IFACE-seat-account-order r1)
k '      if (A.so && A.so.k === pv.key && SO_FAM.includes(pv.key) && soCan()) body.account_order' '      if (SO_FAM.includes(pv.key) && soCan()) body.account_order'
# SOP11 讀完帳號不重畫開席視窗(08de5 IFACE-seat-account-order r1)
k '    if (S.ftab === '\''login'\'' || S.add || (S.pt && S.pt.seat)) render();' '    if (S.ftab === '\''login'\'' || (S.pt && S.pt.seat)) render();'
# SOP12 沒帳號資料不去讀(08de5 IFACE-seat-account-order r1)
k '    if (!S.ar || !S.ar.d) { arLoad(); return' '    if (!S.ar || !S.ar.d) { return'
# SOP13 第一個還能往前(08de5 IFACE-seat-account-order r1)
k ',第 ${i + 1} 位,共 ${O.length} 位;拖曳排序' ',第 ${i} 位,共 ${O.length} 位;拖曳排序'
# SOP14 外掛關著也給排(08de5 IFACE-seat-account-order r1)
k '    if (!S.ar.d.plugin_on || L.length < 2) return' '    if (L.length < 2) return'
# SOP15 拒絕碼沒白話(08de5 IFACE-seat-account-order r1)
k 'seat_order_duplicate: '\''同一組帳號排了兩次,重新排一次'\'', order_changed' 'order_changed'
# SOP16 帳號變了不重讀(08de5 IFACE-seat-account-order r1)
k 'if (soErr(e) === SO_ERR.order_changed) arLoad(true); }' 'if (soErr(e) === SO_ERR.order_changed) {} }'
# SOP17 沒寫只有用完才換、不主動切回(3e53b N1 / ebab8 21:58)
k '    facts.push('\''只有現在這個帳號用完才換;換的時候照順序從第一個能用的挑'\'');' '    facts.push('\'''\'');'
# SOP19 每列沒有用量條(ebab8 21:58 Andy「使用量與上限」)
k '${esc(st.w)}</span>${soUse(a, nowS)}</div>`;' '${esc(st.w)}</span></div>`;'
# SOP20 API Key 那列沒寫可能另計費
k '${a.method === '\''api_key'\'' ? '\''<em class="sobill">可能另計費</em>'\'' : '\'''\''}' '${'\'''\''}'
# SOP21 沒量的帳號不說為什麼
k '${soHasUse(a) ? '\'''\'' : '\''<i class="sonouse">這個帳號還沒開過席,看不到用量</i>'\''}' '${'\'''\''}'
# SOP22 不寫幾點重置
k 'return r ? `<i class="sorst">${esc(arHm(Number(r.resets_at)))} 重置</i>` : ' 'return false ? `<i class="sorst">${esc(arHm(Number(r.resets_at)))} 重置</i>` : '
# SOP18 開席拒絕不讀 reason(IFACE r2:400 invalid_request + reason)
k '  const soErr = (e) => { const c = [rgCode(e), e && e.code]' '  const soErr = (e) => { const c = [e && e.code]'
# HSB1 管理主機的席拒絕沒白話(c2f0b B3 3927a323ce)
k 'host_seat_alone: '\''管理主機的席要開在自己的資料夾:' 'host_seat_alone_x: '\''管理主機的席要開在自己的資料夾:'
# HSB2 夥伴鑰匙只剩一半沒白話(c2f0b B3 3927a323ce)
k 'partner_key_half: '\''夥伴鑰匙只剩公鑰、私鑰不見了;' 'partner_key_half_x: '\''夥伴鑰匙只剩公鑰、私鑰不見了;'
# HSB3 已交給夥伴照舊說名稱重複(c2f0b B3 3927a323ce)
k 'host_name_taken: '\''這台已經交給一位夥伴了'\''' 'host_name_taken: '\''名稱跟另一台重複'\'''
# HSB4 交管對象未到沒白話(c2f0b B3 3927a323ce)
k 'handoff_target_pending: '\''這一版還不能交:' 'handoff_target_pending_x: '\''這一版還不能交:'
# HSB5 管理主機的席照樣帶交接單送出(c2f0b B3)
k "    if (A.mode === 'host' && (hoPath || mpPath)) { A.msg = HS_WHY.host_seat_alone;" "    if (false && (hoPath || mpPath)) { A.msg = HS_WHY.host_seat_alone;"
# SRV1 伺服器也能勾給席(6770f 210c83ce9e 登記伺服器)
k 'L = (H.list || []).filter((h) => h.kind !== '\''server'\''), SV' 'L = (H.list || []), SV'
# SRV2 授權行不核形狀就畫(6770f 210c83ce9e 登記伺服器)
k '/.test(r.reach_line) ? { name: body.name, line: r.reach_line, open:' '/.test(r.reach_line) || typeof r.reach_line === '\''string'\'' ? { name: body.name, line: r.reach_line, open:'
# SRV3 不帶 from manual(6770f 210c83ce9e 登記伺服器)
k 'const body = { from: '\''manual'\'', name: String(F.name).trim(), hostname:' 'const body = { name: String(F.name).trim(), hostname:'
# SRV4 選填欄沒帶(6770f 210c83ce9e 登記伺服器)
k 'if (hk) body.hostkey = hk; if (rf) body.reach_from = rf;' 'if (hk) body.hostkey = hk;'
# SRV5 代號重複說成已交給夥伴(6770f 210c83ce9e 登記伺服器)
k '(hsCode(e) === '\''host_name_taken'\'' ? '\''代號跟另一台重複'\'' : hsWhy(e))' '(hsWhy(e))'
# SRV9 複製鈕沒接(6770f 210c83ce9e 登記伺服器)
k 'if (x.closest('\''[data-hscopy]'\'')) { const R = H.reach;' 'if (x.closest('\''[data-hscopy-x]'\'')) { const R = H.reach;'
# SRV10 授權行沒說由簽核單放(6770f 210c83ce9e 登記伺服器)
k '由開站簽核單放上去(要本人驗證),AI 不會自己連過去放' 'AI 不會自己連過去放'
# SRV6 位址不核 IP(6770f 210c83ce9e 登記伺服器)
k '    if (!hsIp(addr)) return HS_WHY.host_addr_not_ip;' '    // knife SRV6'
# SRV7 代號不核形狀(6770f 210c83ce9e 登記伺服器)
k '    if (!/^[a-z0-9][a-z0-9-]{0,31}$/.test(name)) return HS_WHY.bad_name;' '    // knife SRV7'
# SRV8 出口 IP 不核(6770f 210c83ce9e 登記伺服器)
k '    if (from && !hsIp(from)) return HS_WHY.bad_reach_from;' '    // knife SRV8'
# SF1 B3/B4 列不畫子列(6770f IFACE-site-first r0 §三)
k '(s.id === '\''host_handoff'\'' || s.id === '\''site_first'\'' ? sfHtml(s, S.guide) : '\'''\'');' '(false ? sfHtml(s, S.guide) : '\'''\'');'
# SF3 站網址不核形狀(6770f IFACE-site-first r0 §三)
k '/^https:\/\/[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?(?:\.[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?)+$/.test(G.site_url)' '/./.test(G.site_url)'
# SF4 沒到 ok 也出站網址(6770f IFACE-site-first r0 §三)
k '    if (s.why === '\''ok'\'' && u) return' '    if (u) return'
# SF5 複製鈕沒接(6770f IFACE-site-first r0 §三)
k '    if (x.closest('\''[data-gsfcopy]'\'')) return sfCopy();' '    if (x.closest('\''[data-gsfcopy-x]'\'')) return sfCopy();'
# SF6 Windows 不說還不能(6770f IFACE-site-first r0 §三)
k 's.why === '\''no_seat'\'' && typeof hsWinWait === '\''function'\'' && hsWinWait() ?' 'false ?'
# SF7 路線直接點進管理主機(6770f IFACE-site-first r0 §三)
k '    open_host_seat: { to: ['\''[data-add="1"]'\''] },' '    open_host_seat: { to: ['\''[data-add="1"]'\'', '\''.adlg [data-addm=host]'\''] },'
# SF8 B3/B4 借用通用字(6770f IFACE-site-first r0 §三)
k 'no_container: '\''還沒有可以交出去的測試容器(先完成「第一個網站」)'\'', ' 'no_container_x: '\''還沒有可以交出去的測試容器(先完成「第一個網站」)'\'', '
# SF9 複製失敗也說已複製(6770f IFACE-site-first r0 §三)
k 'S.gsfCopied = true; } catch (e) { S.gsfCopied = false; }' 'S.gsfCopied = true; } catch (e) { S.gsfCopied = true; }'
# SV1 指引不直接開表(ebab8 22:1x 登記一台伺服器一個入口兩處叫)
k '    if ((k === '\''add_server'\'' || k === '\''add_host'\'') && typeof srvOpen === '\''function'\'' && srvOpen()) return true;' '    if ((k === '\''x'\'') && typeof srvOpen === '\''function'\'' && srvOpen()) return true;'
# SV2 左欄不畫伺服器區(ebab8 22:1x 登記一台伺服器一個入口兩處叫)
k '      th: (typeof srvHtml === '\''function'\'' ? srvHtml() : '\'''\'') + testHostHtml(),' '      th: testHostHtml(),'
# SV3 左欄混進測試機(ebab8 22:1x 登記一台伺服器一個入口兩處叫)
k 'const H = S.hs, SV = (H.list || []).filter((h) => h.kind === '\''server'\''), T =' 'const H = S.hs, SV = (H.list || []), T ='
# SV4 開表不展開左欄(ebab8 22:1x 登記一台伺服器一個入口兩處叫)
k 'lm.host = false; fm.th = false; lSave();' 'lSave();'
# SV5 結果畫兩處(ebab8 22:1x 登記一台伺服器一個入口兩處叫)
k '${H.at !== '\''rail'\'' ? msg : '\'''\''}`);' '${msg}`);'
# SV6 對話框也畫左欄的表(ebab8 22:1x 登記一台伺服器一個入口兩處叫)
k 'const form = !hsHas('\''add'\'') ? '\'''\'' : H.f && H.at !== '\''rail'\'' ? hsFormHtml(H)' 'const form = !hsHas('\''add'\'') ? '\'''\'' : H.f ? hsFormHtml(H)'
# SV7 新鈕沒接(ebab8 22:1x 登記一台伺服器一個入口兩處叫)
k '    if (x.closest('\''[data-srvnew]'\'')) return srvOpen();' '    if (x.closest('\''[data-srvnew-x]'\'')) return srvOpen();'
# SV8 沒 act 也畫(ebab8 22:1x 登記一台伺服器一個入口兩處叫)
k '    if (!hsHas('\''add'\'')) return '\'''\''; // 沒有 managed_host_add 就整區不畫' '    if (false) return '\'''\''; // 沒有 managed_host_add 就整區不畫'
# AS1 拿掉 add_server 路線(6770f 030a5ffbf1 / 3e53b 12d499e9dc L1 L2 / ebab8 22:17)
k '    add_server: { to: ['\''[data-lrailgo="host"]'\'', '\''[data-srvnew="1"]'\''] },' '    add_server_x: { to: ['\''[data-lrailgo="host"]'\'', '\''[data-srvnew="1"]'\''] },'
# AS2 add_server 不開登記表(6770f 030a5ffbf1 / 3e53b 12d499e9dc L1 L2 / ebab8 22:17)
k '    if ((k === '\''add_server'\'' || k === '\''add_host'\'') && typeof srvOpen' '    if ((k === '\''add_host'\'') && typeof srvOpen'
# AS3 add_server 沒字(6770f 030a5ffbf1 / 3e53b 12d499e9dc L1 L2 / ebab8 22:17)
k 'add_host: '\''加一台主機'\'', add_server: '\''加一台主機'\'', open_host_seat' 'add_host: '\''加一台主機'\'', open_host_seat'
# RL1 from 段又寫死要(6770f 030a5ffbf1 / 3e53b 12d499e9dc L1 L2 / ebab8 22:17)
k '(?:,from="[0-9A-Fa-f:.]{2,45}")? ssh-ed25519' ',from="[0-9A-Fa-f:.]{2,45}" ssh-ed25519'
# RL2 沒 from 不說不限來源(6770f 030a5ffbf1 / 3e53b 12d499e9dc L1 L2 / ebab8 22:17)
k 'line: r.reach_line, open: !/,from="/.test(r.reach_line) }' 'line: r.reach_line, open: false }'
# RL3 欄位又叫出口 IP(6770f 030a5ffbf1 / 3e53b 12d499e9dc L1 L2 / ebab8 22:17)
k 'aria-label="這台的 tailnet 位址" autocomplete' 'aria-label="這台電腦的出口 IP" autocomplete'
# RL4 不說不用自己貼(6770f 030a5ffbf1 / 3e53b 12d499e9dc L1 L2 / ebab8 22:17)
k '。不用你自己貼到哪裡;「複製這一行」是給寫簽核單的 AI 夥伴用的</div>' '</div>'
# FM1 欄位沒標籤(ebab8 22:21 表單 / c2f0b dc6b0916e0 host_mode / 3e53b d1bc N1)
k '<span class="hsl">${lab}${opt ?' '<span class="hsl">${opt ?'
# FM2 tailnet 沒標選填(ebab8 22:21 表單 / c2f0b dc6b0916e0 host_mode / 3e53b d1bc N1)
k '${hsFl('\''這台的 tailnet 位址'\'', true,' '${hsFl('\''這台的 tailnet 位址'\'', false,'
# FM3 說明不放欄位下方(ebab8 22:21 表單 / c2f0b dc6b0916e0 host_mode / 3e53b d1bc N1)
k '${help ? `<small class="hsh">${help}</small>` : '\'''\''}</label>`;' '</label>`;'
# FM4 說明又併成一大塊(ebab8 22:21 表單 / c2f0b dc6b0916e0 host_mode / 3e53b d1bc N1)
k '<ul class="hsnote"><li>只登記給「檢查連線」用:AI 不能在它上面跑指令、不能交給夥伴</li><li>' '<div class="apn">只登記給「檢查連線」用:AI 不能在它上面跑指令、不能交給夥伴</li><li>'
# FM5 清單名稱跟位址黏一起(ebab8 22:21 表單 / c2f0b dc6b0916e0 host_mode / 3e53b d1bc N1)
k '<b class="hscn">${esc(h.name)}</b>' '<b class="hscn">${esc(h.name)}${esc(hsLine(h))}</b>'
# HM1 不認 not_yet_windows(ebab8 22:21 表單 / c2f0b dc6b0916e0 host_mode / 3e53b d1bc N1)
k 'if (C && C.host_mode === '\''not_yet_windows'\'') return true;' 'if (C && C.host_mode === '\''x'\'') return true;'
# HM2 不認 on(ebab8 22:21 表單 / c2f0b dc6b0916e0 host_mode / 3e53b d1bc N1)
k 'if (C && C.host_mode === '\''on'\'') return false;' 'if (C && C.host_mode === '\''x'\'') return false;'
# SFN1 提示句不要 SHA256(ebab8 22:21 表單 / c2f0b dc6b0916e0 host_mode / 3e53b d1bc N1)
k '產簽核單給我審;簽核單要在畫面印出容器主機鑰匙的完整 SHA256,跑完' '產簽核單給我審,跑完'
# SR1 沒 act 也畫登記鈕(6770f 22:2x site_code / IFACE-site-first §二)
k 'if (s.why === '\''not_registered'\'' && sc && hasAct('\''site_first_register'\'') === true) {' 'if (s.why === '\''not_registered'\'' && sc) {'
# SR2 站碼不核形狀(6770f 22:2x site_code / IFACE-site-first §二)
k '    const sc = G && typeof G.site_code === '\''string'\'' && SF_CODE.test(G.site_code) ? G.site_code : '\'''\'';' '    const sc = G && typeof G.site_code === '\''string'\'' ? G.site_code : '\'''\'';'
# SR3 送出多帶欄位(6770f 22:2x site_code / IFACE-site-first §二)
k 'await fingerAct('\''site_first_register'\'', { code: sc });' 'await fingerAct('\''site_first_register'\'', { code: sc, site_url: G.site_url });'
# SR4 錯誤不顯示(6770f 22:2x site_code / IFACE-site-first §二)
k '${R.err ? `<span class="trm bad">${esc(R.err)}</span>` : '\'''\''}</div></div>`; }' '</div></div>`; }'
# SR5 取消也報錯(6770f 22:2x site_code / IFACE-site-first §二)
k 'R.err = rc === '\''finger_cancel'\'' ? '\'''\'' :' 'R.err = rc === '\''x'\'' ? '\'''\'' :'
# SR6 登記鈕沒接(6770f 22:2x site_code / IFACE-site-first §二)
k '    if (x.closest('\''[data-gsfreg]'\'')) return sfReg();' '    if (x.closest('\''[data-gsfreg-x]'\'')) return sfReg();'
# SR7 驗證窗沒字(6770f 22:2x site_code / IFACE-site-first §二)
k '    site_first_register: (b) => ['\''把測試站 '\''' '    site_first_register_x: (b) => ['\''把測試站 '\'''
# NYW1 not_yet_windows 沒字(6770f 284d8ea527 夾具 / not_yet_windows)
k 'not_yet_windows: '\''這版 Windows 還不能,量過就開'\'', source_error: '\''AIB 這一項讀不到'\''' 'source_error: '\''AIB 這一項讀不到'\'''
# FX2 howto 不看 why(6770f 284d8ea527 夾具 / not_yet_windows)
k 'if (s.why === '\''no_receipt'\'') return' 'if (s.why !== '\''ok'\'') return'
# SR8 錯碼不翻白話(6770f IFACE-site-first r1 錯碼)
k 'Object.prototype.hasOwnProperty.call(SF_REG_WHY, rc) ? SF_REG_WHY[rc] +' 'false ? SF_REG_WHY[rc] +'
# SR9 錯碼不讀 body.reason(6770f IFACE-site-first r1 錯碼)
k 'const rc = e && (e.reason || e.code || (e.body && (e.body.reason || e.body.code))), fd' 'const rc = e && (e.reason || e.code), fd'
# SR10 錯碼表沒用 hasOwn(6770f IFACE-site-first r1 錯碼)
k 'typeof rc === '\''string'\'' && Object.prototype.hasOwnProperty.call(SF_REG_WHY, rc) ?' 'typeof rc === '\''string'\'' && SF_REG_WHY[rc] ?'
# SR11 欄位不附(6770f 382fd2404c 拒絕形狀 {code, field})
k '(rc === '\''site_receipt_bad'\'' && fd ? '\''(欄位 '\'' + fd + '\'')'\'' : '\'''\'')' ''\'''\'''
# SR12 欄位不核形狀(6770f 382fd2404c 拒絕形狀 {code, field})
k 'typeof e.body.field === '\''string'\'' && /^[a-z_.]{1,40}$/.test(e.body.field) ? e.body.field : '\'''\''' 'typeof e.body.field === '\''string'\'' ? e.body.field : '\'''\'''
# SR13 page_only 沒字(6770f 382fd2404c 拒絕形狀 {code, field})
k 'page_only: '\''只有這台 AIB 的內建頁能登記測試容器'\'', ' ''
# SSO1 送出別席的 seat_id(ebab8 22:39 已開席改帳號順序)
k 'await act('\''seat_acct_order'\'', { seat_id: s.seat_id, ids });' 'await act('\''seat_acct_order'\'', { seat_id: S.seats[0].seat_id, ids });'
# SSO2 改完沒重讀(ebab8 22:39 已開席改帳號順序)
k '    S.soSeat = null; await arLoad(true); // 改完(或被拒)一定重讀' '    S.soSeat = null; // 改完(或被拒)一定重讀'
# SSO3 歸檔的席也畫(ebab8 22:39 已開席改帳號順序)
k '    if (!s || isArch(s) || !SO_FAM.includes(k) || !soCan()) return '\'''\'';' '    if (!s || !SO_FAM.includes(k) || !soCan()) return '\'''\'';'
# SSO4 不是 Claude / Codex 也畫(ebab8 22:39 已開席改帳號順序)
k '    if (!s || isArch(s) || !SO_FAM.includes(k) || !soCan()) return '\'''\'';' '    if (!s || isArch(s) || !soCan()) return '\'''\'';'
# SSO5 沒寫下次才生效(ebab8 22:39 已開席改帳號順序)
k '<div class="apn sonext">改了下次換帳號時生效,不會打斷現在這一輪</div>' '<div class="apn sonext"></div>'
# SSO6 按到別席那格也送(ebab8 22:39 已開席改帳號順序)
k 'const A = S.soSeat; if (!A || A.seat !== box.dataset.soseat || A.busy) return true;' 'const A = S.soSeat; if (!A || A.busy) return true;'
# SSO7 別家的存檔也當這一位的(ebab8 22:39 已開席改帳號順序)
k 'return r && r.provider === k && Array.isArray(r.custom)' 'return r && Array.isArray(r.custom)'
# SSO8 沒改也出存檔鈕(ebab8 22:39 已開席改帳號順序)
k 'const save = S.ar && S.ar.d && now !== was ?' 'const save = S.ar && S.ar.d ?'
# SSO9 權限格沒放帳號順序(ebab8 22:39 已開席改帳號順序)
k '${msg}${typeof soSeatHtml === '\''function'\'' ? soSeatHtml(s) : '\'''\''}${ptLogHtml(s.seat_id)}' '${msg}${ptLogHtml(s.seat_id)}'
# SSO10 回到預設送空陣列(ebab8 22:39 已開席改帳號順序)
k 'const soIds = (A, k) => (A.so ? soList(A, k).map((a) => a.id) : null);' 'const soIds = (A, k) => (A.so ? soList(A, k).map((a) => a.id) : []);'
# SSO11 拒了不說原因(ebab8 22:39 已開席改帳號順序)
k 'catch (e) { m = { bad: true, text: '\''沒有存:'\'' + (soErr(e) || errText(e)) }; }' 'catch (e) { m = { bad: true, text: '\''沒有存'\'' }; }'
# RD1 預覽以外也讀(ebab8 22:39 換版補登卡)
k '    if (S.rdTried || !inPreview() || hasAct(SP_ADD) !== true) return;' '    if (S.rdTried || hasAct(SP_ADD) !== true) return;'
# RD2 每次畫都重讀(ebab8 22:39 換版補登卡)
k '    S.rdTried = true; if (!(S.sp && (S.sp.d || S.sp.busy))) spLoad();' '    if (!(S.sp && (S.sp.d || S.sp.busy))) spLoad();'
# RD3 can_add 不看(ebab8 22:39 換版補登卡)
k 'd.policy !== '\''loaded'\'' || d.can_add !== true || !W.length' 'd.policy !== '\''loaded'\'' || !W.length'
# RD4 清單空了卡還在(ebab8 22:39 換版補登卡)
k 'd.can_add !== true || !W.length || hasAct(SP_ADD) !== true) return '\'''\'';' 'd.can_add !== true || hasAct(SP_ADD) !== true) return '\'''\'';'
# RD5 卡不在等你決定(ebab8 22:39 換版補登卡)
k '${evBlkCtrl('\''dq'\'', true)}</div>${rd}${open ? prog + body : '\'''\''}</div>`;' '${evBlkCtrl('\''dq'\'', true)}</div>${open ? prog + body : '\'''\''}</div>`;'
# RD6 補登鈕沒接(ebab8 22:39 換版補登卡)
k '    if (x.closest('\''[data-rdadd]'\'')) { if (typeof spAdd === '\''function'\'') spAdd(); return; }' '    if (x.closest('\''[data-rdadd-x]'\'')) { if (typeof spAdd === '\''function'\'') spAdd(); return; }'
# RD7 開頁不叫(ebab8 22:39 換版補登卡)
k 'S.version = v; renderSoft(); if (typeof rdInit === '\''function'\'') rdInit(); if (typeof dryCheck' 'S.version = v; renderSoft(); if (typeof dryCheck'
# RD8 錯誤不顯示(ebab8 22:39 換版補登卡)
k 'bad = SP.amsg && SP.amsg.bad ? `<div class="aerr" role="alert">${esc(SP.amsg.text)}</div>` : '\'''\'';' 'bad = '\'''\'';'
# RD9 預覽以外也畫(ebab8 22:39 換版補登卡)
k '    if (!inPreview() || !d || d.policy !== '\''loaded'\''' '    if (!d || d.policy !== '\''loaded'\'''
# BG1 徽章不算補登卡(ebab8 22:48 補登卡算進徽章)
k '+ (rd ? 1 : 0), rest = all - n - (rd ? 1 : 0);' ', rest = all - n - (rd ? 1 : 0);'
# BG2 有卡還說沒有等你決定的(ebab8 22:48 補登卡算進徽章)
k 'rest || rd ? '\'''\'' : '\''<div class="empty">現在沒有等你決定的</div>'\''' 'rest ? '\'''\'' : '\''<div class="empty">現在沒有等你決定的</div>'\'''
# BG3 卡被算成下方的(ebab8 22:48 補登卡算進徽章)
k ', rest = all - n - (rd ? 1 : 0);' ', rest = all - n;'
# HRF1 夾具 r1 的 win-a(缺系統 ssh)說成缺鑰匙(6770f host_reach r1 夾具同步)
k 'h.code === '\''no_key'\'' && h.missing === '\''ssh'\'' ? R.no_ssh' 'h.code === '\''no_key'\'' && h.missing === '\''key'\'' ? R.no_ssh'
# SFC1 站碼形狀放寬(任何字都送)(3e53b 22:58 站碼 s-xxxxxx)
k '  const SF_CODE = /^s-[a-z0-9]{6}$/;' '  const SF_CODE = /^.+$/;'
# SFC2 站碼舊形狀(s+4 碼)(3e53b 22:58 站碼 s-xxxxxx)
k '  const SF_CODE = /^s-[a-z0-9]{6}$/;' '  const SF_CODE = /^s-?[a-z0-9]{4,6}$/;'
# SFC3 送出時不核形狀(3e53b 22:58 站碼 s-xxxxxx)
k 'sc = G && typeof G.site_code === '\''string'\'' && SF_CODE.test(G.site_code) ? G.site_code : '\'''\'', R' 'sc = G && typeof G.site_code === '\''string'\'' ? G.site_code : '\'''\'', R'
# GP01 標籤不看 pick_list(ebab8 23:01 GITHUB 分頁)
k '${FUNC_TABS.filter((k) => k !== '\''gp'\'' || hasAct('\''pick_list'\'') === true).map(' '${FUNC_TABS.filter((k) => k !== '\''gp'\'' || true).map('
# GP02 不送語系(ebab8 23:01 GITHUB 分頁)
k 'act('\''pick_list'\'', { lang: typeof askLang === '\''function'\'' ? askLang() : '\''zh-TW'\'' })' 'act('\''pick_list'\'', {})'
# GP03 出貨清單說成讀不到(ebab8 23:01 GITHUB 分頁)
k ''\''隨這版 AIB 出貨的清單'\'' + (' ''\''精選清單讀不到,顯示出貨版'\'' + ('
# GP04 revoked 不濾(ebab8 23:01 GITHUB 分頁)
k '&& typeof c.kind === '\''string'\'' && !(c.pick && c.pick.revoked));' '&& typeof c.kind === '\''string'\'');'
# GP05 網址不核(ebab8 23:01 GITHUB 分頁)
k 'const gpUrl = (u) => (typeof u === '\''string'\'' && /^https:\/\/(github\.com|gitlab\.com)\/[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+\/?$/.test(u) ? u : '\'''\'');' 'const gpUrl = (u) => (typeof u === '\''string'\'' ? u : '\'''\'');'
# GP06 標題不跳脫(ebab8 23:01 GITHUB 分頁)
k '<div class="gpcard"><div class="gph"><b>${esc(title)}</b>' '<div class="gpcard"><div class="gph"><b>${title}</b>'
# GP07 缺費用猜免費(ebab8 23:01 GITHUB 分頁)
k 'chip(GP_FEE[f.kind] || '\''費用未知'\'', f.kind === '\''free'\'' ? '\''ok'\'' : '\'''\'')' 'chip(GP_FEE[f.kind] || '\''免費'\'', f.kind === '\''free'\'' ? '\''ok'\'' : '\'''\'')'
# GP08 星數不帶日期(ebab8 23:01 GITHUB 分頁)
k 'chip(`GitHub ★${c.gh.stars}(${c.gh.as_of})`)' 'chip(`GitHub ★${c.gh.stars}`)'
# GP09 過期不警告(ebab8 23:01 GITHUB 分頁)
k 'c.stale === true ? chip('\''超過半年沒更新'\'', '\''warn'\'') : '\'''\'',' ''\'''\'','
# GP10 我的收藏不標未審(ebab8 23:01 GITHUB 分頁)
k 'c.pick && c.pick.from === '\''mine'\'' ? chip('\''未審'\'', '\''warn'\'') : '\'''\'',' ''\'''\'','
# GP11 Skill 不標讀進 AI(ebab8 23:01 GITHUB 分頁)
k 'c.reads_into_ai === true ? chip('\''內容會被 AI 讀進去'\'', '\''warn'\'') : '\'''\'',' ''\'''\'','
# GP12 評分不寫只存這台(ebab8 23:01 GITHUB 分頁)
k '<small class="gponly">只存在這台,不是別人的評分</small>' '<small class="gponly"></small>'
# GP13 短評不擋隱形字(ebab8 23:01 GITHUB 分頁)
k '    if (gpBadTxt(n)) { S.gp.msg = GP_ERR.bad_chars; return false; }' '    if (false) { S.gp.msg = GP_ERR.bad_chars; return false; }'
# GP14 短評不擋長度(ebab8 23:01 GITHUB 分頁)
k '    if ([...n].length > 280) { S.gp.msg = GP_ERR.text_too_long; return false; }' '    if (false) { S.gp.msg = GP_ERR.text_too_long; return false; }'
# GP15 清掉不送 null(ebab8 23:01 GITHUB 分頁)
k 'gpSave('\''item_rate'\'', { kind: c.kind, id: c.id, stars, note: stars === null || !n ? null : n });' 'gpSave('\''item_rate'\'', { kind: c.kind, id: c.id, stars: stars || 1, note: stars === null || !n ? null : n });'
# GP16 分類上限不擋(ebab8 23:01 GITHUB 分頁)
k '    if (t.length > 50) { S.gp.msg = GP_ERR.too_many_tags; return false; }' '    if (false) { S.gp.msg = GP_ERR.too_many_tags; return false; }'
# GP17 存完一律整份重讀(ebab8 23:01 GITHUB 分頁;c2f0b picks5 回 item 不是整張卡)
k '    try { const r = await act(kind, body); if (!gpApply(r, body)) {' '    try { const r = await act(kind, body); if (true) {'
# GP18 錯誤碼原樣顯示(ebab8 23:01 GITHUB 分頁)
k '(typeof c === '\''string'\'' && /^[a-z_]{1,40}$/.test(c) ? '\''沒存成功('\'' + c + '\'')'\'' : '\''沒存成功'\'')' '(typeof c === '\''string'\'' ? '\''沒存成功('\'' + c + '\'')'\'' : '\''沒存成功'\'')'
# GP19 評分鈕不看 act(ebab8 23:01 GITHUB 分頁)
k '${hasAct('\''item_rate'\'') === true ? `<button type="button" class="k" data-gprate' '${true ? `<button type="button" class="k" data-gprate'
# GP20 點擊沒接(ebab8 23:01 GITHUB 分頁)
k '    if (x.closest('\''.gpwrap,.gpin'\'') && typeof gpClick === '\''function'\'' && gpClick(x)) return;' '    if (false && x.closest('\''.gpwrap,.gpin'\'') && typeof gpClick === '\''function'\'' && gpClick(x)) return;'
# GP21 打字不記(ebab8 23:01 GITHUB 分頁)
k 'S.gp.f[e.target.dataset.gpf] = e.target.value; const n' 'const n'
# GP22 分類名不照語系(ebab8 23:01 GITHUB 分頁)
k 'const l = typeof askLang === '\''function'\'' ? askLang() : '\''zh-TW'\''; return n && typeof n === '\''object'\'' ? String(n[l] || n['\''zh-TW'\''] || k) : String(k);' 'return n && typeof n === '\''object'\'' ? String(n['\''zh-TW'\''] || k) : String(k);'
# GP23 沒裝舊版不提(ebab8 23:01 GITHUB 分頁)
k 'c.installed.commit !== c.commit ? chip('\''這台裝的是舊版'\'', '\''warn'\'') : '\'''\'',' 'false ? chip('\''這台裝的是舊版'\'', '\''warn'\'') : '\'''\'','
# GP24 篩選我的分類失效(ebab8 23:01 GITHUB 分頁)
k 'Array.isArray(c.my_tags) && c.my_tags.includes(ft.slice(2)));' 'true);'
# GP25 別張的結果也套(c2f0b picks5 回傳形狀)
k 'const key = body.kind + '\''/'\'' + body.id, c = r.item === key ? gpFind(key) : null;' 'const key = body.kind + '\''/'\'' + body.id, c = gpFind(key);'
# GP26 分類結果不套(c2f0b picks5 回傳形狀)
k 'c.my_tags = r.my_tags.filter((t) => typeof t === '\''string'\''); return true; }' 'return false; }'
# GP27 評分結果不套(c2f0b picks5 回傳形狀)
k 'c.my_rating = r.my_rating && typeof r.my_rating === '\''object'\'' ? r.my_rating : null; return true; }' 'return false; }'
# DRP1 回應不讀 dry_run(08de5 預覽試跑頁面)
k 'if (j && typeof j === '\''object'\'' && !Array.isArray(j) && typeof dryNote === '\''function'\'') dryNote(j);' 'if (false) dryNote(j);'
# DRP2 沒帶欄位就關色帶(08de5 預覽試跑頁面)
k '    if (S.dryRun === true && !S.dryAsk) { S.dryAsk = setTimeout(() => { S.dryAsk = null; dryCheck(); }, 3000); }' '    if (S.dryRun === true) { S.dryRun = false; }'
# DRP3 明說 false 不關(08de5 預覽試跑頁面)
k '    if (j.dry_run === false) { const was = S.dryRun === true; S.dryRun = false;' '    if (j.dry_run === false) { const was = S.dryRun === true;'
# DRP4 band 不濾隱形字(08de5 預覽試跑頁面)
k 'typeof j.band === '\''string'\'' && j.band.length <= 80 && !/[\p{Cc}\p{Cf}]/u.test(j.band)' 'typeof j.band === '\''string'\'''
# DRP5 沒 act 也問(08de5 預覽試跑頁面)
k 'async function dryCheck() { if (hasAct('\''dryrun_state'\'') !== true) return;' 'async function dryCheck() {'
# DRP6 開頁不問(08de5 預覽試跑頁面)
k 'if (typeof dryCheck === '\''function'\'' && inPreview()) dryCheck(); }' '}'
# DRP7 試跑也輪詢(08de5 預覽試跑頁面)
k '    if (first.dry_run === true) {' '    if (false) {'
# DRP8 試跑結果卡不帶 would(08de5 預覽試跑頁面)
k '      fpcDone(card, true, '\'''\'', out.would && typeof out.would === '\''object'\'' ? out.would : {}); return out;' '      fpcDone(card, true, '\'''\''); return out;'
# DRP9 不支援的也送(08de5 預覽試跑頁面)
k '    if (S.dryRun === true && !DRY_ACTS.includes(type)) throw' '    if (false && S.dryRun === true && !DRY_ACTS.includes(type)) throw'
# DRP10 等到一半切試跑寫已執行(08de5 預覽試跑頁面)
k 'fpcDone(card, true, '\'''\'', dr ? (out.would && typeof out.would === '\''object'\'' ? out.would : {}) : null); return out; }' 'fpcDone(card, true, '\'''\'', null); return out; }'
# DRP11 試跑卡 4 秒就收(08de5 預覽試跑頁面)
k 'if (!(ok && o.would)) FPC.hide = setTimeout(' 'FPC.hide = setTimeout('
# DRP12 would 路徑不跳脫(08de5 預覽試跑頁面)
k 'return `<li>${esc(nm + ex)}</li>`; }).join('\'''\'');' 'return `<li>${nm + ex}</li>`; }).join('\'''\'');'
# DRP13 理由碼原樣顯示(08de5 預覽試跑頁面)
k 'ex = typeof rc === '\''string'\'' && /^[a-z_]{1,40}$/.test(rc) ? '\''('\'' + (DRY_WHY[rc] || rc) + '\'')'\''' 'ex = typeof rc === '\''string'\'' ? '\''('\'' + (DRY_WHY[rc] || rc) + '\'')'\'''
# DRP14 不截 10 項(08de5 預覽試跑頁面)
k 'a.slice(0, 10).map((x) =>' 'a.map((x) =>'
# DRP15 空清單沒白話(08de5 預覽試跑頁面)
k '    return parts || '\''<div class="fpdry"><b>這一次不會動到任何東西</b></div>'\'';' '    return parts;'
# DRP16 試跑卡寫已執行(08de5 預覽試跑頁面)
k '(o.would ? `<div class="fph"><b>試跑:沒有寫入。</b>' '(false ? `<div class="fph"><b>試跑:沒有寫入。</b>'
# DRP17 清理試跑改畫面(08de5 預覽試跑頁面)
k '      if (res && res.dry_run === true) { O.msg = DRY_MSG; render(); return; } // 試跑:畫面不動、不重讀主機' '      // knife DRP17'
# DRP18 501 沒白話(08de5 預覽試跑頁面)
k '  const OPT_ERR = { dry_run_unsupported: '\''試跑中,這個動作不會做'\'', already_lowered: '\''已經降過優先級'\'',' '  const OPT_ERR = {'
# GQ1 舊 aibd 也出(ebab8 23:10 Q3 三分頁)
k '    if (!C || !('\''my_rating'\'' in C) || !['\''plugin'\'', '\''skill'\'', '\''theme'\''].includes(C.kind)' '    if (!C || !['\''plugin'\'', '\''skill'\'', '\''theme'\''].includes(C.kind)'
# GQ2 三分頁堆滿未知(ebab8 23:10 Q3 三分頁)
k '    ].filter((x, i) => full || i < 3 || (x && !/:未知/.test(x))).join('\'''\'');' '    ].join('\'''\'');'
# GQ3 卡沒記下(ebab8 23:10 Q3 三分頁)
k '    (S.gpReg || (S.gpReg = {}))[gpKey(C)] = C;' '    S.gpReg = S.gpReg || {};'
# GQ4 找卡不看三分頁(ebab8 23:10 Q3 三分頁)
k 'return hit || (S.gpReg && S.gpReg[key]) || null; }' 'return hit || null; }'
# GQ5 套不上不重讀那一頁(ebab8 23:10 Q3 三分頁)
k 'const rl = body.kind === '\''skill'\'' ? skLoad : body.kind === '\''theme'\'' ? thLoad : body.kind === '\''plugin'\'' ? plgLoad : gpLoad;' 'const rl = gpLoad;'
# GQ6 詳情沒接(ebab8 23:10 Q3 三分頁)
k '<span class="pdv">—</span></div>'\''}</div>${typeof gpInHtml === '\''function'\'' ? gpInHtml(C) : '\'''\''}</div>`;' '<span class="pdv">—</span></div>'\''}</div></div>`;'
# GQ7 三分頁點擊沒接(ebab8 23:10 Q3 三分頁)
k '    if (x.closest('\''.gpwrap,.gpin'\'') && typeof gpClick' '    if (x.closest('\''.gpwrap'\'') && typeof gpClick'
# CSZ1 沒掃描清單寫 0 MB(ebab8 23:16)
k '(!sel.length ? '\''大小未知(這頁沒有掃描清單)'\'' : typeof optSize' '(false ? '\''大小未知(這頁沒有掃描清單)'\'' : typeof optSize'
# DRP19 試跑中途結束仍猜計畫(3e53b 9c971 N1)
k '      if (!(out && out.dry_run === true)) { fpcDone(card, false,' '      if (false) { fpcDone(card, false,'
# DRG1 試跑中進度樹 501 就丟錯(08de5 6e5aa L2)
k ' || e.status === 503 || e.reason === '\''dry_run_unsupported'\''))) throw e; } // 08de5' ' || e.status === 503))) throw e; } // 08de5'
# DRG2 試跑中開文件沒白話
k 'bad = r.status === 501 && j.reason === '\''dry_run_unsupported'\'' ?' 'bad = false ?'
# DRG3 主機清單搬出 allSettled
k 'soft(get('\''/api/v1/usage'\'', bopt)), soft(get('\''/api/v1/hosts'\'', bopt)),' 'soft(get('\''/api/v1/usage'\'', bopt)),'
# BRL1 Copilot 對照漏(ebab8 11-29 04:42 品牌 Logo)
k 'copilot: '\''copilot'\'', github: '\''copilot'\'', agy:' 'github: '\''copilot'\'', agy:'
# BRL2 Antigravity 對照漏(ebab8 11-29 04:42 品牌 Logo)
k 'agy: '\''agy'\'', antigravity: '\''agy'\'', gemini: '\''agy'\'' };' 'antigravity: '\''agy'\'', gemini: '\''agy'\'' };'
# BRL3 不用官方檔(ebab8 11-29 04:42 品牌 Logo)
k '    if (src) return `<img class="lgi lgi-${k}" src="${src}" alt="" draggable="false">`;' '    if (false) return `<img class="lgi lgi-${k}" src="${src}" alt="" draggable="false">`;'
# BRL4 Antigravity 沒接官方檔(ebab8 11-29 04:53)
k '    agy: '\''data:image/png;base64,' '    agz: '\''data:image/png;base64,'
# BRL5 查不到就當 Claude(ebab8 11-29 04:42 品牌 Logo)

# BRL6 頭像沒接標誌(ebab8 11-29 04:42 品牌 Logo)

# BRL7 新增夥伴分頁沒標誌(ebab8 11-29 04:42 品牌 Logo)
k '${typeof brandBox === '\''function'\'' ? brandBox(p.key) : '\'''\''}${esc(p.name)}</button>`' '${esc(p.name)}</button>`'
# BRL8 權限視窗席清單仍寫死(ebab8 11-29 04:42 品牌 Logo)
k '${typeof brandBox === '\''function'\'' ? brandBox(x.provider, '\''apmav'\'') :' '${false ? brandBox(x.provider, '\''apmav'\'') :'
# BRL9 兩家同一格(ebab8 11-29 04:42 品牌 Logo)
k '  const BRAND = { claude: '\''bc'\'', codex: '\''bx'\'', agy: '\''bg'\'', grok: '\''bk'\'', copilot: '\''bp'\'' };' '  const BRAND = { claude: '\''bc'\'', codex: '\''bx'\'', agy: '\''bg'\'', grok: '\''bk'\'', copilot: '\''bc'\'' };'
# BRL10 對照取到原型(3e53b a0939 N1)
k 'return Object.prototype.hasOwnProperty.call(PV_KEY, x) ? PV_KEY[x] : '\'''\''; }; // 3e53b' 'return PV_KEY[x] || '\'''\''; }; // 3e53b'
# BRL5 查不到就當 Claude(改到單一入口)
k '  function seatAvatar(s) { return brandAvatar(s && s.provider); }' '  function seatAvatar(s) { return brandAvatar((s && s.provider) || '\''claude'\''); }'
# BRL6 頭像沒接標誌
k 'aria-label="${esc(tip)}">${av.mark}${isLegacy(s) ?' 'aria-label="${esc(tip)}">${isLegacy(s) ?'
# BRL11 席位頭像繞過單一入口
k '    const av = seatAvatar(s), b = av.cls;' '    const av = brandAvatar(s.provider), b = av.cls;'
# BRL12 入口不給官方圖
k '  const brandAvatar = (p) => { const k = pvKey(p); return { key: k, cls: BRAND[k] || '\''bn'\'', mark: brandMark(k) }; };' '  const brandAvatar = (p) => { const k = pvKey(p); return { key: k, cls: BRAND[k] || '\''bn'\'', mark: brandMark('\'''\'') }; };'
# DD1 選單關著也列清單(ebab8 11-29 04:47 品牌分頁重做)
k 'const open = S.dd === key && !dis, cur' 'const open = !dis, cur'
# DD2 選中那項沒標(ebab8 11-29 04:47 品牌分頁重做)
k 'class="ddo${o.sel ? '\'' on'\'' : '\'''\''}" aria-selected="${!!o.sel}"' 'class="ddo" aria-selected="false"'
# DD3 灰的那項也能選(ebab8 11-29 04:47 品牌分頁重做)
k '    const o = x.closest('\''[data-ddpick]'\''); if (o) { if (!o.disabled) {' '    const o = x.closest('\''[data-ddpick]'\''); if (o) { if (true) {'
# DD4 點別處不收(ebab8 11-29 04:47 品牌分頁重做)
k '    if (S.dd && !x.closest('\''.dd'\'')) { S.dd = null; render(); }' '    if (false) { S.dd = null; render(); }'
# DD5 選了沒交給 ddPick(ebab8 11-29 04:47 品牌分頁重做)
k 'S.dd = null; ddPick(k, o.dataset.ddv); render(); ddFocus(k, false);' 'S.dd = null; render(); ddFocus(k, false);'
# DD6 選單裡上下鍵不動(ebab8 11-29 04:47 品牌分頁重做)
k '(i + (e.key === '\''ArrowDown'\'' ? 1 : -1) + n) % n;' 'i;'
# HL1 說明沒收(照畫在分頁裡)(ebab8 11-29 04:47 品牌分頁重做)
k 'if (Array.isArray(apHelpSink)) { apHelpSink.push(h); return '\'''\''; } return h;' 'return h;'
# HL2 說明預設展開(ebab8 11-29 04:47 品牌分頁重做)
k '${S.apHelp ? `<div class="aphx">${apH.join('\'''\'')}</div>` : '\'''\''}</div>`;' '${`<div class="aphx">${apH.join('\'''\'')}</div>`}</div>`;'
# HL3 席位面板也被收走(ebab8 11-29 04:47 品牌分頁重做)
k '} finally { apH = apHelpSink || []; apHelpSink = null; }' '} finally { apH = apHelpSink || []; }'
# SG1 拖曳不看右鍵(ebab8 11-29 04:47 品牌分頁重做)
k 'if (!g || (e.pointerType === '\''mouse'\'' && e.button !== 0)) return;' 'if (!g) return;'
# SG2 把手沒擋觸控捲動(ebab8 11-29 04:47 品牌分頁重做)
kc '.sorow .sogrip{touch-action:none;' '.sorow .sogrip{'
# SG3 把手上下鍵方向反了(ebab8 11-29 04:47 品牌分頁重做)
k 'if (soPut(A, id, i + (e.key === '\''ArrowDown'\'' ? 1 : -1))) { render(); soGripFocus(A, id); }' 'if (soPut(A, id, i + (e.key === '\''ArrowDown'\'' ? -1 : 1))) { render(); soGripFocus(A, id); }'
# RS1 網址主機不比對(Andy 11-29 04:58 重設券鈕)
k '    if (!e || e[0] !== RESET_HOST[k] || !/^[a-z0-9.-]+$/.test(e[0])' '    if (!e || !/^[a-z0-9.-]+$/.test(e[0])'
# RS2 路徑可帶查詢字串(Andy 11-29 04:58 重設券鈕)
k '|| !/^\/[a-z0-9/_-]*$/.test(e[1])) return '\'''\'';' '|| !/^\/[a-z0-9/_?=-]*$/.test(e[1])) return '\'''\'';'
# RS3 新分頁沒擋 opener(Andy 11-29 04:58 重設券鈕)
k 'target="_blank" rel="noopener noreferrer">到 ${esc(name)} 官方頁' 'target="_blank">到 ${esc(name)} 官方頁'
# RS5 品牌分頁沒接鈕(Andy 11-29 04:58 重設券鈕)
k '+ apQuota(p) + (typeof resetRow === '\''function'\'' && typeof pvKey === '\''function'\'' ? resetRow(pvKey(p.id), p.name) : '\'''\'');' '+ apQuota(p);'
# AG2 燈只靠顏色(字形一樣)(Andy 11-29 05:04 AI 登入宮格)
k 'full: ['\''已達上限'\'', '\''!'\''], relog: ['\''要重登'\'', '\''↻'\''],' 'full: ['\''已達上限'\'', '\''●'\''], relog: ['\''要重登'\'', '\''●'\''],'
# AG3 詳情畫在格子裡(不在宮格下方)(Andy 11-29 05:04 AI 登入宮格)
k '${pg.items.join('\'''\'')}</div>${grid ? acgDetail : '\'''\''}${pg.nav}' '${pg.items.join('\'''\'')}${grid ? acgDetail : '\'''\''}</div>${pg.nav}'
# AG4 同時展開多家(Andy 11-29 05:04 AI 登入宮格)
k 'S.acuGrid = S.acuGrid === k ? null : k; render();' 'S.acuGrid = k; render();'
# AG5 長提示跑回格子(Andy 11-29 05:04 AI 登入宮格)
k '<span class="acgi">${typeof brandBox === '\''function'\'' ? brandBox(k) : '\'''\''}<span class="acgd' '${note}<span class="acgi">${typeof brandBox === '\''function'\'' ? brandBox(k) : '\'''\''}<span class="acgd'
# AG6 名字沒截斷會撐格(Andy 11-29 05:04 AI 登入宮格)
kc '.acgn{max-width:100%;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;' '.acgn{'
# AG7 宮格瀏覽器回原生 select(Andy 11-29 05:04 AI 登入宮格)
k '${typeof ddHtml === '\''function'\'' ? `<span class="acgbl">重綁用</span>${ddHtml(' '${false ? `<span class="acgbl">重綁用</span>${ddHtml('
# AG8 宮格第三家又叫 Gemini(Andy 11-29 05:04 AI 登入宮格)
k '['\''gemini'\'', '\''Antigravity'\'']' '['\''gemini'\'', '\''Gemini'\'']'
# AG9 瀏覽器鍵沒擋怪字(Andy 11-29 05:04 AI 登入宮格)
k 'if (!['\''claude'\'', '\''codex'\'', '\''gemini'\'', '\''copilot'\'', '\''grok'\''].includes(pv)) return; S.rlBrowser[pv] = String(v);' 'S.rlBrowser[pv] = String(v);'
# OW1 表內字詞沒查(08de5 IFACE-open-refused-why 11-29)
k 'if (r && Object.prototype.hasOwnProperty.call(OPEN_WHY, r)) return OPEN_WHY[r];' 'if (false) return OPEN_WHY[r];'
# OW2 表外字詞不寫字詞(08de5 IFACE-open-refused-why 11-29)
k '/^[a-z0-9_]{1,48}$/.test(r) ? '\''開不起來('\'' + r + '\'')'\'' : '\''開不起來'\''' 'false ? '\''開不起來('\'' + r + '\'')'\'' : '\''開不起來'\'''
# OW3 表外字詞不擋怪字(08de5 IFACE-open-refused-why 11-29)
k '/^[a-z0-9_]{1,48}$/.test(r) ? '\''開不起來('\'' + r + '\'')'\''' '/./.test(r) ? '\''開不起來('\'' + r + '\'')'\'''
# OW4 原型鍵當表內(08de5 IFACE-open-refused-why 11-29)
k 'if (r && Object.prototype.hasOwnProperty.call(OPEN_WHY, r)) return OPEN_WHY[r];' 'if (r && OPEN_WHY[r]) return OPEN_WHY[r];'
# OW5 重開表外不走 openWhy(08de5 IFACE-open-refused-why 11-29)
k 'W[r] : r ? openWhy(r) : '\''接回條件不合'\''; };' 'W[r] : r ? r : '\''接回條件不合'\''; };'
# OW6 開席沒讀 session_error(08de5 IFACE-open-refused-why 11-29)
k 'note += '\'';席建好了但程式沒開起來:'\'' + openWhy(r.session_error.why, r.session_error.message);' 'note += '\'''\'';'
# OW7 搭檔沒讀 session_error(08de5 IFACE-open-refused-why 11-29)
k 'g.ok = !(r.session_error && typeof r.session_error === '\''object'\'');' 'g.ok = true;'
# OW8 換舊筆鍵丟掉(08de5 IFACE-open-refused-why 11-29)
k 'replaces: typeof w.replaces === '\''string'\'' && w.replaces ? w.replaces : null,' 'replaces: null,'
# OW9 換舊筆鍵不驗型別(08de5 IFACE-open-refused-why 11-29)
k 'replaces: typeof w.replaces === '\''string'\'' && w.replaces ? w.replaces : null,' 'replaces: w.replaces || null,'
# OW10 版本表少一家(08de5 IFACE-open-refused-why 11-29)
k 'agy_version: '\''這台登記的 Antigravity 不是 AIB 驗過的版本;'\'' + SP_FIX, ' ''
# RS6 Codex 重設網址主機不比(ebab8 05:14 Andy 四網址正確)
k 'codex: '\''chatgpt.com'\'', copilot:' 'codex: '\''openai.com'\'', copilot:'
# OW11 無簽章列不醒目(ebab8 05:17)
kc '.spnosig{color:var(--gold);font-weight:700;font-size:inherit}' '.spnosig{}'
# OW12 確認框沒寫無簽章(3e53b 05:2x N1)
k '.filter((w) => !w.signer).map((w) =>' '.filter((w) => false).map((w) =>'
# OW13 已停的席不顯示上次被擋原因(08de5 feda50dc4a)
k '${seatModeTag(s.mode)}${rw}${repoTag(s)}' '${seatModeTag(s.mode)}${repoTag(s)}'
# OW14 在跑的席也顯示上次被擋
k 'const rw = !(se && se.state === '\''running'\'') && typeof s.start_refused_why' 'const rw = true && typeof s.start_refused_why'
# PRC1 種類不擋怪字(08de5 d632e01c3d 重設券 11-29)
k '/^[A-Za-z0-9_]{1,32}$/.test(x.kind) && Number.isInteger(x.count)' 'true && Number.isInteger(x.count)'
# PRC2 張數不設上限(08de5 d632e01c3d 重設券 11-29)
k 'x.count > 0 && x.count <= 50).slice(0, 50);' 'x.count > 0).slice(0, 50);'
# PRC3 名稱沒 esc(08de5 d632e01c3d 重設券 11-29)
k '<span class="aprci">${esc(nm)} × ${x.count}' '<span class="aprci">${nm} × ${x.count}'
# PRC4 沒 available 不加總(08de5 d632e01c3d 重設券 11-29)
k 'R.available : Math.min(50, L.reduce((a, x) => a + x.count, 0));' 'R.available : 0;'
# PRC5 原型鏈上的 codex 也算(08de5 d632e01c3d 重設券 11-29)
k 'Object.prototype.hasOwnProperty.call(P, '\''codex'\'') ? P.codex : null' 'P.codex'
# PRC6 券沒接進重設列(08de5 d632e01c3d 重設券 11-29)
k 'return (typeof resetCredits === '\''function'\'' ? resetCredits(k) : '\'''\'') + (h ?' 'return '\'''\'' + (h ?'
# PMS1 抬頭不加實際模型(08de5 f581e82143 model_seen 11-29)
k 's.model].filter(Boolean).join('\'' '\''), modelSeen(s)].filter(Boolean)' 's.model].filter(Boolean).join('\'' '\''), '\'''\''].filter(Boolean)'
# PMS2 實際模型不驗形狀(08de5 f581e82143 model_seen 11-29)
k '/^[A-Za-z0-9 ._()/-]{1,64}$/.test(s.model_seen) && s.model_seen !== s.model' 'true && s.model_seen !== s.model'
# PMS3 相同時寫兩次(08de5 f581e82143 model_seen 11-29)
k '&& s.model_seen !== s.model ? s.model_seen : '\'''\'');' '? s.model_seen : '\'''\'');'
# OW15 grok_compat_env 沒白話(08de5 0c7fa17e89)
k "    grok_compat_env: 'Grok 席要關掉別家設定的開關沒設齊(AIB 的問題),請聯絡我們', // 08de5 0c7fa17e89" ''
# COL1 左欄抬頭還是「左欄」(Andy 11-29 05:39 / 05:41)
k '<div class="box lcolhd"><b>${esc(uiW('\''col_l'\''))}</b>' '<div class="box lcolhd"><b>左欄</b>'
# COL2 繁中左欄抬頭字錯(Andy 11-29 05:39 / 05:41)
k 'col_l: '\''功能'\'', func: '\''模組'\'',' 'col_l: '\''左欄'\'', func: '\''模組'\'','
# COL3 那一塊沒改模組(Andy 11-29 05:39 / 05:41)
k 'col_l: '\''功能'\'', func: '\''模組'\'',' 'col_l: '\''功能'\'', func: '\''功能'\'','
# COL4 英文模組字缺(Andy 11-29 05:39 / 05:41)
k 'col_l: '\''Features'\'', func: '\''Modules'\'',' 'col_l: '\''Features'\'', func: '\''Features'\'','
# OW16 agy 外掛名字沒列(08de5 8dd67724f9 11-29)
k 'if (r === '\''agy_plugins'\'') { const N = agyPlugNames(msg); if (N.length)' 'if (r === '\''agy_plugins'\'') { const N = []; if (N.length)'
# OW17 外掛名字不驗白名單(08de5 8dd67724f9 11-29)
k '.filter((n) => /^[A-Za-z0-9._-]{1,64}$/.test(n)).slice(0, 8)' '.slice(0, 8)'
# OW18 外掛名字不限 8 個(08de5 8dd67724f9 11-29)
k '.test(n)).slice(0, 8) : []; }' '.test(n)) : []; }'
# OW19 開席沒把 message 帶進去(08de5 8dd67724f9 11-29)
k '程式沒開起來:'\'' + openWhy(r.session_error.why, r.session_error.message);' '程式沒開起來:'\'' + openWhy(r.session_error.why);'
# BN1 頂列鈕還叫多席工作台(Andy 05:42 / 05:44)
k ''\''zh-TW'\'': { brand: '\''AIB 多 AI 工作區'\'',' ''\''zh-TW'\'': { brand: '\''多席工作台'\'','
# BN2 英文名沒改(Andy 05:44 全改)
k 'en: { brand: '\''AIB Multi-AI Workspace'\'',' 'en: { brand: '\''Multi-Seat'\'','
# BN3 分頁標題沒改(Andy 05:44 全改)
ki '<title>AIB 多 AI 工作區</title>' '<title>多席工作台</title>'
# LGA1 分頁鈕沒垂直置中(Andy 11-29 05:52 logo 跑位)
kc '.adlg .aptabs button{display:inline-flex;align-items:center;justify-content:center;gap:6px;line-height:1.2}' '.adlg .aptabs button{line-height:1.2}'
# LGA2 方框又只換右框(Andy 11-29 05:52 logo 跑位)
kc '.aptabs .lg.sm,.seg .lg{width:20px;height:20px;margin:0;padding:0;vertical-align:middle;border:1px solid rgba(255,255,255,.18);flex:none}' '.aptabs .lg.sm,.seg .lg{flex:none}'
# LGA3 ⊘ 帶空白跑位(Andy 11-29 05:52 logo 跑位)
kc '.adlg .aptabs button.off::before{content:"⊘";font-size:.9em;line-height:1;flex:none}' '.adlg .aptabs button.off::before{flex:none}'
# RND1 頭像又變方底圓角(Andy 11-29 05:54 / 05:56)
kc 'border-color:rgba(255,255,255,.18);border-radius:50%;aspect-ratio:1 / 1;box-sizing:border-box}' 'border-color:rgba(255,255,255,.18);border-radius:6px;aspect-ratio:1 / 1;box-sizing:border-box}'
# RND2 新增夥伴列頭像方角(Andy 11-29 05:54 / 05:56)
kc '.apmav.lg{width:26px;height:26px;border-radius:50%;' '.apmav.lg{width:26px;height:26px;border-radius:8px;'
# WS1 打開工作台(Andy 11-29 05:54 / 05:56)
k 'progStart('\''打開工作區'\'', LOAD,' 'progStart('\''打開工作台'\'', LOAD,'
# WS2 配對好了正在打開工作台(Andy 11-29 05:54 / 05:56)
k '<span>配對好了,正在打開工作區…</span>' '<span>配對好了,正在打開工作台…</span>'
# MV1 下拉沒帶實際 id(08de5 0d2bf29e8a seen_id 11-29)
k '+ (typeof m.seen_id === '\''string'\'' && m.seen_id !== m.id' '+ (false && m.seen_id !== m.id'
# MV2 實際 id 不驗形狀(08de5 0d2bf29e8a seen_id 11-29)
k '&& /^[A-Za-z0-9 ._()/-]{1,64}$/.test(m.seen_id) ? '\'' · '\'' + m.seen_id : '\'''\''),' '? '\'' · '\'' + m.seen_id : '\'''\''),'
# MV3 相同 id 也寫兩次(08de5 0d2bf29e8a seen_id 11-29)
k 'typeof m.seen_id === '\''string'\'' && m.seen_id !== m.id && /^' 'typeof m.seen_id === '\''string'\'' && /^'
# MV4 seen 列用了 aibd 的 label(08de5 0d2bf29e8a seen_id 11-29)
k 'label: (m.source === '\''seen'\'' ? m.id : String(' 'label: (false ? m.id : String('
# MV5 seen 列沒標用過(ebab8 06:00)
k 'used: m.used === true || m.source === '\''seen'\'' }))' 'used: m.used === true }))'
# TQ1 額度用完仍寫回合出錯(ebab8 11-29 06:06 供應商額度)
k 'const tw = j.is_error ? turnWhy(j.why, bn) : '\'''\'';' 'const tw = '\'''\'';'
# TQ2 表外字詞當表內(ebab8 11-29 06:06 供應商額度)
k 'typeof w === '\''string'\'' && Object.prototype.hasOwnProperty.call(TURN_WHY, w) ? TURN_WHY[w](nm) : '\'''\'';' 'typeof w === '\''string'\'' && TURN_WHY[w] ? String(TURN_WHY[w](nm)) : '\'''\'';'
# TQ3 原始行沒收進細節(ebab8 11-29 06:06 供應商額度)
k 'if (tw && errAt.length) {' 'if (false) {'
# TQ4 沒附官方頁鈕(ebab8 11-29 06:06 供應商額度)
k '${tw && typeof resetRow === '\''function'\'' ? resetRow(bk, bn) : '\'''\''}' '${'\'''\''}'
# TQ5 上一回合的 stderr 混進來(ebab8 11-29 06:06)
k '        errAt = [];' '        ;'
# TQ6 被砍回合的 stderr 併進下一回合(3e53b N2)
k '{ errAt = []; rows.push(' '{ rows.push('
# BNM1 抬頭又寫 Agy(f163c N / ebab8 11-29 06:11)
k 'agy: '\''Antigravity'\'', grok: '\''Grok'\'', copilot: '\''Copilot'\'' }; // f163c N' 'agy: '\''Agy'\'', grok: '\''Grok'\'', copilot: '\''Copilot'\'' }; // f163c N'
# BNM2 原型鍵當品牌名(f163c N / ebab8 11-29 06:11)
k 'return Object.prototype.hasOwnProperty.call(BRAND_NAME, k) ? BRAND_NAME[k] :' 'return BRAND_NAME[k] ? BRAND_NAME[k] :'
# LGB1 圖又用 % 高度撐(codex 28×36)(Andy 11-29 06:12 / ebab8 MEASURE-logo-n61b)
kc '.lg .lgi-codex{padding:0}' '.lg .lgi-codex{width:128%;height:128%;max-width:none}'
# LGB2 圖不絕對置中(Andy 11-29 06:12 / ebab8 MEASURE-logo-n61b)
kc '.lg .lgi{position:absolute;inset:0;width:100%;height:100%;' '.lg .lgi{width:64%;height:64%;'
# LGB3 頭像外環跟著內容變高(Andy 11-29 06:12 / ebab8 MEASURE-logo-n61b)
kc '.pp .ppi:not(:hover):not(:focus-within){width:30px;height:30px;box-sizing:border-box;overflow:hidden}' '.pp .ppi:not(:hover):not(:focus-within){}'
# LGB4 外環裡又一圈內框(Andy 11-29 06:12 / ebab8 MEASURE-logo-n61b)
kc '.pp .ppi .lg.bn{border-color:transparent}' '.pp .ppi .lg.bn{}'
# LGB5 小號 codex 又放大(Andy 11-29 06:12 / ebab8 MEASURE-logo-n61b)
kc '.lg.sm .lgi-codex{padding:0}' '.lg.sm .lgi-codex{width:150%;height:150%}'
# Andy 11-29 06:53:全收 / 全開 / 回預設 四語,六顆鈕讀字典
# FB1 繁中「全收」字錯
k 'fold_all: '\''全收'\'', open_all: '\''全開'\'', reset_lay: '\''回預設'\'',' 'fold_all: '\''收'\'', open_all: '\''全開'\'', reset_lay: '\''回預設'\'','
# FB2 英文三顆鈕沒譯
k 'fold_all: '\''Collapse all'\'', open_all: '\''Expand all'\'', reset_lay: '\''Reset'\'',' 'fold_all: '\''全收'\'', open_all: '\''Expand all'\'', reset_lay: '\''Reset'\'','
# FB3 韓文少了滑過提示
k 'reset_lay_t: '\''기본 순서와 펼침 상태로 되돌리기'\'',' 'reset_lay_t: '\'''\'','
# FB4 左欄的全收鈕寫死中文
k 'data-lfoldall="1" title="${esc(uiW('\''fold_all_t'\''))}">${esc(uiW('\''fold_all'\''))}</button>' 'data-lfoldall="1" title="全部收合">全收</button>'
# FB5 事件欄的回預設鈕寫死中文
k 'data-evreset="1" title="'\'' + esc(uiW('\''reset_lay_t'\'')) + '\''">'\'' + esc(uiW('\''reset_lay'\'')) + '\''</button>'\''' 'data-evreset="1" title="恢復預設順序與展開狀態">回預設</button>'\'''
# pushcard-r2 重做(ebab8 11-29 06:54 精簡版;08de5 win4 窗的順序):指紋卡跟系統窗同順序、名字截 8
# PGWO1 新增模板卡的名字沒截
k '['\''權限模板'\'', fpCut(b.name, FP_NAME_SHOWN)], ['\''開的項目'\'', ptWords(b.items) || '\''什麼都不開'\'', true]]],' '['\''權限模板'\'', b.name], ['\''開的項目'\'', ptWords(b.items) || '\''什麼都不開'\'', true]]],'
# PGWO2 改模板卡標題又放名字
k 'return ['\''改權限模板'\'', [['\''底'\''' 'return ['\''改權限模板「'\'' + b.name + '\''」'\'', [['\''底'\'''
# PGWO3 套用卡的模板名沒截
k '['\''模板'\'', o ? fpCut(o.name, FP_NAME_SHOWN) : b.tpl_uid]' '['\''模板'\'', o ? o.name : b.tpl_uid]'
# PGWO4 開席卡人格排在品牌前
k '[['\''品牌'\'', b.provider], ['\''人格'\'', b.persona_uid], ' '[['\''人格'\'', b.persona_uid], ['\''品牌'\'', b.provider], '
# PGWO5 開席卡的模板名沒截
k ''\'' · 模板 '\'' + fpCut(ptOf(b.tpl_uid).name, FP_NAME_SHOWN)' ''\'' · 模板 '\'' + ptOf(b.tpl_uid).name'
# PGWO6 收回卡名字排在警告前
k '(o.rev !== f.rev ? '\''(已改到 rev '\'' + o.rev + '\'',收回到 rev '\'' + f.rev + '\'')'\'' : '\'''\'') + fpCut(o.name, FP_NAME_SHOWN)' 'fpCut(o.name, FP_NAME_SHOWN) + (o.rev !== f.rev ? '\''(已改到 rev '\'' + o.rev + '\'',收回到 rev '\'' + f.rev + '\'')'\'' : '\'''\'')'
# PGWO7 收回卡把模式本身寫成模板編號
k 'f.tpl_uid.slice(5) + '\'' 模式本身,沒有用模板'\''' 'f.tpl_uid'
# PGWO8 推分支卡沒有頭碼
k '(h ? [['\''頭碼'\'', h]] : []).concat(' '[].concat('
# PGWO9 推分支卡頭對不上還列一列空的
k '(h ? [['\''頭碼'\'', h]] : []).concat(' '[['\''頭碼'\'', h || '\''(AIB 會列)'\'']].concat('
# PGWO11 推分支卡的分支列混進倉名
k '['\''分支'\'', b.branch, true], ['\''範圍'\'', '\''只推 web/' '['\''分支'\'', b.repo + '\'' '\'' + b.branch, true], ['\''範圍'\'', '\''只推 web/'
# PGWO12 別的分支的頭也拿來列
k 'O.repo === b.repo && O.branch === b.branch && /^[0-9a-f]{12,40}$/' 'O.repo === b.repo && /^[0-9a-f]{12,40}$/'
# GB1 指引三顆鈕又被寫回「新增夥伴視窗開著」那一段(ebab8 11-29 07:37 真預覽點了沒反應)
k '      if (x.closest('\''[data-addgo]'\'')) return doAdd();' '      if (x.closest('\''[data-greach]'\'')) return hrCheck(); if (x.closest('\''[data-addgo]'\'')) return doAdd();'
# 左欄主機模組重新設計(Andy 11-29 07:28 / 07:38)
# HM1 說明預設攤開
k '<details class="hshelp"><summary' '<details class="hshelp" open><summary'
# HM2 位址沒點開就攤出來
k 'const det = open ? `<div class="hscx">' 'const det = true ? `<div class="hscx">'
# HM3 沒檢查過就算連得上
k 'c === '\''no_key'\'' || !c ? { st: c ? '\''key'\'' : '\''none'\'', k: '\''cur'\'', c: '\'''\'', code: c }' 'c === '\''no_key'\'' ? { st: '\''key'\'', k: '\''cur'\'', c: '\'''\'', code: c } : !c ? { st: '\''ok'\'', k: '\''ok'\'', c: '\''ok'\'', code: c }'
# HM4 不認得的結果碼當成連得上
k 'c = r && HR_CODES.includes(r.code) ? r.code : '\'''\''; return c === '\''ok'\''' 'c = r ? r.code : '\'''\''; return c === '\''ok'\'' || c === '\''made_up'\'''
# HM5 連不上不寫原因
k '? `<div class="acnote bad">${esc(gW('\''reach'\'')[P.code])}</div>` : '\'''\'';' '? '\'''\'' : '\'''\'';'
# HM6 卡上的檢查連線不是主鈕
k 'class="go hsgo" data-hschk="1"' 'class="k sm2" data-hschk="1"'
# HM7 卡上的檢查連線沒接動作
k 'if (x.closest('\''[data-hschk]'\'')) { await hrCheck(); return true; }' 'if (x.closest('\''[data-hschk]'\'')) { return true; }'
# HM8 點卡不會開
k 'H.open = H.open === hx.dataset.hsx ? '\'''\'' : hx.dataset.hsx;' 'H.open = '\'''\'';'
# HM9 授權行原文預設攤開
k '<details class="hsraw"><summary' '<details class="hsraw" open><summary'
# HM10 登記完指引不重讀
k 'if (typeof guideLoad === '\''function'\'') guideLoad().then(() => render()).catch(() => {}); }' '}'
# HM11 登記完不展開那張卡
k 'H.open = r && typeof r.id === '\''string'\'' ? r.id : '\'''\'';' 'H.open = '\'''\'';'
# HM12 缺主機金鑰時不打開進階
k 'F.adv = true; H.msg = { bad: true, text: hsW('\''needKey'\'') };' 'H.msg = { bad: true, text: hsW('\''needKey'\'') };'
# HM13 缺主機金鑰還是舊的一句
k 'H.msg = { bad: true, text: hsW('\''needKey'\'') }; H.busy = false; render(); const i' 'H.msg = { bad: true, text: '\''沒有加:'\'' + hsWhy(e) }; H.busy = false; render(); const i'
# HM14 進階預設攤開
k '<details class="hsadv" ${F.adv || F.hostkey || F.from ? '\''open'\'' : '\'''\''}>' '<details class="hsadv" open>'
# HM15 英文的下一步沒譯
k 'stKey: '\''Next: place the key'\'',' 'stKey: '\''下一步:放鑰匙'\'','
# HM16 韓文少一個字
k 'none: '\''아직 등록된 서버가 없습니다'\'',' 'none: '\'''\'','
# HM17 抬頭的登記鈕寫死中文
k 'data-srvnew="1">${esc(hsW('\''add'\''))}</button>' 'data-srvnew="1">+ 登記</button>'
# 重新配對(ebab8 11-29 07:28 (a)(c))
# RP1 沒配對也跳重新配對橫幅
k 'S.repairCode = PREFILL && typeof token === '\''function'\'' && token() ? PREFILL : '\'''\'';' 'S.repairCode = PREFILL;'
# RP2 配對畫面上也疊橫幅
k 'return S.repairCode && !S.pair ? S.repairCode : '\'''\''; };' 'return S.repairCode ? S.repairCode : '\'''\''; };'
# RP3 橫幅沒有不用鈕
k '<button type="button" class="k" data-repairno="1">${esc(rpW('\''no'\''))}</button></div>` : '\'''\''}' '</div>` : '\'''\''}'
# RP4 用新碼重新配對沒丟掉舊憑證
k 'if (!nc) return render(); dropToken(); S.paired = false; S.pair = { view: '\''code'\'', code: nc, msg: rpW('\''fill'\'') };' 'if (!nc) return render(); S.paired = false; S.pair = { view: '\''code'\'', code: nc, msg: rpW('\''fill'\'') };'
# RP5 已配對時網址換新碼沒反應
k '    else if (typeof token === '\''function'\'' && token()) { S.repairCode = nc; render(); }' '    else if (false) { S.repairCode = nc; render(); }'
# RP6 主機因配對被拒沒有重新配對鈕
k 'H.msg = { bad: true, repair: true, text: rpW(' 'H.msg = { bad: true, text: rpW('
# RP7 換版留下的配對說成籠統那句
k 'text: rpW(hsCode(e) === '\''pair_carried'\'' ? '\''carried'\'' : '\''stale'\'') };' 'text: rpW('\''stale'\'') };'
# RP8 別的拒絕原因也給重新配對鈕
k '${H.msg.repair ? `<div class="hsact"><button type="button" class="go hsgo" data-repair="1">' '${true ? `<div class="hsact"><button type="button" class="go hsgo" data-repair="1">'
# RP9 英文的重新配對沒譯
k 'again: '\''Pair again'\'',' 'again: '\''重新配對'\'','
# pair_carried 一處接住(08de5 IFACE-n61-page-keys r3 §7)
# RP10 換版前的配對沒有被共用處理接住
k 'e.body && e.body.error && e.body.error.code].includes('\''pair_carried'\'') && typeof rpW' 'e.body && e.body.error && e.body.error.code].includes('\''pair_carried_x'\'') && typeof rpW'
# RP14 只認 reason、不認 code 那一欄
k '[e.reason, e.code, e.body && e.body.reason, e.body && e.body.code,' '[e.reason, e.body && e.body.reason,'
# RP11 接住了但不出橫幅
k '{ if (typeof S !== '\''undefined'\'') S.pairCarried = true; return rpW('\''carried'\''); }' '{ return rpW('\''carried'\''); }'
# RP12 橫幅沒有重新配對鈕
k '${esc(rpW('\''carried'\''))}<button type="button" class="k g" data-repair="1">${esc(rpW('\''again'\''))}</button></div>` : '\'''\''}${rpCode()' '${esc(rpW('\''carried'\''))}</div>` : '\'''\''}${rpCode()'
# 配對畫面不出現終端機(Andy 11-29 08:39 / 08:50)
# NT1 Linux 也被當成 Mac 寫 Spotlight
k 'return o ? /^(mac|darwin)/.test(o) : /Mac/.test(' 'return o ? true : /Mac/.test('
# NT2 拿碼那句又叫人去終端機
k 'const PAIR_GET = '\''打開 AIB,它會打開這一頁' 'const PAIR_GET = '\''在終端機打開 AIB,它會打開這一頁'
# NT3 頁面還沒讀到確認方式時又寫到終端機確認
k 'return pairL(pairWaitSay(P.chan, P.kk)(`<div class="pairbox">${PAIR_WAIT_MAC}${P.short' 'return pairL(pairWaitSay(P.chan, P.kk)(`<div class="pairbox">${PAIR_WAIT_TERM}${P.short'
# NT4 勾選框又寫終端機
k '> 在這一頁確認就好</label>' '> 在這一頁確認,終端機不用按 y</label>'
# NT5 過期那句又寫指令
k 'return pairL(pairSay('\''這組碼過期了,'\'' + PAIR_AGAIN));' 'return pairL(pairSay('\''這組碼過期了,請再打一次 aibd ctl web'\''));'
# NT6 碼打錯那句又寫終端機
k 'r.status === 401) ? '\''碼打錯了,對一下 AIB 給的碼再送'\''' 'r.status === 401) ? '\''碼打錯了,對一下終端機上的碼再送'\'''
# NT7 Windows 拿碼句沒換成開始選單
k '[PAIR_GET, '\''從開始選單或桌面點「AIB」,它會打開這一頁並給你配對碼,把碼打在這裡。'\''],' '[PAIR_GET, PAIR_GET],'
# 彙總:不咬的把數(上面每把已印 KNIFE-MISS 與錨點)
if [ -n "$KNIFE_MISS" ]; then echo "knives-cleanlog-fc7f9: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
# PGGT1(Andy 11-29 14:32:指引鈕要切到主機分頁)
k '    S.ftab = '\''host'\''; try { localStorage.setItem('\''aib.ws.ftab'\'', '\''host'\''); }' '    try { localStorage.setItem('\''aib.ws.ftab'\'', '\''host'\''); }'
# PGGT2(Andy 11-29 14:32:指引鈕要切到主機分頁)
k 'localStorage.setItem('\''aib.ws.ftab'\'', '\''host'\''); } catch (e)' 'localStorage.setItem('\''aib.ws.ftab'\'', S.hs.at); } catch (e)'
# PGGT3(Andy 11-29 14:32:指引鈕要切到主機分頁)
k 'if (i.scrollIntoView) i.scrollIntoView({ block: '\''center'\'' });' ''
# PGGT4(加 / 拿掉主機後指引重讀)
k ''\''host_add'\'', '\''managed_host_add'\'', '\''managed_host_remove'\'',' ''\''host_add'\'','
echo "knives-cleanlog-fc7f9: 全咬"
