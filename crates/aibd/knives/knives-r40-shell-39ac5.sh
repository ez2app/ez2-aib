#!/usr/bin/env bash
# aib-knives: os=any
# r40 外框(feat/r40b-shell-39ac5-1215;9ad07 12-15「外框那一層 + r40-data.js + R40_TODO 骨架」;DESIGN-r40b-port-39ac5-1215 r0)
# 每一把改壞 apps/web/dist/r40 一處,要讓 page_static 的 the_page_is_checked_without_a_browser(跑 ws-static)變紅;
# 後面的 reason 是 ws-static 裡守這一處的那一條。收據要逐行找 KNIFE-MISS(set -u、沒有 -e),不能只看結束碼。
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
k() { python3 -I scripts/knife.py "apps/web/dist/r40/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS r40/$1: $2" >&2; }; }
kp() { python3 -I scripts/knife.py "apps/web/$1" "$2" "$3" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS r40/$1: $2" >&2; }; }
# RS1 data-st 沒用 CSSOM 套上,CSP 下版面全跑掉(r40_data_st_not_applied)
k r40-data.js "el.style.cssText = v || ''" 'void v'
# RS2 模板又寫回行內 style(r40_shell_inline_style)
k shell.js 'data-st="font-size:calc(15.5px' 'style="font-size:calc(15.5px'
# RS3 開發流程外掛那一列的假日期又回來(r40_fake_data_left)
k shell.js "{id:'aiflow',t:AF.t,...r40data.flowRow()}" "{id:'aiflow',t:AF.t,d:'2026-12-14',k:3}"
# RS4 沒在跑的席也算「使用中」(r40_conv_people)
k r40-data.js 'on: !old(s) && live.has(s.seat_id), old: old(s)' 'on: !old(s), old: old(s)'
# RS5 專案的日期、項數拿建立時間 / 0 充數(r40_conv_projects)
k r40-data.js "d: B ? (r && r.last_at ? fmt(r.last_at) : '') : DASH, o: (r && Date.parse(r.last_at || '')) || 0, k: ever ? (n ? String(n) : '') : DASH" "d: fmt(p.created_at), o: 0, k: 0"
# RS6 localStorage 鍵又跟產品撞(r40_storage_key)
k shell.js "localStorage.getItem('aib.r40.lang'" "localStorage.getItem('aib.lang'"
# RS7 外框又有行內 script(r40_shell_inline_code)
k shell.html '<script src="r40-data.js" defer></script>' '<script>1</script><script src="r40-data.js" defer></script>'
# RS8 第二大腦的 uid 與名字對反(r40_conv_brains)
k r40-data.js '[String(x.uid), String(x.name || x.uid)]' '[String(x.name), String(x.uid)]'
# RS9 正式頁也會畫舊版面(r40_frame_flag;ws.js)
python3 -I scripts/knife.py apps/web/dist/ws.js "const R40_FRAME = typeof document !== 'undefined' && !!document.documentElement && document.documentElement.dataset.frame === 'r40';" "const R40_FRAME = typeof document !== 'undefined' && !!document.documentElement && document.documentElement.dataset.frame !== 'x';" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS RS9 ws.js frame flag" >&2; }
# RS10 對話框不畫舊版面(r40_chat_page)
k chat.html '<html lang="zh-TW" data-frame="r40">' '<html lang="zh-TW">'
# RS11 假 aibd 又回來(r40_fake_aibd)
k chat-boot.js "  window.__TITLE = '共同對話';" "  window.__TITLE = '共同對話'; window.fetch = async () => new Response('{}');"
# RS12 流程頁的記錄快照又回來(r40_flow_fake_data)
k flow.js 'const R=r40flow.R;' 'const R={"rb":{}};'
# RS13 分隔室不看 /now(r40_rooms_from_now)
k chat-boot.js "const ROOM = { decide: 'you', reply: 'wait', busy: 'think' };" "const ROOM = { decide: 'think', reply: 'wait', busy: 'think' };"
# RS14 沒權杖又只出一行字、不去配對(r40_shell_no_token_pairs;9ad07 12-15 入口)
k r40-data.js "    if (!tok()) return toPair();" "    if (!tok()) { document.body.textContent = '請從 AIB 打開。'; return; }"
# RS15 權杖失效不去重新配對(r40_shell_401_pairs)
k r40-data.js "if (e && e.status === 401) {" "if (e && e.status === 999) {"
# RS16 首頁配好不回 r40 外框(r40_paired_goes_shell;ws.js)
w() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS ws.js: $1" >&2; }; }
w "        if (await r40Go(st)) return; //" "        if (false && await r40Go(st)) return; //"
# RS17 正式版配好又留在舊畫面(回到 12-15 只認 ?to=r40 的寫法;39ac5 12-16 Andy 要正式版也進新畫面)(r40_go_rule)
w "    location.replace('/r40/shell.html');" "    if (new URLSearchParams(location.search || '').get('to') !== 'r40') return false; location.replace('/r40/shell.html');"
# RS115 用戶資料夾頁的配對也被帶去新畫面(新畫面讀不到它要的資料)(r40_go_rule)
w "    if (st && st.user_page) return false;" ""
# RS116 ?home=1 也被帶去新畫面,舊畫面再也回不去(r40_go_rule)
w "    if (q.get('home') === '1') return false;" ""
# RS18 flow.html 又自己放 flow.js,真資料還沒讀完 flow.js 就算好樹(r40_flow_waits_for_data;aeb5c 12-15)
k flow.html '</html>' '<script src="flow.js"></script></html>'
# RS19 外框送席的資料又用 '*'(r40_pm_send_origin;afb95 M2)
k shell.js "postMessage({add:chatSeat(o)},location.origin)" "postMessage({add:chatSeat(o)},'*')"
# RS20 收信處拿掉 origin 核對(r40_pm_recv_origin;afb95 M1)
k chat-room40.js "addEventListener('message',(e)=>{if(e.origin!==location.origin)return;if(e.source===parent&&e.data&&e.data.theme)" "addEventListener('message',(e)=>{if(e.source===parent&&e.data&&e.data.theme)"
# RS21 origin 核反了,同源互傳不通(r40_pm_recv_origin)
k shell.js "addEventListener('message',e=>{if(e.origin!==location.origin)return;if(!CW||e.source!==CW.f.contentWindow||!e.data?.flow)" "addEventListener('message',e=>{if(e.origin===location.origin)return;if(!CW||e.source!==CW.f.contentWindow||!e.data?.flow)"
# RS22 流程頁收任何框的信(r40_flow_pm_parent)
k flow.js "if(e.origin!==location.origin||e.source!==parent)return;" "if(e.origin!==location.origin)return;"
# RS23 流程樹任務編號沒 esc 就進 HTML(r40_flow_list_esc)
k shell.js '<span>${esc(d.n)}.${i+1} ${esc(x)}</span>' '<span>${d.n}.${i+1} ${esc(x)}</span>'
# RS24 對話資料收外框的信不核 origin(r40_pm_recv_origin)
k r40-chat-data.js "if (e.source !== parent || e.origin !== location.origin || !e.data) return;" "if (e.source !== parent || !e.data) return;"
# RS25 流程頁 origin 核反,外框送的 {fl} 收不到(r40_flow_pm_same_origin_passes;afb95 N1)
k flow.js "if(e.origin!==location.origin||e.source!==parent)return;" "if(e.origin===location.origin||e.source!==parent)return;"
# RS26 人與席不照 r40b 排(在跑的先、再新到舊),最近 8 位漏掉在跑的(r40_people_order;aeb5c VERIFY-r40-0 M3)
k r40-data.js "(b.s.some((x) => x.on) - a.s.some((x) => x.on)) || " ""
# RS27 在跑的席不算「開了」,共同對話寫「還沒有開 AI」(r40_live_seats_open;aeb5c VERIFY-r40-0 M1)
k r40-data.js "    for (const a of api.D.people) for (const x of a.s) if (x.on && liveAdd(a, x)) live++;" "    for (const a of api.D.people) for (const x of a.s) if (false && liveAdd(a, x)) live++;"
# RS28 專案卡的「—」沒標還沒接上,按了沒反應(r40_todo_marked_proj;Andy 12:4x)
# 39ac5 12-16 重錨:S33p 把時間包成 <span class="lo num">(錨裡有 ' ` $,所以用 $'…')
k shell.js $'(p.d===\'—\'?r40data.todo(p.id===\'aiflow\'?\'flow.date\':\'proj.date\'):`<span class="lo num">${p.d}</span>`)' $'`<span class="lo num">${p.d}</span>`'
# RS29 畫面底下又空出預覽工具列的 54px(r40_no_toolbar_gap;9ad07 12-15)
k r40-extra.css ":root{--bar:0px}" ":root{--bar:54px}"
# RS30 角色後端沒有,卻寫「還沒設」充數(r40_todo_marked_people)
k shell.js $'<dd>${a.role?ROLES[a.role]:r40data.todo(\'people.role\')}</dd>' $'<dd>${a.role?ROLES[a.role]:\'還沒設\'}</dd>'
# RS31 全新用戶又用 r40b 的假人格 aib000/001/002,開席 persona_missing、一直「開啟中…」(r40_newuser_real_personas;9ad07 12-15 急件)
k shell.js "A:(D.people.length?D.people:NEWP.filter(a=>a.u==='aib000')).map(" "A:(S0real?D.people:NEWP).map("
# RS32 開席失敗又畫成「開啟中…」(r40_open_fail_retry)
k shell.js "sst=o=>{if(o.st==='bad')return['bad','沒開成 · 按一下重試'];" "sst=o=>{"
# RS33 假指紋又回來(r40_no_fake_words)
k shell.js '<button class="s g" data-todo="perm.switch">按指紋</button>' '<button class="s g" data-pmok>按指紋(模擬)</button>'
# RS34 開席失敗的通知卡又是綠點(r40_fail_card_red;9ad07 12-15)
k r40-data.js "按一下就重試', { w: OPEN_WHY[o.err] ? tr(OPEN_WHY[o.err]) : o.err }), k, true);" "按一下就重試', { w: OPEN_WHY[o.err] ? tr(OPEN_WHY[o.err]) : o.err }), k);"
# RS35 解鎖又出假的 Touch ID 窗(r40_no_simulated;aeb5c REVIEW-r40newuser L)
k shell.js "function sys(kind){if(kind==='unlock'){unlock();return}const w=" "function sys(kind){const w="
# RS36 升級按鈕又假裝升級(r40_no_simulated)
k shell.js '<button class="s g" data-todo="ver.next">按指紋升級</button>' '<button class="s g" data-upd="go">按指紋升級(模擬)</button>'
# RS37 左下「主機」又有假主機(連不上的驚嘆號)(r40_lb_panels_not_fake)
k shell.js "const LBH=[];" "const LBH=[['linmini','連不上','bad','',[]]];"
# RS38 排程又放回示範排程(r40_shell_demo_not_fake)
k shell.js "const JOBS=[];" "const JOBS=[{i:1,n:'每晚跑一次完整測試',w:'每天 02:00',x:'明天 02:00',r:'ok',s:[]}];"
# RS39 新增語系的選項又能直接走進示範翻譯(r40_shell_demo_not_fake)
k shell.js '<button class="tile" data-todo="lang.add" data-lgadd=' '<button class="tile" data-lgadd='
# RS40 佈景的重點色按鈕又像能按(r40_shell_demo_not_fake)
k shell.js '<button type="button" aria-pressed="false" data-todo="theme.more">藍</button>' '<button type="button" aria-pressed="false">藍</button>'
# RS41 左下外掛開關又只換樣子、不跳還沒接上(r40_todo_click_blocks_shell)
k shell.js 'data-lbtg data-todo="plug.list"></button>' 'data-lbtg></button>'
# RS42 按到還沒接上，外框自己的 click 照跑(語系 tile 走進假翻譯)(r40_todo_click_blocks_shell)
k r40-data.js $'e.preventDefault(); e.stopImmediatePropagation();\n    // 放 body' $'e.preventDefault(); e.stopPropagation();\n    // 放 body'
# RS43 上方「網站」頁又列示範網站(r40_shell_demo_not_fake)
k shell.js "const DEMO={site:[]," "const DEMO={site:['門市官網'],"
# RS44 「還沒接上」放回 #nst,在對話窗裡被暗底蓋住(r40_todo_click_blocks_shell)
k r40-data.js "const box = document.body;" "const box = document.getElementById('nst');"
# RS45 「還沒接上」的樣式又只認 #nst 裡面,放 body 變成沒樣式、在最底下看不到(r40_todo_click_blocks_shell)
k r40-extra.css ".r40-todo-say{position:fixed;" "#nst .r40-todo-say{position:fixed;"
# RS46 外框又把分類夾存進瀏覽器(r40_fold_not_in_localstorage)
k shell.js "pin:[...SD.pin],cat:[],in:{},tb:SD.tb" "pin:[...SD.pin],cat:SD.cat,in:SD.in,tb:SD.tb"
# RS47 新開的一席還沒有放置,就當成用戶把那位 AI 移出分類夾(r40_fold_new_seat_no_write)
k r40-fold.js "if (v.inn[k] === v.seen[k]) continue; " ""
# RS48 舊 aibd 沒有 folder_put 也當成有(r40_fold_old_aibd_all_only)
k r40-fold.js "st.on = Array.isArray(acts) && acts.includes('folder_put');" "st.on = true;"
# RS49 寫入不帶 if_rev(r40_fold_write_rules)
k r40-fold.js "{ if_rev: st.mirror[tab].rev, idempotency_key: key() }" "{ idempotency_key: key() }"
# RS50 刪除後復原變成新增一個新的夾(r40_fold_restore)
k r40-fold.js "if (gone.has(f.folder_id)) return { type: 'folder_restore'" "if (false) return { type: 'folder_restore'"
# RS51 別的視窗改了分類夾,對話框的串流聽到也不告訴外框(r40_frame_flag)
w "if (R40_FRAME && blk.includes('\"nav_folders.changed\"'))" "if (false && blk.includes('\"nav_folders.changed\"'))"
# RS52 外框收分類夾通知不核來源(r40_pm_recv_origin)
k r40-fold.js $'      if (e.origin !== location.origin) return;\n      if (!e.data || e.data.r40fold !== 1) return;' '      if (!e.data || e.data.r40fold !== 1) return;'
# RS53 送了一筆後重讀,中間有別的視窗寫了也照比照送,把別人刪的夾建回來(r40_fold_race_stops)
k r40-fold.js "if (typeof r.rev !== 'number' || t2.rev !== r.rev) {" "if (false) {"
# RS54 那一家查不到模型清單時，不寫清單裡那一句(預設模型)(r40_model_none_default)
# 39ac5 12-16 重錨:S44 把「沒有版號紀錄」換成 r40data.dfltName(b)
k shell.js "!m?(MODELS[b]&&MODELS[b].length===1&&MODELS[b][0][0]===''?MODELS[b][0][1]:(window.r40data" "!m?(false&&MODELS[b].length===1&&MODELS[b][0][0]===''?MODELS[b][0][1]:(window.r40data"
# RS55 回應沒帶 rev 時略過比對、照舊往下送(r40_fold_no_rev_stops;afb95 67a5 審 N)
k r40-fold.js "if (typeof r.rev !== 'number' || t2.rev !== r.rev) {" "if (typeof r.rev === 'number' && t2.rev !== r.rev) {"
# RS56 流程頁按 × 拿掉的預覽圖不 revoke(r40_flow_att_revoked;9ad07 12-15 記憶體)
k flow.js "q.onclick=()=>{if(x.u)URL.revokeObjectURL(x.u);F.splice(k,1);show()}" "q.onclick=()=>{F.splice(k,1);show()}"
# RS57 左欄開著的席沒帶 model 又寫「沒有版號紀錄」(r40_live_seat_no_version_line;Andy 12-15 截圖)
k r40-data.js "model: liveModel(x.ai, x.m), brain: a.b" "model: modelName(x.ai, x.m), brain: a.b"
# RS58 面板開著時底部那一排又被面板蓋住:「功能」浮出的四顆看不到、點不到(r40_lb_bar_above_open_panel;Andy 12-15)
k shell.css "body:has(#lbp.up) .who .lbb{z-index:31}" "body:has(#lbp.up) .who .lbb{z-index:3}"
# RS59 左上 logo 的版本提示又被左欄頂上那一排蓋住(r40_logo_tip_above_side;Andy 12-15)
k shell.css ".head.head{z-index:7}" ".head.head{z-index:6}"
# RS60 重整前不記頂列分頁與開著的對話(r40_reload_saves_place;Andy 12-15「⌘R 會被帶回專案」)
k r40-data.js "sessionStorage.setItem(R40_BACK, JSON.stringify({ tab: S.tab, room: o ? o.code : '' })); sdKeep();" "sdKeep();"
# RS61 重整後頂列不照記下的(r40_reload_restores_tab)
k r40-data.js "if (back && TABS.some((x) => x[0] === back.tab)) S.tab = back.tab;" "if (false) S.tab = back.tab;"
# RS62 重整後不把框換回原本開著的那一席(r40_reload_restores_room)
k r40-data.js "if (CW && CW.f && CW.f.contentWindow) CW.f.contentWindow.postMessage({ at: want }, location.origin);" "if (false) CW.f.contentWindow.postMessage({ at: want }, location.origin);"
# RS63 「AI 在做什麼」小又回到 24 px(r40_rooms_sizes_andy;Andy 12-15 小更小、大更大)
k chat.css ".rm{--rm-d-s:18px;" ".rm{--rm-d-s:24px;"
# RS64 頭像格不照 --rm-ar 比例(人偶 3:4 放不進去)(r40_rooms_face_box_vars)
k chat.css "height:auto!important;aspect-ratio:var(--rm-ar);" "height:var(--d)!important;"
# RS65 等別席不跟閒置同一個樣子(r40_rooms_wait_like_idle)
k chat.css ".rm .rmo.st-idle,.rm .rmo.st-wait{opacity:.6}" ".rm .rmo.st-idle{opacity:.6}"
# RS66 頭像格沒掛狀態 class(r40_rooms_state_class)
k chat-room40.js "i.className='rmo st-'+" "i.className='rmo x-'+"
# RS67 「訊息」數字又只數待審區的列(那一席 27 封沒結還寫 0)(inbox_tab_reads_inbox_open;Andy 12-15)
w "    const n = io != null ? Math.max(io, L.length) : L.length," "    const n = L.length,"
# RS68 待審區列不到的那幾封不寫(inbox_tab_reads_inbox_open)
w "rest = io != null ? Math.max(0, io - L.length) : 0," "rest = 0,"
# RS69 左下「外掛」不讀真的外掛區、一直是範例(r40_plug → r40_plug_list_real)
k r40-plug.js "    if (ST.has === false) return null;" "    return null;"
# RS70 關掉 AI 開發流程,上方「專案」還在(r40_plug → r40_plug_off_hides_proj)
k r40-plug.js "const x = on ? 0 : 1;" "const x = 0;"
# RS71 外掛清單每讀一次就整個外框重畫(r40_plug → r40_plug_proj_kept_when_on)
k r40-plug.js "if (changed && typeof draw === 'function') draw();" "if (typeof draw === 'function') draw();"
# RS72 外掛出錯時把代號直接放上畫面(r40_plug → r40_plug_error_words)
k r40-plug.js "return ERR[c] || (c ? '沒成功:' + c : '連不上 AIB');" "return c || '連不上 AIB';"
# RS73 外框沒載 r40-plug.js(r40_plug → r40_plug_wired)
k r40-data.js "pl.src = 'r40-plug.js';" "pl.src = '';"
# RS74 專案的「最近」不讀開發流程看板(r40_project_date_wired)
# 39ac5 12-16 重錨:專案改由 allProjects(ap, pj, bd) 併(開發流程那份還是 projects(pj, bd))
k r40-data.js "base = projects(pj, bd); if (!L)" "base = projects(pj); if (!L)"
# RS75 看板沒有最後一步時拿別的日期充數(r40_conv_project_date_from_board)
k r40-data.js "(r && r.last_at ? fmt(r.last_at) : '')" "(r && r.last_at ? fmt(r.last_at) : fmt(new Date().toISOString()))"
# RS76 左上更新燈又寫死黃(正式版也亮黃)(r40_update_light_by_kind)
k shell.js $'<div class="brandt big hasnew${VN.kind===\'green\'?\'\':\' upd-yellow\'} ' '<div class="brandt big hasnew upd-yellow '
# RS77 沒有任何項目的專案也列成一組(r40_flow_tree_groups)
k r40-data.js "if (!tb || !Array.isArray(tb.rows) || !tb.rows.length) return;" "if (!tb) return;"
# RS78 左欄的專案那一層又叫「大項」(r40_flow_tree_groups)
k r40-data.js "return { no, n: String((p && p.name) || (p && p.id) || DASH), lv: tr('專案')," "return { no, n: String((p && p.name) || (p && p.id) || DASH), lv: tr('大項'),"
# RS79 讀了樹就停，不讀任務卡補站的狀態(r40_flow_tree_reads)
k r40-data.js "    if (tasks.length) put();" "    void tasks;"
# RS80 那一列的日期拿第一個專案的，不是最新的(r40_flow_row)
k r40-data.js ".sort((a, b) => Date.parse(b) - Date.parse(a))[0];" "[0];"
# RS81 小項又寫死「/ 10」(r40_shell_tree_real_stations)
k shell.js '${dn(n)} / ${n.s.length}' '${dn(n)} / 10'
# RS82 百分比又照十站算(七站的規章到不了 100%)(r40_shell_tree_pc_by_length)
k shell.js "a+(x.s.length?dn(x)/x.s.length:0),0)/L.length*100)" "a+dn(x),0)/L.length*10)"
# RS83 按樹裡別的專案不帶 pj,流程頁開錯專案(r40_shell_tree_split_rules)
k shell.js "return pj?{op:'node',no:g.length>2?g.pop():'',pj}:" "return pj?{op:'node',no:g.pop()}:"
# RS84 流程頁收到別的專案也照舊交給 flow.js(在這個專案裡找同編號)(r40_flow_other_project_reopens)
k r40-flow-data.js "|| m.pj === api.project) return;" ") return;"
# RS85 小項的站不照底下任務算(全 0)(r40_flow_core_st_up)
k r40-flow-core.js "n.st = stOfKids(keys, n.kids.map((k) => stUp(keys, k))); return n.st;" "n.st = keys.map(() => 0); return n.st;"
# RS86 按排程的「—」又說「這個功能還沒接上」(r40_sched_not_built)
k r40-data.js "p.textContent = it && it.why === 'not_built' ? tr(it.say) : todoText();" "p.textContent = todoText();"
# RS87 上方「排程」頁又用「還沒接上」那一頁(r40_sched_words_shell)
k shell.js "page:()=>pgSched(" "page:()=>pgDemo('排程',"
# RS88 對話框的排程格按下去不帶那一句(r40_sched_words_chat)
k widgets/r40-widgets.js "todo('排程外掛還在開發中')" "todo()"
# RS89 直接改 dist 的產出檔(沒寫成產生器規則)(r40_regen_equals_dist)
k shell.js "/* 39ac5 12-15(b58db 轉 9ad07):燈色照 VN.kind" "/* 手改 39ac5 12-15(b58db 轉 9ad07):燈色照 VN.kind"
# RS90 流程頁細部狀態的副標又寫「十站」(r40_regen_equals_dist 先咬;r40_flow_detail_real_stations)
k flow.js "sec('›','細部狀態',R.cols.length+' 站走到哪,照記錄',d)" "sec('›','細部狀態','十站走到哪,照記錄',d)"
# RS91 幾位 AI 做過算 ai_ever 的筆數，不是不同的席數(r40_conv_project_count_from_ever)
k r40-data.js "n = new Set(((r && r.ai_ever) || []).map((x) => seatOf(x && x.seat)).filter(Boolean)).size;" "n = ((r && r.ai_ever) || []).length;"
# RS92 做過哪些專案照看板那列的 persona_name 認,名字是 null 的席就漏掉(r40_conv_people_hist_from_ever)
k r40-data.js "for (const x of r.ai_ever || []) E.push([id, seatOf(x && x.seat), (x && x.at) || '']);" "for (const x of r.ai_ever || []) if (x && x.persona_name) E.push([id, seatOf(x && x.seat), (x && x.at) || '']);"
# RS93 開外框時人沒拿到看板(做過哪些專案永遠空的)(r40_people_hist_wired)
# 39ac5 12-16 重錨:people 多帶專案的 seats_ever(apEver(ap))
k r40-data.js "people: people(pe, se, ss, bd, apEver(ap)), brains" "people: people(pe, se, ss, null, apEver(ap)), brains"
# RS94 對話框又寫死金色(r40_regen_equals_dist 先咬;r40_gold_vars)
k chat.css "px 16px 12px;border:2px solid var(--gold3)" "px 16px 12px;border:2px solid #c9982f"
# RS95 頁籤選中鈕又寫死金色漸層(r40_regen_equals_dist 先咬;r40_gold_vars_more)
k shell.css ".head .tab[aria-selected=true]{background:linear-gradient(var(--gold-hi),var(--gold-lo))" ".head .tab[aria-selected=true]{background:linear-gradient(#f3cb55,#dfac2c)"
# RS96 收合鈕的三角又寫死黃色(r40_regen_equals_dist 先咬;r40_gold_vars_more)
k chat.css "border:6px solid transparent;border-bottom:7px solid var(--gold-arrow);" "border:6px solid transparent;border-bottom:7px solid #f3c64b;"
# RS97 曲線面板頁尾又寫 r40b 的取點間隔(CPU 說每 2 秒,其實 10 秒才問一次)(r40_regen_equals_dist 先咬;r40_gauge_interval_used)
k chat-gauge13.js '<footer>每 ${ev(k)} 秒一個新數字' '<footer>每 ${m.ev} 秒一個新數字'
# RS98 曲線面板頂上又列讀不到的分頁(r40_regen_equals_dist 先咬;r40_gauge_tabs_and_name)
k chat-gauge13.js '<nav>${K.filter((x)=>H[x]||x===k).map(' '<nav>${K.map('
# RS99 溫度又叫熱度(r40_regen_equals_dist 先咬;r40_gauge_tabs_and_name)
k chat-gauge13.js "temp:{n:'溫度'," "temp:{n:'熱度',"
# RS100 停用的席沒有原因(AI 頁會預勾一個已停用的席)(r40_people_seat_why)
k r40-data.js "if (st === 'SUSPENDED') return tr('已停用');" "if (st === 'SUSPENDED') return '';"
# RS101 專案的 AI 有原因(排隊 / 停用 / 出錯)也預勾(r40_regen_equals_dist 先咬;r40_pj_ai_auto)
k shell.js "if(x.why||S.as.has(a.u)||" "if(S.as.has(a.u)||"
# RS102 換專案時上次自動勾的沒拿掉(r40_regen_equals_dist 先咬;r40_pj_ai_auto)
k shell.js "(S.auto||new Set()).forEach(u=>S.as.delete(u));" ""
# RS103 勾多個專案時同一位列兩次(r40_regen_equals_dist 先咬;r40_pj_ai_auto)
k shell.js "const i=at.get(x.a.u);" "const i=null;"
# RS104 自己再勾一次的自動那位，換專案時被拿掉(r40_regen_equals_dist 先咬;r40_pj_ai_section)
k shell.js "if(d.ai)S.auto?.delete(k);" ""
# RS105 專案的 AI 在下面「最近使用」又出現一次(r40_regen_equals_dist 先咬;r40_pj_ai_section)
k shell.js "&&!PU.has(a.u)),n=" "),n="
# RS106 專案裡的 AI 不照最近做的先排(r40_regen_equals_dist 先咬;r40_pj_ai_auto)
k shell.js "x[1][1]<y[1][1]?1:" "x[1][1]>y[1][1]?1:"
# RS107 專案用過的席已封存也接那一席(r40_regen_equals_dist 先咬;r40_pj_ai_auto)
k shell.js "s.id===x.id&&!s.old))pickSeat" "s.id===x.id))pickSeat"
# RS108 「這個專案的」和其他 AI 之間沒有分隔線(r40_pj_ai_tag)
k r40-extra.css ".pjhr{border:0;border-top:1px solid var(--line);margin:18px 0 4px}" ".pjhr{display:none}"
# RS109 共同對話的 📸 又只塞一個 'shot' 字串(打不開的圖,送出時整句沒了;chat-group40.js:117 原本的寫法)(r40_regen_equals_dist 先咬;r40_grp_shot_fake_image)
k chat-group40.js "stop();window.__r40Shot();return}" "stop();window.__compose.add('shot');return}"
# RS110 截圖鈕那張已經存在 aibd,送出時又 media_put 一次(r40_grp_shot_put_again)
k r40-chat-data.js "if (SHOT_ID.test(u) && IMG[u]) { ids.push(u); continue; }" ""
# RS111 圖送不出去時整句都沒了(r40_grp_img_fail_drops_text)
k r40-chat-data.js "if (body === IMG_ONLY) throw e; delete b.media; };" "throw e; };"
# RS112 截圖回來的不是 png 也照樣放進要送的圖(r40_grp_shot_flow)
k r40-chat-data.js '|| !/^iVBORw0KGgo[A-Za-z0-9+/]*={0,2}$/.test(r.data_base64)) throw new Error' ') throw new Error'
# RS113 截好的圖沒放進要送的圖(r40_grp_shot_flow)
k r40-chat-data.js "if (window.__compose) window.__compose.add(id); };" "};"
# RS114 只有圖、又送不進去時，圖跟著不見(要再截一次)(r40_grp_img_fail_drops_text)
k r40-chat-data.js "for (const k of imgs) if (window.__compose) window.__compose.add(k); wsSay(" "wsSay("
# RS117 新畫面設定頁沒有通往舊畫面的路(本人確認方式等四塊走不到)(r40_regen_equals_dist 先咬;r40_set_old_page_link)
k shell.js '<a class="s" href="/?home=1"' '<a class="s" href="/"'
# RS119 釘選超過一行還畫成多行(r40_regen_equals_dist 先咬;r40_zone_pin_one_row)
k shell.js "pin:zPart(k+'.pin',pins,c)" "pin:zPart(k+'.pin',pins,c*9)"
# RS120 最近開過沒有照時間排(r40_regen_equals_dist 先咬;r40_zone_recent_by_time)
k shell.js "R=list.filter(x=>t(x)).sort((x,y)=>t(y)-t(x))" "R=list.filter(x=>t(x))"
# RS121 已釘選的又出現在最近(r40_regen_equals_dist 先咬;r40_zone_pin_not_recent)
k shell.js "zones('a',{pins:P,list:L," "zones('a',{pins:P,list:all,"
# RS122 換最近那一區的頁,其他 AI 那一區跟著換(r40_regen_equals_dist 先咬;r40_zone_pages_apart)
k shell.js "oth:zPart(k+'.oth',O,c*2)" "oth:zPart(k+'.rec',O,c*2)"
# RS123 卡片沒有時間(r40_regen_equals_dist 先咬;r40_card_last_open)
k shell.js "(a.of?'最近更新 ':'最近開過 ')+a.od:'還沒開過'" "'':''"
# RS124 寬度變了不重算一行幾張(r40_regen_equals_dist 先咬;r40_zone_resize_observer)
k shell.js "catch{}}tick();zWatch()}" "catch{}}tick()}"
# RS125 釘選還寫 localStorage(r40_pins_to_aibd)
k r40-data.js "const P = PINS[k]; if (!P) return; P.v = v.map(String);" "const P = PINS[k]; if (!P) return; P.v = v.map(String); try { localStorage.setItem(PIN_OLD, JSON.stringify(P.v)); } catch (e) { void e; }"
# RS126 這個瀏覽器的舊釘選沒搬進 AIB(r40_pins_to_aibd)
k r40-data.js "const was = k === 'ai' && !j.revision && !j.value.length ? pinOld() : [];" "const was = [];"
# RS127 別的分頁改過釘選(409)就存不進去(r40_pins_409_reread)
k r40-data.js "P.rev = (await pinGet(k)).revision; return put();" "return put();"
# RS128 最近開過還是用最後更新時間(r40_people_last_open)
k r40-data.js "o = has ? Date.parse(p.last_open_at || '') || 0 : at;" "o = at;"
# RS129 寬度變了每區跳回別的位置(看到的卡不見)(r40_regen_equals_dist 先咬;r40_zone_cols_keep_place)
k shell.js "if(ZN[key]&&ZN[key]!==per)ZP[key]=Math.floor((ZP[key]||0)*ZN[key]/per);" ""
# RS168 鎖定時左欄面板 / 整頁 / 功能四顆沒收起(r40_regen_equals_dist 先咬;r40_lock_hides_lbp)
k shell.js "closePick();close();lbClose(false);lbFullX();fxShut();draw();" "closePick();close();draw();"
# RS169 鎖定期間 #lbp 沒 inert,鍵盤還按得到(r40_regen_equals_dist 先咬;r40_lock_hides_lbp)
k shell.js "inert=true;lbInert(true);" "inert=true;"
# RS170 鎖定畫面層數比左欄面板低(r40_lock_hides_lbp)
k r40-extra.css ".lockov{z-index:70}" ".lockov{z-index:15}"
# RS171 捲動時面板不跟著 .who(r40_regen_equals_dist 先咬;r40_lbp_follows_who)
k shell.js "document.addEventListener('scroll',lbQ,{capture:true,passive:true});" ""
# RS172 .who 大小變了面板不重算(r40_regen_equals_dist 先咬;r40_lbp_follows_who)
k shell.js "LBW=n;lbRO.observe(n)}" "LBW=n}"
# RS173 左欄收成小圖示面板還開著、蓋到輸入區(r40_regen_equals_dist 先咬;r40_lbp_follows_who)
k shell.js "if(LBC)lbClose(false);else p.classList.remove('up');return}" "}"
# RS174 每次捲動都排一格重算(沒節流)(r40_regen_equals_dist 先咬;r40_lbp_follows_who)
k shell.js "if(LBC&&!LBQ)LBQ=requestAnimationFrame" "LBQ=requestAnimationFrame"
# RS150 自訂格子:「等你決定」不在第一(r40_slots_you_first)
k r40-aislots.js "    const order = ['you'];" "    const order = [];"
# RS151 自訂格子:3 秒內就搬家(r40_slots_wait_3s)
k r40-aislots.js "const MAX = 12, NMAX = 8, WAIT = 3000, ANIM_MAX = 3;" "const MAX = 12, NMAX = 8, WAIT = 1000, ANIM_MAX = 3;"
# RS152 自訂格子:3 秒內又換狀態沒有重算(r40_slots_wait_restarts)
k r40-aislots.js "      s.raw = key; stop(s);" "      s.raw = key; if (key === 'idle') stop(s); if (s.tm) return true;"
# RS153 自訂格子:做完沒回家(r40_slots_home_when_done)
k r40-aislots.js "      if (key === 'idle') { s.out = null; return true; }" "      if (key === 'idle') { s.out = s.out || null; return true; }"
# RS154 自訂格子:用 innerHTML 塞 SVG(r40_slots_icon_img_only)
k r40-aislots.js "      im.dataset.k = key; if (u) im.src = u; else im.removeAttribute('src');" "      im.dataset.k = key; im.innerHTML = pal().svg(s.icon, look(s.color).text, m === '1');"
# RS155 自訂格子:同時超過 3 格在動(r40_slots_anim_max_3)
k r40-aislots.js "const MAX = 12, NMAX = 8, WAIT = 3000, ANIM_MAX = 3;" "const MAX = 12, NMAX = 8, WAIT = 3000, ANIM_MAX = 4;"
# RS156 自訂格子:減少動態時還在動(r40_slots_anim_max_3)
k r40-aislots.js "      if (P && !reduced && !hidden) {" "      if (P && !hidden) {"
# RS157 自訂格子:出門到「等你決定」家裡的影子沒亮(r40_slots_shadow_alert;錨點跟著 r44 影子帶 st)
k r40-aislots.js "cells[h].shadows.push({ seat, alert: s.out === 'you', st: s.out });" "cells[h].shadows.push({ seat, alert: false, st: s.out });"
# RS158 自訂格子:做事也留在家的,等你決定時第一格沒有那一份(r40_slots_stay_home)
k r40-aislots.js "        if (h && stay && s.out === 'you') cells.you.seats.push(seat);" "        void stay;"
# RS159 自訂格子:409 不重讀就放棄(r40_slots_409_reread)
k r40-aislots.js "Q = Q.then(put).catch(async (e) => { if (e.status !== 409) throw e;" "Q = Q.then(put).catch(async (e) => { throw e;"
# RS160 自訂格子:舊 aibd 也說能新增(r40_slots_old_aibd)
k r40-aislots.js "add: !P ? 'unsupported' : P.slots.length >= MAX ? 'full' : 'ok' };" "add: !P ? 'ok' : P.slots.length >= MAX ? 'full' : 'ok' };"
# RS161 自訂格子:不該動的時候還給會動那份(r40_slots_icon_still_unless_moving)
k r40-aislots.js "      const m = V.cells[s.id] && V.cells[s.id].icon === 'anim' ? '1' : '0'," "      const m = '1',"
# RS162 自訂格子:「移到…」選單開了沒記住,Esc 關不掉(r40_slots_menu_closes)
k r40-aislots.js "    document.body.append(m); MENU = m;" "    document.body.append(m);"
# RS163 自訂格子:不該動的格也標成會動(r40_slots_anim_max_3)
k r40-aislots.js "cells[k].icon = animating.includes(k) ? 'anim' : 'still';" "cells[k].icon = 'anim';"
# RS164 自訂格子:上傳前頁面不擋 DOCTYPE 之類(r40_slots_upload_act)
k r40-aislots.js "    if (/<!DOCTYPE|<!ENTITY|" "    if (false && /<!DOCTYPE|<!ENTITY|"
# RS165 自訂格子:上傳的圖示不該動時沒讀靜止版(r40_slots_upload_read)
k r40-aislots.js "Promise.all([one(''), one('-still')])" "Promise.all([one(''), one('')])"
# RS166 自訂格子:上傳的圖示靜止版讀不到就拿會動那份頂(r40_slots_upload_still_only;aeb5c M1)
k r40-aislots.js "u.s = st.d || ''; u.busy = false;" "u.s = st.d || a.d || ''; u.busy = false;"
# RS167 自訂格子:靜止版裡還會動也照收(r40_slots_upload_still_only)
k r40-aislots.js "(k && MOVES.test(r.t) ?" "(false && MOVES.test(r.t) ?"
# RS130 有新貼文還是整串重讀(r40_thread_poke_reads_new)
k r40-chat-data.js "pokeT = 0; pull('new'); }, 300); };" "pokeT = 0; pull(); }, 300); };"
# RS131 新貼文超過一段(more_after)只拿到第一段(r40_thread_after_new_only)
k r40-chat-data.js "if (!t.more_after || !P.length) break;" "break;"
# RS132 整串讀把往上讀過的舊貼文丟掉(r40_thread_full_keeps_older)
k r40-chat-data.js "RAW.splice(i, RAW.length - i, ...P);" "RAW.length = 0; RAW.push(...P);"
# RS133 舊 aibd(沒有 thread_after)也送 ?after=(r40_thread_after_fallback)
k r40-chat-data.js "canAfter = Array.isArray(r) && r.includes('thread_after');" "canAfter = true;"
# RS134 看更早的對話接到最後面(r40_thread_older_pages)
k r40-chat-data.js "RAW.unshift(...(t.posts || [])" "RAW.push(...(t.posts || [])"
# RS135 讀到舊貼文當成新訊息(捲到最下面、算未讀)(r40_thread_older_pages)
k r40-chat-data.js "window.__grp.changed(isNew && fresh.length > 0," "window.__grp.changed(fresh.length > 0,"
# RS136 共同對話沒有「看更早的對話」(r40_regen_equals_dist 先咬;r40_thread_poke_reads_new)
k chat-group40.js "rows.push({id:'older'," "void({id:'older',"
# RS137 「看更早的對話」按了被對話框自己的點擊擋掉(冒泡階段才聽)(r40_thread_poke_reads_new)
k r40-chat-data.js "window.__older(); } }, true);" "window.__older(); } });"
# RS138 頭像小卡又出現 dgrs(權限沒換成白話)(r40_avatar_card_fields)
w "const avcMode = (m) => { try { return apModeOf(m)[0]; } catch (e) { return ''; } };" "const avcMode = (m) => m;"
# RS139 頭像小卡又出現 claude-opus-5-5(內部 id)(r40_avatar_card_fields)
w "    if (!l) return b;" "    l = id; if (!l) return b;"
# RS140 r40 對話框又回到一條式 @名字 · claude · dgrs ·…(r40_avatar_card_behaviour)
w "const card = !tipOverride && AVC_ON() ? avcData(s, code) : null;" "const card = null;"
# RS141 滑過馬上跳出(沒有等 300 ms)(r40_avatar_card_behaviour)
w "AVC_T = setTimeout(() => avcShow(el), 300);" "avcShow(el);"
# RS142 按 Esc 收不掉(r40_avatar_card_behaviour)
w "if (e.key === 'Escape' && AVC && !AVC.hidden) { off(); }" "if (false) { off(); }"
# RS143 r40 輸入框提示字又帶 @、供應商、模式(r40_placeholder_name_only)
w "const phWho = (s) => (AVC_ON() ? avcName(s) : '@' + seatName(s));" "const phWho = (s) => ('@' + seatName(s));"
# RS144 舊頁提示字也被改成只有名字(r40_placeholder_name_only)
w "const phWho = (s) => (AVC_ON() ? avcName(s) : '@' + seatName(s));" "const phWho = (s) => (avcName(s));"
# RS183 舊畫面頭像列按了「還有 N 席停著」也只看得到 6 席(ws_stopped_more)
w 'return S.ppAll ? L : L.slice(0, 6);' 'return L.slice(0, 6);'
# RS184 舊畫面「還有 N 席停著」按了沒反應(dead_button)
w $'    if (x.closest(\'[data-ppmore]\')) { S.ppAll = !S.ppAll; render(); return; }' $'    if (x.closest(\'[data-ppmore-x]\')) { S.ppAll = !S.ppAll; render(); return; }'
# RS185 舊畫面停著的席又只取前 6 席(ws_stopped_all)
w 'seatAt(a) > seatAt(b) ? -1 : 0));' 'seatAt(a) > seatAt(b) ? -1 : 0)).slice(0, 6);'
# RS186 舊畫面再啟動後沒有再看結果(ws_restart_watch)
w 'rsWatchCheck();' 'void 0;'
# RS187 舊畫面一開就結束的席寫成已再啟動(ws_restart_watch)
w $'delete W[id]; say(nm + \' 開不起來:\' + rsFailWhy(x), \'err\');' $'delete W[id]; say(nm + \' 已再啟動\', \'ok\');'
# RS188 舊畫面剛開 1 秒就說開起來了(ws_restart_watch;錨點跟著 44681be84b 的 ended_at 判法改,9ad07 12-16 C3)
w $'if (x.state !== \'pending\' && Date.now() - Date.parse(x.started_at) >= 3000) { delete W[id];' $'if (x.state !== \'pending\') { delete W[id];'
# RS189 新畫面停著的 AI 把封存的席也算進去(r40_stop_all_listed)
k r40-stop.js $'String(s.state || \'\').toLowerCase() === \'archived\' || ' ''
# RS190 新畫面一開就結束的席寫成開起來了(r40_stop_verdict;錨點跟著 44681be84b 帶 sid 改,9ad07 12-16 C3)
k r40-stop.js $'return { kind: \'fail\', say: \'開不起來:\' + failWhy(x), sid: x.id };' $'return { kind: \'up\', say: \'開起來了\', sid: x.id };'
# RS191 新畫面剛開就說開起來了(r40_stop_verdict)
k r40-stop.js 'now - Date.parse(x.started_at) >= 3000 ?' 'true ?'
# RS192 新畫面拿上一次那一段當這次的結果(r40_stop_verdict)
k r40-stop.js $'Date.parse(y.started_at || \'\') >= t0 - 5000' 'true'
# RS193 左欄沒有「停著的 AI」那一列(r40_regen_equals_dist 先咬;r40_stop_hooks)
k shell.js $'${undB()}${window.r40stop?window.r40stop.row():\'\'}' '${undB()}'
# RS194 新畫面沒載 r40-stop.js(r40_stop_hooks)
k r40-data.js $'st.src = \'r40-stop.js\';' $'st.src = \'r40-src.js\';'
# RS195 席全停時「還沒有開 AI」頁沒有停著的 AI 卡(r40_regen_equals_dist 先咬;r40_stop_empty)
k shell.js $'</p>${window.r40stop?window.r40stop.big():\'\'}<button class="big" data-tab="ai">' '</p><button class="big" data-tab="ai">'
# RS196 停著名單讀到了,空頁不重畫、卡一直出不來(r40_stop_empty)
k r40-stop.js $'else if (document.querySelector(\'#app .empty\') && typeof draw === \'function\') draw();' $'else if (false && typeof draw === \'function\') draw();'
# RS197 名單沒變也整頁重畫(R15;r40_stop_empty)
k r40-stop.js 'if (k !== drawn || force === true) {' 'if (k === k) {'
# RS198 aibd 擋下的原因沒換白話(r40_stop_refused)
k r40-stop.js $'start_failed: \'AI 程式沒能啟動\', version_unread' $'start_failed: \'start_failed\', version_unread'
# RS199 aibd 擋下的寫成「沒有再啟動:restart_refused」(r40_stop_refused)
k r40-stop.js $'e && e.code === \'restart_refused\' ? \'開不起來:\'' $'e && e.code === \'restart_refusedx\' ? \'開不起來:\''
# RS200 停著卡沒有樣式(r40_stop_empty)
k r40-extra.css '.r40stopbig{display:flex' '.r40stopbigx{display:flex'
# RS201 新畫面把 ended_at 有值的那段當還在(秒退的 stop_unconfirmed 不算停著;r40_stop_ended_at)
k r40-stop.js 'const alive = (x) => !!x && x.ended_at == null && [' 'const alive = (x) => !!x && ['
# RS202 新畫面只認 state 判結束,stop_unconfirmed 當在跑(r40_stop_verdict)
k r40-stop.js $'if (x.ended_at != null) return { kind: \'fail\'' $'if (x.state === \'exited\') return { kind: \'fail\''
# RS203 新畫面不看 seat_restart 回的那一段,照時間抓到別段(r40_stop_verdict)
k r40-stop.js 'const x = sid ? A.find((y) => y && y.id === sid) :' 'const x = false ? A.find((y) => y && y.id === sid) :'
# RS204 跑了很久才停也寫成一啟動就結束(r40_stop_verdict)
k r40-stop.js $'(quick || !x || !x.ended_at ? \'一啟動就結束了\'' $'(quick || true ? \'一啟動就結束了\''
# RS205 開不起來時抓的不是錯誤那一行(r40_stop_ended_at)
k r40-stop.js $'p.stream === \'stderr\' && String(p.line || \'\').trim()' $'p.stream === \'stdout\' && String(p.line || \'\').trim()'
# RS206 AI 頁停著的席沒有再啟動(r40_ai_seats)
k r40-stop.js 'const btn = st ?' 'const btn = false ?'
# RS207 讀到的 sessions 沒交給 AI 頁,卡上使用中不會更新(r40_ai_seats_hooks)
k r40-stop.js $'if (typeof window.R40_SESS === \'function\') window.R40_SESS(ss && ss.sessions);' 'if (false) window.R40_SESS(ss && ss.sessions);'
# RS208 AI 頁把秒退的那段當使用中(r40_people_on_ended_at)
k r40-data.js $'(x) => x && x.ended_at == null && [\'running\'' $'(x) => x && [\'running\''
# RS209 AI 頁一位人格只列 4 席(r40_people_order)
k r40-data.js 'const s4 = mine.slice().sort((a, b) => (b.on - a.on) || (b.t - a.t));' 'const s4 = mine.slice().sort((a, b) => (b.on - a.on) || (b.t - a.t)).slice(0, 4);'
# RS210 AI 頁卡上沒寫共幾席(r40_regen_equals_dist 先咬;r40_ai_seats_hooks)
k shell.js 'if(m>1&&!full)return n||q?' 'if(m>99&&!full)return n||q?'
# RS222 再啟動鈕在窄欄折成兩行(r40_ai_seats_hooks)
k r40-extra.css '.r40stopl li>button{flex:none;white-space:nowrap}' '.r40stopl li>button{flex:none}'
# RS211 AI 頁側欄沒列這位的席位(r40_regen_equals_dist 先咬;r40_ai_seats_hooks)
k shell.js $'${hint(a)}${window.r40stop?window.r40stop.seats(a,window.R40_FULL):\'\'}' '${hint(a)}'
# RS214 AI 頁席位清單沒有樣式(r40_ai_seats_hooks)
k r40-extra.css '.r40seats{margin-top:14px}' '.r40seatsx{margin-top:14px}'
# RS213 舊畫面再啟動後只認 state(ws_restart_watch)
w $'if (x.ended_at == null) { if (x.state !== \'pending\'' $'if (x.state !== \'exited\') { if (x.state !== \'pending\''
# RS212 舊畫面 42ms 就退的席也跳「開好了」(nt_open_too_soon)
w $'se.state === \'running\' && se.ended_at == null && Date.now() - Date.parse(se.started_at || \'\') >= 3000,' $'se.state === \'running\','
# RS215 舊畫面跑了很久才停也寫成一啟動就結束(ws_restart_watch)
w $'(quick || !x || !x.ended_at ? \'一啟動就結束了\' : \'跑了一下就停了\') + ec;' $'(\'一啟動就結束了\') + ec;'
# RS216 停著的窗回到白底(不是 r40 的深色窗;r40_stop_dark_words)
k r40-stop.js 'class="box sp r40stopw"' 'class="sys r40stopw"'
# RS217 停著的窗還說換版後每一席都要再啟動(r40_stop_dark_words)
k r40-stop.js '這幾位沒有自己回來,按再啟動把它開回來' '換版或重開 AIB 之後,每一席都要再啟動一次,按再啟動把它開回來'
# RS218 換版延續的配對被擋只寫 403,沒有重新確認(r40_pair_carried)
k r40-owner.js 'catch (e) { if (isCarried(e) && !again) {' 'catch (e) { if (false && !again) {'
# RS219 這台叫不出驗證窗也放「按指紋確認」(r40_pair_carried)
k r40-owner.js 'if (!(st && st.reconfirm === true))' 'if (!(st))'
# RS220 重新確認不用 aibd 給的 reconfirm_act(r40_pair_carried)
k r40-owner.js $'await ask(typeof key === \'string\' && key ? key : type);' 'await ask(type);'
# RS221 重新確認成功後沒有把剛才那個 act 再送一次(r40_pair_carried)
k r40-owner.js 'return act(type, body, what, more, true); }' 'return {}; }'
# RS223 新畫面開 AI 被延續配對擋下只寫 403,沒有就地重新確認(r40_pair_carried_open)
k r40-data.js 'window.r40owner.isCarried(e)) {' 'window.r40owner.isCarried({})) {'
# RS224 一次開好幾位就問好幾次指紋(r40_pair_carried_open)
k r40-owner.js 'const carried = (type, body, what, key) => rcP || (rcP = carried1(type, body, what, key)' 'const carried = (type, body, what, key) => (rcP = carried1(type, body, what, key)'
# RS225 開 AI 沒開成時寫原碼,不是白話(r40_pair_carried_open)
k r40-data.js $'finger_cancel: \'你按了取消,沒有開\'' $'finger_cancelx: \'你按了取消,沒有開\''
# RS226 只認 pair_carried:aibd 再啟動 / 開席真的回的 carried_pair_read_and_safe_only + reconfirm_act 不走指紋(aeb5c VERIFY-r5 M;r40_pair_carried)
k r40-owner.js $'(e.body && typeof e.body.reconfirm_act === \'string\' && !!e.body.reconfirm_act) || CARRIED.includes(e.code)' $'e.code === \'pair_carried\''
# RS227 別的 403(例 dgrs_needs_switch)也跳「按指紋確認」(r40_pair_carried)
k r40-owner.js '(e.status === 403 || e.status == null) && ((e.body' 'true || ((e.body'
# RS228 延續配對擋下的開 AI 還叫人直接按重試(aeb5c r5 r2 Low;r40_open_carried_retry)
k r40-data.js "CARRY_RE.test(o.err) ? tr('{w}。重新配對後" "false ? tr('{w}。重新配對後"
# RS229 AI 頁開 AI 選了停著的舊席也直接說開好了(r40_open_stopped_hooks)
k r40-data.js 'const stopped = !!(sx && !sx.on && !sx.old' 'const stopped = !!(false && !sx.on && !sx.old'
# RS230 再啟動那一席不在停著清單就當開不起來(它其實在跑;r40_open_stopped)
k r40-stop.js $'if (!s) return { kind: \'up\', say: \'在跑\' }; }' $'if (!s) return { kind: \'fail\', say: \'在跑\' }; }'
# RS231 再啟動沒回結果,開 AI 那邊等不到(r40_open_stopped)
k r40-stop.js $'if (v.kind === \'up\' || v.kind === \'fail\') return v;' $'if (v.kind === \'up\' || v.kind === \'fail\') return;'
# RS232 新畫面不認 aibd 的 why 字串 session_in_use(r40_stop_verdict 先咬;r40_stop_why_string)
k r40-stop.js $'const WHY = { session_in_use: \'它上一段的對話還被占著,接不回去\'' $'const WHY = { session_in_usex: \'它上一段的對話還被占著,接不回去\''
# RS233 舊畫面不認 aibd 的 why 字串 session_in_use(ws_restart_why_string)
w $'const RS_FAIL = { session_in_use: \'它上一段的對話還被占著,接不回去\'' $'const RS_FAIL = { session_in_usex: \'它上一段的對話還被占著,接不回去\''
# RS175 審核中不見了:reviewer 在 look / run 還是放查資料 / 執行測試(r40_rooms_eight)
k chat-boot.js $'const rv = !!x.reviewer, r = rv && (base === \'look\' || base === \'run\') ? \'review\' : base;' 'const rv = !!x.reviewer, r = base;'
# RS176 出錯的席沒說出錯(r40_rooms_eight)
k chat-boot.js $'next[code] = { r, l: why || item[code] || \'\' };' $'next[code] = { r, l: item[code] || \'\' };'
# RS177 第一次看到 rooms 沒補這半小時的紀錄(r40_rooms_eight)
k chat-boot.js 'if (!since) { since = t - SPAN * 1000; return now(); }' 'if (!since) { since = t; }'
# RS178 窗口開頭之前那一筆算成負的秒數(r40_rooms_half_hour)
k chat-boot.js 'Math.max(0, Math.round((e[0] - start) / 1000))' 'Math.round((e[0] - start) / 1000)'
# RS179 之後每次又讀整整 30 分鐘(r40_rooms_history_since_last)
k chat-boot.js 'since = t - 60000; // 下一次' 'since = t - SPAN * 1000; // 下一次'
# RS180 舊 aibd(沒有 rooms)也走 rooms 那條,一間都不畫(r40_rooms_old_aibd)
k chat-boot.js 'if (b && Array.isArray(b.rooms)) {' 'if (b) {'
# RS181 同一段讀兩次,換間重複記(r40_rooms_history_since_last)
k chat-boot.js 'L = L.filter((e) => e[0] < from);' 'L = L.slice();'
# RS182 沒有換間紀錄的席,現在這一間沒記(r40_rooms_half_hour)
k chat-boot.js 'if (!last || last[1] !== base) L.push(' 'if (false) L.push('
# RS234 專案頁只列開發流程，不讀 GET /api/v1/projects(專案卡)(r40_project_date_wired 先咬;r40_all_projects_wired)
k r40-data.js 'projects: allProjects(ap, pj, bd), people:' 'projects: projects(pj, bd), people:'
# RS235 專案的最近又算 last_open_at(卡片檔改過、沒人開過的也排進最近的專案;aeb5c L1;r40_all_projects)
k r40-data.js 'o = Math.max(0, ...E.map((x) => Date.parse(x.at) || 0))' $'o = Date.parse(p.last_open_at || \'\') || 0'
# RS236 勾專案不帶回做過的 AI(seats_ever 不算;r40_projects_seats_ever_hist)
k r40-data.js 'for (const [id, L] of TE || []) for (const x of L) E.push([id, x.seat, x.at]);' 'for (const [id, L] of TE || []) for (const x of L) break;'
# RS237 開發流程外掛關著，上方「專案」整頁不見(r40_proj_tab_without_plugin)
k shell.js $'(p.id===\'proj\'||plOn(p))' 'plOn(p)'
# RS238 開發流程外掛關著還列「AI 開發流程外掛」那一列(r40_flow_on)
k r40-data.js 'flowOn: () => api._pj !== null,' 'flowOn: () => true,'
# RS239 一次開好幾位停著的，同時送再啟動，後面的都「另一位正在再啟動」(r40_open_stopped_hooks)
# 39ac5 12-16 重錨:改成 rsGo(送出去就換下一位;aeb5c L3)
k r40-data.js 'const open = stopped ? rsGo(FULL[a.seat]).then(' 'const open = stopped ? window.r40stop.go(FULL[a.seat]).then('
# RS240 新增專案沒建成，畫面上那一列還留著、也不說(r40_new_project_fail_said)
k r40-data.js 'S.P = S.P.filter((x) => x !== p); S.ps.delete(p.id); draw();' 'draw();'
# RS241 專案卡不寫只有代號的舊席(r40_proj_old_codes)
k shell.js 'esc(p.oc)' 'esc(p.ox)'
# RS242 舊 aibd(沒有 /api/v1/projects)專案頁變空的(r40_project_date_wired 先咬;r40_all_projects_old_aibd)
k r40-data.js 'if (!L) return base;' 'if (!L) return [];'
# RS243 專案卡上的舊席代號沒收(r40_all_projects)
k r40-data.js 'if (old.length) r.oc =' 'if (false) r.oc ='
# RS244 專案卡的 id 不清字，引號進了 data-pj(r40_all_projects)
k r40-data.js $'.replace(SAFE_ID, \'_\')' '.replace(SAFE_ID, (c) => c)'
# RS245 從專案開 AI 不帶 project_uid(開好的席不算做過這個專案;r40_open_with_project_uid)
k r40-data.js 'puOf(a.pj) ? { project_uid: puOf(a.pj) } : {}, a.model' '{}, a.model'
# RS246 舊 aibd 也帶 project_uid(RawOpen deny_unknown_fields,開 AI 整個被拒;r40_open_with_project_uid)
k r40-data.js 'const puOf = (pj) => (pj && api._ap ?' 'const puOf = (pj) => (pj ?'
# RS247 專案沒記原本的 uid(卡片 id 清過字，帶錯;r40_open_with_project_uid)
k r40-data.js 'r.uid = String(p.uid != null ? p.uid : p.id);' $'r.uid = \'\';'
# RS248 project_uid 被拒(舊 aibd / 專案不在了)開 AI 就失敗，不拿掉重送(r40_open_project_uid_retry)
k r40-data.js 'if (b.project_uid && e && e.status === 400' 'if (false && e && e.status === 400'
# RS249 舊 aibd 不認 project_uid(400 body)不重送，開 AI 失敗(r40_open_project_uid_retry)
k r40-data.js $'[\'project_uid\', \'project_unknown\', \'body\'].includes(e.code)' $'[\'project_uid\', \'project_unknown\'].includes(e.code)'
# RS250 沒有模型紀錄的席又寫「沒有版號紀錄」,不寫實際會用的預設(r40_model_none_default)
k shell.js $'(window.r40data&&r40data.dfltName?r40data.dfltName(b):\'沒有版號紀錄\')' $'\'沒有版號紀錄\''
# RS251 那一家查不到模型清單時又寫「—」(r40_model_default_name)
k r40-data.js $'[[\'\', api.dfltName(k)]]' $'[[\'\', DASH]]'
# RS252 不讀 version.default_models,預設型號永遠寫「自己選」(r40_model_default_name)
k r40-data.js "return typeof m === 'string' && m ? tr('預設({m})', { m })" "return false ? tr('預設({m})', { m })"
# RS253 只有別名的一家(claude)選單一個型號都沒有(r40_models_alias_only_listed)
k r40-data.js '.concat((real.length ? real : L).map(' '.concat(real.map('
# RS254 有真型號的一家也列別名(r40_models_alias_only_listed)
k r40-data.js $'real = L.filter((m) => m.source !== \'alias\');' 'real = L;'
# RS255 只有別名的一家第一項不是「預設」,新席每次都送 fable,蓋掉 aibd 的 default_models(r40_models_alias_only_listed)
k r40-data.js $'(real.length ? [] : L.length ? [[\'\', \'\']] : [])' '[]'
# RS256 開發流程專案的最近又拿看板最後一步的時間(不是 AI 開過;aeb5c L1;r40_all_projects)
k r40-data.js $'r.o = o; r.d = o ? fmt(new Date(o).toISOString()) : \'\';' 'if (o > (r.o || 0)) { r.o = o; r.d = fmt(new Date(o).toISOString()); }'
# RS257 一起開啟時下一位要等前一位開起來才送(後面幾位晚好幾秒才「啟動中」;aeb5c L3;r40_open_stopped_next_after_sent)
k r40-data.js 'p = rsq.catch(() => {}).then(() => window.r40stop.go(id, sent));' 'p = rsq.catch(() => {}).then(() => window.r40stop.go(id));'
# RS258 再啟動送出去了不通知(下一位只能等結果;aeb5c L3;r40_open_stopped_next_after_sent)
k r40-stop.js $'if (typeof sent === \'function\') sent();' 'if (false) sent();'
# RS259 設定窗換模型按取消也照送(r41 1;r40_model_cancel_keeps)
k r40-model.js "if (t.dataset.r40m === 'yes') go(); else back();" 'go();'
# RS260 換模型失敗也把模型欄改成新的(r41 1;r40_model_fail_keeps)
k r40-model.js "else note = { code: a.code, text: tr('沒換成:{w}', {" "else put(), note = { code: a.code, text: tr('沒換成:{w}', {"
# RS261 開著的席選了別的模型不問就換(r41 1;r40_model_hooked)
k shell.js 'r40model.differs(PK.u,v)' 'false'
# RS262 Grok 換模型也說對話會接回來(r41 1,18992 計畫 2;r40_model_grok_new_talk)
k r40-model.js $'esc(b === \'grok\' ? tr(' $'esc(false ? tr('
# RS263 「沿用原本的 · 沒有版號紀錄」又回來(r41 1;r40_model_hooked)
k shell.js "[...(s&&s.ai===b&&!s.m&&!MODELS[b].some(x=>x[0]==='')?[[b+':',modelName(b,''),'現在用的']]:[]),...MODELS[b]" "[...(s&&s.ai===b&&!s.m?[[b+':','沿用原本的','沒有版號紀錄']]:[]),...MODELS[b]"
# RS264 權限開關按了先翻成想要的(還沒驗證就畫成開;r41 2 afb95;r40_perm_switch_wait_finger)
k r40-perm.js $'aria-checked="${on}" data-r40pk' $'aria-checked="${w ? w.want : on}" data-r40pk'
# RS265 調高權限不寫「等你按指紋」(r41 2;r40_perm_switch_wait_finger)
k r40-perm.js "phase: want ? 'finger' : 'send'" "phase: 'send'"
# RS266 aibd 有一項一項的 act 了開關還是說還沒接上(r41 2;r40_perm_switch_live)
k r40-perm.js 'const live = known && canSw();' 'const live = false;'
# RS267 設定窗沒有「權限」鈕(r41 2;r40_perm_panel_button)
k r40-perm.js "spa.insertAdjacentHTML('afterbegin'," 'void ('
# RS268 一項開關又多送 base(aibd deny_unknown_fields 會擋;18992 r41;r40_perm_switch_raise)
k r40-perm.js '{ seat_id: sid, items: it, idem_key: idem() }' "{ seat_id: sid, base: 'work', items: it, idem_key: idem() }"
# RS269 關掉權限也說「驗證過了」(關掉不用指紋;r40_perm_switch_lower)
k r40-perm.js "return raise ? tr('驗證過了;再啟動這一位之後才生效')" "return true ? tr('驗證過了;再啟動這一位之後才生效')"
# RS270 人格提案、連主機沒有模式給也能按(aibd 409 item_not_enforceable;r40_perm_switch_not_enforceable_grey)
k r40-perm.js "const NOSW = ['chat', 'persona', 'host'];" "const NOSW = ['chat'];"
# RS271 不是最新也寫「最新」(r41 1;r40_models_catalog_labels)
k r40-data.js "(m.latest === true ? tr(' · 最新') : '')" "tr(' · 最新')"
# RS272 沒有夥伴說過的別名沒寫原因(r41 1 9ad07 空的樣子;r40_models_catalog_labels)
k r40-data.js "return tr('{a} · 還不知道版號', { a: str(m.alias) ? m.alias : String(m.id) });" 'return old;'
# RS273 「預設」不寫實際用的那一版(r41 1;r40_models_catalog_labels)
k r40-data.js "if (r && typeof r === 'object') return" 'if (false) return'
# RS274 別名跟它說過的完整 id 不算同一版(選 opus 也要問、會送;r40_models_catalog_ids)
k r40-data.js 'api.sameVer = (b, x, y) => { if (x === y) return true;' 'api.sameVer = (b, x, y) => { return x === y;'
# RS275 席記的完整 id 照印原碼(不照目錄寫名字;r41 1;r40_model_hooked)
k shell.js 'r40data.verName?r40data.verName(b,m):m' '0?0:m'
# RS276 第二大腦下拉空的也不說為什麼(r41 #9;r40_brain_empty_why)
k r40-data.js 'if (L.length && !(b && b.demo === true)) return skip;' 'return skip;'
# RS277 外框的第二大腦下拉沒接 brainWhy(r41 #9;r40_brain_empty_why)
k shell.js "'先不指定',window.r40data&&r40data.brainWhy?r40data.brainWhy():''" "'先不指定',''"
# RS278 重新整理後開著的席專案又變空的(aeb5c L1,r41 #10A;r40_live_seat_keeps_project)
k r40-data.js 'n0: a.n, pj: api.pjOf(FULL[x.id]),' "n0: a.n, pj: '',"
# RS279 開著的席的專案不看 aibd 記的 project_uid(r41 #10A;r40_live_seat_keeps_project)
k r40-data.js "if (row && typeof row.project_uid === 'string' && row.project_uid)" 'if (false)'
# RS280 草稿確認帶 ticket 重送換了一把 idem_key(aibd 綁同一把;r41 #10B;r40_flow_talk_draft_confirm)
k r40-flow-talk.js 'const r = await act(type, Object.assign({}, body, { ticket: first.ticket }), key);' 'const r = await act(type, Object.assign({}, body, { ticket: first.ticket }), idem());'
# RS281 同意存成草稿沒等本人驗證(202 當成存好;r41 #10B;r40_flow_talk_draft_confirm)
k r40-flow-talk.js 'if (r.__status === 202 && r.ticket) await ticket(' 'if (false) await ticket('
# RS282 重新整理後討論過的專案不見(aeb5c M1;r40_flow_talk_reload_lists)
k r40-flow-talk.js 'if (g.tid) got.push([p, g]);' 'if (false) got.push([p, g]);'
# RS283 流程頁開始討論又走示範(不建專案、AI 回寫死的話;r41 #10B;r40_flow_talk_hooked)
k flow.js 'if(window.r40talk)return r40talk.start(demo,t);' ''
# RS284 送不出去也當成送了(r41 #10B;r40_flow_talk_fail_says)
k r40-flow-talk.js "catch (e) { d.d.talk.pop(); fail(d, e, tr('沒有送出')); }" "catch (e) { d.wait = ''; }"
# RS285 開討論沒找外框開著的 AI(r41 #10B;r40_flow_talk_start_acts)
k r40-flow-talk.js 'if (m.length) return m.slice(0, 3);' 'if (m.length) return [];'
# RS286 aibd 寫給收整理 AI 的固定說明也放進你看的對話(r41 #10B;r40_flow_talk_reload_lists)
k r40-flow-talk.js "p && p.flow !== 'collector_intro' && p.auto !== 'collector_intro'" 'p'
# RS287 真的討論等 AI 回話時不能再說(r41 #10B;r40_flow_talk_hooked)
k flow.js 'if(!wait||demo.real){const n=mine(D)' 'if(!wait){const n=mine(D)'
# RS288 格子上常用的那顆大腦標「常用」(r41 usual_brain;r40_brain_usual_marked)
k shell.js 'a.brain===a.b?(window' 'a.brain===a.b&&false?(window'
# RS289 大腦下拉裡常用的那顆標「常用」(r41 usual_brain;r40_brain_usual_marked)
k shell.js 'k===a.b?(window' 'k===a.b&&false?(window'
# RS290 選了人格預先勾它常用的大腦(r41 usual_brain;r40_brain_usual_marked)
k shell.js ',brain:a.b,role:a.r,' $',brain:\'\',role:a.r,'
# RS291 權限頁英文表少一句(R22;r40_r22_every_key)
k r40-perm.js "'高風險': 'High risk', " ''
# RS292 換模型的一句寫死中文(R22;r40_r22_no_bare_chinese)
k r40-model.js "text: tr('沒換成:找不到這一位的完整席號,請重新整理')" "text: '沒換成:找不到這一位的完整席號,請重新整理'"
# RS293 流程頁不看語言、永遠中文(R22;r40_r22_switches_lang)
k r40-flow-talk.js "const T = TR[lg()], o = (T && T[s]) || s;" "const T = TR[''], o = (T && T[s]) || s;"
# RS294 英文那句的 {x} 跟中文不一樣多(R22;r40_r22_same_slots)
k r40-perm.js "'底 {m}': 'Base: {m}'" "'底 {m}': 'Base: {x}'"
# RS295 開討論不照頁面語言(R22;r40_r22_flow_you_and_talk_lang)
k r40-flow-talk.js '{ project: d.pid, members: m, lang: talkLang() }' "{ project: d.pid, members: m, lang: 'zh-TW' }"
# RS296 流程頁的「你」不照語言換(R22;r40_r22_flow_you_and_talk_lang)
k flow.js "(demo.real&&a==='你'?r40talk.tr('你'):a)+' · '+h" "a+' · '+h"
# RS297 預設那一項不照語言換(R22;r40_r22_model_menu)
k r40-data.js "tr('預設 · {v}', { v: r.version_label + '(' + r.model_id + ')' })" "'預設 · ' + r.version_label + '(' + r.model_id + ')'"
# RS298 本人驗證窗英文表少一句(R22;r40_r22_every_key)
k r40-owner.js "'取消': 'Cancel', " ''
# RS299 本人驗證窗的鈕寫死中文(R22;r40_r22_no_bare_chinese)
k r40-owner.js $'${esc(tr(\'按指紋確認\'))}' '按指紋確認'
# RS300 沒做成的那一句不照語言換(R22;r40_r22_owner_and_notices)
k r40-owner.js "tr('{w},所以什麼都沒改。', { w: tr(SAY[e.code]) })" "tr(SAY[e.code]) + '{w}'"
# RS301 「還沒接上」的滑過字永遠中文(R22;r40_r22_owner_and_notices)
k r40-data.js $'title="${todoText()}"' $'title="${TODO_TEXT[\'zh-TW\']}"'
# RS302 開好了的通知寫死中文(R22;r40_r22_no_bare_chinese)
k r40-data.js "tr('可以開始派工')" "'可以開始派工'"
# RS303 外框日文表少一句(R22;r40_r22_every_key)
k r40-data.js "'請再試一次': 'もう一度お試しください', " ''
# RS304 換語系外框的 <html lang> 不跟著換(9ad07 r41 語系;r40_lang_shell_html)
k shell.js 'lgSet=()=>{lgKeep();lgHtml();draw();lgSend()}' 'lgSet=()=>{lgKeep();draw();lgSend()}'
# RS305 語系又寫回瀏覽器(r41 語系存 aibd;r40_lang_shell_html)
k shell.js 'const lgKeep=()=>{if(window.r40data&&r40data.langSave)r40data.langSave(LG)}' "const lgKeep=()=>{try{localStorage.setItem('aib.r40.lang',JSON.stringify(LG))}catch(e){}}"
# RS306 對話框收到語系不換 <html lang>(r40_lang_chat_html)
k r40-chat-data.js 'if (Array.isArray(e.data.lg)) { const c' 'if (false) { const c'
# RS307 流程框換了語系不重畫(r40_lang_flow_html)
k r40-flow-data.js "document.documentElement.lang = v; if (typeof window.draw === 'function') window.draw(1); return true;" 'document.documentElement.lang = v; return true;'
# RS308 存語系不帶讀到的 revision(r40_lang_saved_in_aibd)
k r40-data.js "act({ type: 'prefs_set', name: 'lang', expected_revision: LANG.rev, value: val })" "act({ type: 'prefs_set', name: 'lang', expected_revision: 0, value: val })"
# RS309 別的分頁改過語系(409)就放棄(r40_lang_409_reread)
k r40-data.js 'LANG.q = LANG.q.then(put).catch(async (e) => { if (e.status !== 409) throw e;' 'LANG.q = LANG.q.then(put).catch(async (e) => { throw e;'
# RS310 舊的語系不搬進 aibd(r40_lang_moved_once)
k r40-data.js "if (j.revision || typeof LG !== 'object'" "if (true || typeof LG !== 'object'"
# RS311 aibd 存的語系讀到了不套(r40_lang_saved_in_aibd)
k r40-data.js "if (v && typeof v === 'object' && typeof v.v === 'string') return langApply(v);" "if (v && typeof v === 'object' && typeof v.v === 'string') return;"
# RS312 驗證窗的狀態讀不到就帶 ticket 重送(afb95 N2;r40_flow_talk_draft_confirm)
k r40-flow-talk.js "if (st !== 'approved') continue;" "if (st && st !== 'approved') continue;"
# RS313 舊頁指紋卡沒給到期又寫回 600 秒(r41_fp_left_ws_helpers)
w 'const FP_TICKET_SECS = 120;' 'const FP_TICKET_SECS = 600;'
# RS314 舊頁不收 unix 秒的到期(r41_fp_left_ws_helpers)
w "const fpExp = (v) => { const n = typeof v === 'number' ? (v < 1e12 ? v * 1000 : v) :" "const fpExp = (v) => { const n = typeof v === 'number' ? v :"
# RS315 舊頁倒數用放棄的時間(15 分)寫(r41_fp_left_ws_wait)
w 'until = fpShown(r), hard = fpHard(r);' 'until = fpHard(r), hard = fpHard(r);'
# RS316 舊頁讀不到單的狀態也等 15 分(r41_fp_left_ws_wait)
w 'if (Date.now() > (probe ? hard : until)) throw' 'if (Date.now() > hard) throw'
# RS317 驗證窗沒給到期寫回 600 秒(r41_fp_left_owner_no_expiry)
k r40-owner.js 'const TICKET_SECS = 120;' 'const TICKET_SECS = 600;'
# RS318 驗證窗倒數到 0 就停,不等 aibd 說到期(r41_fp_left_owner_no_expiry)
k r40-owner.js 'if (Date.now() > (probe ? hard : until)) throw' 'if (Date.now() > until) throw'
# RS319 驗證窗不收 unix 秒的到期(r41_fp_left_owner_unix)
k r40-owner.js "const expMs = (v) => { const n = typeof v === 'number' ? (v < 1e12 ? v * 1000 : v) :" "const expMs = (v) => { const n = typeof v === 'number' ? v :"
# RS320 流程頁草稿確認沒給到期寫回 600 秒(r41_fp_left_flow_waits_aibd)
k r40-flow-talk.js ': now + 120000, hard' ': now + 600000, hard'
# RS321 流程頁倒數到 0 就停,不等 aibd 說到期(r41_fp_left_flow_waits_aibd)
k r40-flow-talk.js 'if (st) seen = true;' 'if (false) seen = true;'
# RS322 流程頁讀不到單的狀態也等 15 分(r41_fp_left_flow_unread)
k r40-flow-talk.js 'if (Date.now() > (seen ? hard : until)) throw' 'if (Date.now() > hard) throw'
# RS323 英文拿成日文那一欄(r41_i18n_table_and_patterns)
k r40-i18n.js 'const LGS = { en: 0, ja: 1, ko: 2 };' 'const LGS = { en: 1, ja: 1, ko: 2 };'
# RS324 句子裡的那一段是表裡的字也不換(「第二大腦:先不指定」;r41_i18n_table_and_patterns)
k r40-i18n.js 'w = v.length < s.length ? one(v, i) : null;' 'w = null;'
# RS325 數字的位置收任何字(r41_i18n_only_the_table)
k r40-i18n.js "const NUM = '([0-9][0-9.,:]*[A-Za-z%]*)';" "const NUM = '(.+?)';"
# RS326 程式讀回 textContent 拿到英文,會跟 chat-frame40 互相改(r41_i18n_text_swap)
k r40-i18n.js 'if (k && c.nodeValue === k.out) return k.zh;' 'if (false) return k.zh;'
# RS327 換回中文時文字不放回原文(r41_i18n_text_swap)
k r40-i18n.js 'if (out === zh) { if (k) txt.delete(n); if (cur !== zh) n.nodeValue = zh; return; }' 'if (out === zh) { if (k) txt.delete(n); return; }'
# RS328 換回中文時屬性不放回原文(r41_i18n_attrs)
k r40-i18n.js 'if (cur !== zh) el.setAttribute(a, zh); continue; }' 'continue; }'
# RS329 標了 data-no-t 的也換(r41_i18n_skip_owner_windows)
k r40-i18n.js ',[data-no-t],.msg .body,' ',.msg .body,'
# RS330 對話框不載四語(r41_i18n_loaded_by_data_files)
k r40-chat-data.js "i18.src = 'r40-i18n.js'" "i18.src = ''"
# RS331 互相改來改去時不停手(r41_i18n_loop_guard)
k r40-i18n.js 'if (++inWin > 300)' 'if (++inWin > 3e9)'
# RS332 表裡的英文寫成中文(r41_i18n_table_and_patterns)
k r40-i18n.js "'送出': ['Send'," "'送出': ['送出',"
# RS333 一字多義的不看地方就換(互傳上限的「關閉」變 Close;r41_i18n_context_words)
k r40-i18n.js 'n.parentElement && n.parentElement.closest(x[1]));' 'n.parentElement);'
# RS334 中文時也掛整頁的觀察器(r41_i18n_perf_shape)
k r40-i18n.js "function start() { lw.observe(document.documentElement, { attributes: true, attributeFilter: ['lang'] }); sync(); }" "function start() { mo.observe(document.documentElement, { subtree: true, childList: true }); lw.observe(document.documentElement, { attributes: true, attributeFilter: ['lang'] }); sync(); }"
# RS335 每一批變動當下就做,不合併到同一幀(r41_i18n_perf_shape)
k r40-i18n.js 'if (!raf) raf = requestAnimationFrame(flush);' 'flush();'
# RS336 文字節點讀回拿到英文(chat-lock40 那種會每次重寫;r41_i18n_readback_sites)
k r40-i18n.js 'keep(n.parentElement); keepText(n);' 'keep(n.parentElement);'
# RS337 指紋 / 本人驗證窗的字也換(r41_i18n_skip_owner_windows)
k r40-i18n.js ',#fpcbox,#over .sys,' ','
# RS338 aibd 的設定單上沒有 lang 也去試(r40_lang_caps)
k r40-data.js "if (Array.isArray(caps) && !caps.includes('lang')) return;" 'if (false) return;'
# RS339 語言名字前後有空白也送(aibd 會 400;r40_lang_limits)
k r40-data.js "typeof n === 'string' && n === n.trim() && Array.from(n).length >= 1" "typeof n === 'string' && Array.from(n).length >= 1"
# RS340 by 不照 0-9a-z 也送(r40_lang_limits)
k r40-data.js '/^[0-9a-z]{1,16}$/.test(x.by)' 'x.by'
# RS341 舊頁讀單拿到 expires_at 不照它(r41_fp_left_ticket_expiry)
w 'until = hard = Math.min(te, Date.now() + 900000); card.until = until;' 'card.until = until;'
# RS342 驗證窗讀單拿到 expires_at 不照它(r41_fp_left_ticket_expiry)
k r40-owner.js 'until = hard = Math.min(te, Date.now() + 900000); o.until = until;' 'o.until = until;'
# RS343 流程頁讀單拿到 expires_at 不照它(r41_fp_left_ticket_expiry)
k r40-flow-talk.js 'if (te > Date.now()) until = hard = Math.min(te, Date.now() + 900000); }' 'if (te > Date.now()) void te; }'
# RS344 要你決定的卡(.askq)裡的字也換(afb95 M1;r41_i18n_owner_decision_text)
k r40-i18n.js ',.askt,.askq,' ',.askt,'
# RS345 本人驗證窗根沒標 data-no-t(afb95 M1;r41_i18n_owner_decision_text)
k r40-owner.js 'class="sys" data-no-t role="dialog" aria-modal="true" aria-labelledby="r40rct">' 'class="sys" role="dialog" aria-modal="true" aria-labelledby="r40rct">'
# RS346 簽核單欄(#r40cs)的全文也換(afb95 M1 附錄 4;r41_i18n_owner_decision_text)
k r40-i18n.js ',.r40cs,#r40cs,' ',.r40cs,'
# RS347 語言名字的隱形字只擋一部分(U+00AD 等過得去;afb95 N1;r40_lang_limits)
k r40-data.js 'const LANG_BAD = /[\p{Cc}\p{Cf}' 'const LANG_BAD = /[\p{Cc}'
# RS348 r40 框的 askLang 不看 <html lang>(待決卡鈕字跟頁面不同語;r41_dq_asklang_r40)
w "h.getAttribute('data-frame') === 'r40'" "h.getAttribute('data-frame') === 'r40x'"
# RS349 席寫的選項沒標 data-no-t(席寫「取消」被換成 Cancel;r41_dq_seat_options_kept)
w $'${!def && got.includes(o) ? \' data-no-t\' : \'\'}' $'${!def && got.includes(o) ? \'\' : \'\'}'
# RS350 待決卡標哪一席(.nwho)的名字也換(r41_dq_words)
k r40-i18n.js ',.gz-mtx,.nwho,' ',.gz-mtx,'
# RS351 「N 分前」沒有句型(待決卡的時間照中文;r41_dq_words)
k r40-i18n.js "['{n} 分前', ['{n} min ago'" "['{n} 分前了', ['{n} min ago'"
# RS370 外框還沒載時讀到的語系不記下來(重開頁回到中文;r41_lang_applied_after_shell)
k r40-data.js "{ LANG.want = L; return; }" "{ return; }"
# RS371 外框載好後不套記下的語系(r41_lang_applied_after_shell)
k r40-data.js "      if (LANG.want) { const w = LANG.want; LANG.want = null; langApply(w); }" "      if (false) { const w = LANG.want; LANG.want = null; langApply(w); }"
# RS372 對話框換了語系不叫 ws.js 重畫(待決卡鈕字約 40 秒後才換;r40_lang_chat_html)
k r40-chat-data.js "if (typeof window.__wsRender === 'function') window.__wsRender();" "void 0;"
# RS373 ws.js 不給重畫的口子(r41_ws_render_hook)
w "window.__wsRender = () => render();" "window.__wsRenderX = () => render();"
# RS377 關掉模式一定給的那一項不降模式(aibd 回沒有變,頁面降不了;r41_perm_lower_work_to_safe)
k r40-perm.js "const down = !want && k !== 'brain' && GIVES[from] && GIVES[from].includes(k) ? lowerFor(from, k) : '';" "const down = '';"
# RS378 降模式時新模式不給的不一起關(送出的跟現在一樣;r41_perm_lower_work_to_safe)
k r40-perm.js "for (const x of drop) it[x] = false;" "for (const x of []) it[x] = false;"
# RS379 關第二大腦也降模式(模式裡本來就能關;r41_perm_brain_stays_in_mode)
k r40-perm.js "const down = !want && k !== 'brain' && GIVES" "const down = !want && GIVES"
# RS380 aibd 回沒有變也寫已降(r41_perm_lower_unchanged_says_so)
k r40-perm.js "dropN.length && !(r && r.unchanged) ?" "dropN.length ?"
# RS381 這一框藏著時也量待決框(量到 0,鎖成 120px,換語系回來只開一張卡高;tab_pop_hidden_frame_not_measured)
w "if (!r.top && !r.bottom) { if (S.tpH" "if (false) { if (S.tpH"
# RS382 藏著時不沿用上次的高(新畫的待決框沒有上限,卡多時超出外框;tab_pop_hidden_keeps_last_height)
w "if (S.tpH && S.tpH.k === S.tabPop) p.style.maxHeight = S.tpH.h + " "if (false) p.style.maxHeight = S.tpH.h + "
# RS352 沒掛四語表、也沒標 data-lg-r40 的 r40 框也照 <html lang>(那框一直是中文,英文瀏覽器的人看到中文;r41_dq_asklang_r40)
w "=== 'r40' && (typeof r40i18n === 'object' || h.hasAttribute('data-lg-r40'))) {" "=== 'r40') {"
# RS353 左下面板「收起…」沒有句型(r41_i18n_p3_panels)
k r40-i18n.js "['收起{x}', ['Collapse {x}'" "['收起了{x}', ['Collapse {x}'"
# RS354 「關掉」不分地方都換成 Close(只有整頁的關鈕是 Close,別處的「關掉」可能是關閉功能;r41_i18n_p3_panels)
k r40-i18n.js "['關掉', '[data-lbfx2]'," "['關掉', '*',"
# RS355 「 · 」串起來的句子不逐段換(頭像提示的狀態照中文;r41_i18n_p3_panels)
k r40-i18n.js "if (s.includes(' · ')) { let hit = false;" "if (false) { let hit = false;"
# RS356 逐段換時名字段也拿去換(換不到時變成空的;r41_i18n_p3_panels)
k r40-i18n.js "return w == null ? p : w; }); if (hit)" "return w == null ? '' : w; }); if (hit)"
# RS357 外掛面板的「預設 N」沒有句型(r41_i18n_p3_panels)
k r40-i18n.js "['預設 {n}', ['Default {n}'" "['預設了 {n}', ['Default {n}'"
# RS358 逐段換時第一段(名字)也拿去換(席叫「本機」在英文下變 This computer;9ad07 12-17;r41_i18n_p3_panels)
k r40-i18n.js "const w = j > 0 && /[㐀-鿿]/.test(p) ? one(p, i) : null;" "const w = j > -1 && /[㐀-鿿]/.test(p) ? one(p, i) : null;"
# RS359 Ez2 框標了 data-lg-r40,askLang 還是不照 <html lang>(鈕字照瀏覽器語言;r41_dq_asklang_r40)
w "(typeof r40i18n === 'object' || h.hasAttribute('data-lg-r40'))" "(typeof r40i18n === 'object')"
# RS360 Ez2 框不標 data-lg-r40(r42_ez_frame_lang)
k r40-ez.js "h.setAttribute('data-lg-r40', ''); lgTake();" "lgTake();"
# RS361 外框換語言時 Ez2 框不跟著換(r42_ez_frame_lang)
k r40-ez.js "new MutationObserver(lgTake).observe(" "new MutationObserver(() => {}).observe("
# RS362 外框是自訂語系(x:名字)時 Ez2 框照抄進 lang(r42_ez_frame_lang)
k r40-ez.js "? c : 'zh-TW');" "? c : c);"
# RS363 AI 登入面板的列不看 label_kind(預設名「主帳號」英文下照中文;r42_acct_label_kind)
k r40-acct.js "if (a.label_kind !== 'default') return a.label;" "return a.label;"
# RS364 重綁的確認字也換成這一語(本人驗證要照原名對;r42_acct_label_kind)
k r40-acct.js "const rl = a.method !== 'api_key' && RL[pv] ? { pv, id: a.id, label: a.label ||" "const rl = a.method !== 'api_key' && RL[pv] ? { pv, id: a.id, label: shownLabel(a) ||"
# RS365 ws.js 的帳號名不看 label_kind(r42_ws_acct_label_kind)
w "const acctLabel = (a) => (a && a.label_kind === 'default' ? ACCT_MAIN[askLang()] || a.label : a && a.label);" "const acctLabel = (a) => (a && a.label);"
# RS366 接力卡標題照 label 原字(預設名不換;r42_ws_acct_label_kind)
w '${esc(acctLabel(nextAcct) || nextDisp)}</div>' '${esc(nextAcct.label || nextDisp)}</div>'
# RS374 AI 狀態「等你決定 …」沒有句型(左欄、下方格子英文下照中文;r42_i18n_states)
k r40-i18n.js "['等你決定 {x}', ['Waiting for you {x}'" "['等你決定了 {x}', ['Waiting for you {x}'"
# RS375 答題後「已回答」不在表裡(r42_i18n_states)
k r40-i18n.js "    '已回答': ['Answered'," "    '已回答了': ['Answered',"
# RS376 Ez2 框換了語言不叫 ws.js 重畫(開著的整頁要重開才換字;r42_ez_frame_lang)
k r40-ez.js "if (h.lang !== c) { h.lang = c; if (typeof window.__wsRender === 'function') window.__wsRender(); } };" "if (h.lang !== c) { h.lang = c; } };"
# RS383 外掛名與說明一律挑中文(en / ja 下是中文;r42_plug_pick_lang)
k r40-plug.js "const t = s(M[lg]) || s(I[key]) || s(M['zh-TW'])" "const t = s(M['zh-TW']) || s(I[key]) || s(M[lg])"
# RS384 只有英文的說明在英文下也換成中文(r42_plug_pick_lang)
k r40-plug.js "key === 'summary' && lg === 'zh-TW' && SUM_ZH[t]" "key === 'summary' && SUM_ZH[t]"
# RS385 換語言時外掛面板不重畫(名字留在舊的語言;r42_plug_repaint_on_lang)
k r40-plug.js "observe(document.documentElement, { attributes: true, attributeFilter: ['lang'] });" "observe(document.documentElement, { attributes: true, attributeFilter: ['dir'] });"
# RS386 版號提示「目前版本 …」沒有句型(r42_i18n_brand_tip_words)
k r40-i18n.js "['目前版本 {x}', ['Current version {x}'" "['目前版本了 {x}', ['Current version {x}'"
# RS387 「帶來…」不先換就串上說明(en / ja 下那一段是中文;r42_plug_brings_said_in_lang)
k r40-plug.js "window.r40i18n.t(BRINGS[nm].say) : BRINGS[nm].say)" "BRINGS[nm].say : BRINGS[nm].say)"
# RS388 從專案開好的席不記進這位的專案歷史(不重新整理再選同一個專案帶不回;r42_pj_reselect_brings_new_seat)
k r40-data.js "if (c && a.pj && Array.isArray(a.h)) {" "if (false) {"
# RS389 同一席再開一次專案歷史記兩筆(r42_pj_record_once)
k r40-data.js "a.h = [[a.pj, at, c]].concat(a.h.filter((h) => !(h[0] === a.pj && h[2] === c)));" "a.h = [[a.pj, at, c]].concat(a.h);"
# RS390 記了專案歷史但不讓 AI 頁重算(專案頁取消再勾同一個,AI 頁還是同一組就不帶回;實走 pjB 抓到;r42_pj_reselect_brings_new_seat)
k r40-data.js "            S.pjKey = null; // shell 的 pjAuto" "            void 0; // shell 的 pjAuto"
# RS391 aibd 沒有的「主機設定」不畫灰(按得下去，不送也不說;r42_perm_hostadm_grey)
k r40-perm.js "|| !known || !N || (live && (NOSW" "|| !N || (live && (NOSW"
# RS392 正在一輪裡也不畫灰開關(按了 aibd 才回 409 seat_busy;r42_perm_busy_grey)
k r40-perm.js "|| !!ST.sw || !!ST.turn[sid]))" "|| !!ST.sw))"
# RS393 正在一輪裡還是送出換權限(r42_perm_busy_grey)
k r40-perm.js "|| !canSw() || ST.turn[sid]) return;" "|| !canSw()) return;"
# RS394 打開權限頁不讀這一位是不是正在一輪裡(r42_perm_busy_grey)
k r40-perm.js "const jobs = [readTurn(sid)];" "const jobs = [];"
# RS395 會降到討論研究的那幾項不先講(r42_perm_safe_said_work)
k r40-perm.js '${safeSay}</section>' '</section>'
# RS396 重開期間又送一次(409 seat_restarting)只寫代號(r42_perm_restarting_said)
k r40-perm.js "seat_restarting: 'AIB 正在重新啟動這一位" "x_restarting: 'AIB 正在重新啟動這一位"
# RS397 貼卡加入在跳指紋前被拒(forbidden + reason)還是只寫「這張卡片沒有權限」(ez_add_forbidden_busy_says_reason)
w "  const ezWhy = (e) => ezForbid(e) || ezErr(ezCodeOf(e));" "  const ezWhy = (e) => ezErr(ezCodeOf(e));"
# RS398 另一個指紋窗還開著(pair_touch_busy)不講要先關掉那個(ez_add_forbidden_busy_says_reason)
w "if (r === 'pair_touch_busy') return ezW('forbidBusy');" "if (r === 'pair_touch_busyX') return ezW('forbidBusy');"
# RS399 叫不出本人驗證的別名(owner_check_none 等)不照原因說(ez_add_forbidden_owner_off_says_reason)
w "if (a === 'owner_check_unavailable') return ezW('forbidOwnerOff');" "if (r === 'owner_check_unavailable') return ezW('forbidOwnerOff');"
# RS400 另一個方向:沒 reason 的 forbidden 也改寫(應照舊「這張卡片沒有權限」;ez_add_forbidden_no_reason_unchanged)
w "return c === 'forbidden' && typeof r === 'string' && r ? r : ''; };" "return c === 'forbidden' ? String(r || 'x') : ''; };"
# RS401 不止一項會降時還寫成「關掉 A、B、C 會降」(讀成三項都要關;afb95 附錄 5 N1;r42_perm_safe_said_work)
k r40-perm.js "toSafe.length > 1 ? tr('關掉「{x}」其中任何一項" "toSafe.length > 99 ? tr('關掉「{x}」其中任何一項"
# RS402 剛取消過指紋窗(pair_touch_cooling)寫成「先關掉另一個驗證視窗」(afb95 附錄 7 N1;ez_add_forbidden_cooling_says_wait)
w "if (r === 'pair_touch_cooling') return ezW('forbidCool');" "if (r === 'pair_touch_coolingX') return ezW('forbidCool');"
# RS403 網站清單量測沒守門就開瀏覽器(本人那台也會開;r43_browser_tests_only_on_test_machine)
kp test/meters-measure.test.cjs "if (process.env.AIB_TEST_MACHINE !== '1' && process.env.CI" "if (false && process.env.AIB_TEST_MACHINE !== '1' && process.env.CI"
# RS404 品牌圖量測沒守門就開瀏覽器(r43_browser_tests_only_on_test_machine)
kp test/logo-measure.test.cjs "if (process.env.AIB_TEST_MACHINE !== '1' && process.env.CI" "if (false && process.env.AIB_TEST_MACHINE !== '1' && process.env.CI"
# RS405 貼卡冷卻秒數跟 aibd TOUCH_COOL 對不上(afb95 附錄 9 N1;r43_cooling_words_follow_touch_cool)
w "等一下(約 30 秒)再按一次" "等一下(約 20 秒)再按一次"
# RS406 閒著時打開權限頁,之後開始做事不會變灰(只在打開時就忙才讀;aeb5c VERIFY-r42-86911aa61f L1;r43_perm_goes_grey_when_turn_starts)
k r40-perm.js "if (!(cur && full(cur.code))) return;" "if (!(cur && full(cur.code)) || !ST.turn[full(cur.code)]) return;"
# RS407 這一輪做完不重畫,開關一直灰(r43_perm_comes_back_when_turn_ends)
k r40-perm.js "readTurn(sid).then(() => { paint(); turnTick(); });" "readTurn(sid).then(() => { if (ST.turn[sid]) paint(); turnTick(); });"
# RS408 權限頁關了還一直讀 usage(r43_perm_stops_reading_when_closed)
k r40-perm.js "if (!sid || !box || !box.querySelector('[data-r40perm]')) return; readTurn" "if (!sid || !box) return; readTurn"
# RS409 正在做事的灰又淡到看不出(只剩開關圖半透明;afb95 REVIEW-r43-permlive N2;r42_perm_busy_grey)
k r40-perm.js "const dim = live && !!ST.turn[sid];" "const dim = false && !!ST.turn[sid];"
# RS410 另一個方向:閒著也整列轉灰(r40_perm_switch_live)
k r40-perm.js "const dim = live && !!ST.turn[sid];" "const dim = live;"
# RS414 勾了自動也不放(r44_slot_auto_first_match)
k r40-aislots.js "if (s && s.auto && match(s, t)) return k;" "if (false) return k;"
# RS415 不是照順序第一個對到的格(r44_slot_auto_first_match)
k r40-aislots.js "for (const k of P.order) { const s = slot(k); if (s && s.auto" "for (const k of P.order.slice().reverse()) { const s = slot(k); if (s && s.auto"
# RS416 沒勾自動也照放(r44_slot_auto_first_match)
k r40-aislots.js "s.auto && match(s, t)" "match(s, t)"
# RS417 拖出來的('-')又被自動放回(r44_slot_manual_wins)
k r40-aislots.js "if (h === OUT) return null;" "if (false) return null;"
# RS418 讀進來把描述丟了(r44_slot_desc_kept)
k r40-aislots.js "desc, auto: s.auto === true });" "desc: '', auto: s.auto === true });"
# RS419 讀進來把手動拖出('-')丟了(r44_slot_desc_kept)
k r40-aislots.js "(seen.has(id) || id === OUT)" "seen.has(id)"
# RS420 滑過格子看不到描述(r44_slot_hover_says_desc)
k r40-aislots.js "[s.name, s.desc || '', T(" "[s.name, '', T("
# RS421 舊 aibd 不收新欄位就整個沒存(r44_slot_old_aibd_saves_rest)
k r40-aislots.js "if (e.status === 400 && ext && EXT !== true)" "if (false)"
# RS422 兩個字的詞不算(r44_slot_words_match)
k r40-aislots.js ".filter((w) => chars(w).length >= 2);" ".filter((w) => chars(w).length >= 9);"
# RS426 格名整串被包含不算(標點拆開後剩一個字的會漏;r44_slot_whole_name_match)
k r40-aislots.js "if (chars(whole).length >= 2 && t.includes(whole)) return true;" "if (false) return true;"
# RS427 編輯格子的舊字又只有中文(r44_slot_dialog_four_languages)
k r40-i18n.js "'刪掉這格': [" "'刪掉這格X': ["
# RS428 帶名字的那幾句(編輯格子「…」等)沒有四語(r44_slot_dialog_four_languages)
k r40-i18n.js "['編輯格子「{x}」', [" "['編輯格子「{x}」X', ["
# RS429 影子頭像下又寫「出門中」,看不出它在做什麼(r44_slot_shadow_says_state)
k r40-aislots.js "lbl = (w && w.q ? w.t.split(' · ')[0] : w && w.t) || NAME[sh.st] || (sh.alert ? NAME.you : '出門中');" "lbl = sh.alert ? NAME.you : '出門中';"
# RS430 點的顏色不跟狀態格(r44_slot_shadow_says_state)
k r40-aislots.js "sm.className = 'rmstx k-' + ((w && w.r) || (ST.includes(sh.st) ? sh.st : 'idle'));" "sm.className = 'rmstx';"
# RS431 影子沒帶它現在的狀態(r44_slot_shadow_state_from_model)
k r40-aislots.js "alert: s.out === 'you', st: s.out });" "alert: s.out === 'you' });"
# RS432 左欄又去翻格子的 DOM(同一席兩格時抓第一格、在家寫格名;r44_left_reads_seat_state)
k shell.js "const w=CW?.f.contentWindow?.__seatState?.[o.code];return w?[w.q?'warn':w.r,w.t]:" "const w=CW?.f.contentDocument?.querySelector('.rmb')&&null;return w?[w.r,w.t]:"
# RS433 左欄又跟著每秒的鎖定倒數重算(r44_left_reads_seat_state)
k shell.js "location.origin);lkMenu();if(!act" "location.origin);sdTick();lkMenu();if(!act"
# RS435 在家(3 秒內還沒出門)的席寫成它做事的狀態,跟格子不一致(r44_seat_state_one_source)
k r40-aislots.js "return slot(h).stay ? s.raw : 'idle'; }," "return s.raw; },"
# RS436 沒變也每次通知外框(r44_seat_state_published_on_change)
k r40-aislots.js "if (ch) try { parent.postMessage('aib-rooms'" "if (true) try { parent.postMessage('aib-rooms'"
# RS437 影子頭像下的字不讀同一份(r44_slot_shadow_says_state)
k r40-aislots.js "const w = SS[sh.seat], lbl = (w && w.q ? w.t.split(' · ')[0] : w && w.t) ||" "const w = null, lbl ="
# RS438 讀不到卡住資料一次就不再讀(換版時 aibd 重開,之後每個頭像一直掛灰「?」;r44_stuck_unreadable_retries)
k widgets/r40-badge.js "if (st !== 404 && st !== 403 && !document.hidden) {" "if (false) {"
# RS439 另一個方向:403 / 404(一直讀不到)也一直重試(r44_stuck_unreadable_retries)
k widgets/r40-badge.js "if (st !== 404 && st !== 403 && !document.hidden) {" "if (!document.hidden) {"
# RS440 光暈又被收合段切成直邊(r44_hostcard_glow_round)
k widgets/r40-widgets.css "padding:22px 20px;margin:-22px -16px;" "padding:14px 8px;margin:-14px -4px;"
# RS441 卡的底又是膠囊形,跟卡不同圓角(r44_hostcard_glow_round)
k widgets/r40-widgets.css "border-radius:10px;cursor:pointer;outline:none;transform-origin" "border-radius:999px;cursor:pointer;outline:none;transform-origin"
# RS442 滑過不放大(r44_hostcard_hover_grows_pushes)
k widgets/r40-widgets.css "{transform:translateY(-10px) scale(var(--hb-zoom,1.6))}" "{transform:translateY(-10px)}"
# RS443 放大的卡蓋住鄰卡,鄰卡不讓位(r44_hostcard_hover_grows_pushes)
k widgets/r40-widgets.css ".hb .hbh:hover ~ .hbh,.hb .hbh:focus-visible ~ .hbh{transform:translateX(var(--hbp))}" ".hb .hbh:hover ~ .hbh,.hb .hbh:focus-visible ~ .hbh{}"
# RS444 減少動態時照樣放大(r44_hostcard_reduced_motion_border_only)
k widgets/r40-widgets.css "{transform:none;transition:none}.hb .hbh:hover,.hb .hbh:focus-visible{box-shadow" "{}.hb .hbh:hover,.hb .hbh:focus-visible{box-shadow"
# RS445 系統讀不懂也亂畫圖示(r44_hostcard_os_and_caption)
k widgets/aib-host/aib-host.js "typeof h.os === 'string' && OS[h.os] ? h.os : ''" "typeof h.os === 'string' ? 'macos' : ''"
# RS446 提示框又停在原位,被放大的那顆蓋住(r44_hostcard_reduced_motion_border_only)
k widgets/r40-slots.js "const top = reduced() ? r.top : r.bottom - 10 - HB.look.zoom / 100 * (c.el.offsetHeight || r.height);" "const top = r.top;"
# RS447 收合段不用捲也切邊,放大的卡浮不出來(r44_hostcard_fold_not_clipped)
k widgets/r40-widgets.css ".hb:not(.closed) .hbfold[data-fit=true]{overflow:visible}" ".hb:not(.closed) .hbfold[data-fit=true]{}"
# RS448 提示框又寫取樣器的原字 macos(r44_hostcard_os_and_caption)
k widgets/aib-host/aib-host.js "os = osOf(h) ? ' · ' + OS[osOf(h)][0] :" "os = false ? '' :"
# RS449 系統標誌又不在坐墊正前方(r45 搬到外框 .hbos;r45_sofa_cell_layers 核 left:50%;r44_hostcard_os_icon_inline 只核 display:block,不核位置)
k widgets/r40-widgets.css "{display:block;position:absolute;left:50%;bottom:-4px;width:var(--hb-os,20px);" "{display:block;position:absolute;right:-3px;bottom:-4px;width:var(--hb-os,20px);"
# RS450 鄰卡讓位又只靠 :has()(不支援的瀏覽器不讓位;r44_hostcard_neighbors_class)
k widgets/r40-slots.js "if (x.classList.contains('hbl') !== l) x.classList.toggle('hbl', l);" ""
# RS451 hbl / hbr 沒有樣式(r44_hostcard_neighbors_no_has)
k widgets/r40-widgets.css ".hb .hbh.hbl{transform:translateX(calc(-1 * var(--hbp)))}" ".hb .hbh.hbl{}"
# RS452 取樣器沒回 os 也不退讀主機清單(Windows 主機沒有圖示;r44_hostcard_os_from_host_list)
k widgets/r40-slots.js "if (h && typeof h.name === 'string' && !h.os && m[h.name]) h.os = m[h.name];" "if (false) h.os = m[h.name];"
# RS453 另一個方向:主機清單的 os 蓋掉取樣器讀到的(r44_hostcard_os_from_host_list)
k widgets/r40-slots.js "if (h && typeof h.name === 'string' && !h.os && m[h.name]) h.os = m[h.name];" "if (h && typeof h.name === 'string' && m[h.name]) h.os = m[h.name];"
# RS454 每次取樣都去讀主機清單(r44_hostcard_os_from_host_list)
k widgets/r40-slots.js "if (HOS.p || (HOS.map && HOS.keys === k)) return" "if (HOS.p) return"
# RS455 自訂格右上「!」又被那一排切掉一半(r44_slot_bang_not_clipped)
k r40-extra.css ".rm .rms{padding-top:9px;padding-right:9px;margin-top:-7px;margin-right:-7px}" ".rm .rms{padding-top:2px;padding-right:2px;margin-top:0;margin-right:0}"
# RS456 另一個方向:多留了空間卻沒抵掉,整排往下 / 往左跑(r44_slot_bang_not_clipped)
k r40-extra.css ".rm .rms{padding-top:9px;padding-right:9px;margin-top:-7px;margin-right:-7px}" ".rm .rms{padding-top:9px;padding-right:9px;margin-top:0;margin-right:0}"
# RS411 換版後舊框只重連不跳新畫面(Andy 12-17 18:0x;r44_old_frame_goes_shell_on_swap)
w "      if (typeof r40Go === 'function' && await r40Go({ user_page: !!S.userPage })) return;" "      if (false) return;"
# RS412 另一個方向:換版時連 ?home=1 / 用戶資料夾頁也被拉走(r44_old_frame_stays_when_asked)
w "r40Go({ user_page: !!S.userPage })" "r40Go({})"
# RS413 用戶資料夾頁的配對沒記下來,換版時被拉到新畫面(r44_old_frame_stays_when_asked)
w "        S.userPage = !!st.user_page;" "        S.userPage = false;"
# RS423 有 local_label 也不寫(r44_ver_label_shown)
k r40-data.js "return L && ver ? L + ' · ' + ver : ver; }," "return ver; },"
# RS424 另一個方向:沒有 local_label 也硬塞字(r44_ver_label_absent_unchanged)
k r40-data.js "return L && ver ? L + ' · ' + ver : ver; }," "return (L || 'r?') + ' · ' + ver; },"
# RS425 有新版的提示框又只寫版本(r44_ver_label_both_paths)
k r40-upd.js "VN.cur = window.r40data && typeof window.r40data.verWith === 'function' ? window.r40data.verWith(n.current) : n.current;" "VN.cur = n.current;"
# RS457 淺色主題膠囊底又沿用深色那份(r44_light_accent_contrast)
k r40-extra.css ":root[data-theme=light]{--gold-cap:#fbf3dc;" ":root[data-theme=light]{--x-cap:#fbf3dc;"
# RS458 淺色藍膠囊上的字太淡(對比不到 4.5;r44_light_accent_contrast)
k r40-extra.css ";--gold-soft:#17497f;" ";--gold-soft:#9ac1e8;"
# RS459 選中分頁的數字圓章淺色下深底深字(r44_light_accent_contrast)
k r40-extra.css ":root[data-theme=light] .head .tab[aria-selected=true] i{color:var(--gold-cap)}" ""
# RS460 佈景又沒有「字的大小」(r46 起是真的;r40_look_body)
k r40-look.js '<h4>字的大小</h4>${fzRow(L)}${SOON}`;' '${SOON}`;'
# RS461 加小工具的面板又寫死深色底(淺色主題還是一塊黑;r44_widget_panel_follows_theme)
k widgets/r40-widgets.css "padding:10px 12px;background:var(--gold-cap,#14110a);" "padding:10px 12px;background:#14110a;"
# RS462 淺色下小膠囊沒換色(r44_widget_panel_follows_theme)
k r40-extra.css ":root[data-theme=light]{--cb-chip:var(--gold-hov);" ":root[data-theme=light]{--x-chip:var(--gold-hov);"
# RS463 換模型那一句又拿 outerHTML 比:觀察器自己觸發自己,整頁鎖死(r44_note_observer_settles;Andy 12-17 20:54)
k r40-model.js "if (p && p.__h === h) return;" "if (p && p.outerHTML === h) return;"
# RS464 換品牌那一句也是(r44_note_observer_settles)
k r40-brand.js "if (p && p.__h === h) return;" "if (p && p.outerHTML === h) return;"
# RS465 同一句又新增一筆,不移到最新(r45_hist_same_moves_to_newest)
w "old = i0 >= 0 ? CT.hist.splice(i0, 1)[0] : null;" "old = i0 >= 0 ? CT.hist[i0] : null;"
# RS466 頁面自己加次數,不照 aibd 回的(r45_hist_count_only_from_aibd)
w "count: h ? ctCount(h.count) : old ? old.count || 0 : 0," "count: h ? ctCount(h.count) : old ? (old.count || 0) + 1 : 0,"
# RS467 第 6 次 aibd 說加了也不提示(r45_auto_fav_hint_on_sixth)
w "if (h && h.auto_fav_added === true) ctAutoFav(t, ctCount(h.count));" "if (false) ctAutoFav(t, ctCount(h.count));"
# RS468 按「不要」沒拿掉自動加的那顆星(r45_auto_fav_no)
w "fv = (CT.favs || []).find((x) => x.auto && ctSame(x.text) === k);" "fv = null;"
# RS469 新欄位不讀(r45_hist_reads_new_fields_old_ok)
w "to: ctHistToOf(x.to), count: ctCount(x.count), auto: x.auto_fav === true }))" "to: '', count: 0, auto: false }))"
# RS470 只送過一次也寫 ×1(r45_hist_row_count)
w '${x.count > 1 ? `<b class="cthn"' '${x.count > 0 ? `<b class="cthn"'
# RS471 依次數不排(r45_fav_count_sort)
w "(CT.favByCount ? (b.count || 0) - (a.count || 0) : 0)" "(CT.favByCount ? 0 : 0)"
# RS472 共同對話也拿單席的次數(r45_hist_res_from_seat_input)
w "kind === 'seat' ? CT.sentHist : null); CT.sentHist = null;" "CT.sentHist); CT.sentHist = null;"
# RS473 新字少一語(r45_sent_count_four_languages)
k r40-i18n.js "['用過 {n} 次', ['Used {n} times'," "['用過 {n} 次X', ['Used {n} times',"
# RS481 送出前沒清上一次的次數,快捷指令留下的會被下一句拿去用(r45_hist_res_from_seat_input;afb95 L1)
w "CT.sentHist = null; // afb95 L1" "CT.sentHist = CT.sentHist; // afb95 L1"
# RS482 「不要」又成了全頁字對照,核准的拒絕鈕變 Undo(r45_sent_count_four_languages;afb95 M1)
k r40-i18n.js "'不要加': ['Remove'," "'不要': ['Undo',"
# RS474 深 / 淺 × 金 / 藍 / 綠 也被算色蓋掉(現有的值會變;r45_look_builtin_unchanged)
k r40-look.js "if (!builtinG || !builtinA) Object.assign(vars, derive(ab[2], g));" "Object.assign(vars, derive(ab[2], g));"
# RS475 9ad07 函式沒涵蓋的變數沒算(卡片、泡泡、綠紅、玻璃、席名色;r45_look_contrast_all)
k r40-look.js "for (const k of ['bg', 'panel', 'panel2', 'line', 'text', 'dim']) vars[k] = g[k]; Object.assign(vars, extras(g));" "for (const k of ['bg', 'panel', 'panel2', 'line', 'text', 'dim']) vars[k] = g[k];"
# RS476 席名色、綠、紅不照底色調亮暗(r45_look_contrast_all)
k r40-look.js "const keep = (c, bgs, min, light) => { if (bgs.every((b) => cr(c, b) >= min)) return c;" "const keep = (c, bgs, min, light) => { if (true) return c;"
# RS477 讀回來的色碼不只收 #rrggbb(r45_look_store_sanitized)
k r40-look.js $'const OKC = (v) => typeof v === \'string\' && /^#[0-9a-f]{6}$/i.test(v);' $'const OKC = (v) => typeof v === \'string\' && v.length > 0;'
# RS478 自訂名稱不跳脫(r45_look_store_sanitized)
k r40-look.js ': `<span data-no-t>${esc(b[1])}</span>`);' ': `<span data-no-t>${b[1]}</span>`);'
# RS479 內建的也能改色 / 刪掉(r45_look_edit_rules)
k r40-look.js $'+ (bi ? `<p class="dim">' $'+ (false ? `<p class="dim">'
# RS480 奶油 / 自訂底色時,外框頂列照舊寫死深 / 白(r45_look_hardcoded_follow)
k r40-extra.css ":root[data-ground] .head.head{background:linear-gradient(var(--hd1),var(--hd2))}" ""
# RS489 主機膠囊自己又寫一份高(兩顆走樣;r45_hostcap_one_rule)
k widgets/r40-widgets.css ".send>.hb{position:absolute;top:-17px;" ".send>.hb{position:absolute;height:48px;top:-17px;"
# RS490 主機卡沒站到膠囊底,頭頂不露(r45_hostcap_head_above)
k widgets/r40-widgets.css ".send>.hb>.hbz{align-self:flex-end;align-items:flex-end;margin-bottom:-24px}" ".send>.hb>.hbz{align-self:flex-end;align-items:flex-end;margin-bottom:-12px}"
# RS491 產生器沒把 .gs 的邊、圈、底拿掉(r45_hostcap_one_rule)
kp tools/r40-chat.mjs "color:var(--gold-pale)}', 'C49');" "color:var(--gold-pale);height:32px}', 'C49');"
# RS492 主機的箭頭又自己一套(r45_hostcap_one_rule)
k widgets/r40-widgets.css ".cbarw,.hb .hbarw{flex:none;" ".cbarw{flex:none;"
# RS493 設定面板蓋到露出來的頭(r45_hostcap_arrow_pops;r45 定稿小窗拿掉、改設定面板)
k widgets/r40-widgets.css ".send>.hbset{position:absolute;bottom:calc(100% + 38px);" ".send>.hbset{position:absolute;bottom:calc(100% + 8px);"
# RS494 名稱留著零寬 / 雙向控制字(r45_look_afb95_l1_l2;afb95 L1)
k r40-look.js "\\u007f\\u061C\\u200B-\\u200F\\u202A-\\u202E\\u2066-\\u2069\\uFEFF]/g" "\\u007f]/g"
# RS495 預覽中關掉面板,預覽的顏色留在畫面上(r45_look_afb95_l1_l2;afb95 L2)
k r40-look.js "if (lbIs(p)) return; ED = null; apply(read()); };" "if (lbIs(p)) return; };"
# RS496 滑過放大預設退回 1.5(r44 是 1.6;r45_sofa_look_vars)
k widgets/r40-slots.js "const HB_LOOK = { size: 100, zoom: 160," "const HB_LOOK = { size: 100, zoom: 150,"
# RS497 沙發顏色沒過 #rrggbb 就放進 CSS 變數(r45_sofa_look_vars)
k widgets/r40-slots.js "'--sofa-tint': hbOkc(L.color) ? L.color.toLowerCase() : ''" "'--sofa-tint': L.color ? String(L.color) : ''"
# RS498 橫式後仰跟直立一樣斜(r45_sofa_look_vars)
k widgets/r40-slots.js "* L.deg * (style === 'h' ? 0.7 : 1);" "* L.deg;"
# RS499 主機卡大小不跟著 --hb-k(r45_hostcap_head_above)
k widgets/aib-host/aib-host.css "svg.rkv{width:calc(24px * var(--hb-k,1));height:calc(40px * var(--hb-k,1));" "svg.rkv{width:24px;height:40px;"
# RS500 卡與卡的間距寫死(r45_sofa_cell_layers)
k widgets/r40-widgets.css ".hb .hbz{display:flex;align-items:center;gap:calc(var(--hb-gap,12px) - 6px);" ".hb .hbz{display:flex;align-items:center;gap:6px;"
# RS501 坐墊厚度寫死(r45_sofa_cell_layers)
k widgets/r40-widgets.css "height:calc(6px + var(--hb-thick,2) * 3px);" "height:12px;"
# RS502 沙發開關沒接到 class(r45_sofa_vars_only_on_change)
k widgets/r40-slots.js "HB.root.classList.toggle('sofa', !!HB.look.sofa);" "HB.root.classList.toggle('sofa', true);"
# RS503 坐墊擋住點擊(r45_sofa_cell_layers)
k widgets/r40-widgets.css "transition:transform var(--hb-ms,180ms) cubic-bezier(.3,1.5,.6,1);pointer-events:none;z-index:1}" "transition:transform .18s cubic-bezier(.3,1.5,.6,1);z-index:1}"
# RS504 連不上還斜躺著(r45_sofa_cell_layers)
k widgets/r40-widgets.css ".hb .hbh.off>:not(.hbcu):not(.hbos){transform:none} /* 連不上:坐直 */" "/* 連不上:坐直 */"
# RS505 Linux 標誌不是黃底(r44_hostcard_os_icon_inline)
k widgets/r40-widgets.css ".hb .hbh[data-os=linux]>.hbos{--os-bg:#ffc928;" ".hb .hbh[data-os=linux]>.hbos{--os-bg:#fff;"
# RS506 平板的空間條被坐墊蓋住(r45_sofa_tablet)
k widgets/aib-host/aib-host.js "crv(14, 50, 140, 26, 5); if (F.dk && M.disk != null) bar(14, 82, 140, 7," "crv(14, 50, 140, 26, 5); if (F.dk && M.disk != null) bar(14, 92, 140, 7,"
# RS507 連不上用半透明(會透出沙發線;r45_sofa_offline)
k widgets/aib-host/aib-host.css ".hbh.off .hbx>svg{filter:grayscale(1) brightness(.78)}" ".hbh.off .hbx>svg{filter:grayscale(1) brightness(.78);opacity:.5}"
# RS508 淺色底的沙發顏色沒了(r45_sofa_theme_colors)
k widgets/r40-widgets.css ":root[data-theme=light] .hb{--sofa-b0:" ":root[data-theme=lite] .hb{--sofa-b0:"
# RS510 主機列樣子的範圍沒擋(滑過放大 321、滑出 801 照收;r45_sofafx_look_fix)
k widgets/r40-slots.js "if (Number.isInteger(v) && v >= R[0] && v <= R[1]) L[k] = v;" "if (Number.isInteger(v)) L[k] = v;"
# RS511 滑出速度沒接到 CSS 變數(r45_sofa_look_vars)
k widgets/r40-slots.js "'--hb-ms': L.ms + 'ms'," "'--hb-ms': '180ms',"
# RS512 標誌標準直徑還是 20(Andy 22:34「再小一點點」= 17;r45_sofa_look_vars)
k widgets/r40-slots.js "(L.os === 1 ? 14 : 17)" "(L.os === 1 ? 14 : 20)"
# RS513 CPU 沒讀到畫成 0%(r45_sofafx_model)
k widgets/aib-host/aib-host.js "M.cpu = c == null ? null : Math.round(c);" "M.cpu = Math.round(c || 0);"
# RS514 曲線又先填 13 個假的點(r45_sofafx_no_fake)
k widgets/aib-host/aib-host.js "const L = HIST.get(h.name) || []; L.push(c);" "const L = HIST.get(h.name) || []; if (!L.length) for (let i = 0; i < 13; i++) L.push(c); L.push(c);"
# RS515 超過 3 輪沒更新不變淡(r45_sofafx_model)
k widgets/aib-host/aib-host.js "M.stale = ag != null && cd != null && cd > 0 && ag > 3 * cd;" "M.stale = false;"
# RS516 提醒沒蓋過「幾秒前」(r45_sofafx_screen_real)
k widgets/aib-host/aib-host.js "if (M.alert) T(156, 20, 8.5, '⚠ ' + w4(M.alert), 'hot', 'end'); else if" "if (false) T(156, 20, 8.5, '⚠ ' + w4(M.alert), 'hot', 'end'); else if"
# RS517 平板第三層的寬度門檻錯(r45_sofafx_tiers)
k widgets/aib-host/aib-host.js "(hz ? (px < 80 ? 1 : px < 150 ? 2 : 3)" "(hz ? (px < 80 ? 1 : px < 250 ? 2 : 3)"
# RS518 光效只開呼吸也在轉光環(r45_sofafx_badge_glow)
k widgets/aib-host/aib-host.js "fx === 2 ? Math.round(A.ang) : null" "fx ? Math.round(A.ang) : null"
# RS519 標誌光效又回到每格都送(實走多約 8 個百分點,照規格降 10 fps;r45_sofafx_badge_glow)
k widgets/aib-host/aib-host.js "if (fx && A.bt >= 0.095) {" "if (fx) {"
# RS520 連不上的標誌還在發光(r45_sofafx_badge_glow)
k widgets/aib-host/aib-host.js "const fx = A.os && !DIM[A.st] && ctx.badge ?" "const fx = A.os && ctx.badge ?"
# RS521 減少動態還開 rAF(r45_sofafx_badge_glow)
k widgets/aib-host/aib-host.js "const off2 = still ? () => {} : ctx.raf((dt0) => {" "const off2 = ctx.raf((dt0) => {"
# RS522 光效「呼吸」沒藏光環(r45_sofafx_badge_glow)
k widgets/r40-widgets.css ".hb.fx0 .hbos>.rg,.hb.fx1 .hbos>.rg," ".hb.fx0 .hbos>.rg,"
# RS523 光環不照角度轉(r45_sofafx_badge_glow)
k widgets/r40-widgets.css "#000 calc(100% - 1.4px));will-change:transform}" "#000 calc(100% - 1.4px))}"
# RS524 減少動態還換放大那張螢幕(r45_sofafx_layers_lamp)
k widgets/aib-host/aib-host.css "@media (prefers-reduced-motion:reduce){.hbx .hs1{display:none}" "@media (prefers-reduced-motion:reduce){.hbx .hs1{}"
# RS525 關掉「會閃」狀態燈照閃(r45_sofafx_layers_lamp)
k widgets/aib-host/aib-host.js "A.st === 'busy' && lk.busy !== false ?" "A.st === 'busy' ?"
# RS526 螢幕顯示關掉記憶體還畫(r45_sofafx_screen_real)
k widgets/aib-host/aib-host.js "if (F.m) rows.push(['mem'," "rows.push(['mem',"
# RS527 滑過放大的過場寫死 .18s(r44_hostcard_hover_grows_pushes)
k widgets/r40-widgets.css "transform-origin:50% 100%;transition:transform var(--hb-ms,180ms) ease-out;--hbp:10px}" "transform-origin:50% 100%;transition:transform .18s ease-out;--hbp:10px}"
# RS528 Windows 標誌的光不是藍色(r45_sofafx_brand_colors)
k widgets/r40-widgets.css ".hb .hbh[data-os=windows]>.hbos{--os-g1:#3d9bff;" ".hb .hbh[data-os=windows]>.hbos{--os-g1:#888888;"
# RS529 標誌呼吸變不到 0.01 也送(r45_sofafx_badge_glow)
k widgets/aib-host/aib-host.js "ctx.badge(g !== A.og ? (A.og = g) : null," "ctx.badge(A.og = g,"
# RS530 螢幕上的類名又用通用名(會撞到頁面的 .sv;r45_sofafx_screen_real)
k widgets/aib-host/aib-host.js "class: 'hqv ' + (HQV[cls] || 'hqv0')," "class: 'sv ' + cls,"
# RS531 設定面板拉桿拖的時候每一步都存(r45_panel_drag_saves_once)
k widgets/r40-slots.js "HB.lookSet({ [d.r]: Number(t.value) }, 'live');" "HB.lookSet({ [d.r]: Number(t.value) }, true);"
# RS532 放手後大小 / 放大沒重掛(放大三層不會重算;r45_panel_drag_saves_once)
k widgets/r40-slots.js "if (d.r && HB_PLUG_KEYS.includes(d.r)) HB.restyle(); HB.lookSave([d.r || 'color']);" "HB.lookSave([d.r || 'color']);"
# RS533 固定 / 收合改了沒存(r45_panel_hosts_reuse_fix_order)
k widgets/r40-slots.js "HB.P.fix = f; if (!on) HB.P.open = true; HB.save();" "HB.P.fix = f; if (!on) HB.P.open = true;"
# RS534 往前 / 往後沒寫回 order(r45_panel_hosts_reuse_fix_order)
k widgets/r40-slots.js "[o[i], o[j]] = [o[j], o[i]]; HB.P.order = o;" "[o[i], o[j]] = [o[j], o[i]];"
# RS535 加主機不是第一顆(r45_panel_tabs_first_add)
k widgets/r40-slots.js "p.replaceChildren(head, add, tabs, body, ft);" "p.replaceChildren(head, tabs, body, add, ft);"
# RS536 分頁左右鍵不換(r45_panel_show_keys_no_ls)
k widgets/r40-slots.js "(i + (e.key === 'ArrowRight' ? 1 : 2)) % 3" "(i + (e.key === 'ArrowRight' ? 0 : 2)) % 3"
# RS537 外觀存進瀏覽器(規格只走 prefs_set;r45_panel_show_keys_no_ls)
k widgets/r40-slots.js ' const v = lookOut(HB.look);' " try { localStorage.setItem('aib.r40.hostlook', JSON.stringify(HB.look)); } catch (e) { /* 存不了 */ } const v = lookOut(HB.look);"
# RS538 主機名用 innerHTML 放進面板(r45_panel_hosts_reuse_fix_order)
k widgets/r40-slots.js "mk('b', '', k)" "(() => { const b = mk('b', '', null); b.innerHTML = k; return b; })()"
# RS539 位置設定沒用(r45_panel_pos_label)
k widgets/r40-slots.js "const pos = HB.look.pos, rs =" "const pos = 'r', rs ="
# RS540 簡單樣式還出現坐墊厚度(r45_panel_drag_saves_once)
k widgets/r40-slots.js "if (L.sofa) { body.append(seg('thick'," "if (true) { body.append(seg('thick',"
# RS541 螢幕顯示的勾選框沒照勾的值(r45_panel_show_keys_no_ls)
k widgets/r40-slots.js "if (d.b) { HB.lookSet({ [d.b]: !!t.checked }, true); }" "if (d.b) { HB.lookSet({ [d.b]: true }, true); }"
# RS542 底下的字在連不上時寫 0%(r45_panel_label_bad)
k widgets/aib-host/aib-host.js "lk.txt === 'cpu' ? (DIM[st] ? w4(st) :" "lk.txt === 'cpu' ? (DIM[st] ? '0%' :"
# RS543 關掉「連不上的變灰…」還是變灰(r45_panel_label_bad)
k widgets/aib-host/aib-host.js "el.classList.toggle('off', !!DIM[st] && lk.bad !== false);" "el.classList.toggle('off', !!DIM[st]);"
# RS544 恢復預設連直立 / 橫式也改(只該還原外觀;r45_panel_add_reset_css)
k widgets/r40-slots.js "if (d.hs === 'reset') { HB.look = hbLookFix(null);" "if (d.hs === 'reset') { HB.P.style = 'v'; HB.look = hbLookFix(null);"
# RS545 Esc 關不掉設定面板(r45_panel_show_keys_no_ls)
k widgets/r40-slots.js "if (!HB.sp.hidden) { HB.setOpen(false); HB.add.focus(); }" "if (false) { HB.setOpen(false); HB.add.focus(); }"
# RS546 面板的字少了日文 / 韓文(r45_panel_tabs_first_add)
k widgets/r40-slots.js "add: ['＋ 加一台主機', '＋ Add a host', '＋ ホストを追加', '＋ 호스트 추가']," "add: ['＋ 加一台主機', '＋ Add a host'],"
# RS547 設定面板底色寫死(r45_panel_add_reset_css)
k widgets/r40-widgets.css "display:flex;flex-direction:column;overflow:hidden;background:var(--panel);" "display:flex;flex-direction:column;overflow:hidden;background:#1a1712;"
# RS548 底下的字沒畫出來(r45_panel_pos_label)
k widgets/r40-widgets.css ".hb.tx .hbh[data-tx]::after{content:attr(data-tx);" ".hb.tx .hbh[data-tx]::after{content:\"\";"
# RS549 按了以後焦點沒放回(r45_panel_walk_fixes)
k widgets/r40-slots.js 'HB.lookSet({ [d.k]: v }, true); HB.setDraw(); back(); return; }' 'HB.lookSet({ [d.k]: v }, true); HB.setDraw(); return; }'
# RS550 面板高度沒照上面剩多少(r45_panel_walk_fixes)
k widgets/r40-slots.js 'lim = Math.max(HB.clipTop(hs) + 52,' 'lim = Math.max(0,'
# RS551 溫度狀態不認得也寫正常(r45_host_real_fields)
k widgets/aib-host/aib-host.js "return T.state === 'normal' ? w4('ok')" "return T.state !== 'throttled' ? w4('ok')"
# RS552 swap 不看 high(r45_host_real_fields)
k widgets/aib-host/aib-host.js "h.swap && h.swap.high === true ? 'swap'" "h.swap ? 'swap'"
# RS553 租約在做什麼寫成誰(r45_sofafx_model)
k widgets/aib-host/aib-host.js 'M.run = ls.what.slice(0, 60);' 'M.run = ls.owner.slice(0, 60);'
# RS554 外觀存到 hostbar 裡(r45_look_prefs_hostbar_look)
k widgets/r40-slots.js "{ type: 'prefs_set', name: 'hostbar_look', expected_revision: LF.rev, value }" "{ type: 'prefs_set', name: 'hostbar', expected_revision: LF.rev, value }"
# RS555 存失敗靜靜吞掉(r45_look_prefs_hostbar_look)
k widgets/r40-slots.js '(e) => { LF.err = true;' '(e) => { LF.err = false;'
# RS556 409 不重讀就再送(r45_look_prefs_hostbar_look)
k widgets/r40-slots.js 'LF.rev = (await lfGet()).revision; return lfPut(v);' 'return lfPut(v);'
# RS557 滑出速度存成 ms(r45_look_prefs_hostbar_look)
k widgets/r40-slots.js "o[k === 'ms' ? 'speed' : k] = L[k];" "o[k] = L[k];"
# RS558 顯示設定每次全送(不是只送改了的;r45_show_plugin_settings)
k widgets/r40-slots.js 'HB.psSave(K.filter((k) => k in PS_MAP));' 'HB.psSave(Object.keys(PS_MAP));'
# RS559 顯示設定存失敗靜靜吞掉(r45_show_plugin_settings)
k widgets/r40-slots.js '(e) => { PS.err = true;' '(e) => { PS.err = false;'
# RS560 顯示設定 409 不重讀就再送(r45_show_plugin_settings)
k widgets/r40-slots.js 'PS.rev = (await psGet()).revision; return psPut(patch);' 'return psPut(patch);'
# RS561 讀回來的列舉沒換成頁面的值(r45_show_plugin_settings)
k widgets/r40-slots.js 'o[k] = E ? E.indexOf(vals[s]) : vals[s];' 'o[k] = vals[s];'
# RS562 外掛的 ctx.settings 沒帶自己的 id(r45_ctx_settings_wired)
k widgets/r40-slots.js "{ type: 'plugin_settings_set', id: plug.id, expected_revision: j.revision, patch }" "{ type: 'plugin_settings_set', id: 'aib-host', expected_revision: j.revision, patch }"
# RS563 面板上緣沒停在「記憶體 / 空間」膠囊下面(r45_panel_walk_fixes)
k widgets/r40-slots.js 'gr && gr.height ? gr.bottom + 8 : 0' '0'
# RS564 面板標題 / 底下那行跟著捲(r45_panel_walk_fixes)
k widgets/r40-widgets.css '.hbset>h2,.hbset>.hsadd,.hbset>.hstabs,.hbset>.hsft{flex:none}' '.hbset>h2,.hbset>.hsadd,.hbset>.hstabs,.hbset>.hsft{flex:1}'
# RS565 F1 量之前沒寫左欄寬度(改 dist 的 shell.js:先紅 r40_regen_equals_dist,也紅 r45_f1_fold_reload_measure)
k shell.js $'const tk=$(\'.talk\');if(tk)tk.style.setProperty(\'--sw\',(SD.min?64:SD.w)+\'px\');const b=slot' $'const b=slot'
# RS566 淺色裡「共同對話」「數據與設定」還是黑底(r45_f4_light_no_black)
k r40-extra.css ':root[data-theme=light] .frh .pbt{border-color:var(--gold-line);background:var(--gold-cap);' ':root[data-theme=light] .frh .pbt{border-color:var(--gold-line);background:#17140d;'
# RS567 淺色裡上下拉把還是黑框(r45_f4_light_no_black)
k r40-extra.css ':root[data-theme=light] .frb .pull{border-color:var(--gold-line);' ':root[data-theme=light] .frb .pull{border-color:#000;'
# RS568 答的那一段沒寫誰答的(r45_qa_who_same_name)
k r40-qa.js '${((w) => whoHtml(w) + (w.m' '${((w) => (w.m'
# RS569 全席的名牌沒有代號,同名的兩位分不出來(r45_qa_who_same_name)
k r40-qa.js $'<b data-no-t>@${esc(sc || \'?\')}' $'<b data-no-t>${esc(sc || \'?\')}'
# RS570 改過名的寫成現在的名字(r45_qa_who_renamed)
k r40-qa.js 'name: then || now,' 'name: now || then,'
# RS571 沒有 by 的沒說這是現在的名字(r45_qa_who_no_by)
k r40-qa.js '{ sc, name: now, tip: tr(' '{ sc, name: now, tip: void tr('
# RS572 沒有 model 時拿別的字補上(r45_qa_who_no_model)
k r40-qa.js 'const mdl = (b, m) => { if (!m) return' 'const mdl = (b, m) => { if (!m) m = b; if (!m) return'
# RS573 點誰答的不會打開那一位(r45_qa_who_opens_seat)
k r40-qa.js 'g.go(sc); if (!g' 'void sc; if (!g'
# RS574 名字太長會把時間擠出去(r45_qa_who_long_name)
k r40-qa.css '.qawho{flex:0 1 auto;min-width:0;' '.qawho{flex:none;min-width:0;'
# RS575 到 n 秒也不收(r45_qa_autohide_at_n)
k r40-qa.js 'if (blocked()) return arm(); close(); }' 'if (blocked()) return arm(); }'
# RS576 游標在板上也收(r45_qa_autohide_hover_keeps)
k r40-qa.js 'if (ST.pin || ST.hover || ST.ahHold' 'if (ST.pin || ST.ahHold'
# RS577 釘住也在數(r45_qa_autohide_pinned_keeps)
k r40-qa.js 'if (!ST.open || ST.pin || !(ST.ah > 0)' 'if (!ST.open || !(ST.ah > 0)'
# RS578 設成不收(0)反而馬上收(r45_qa_autohide_zero_never)
k r40-qa.js '!(ST.ah > 0) || document.hidden) return;' '!(ST.ah >= 0) || document.hidden) return;'
# RS579 分頁在背景還在數(r45_qa_autohide_hidden_tab)
k r40-qa.js '|| document.hidden) return;' ') return;'
# RS580 搜尋框有字、焦點在那裡也收(r45_qa_autohide_search_undo_preview_keep)
k r40-qa.js 'return !!(q && q.value && document.activeElement === q);' 'return false;'
# RS581 自動收回存進別的名字的值(r45_qa_autohide_saved_own_name)
k r40-qa.js 'expected_revision: ST.ahRev, value: { sec: ST.ah }' 'expected_revision: ST.ahRev, value: { sec: ST.ah, pin: ST.pin }'
# RS582 自訂收 2 秒(r45_qa_autohide_custom_3_300)
k r40-qa.js 'v < 3 || v > 300' 'v < 1 || v > 300'
# RS583 收起時沒清計時器(r45_qa_autohide_one_timer_cleared)
k r40-qa.js 'ST.tick = null; clearTimeout(ST.aht); ST.aht = null;' 'ST.tick = null;'
# RS584 有 up_s 也不畫開機多久(r45_host_up_s_large_only)
k widgets/aib-host/aib-host.js 'if (up != null && up >= 0) M.up = Math.floor(up);' 'if (false) M.up = 0;'
# RS585 有人在用時開機多久還疊在左下角(r45_host_up_s_large_only)
k widgets/aib-host/aib-host.js 'if (!(F.who && M.who) && M.up != null) T(13, 107' 'if (M.up != null) T(13, 107'
# RS586 不滿一天也寫成天(r45_host_up_s_large_only)
k widgets/aib-host/aib-host.js 's >= 86400 ?' 's >= 3600 ?'
# RS587 直立最大那一層不寫開機多久(r45_host_up_s_large_only)
k widgets/aib-host/aib-host.js ': M.up != null ? [upTxt(M.up)' ': false ? [upTxt(M.up)'
# RS588 Windows 沒讀當成連得到,畫出數字(r45_host_win_not_read_screen)
k widgets/aib-host/aib-host.js $'h.state === \'not_read\' ? \'nr\' : h.state' 'h.state'
# RS589 讀取程式被換過沒用警告色(r45_host_win_not_read_screen)
k widgets/aib-host/aib-host.js $'M.code === \'win_hash_differs\' ? \'hot\'' $'M.code === \'win_hash_differs\' ? \'d\''
# RS590 不認得的碼沒寫「讀不到」(r45_host_win_not_read_tip)
k widgets/aib-host/aib-host.js $': w4(\'na\'); } const w = h && h.why;' $': \'\'; } const w = h && h.why;'
# RS591 滑過沒寫為什麼不讀(r45_host_win_not_read_tip)
k widgets/aib-host/aib-host.js '+ (winCode(h) ? `<div' '+ (false ? `<div'
# RS592 不認得的碼螢幕上寫成「還不讀」(r45_host_win_not_read_screen)
k widgets/aib-host/aib-host.js '&& !M.code ?' '&& false ?'
# RS593 現在在做那一行前面多一段「沒有讀這台:」(r45_host_win_not_read_tip)
k widgets/aib-host/aib-host.js ') return w; if (DIM[st])' ') void w; if (DIM[st])'
# RS594 對話那一框拿不到模型的名字,只寫代號(r45_qa_who_model_from_shell)
k r40-data.js '  api.modelOf = (b, m) =>' '  api.modelOf0 = (b, m) =>'
# RS595 同一輪有別席的信，還是寫成單純答完(r45_qa_mixed_not_plain)
k r40-qa.js '(p.mixed === true && p.a ?' '(false ?'
# RS596 怪的 by.code(帶 ); )進了 data-st,能多塞 CSS(afb95 L1;r45_qa_who_code_hex_only)
k r40-qa.js 'return /^[0-9a-f]{5}$/.test(c) ? c :' 'return c ||'
# RS597 當時的名字沒去掉控制字元與格式字元(afb95 N;r45_qa_who_name_plain)
k r40-qa.js 'const then = plain(by.name);' 'const then = String(by.name || 0) && by.name;'
# RS598 淺色重點字只對底、面板算，沒對選中 / 滑過的淺底算(9ad07 r45 P1;r45_p1_tx_contrast)
k r40-look.js $'B.concat([o.goldbg, o[\'gold-cap\'], o[\'gold-hov\']])' 'B'
# RS599 淺色「問答」標題又用回淺的重點色(9ad07 r45 P1;r45_p1_css)
k r40-qa.css ':root[data-theme=light] .qah b{color:var(--gold-tx,#8a6300)}' ':root[data-theme=light] .qah b{color:var(--gold,#8a6300)}'
# RS600 確認窗的主按鈕又變回系統藍(9ad07 r45 P2;r45_p2_sys_theme)
k r40-extra.css '.sys:not([aria-labelledby=st]) .s.g{background:var(--gold);border-color:var(--gold);color:var(--ink)}' '.sys:not([aria-labelledby=st]) .s.g{}'
# RS601 新增技能窗的輸入框又寫死白底(9ad07 r45 P2;r45_p2_no_white)
k r40-skill.js "const FST = 'background:var(--panel2);color:var(--text);" "const FST = 'background:#fff;color:#1b1c20;"
# RS602 重新啟動過的那條沒照 aibd 的路寫(9ad07 r45 P3;r45_p3_note_follows_route)
k r40-model.js "r && r.restart === true ? tr('已換好:{m} · 重新啟動過,對話接回來了', { m })" "r && r.restart === true ? tr('已換好:{m}', { m })"
# RS603 換好那一句又留 60 秒(9ad07 r45 P3;r45_p3_note_closes)
k r40-model.js 'until: Date.now() + OK_MS };' 'until: Date.now() + 60000 };'
# RS604 不是 claude 也寫「當場換」(aibd 只對 claude 當場換;r45_p3_live_claude_only)
k r40-model.js "return b === 'claude' && !!(R" "return !!(R"
# RS605 換好後沒排收掉那一句(r45_p3_static)
k r40-model.js 'reopen(a.code); arm();' 'reopen(a.code);'
# RS606 這一輪做完才換(at next_turn)寫成當場換好(r45_p3_note_follows_route)
k r40-model.js "r.live === true && r.at === 'next_turn'" "r.live === true && r.at === 'later'"
# RS607 確認窗沒照這一席說過的模型清單，就寫「當場換」(w-24;r45_p3_confirm_follows_seat)
k r40-model.js 'return L.some((x) => x && (x.value === m || x.resolvedModel === m)); }' 'return true; }'
# RS608 等清單的時候又選了別的版本，舊的那次蓋掉新的(r45_p3_live_from_seat_list)
k r40-model.js 'if (ask0 !== a0) return; a0.live = ok;' 'a0.live = ok;'
# RS609 讀不到這一席的清單也當成能當場換(r45_p3_skills_fetch_throws)
k r40-model.js 'resolvedModel === m)); } catch (e) { return false; }' 'resolvedModel === m)); } catch (e) { return true; }'
# RS610 沒見過的回應形狀(restart 不是 true)也猜成重新啟動過(afb95 L3;r45_p3_unknown_shape_plain)
k r40-model.js 'const doneText = (r, m) => (r && r.restart === true ?' 'const doneText = (r, m) => (r && r.restart ?'
# RS611 seat_skills 等太久時當成能當場換(9ad07;r45_p3_skills_never_answers)
k r40-model.js 'setTimeout(() => ok(null), LIVE_WAIT_MS)' 'setTimeout(() => ok({ models: [{ value: m }] }), LIVE_WAIT_MS)'
# RS612 seat_skills 回 403(換版延續來的配對)時改走 r40owner:會送重新配對、開指紋窗(afb95 M1;r45_p3_skills_pair_carried_quiet)
k r40-model.js 'return r && r.status === 200 ? r.json().catch(() => null) : null;' 'return r && r.status === 200 ? r.json().catch(() => null) : r && r.status === 403 ? window.r40owner.act(body.type, body) : null;'
# RS613 seat_skills 回 202(要本人驗證)時改走 r40owner:會開指紋窗(afb95 M1;r45_p3_skills_ticket_quiet)
k r40-model.js 'return r && r.status === 200 ? r.json().catch(() => null) : null;' 'return r && r.status === 200 ? r.json().catch(() => null) : r && r.status === 202 ? window.r40owner.act(body.type, body) : null;'
# RS650 淺色裡直立拉把還是黑框(aeb5c k=light;r45_pv3_light_like_dark)
k r40-extra.css ':root[data-theme=light] .sdv i{border-color:var(--gold-line);' ':root[data-theme=light] .sdv i{border-color:#000;'
# RS651 淺色裡指令選單還是深底(9ad07 同類;r45_pv3_light_like_dark)
k r40-extra.css ':root[data-theme=light] .cmdpop{background:var(--panel);' ':root[data-theme=light] .cmdpop{background:#1b170f;'
# RS652 淺色裡頂列分頁膠囊還是黑框(9ad07 同類;r45_pv3_light_like_dark)
k r40-extra.css ':root[data-theme=light] .head .tabs,:root[data-theme=light] .head .lk,' ':root[data-theme=light] .head .lk,'
# RS653 平台認不出來就當 Mac(9ad07 預覽 3;r45_pv3_os_from_browser)
kp dist/aib-page.js "? 'mac' : ''; };" "? 'mac' : 'mac'; };"
# RS654 右上角認不出來的電腦寫成「這台 Mac」(9ad07 預覽 3;r45_pv3_os_from_browser)
k shell.js ":'這台電腦'};" ":'這台 Mac'};"
# RS655 主機卡在 Windows 以外一律寫「這台 Mac」(9ad07 預覽 3;r45_pv3_os_from_browser)
k r40-host.js "out.push(it(isMac() ? '這台 Mac' : '這台電腦'," "out.push(it(!isWin() ? '這台 Mac' : '這台電腦',"
# RS656 本人驗證窗在看不出系統時又寫 Touch ID(Linux 也說 Touch ID;9ad07 預覽 3;r45_pv3_owner_title_by_os)
k r40-owner.js ": tr('確認是你本人'); };" ": tr('{h}:確認是你本人', { h: 'Touch ID' }); };"
# RS657 本人驗證窗的 Mac 也寫成 Windows Hello(標題不照系統;r45_pv3_owner_title_by_os)
k r40-owner.js "k === 'mac' ? tr('{h}:確認是你本人', { h: 'Touch ID' })" "k === 'mac' ? tr('{h}:確認是你本人', { h: 'Windows Hello' })"
# RS658 讀 sessions 時不再把新跑起來的席放進左欄(換版後還在接回的席一直不出現;r45 M3 A;r45_m3_sess_adds_live)
k r40-data.js " if (on && liveAdd(p, x)) ch = true; }" " }"
# RS659 只有斷線又接上才請外框讀 sessions,第一次接上不讀(開頁到接上之間開起來的席漏掉;r45 M3 B;r45_m3_connect_asks_sess)
kp dist/ws.js "      if (R40_FRAME) { try { parent.postMessage({ r40sess: 1 }, location.origin); } catch (e) { /* 外框不在 */ } }" "      if (R40_FRAME && PUSH.up) { try { parent.postMessage({ r40sess: 1 }, location.origin); } catch (e) { /* 外框不在 */ } }"
# RS660 框沒換到那一房也清掉 whereBack(之後不再試,換版前停的那一席回不去;r45 M3 C;r45_m3_back_waits_for_room)
kp dist/ws.js "      D.go(c); if (D.cur === c) S.whereBack = '';" "      D.go(c); S.whereBack = '';"
# RS661 r40 框裡又直接改 S.mode(這一層在 B、框還在共同對話 ⇒ B 的草稿出現在共同對話;r45 M3 C;r45_m3_back_waits_for_room)
kp dist/ws.js "    if (!R40_FRAME) { S.mode = wb; S.whereBack = ''; return; }" "    { S.mode = wb; S.whereBack = ''; return; }"
# RS662 框裡加了席不再請這一層再試換房(要等下一次剛好重畫;r45 M3 C;r45_m3_back_waits_for_room)
k r40-chat-data.js "    if (typeof window.__wsWhereBack === 'function') window.__wsWhereBack(); // r45 M3:換版前停的那一席剛進來 ⇒ 現在才換過去" "    // (拿掉)"
# RS663 重整後要回去的那一席還沒進左欄就放棄(r45 M3 D;r45_m3_back_waits_for_seat)
k r40-data.js "        if (!S.open.some((x) => x.code === want && x.st === 'ok')) return;" "        if (!S.open.some((x) => x.code === want && x.st === 'ok')) return clearInterval(t);"
# RS664 換版前停的那一席過了兩分鐘還帶人回去(B 幾分鐘後才被開起來,畫面沒人碰就自己跳;aeb5c VERIFY-r45-pv4 M;r45_m3_back_not_after_long)
kp dist/ws.js "    if (S.whereBackAt && Date.now() - S.whereBackAt > 120000) { S.whereBack = ''; return; }" "    if (false) { S.whereBack = ''; return; }"
# RS665 放回時沒記下是什麼時候放的(兩分鐘的期限永遠不到;r45_m3_back_not_after_long)
kp dist/ws.js "{ S.whereBack = kw; S.whereBackAt = Date.now(); } };" "{ S.whereBack = kw; } };"
# RS666 開頁時一席都還沒接回(空畫面)就不再讀 sessions(席都回來了還寫「還沒有開 AI」,要手動重整;aeb5c VERIFY-r45-pv5 M;r45_empty_page_rereads_sessions)
k r40-data.js "if (S.open.length || ++emptyN > 40) return clearInterval(emptyT); sessRead(); }, 3000);" "if (true) return clearInterval(emptyT); sessRead(); }, 3000);"
# RS667 左欄已經有席了還一直讀(沒停;r45_empty_page_rereads_sessions)
k r40-data.js "if (S.open.length || ++emptyN > 40) return clearInterval(emptyT); sessRead(); }, 3000);" "if (++emptyN > 40) return clearInterval(emptyT); sessRead(); }, 3000);"
# RS668 佈景面板又沒有「即將開放」那幾格(r46 起是兩格:雙色與方向、律動)(Andy「佈景的完整版沒有完成」「字型也不見了」;9ad07 預覽 7;r45_theme_soon)
k r40-look.js "\${fzRow(L)}\${SOON}\`;" "\${fzRow(L)}\`;"
# RS669 「即將開放」的格子變成按得到(鍵盤停得進去,像是能用;r45_theme_soon)
k r40-look.js '<span class="lks" aria-disabled="true">' '<span class="lks" aria-disabled="true" tabindex="0">'
# RS670 「律動」少了英日韓(換語系時那一格還是中文;r45_theme_soon)
k r40-i18n.js "    '律動': ['Motion', '動き', '움직임']," ""
# RS681 主機列預設又是沙發(r46 經典款:Andy「甲」經典是預設;r45_sofa_look_vars 先紅,r46_classic_default_kept_sofa 也守)
k widgets/r40-slots.js "deg: 4, sofa: false, thick: 2," "deg: 4, sofa: true, thick: 2,"
# RS682 樣式那一列沙發又排第一(經典(預設)要第一個;r46_classic_row_first_four_langs)
k widgets/r40-slots.js "[[false, 'classic'], [true, 'sofa']]" "[[true, 'sofa'], [false, 'classic']]"
# RS683 經典少了韓文(換語系時那一格變空;r45_panel_tabs_first_add 先紅,r46_classic_row_first_four_langs 也守)
k widgets/r40-slots.js "'クラシック(既定)', '클래식(기본)'" "'クラシック(既定)'"
# RS684 經典時又畫出「往哪邊躺 / 躺多少」(經典沒有沙發可躺;r45_panel_tabs_first_add 先紅,r46_classic_hides_lean_rows 也守)
k widgets/r40-slots.js "if (L.sofa) { body.append(seg('lean'," "if (true) { body.append(seg('lean',"
# RS690 沙發時也不畫「往哪邊躺 / 躺多少」(反向;r46_classic_hides_lean_rows)
k widgets/r40-slots.js "if (L.sofa) { body.append(seg('lean'," "if (false) { body.append(seg('lean',"
# RS691 佈景編輯區的鈕沒有樣式,剩瀏覽器預設的白底(r46_look_edit_buttons_styled)
k r40-extra.css '.lked .lkb :is(.go,.k).sm2{font:inherit;' '.lkedx .lkb :is(.go,.k).sm2{font:inherit;'
# RS672 字的大小不是預設時沒插這一頁的覆寫表(只設了 --fz,寫死 px 的字一個都不會變;r46_fz_apply)
k r40-look.js "x.href = 'r40-size-' + DOC + '.css'; (document.head || h).append(x); }" "x.href = 'r40-size-' + DOC + '.css'; void x; }"
# RS673 自訂字的大小沒有上限(打 25 也收,整頁撐破;r46_fz_apply)
k r40-look.js 'const FZOK = (v) => Number.isInteger(v) && v >= FZMIN && v <= FZMAX;' 'const FZOK = (v) => Number.isInteger(v) && v >= FZMIN;'
# RS674 字的大小沒存(⌘R 就回預設;r46_fz_apply)
k r40-look.js 'fz: L.fz !== FZ0 && FZOK(L.fz) ? L.fz : undefined }))' 'fz: undefined }))'
# RS675 回「中(預設)」覆寫表還留著(r46_fz_apply)
k r40-look.js '    else if (!on && l) l.remove();' '    else if (!on && l) void l;'
# RS676 對話框的覆寫表被手改(跟 ws.css 對不上;r46_fz_sheets)
k r40-size-chat.css 'body:not(#r40fz){font-size:calc(15px*var(--fz,1))' 'body{font-size:calc(15px*var(--fz,1))'
# RS678 字太大時面板上沒有提醒(Andy 12-18 要的警示不見;r46_fz_warn)
k r40-look.js '<div data-r40fzwarn>${fzWarn(L.fz)}</div>' '<div data-r40fzwarn></div>'
# RS679 提醒裡的「回到預設大小」按了不會回 15(r46_fz_apply)
k r40-look.js '<button type="button" data-r40fzs="15">回到預設大小' '<button type="button" data-r40fzs="18">回到預設大小'
# RS680 對話框角色名 18 px 下緣切 2px 的補正被拿掉(r46_fz_sheets)
k r40-size-chat.css '.pp .ppn:not(#r40fz){line-height:1.4}' '.pp .ppn:not(#r40fz){}'
# RS677 產生工具漏抄只寫關鍵字的 font 簡寫(預設時插表,button 的字從 15 變 11;r46_fz_sheets)
python3 -I scripts/knife.py apps/web/tools/r40-size.mjs '  const w = v.trim();' '  const w = v;' \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS RS677 r40-size keyword" >&2; }
# RS685 深色 × 金(預設)也被改色(預設畫面要一位元不變;r46_nixie_default_untouched)
k r40-look.js 'if (!g.light) { if (gold) return null;' 'if (!g.light) { if (false) return null;'
# RS686 淺底的時鐘字不夠亮(煙燻玻璃上看不清;r46_nixie_light_is_smoked_glass)
k r40-look.js "lit: gold ? '#ffc27a' : mix(acc, '#ffffff', 0.5)" "lit: gold ? '#ffc27a' : mix(acc, '#ffffff', 0.1)"
# RS687 換回深色 × 金時鐘還留著上一個顏色(r46_nixie_cleared_on_default)
k r40-look.js 'if (P.nx) h.dataset.nx = P.nx.kind; else delete h.dataset.nx;' 'if (P.nx) h.dataset.nx = P.nx.kind;'
# RS688 時鐘的改色沒包在 data-nx 底下(預設也被蓋;r46_nixie_css_only_under_data_nx)
k widgets/r40-widgets.css ':root[data-nx] .nixie .nt .ghost{color:var(--nx-ghost)' '.nixie .nt .ghost{color:var(--nx-ghost)'
# RS689 深色底換重點色,時鐘的光還是琥珀色(r46_nixie_dark_follows_accent)
k r40-look.js "lit: mix(acc, '#ffffff', 0.38), glow: acc," "lit: mix(acc, '#ffffff', 0.38), glow: '#ff8a1e',"
# RS701 睡醒後第一下又被當成「有人在用」(r47_idle_wake_locks)
k shell.js 'if(!idOver()){last=Date.now();return}lock();' 'last=Date.now();return;lock();'
# RS702 蓋住了,那一下還是傳給底下的鈕(r47_idle_wake_locks)
k shell.js 'idEat=Infinity;idStop(e)}};' 'idEat=Infinity}};'
# RS703 睡醒第一下按下去的點擊沒吃掉(r47_idle_wake_click_eaten)
k shell.js $'if(k===\'pointerdown\')idEat=Infinity;' ''
# RS704 滑鼠移動蓋住後,打開畫面的那一下點擊也被吃掉(r47_idle_unlock_click_eaten)
k shell.js $'if(k===\'pointerdown\')idEat=Infinity;' 'idEat=Infinity;'
# RS705 回到頁面時到期了沒先蓋住(r47_idle_back_locks)
k shell.js 'if(!document.hidden&&idOver())lock()' 'if(!document.hidden&&0)lock()'
# RS706 不看設定的分鐘數,幾秒就蓋(r47_idle_wake_locks)
k shell.js $'!!S&&S.v===\'main\'&&!S.locked&&Date.now()-last>=S.idle*1000+GRACE' $'!!S&&S.v===\'main\'&&!S.locked&&Date.now()-last>=GRACE'
# RS707 對話框說「在忙」時,到期了還照樣重算(r47_idle_chat_busy)
k shell.js $'if(e.data===\'aib-busy\')idHit();' $'if(e.data===\'aib-busy\')last=Date.now();'
# RS708 外框沒有先收點擊(r47_idle_wake_click_eaten)
k shell.js $'\'pointercancel\',\'keydown\',\'click\'])addEventListener(k,idHit,true);' $'\'pointercancel\',\'keydown\'])addEventListener(k,idHit,true);'
# RS709 程式自己叫的點擊也當成有人在用(r47_idle_page_click_not_person)
k shell.js 'if(!S||e&&e.isTrusted===false)return;' 'if(!S)return;'
# RS710 按住 Enter 不放會接著按到「解鎖」(r47_idle_held_key_keeps_lock)
k shell.js $'S.locked&&k===\'keydown\'&&e.repeat' 'false'
# RS711 專案流程隔兩層就問不到外框(r47_idle_frames_ask_shell)
k r40-idle.js 'i < 4 && w.parent' 'i < 1 && w.parent'
# RS712 框裡的點擊沒先問(r47_idle_frames_ask_shell)
k r40-idle.js $'\'pointercancel\', \'keydown\', \'click\']' $'\'pointercancel\', \'keydown\']'
# RS713 對話框沒載那一支(r47_idle_frame_loads_first)
k chat.html '<script src="r40-idle.js"></script>' ''
# RS714 Ez2 主機那一框沒載那一支(r47_idle_frame_loads_first)
k ez2.html '<script src="r40-idle.js"></script>' ''
# RS715 專案流程那一框沒載那一支(r47_idle_frame_loads_first)
k flow.html '<script src="r40-idle.js"></script>' ''
# RS716 按住再放,跟著來的點擊沒吃掉(r47_idle_held_press_eaten)
k shell.js 'if(idEat===Infinity)idEat=Date.now()+700;return' 'idEat=0;return'
# RS717 放開沒收到,之後點「解鎖」一直被吃掉(r47_idle_held_press_eaten)
k shell.js $'if(k===\'pointerdown\')idEat=0;' ''
# RS718 框裡放開滑鼠沒告訴外框(r47_idle_frames_ask_shell)
k r40-idle.js $'\'pointerup\', \'pointercancel\', ' ''
# RS0 對照刀(R18):只在一行註解後面加字,page_static 要照樣綠
cargo run -q --locked -p aib-xtask -- knife-control --name RS0 \
  --mark apps/web/dist/r40/r40-data.js '// data-st → CSSOM(CSP 下唯一能用的方式)' \
  --run 'test the_page_is_checked_without_a_browser=1' --tail the_page_is_checked \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS RS0 對照刀不綠" >&2; }

# 彙總:不咬的把數(上面每把已印 KNIFE-MISS 與錨點)
if [ -n "$KNIFE_MISS" ]; then echo "knives-r40-shell-39ac5: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-r40-shell-39ac5: 全咬"
