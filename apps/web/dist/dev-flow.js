// AI 開發流程(dev-flow.html)— FLOW 1.1b(做法 r2 第 1、6、7 節;規定 R14、R15、R22、R23)。從外掛頁打開,左邊選單不加。
// 規矩:
//   1. 只用 /api/v1:讀 GET /api/v1/dev-flow/projects,寫 POST /api/v1/act {type:'dev_flow_project_create', name, idem_key}(crates/aibd/docs/dev-flow-api.md)。
//   2. 不輪詢(R15):清單只在事件串流來了 dev_flow.project.created(aib-core flowrec::event::PROJECT_CREATED)、分頁回到前景時重讀;
//      串流斷了照 Last-Event-ID 重連(1、2、4… 秒,最多 30 秒),重連不是重讀,接回來才補讀一次。
//   3. 有變才重畫;分頁藏起來時不讀也不畫,回到前景那一下再讀。
//   4. 專案名稱是用戶的字:一律 textContent,不用 HTML 字串。
//   5. 每按一次「建立」一把新的 idem_key;連不上之後同一個名字再按,送同一把(不會建出兩個)。
//   6. 畫面不出現內部名字(外掛代號、資料庫、席號,R23);字四語(R22),語系同工作區(aib.ws.lang)。
//   7. 專案裡的樹(甲段其餘 做法 r2 §A,5.1.4):讀 GET /api/v1/dev-flow/projects/{id}/items(帶 tree_rev);手填小項目、任務、子任務
//      (dev_flow_item_add)、調順序與移到別處(dev_flow_item_move,帶讀到的 tree_rev)、先不做(dev_flow_item_defer,寫原因;正在做的先問)、
//      怎麼試一行一條(dev_flow_item_edit 的 tests,條號是 AIB 給的,改字不改號,刪一條留空號)。AIB 只回代碼和數字,字在這裡組(R22)。
//      樹只在打開專案、改完、回到前景、事件來時重讀;不輪詢。
//   8. 進度(甲段其餘 做法 r2 §B,3.2.1 / 3.2.2):樹下面直列每個任務在哪一格、做到哪、花了多少時間(不畫圖);讀 GET /api/v1/dev-flow/items/{id}
//      的 progress(AIB 用時間段算好)。只在樹讀到之後、事件(換步、交單、等你叫回、AI 回來)、回到前景時重讀;沒變不重畫,
//      分頁藏起來不讀也不畫(PROG.draws 數畫了幾次)。還在跑的那一段只寫從幾點起,不在頁面上數秒。
//   9. 組隊後開 AI(甲段其餘 做法 r2 §D,5.2.3;18992 r1 N2):每一項選誰寫、誰審(品牌、權限、人格、模型照 GET /api/v1/version 與
//      GET /api/v1/personas 列的),本人按「同意,開始做」才開;按下去只排隊,不要指紋。一位一位開,走工作區同一條開席(act seat_open,
//      和 POST /api/v1/seats/open 同一套檢查,不另寫);完全權限的那位 AIB 跳它自己的指紋窗,一位一次、不合併;等 owner.answer 事件,
//      不輪詢。開不成的(指紋取消、品牌不在)標「沒開」,其他照開,不整批撤回;只有開好的才用 dev_flow_item_assign 記進這一項
//      (誰設的 = 本人這一頁;AIB 再查那一位真的開著)。
//  10. 等資源(甲段其餘 做法 r2 §C,3.4.0):progress.resource 在時,那一列寫差多少(AIB 給的 short_gb,已無條件進位到 0.1 GB、不會是 0)
//      或讀不到空間;等滿 24 小時是「等你按」。「再看一次」送 POST /api/v1/act {type:'dev_flow_item_recheck', item, idem_key},每按一次新鑰匙;
//      送完重讀進度。頁面不自己看空間、不計時(AIB 的 dev_flow.resource_wait 只在有任務等的時候醒)。
//  11. 驗收、不對就退回(甲段其餘 做法 r2 §E,6.1):每一項的「驗收」每條怎麼試一個勾,全勾才能按「對」(灰著時寫還差哪幾條);
//      「對」送 dev_flow_accept verdict ok,AIB 叫本人確認的窗(202 帶單),等 owner.answer 事件(不輪詢)再帶單用同一把鑰匙重送;
//      叫不出窗(Linux、沒開)照實說不能按。「不對」要勾哪幾條不對、寫看到什麼(至少一條、字不能空),送 verdict not_ok 帶 lines、saw;
//      AIB 退回給最新的寫的那位,畫面照 sent_back 寫:通知送到了才寫「已退回給 ○○」,寫的已封存寫「請換人」,其他寫「還沒通知到」或「等 ○○ 回來」(換人走組隊,本人自己做;換了人,AIB 把沒送到的退回送給新的那位)。看到的字只走 textContent。
//  12. 單子與審查(FLOW 3.1 做法 r3 §2、§5):進度那一列可以打開看單子;AIB 填的每一欄標 AIB 核過 / AI 說的 / 沒辦法核(種類是 AIB 給的);
//      完成單沒有測試紀錄、範圍外的檔、領取前就 commit 的檔標紅。合回只在 items/{id} 的 review.lit 為真時出現,送 {type:'dev_flow_merge_back', item, idem_key},
//      頭碼由 AIB 帶、頁面不帶;合回只合進本機分支,不推。
//  13. 從談話到草稿(乙段 4.1 做法 r3)在 dev-flow-talk.js:這裡只在打開、關上專案時發 'dfw:open' / 'dfw:close',
//      串流每一塊發 'dfw:event' 給它(它不另接串流、不輪詢)。
//  14. 項目的卡片(3.3.2)在 dev-flow-card.js:這裡開、關殼時發 'dfw:card' / 'dfw:card-close',規章的字讀到時發 'dfw:words'。
'use strict';
(() => {
  const KEY = 'aib.page_credential'; // pair_api.rs STORAGE_KEY:配對交換頁存在這個分頁的 sessionStorage
  const EV_CREATED = 'dev_flow.project.created';
  const W_ALL = {
    'zh-TW': {
      title: 'AI 開發流程', back: '回工作區', loading: '讀取中', all: '全部專案',
      empty: '還沒有專案。在下面建第一個。', newHead: '建一個專案', nameLab: '專案名稱', go: '建立', going: '建立中',
      created: '已建立:', st_draft: '草稿',
      off_t: 'AI 開發流程已關閉', off_d: '到外掛頁打開它,這裡才會列出專案。', off_go: '到外掛頁',
      unavail_t: 'AI 開發流程現在打不開', unpaired_t: '這個分頁還沒配對', unpaired_d: '從工作區打開這一頁。',
      offline_t: '連不上 AIB', offline_d: '分頁回到前景時會再讀一次。', bad_t: '讀不到專案清單',
      e_empty: '請輸入專案名稱', e_long: '名稱最多 200 字',
      e_name: '這個名稱不能用:1–200 字,前後不能有空白,不能有控制字元或方向字元',
      e_conflict: '這次送出和先前同一次的內容不同,沒有建立;請再按一次',
      e_page: '只有從這台電腦的 AIB 工作區打開的頁面能建立專案',
      e_net: '連不上 AIB,不確定有沒有建好;再按一次會重送同一次,不會建出兩個',
      e_other: '沒有建立',
      open: '打開', back_all: '全部專案', tree_empty: '還沒有小項。在下面加第一個。',
      add_top: '加一個小項', add_under: '加在「{name}」下面', add_name: '名稱', add_tests: '怎麼試(一行一條)', add_est: '預計分鐘(可不填)', add_go: '加入',
      lv1: '小項', lv2: '任務', lv3: '子任務', lv_outline: '總綱', lv_major: '大項', e_not_current: '這一項已經不在現在的拆解裡,重新整理再試', q_state_old: '這一項已經重新拆過,請重新提', e_empty_item: '這個小項底下還沒有任務,先加任務再領', up: '上移', down: '下移', move_to: '移到…', top: '最上層', under_here: '加在這下面',
      skip: '先不做', unskip: '加回來', why_all: '任務都先不做', up_aside: '跟著上層先不做', def_ai: 'AIB 夥伴', back_below: '下面都先不做了;加回下面任一項,它就跟著回來', running: '它正在做「{cell}」這一格,先不做會請它停在下一個能停的地方,工作夾留著。', run_changed: '正在做的有變動,下面是現在的,請再看一次', run_new: '新', e_last: '至少要留一個大項。', e_moved: '這一項剛好動了,已重新讀過;請再按一次', e_up_aside: '上一層也先不做了,請先把上一層加回來。', skip_why: '為什麼先不做', skip_go: '確定', cancel: '取消', skipped: '先不做:{why}',
      tests_btn: '怎麼試({n} 條)', line_no: '第 {n} 條', del: '刪掉這條', new_lines: '新加的條(一行一條)', save: '存', min: '{n} 分鐘',
      e_stale: '別的頁面先改了,已重新讀過;請再做一次', e_cycle: '不能移到自己或自己底下', e_deep: '最多三層:這樣移或加會超過',
      e_skipped: '這一項已經是先不做', e_line_gone: '第 {n} 條已經不在了,已重新讀過', e_test: '怎麼試至少一條;每條不換行,全部最多 4000 字',
      e_est: '預計分鐘是 1–10000', e_why: '原因 1–200 字,前後不能有空白', e_page_act: '只有從這台電腦的 AIB 工作區打開的頁面能改',
      e_net_act: '連不上 AIB,不確定有沒有改好;再按一次會重送同一次,不會改兩次', e_other_act: '沒有改成', e_tree_read: '讀不到這個專案的項目',
      prog_head: '進度', prog_empty: '還沒有任務。在上面的小項下面加任務,這裡就會列出它在哪一格、花了多少時間。',
      p_idle: '還沒開始', p_working: '做事中', p_resting: '停下來了，還沒交', p_waiting: '等待中', p_back: '等 AI 動作', p_from_act: '回來之後,做事的時間從 AI 第一個動作算起', p_callback: '中斷,等你叫回:到工作區重開它,會從這一格接著做',
      p_off: '暫停中(外掛關著)', p_res: '等資源', p_unknown: '新版 AIB 的狀態', p_cell: '在「{cell}」這一格', c_claim: '領取', c_code: '寫程式', c_review: '互相審查', c_lookback: '回頭看', c_ask: '問你', c_other: '其他步驟', p_nocell: '還沒進任何一格',
      p_spent: '已花 {t}', p_est: '(含推算)', p_since: '從 {at} 起', p_bad: '讀不到這個任務的進度', d_lt1: '不到 1 分鐘', d_m: '{m} 分鐘', d_hm: '{h} 小時 {m} 分鐘', d_h: '{h} 小時',
      t_team: '組隊', t_role: '角色', r_write: '寫', r_review: '審', r_tester: '測', t_brand: '品牌', t_mode: '權限', t_persona: '人格', t_model: '模型', t_model_def: '品牌預設',
      m_dgrs: '完全權限', m_work: '沙盒開發', m_safe: '討論研究', t_add: '加一位 AI', t_del: '拿掉', t_go: '同意,開始做', t_retry: '再開一次', t_rename: '再記一次',
      t_persona_pick: '選人格…', n_pick: '每一位都先選好人格再按。', t_there: '已經有：{who}', t_there_none: '還沒有派人。', t_none: '先加至少一位 AI', t_load_bad: '讀不到品牌或人格清單', t_reload: '再讀一次', t_no_brand: '現在沒有能開的品牌', t_no_persona: '還沒有人格可選',
      t_done: '{ok} 位開好,{no} 位沒開', s_opening: '開啟中', s_finger: '等你按指紋(一位一次)', s_opened: '開好了,記錄中', s_named: '開好了',
      s_not: '沒開', s_unnamed: '開好了,但沒記進這一項', n_finger: '指紋沒按、按了拒絕或逾時', n_brand: '這個品牌現在開不了(沒有、沒登入或額度用完)',
      n_switch: '這台電腦還沒允許從頁面開完全權限的 AI', n_start: '建好了但沒跑起來,到工作區看它', n_stream: '收不到指紋結果(事件串流沒接上);重新整理再試',
      n_net: '連不上 AIB,不確定有沒有開好;再開一次會重送同一次,不會多開一位', n_other: '沒有開成', n_kept: '有任務已經有人測,沒有換;要換請到「誰來測」', n_lower: '開好了;測的 AI 要到小項或任務那裡指定', n_no_test: '開好了;這一項沒有要別的 AI 測的格',
      p_you: '等你按', p_res_short: '還差 {gb} GB 空間', p_res_unread: '讀不到空間', p_you_short: '等空間 24 小時,還差 {gb} GB', p_you_unread: '等空間 24 小時,讀不到空間', p_recheck: '再看一次', p_recheck_bad: '沒有看成,再按一次',
      a_btn: '驗收', a_head: '照「怎麼試」一條一條試;試過沒問題的打勾', a_line: '第 {n} 條:{text}', a_ok: '對', a_not: '不對', a_left: '還沒勾:第 {list} 條', a_sep: '、',
      a_failed: '哪幾條不對(至少一條)', a_saw: '你看到什麼', a_send: '送出「不對」', a_need_line: '請至少勾一條不對的', a_need_saw: '請寫下看到什麼(1–2000 字)',
      a_finger: '等你在本人確認的窗按下', a_passed: '驗收通過', a_nowin: '這台電腦叫不出本人確認的窗(Linux,或本人確認沒開),現在不能按「對」',
      a_denied: '沒有確認,什麼都沒改;要的話再按一次「對」', a_changed: '按下之後又交了一張完成單;請看過再按一次', a_stream: '收不到確認結果(事件串流沒接上);重新整理再試',
      a_none: '還沒有完成單,還不能驗收', a_back_told: '已退回給 {who}:第 {list} 條', a_back_wait: '已退回,等 {who} 回來', a_back_none: '已退回,還沒有寫的;到「組隊」指定一位',
      a_who: '寫的那位 AI', a_sent_back_first: '這張完成單已經按過「不對」;等寫的 AI 交新的完成單再驗收', a_deferred: '這一項(或它上面的小項)現在是先不做,「不對」沒有記下;先加回來再按', a_back_gone: '已退回;{who} 已封存,不會回來,請到「組隊」換一位寫的', a_back_sending: '已退回,還沒通知到 {who};AIB 下次啟動或外掛重新打開時會再送', a_saw_was: '你看到的:{saw}', a_bad_read: '讀不到這一項的驗收資料',
      k_claim: '領取單', k_done: '完成單', k_review: '重審單', k_verdict: '驗收', k_other: '單子', k_none: '還沒有單子', k_show: '看單子', k_hide: '收起單子',
      kd_checked: 'AIB 核過', kd_said: 'AI 說的', kd_cannot: '沒辦法核', v_pass: '過', v_fail: '退回',
      f_head: '頭碼', f_head_now: '審的時候的頭碼', f_files: '改了哪些檔', f_out_of_scope: '範圍外', f_before_claim: '領取前就 commit 的檔(合回會一起帶進去)', f_before_commits: '領取前就有、沒人審過的提交(合回會一起帶進去)', f_test_files: '動到的測試檔', f_test_runs: '測試紀錄', f_uncommitted: '沒 commit 的改動', f_uncommitted_v: '不算(合回不帶)', f_none: '沒有', f_no_runs: '沒有測試紀錄,不能算過', r_red: '(最後一次是紅的)', r_unclear: '(看不出紅綠)', r_running: '（還沒跑完）', r_unheard: '（跑了，沒聽到結果：在前景重跑同一條）', r_cut: '（輸出太長，沒聽到結果：同一條後面加「> 檔名 2>&1」再跑）', r_none_ran: '（一條測試都沒跑到，不算綠）', f_runs_alone: '要單獨跑一次測試指令,不接管線(不接 |、;、&&,不放到背景 &,前面不加 !,不包在 $( )、<( )、>( ) 或反引號裡,只寫一行),再交完成單',
      m_passed: '審過 {n} / {need}', m_wait: '還等 {n} 位審', m_back: '第 {n} 條退回 {t} 次,停下來問你', m_merge: '合回', m_merged: '合回好了(只在本機分支,沒有推)', m_not_ready: '還不能合回:審過的不夠,或審過之後又改了', m_bad: '沒有合成:審過之後又改過或合不進去,到工作區看寫的那位 AI', m_moved: '審過之後又改了,要重交完成單', m_now_unread: '讀不到寫的那位 AI 現在的版本,合回先不亮', m_brings: '會一起帶進還沒審過的 {names}', m_loose: '有 {n} 個提交不屬於任何一項任務,沒有人審過:請那位 AI 交(或重交)它最近領的那一項,完成單會列出這些提交,再審', m_waits: '等「{name}」審過', m_waits_other: '等另一項審過', m_lacks: '「{name}」審過的那一版沒有這裡的幾筆提交:請做「{name}」的 AI 把它們帶進去,再交一次', m_unseen: '會一起帶進 {n} 個沒審過的提交', m_rewritten: '寫的那位 AI 改寫過審過的提交:要它重交完成單再審', m_base_busy: '沒有合回:要合進去的那位 AI 正在忙,等它停下再按一次', m_base_dirty: '沒有合回:要合進去的資料夾有還沒提交的檔', m_conflict: '沒有合回:兩邊改到同一個地方,合不起來。到工作區請寫的那位 AI 處理', m_in_way: '沒有合回:要合進去的資料夾裡有不在版本裡的檔,合回會蓋掉它:{files}。請那位 AI 先移開,再按一次', m_not_begun: '沒有合回:合併沒有開始,資料夾沒有變。再按一次', m_in_use: '沒有合回:別的 git 正在用要合進去的資料夾。等一下再按一次;一直這樣,請那位 AI 看看 .git 裡是不是留著 index.lock', m_old_git: '沒有合回:這台電腦的 git 太舊。更新到 2.38 或更新的版本,再按一次', m_rolling: '沒有合回:正在退回,等它做完再按一次', m_nothing: '沒有新的東西要合', m_ref_moved: '沒有合回:完成單留下的版本對不上了,要重交完成單再審', m_other_folder: '沒有合回:寫的那位 AI 的碼,不是從這個專案現在用的資料夾分出來的。請換一位來寫,再交一次', m_no_folder: '沒有合回:讀不到這個專案用的資料夾,或讀不到那位 AI 的碼從哪裡分出來。重新整理再試一次', m_unmarked: '一起帶進 {n} 個沒審過的提交', m_unkept: '這次合回沒有記下來,再按一次合回就會補記', m_rewritten_other: '一起帶進來的另一位 AI 改寫過審過的提交:要它重交完成單再審', m_no: '沒有合回', m_then: '都審過就能合回', m_settings: '沒有合回:改到 AI 的設定檔,或推送後會自動執行的檔,要你讀過再自己合', m_half: '合到一半停住,也退不回去:要合進去的資料夾現在卡在合併中。先不要再按,到工作區請那個資料夾的 AI 處理', m_base_unsafe: '沒有合回:要合進去的資料夾,git 設定裡有 AIB 不放行的項目,先請人看過', m_unsure: '不確定有沒有合回:沒等到結果。重新整理再看', m_not_here: '這一項在這裡合不了:寫的那位 AI 的資料夾不是從別位 AI 的分出來的,或已經不在', m_head_moved: '沒有合回:審過之後又改了,要重交完成單再審',
      rb_head: '流程規章', rb_cards: '看卡片', rb_show: '點開看', rb_shown: '正在看', rb_use: '這個專案改用', rb_in_use: '這個專案在用', rb_n_reviews: '審查 {n} 格', rb_n_minors: '一共 {n} 個小項在用', rb_review: '審查', rb_below: '要做的事 {n} 件、規章 {m} 條在下面', rb_back: '回到流程', rb_lost: '規章換成新的一版了,還沒存的字沒有留下,請再打一次。', rb_both: '要做的事和要守的規章會一起存', rb_fit_general: '大部分的功能', rb_version: '第 {n} 版', rb_lang: 'AI 讀的語言', rb_todo: '要做的事', rb_rules: '要守的規章', rb_locked: '固定', rb_movable: '可移', rb_this: '這一步', rb_every: '每一步', rb_add_line: '加一條', rb_add_rule: '加一條規章', rb_del: '刪掉', rb_up: '往前', rb_down: '往後', rb_save: '存', rb_add_review: '+', rb_add_review_t: '在這裡加一格審查', rb_add_go: '加入', rb_undo_del: '取消刪除', rb_restore: '還原預設', rb_undo_restore: '取消還原', rb_preview: 'AI 會讀到的字', rb_preview_note: '存了之後才會更新;AI 收到的就是這些字', rb_preview_bad: '讀不到 AI 會讀到的字', rb_no_review: 'AI 做偏了不會被退回', rb_fixed_why: '這一格是固定的步驟:可以改內容,不能移、不能刪', rb_range_why: '審查只能放在「寫做法」後面、「回頭看」前面', rb_drag: '拖到金線的位置放開;按 Esc 取消', rb_saved: '已存成第 {n} 版', rb_bad_read: '讀不到流程規章', rb_e_line: '每一條 1–200 字,不能有控制字元', rb_e_big: '太大了:最多 24 格、每格 20 條', rb_e_key: '這一格的代號不對或重複了,已重新讀過', rb_e_lang: '這個語言不能用', rb_e_undo: '沒有可以取消的還原',
      gr_head: '流程圖', gr_open: '看圖', gr_close: '收起圖', gr_bad: '讀不到流程圖', gr_from_to: '這一輪從第 {n} 版開始,現在照第 {m} 版', gr_missing: '這一輪走過、這一版沒有的格:{list}', gr_set: '設定', gr_next: '接下去', gr_ok_next: '成功:接下一格', gr_fail: '失敗時', gr_f_notify: '通知你', gr_f_retry1: '重試 1 次', gr_f_retry2: '重試 2 次', gr_f_goto: '回到「{name}」', gr_f_stop: '停掉這一輪', gr_review_back: '沒過退回到', gr_yes: '要', gr_s_what: '要做什麼', gr_s_question: '要問你的話', gr_s_title: '標題', gr_s_with_time: '寫上時間', gr_s_words: '通知的話', gr_s_keep_days: '留幾天', gr_connected: '接好了,已存成第 {n} 版', gr_e_kind: '流程規章不能放這種格子', gr_own: "我的格子", gr_own_where: "自己的格子可以放在「寫做法」和「寫程式」之間，或「交完成單」之後、「審成果」或「你審」之前；兩種審查都沒有時，放在「回頭看」之前。", gr_own_todo: "要做什麼在「自己創造格子」那裡改。", gr_e_own_review: "這一格設了「做完要審查」，現在還不能放進流程。請先關掉，再另外加一格審查。", gr_e_own_ai: "這一格指定了要哪一個 AI 做，現在還不能放進流程。", gr_e_own_gone: "找不到這個格子，請重新選一個。", gr_e_setting: '設定的值不對:字 1–200、數字在範圍內', gr_e_self: '不能接回自己', gr_e_start: '不能接進開始的那一格', gr_e_range: '規章不准接到這個位置', gr_e_review: '審查沒過只能退回到前面的格子', gr_e_retry: '最多重試 2 次', gr_e_stop: '這一格不能設「停掉這一輪」', gr_e_nocell: '接到的格子不在這張圖上', gr_e_branch: '流程規章不分岔:成功只接下一格', gr_e_joined: '流程還不會照這裡寫的失敗走,先用預設的',
      l_head: '回頭看', l_wait: '等 AI 交回頭看單', l_pct: '大項做了 {n}%', l_moved: '上次回頭看以後別人動過 {n} 個任務', l_adjust: '調整:', l_sugg: '建議:', l_no_sugg: '沒有建議', l_read: '訊息怎麼處理:', l_summary: '總結:', l_ok: '已交,可以領下一個', l_partial: '有訊息沒關成(交單時剛好又變了),等 AI 補交', l_bad: '讀不到回頭看單',
      // 乙段 3.4 其餘:卡在資源上
      res_head: '卡在資源上', h_label: '這台電腦的熱度', h_normal: '正常', h_warm: '偏熱',
      h_hot: '過熱', h_very_hot: '很熱', h_danger: '危險', h_none: '讀不到等級',
      h_stop: '先不輪到任何人;降溫後最多約 10 分鐘才輪到', h_cannot: '沒辦法核(熱度保護沒在跑)', h_unsupported: '沒辦法核(這個系統讀不到熱度)', h_others: '別台電腦:沒辦法核',
      q_counted: '只算經過 AIB 的工作,只看得到 Claude 的 AI', q_build: '編譯隊({host})', q_merge: '合回隊', q_local: '這台',
      q_holder: '正在用:{task}({min} 分鐘)', q_free: '沒人在用', q_stop_asked: '已請它在下一個停點停', q_wait: '{task}:前面 {n} 個,等了 {min} 分鐘',
      q_why_heat: '等降溫', q_urgent_mark: '急件', q_median: '大約 {min} 分鐘一輪', q_urgent: '標急件',
      q_urgent_confirm: '標成急件會請正在用的那位在下一個停點停下,不刪任何東西。確定?', q_said: 'AI 說的:{text}', q_asked: '等了 30 分鐘,要怎麼做?', q_wait_more: '繼續等',
      q_other_host: '換機器', q_clean: '清哪些', q_other_host_later: '已記下;換機器是第二版的事', q_none: '現在沒有排隊',
      q_other_task: '別的專案的任務', bypass_head: '沒排隊就跑的編譯', bypass_row: '{ai}:{what}({at})', bypass_cargo_build: 'cargo 編譯',
      bypass_cargo_test: 'cargo 測試', bypass_cargo_clippy: 'cargo clippy 檢查', bypass_cargo_check: 'cargo check 檢查', bypass_npm_build: 'npm 打包',
      bypass_ssh_cargo: '經 ssh 在別台跑 cargo', co_head: '可以標急件的 AI', co_none: '這個專案還沒有 AI', co_save: '存',
      co_ai: '「{task}」的 AI', co_other: '別的 AI', c_head: '{ai} 自己資料夾裡可以清的', c_none: '沒有可以清的',
      c_row: '{name}:{size}', c_busy: '有程式在用,不會清', c_branches: '分支、打包檔照原本的路:待刪 7 天後才省出空間',
      c_go: '清掉', c_confirm: '按「清掉」就清這幾項:都可以重做,不會動到別的檔', c_done: '清出 {size}', c_expired: '清單過期了(超過 10 分鐘或已用過),請再列一次',
      c_changed: '資料夾跟列清單時不是同一個,沒有清;請再列一次', c_refused: '這個資料夾不能清(不是這位 AI 自己的工作資料夾)', c_gb: '{n} GB', c_mb: '{n} MB',
      // 3.4.5 持輪過久
      q_held_long: '持輪過久', q_letgo: '放掉它', q_letgo_confirm: '放掉 {ai} 的輪?它的 AI 不會被停', q_letgo_moved: '這一輪已經換人了', q_letgo_not_held: '這一輪沒有標持輪過久', q_letgo_who: '只有統籌的 AI 或這個頁面能放掉',
      letgo_head: '被放掉的輪', letgo_row: '{ai}:被 {by} 放掉({at})', letgo_by_page: '你',
      r_cleaned: '清掉了', r_partly: '清掉一部分(連結、別的磁碟、太深的留著)', r_busy: '有程式在用,沒清', r_missing: '已經不在',
      e_res: '讀不到資源狀態',
      // FLOW 3.3.1、3.3.5、3.3.6:左邊的樹、加一個任務、全部專案
      cd_acts: '這一項能做的', tr_head: '項目', tr_running: '執行中({n})', tr_done: '完成({n})', tr_cancelled: '取消({n})', tr_open: '展開', tr_close: '收起',
      tr_prog: '做完 {done} / {total}', tr_all: '整個專案做完 {done} / {total}', tr_fold: '收起來', tr_unfold: '打開專案項目', tr_bad: '讀不到這個專案的項目', tr_none: '這一頁沒有項目',
      dot_done: '做完了', dot_working: '進行中', dot_waiting: '等待中', dot_idle: '還沒開始', ai_unknown: '未知品牌',
      card_close: '關閉', q_add: '加一個任務', q_go: '提出', q_agree: '同意,排進去', q_proposed: '提出了,等寫這一項的 AI 估時間', q_no_ai: '這一項還沒有寫的 AI,沒有人估時間;到「組隊」指定一位',
      q_in: '排進去了', q_state_in: '已排進去', q_state_est: 'AI 估 {m} 分鐘', q_state_again: '字改過了,等 AI 重估', q_state_wait: '等 AI 估時間', q_not_est: 'AI 還沒估這一版,還不能同意',
      q_already: '已經排進去了', q_item_done: '這一項已經驗收過,不能再加任務;要加請回到討論', q_deferred: '這個小項現在是先不做,要先加回來', q_skipped: '這個小項已經略過,不能再加任務;請加到別的小項', tr_empty: '還沒做完:底下「{names}」沒有要做的任務,加任務或先不做', q_not_small: '任務只能加在小項下面', q_changed: '按下之後內容又變了;請看過再按一次', b_waiting: '等你({n})', b_running: '進行中({n})',
      b_done: '完成({n})', b_cancelled: '取消({n})', b_ai: '正在做:{list}', b_no_ai: '沒有 AI 在做', b_last: '最後更新 {at}', b_accept: '等驗收 {n} 件',
      b_agree: '等同意 {n} 件', b_guard: "等你說可以 {n} 件", b_else: '還有 {n} 件要你處理', b_unread: '讀不到有幾件在等你', b_stop: '上次停在:{st}', st_dev: '開發中', st_done: '完成',
      // FLOW 2.6.3:改過的紀錄、兩版並排(四語同 GLOSSARY ui.devflow.changes.*)
      ch_head: '改過的紀錄', ch_bad: '讀不到改過的紀錄', ch_by_you: '你', ch_by_aib: 'AIB 內建', ch_by_other: '其他來源', ch_first: '一開始的版本,{n} 格',
      ch_same: '內容沒有改', ch_added: '加了「{cell}」', ch_removed: '刪了「{cell}」', ch_moved: '移了「{cell}」的位置', ch_changed: '改了「{cell}」:{parts}', ch_other: '另一種改動,要新版 AIB 才認得',
      ch_cell: '一格', ch_p_kind: '格子種類', ch_p_other: '其他部分', ch_side: '跟前一版並排看', ch_side_close: '收起並排', ch_side_note: '這裡只能看,不能改。',
      ch_side_bad: '讀不到這兩版;收起來再打開會重讀', ch_more: '再看 {n} 版', ch_t_added: '這一版加的', ch_t_removed: '下一版刪了', ch_t_moved: '位置移了', ch_t_changed: '改了:{parts}',
      ch_default: '照預設', ch_set_other: '另一項設定,這裡不顯示內容', ch_ok_to: '成功後到「{name}」', ch_line_unread: '這一條讀不到',
      gr_s_rules_checked: '交單時 AIB 自己查，有就不收', gr_w_R1: '新增或改過的 Python 檔（R1 只用 Rust）', gr_s_rules_least: '領取單至少要寫哪幾條規範（用空格隔開）', gr_s_rules_all: '重審單要核到的規範，少一條就不收', gr_w_claim: '領取單寫的每一條', gr_w_web: '改到網頁的，再加 R19、R22、R23', tp_name: 'AIB 開發', tp_fit: '交出來的每一版都先由另一個 AI 測：Mac、故意弄壞、Windows、Linux、真的畫面，再審', tp_note: '加進來就是你的，可以改、可以刪。Mac、故意弄壞、Windows、Linux 四格，要 AIB 聽到測試是綠的才收；真的畫面還是測的 AI 說的', tp_add: '加進來', tp_from: '從 AIB 的範本加進來', tp_e_cell: '你有一格也叫「{name}」，內容不一樣。先把那一格改名，再加一次。', rbl_name_lab: '規章名字', rbl_new: '新增', rbl_copy: '複製這一種', rbl_rename: '改名', rbl_delete: '刪除這一種', rbl_undelete: '取消刪除', rbl_deleted: '已刪除', rbl_fit_fast: '小改動、急件', rbl_fit_strict: '重要、不能出錯的', rbl_fit_copied: '複製來的,還沒改過', rbl_fit_own: '自己建的', rbl_unknown: '讀不到名字', rbl_e_name: '名字重複或空白,保留舊的', rbl_e_long: '名字最多 40 字', rbl_e_builtin: '內建的三種不能刪', rbl_e_gone: '那一種已經刪了或不在了,已重新讀過', rbl_e_self: '不能換成它自己', rbl_e_name_back: '它的名字已經被別的用了:先把那一種改名', rbl_not_restored: '有 {n} 個你後來改過,沒有換回來', rbl_in_use: '還有 {p} 個專案、{i} 個項目在用。選換成哪一種:', rbl_replace_go: '換掉並刪除', rbl_replace_no: '不刪了', bf_ask: '會補審 {n} 個小項', bf_why: '審查放到了它們已經走過的位置,要補審一次;補審沒過之前不能驗收', bf_ok: '確認', bf_changed: '要補審的數目變了,請再看一次', as_lab: '照哪一種規章', as_follow: '跟上層:{name}', ta_btn: '另加規章({n})', ta_note: '只能加:接在規章後面,每一步都守;下一步才看到', ta_add: '加一條', ta_save: '存', ta_e_many: '最多 10 條', ta_plus: '+{n} 條', tk_rb: '照 {name} 第 {n} 版', a_head_person: '你審:照「怎麼試」看過每一條,對了才往下走', a_wait_first: '還要先過:{list}', a_backfill: '補審還沒過,還不能驗收', rbl_fit_from: '從 {name} 複製',
    },
    en: {
      title: 'AI Dev Flow', back: 'Back to workspace', loading: 'Loading', all: 'All projects',
      empty: 'No projects yet. Create the first one below.', newHead: 'Create a project', nameLab: 'Project name', go: 'Create', going: 'Creating',
      created: 'Created: ', st_draft: 'Draft',
      off_t: 'AI Dev Flow is switched off', off_d: 'Switch it on in Plugins to see your projects here.', off_go: 'Go to Plugins',
      unavail_t: 'AI Dev Flow cannot open right now', unpaired_t: 'This tab is not paired', unpaired_d: 'Open this page from the workspace.',
      offline_t: 'Cannot reach AIB', offline_d: 'It reads again when this tab comes back to the front.', bad_t: 'Cannot read the project list',
      e_empty: 'Enter a project name', e_long: 'A name has at most 200 characters',
      e_name: "This name can't be used: 1–200 characters, no space at either end, no control or direction characters",
      e_conflict: 'This differs from what was sent before under the same request, so nothing was created; press again',
      e_page: "Only a page opened from this computer's AIB workspace can create a project",
      e_net: 'Cannot reach AIB, so it is not known whether it was created; pressing again resends the same request and will not create two',
      e_other: 'Not created',
      open: 'Open', back_all: 'All projects', tree_empty: 'No small items yet. Add the first one below.',
      add_top: 'Add a small item', add_under: 'Add under “{name}”', add_name: 'Name', add_tests: 'How to test (one per line)', add_est: 'Expected minutes (optional)', add_go: 'Add',
      lv1: 'Small item', lv2: 'Task', lv3: 'Subtask', lv_outline: 'Outline', lv_major: 'Major item', e_not_current: 'This item is no longer part of the current breakdown; refresh and try again', q_state_old: 'This part was broken down again; please propose it anew', e_empty_item: 'There is no task under this small item yet; add one first', up: 'Up', down: 'Down', move_to: 'Move to…', top: 'Top level', under_here: 'Add under this',
      skip: 'Not now', unskip: 'Bring back', why_all: 'All its tasks are set to not now', up_aside: 'Not now, with the item above', def_ai: 'AIB Partner', back_below: 'Everything under it is set to not now; bring any one back and this comes back with it', running: 'It is working on “{cell}”; Not now asks it to stop at the next place it can, and keeps its work folder.', run_changed: 'What is being worked on has changed. This is the list now; please look again', run_new: 'New', e_last: 'At least one major item stays.', e_moved: 'This item just moved on and was read again; press once more', e_up_aside: 'The item above is also marked Not now; bring that one back first.', skip_why: 'Why not now', skip_go: 'OK', cancel: 'Cancel', skipped: 'Not now: {why}',
      tests_btn: 'How to test ({n})', line_no: 'No. {n}', del: 'Remove this one', new_lines: 'New ones (one per line)', save: 'Save', min: '{n} min',
      e_stale: 'Another page changed this first; it has been read again. Please do it once more', e_cycle: 'An item cannot go under itself or under its own items', e_deep: 'Three levels at most: this would go deeper',
      e_skipped: 'This item is already set to not now', e_line_gone: 'No. {n} is no longer there; it has been read again', e_test: 'How to test needs at least one line; no line breaks inside a line, 4000 characters in all',
      e_est: 'Expected minutes are 1–10000', e_why: 'A reason has 1–200 characters, no space at either end', e_page_act: "Only a page opened from this computer's AIB workspace can make changes",
      e_net_act: 'Cannot reach AIB, so it is not known whether it changed; pressing again resends the same request and will not change it twice', e_other_act: 'Not changed', e_tree_read: "Cannot read this project's items",
      prog_head: 'Progress', prog_empty: 'No tasks yet. Add tasks under a small item above; each is listed here with the step it is in and the time it took.',
      p_idle: 'Not started', p_working: 'Working', p_resting: 'Stopped before handing in', p_waiting: 'Waiting', p_back: 'Waiting for the AI to act', p_from_act: 'Back from a stop: work time counts from the AI’s first action', p_callback: 'Interrupted, waiting for you to call it back: restart it from the workspace and it goes on from this step',
      p_off: 'Paused (the plugin is off)', p_res: 'Waiting for resources', p_unknown: 'A state from a newer AIB', p_cell: 'At step “{cell}”', c_claim: 'Claim', c_code: 'Coding', c_review: 'Review', c_lookback: 'Look back', c_ask: 'Ask you', c_other: 'Another step', p_nocell: 'Not at any step yet',
      p_spent: '{t} spent', p_est: ' (partly estimated)', p_since: 'since {at}', p_bad: "Cannot read this task's progress", d_lt1: 'under 1 min', d_m: '{m} min', d_hm: '{h} h {m} min', d_h: '{h} h',
      t_team: 'Team', t_role: 'Role', r_write: 'Write', r_review: 'Review', r_tester: 'Test', t_brand: 'Brand', t_mode: 'Permission', t_persona: 'Persona', t_model: 'Model', t_model_def: 'Brand default',
      m_dgrs: 'Full permission', m_work: 'Sandbox dev', m_safe: 'Discuss & research', t_add: 'Add an AI', t_del: 'Remove', t_go: 'Agree, start', t_retry: 'Open again', t_rename: 'Record again',
      t_persona_pick: 'Choose a persona…', n_pick: 'Choose a persona for each one first.', t_there: 'Already there: {who}', t_there_none: 'Nobody is named yet.', t_none: 'Add at least one AI first', t_load_bad: 'Cannot read the brand or persona list', t_reload: 'Read again', t_no_brand: 'No brand can be opened now', t_no_persona: 'No persona to pick yet',
      t_done: '{ok} opened, {no} not opened', s_opening: 'Opening', s_finger: 'Waiting for your fingerprint (one per AI)', s_opened: 'Opened, recording', s_named: 'Opened',
      s_not: 'Not opened', s_unnamed: 'Opened, but not recorded on this item', n_finger: 'The fingerprint was not given, was declined or timed out', n_brand: 'This brand cannot open now (missing, not signed in or out of quota)',
      n_switch: 'This computer does not yet allow a full-permission AI to be opened from the page', n_start: 'Made but not running; check it in the workspace', n_stream: 'The fingerprint result did not arrive (the event stream is not connected); reload and try again',
      n_net: 'Cannot reach AIB, so it is not known whether it opened; opening again resends the same request and will not open a second one', n_other: 'Not opened', n_kept: 'Some tasks have a tester already and were not changed; change them in “Who tests it”', n_lower: 'Opened; name who tests at a small item or a task', n_no_test: 'Opened; nothing here is tested by another AI',
      p_you: 'Waiting for you', p_res_short: '{gb} GB of space short', p_res_unread: 'Cannot read the free space', p_you_short: 'Waited 24 hours for space, still {gb} GB short', p_you_unread: 'Waited 24 hours for space; cannot read the free space', p_recheck: 'Check again', p_recheck_bad: 'Not checked; press again',
      a_btn: 'Acceptance', a_head: 'Try each “How to test” line; tick the ones that worked', a_line: 'No. {n}: {text}', a_ok: 'Right', a_not: 'Not right', a_left: 'Not ticked yet: No. {list}', a_sep: ', ',
      a_failed: 'Which ones are not right (at least one)', a_saw: 'What you saw', a_send: 'Send “Not right”', a_need_line: 'Tick at least one line that is not right', a_need_saw: 'Write what you saw (1–2000 characters)',
      a_finger: 'Waiting for you to confirm in the owner check window', a_passed: 'Accepted', a_nowin: 'This computer cannot show the owner check window (Linux, or owner check is off), so “Right” cannot be pressed now',
      a_denied: 'Not confirmed, nothing changed; press “Right” again if you want', a_changed: 'Another done report came in after you pressed; look at it and press again', a_stream: 'The confirmation result did not arrive (the event stream is not connected); reload and try again',
      a_none: 'No done report yet, so it cannot be accepted', a_back_told: 'Sent back to {who}: No. {list}', a_back_wait: 'Sent back; waiting for {who} to come back', a_back_none: 'Sent back; no AI writes it yet: pick one under “Team”',
      a_who: 'the AI that writes it', a_sent_back_first: 'This done report was already sent back; accept the next one the AI hands in', a_deferred: 'This item, or the one above it, is set to not now, so it was not sent back; bring it back first', a_back_gone: 'Sent back; {who} is archived and will not come back: pick another AI to write it under “Team”', a_back_sending: 'Sent back; {who} has not been told yet. AIB sends it again when it starts or the plugin is turned on again', a_saw_was: 'You saw: {saw}', a_bad_read: 'Cannot read this item for acceptance',
      k_claim: 'Claim', k_done: 'Done', k_review: 'Review', k_verdict: 'Verdict', k_other: 'Ticket', k_none: 'No tickets yet', k_show: 'Show tickets', k_hide: 'Hide tickets',
      kd_checked: 'Checked by AIB', kd_said: 'AI says', kd_cannot: 'Could not check', v_pass: 'Pass', v_fail: 'Sent back',
      f_head: 'Head', f_head_now: 'Head at review', f_files: 'Files changed', f_out_of_scope: 'Out of scope', f_before_claim: 'Committed before the claim (merged back with the rest)', f_before_commits: 'Commits there before the claim that nobody reviewed (merged back with the rest)', f_test_files: 'Test files touched', f_test_runs: 'Test record', f_uncommitted: 'Uncommitted changes', f_uncommitted_v: 'Not counted (not merged back)', f_none: 'None', f_no_runs: 'No test record: cannot pass', r_red: '(last run red)', r_unclear: '(cannot tell red or green)', r_running: '(has not ended yet)', r_unheard: '(ran, result not heard: run the same one again in the foreground)', r_cut: '(printed too much, result not heard: run the same one again with “> file 2>&1”)', r_none_ran: '(no test ran at all, so it is not green)', f_runs_alone: 'Run the test command alone, without a pipe (no |, ; or &&, not in the background with &, no ! in front, not inside $( ), <( ), >( ) or backquotes, one line), then hand in the done ticket again',
      m_passed: 'Passed {n} / {need}', m_wait: 'Waiting for {n} reviewer(s)', m_back: 'Line {n} sent back {t} times: asking you', m_merge: 'Merge back', m_merged: 'Merged back (local branch only, not pushed)', m_not_ready: 'Cannot merge back yet: not enough passes, or the work changed after review', m_bad: 'Not merged: the work changed after review or would not merge; see the writing AI in the workspace', m_moved: 'Changed after review: the done ticket must be handed in again', m_now_unread: "Cannot read the writing AI's current version, so Merge back stays off", m_brings: 'It would also bring {names}, not passed yet', m_loose: '{n} commit(s) belong to no task, so nobody reviewed them: have that AI hand in (again) the task it claimed last; its done ticket will list them for review', m_waits: 'Waiting for “{name}” to pass review', m_waits_other: 'Waiting for another task to pass review', m_lacks: '“{name}” passed review without some commits that are here: ask its AI to bring them in and hand in again', m_unseen: 'Merging also brings {n} commit(s) nobody reviewed', m_rewritten: 'The writing AI rewrote reviewed commits: it must hand in the done ticket again and have it reviewed', m_base_busy: 'Not merged: the AI whose folder it merges into is busy. Press again when it stops', m_base_dirty: 'Not merged: the folder it merges into has files not committed', m_conflict: 'Not merged: both sides changed the same place. Ask the writing AI in the workspace', m_in_way: 'Not merged: the folder it merges into has files no commit holds, and they would be written over: {files}. Have that AI move them, then press again', m_not_begun: 'Not merged: the merge did not begin and the folder is unchanged. Press again', m_in_use: 'Not merged: another git is using the folder it merges into. Press again in a moment; if it stays so, have that AI look for an index.lock left in .git', m_old_git: 'Not merged: git on this computer is too old. Update it to 2.38 or later, then press again', m_rolling: 'Not merged: a rollback is running. Press again when it ends', m_nothing: 'Nothing new to merge', m_ref_moved: 'Not merged: the version kept with the done ticket no longer matches. It must be handed in again and reviewed', m_other_folder: 'Not merged: the writing AI\'s copy did not come off the folder this project uses now. Have another AI write it and hand it in again', m_no_folder: 'Not merged: could not read the folder this project uses, or where that AI\'s copy came from. Reload and try again', m_unmarked: 'It also brought {n} commit(s) nobody reviewed', m_unkept: 'This merge was not recorded: press Merge back again to record it', m_rewritten_other: 'Another AI whose work comes with it rewrote reviewed commits: that AI must hand in its done ticket again and have it reviewed', m_no: 'Not merged', m_then: 'Once all of that passes, it can merge', m_settings: 'Not merged: it changes files an AI loads as its settings, or files that run on push. Read them and merge by hand', m_half: 'The merge stopped halfway and could not be undone: the folder it merges into is stuck in a merge. Do not press again; ask the AI of that folder in the workspace', m_base_unsafe: 'Not merged: the folder it merges into has git settings AIB does not allow. Have someone check them first', m_unsure: 'Not known whether it merged: no result came back. Reload and look', m_not_here: 'This cannot be merged here: the writing AI\'s folder did not come off another AI\'s, or is gone', m_head_moved: 'Not merged back: the work changed after review; the done ticket must be handed in again and reviewed',
      rb_head: 'Flow rules', rb_cards: 'Show cards', rb_show: 'Look at it', rb_shown: 'Shown below', rb_use: 'Use it in this project', rb_in_use: 'Used by this project', rb_n_reviews: 'Reviews: {n}', rb_n_minors: 'Small items using it: {n}', rb_review: 'Review', rb_below: 'To do: {n}, rules: {m}, below', rb_back: 'Back to the flow', rb_lost: 'The rulebook has a new version now. What you had not saved is gone; please type it again.', rb_both: 'What to do and the rules are saved together', rb_fit_general: 'Most features', rb_version: 'Version {n}', rb_lang: 'Language the AI reads', rb_todo: 'To do', rb_rules: 'Rules to keep', rb_locked: 'Fixed', rb_movable: 'Movable', rb_this: 'This step', rb_every: 'Every step', rb_add_line: 'Add a line', rb_add_rule: 'Add a rule', rb_del: 'Delete', rb_up: 'Earlier', rb_down: 'Later', rb_save: 'Save', rb_add_review: '+', rb_add_review_t: 'Add a review here', rb_add_go: 'Add', rb_undo_del: 'Undo delete', rb_restore: 'Restore default', rb_undo_restore: 'Undo restore', rb_preview: 'Words the AI will read', rb_preview_note: 'Updated once saved; this is exactly what the AI gets', rb_preview_bad: 'Cannot read the words the AI will read', rb_no_review: 'If the AI goes off track it will not be sent back', rb_fixed_why: 'This is a fixed step: its content can change, but it cannot be moved or deleted', rb_range_why: 'A review can only go after “Write the plan” and before “Look back”', rb_drag: 'Drop it at the gold line; Esc to cancel', rb_saved: 'Saved as version {n}', rb_bad_read: 'Cannot read the flow rules', rb_e_line: 'Each line is 1–200 characters, no control characters', rb_e_big: 'Too big: at most 24 cells and 20 lines a cell', rb_e_key: 'A cell’s code was wrong or used twice; read again', rb_e_lang: 'That language cannot be used', rb_e_undo: 'There is no restore to undo',
      gr_head: 'Flow graph', gr_open: 'Show graph', gr_close: 'Hide graph', gr_bad: 'Cannot read the flow graph', gr_from_to: 'This round started on version {n} and now follows version {m}', gr_missing: 'Cells this round walked that this version does not have: {list}', gr_set: 'Settings', gr_next: 'What comes next', gr_ok_next: 'Done: the next cell', gr_fail: 'If it fails', gr_f_notify: 'Tell you', gr_f_retry1: 'Retry once', gr_f_retry2: 'Retry twice', gr_f_goto: 'Go back to “{name}”', gr_f_stop: 'Stop this round', gr_review_back: 'If not passed, send back to', gr_yes: 'Yes', gr_s_what: 'What to do', gr_s_question: 'What to ask you', gr_s_title: 'Title', gr_s_with_time: 'Add the time', gr_s_words: 'What to tell you', gr_s_keep_days: 'Days to keep', gr_connected: 'Connected; saved as version {n}', gr_e_kind: 'Flow rules cannot hold this kind of cell', gr_own: "Your own cells", gr_own_where: "Your own cell goes between \"Write the plan\" and \"Write the code\", or after \"Hand in the done report\" and before \"Review the result\" or \"Your review\"; with neither review, before \"Look back\".", gr_own_todo: "Change what it does under \"Your own cells\".", gr_e_own_review: "This cell asks for a review when done, which a flow cannot do yet. Turn that off and add a review cell after it.", gr_e_own_ai: "This cell names the AI that does it, which a flow cannot do yet.", gr_e_own_gone: "That cell is not there. Choose another.", gr_e_setting: 'A setting is wrong: text 1–200 characters, numbers within range', gr_e_self: 'It cannot connect back to itself', gr_e_start: 'It cannot connect into the starting cell', gr_e_range: 'The rules do not allow this place', gr_e_review: 'A failed review can only go back to an earlier cell', gr_e_retry: 'At most two retries', gr_e_stop: 'This cell cannot be set to stop the round', gr_e_nocell: 'That cell is not on this graph', gr_e_branch: 'Flow rules do not branch: done goes to the next cell only', gr_e_joined: 'The flow does not follow a written failure yet; the default is used',
      l_head: 'Look back', l_wait: 'Waiting for the AI to hand in its look back', l_pct: 'Main item {n}% done', l_moved: 'Others moved {n} task(s) since the last look back', l_adjust: 'Change:', l_sugg: 'Suggestions:', l_no_sugg: 'No suggestions', l_read: 'Messages handled:', l_summary: 'Summary:', l_ok: 'Handed in: it can take the next task', l_partial: 'Some messages were not closed (they changed meanwhile); waiting for the AI to hand in the rest', l_bad: 'Cannot read the look back',
      // 乙段 3.4 其餘:卡在資源上
      res_head: 'Waiting on resources', h_label: 'This computer\'s heat', h_normal: 'Normal', h_warm: 'Warm',
      h_hot: 'Hot', h_very_hot: 'Very hot', h_danger: 'Danger', h_none: 'No level read',
      h_stop: 'Nobody gets a turn; at most about 10 minutes after it cools', h_cannot: 'Cannot check (the heat guard is not running)', h_unsupported: 'Cannot check (this system reports no heat)', h_others: 'Other computers: cannot check',
      q_counted: 'Counts only work that goes through AIB; only Claude AIs are seen', q_build: 'Build queue ({host})', q_merge: 'Merge queue', q_local: 'this computer',
      q_holder: 'In use: {task} ({min} min)', q_free: 'Free', q_stop_asked: 'Asked to stop at its next stopping point', q_wait: '{task}: {n} ahead, waited {min} min',
      q_why_heat: 'Waiting to cool', q_urgent_mark: 'Urgent', q_median: 'About {min} min a turn', q_urgent: 'Mark urgent',
      q_urgent_confirm: 'Marking it urgent asks the one using it to stop at its next stopping point; nothing is deleted. Go ahead?', q_said: 'AI says: {text}', q_asked: 'Waited 30 minutes: what now?', q_wait_more: 'Keep waiting',
      q_other_host: 'Another computer', q_clean: 'What to clean', q_other_host_later: 'Noted; moving to another computer comes in the second version', q_none: 'No queues now',
      q_other_task: 'Another project\'s task', bypass_head: 'Builds run without a place in a queue', bypass_row: '{ai}: {what} ({at})', bypass_cargo_build: 'cargo build',
      bypass_cargo_test: 'cargo test', bypass_cargo_clippy: 'cargo clippy', bypass_cargo_check: 'cargo check', bypass_npm_build: 'npm build',
      bypass_ssh_cargo: 'cargo on another computer through ssh', co_head: 'AIs that may mark urgent', co_none: 'No AI on this project yet', co_save: 'Save',
      co_ai: 'The AI on “{task}”', co_other: 'Another AI', c_head: 'What can be cleaned in {ai}\'s own folder', c_none: 'Nothing to clean',
      c_row: '{name}: {size}', c_busy: 'In use by a program; not cleaned', c_branches: 'Branches and packs go their own way: the space comes back 7 days later',
      c_go: 'Clean', c_confirm: '“Clean” deletes these now: they can all be rebuilt, nothing else is touched', c_done: 'Freed {size}', c_expired: 'The list is out of date (over 10 minutes or used); list again',
      c_changed: 'The folder is not the one listed; nothing cleaned. List again', c_refused: 'This folder cannot be cleaned (not this AI\'s own work folder)', c_gb: '{n} GB', c_mb: '{n} MB',
      // 3.4.5 held long
      q_held_long: 'Held long', q_letgo: 'Let it go', q_letgo_confirm: 'Let {ai}\'s turn go? Its AI is not stopped', q_letgo_moved: 'That turn has already moved on', q_letgo_not_held: 'That turn is not marked held long', q_letgo_who: 'Only a coordinating AI or this page can let it go',
      letgo_head: 'Turns let go', letgo_row: '{ai}: let go by {by} ({at})', letgo_by_page: 'you',
      r_cleaned: 'cleaned', r_partly: 'partly cleaned (links, other disks, too deep left)', r_busy: 'in use; not cleaned', r_missing: 'already gone',
      e_res: 'Cannot read the resources',
      // FLOW 3.3.1、3.3.5、3.3.6:左邊的樹、加一個任務、全部專案
      cd_acts: 'What you can do here', tr_head: 'Items', tr_running: 'Running ({n})', tr_done: 'Done ({n})', tr_cancelled: 'Cancelled ({n})', tr_open: 'Expand', tr_close: 'Collapse',
      tr_prog: '{done} / {total} done', tr_all: 'Whole project: {done} / {total} done', tr_fold: 'Fold', tr_unfold: 'Open project items', tr_bad: 'Cannot read this project’s items', tr_none: 'Nothing on this tab',
      dot_done: 'Done', dot_working: 'In progress', dot_waiting: 'Waiting', dot_idle: 'Not started', ai_unknown: 'Unknown brand',
      card_close: 'Close', q_add: 'Add a task', q_go: 'Propose', q_agree: 'Agree, schedule it', q_proposed: 'Proposed; waiting for the AI writing this item to estimate the time', q_no_ai: 'No AI writes this item yet, so nobody estimates; pick one under “Team”',
      q_in: 'Scheduled', q_state_in: 'Scheduled', q_state_est: 'AI estimates {m} min', q_state_again: 'Wording changed; waiting for the AI to estimate again', q_state_wait: 'Waiting for the AI’s estimate', q_not_est: 'The AI has not estimated this version yet, so it cannot be agreed',
      q_already: 'Already scheduled', q_item_done: 'This item is already accepted and takes no new task; go back to the discussion to add one', q_deferred: 'This small item is set to not now; bring it back first', q_skipped: 'This small item was skipped and takes no new task; add it to another small item', tr_empty: 'Not done yet: “{names}” under it has no task to do; add one or set it to not now', q_not_small: 'A task can only go under a small item', q_changed: 'It changed after you pressed; look again and press once more', b_waiting: 'Waiting for you ({n})', b_running: 'In progress ({n})',
      b_done: 'Done ({n})', b_cancelled: 'Cancelled ({n})', b_ai: 'Working now: {list}', b_no_ai: 'No AI working', b_last: 'Last update {at}', b_accept: '{n} to accept',
      b_agree: '{n} to agree', b_guard: "{n} waiting for your yes", b_else: '{n} more for you to do', b_unread: 'How many wait for you could not be read', b_stop: 'Last stopped at: {st}', st_dev: 'In development', st_done: 'Done',
      // FLOW 2.6.3:改過的紀錄、兩版並排(四語同 GLOSSARY ui.devflow.changes.*)
      ch_head: 'What was changed', ch_bad: 'Cannot read what was changed', ch_by_you: 'You', ch_by_aib: 'Built into AIB', ch_by_other: 'Another source', ch_first: 'The first version, {n} cells',
      ch_same: 'Nothing in it changed', ch_added: 'Added “{cell}”', ch_removed: 'Deleted “{cell}”', ch_moved: 'Moved “{cell}”', ch_changed: 'Changed “{cell}”: {parts}', ch_other: 'Another kind of change that a newer AIB can read',
      ch_cell: 'a cell', ch_p_kind: 'kind of cell', ch_p_other: 'another part', ch_side: 'Compare with the version before', ch_side_close: 'Close the comparison', ch_side_note: 'For reading only; nothing can be changed here.',
      ch_side_bad: 'Cannot read these two versions; close and open again to read them again', ch_more: 'Show {n} more versions', ch_t_added: 'Added in this version', ch_t_removed: 'Deleted in the next version', ch_t_moved: 'Moved', ch_t_changed: 'Changed: {parts}',
      ch_default: 'As the default', ch_set_other: 'Another setting; its value is not shown here', ch_ok_to: 'When done, go to “{name}”', ch_line_unread: 'This line cannot be read',
      gr_s_rules_checked: 'AIB checks this at hand-in, and refuses it', gr_w_R1: 'Python files added or changed (R1: Rust only)', gr_s_rules_least: 'Rules a claim names at least (a space between)', gr_s_rules_all: 'Rules a review has to name, refused if one is missing', gr_w_claim: 'Every rule the claim names', gr_w_web: 'For web pages, also R19, R22, R23', tp_name: 'AIB development', tp_fit: 'Every version handed in is tested by another AI first: Mac, broken on purpose, Windows, Linux, the real screen; then reviewed', tp_note: 'Once added it is yours to change or delete. The Mac, broken-on-purpose, Windows and Linux cells are taken only once AIB hears the tests green; the real screen is still what the testing AI says', tp_add: 'Add it', tp_from: 'Added from AIB\'s template', tp_e_cell: 'You have a cell called “{name}” with other words. Rename it, then add again.', rbl_name_lab: 'Rules name', rbl_new: 'New', rbl_copy: 'Copy this one', rbl_rename: 'Rename', rbl_delete: 'Delete this one', rbl_undelete: 'Undo delete', rbl_deleted: 'Deleted', rbl_fit_fast: 'Small, urgent changes', rbl_fit_strict: 'Important work that must not go wrong', rbl_fit_copied: 'A copy, not changed yet', rbl_fit_own: 'Your own', rbl_unknown: 'Name not readable', rbl_e_name: 'That name is taken or blank; the old one stays', rbl_e_long: 'A name has at most 40 characters', rbl_e_builtin: 'The three built-in ones cannot be deleted', rbl_e_gone: 'That one is deleted or gone; read again', rbl_e_self: 'It cannot be replaced by itself', rbl_e_name_back: 'Its name is used by another now: rename that one first', rbl_not_restored: '{n} you changed later were left as they are', rbl_in_use: 'Still used by {p} project(s) and {i} item(s). Choose what they use instead:', rbl_replace_go: 'Replace and delete', rbl_replace_no: 'Keep it', bf_ask: '{n} small item(s) will be reviewed again', bf_why: 'A review now sits where they already passed, so each is reviewed once more; no acceptance until it passes', bf_ok: 'Confirm', bf_changed: 'The count to review again changed; look again', as_lab: 'Which rules', as_follow: 'Same as above: {name}', ta_btn: 'Extra rules ({n})', ta_note: 'Add only: they come after the rules and hold at every step; seen from the next step', ta_add: 'Add one', ta_save: 'Save', ta_e_many: 'At most 10', ta_plus: '+{n} rule(s)', tk_rb: 'Follows {name} version {n}', a_head_person: 'Your review: go through each “How to test” line; it moves on only once you say right', a_wait_first: 'These must pass first: {list}', a_backfill: 'The extra review has not passed; no acceptance yet', rbl_fit_from: 'Copied from {name}',
    },
    ja: {
      title: 'AI 開発フロー', back: 'ワークスペースに戻る', loading: '読み込み中', all: 'すべてのプロジェクト',
      empty: 'プロジェクトはまだありません。下で最初の一つを作成してください。', newHead: 'プロジェクトを作成', nameLab: 'プロジェクト名', go: '作成', going: '作成中',
      created: '作成しました:', st_draft: '下書き',
      off_t: 'AI 開発フローはオフです', off_d: '拡張ページでオンにすると、ここにプロジェクトが表示されます。', off_go: '拡張ページへ',
      unavail_t: 'AI 開発フローを今は開けません', unpaired_t: 'このタブはまだペアリングされていません', unpaired_d: 'ワークスペースからこのページを開いてください。',
      offline_t: 'AIB に接続できません', offline_d: 'このタブが前面に戻ると読み直します。', bad_t: 'プロジェクト一覧を読み込めません',
      e_empty: 'プロジェクト名を入力してください', e_long: '名前は 200 文字までです',
      e_name: 'この名前は使えません:1〜200 文字、前後に空白なし、制御文字や方向制御文字なし',
      e_conflict: '同じ送信として先に送った内容と違うため作成しませんでした。もう一度押してください',
      e_page: 'このコンピューターの AIB ワークスペースから開いたページだけがプロジェクトを作成できます',
      e_net: 'AIB に接続できず、作成されたか分かりません。もう一度押すと同じ送信をやり直し、二つは作られません',
      e_other: '作成されませんでした',
      open: '開く', back_all: 'すべてのプロジェクト', tree_empty: '小項目はまだありません。下で最初の一つを追加してください。',
      add_top: '小項目を追加', add_under: '「{name}」の下に追加', add_name: '名前', add_tests: '試し方(1 行に 1 つ)', add_est: '見込み時間・分(省略可)', add_go: '追加',
      lv1: '小項目', lv2: 'タスク', lv3: 'サブタスク', lv_outline: '総綱', lv_major: '大項目', e_not_current: 'この項目は今の分解に含まれていません。再読み込みしてもう一度お試しください', q_state_old: 'この項目は分解し直されました。もう一度提案してください', e_empty_item: 'この小項目にはまだタスクがありません。先にタスクを追加してください', up: '上へ', down: '下へ', move_to: '移動先…', top: '最上位', under_here: 'この下に追加',
      skip: '後回し', unskip: '戻す', why_all: 'タスクがすべて後回し', up_aside: '上の項目と一緒に後回し', def_ai: 'AIB パートナー', back_below: 'この下はすべて後回しです。どれか 1 つを戻すと、これも一緒に戻ります', running: '「{cell}」を作業中です。後回しにすると、次に止められるところで止めるよう頼みます。作業フォルダは残ります。', run_changed: '作業中の内容が変わりました。今の一覧です。もう一度確認してください', run_new: '新規', e_last: '大項目は少なくとも 1 つ残します。', e_moved: 'この項目がちょうど動いたため、読み直しました。もう一度押してください', e_up_aside: '上の項目も後回しになっています。先に上を戻してください。', skip_why: '後回しにする理由', skip_go: '決定', cancel: 'キャンセル', skipped: '後回し:{why}',
      tests_btn: '試し方({n} 件)', line_no: '第 {n} 項', del: 'この項を削除', new_lines: '追加する項(1 行に 1 つ)', save: '保存', min: '{n} 分',
      e_stale: '別のページが先に変更しました。読み直したので、もう一度操作してください', e_cycle: '自分自身や自分の下には移動できません', e_deep: '最大 3 階層です。この操作では超えてしまいます',
      e_skipped: 'この項目はすでに後回しです', e_line_gone: '第 {n} 項はもうありません。読み直しました', e_test: '試し方は 1 項以上、各項は改行なし、合計 4000 文字までです',
      e_est: '見込み時間は 1〜10000 分です', e_why: '理由は 1〜200 文字、前後に空白なしです', e_page_act: 'このコンピューターの AIB ワークスペースから開いたページだけが変更できます',
      e_net_act: 'AIB に接続できず、変更されたか分かりません。もう一度押すと同じ送信をやり直し、二重には変更されません', e_other_act: '変更されませんでした', e_tree_read: 'このプロジェクトの項目を読み込めません',
      prog_head: '進捗', prog_empty: 'タスクはまだありません。上の小項目の下にタスクを追加すると、どのステップにいるか、どれだけ時間がかかったかがここに並びます。',
      p_idle: '未着手', p_working: '作業中', p_resting: '提出しないまま止まっています', p_waiting: '待機中', p_back: 'AI の動作待ち', p_from_act: '復帰後の作業時間は、AI の最初の動作から数えます', p_callback: '中断、呼び戻し待ち:ワークスペースから再起動すると、このステップから続けます',
      p_off: '一時停止中(拡張がオフ)', p_res: 'リソース待ち', p_unknown: '新しい AIB の状態', p_cell: 'ステップ「{cell}」', c_claim: '着手', c_code: 'コーディング', c_review: 'レビュー', c_lookback: '振り返り', c_ask: 'あなたに聞く', c_other: 'その他のステップ', p_nocell: 'まだどのステップにも入っていません',
      p_spent: '{t} 経過', p_est: '(推定を含む)', p_since: '{at} から', p_bad: 'このタスクの進捗を読み込めません', d_lt1: '1 分未満', d_m: '{m} 分', d_hm: '{h} 時間 {m} 分', d_h: '{h} 時間',
      t_team: 'チーム編成', t_role: '役割', r_write: '書く', r_review: 'レビュー', r_tester: 'テスト', t_brand: 'ブランド', t_mode: '権限', t_persona: 'ペルソナ', t_model: 'モデル', t_model_def: 'ブランドの既定',
      m_dgrs: 'フル権限', m_work: 'サンドボックス開発', m_safe: '議論・調査', t_add: 'AI を一人追加', t_del: '外す', t_go: '同意して開始', t_retry: 'もう一度開く', t_rename: 'もう一度記録',
      t_persona_pick: '人格を選ぶ…', n_pick: '先に全員の人格を選んでください。', t_there: 'すでにいる AI:{who}', t_there_none: 'まだ誰も割り当てられていません。', t_none: '先に AI を一人以上追加してください', t_load_bad: 'ブランドまたはペルソナの一覧を読み込めません', t_reload: '読み直す', t_no_brand: '今開けるブランドがありません', t_no_persona: '選べるペルソナがまだありません',
      t_done: '{ok} 人を開きました、{no} 人は開いていません', s_opening: '開いています', s_finger: '指紋待ち(一人に一回)', s_opened: '開きました。記録中', s_named: '開きました',
      s_not: '開いていません', s_unnamed: '開きましたが、この項目に記録されていません', n_finger: '指紋が押されなかった、拒否された、または時間切れです', n_brand: 'このブランドは今開けません(ない、サインインしていない、または上限)',
      n_switch: 'このコンピューターはまだページからフル権限の AI を開くことを許可していません', n_start: '作成されましたが動いていません。ワークスペースで確認してください', n_stream: '指紋の結果が届きません(イベントストリーム未接続)。再読み込みしてやり直してください',
      n_net: 'AIB に接続できず、開いたか分かりません。もう一度開くと同じ送信をやり直し、二人目は開きません', n_other: '開けませんでした', n_kept: 'すでにテスト担当がいるタスクは変えていません。変えるときは「だれがテストするか」で', n_lower: '開きました。テスト担当は小項目かタスクで指定してください', n_no_test: '開きました。ここには別の AI がテストするマスがありません',
      p_you: 'あなたの操作待ち', p_res_short: '空き容量があと {gb} GB 足りません', p_res_unread: '空き容量を読み取れません', p_you_short: '空き容量を 24 時間待ちました。あと {gb} GB 足りません', p_you_unread: '空き容量を 24 時間待ちました。空き容量を読み取れません', p_recheck: 'もう一度確認', p_recheck_bad: '確認できませんでした。もう一度押してください',
      a_btn: '受け入れ確認', a_head: '「試し方」を一項ずつ試し、問題なかったものにチェック', a_line: '第 {n} 項:{text}', a_ok: '合格', a_not: '不合格', a_left: 'まだチェックしていない:第 {list} 項', a_sep: '、',
      a_failed: 'どれが不合格か(1 項以上)', a_saw: '見えたこと', a_send: '「不合格」を送る', a_need_line: '不合格の項を 1 つ以上チェックしてください', a_need_saw: '見えたことを書いてください(1〜2000 文字)',
      a_finger: '本人確認の画面で押すのを待っています', a_passed: '受け入れました', a_nowin: 'このコンピューターでは本人確認の画面を出せません(Linux、または本人確認がオフ)。今は「合格」を押せません',
      a_denied: '確認されなかったので何も変わっていません。必要ならもう一度「合格」を押してください', a_changed: '押した後に完了報告がもう一枚出されました。確認してもう一度押してください', a_stream: '確認結果が届きません(イベントストリーム未接続)。再読み込みしてやり直してください',
      a_none: 'まだ完了報告がないので受け入れ確認できません', a_back_told: '{who} に差し戻しました:第 {list} 項', a_back_wait: '差し戻しました。{who} の復帰待ち', a_back_none: '差し戻しました。書く AI がまだいません。「チーム編成」で選んでください',
      a_who: '書いている AI', a_sent_back_first: 'この完了報告はすでに差し戻しました。AI が出す次の完了報告で受け入れ確認してください', a_deferred: 'この項目か上の項目が後回しになっているため、差し戻しは記録されませんでした。先に戻してください', a_back_gone: '差し戻しました。{who} はアーカイブ済みで戻りません。「チーム編成」で書く AI を選び直してください', a_back_sending: '差し戻しました。{who} にはまだ届いていません。AIB の次回起動時かプラグインを再びオンにしたときに送り直します', a_saw_was: '見えたこと:{saw}', a_bad_read: 'この項目の受け入れ情報を読み込めません',
      k_claim: '受け取り票', k_done: '完了票', k_review: 'レビュー票', k_verdict: '検収', k_other: '票', k_none: 'まだ票がありません', k_show: '票を見る', k_hide: '票を閉じる',
      kd_checked: 'AIB 確認済み', kd_said: 'AI の申告', kd_cannot: '確認できません', v_pass: '合格', v_fail: '差し戻し',
      f_head: 'ヘッド', f_head_now: 'レビュー時のヘッド', f_files: '変更したファイル', f_out_of_scope: '範囲外', f_before_claim: '受け取り前にコミットされたファイル(一緒にマージされます)', f_before_commits: '受け取り前からあり、レビューされていないコミット(一緒にマージされます)', f_test_files: '触れたテストファイル', f_test_runs: 'テスト記録', f_uncommitted: '未コミットの変更', f_uncommitted_v: '数えません(マージに含まれません)', f_none: 'なし', f_no_runs: 'テスト記録がありません。合格にできません', r_red: '(最後の実行は赤)', r_unclear: '(赤か緑か分かりません)', r_running: '（まだ終わっていません）', r_unheard: '（実行済み・結果を受け取れず：同じものを前面で再実行）', r_cut: '（出力が長すぎて結果を受け取れず：同じものに「> ファイル 2>&1」を付けて再実行）', r_none_ran: '（テストが 1 件も実行されず、緑とは数えません）', f_runs_alone: 'テストのコマンドだけを、パイプにつながずに(|、;、&& なし、& でバックグラウンドにせず、前に ! を付けず、$( )、<( )、>( ) やバッククォートで囲まず、1 行で)実行してから、完了票を出し直してください',
      m_passed: '合格 {n} / {need}', m_wait: 'あと {n} 人のレビュー待ち', m_back: '{n} 番が {t} 回差し戻されました。確認してください', m_merge: 'マージする', m_merged: 'マージしました(ローカルのブランチのみ、プッシュしていません)', m_not_ready: 'まだマージできません:合格が足りないか、レビュー後に変更されました', m_bad: 'マージできませんでした:レビュー後に変更されたか、マージできません。ワークスペースで書いた AI を確認してください', m_moved: 'レビュー後に変更されました。完了票を出し直す必要があります', m_now_unread: '書いた AI の今の版が読めないため、まだマージできません', m_brings: 'まだレビューに通っていない {names} も一緒に入ります', m_loose: 'どのタスクにも属さないコミットが {n} 個あり、レビューされていません:その AI が最後に受けたタスクの完了票を出す(出し直す)と、票に載ってレビューされます', m_waits: '「{name}」のレビュー待ち', m_waits_other: '別のタスクのレビュー待ち', m_lacks: '「{name}」のレビュー済みの版には、ここにあるコミットの一部が入っていません。担当の AI に取り込んでもらい、もう一度提出してください', m_unseen: 'レビューされていないコミット {n} 個も一緒に入ります', m_rewritten: '書いた AI がレビュー済みのコミットを書き換えました:完了票を出し直してレビューを受けてください', m_base_busy: 'マージしませんでした:マージ先の AI が作業中です。終わってからもう一度押してください', m_base_dirty: 'マージしませんでした:マージ先のフォルダーにコミットしていないファイルがあります', m_conflict: 'マージしませんでした:両方が同じ場所を変更しています。ワークスペースで書いた AI に対応を頼んでください', m_in_way: 'マージしませんでした:マージ先のフォルダーに、どのコミットにもないファイルがあり、上書きされます:{files}。その AI に移動してもらってから、もう一度押してください', m_not_begun: 'マージしませんでした:マージは始まらず、フォルダーは変わっていません。もう一度押してください', m_in_use: 'マージしませんでした:別の git がマージ先のフォルダーを使っています。少し待ってもう一度押してください。続くときは、.git に index.lock が残っていないか、その AI に見てもらってください', m_old_git: 'マージしませんでした:このコンピューターの git が古すぎます。2.38 以降に更新してから、もう一度押してください', m_rolling: 'マージしませんでした:取り消しの実行中です。終わってからもう一度押してください', m_nothing: '新しくマージするものはありません', m_ref_moved: 'マージしませんでした:完了票に残した版と一致しません。完了票を出し直してレビューを受けてください', m_other_folder: 'マージしませんでした:書いた AI のコードは、このプロジェクトが今使っているフォルダーから分けたものではありません。別の AI に書いてもらい、もう一度提出してください', m_no_folder: 'マージしませんでした:このプロジェクトのフォルダー、またはその AI のコードの分岐元を読み取れませんでした。再読み込みしてもう一度試してください', m_unmarked: 'レビューされていないコミットが {n} 個、一緒に入りました', m_unkept: '今回のマージは記録されていません。もう一度「マージする」を押すと記録します', m_rewritten_other: '一緒に入る別の AI がレビュー済みのコミットを書き換えました:その AI が完了票を出し直してレビューを受けてください', m_no: 'マージしませんでした', m_then: 'すべてレビューに通ればマージできます', m_settings: 'マージしませんでした:AI の設定ファイルか、プッシュ後に自動で動くファイルが変わっています。内容を読んでから手動でマージしてください', m_half: 'マージが途中で止まり、元に戻せませんでした:マージ先のフォルダーはマージ中のままです。もう押さずに、ワークスペースでそのフォルダーの AI に対応を頼んでください', m_base_unsafe: 'マージしませんでした:マージ先のフォルダーの git 設定に AIB が許可しない項目があります。先に確認してください', m_unsure: 'マージできたか分かりません:結果が返ってきませんでした。再読み込みして確認してください', m_not_here: 'これはここではマージできません:書いた AI のフォルダーは別の AI のものから分けたものではないか、もうありません', m_head_moved: 'マージしませんでした:レビュー後に変更されました。完了票を出し直してからレビューを受けてください',
      rb_head: 'フロー規則', rb_cards: 'カードで見る', rb_show: '見る', rb_shown: '下に表示中', rb_use: 'このプロジェクトで使う', rb_in_use: 'このプロジェクトで使用中', rb_n_reviews: 'レビュー {n} マス', rb_n_minors: '小項目 {n} 件で使用', rb_review: 'レビュー', rb_below: 'やること {n} 件・規則 {m} 件は下にあります', rb_back: 'フローに戻る', rb_lost: '規則が新しい版になりました。保存していなかった文字は残っていません。もう一度入力してください。', rb_both: 'やることと守る規則は一緒に保存されます', rb_fit_general: 'ほとんどの機能', rb_version: '第 {n} 版', rb_lang: 'AI が読む言語', rb_todo: 'やること', rb_rules: '守る規則', rb_locked: '固定', rb_movable: '移動可', rb_this: 'このステップ', rb_every: 'すべてのステップ', rb_add_line: '1 行追加', rb_add_rule: '規則を追加', rb_del: '削除', rb_up: '前へ', rb_down: '後へ', rb_save: '保存', rb_add_review: '+', rb_add_review_t: 'ここにレビューを追加', rb_add_go: '追加', rb_undo_del: '削除を取り消す', rb_restore: '初期状態に戻す', rb_undo_restore: '戻したのを取り消す', rb_preview: 'AI が読む文', rb_preview_note: '保存すると更新されます。AI が受け取るのはこの文です', rb_preview_bad: 'AI が読む文を読み込めません', rb_no_review: 'AI がずれても差し戻されません', rb_fixed_why: 'これは固定のステップです。内容は変えられますが、移動や削除はできません', rb_range_why: 'レビューは「やり方を書く」の後、「振り返る」の前にしか置けません', rb_drag: '金色の線の位置で放してください。Esc で取り消し', rb_saved: '第 {n} 版として保存しました', rb_bad_read: 'フロー規則を読み込めません', rb_e_line: '1 行は 1〜200 文字、制御文字は使えません', rb_e_big: '大きすぎます:最大 24 マス、1 マス 20 行まで', rb_e_key: 'マスのコードが正しくないか重複しています。読み直しました', rb_e_lang: 'その言語は使えません', rb_e_undo: '取り消せる「初期状態に戻す」がありません',
      gr_head: 'フロー図', gr_open: '図を見る', gr_close: '図を閉じる', gr_bad: 'フロー図を読み込めません', gr_from_to: 'この回は第 {n} 版で始まり、今は第 {m} 版に従っています', gr_missing: 'この回で通ったが、この版にないマス:{list}', gr_set: '設定', gr_next: '次へ', gr_ok_next: '成功:次のマスへ', gr_fail: '失敗したら', gr_f_notify: 'あなたに知らせる', gr_f_retry1: '1 回やり直す', gr_f_retry2: '2 回やり直す', gr_f_goto: '「{name}」に戻す', gr_f_stop: 'この回を止める', gr_review_back: '不合格なら戻す先', gr_yes: 'する', gr_s_what: 'やること', gr_s_question: 'あなたへの質問', gr_s_title: 'タイトル', gr_s_with_time: '時刻を書く', gr_s_words: '知らせる内容', gr_s_keep_days: '残す日数', gr_connected: 'つなぎました。第 {n} 版として保存しました', gr_e_kind: 'フロー規則にはこの種類のマスを置けません', gr_own: "自分のマス", gr_own_where: "自分のマスは「やり方を書く」と「コードを書く」の間、または「完了票を出す」の後で「成果のレビュー」か「あなたのレビュー」の前に置けます。どちらのレビューもないときは「振り返る」の前です。", gr_own_todo: "やることは「自分で作るマス」で変更します。", gr_e_own_review: "このマスは「終わったらレビュー」がオンで、まだフローに置けません。オフにして、別にレビューのマスを追加してください。", gr_e_own_ai: "このマスは担当の AI を指定しているため、まだフローに置けません。", gr_e_own_gone: "そのマスが見つかりません。選び直してください。", gr_e_setting: '設定の値が正しくありません:文字は 1〜200、数字は範囲内', gr_e_self: '自分自身にはつなげません', gr_e_start: '最初のマスにはつなげません', gr_e_range: '規則でこの位置にはつなげません', gr_e_review: 'レビュー不合格は前のマスに戻すだけです', gr_e_retry: 'やり直しは最大 2 回です', gr_e_stop: 'このマスには「この回を止める」を設定できません', gr_e_nocell: 'つなぐ先のマスがこの図にありません', gr_e_branch: 'フロー規則は分岐しません。成功は次のマスだけです', gr_e_joined: 'フローはここに書いた失敗の行き先にまだ従いません。既定のままです',
      l_head: '振り返り', l_wait: 'AI の振り返りを待っています', l_pct: 'メイン項目 {n}% 完了', l_moved: '前回の振り返り以降、ほかの AI が {n} 件のタスクを進めました', l_adjust: '調整:', l_sugg: '提案:', l_no_sugg: '提案なし', l_read: 'メッセージの対応:', l_summary: 'まとめ:', l_ok: '提出済み。次のタスクに進めます', l_partial: '閉じられなかったメッセージがあります(提出中に変わりました)。AI の追加提出を待っています', l_bad: '振り返りを読めません',
      // 乙段 3.4 其餘:卡在資源上
      res_head: 'リソース待ち', h_label: 'このコンピューターの熱', h_normal: '正常', h_warm: 'やや熱い',
      h_hot: '過熱', h_very_hot: 'とても熱い', h_danger: '危険', h_none: 'レベルを読めない',
      h_stop: '誰にも順番が来ません。冷えてから最大約 10 分で順番が来ます', h_cannot: '確認できない(熱の保護が動いていない)', h_unsupported: '確認できない(このシステムは熱を報告しない)', h_others: '他のコンピューター:確認できない',
      q_counted: 'AIB を通る作業だけを数え、見えるのは Claude の AI だけ', q_build: 'ビルド待ち({host})', q_merge: 'マージ待ち', q_local: 'このコンピューター',
      q_holder: '使用中:{task}({min} 分)', q_free: '空き', q_stop_asked: '次の区切りで止まるよう依頼済み', q_wait: '{task}:前に {n} 件、{min} 分待ち',
      q_why_heat: '冷えるのを待つ', q_urgent_mark: '急ぎ', q_median: '1 回およそ {min} 分', q_urgent: '急ぎにする',
      q_urgent_confirm: '急ぎにすると、使用中の AI に次の区切りで止まるよう頼みます。何も削除しません。よろしいですか?', q_said: 'AI の主張:{text}', q_asked: '30 分待ちました。どうしますか?', q_wait_more: '待ち続ける',
      q_other_host: '別のコンピューター', q_clean: '何を消すか', q_other_host_later: '記録しました。別のコンピューターへの移動は第 2 版で対応します', q_none: '今は順番待ちなし',
      q_other_task: '別のプロジェクトのタスク', bypass_head: '順番を取らずに走ったビルド', bypass_row: '{ai}:{what}({at})', bypass_cargo_build: 'cargo ビルド',
      bypass_cargo_test: 'cargo テスト', bypass_cargo_clippy: 'cargo clippy チェック', bypass_cargo_check: 'cargo check チェック', bypass_npm_build: 'npm ビルド',
      bypass_ssh_cargo: 'ssh 経由で別のコンピューターの cargo', co_head: '急ぎにできる AI', co_none: 'このプロジェクトにはまだ AI がいません', co_save: '保存',
      co_ai: '「{task}」の AI', co_other: '別の AI', c_head: '{ai} 自身のフォルダーで消せるもの', c_none: '消せるものはありません',
      c_row: '{name}:{size}', c_busy: 'プログラムが使用中のため消しません', c_branches: 'ブランチとパックは別の手順:削除予定から 7 日後に空きます',
      c_go: '消す', c_confirm: '「消す」でこれらを今消します。どれも作り直せ、ほかのファイルには触れません', c_done: '{size} 空きました', c_expired: 'リストが古くなりました(10 分超過か使用済み)。もう一度出してください',
      c_changed: 'フォルダーがリストの時と違うため消していません。もう一度出してください', c_refused: 'このフォルダーは消せません(この AI 自身の作業フォルダーではない)', c_gb: '{n} GB', c_mb: '{n} MB',
      // 3.4.5 長く使用中
      q_held_long: '長く使用中', q_letgo: '手放させる', q_letgo_confirm: '{ai} の番を手放させますか?その AI は止まりません', q_letgo_moved: 'この番はもう別の AI に移りました', q_letgo_not_held: 'この番は長く使用中になっていません', q_letgo_who: '手放させられるのは取りまとめ役の AI かこのページだけです',
      letgo_head: '手放された番', letgo_row: '{ai}:{by} が手放させました({at})', letgo_by_page: 'あなた',
      r_cleaned: '消しました', r_partly: '一部だけ消しました(リンク、別ディスク、深すぎるものは残す)', r_busy: '使用中のため消していません', r_missing: 'もうありません',
      e_res: 'リソースの状態を読めません',
      // FLOW 3.3.1、3.3.5、3.3.6:左邊的樹、加一個任務、全部專案
      cd_acts: 'この項目でできること', tr_head: '項目', tr_running: '進行中({n})', tr_done: '完了({n})', tr_cancelled: '取り消し({n})', tr_open: '開く', tr_close: '閉じる',
      tr_prog: '完了 {done} / {total}', tr_all: 'プロジェクト全体 完了 {done} / {total}', tr_fold: 'たたむ', tr_unfold: 'プロジェクト項目を開く', tr_bad: 'このプロジェクトの項目を読めません', tr_none: 'このタブには項目がありません',
      dot_done: '完了', dot_working: '進行中', dot_waiting: '待機中', dot_idle: '未着手', ai_unknown: '不明なブランド',
      card_close: '閉じる', q_add: 'タスクを追加', q_go: '提案する', q_agree: '同意して組み込む', q_proposed: '提案しました。この項目を書く AI の見積もりを待っています', q_no_ai: 'この項目を書く AI がまだいないため、見積もる人がいません。「チーム」で指定してください',
      q_in: '組み込みました', q_state_in: '組み込み済み', q_state_est: 'AI の見積もり {m} 分', q_state_again: '文言が変わりました。AI の再見積もり待ち', q_state_wait: 'AI の見積もり待ち', q_not_est: 'AI がこの版をまだ見積もっていないため、同意できません',
      q_already: 'すでに組み込まれています', q_item_done: 'この項目は検収済みのため、タスクを追加できません。追加するには議論に戻ってください', q_deferred: 'この小項目は後回しになっています。先に戻してください', q_skipped: 'この小項目はスキップ済みのため、タスクを追加できません。別の小項目に追加してください', tr_empty: 'まだ完了していません:「{names}」にやるタスクがありません。追加するか後回しにしてください', q_not_small: 'タスクは小項目の下にだけ追加できます', q_changed: '押した後に内容が変わりました。確認してからもう一度押してください', b_waiting: 'あなた待ち({n})', b_running: '進行中({n})',
      b_done: '完了({n})', b_cancelled: '取り消し({n})', b_ai: '作業中:{list}', b_no_ai: '作業中の AI はいません', b_last: '最終更新 {at}', b_accept: '検収待ち {n} 件',
      b_agree: '同意待ち {n} 件', b_guard: "あなたの了承待ち {n} 件", b_else: 'ほかに {n} 件の対応待ち', b_unread: '対応待ちの件数を読み取れません', b_stop: '前回の位置:{st}', st_dev: '開発中', st_done: '完了',
      // FLOW 2.6.3:改過的紀錄、兩版並排(四語同 GLOSSARY ui.devflow.changes.*)
      ch_head: '変更の記録', ch_bad: '変更の記録を読み込めません', ch_by_you: 'あなた', ch_by_aib: 'AIB 標準', ch_by_other: 'その他', ch_first: '最初の版、{n} マス',
      ch_same: '内容の変更なし', ch_added: '「{cell}」を追加', ch_removed: '「{cell}」を削除', ch_moved: '「{cell}」を移動', ch_changed: '「{cell}」を変更:{parts}', ch_other: '別の種類の変更(新しい AIB で読めます)',
      ch_cell: 'マス', ch_p_kind: 'マスの種類', ch_p_other: 'その他の部分', ch_side: '前の版と並べて見る', ch_side_close: '並べた表示を閉じる', ch_side_note: 'ここでは見るだけで、変更はできません。',
      ch_side_bad: 'この 2 つの版を読み込めません。閉じてもう一度開くと読み直します', ch_more: 'さらに {n} 版を表示', ch_t_added: 'この版で追加', ch_t_removed: '次の版で削除', ch_t_moved: '位置を移動', ch_t_changed: '変更:{parts}',
      ch_default: '既定のまま', ch_set_other: '別の設定(内容はここに表示しません)', ch_ok_to: '成功したら「{name}」へ', ch_line_unread: 'この行は読めません',
      gr_s_rules_checked: '提出時に AIB が調べ、あれば受け取らない', gr_w_R1: '追加・変更した Python ファイル（R1：Rust のみ）', gr_s_rules_least: '受け取り票に最低限書く規則（空白で区切る）', gr_s_rules_all: 'レビュー票で確認する規則。一つでも欠ければ受け取らない', gr_w_claim: '受け取り票に書かれたすべて', gr_w_web: 'Web ページを変えたら R19、R22、R23 も', tp_name: 'AIB 開発', tp_fit: '提出された版は、まず別の AI がテストします：Mac、わざと壊す、Windows、Linux、実際の画面。その後レビューします', tp_note: '追加するとあなたのものになり、変更も削除もできます。Mac、わざと壊す、Windows、Linux の 4 マスは AIB がテストの緑を確認してから受け取ります。実際の画面はテストする AI の申告です', tp_add: '追加する', tp_from: 'AIB のひな形から追加', tp_e_cell: '「{name}」という名前で内容の違うマスがあります。その名前を変えてから、もう一度追加してください。', rbl_name_lab: '規則の名前', rbl_new: '新規作成', rbl_copy: 'これを複製', rbl_rename: '名前を変更', rbl_delete: 'これを削除', rbl_undelete: '削除を取り消す', rbl_deleted: '削除済み', rbl_fit_fast: '小さな変更・急ぎ', rbl_fit_strict: '重要で失敗できない作業', rbl_fit_copied: 'コピー(まだ変更なし)', rbl_fit_own: '自分で作成', rbl_unknown: '名前を読めません', rbl_e_name: '名前が重複か空白です。元のままです', rbl_e_long: '名前は 40 文字までです', rbl_e_builtin: '組み込みの 3 種類は削除できません', rbl_e_gone: 'それは削除済みか存在しません。読み直しました', rbl_e_self: '自分自身には置き換えられません', rbl_e_name_back: 'その名前は別の規則が使っています。先にそちらの名前を変えてください', rbl_not_restored: '後から変えた {n} 件は戻していません', rbl_in_use: 'まだ {p} 件のプロジェクトと {i} 件の項目が使っています。代わりを選んでください:', rbl_replace_go: '置き換えて削除', rbl_replace_no: '削除しない', bf_ask: '{n} 件の小項目を追加でレビューします', bf_why: 'レビューがすでに通った位置に入るため、もう一度レビューします。通るまで受け入れ確認はできません', bf_ok: '確定', bf_changed: '追加レビューの数が変わりました。もう一度確認してください', as_lab: 'どの規則に従うか', as_follow: '上の階層と同じ:{name}', ta_btn: '追加の規則({n})', ta_note: '追加のみ:規則の後に付き、どのステップでも守ります。次のステップから反映', ta_add: '1 件追加', ta_save: '保存', ta_e_many: '最大 10 件', ta_plus: '+{n} 件', tk_rb: '{name} 第 {n} 版に従う', a_head_person: 'あなたのレビュー:「試し方」を一項ずつ確認し、合格なら次へ進みます', a_wait_first: '先に通す必要があります:{list}', a_backfill: '追加レビューがまだ通っていないため、受け入れ確認はできません', rbl_fit_from: '{name} からコピー',
    },
    ko: {
      title: 'AI 개발 플로우', back: '워크스페이스로', loading: '불러오는 중', all: '전체 프로젝트',
      empty: '아직 프로젝트가 없습니다. 아래에서 첫 프로젝트를 만드세요.', newHead: '프로젝트 만들기', nameLab: '프로젝트 이름', go: '만들기', going: '만드는 중',
      created: '만들었습니다: ', st_draft: '초안',
      off_t: 'AI 개발 플로우가 꺼져 있습니다', off_d: '플러그인 페이지에서 켜면 여기에 프로젝트가 표시됩니다.', off_go: '플러그인 페이지로',
      unavail_t: '지금은 AI 개발 플로우를 열 수 없습니다', unpaired_t: '이 탭은 아직 페어링되지 않았습니다', unpaired_d: '워크스페이스에서 이 페이지를 여세요.',
      offline_t: 'AIB에 연결할 수 없습니다', offline_d: '이 탭이 다시 앞으로 오면 다시 읽습니다.', bad_t: '프로젝트 목록을 읽을 수 없습니다',
      e_empty: '프로젝트 이름을 입력하세요', e_long: '이름은 최대 200자입니다',
      e_name: '이 이름은 쓸 수 없습니다: 1–200자, 앞뒤 공백 없이, 제어 문자나 방향 문자 없이',
      e_conflict: '같은 요청으로 먼저 보낸 내용과 달라 만들지 않았습니다. 다시 누르세요',
      e_page: '이 컴퓨터의 AIB 워크스페이스에서 연 페이지만 프로젝트를 만들 수 있습니다',
      e_net: 'AIB에 연결할 수 없어 만들어졌는지 알 수 없습니다. 다시 누르면 같은 요청을 다시 보내며 두 개가 만들어지지 않습니다',
      e_other: '만들지 못했습니다',
      open: '열기', back_all: '전체 프로젝트', tree_empty: '아직 작은 항목이 없습니다. 아래에서 첫 항목을 추가하세요.',
      add_top: '작은 항목 추가', add_under: '“{name}” 아래에 추가', add_name: '이름', add_tests: '테스트 방법(한 줄에 하나)', add_est: '예상 시간·분(선택)', add_go: '추가',
      lv1: '작은 항목', lv2: '작업', lv3: '하위 작업', lv_outline: '총강', lv_major: '큰 항목', e_not_current: '이 항목은 지금 분해에 없습니다. 새로 고친 뒤 다시 시도해 주세요', q_state_old: '이 항목은 다시 분해되었습니다. 다시 제안해 주세요', e_empty_item: '이 작은 항목에는 아직 작업이 없습니다. 먼저 작업을 추가하세요', up: '위로', down: '아래로', move_to: '이동할 곳…', top: '최상위', under_here: '이 아래에 추가',
      skip: '나중에', unskip: '되돌리기', why_all: '작업이 모두 나중에', up_aside: '위 항목을 따라 나중에', def_ai: 'AIB 파트너', back_below: '아래 항목을 모두 나중에 하기로 했습니다. 하나를 되돌리면 이것도 함께 돌아옵니다', running: '「{cell}」 단계를 하는 중입니다. 나중에 하기로 하면 다음에 멈출 수 있는 곳에서 멈추라고 하고, 작업 폴더는 남깁니다.', run_changed: '작업 중인 내용이 바뀌었습니다. 지금 목록이니 다시 확인해 주세요', run_new: '신규', e_last: '큰 항목은 적어도 하나 남겨야 합니다.', e_moved: '이 항목이 방금 바뀌어 다시 읽었습니다. 한 번 더 누르세요', e_up_aside: '위 항목도 나중에 하기로 했습니다. 먼저 위를 되돌리세요.', skip_why: '나중에 하는 이유', skip_go: '확인', cancel: '취소', skipped: '나중에: {why}',
      tests_btn: '테스트 방법({n}개)', line_no: '{n}번', del: '이 줄 삭제', new_lines: '새로 추가할 줄(한 줄에 하나)', save: '저장', min: '{n}분',
      e_stale: '다른 페이지가 먼저 바꿨습니다. 다시 읽었으니 한 번 더 해 주세요', e_cycle: '자기 자신이나 자기 아래로는 옮길 수 없습니다', e_deep: '최대 3단계입니다. 이렇게 하면 넘습니다',
      e_skipped: '이 항목은 이미 나중에 하기로 했습니다', e_line_gone: '{n}번은 이제 없습니다. 다시 읽었습니다', e_test: '테스트 방법은 한 줄 이상, 줄 안에 줄바꿈 없이, 모두 4000자까지입니다',
      e_est: '예상 시간은 1–10000분입니다', e_why: '이유는 1–200자, 앞뒤 공백 없이 써야 합니다', e_page_act: '이 컴퓨터의 AIB 워크스페이스에서 연 페이지만 바꿀 수 있습니다',
      e_net_act: 'AIB에 연결할 수 없어 바뀌었는지 알 수 없습니다. 다시 누르면 같은 요청을 다시 보내며 두 번 바뀌지 않습니다', e_other_act: '바꾸지 못했습니다', e_tree_read: '이 프로젝트의 항목을 읽을 수 없습니다',
      prog_head: '진행', prog_empty: '아직 작업이 없습니다. 위의 작은 항목 아래에 작업을 추가하면 어느 단계에 있는지와 걸린 시간이 여기에 표시됩니다.',
      p_idle: '시작 전', p_working: '작업 중', p_resting: '제출 전에 멈춤', p_waiting: '대기 중', p_back: 'AI의 동작을 기다리는 중', p_from_act: '복귀 후 작업 시간은 AI의 첫 동작부터 셉니다', p_callback: '중단됨, 다시 불러 주기를 기다림: 워크스페이스에서 다시 시작하면 이 단계부터 이어서 합니다',
      p_off: '일시 중지(플러그인 꺼짐)', p_res: '리소스 대기', p_unknown: '새 버전 AIB의 상태', p_cell: '「{cell}」 단계', c_claim: '착수', c_code: '코딩', c_review: '리뷰', c_lookback: '회고', c_ask: '당신에게 묻기', c_other: '기타 단계', p_nocell: '아직 어느 단계에도 없음',
      p_spent: '{t} 걸림', p_est: '(추정 포함)', p_since: '{at}부터', p_bad: '이 작업의 진행을 읽을 수 없습니다', d_lt1: '1분 미만', d_m: '{m}분', d_hm: '{h}시간 {m}분', d_h: '{h}시간',
      t_team: '팀 구성', t_role: '역할', r_write: '작성', r_review: '검토', r_tester: '테스트', t_brand: '브랜드', t_mode: '권한', t_persona: '페르소나', t_model: '모델', t_model_def: '브랜드 기본값',
      m_dgrs: '전체 권한', m_work: '샌드박스 개발', m_safe: '토론·조사', t_add: 'AI 한 명 추가', t_del: '빼기', t_go: '동의, 시작', t_retry: '다시 열기', t_rename: '다시 기록',
      t_persona_pick: '페르소나 선택…', n_pick: '먼저 모두의 페르소나를 고르세요.', t_there: '이미 있음: {who}', t_there_none: '아직 아무도 배정되지 않았습니다.', t_none: '먼저 AI를 한 명 이상 추가하세요', t_load_bad: '브랜드나 페르소나 목록을 읽을 수 없습니다', t_reload: '다시 읽기', t_no_brand: '지금 열 수 있는 브랜드가 없습니다', t_no_persona: '아직 고를 페르소나가 없습니다',
      t_done: '{ok}명 열림, {no}명 안 열림', s_opening: '여는 중', s_finger: '지문 대기 중(한 명에 한 번)', s_opened: '열림, 기록 중', s_named: '열림',
      s_not: '안 열림', s_unnamed: '열렸지만 이 항목에 기록되지 않음', n_finger: '지문을 누르지 않았거나 거절했거나 시간이 지났습니다', n_brand: '이 브랜드는 지금 열 수 없습니다(없음, 로그인 안 됨, 한도 초과)',
      n_switch: '이 컴퓨터는 아직 페이지에서 전체 권한 AI를 여는 것을 허용하지 않습니다', n_start: '만들어졌지만 실행되지 않았습니다. 워크스페이스에서 확인하세요', n_stream: '지문 결과를 받지 못했습니다(이벤트 스트림 연결 안 됨). 새로고침 후 다시 해 보세요',
      n_net: 'AIB에 연결할 수 없어 열렸는지 알 수 없습니다. 다시 열면 같은 요청을 다시 보내며 두 번째가 열리지 않습니다', n_other: '열지 못했습니다', n_kept: '이미 테스트할 AI가 있는 작업은 바꾸지 않았습니다. 바꾸려면 「누가 테스트할까요」에서', n_lower: '열었습니다. 테스트할 AI는 작은 항목이나 작업에서 지정하세요', n_no_test: '열었습니다. 여기에는 다른 AI가 테스트하는 칸이 없습니다',
      p_you: '사용자 확인 대기', p_res_short: '공간이 {gb} GB 부족함', p_res_unread: '여유 공간을 읽을 수 없음', p_you_short: '공간을 24시간 기다렸지만 아직 {gb} GB 부족함', p_you_unread: '공간을 24시간 기다렸지만 여유 공간을 읽을 수 없음', p_recheck: '다시 확인', p_recheck_bad: '확인하지 못했습니다. 다시 누르세요',
      a_btn: '인수 확인', a_head: '「테스트 방법」을 한 줄씩 해 보고 문제없던 것에 체크', a_line: '{n}번: {text}', a_ok: '맞음', a_not: '아님', a_left: '아직 체크 안 함: {list}번', a_sep: ', ',
      a_failed: '어느 줄이 아닌지(한 줄 이상)', a_saw: '본 것', a_send: '「아님」 보내기', a_need_line: '아닌 줄을 하나 이상 체크하세요', a_need_saw: '본 것을 적으세요(1–2000자)',
      a_finger: '본인 확인 창에서 누르기를 기다리는 중', a_passed: '인수 완료', a_nowin: '이 컴퓨터는 본인 확인 창을 띄울 수 없습니다(Linux 또는 본인 확인 꺼짐). 지금은 「맞음」을 누를 수 없습니다',
      a_denied: '확인되지 않아 아무것도 바뀌지 않았습니다. 원하면 「맞음」을 다시 누르세요', a_changed: '누른 뒤 완료 보고가 하나 더 들어왔습니다. 보고 나서 다시 누르세요', a_stream: '확인 결과를 받지 못했습니다(이벤트 스트림 연결 안 됨). 새로고침 후 다시 해 보세요',
      a_none: '아직 완료 보고가 없어 인수 확인할 수 없습니다', a_back_told: '{who}에게 되돌려 보냈습니다: {list}번', a_back_wait: '되돌려 보냈습니다. {who}이(가) 돌아오기를 기다리는 중', a_back_none: '되돌려 보냈습니다. 아직 작성하는 AI가 없습니다. 「팀 구성」에서 지정하세요',
      a_who: '작성하는 AI', a_sent_back_first: '이 완료 보고는 이미 되돌려 보냈습니다. AI가 낼 다음 완료 보고로 인수 확인하세요', a_deferred: '이 항목이나 위 항목을 나중에 하기로 해서 되돌려 보내지 않았습니다. 먼저 되돌려 주세요', a_back_gone: '되돌려 보냈습니다. {who}은(는) 보관되어 돌아오지 않습니다. 「팀 구성」에서 작성할 AI를 다시 지정하세요', a_back_sending: '되돌려 보냈습니다. {who}에게 아직 전달되지 않았습니다. AIB가 다음에 시작하거나 플러그인을 다시 켤 때 다시 보냅니다', a_saw_was: '본 것: {saw}', a_bad_read: '이 항목의 인수 정보를 읽을 수 없습니다',
      k_claim: '수령표', k_done: '완료표', k_review: '검토표', k_verdict: '검수', k_other: '표', k_none: '아직 표가 없음', k_show: '표 보기', k_hide: '표 닫기',
      kd_checked: 'AIB 확인함', kd_said: 'AI 주장', kd_cannot: '확인 불가', v_pass: '통과', v_fail: '반려',
      f_head: '헤드', f_head_now: '검토 때 헤드', f_files: '바뀐 파일', f_out_of_scope: '범위 밖', f_before_claim: '수령 전에 커밋한 파일(함께 병합됨)', f_before_commits: '수령 전부터 있고 검토되지 않은 커밋(함께 병합됨)', f_test_files: '건드린 테스트 파일', f_test_runs: '테스트 기록', f_uncommitted: '커밋하지 않은 변경', f_uncommitted_v: '세지 않음(병합에 안 들어감)', f_none: '없음', f_no_runs: '테스트 기록 없음: 통과로 칠 수 없음', r_red: '(마지막 실행이 빨강)', r_unclear: '(빨강인지 초록인지 알 수 없음)', r_running: '(아직 끝나지 않음)', r_unheard: '(실행했지만 결과를 듣지 못함: 같은 것을 앞에서 다시 실행)', r_cut: '(출력이 너무 길어 결과를 듣지 못함: 같은 명령에 “> 파일 2>&1”을 붙여 다시 실행)', r_none_ran: '(테스트가 하나도 실행되지 않아 초록이 아님)', f_runs_alone: '테스트 명령만 따로, 파이프 없이(|, ;, && 없이, &로 백그라운드에 두지 말고, 앞에 !를 붙이지 말고, $( ), <( ), >( )나 백쿼트로 감싸지 말고 한 줄로) 실행한 뒤 완료표를 다시 내세요',
      m_passed: '통과 {n} / {need}', m_wait: '검토 {n}명 대기', m_back: '{n}번이 {t}번 반려됨: 확인 필요', m_merge: '병합', m_merged: '병합함(로컬 브랜치만, 푸시하지 않음)', m_not_ready: '아직 병합할 수 없음: 통과가 모자라거나 검토 후 바뀜', m_bad: '병합하지 못함: 검토 후 바뀌었거나 병합되지 않음. 작업 공간에서 작성한 AI를 확인하세요', m_moved: '검토 후에 바뀜: 완료표를 다시 내야 함', m_now_unread: '작성한 AI의 지금 버전을 읽을 수 없어 아직 병합할 수 없음', m_brings: '아직 검토를 통과하지 않은 {names}도 함께 들어감', m_loose: '어느 작업에도 속하지 않은 커밋 {n}개가 있어 검토되지 않음: 그 AI가 마지막으로 맡은 작업의 완료표를 내면(다시 내면) 표에 실려 검토됨', m_waits: '「{name}」 검토 대기', m_waits_other: '다른 작업의 검토 대기', m_lacks: '검토를 통과한 「{name}」 버전에는 여기 있는 커밋 일부가 없습니다. 맡은 AI에게 넣어서 다시 제출하게 하세요', m_unseen: '검토되지 않은 커밋 {n}개도 함께 들어감', m_rewritten: '작성한 AI가 검토된 커밋을 고쳐 씀: 완료표를 다시 내고 검토를 받아야 함', m_base_busy: '병합하지 않음: 병합할 폴더의 AI가 작업 중. 멈추면 다시 누르세요', m_base_dirty: '병합하지 않음: 병합할 폴더에 커밋하지 않은 파일이 있음', m_conflict: '병합하지 않음: 양쪽이 같은 곳을 바꿈. 작업 공간에서 작성한 AI에게 맡기세요', m_in_way: '병합하지 않음: 병합할 폴더에 어떤 커밋에도 없는 파일이 있어 덮어쓰게 됨: {files}. 그 AI가 옮기게 한 뒤 다시 누르세요', m_not_begun: '병합하지 않음: 병합이 시작되지 않았고 폴더는 그대로임. 다시 누르세요', m_in_use: '병합하지 않음: 다른 git이 병합할 폴더를 쓰는 중. 잠시 뒤 다시 누르세요. 계속 그러면 .git에 index.lock이 남아 있는지 그 AI에게 확인하게 하세요', m_old_git: '병합하지 않음: 이 컴퓨터의 git이 너무 오래됨. 2.38 이상으로 업데이트한 뒤 다시 누르세요', m_rolling: '병합하지 않음: 되돌리는 중. 끝나면 다시 누르세요', m_nothing: '새로 병합할 것이 없음', m_ref_moved: '병합하지 않음: 완료표에 남긴 버전과 맞지 않음. 완료표를 다시 내고 검토를 받아야 함', m_other_folder: '병합하지 않음: 작성한 AI의 코드가 이 프로젝트가 지금 쓰는 폴더에서 나온 것이 아님. 다른 AI에게 쓰게 하고 다시 제출하세요', m_no_folder: '병합하지 않음: 이 프로젝트의 폴더 또는 그 AI 코드가 나온 곳을 읽지 못함. 새로 고친 뒤 다시 시도하세요', m_unmarked: '검토되지 않은 커밋 {n}개가 함께 들어갔음', m_unkept: '이번 병합은 기록되지 않음. 병합을 다시 누르면 기록함', m_rewritten_other: '함께 들어오는 다른 AI가 검토된 커밋을 고쳐 씀: 그 AI가 완료표를 다시 내고 검토를 받아야 함', m_no: '병합하지 않음', m_then: '모두 검토를 통과하면 병합할 수 있음', m_settings: '병합하지 않음: AI 설정 파일이나 푸시 뒤 자동 실행되는 파일이 바뀜. 읽어 본 뒤 직접 병합하세요', m_half: '병합이 도중에 멈췄고 되돌리지도 못함: 병합할 폴더가 병합 중 상태로 멈춰 있음. 다시 누르지 말고 작업 공간에서 그 폴더의 AI에게 맡기세요', m_base_unsafe: '병합하지 않음: 병합할 폴더의 git 설정에 AIB가 허용하지 않는 항목이 있음. 먼저 확인하세요', m_unsure: '병합되었는지 알 수 없음: 결과가 오지 않음. 새로 고침해서 확인하세요', m_not_here: '이 항목은 여기서 병합할 수 없음: 작성한 AI의 폴더가 다른 AI의 폴더에서 나온 것이 아니거나 이미 없음', m_head_moved: '병합하지 않음: 검토 후에 바뀜. 완료표를 다시 내고 검토를 받아야 함',
      rb_head: '흐름 규칙', rb_cards: '카드로 보기', rb_show: '열어 보기', rb_shown: '아래에 표시 중', rb_use: '이 프로젝트에 쓰기', rb_in_use: '이 프로젝트에서 사용 중', rb_n_reviews: '검토 {n}칸', rb_n_minors: '소항목 {n}개에서 사용', rb_review: '검토', rb_below: '할 일 {n}건, 규칙 {m}개는 아래에', rb_back: '흐름으로 돌아가기', rb_lost: '규칙이 새 판으로 바뀌었습니다. 저장하지 않은 글은 남지 않았습니다. 다시 입력하세요.', rb_both: '할 일과 지킬 규칙은 함께 저장됩니다', rb_fit_general: '대부분의 기능', rb_version: '제 {n}판', rb_lang: 'AI가 읽는 언어', rb_todo: '할 일', rb_rules: '지킬 규칙', rb_locked: '고정', rb_movable: '이동 가능', rb_this: '이 단계', rb_every: '모든 단계', rb_add_line: '한 줄 추가', rb_add_rule: '규칙 추가', rb_del: '삭제', rb_up: '앞으로', rb_down: '뒤로', rb_save: '저장', rb_add_review: '+', rb_add_review_t: '여기에 검토 칸 추가', rb_add_go: '추가', rb_undo_del: '삭제 취소', rb_restore: '기본값으로 되돌리기', rb_undo_restore: '되돌리기 취소', rb_preview: 'AI가 읽게 될 글', rb_preview_note: '저장해야 바뀝니다. AI가 받는 글이 바로 이것입니다', rb_preview_bad: 'AI가 읽게 될 글을 읽을 수 없습니다', rb_no_review: 'AI가 엇나가도 되돌려 보내지 않습니다', rb_fixed_why: '고정된 단계입니다. 내용은 바꿀 수 있지만 옮기거나 지울 수 없습니다', rb_range_why: '검토는 「방법 쓰기」 뒤, 「돌아보기」 앞에만 둘 수 있습니다', rb_drag: '금색 선 위치에 놓으세요. Esc로 취소', rb_saved: '제 {n}판으로 저장했습니다', rb_bad_read: '흐름 규칙을 읽을 수 없습니다', rb_e_line: '한 줄은 1~200자, 제어 문자는 쓸 수 없습니다', rb_e_big: '너무 큽니다: 최대 24칸, 칸마다 20줄', rb_e_key: '칸의 코드가 틀렸거나 겹쳤습니다. 다시 읽었습니다', rb_e_lang: '그 언어는 쓸 수 없습니다', rb_e_undo: '취소할 되돌리기가 없습니다',
      gr_head: '흐름도', gr_open: '그림 보기', gr_close: '그림 닫기', gr_bad: '흐름도를 읽을 수 없습니다', gr_from_to: '이번 회차는 제 {n}판으로 시작해 지금은 제 {m}판을 따릅니다', gr_missing: '이번 회차가 지나갔지만 이 판에 없는 칸: {list}', gr_set: '설정', gr_next: '다음', gr_ok_next: '성공: 다음 칸으로', gr_fail: '실패하면', gr_f_notify: '당신에게 알림', gr_f_retry1: '1번 다시 하기', gr_f_retry2: '2번 다시 하기', gr_f_goto: '「{name}」(으)로 되돌리기', gr_f_stop: '이번 회차 멈추기', gr_review_back: '불합격이면 되돌릴 곳', gr_yes: '함', gr_s_what: '할 일', gr_s_question: '당신에게 물을 말', gr_s_title: '제목', gr_s_with_time: '시간 적기', gr_s_words: '알릴 말', gr_s_keep_days: '남길 날 수', gr_connected: '이었습니다. 제 {n}판으로 저장했습니다', gr_e_kind: '흐름 규칙에는 이런 칸을 둘 수 없습니다', gr_own: "내 칸", gr_own_where: "직접 만든 칸은 \"방법 쓰기\"와 \"코드 쓰기\" 사이, 또는 \"완료표 내기\" 뒤에서 \"결과 검토\"나 \"당신의 검토\" 앞에 둘 수 있습니다. 두 검토가 모두 없으면 \"돌아보기\" 앞입니다.", gr_own_todo: "할 일은 \"직접 만드는 칸\"에서 바꿉니다.", gr_e_own_review: "이 칸은 \"끝나면 검토\"가 켜져 있어 아직 흐름에 둘 수 없습니다. 끄고 검토 칸을 따로 추가하세요.", gr_e_own_ai: "이 칸은 맡을 AI를 지정해서 아직 흐름에 둘 수 없습니다.", gr_e_own_gone: "그 칸을 찾을 수 없습니다. 다시 고르세요.", gr_e_setting: '설정 값이 맞지 않습니다: 글자 1~200자, 숫자는 범위 안', gr_e_self: '자기 자신으로는 이을 수 없습니다', gr_e_start: '시작 칸으로는 이을 수 없습니다', gr_e_range: '규칙상 이 위치로는 이을 수 없습니다', gr_e_review: '검토 불합격은 앞 칸으로 되돌리기만 됩니다', gr_e_retry: '다시 하기는 최대 2번입니다', gr_e_stop: '이 칸에는 「이번 회차 멈추기」를 설정할 수 없습니다', gr_e_nocell: '이을 칸이 이 그림에 없습니다', gr_e_branch: '흐름 규칙은 갈라지지 않습니다. 성공은 다음 칸으로만', gr_e_joined: '흐름이 아직 여기 적은 실패를 따르지 않아 기본값을 씁니다',
      l_head: '돌아보기', l_wait: 'AI의 돌아보기를 기다리는 중', l_pct: '주 항목 {n}% 완료', l_moved: '지난 돌아보기 이후 다른 자리가 작업 {n}개를 진행함', l_adjust: '조정:', l_sugg: '제안:', l_no_sugg: '제안 없음', l_read: '메시지 처리:', l_summary: '요약:', l_ok: '제출함: 다음 작업을 맡을 수 있음', l_partial: '닫지 못한 메시지가 있음(제출하는 사이에 바뀜). AI가 나머지를 내기를 기다림', l_bad: '돌아보기를 읽을 수 없음',
      // 乙段 3.4 其餘:卡在資源上
      res_head: '자원 대기', h_label: '이 컴퓨터의 열', h_normal: '정상', h_warm: '약간 뜨거움',
      h_hot: '과열', h_very_hot: '매우 뜨거움', h_danger: '위험', h_none: '단계를 읽지 못함',
      h_stop: '아무에게도 차례가 오지 않습니다. 식은 뒤 최대 약 10분 안에 차례가 옵니다', h_cannot: '확인 불가(열 보호가 실행 중이 아님)', h_unsupported: '확인 불가(이 시스템은 열을 알려 주지 않음)', h_others: '다른 컴퓨터: 확인 불가',
      q_counted: 'AIB를 거치는 작업만 세며 Claude AI만 보입니다', q_build: '빌드 대기열({host})', q_merge: '병합 대기열', q_local: '이 컴퓨터',
      q_holder: '사용 중: {task}({min}분)', q_free: '비어 있음', q_stop_asked: '다음 멈출 지점에서 멈추도록 요청함', q_wait: '{task}: 앞에 {n}개, {min}분 기다림',
      q_why_heat: '식기를 기다림', q_urgent_mark: '긴급', q_median: '한 차례 약 {min}분', q_urgent: '긴급으로 표시',
      q_urgent_confirm: '긴급으로 표시하면 사용 중인 AI에게 다음 멈출 지점에서 멈추도록 요청합니다. 아무것도 지우지 않습니다. 계속할까요?', q_said: 'AI 주장: {text}', q_asked: '30분 기다렸습니다. 어떻게 할까요?', q_wait_more: '계속 기다리기',
      q_other_host: '다른 컴퓨터', q_clean: '무엇을 정리할지', q_other_host_later: '기록했습니다. 다른 컴퓨터로 옮기기는 두 번째 버전에서 합니다', q_none: '지금은 대기열이 없음',
      q_other_task: '다른 프로젝트의 작업', bypass_head: '대기열 없이 실행한 빌드', bypass_row: '{ai}: {what}({at})', bypass_cargo_build: 'cargo 빌드',
      bypass_cargo_test: 'cargo 테스트', bypass_cargo_clippy: 'cargo clippy 검사', bypass_cargo_check: 'cargo check 검사', bypass_npm_build: 'npm 빌드',
      bypass_ssh_cargo: 'ssh로 다른 컴퓨터에서 cargo 실행', co_head: '긴급 표시할 수 있는 AI', co_none: '이 프로젝트에는 아직 AI가 없습니다', co_save: '저장',
      co_ai: '“{task}”의 AI', co_other: '다른 AI', c_head: '{ai} 자신의 폴더에서 정리할 수 있는 것', c_none: '정리할 것이 없습니다',
      c_row: '{name}: {size}', c_busy: '프로그램이 사용 중이라 정리하지 않음', c_branches: '브랜치와 팩은 따로 처리: 삭제 예정 7일 뒤에 공간이 생깁니다',
      c_go: '정리', c_confirm: '「정리」를 누르면 지금 정리합니다. 모두 다시 만들 수 있고 다른 파일은 건드리지 않습니다', c_done: '{size} 확보함', c_expired: '목록이 만료되었습니다(10분 초과 또는 사용됨). 다시 불러오세요',
      c_changed: '폴더가 목록을 만들 때와 달라 정리하지 않았습니다. 다시 불러오세요', c_refused: '이 폴더는 정리할 수 없습니다(이 AI 자신의 작업 폴더가 아님)', c_gb: '{n} GB', c_mb: '{n} MB',
      // 3.4.5 오래 사용 중
      q_held_long: '오래 사용 중', q_letgo: '놓아주기', q_letgo_confirm: '{ai}의 차례를 놓아줄까요? 그 AI는 멈추지 않습니다', q_letgo_moved: '이 차례는 이미 다른 AI로 넘어갔습니다', q_letgo_not_held: '이 차례는 오래 사용 중으로 표시되지 않았습니다', q_letgo_who: '조율 담당 AI나 이 페이지만 놓아줄 수 있습니다',
      letgo_head: '놓아준 차례', letgo_row: '{ai}: {by}이(가) 놓아줌 ({at})', letgo_by_page: '당신',
      r_cleaned: '정리함', r_partly: '일부만 정리함(링크, 다른 디스크, 너무 깊은 것은 남김)', r_busy: '사용 중이라 정리하지 않음', r_missing: '이미 없음',
      e_res: '자원 상태를 읽을 수 없습니다',
      // FLOW 3.3.1、3.3.5、3.3.6:左邊的樹、加一個任務、全部專案
      cd_acts: '이 항목에서 할 수 있는 일', tr_head: '항목', tr_running: '진행 중({n})', tr_done: '완료({n})', tr_cancelled: '취소({n})', tr_open: '펼치기', tr_close: '접기',
      tr_prog: '완료 {done} / {total}', tr_all: '프로젝트 전체 완료 {done} / {total}', tr_fold: '접기', tr_unfold: '프로젝트 항목 열기', tr_bad: '이 프로젝트의 항목을 읽을 수 없습니다', tr_none: '이 탭에는 항목이 없습니다',
      dot_done: '완료', dot_working: '진행 중', dot_waiting: '대기 중', dot_idle: '시작 전', ai_unknown: '알 수 없는 브랜드',
      card_close: '닫기', q_add: '작업 추가', q_go: '제안', q_agree: '동의하고 넣기', q_proposed: '제안했습니다. 이 항목을 쓰는 AI의 시간 추정을 기다립니다', q_no_ai: '이 항목을 쓰는 AI가 아직 없어 추정할 사람이 없습니다. 「팀」에서 지정하세요',
      q_in: '넣었습니다', q_state_in: '넣음', q_state_est: 'AI 추정 {m}분', q_state_again: '문구가 바뀌었습니다. AI의 재추정 대기', q_state_wait: 'AI 추정 대기', q_not_est: 'AI가 이 버전을 아직 추정하지 않아 동의할 수 없습니다',
      q_already: '이미 넣었습니다', q_item_done: '이 항목은 이미 검수되어 작업을 더할 수 없습니다. 더하려면 논의로 돌아가세요', q_deferred: '이 작은 항목은 나중에 하기로 했습니다. 먼저 되돌려 주세요', q_skipped: '이 작은 항목은 건너뛴 상태라 작업을 더할 수 없습니다. 다른 작은 항목에 더해 주세요', tr_empty: '아직 끝나지 않음: 아래 「{names}」에 할 작업이 없습니다. 작업을 추가하거나 나중에 하기로 하세요', q_not_small: '작업은 소항목 아래에만 더할 수 있습니다', q_changed: '누른 뒤 내용이 바뀌었습니다. 확인하고 한 번 더 누르세요', b_waiting: '당신 대기({n})', b_running: '진행 중({n})',
      b_done: '완료({n})', b_cancelled: '취소({n})', b_ai: '작업 중: {list}', b_no_ai: '작업 중인 AI 없음', b_last: '마지막 업데이트 {at}', b_accept: '검수 대기 {n}건',
      b_agree: '동의 대기 {n}건', b_guard: "승낙 대기 {n}건", b_else: '그 밖에 처리할 {n}건', b_unread: '기다리는 건수를 읽지 못했습니다', b_stop: '지난번 위치: {st}', st_dev: '개발 중', st_done: '완료',
      // FLOW 2.6.3:改過的紀錄、兩版並排(四語同 GLOSSARY ui.devflow.changes.*)
      ch_head: '변경 기록', ch_bad: '변경 기록을 읽을 수 없습니다', ch_by_you: '당신', ch_by_aib: 'AIB 기본 제공', ch_by_other: '다른 곳', ch_first: '처음 판, 칸 {n}개',
      ch_same: '내용은 바뀌지 않음', ch_added: '「{cell}」 추가', ch_removed: '「{cell}」 삭제', ch_moved: '「{cell}」 위치 이동', ch_changed: '「{cell}」 변경: {parts}', ch_other: '다른 종류의 변경(새 버전 AIB에서 읽을 수 있음)',
      ch_cell: '칸', ch_p_kind: '칸 종류', ch_p_other: '다른 부분', ch_side: '이전 판과 나란히 보기', ch_side_close: '나란히 보기 닫기', ch_side_note: '여기서는 보기만 할 수 있고 바꿀 수 없습니다.',
      ch_side_bad: '두 판을 읽을 수 없습니다. 닫았다가 다시 열면 다시 읽습니다', ch_more: '{n}개 판 더 보기', ch_t_added: '이 판에서 추가', ch_t_removed: '다음 판에서 삭제', ch_t_moved: '위치 이동', ch_t_changed: '변경: {parts}',
      ch_default: '기본값대로', ch_set_other: '다른 설정(내용은 여기에 표시하지 않음)', ch_ok_to: '성공하면 「{name}」(으)로', ch_line_unread: '이 줄은 읽을 수 없습니다',
      gr_s_rules_checked: '제출할 때 AIB가 확인하고, 있으면 받지 않음', gr_w_R1: '추가하거나 바꾼 Python 파일(R1: Rust만)', gr_s_rules_least: '수령표에 적어도 적을 규칙(공백으로 구분)', gr_s_rules_all: '검토표에서 확인할 규칙. 하나라도 빠지면 받지 않음', gr_w_claim: '수령표에 적힌 모든 규칙', gr_w_web: '웹 페이지를 바꿨으면 R19, R22, R23도', tp_name: 'AIB 개발', tp_fit: '제출된 버전은 먼저 다른 AI가 테스트합니다: Mac, 일부러 망가뜨리기, Windows, Linux, 실제 화면. 그다음 검토합니다', tp_note: '추가하면 내 것이 되어 바꾸거나 지울 수 있습니다. Mac, 일부러 망가뜨리기, Windows, Linux 네 칸은 AIB가 테스트가 초록인 것을 들어야 받습니다. 실제 화면은 아직 테스트한 AI의 말입니다', tp_add: '추가하기', tp_from: 'AIB 템플릿에서 추가', tp_e_cell: '\'{name}\'이라는 이름의 다른 칸이 있습니다. 그 칸의 이름을 바꾼 뒤 다시 추가하세요.', rbl_name_lab: '규칙 이름', rbl_new: '새로 만들기', rbl_copy: '이것 복사', rbl_rename: '이름 바꾸기', rbl_delete: '이것 삭제', rbl_undelete: '삭제 취소', rbl_deleted: '삭제됨', rbl_fit_fast: '작은 변경, 급한 일', rbl_fit_strict: '중요하고 틀리면 안 되는 일', rbl_fit_copied: '복사본(아직 안 바꿈)', rbl_fit_own: '직접 만든 것', rbl_unknown: '이름을 읽을 수 없음', rbl_e_name: '이름이 겹치거나 비어 있어 원래대로 둡니다', rbl_e_long: '이름은 40자까지입니다', rbl_e_builtin: '기본 제공 세 가지는 삭제할 수 없습니다', rbl_e_gone: '그것은 삭제되었거나 없습니다. 다시 읽었습니다', rbl_e_self: '자기 자신으로 바꿀 수 없습니다', rbl_e_name_back: '그 이름을 다른 규칙이 쓰고 있습니다. 먼저 그쪽 이름을 바꾸세요', rbl_not_restored: '나중에 바꾼 {n}개는 되돌리지 않았습니다', rbl_in_use: '아직 프로젝트 {p}개, 항목 {i}개가 쓰고 있습니다. 대신 쓸 것을 고르세요:', rbl_replace_go: '바꾸고 삭제', rbl_replace_no: '삭제 안 함', bf_ask: '소항목 {n}개를 추가로 검토합니다', bf_why: '이미 지나간 자리에 검토가 들어가서 한 번 더 검토합니다. 통과하기 전에는 인수 확인을 할 수 없습니다', bf_ok: '확인', bf_changed: '추가 검토 수가 바뀌었습니다. 다시 확인하세요', as_lab: '어떤 규칙을 따를지', as_follow: '상위와 같음: {name}', ta_btn: '추가 규칙({n})', ta_note: '추가만 가능: 규칙 뒤에 붙고 모든 단계에서 지킵니다. 다음 단계부터 반영', ta_add: '하나 추가', ta_save: '저장', ta_e_many: '최대 10개', ta_plus: '+{n}개', tk_rb: '{name} 제 {n}판을 따름', a_head_person: '직접 검토: 「테스트 방법」을 한 줄씩 보고, 맞으면 다음으로 넘어갑니다', a_wait_first: '먼저 통과해야 합니다: {list}', a_backfill: '추가 검토가 아직 통과하지 않아 인수 확인을 할 수 없습니다', rbl_fit_from: '{name}에서 복사',
    },
  };
  // 語系、配色跟工作區同一個設定(ws.js LANG_KEY / THEME_KEY)
  const lang = (() => { try { const v = localStorage.getItem('aib.ws.lang'); if (/^(zh-TW|en|ja|ko)$/.test(v)) return v; } catch (e) { /* 讀不到就看瀏覽器 */ } const l = String((navigator.languages && navigator.languages[0]) || navigator.language || '').toLowerCase(); return /^zh/.test(l) ? 'zh-TW' : /^ja/.test(l) ? 'ja' : /^ko/.test(l) ? 'ko' : /^en/.test(l) ? 'en' : 'zh-TW'; })();
  const W = W_ALL[lang];
  try { const t = localStorage.getItem('aib.ws.theme'); if (/^(ocean|forest|light)$/.test(t || '')) document.documentElement.dataset.theme = t; } catch (e) { /* 預設配色 */ }
  const $ = (id) => document.getElementById(id);
  const STATION = { draft: 'st_draft' };

  function token() { try { return sessionStorage.getItem(KEY) || ''; } catch (e) { return ''; } }

  // 一次呼叫:{ok, status, code, message, body};連不上是 status 0、code 'offline'
  async function call(method, path, body) {
    const t = token();
    if (!t) return { ok: false, status: 401, code: 'no_credential', message: '' };
    const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
    const h = tabH({ Accept: 'application/json', Authorization: 'Bearer ' + t });
    const init = { method, headers: h, cache: 'no-store', credentials: 'omit' };
    if (body !== undefined) { h['Content-Type'] = 'application/json'; init.body = JSON.stringify(body); }
    let r;
    try { r = await fetch(path, init); } catch (e) { return { ok: false, status: 0, code: 'offline', message: '' }; }
    let j = null;
    try { j = await r.json(); } catch (e) { j = null; }
    const o = j && typeof j === 'object' ? j : {};
    return { ok: r.ok, status: r.status, code: typeof o.code === 'string' ? o.code : '', message: typeof o.message === 'string' ? o.message : '', body: o };
  }

  // ── 畫面 ──
  function setNote(kind, title, why, back) {
    const n = $('dfNote');
    n.textContent = '';
    n.className = 'dfnote' + (kind === 'bad' ? ' bad' : '');
    const b = document.createElement('b'); b.textContent = title; n.appendChild(b);
    if (why) { const s = document.createElement('span'); s.className = 'dfwhy'; s.textContent = why; n.appendChild(s); }
    if (back) n.appendChild(back);
    n.hidden = false;
  }
  // 外掛關著:回外掛頁(工作區記住的功能分頁設成「外掛」再回去)
  function toPlugins() {
    const a = document.createElement('a');
    a.className = 'k'; a.href = './'; a.textContent = W.off_go;
    a.addEventListener('click', () => { try { localStorage.setItem('aib.ws.ftab', 'ext'); } catch (e) { /* 存不了:回工作區自己點外掛 */ } });
    return a;
  }
  const fmtAt = (s) => { const d = new Date(String(s || '')); if (!s || isNaN(d)) return ''; try { return d.toLocaleString(lang, { dateStyle: 'medium', timeStyle: 'short' }); } catch (e) { return d.toLocaleString(); } };
  // 短的:月/日 時:分(卡片的用量表與曲線,一列要放得下兩個)
  const fmtShort = (s) => { const d = new Date(String(s || '')); if (!s || isNaN(d)) return ''; try { return d.toLocaleString(lang, { month: 'numeric', day: 'numeric', hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }); } catch (e) { return d.toLocaleString(); } };
  function rowOf(p) {
    const li = document.createElement('li'); li.className = 'dfrow';
    const nm = document.createElement('span'); nm.className = 'dfnm'; nm.textContent = String(p.name || '');
    li.appendChild(nm);
    const sk = STATION[String(p.station || '')];
    if (sk) { const st = document.createElement('span'); st.className = 'dfst'; st.textContent = W[sk]; li.appendChild(st); }
    const at = fmtAt(p.created_at);
    if (at) { const t = document.createElement('span'); t.className = 'dfat'; t.textContent = at; li.appendChild(t); }
    li.appendChild(btn(W.open, () => openProject(p)));
    return li;
  }

  let drawn = null; // 上一次畫出來的樣子(字串);一樣就不動畫面
  function draw(state, list, why) {
    const sig = JSON.stringify([state, why || '', (list || []).map((p) => [p.id, p.name, p.station, p.created_at])]);
    if (document.hidden || sig === drawn) return; // 藏起來不畫;一樣不動
    drawn = sig;
    const ok = state === 'ok';
    $('dfList').hidden = !ok || !!openId;
    $('dfForm').hidden = !ok || !!openId;
    $('dfTree').hidden = !ok || !openId;
    if (state === 'plugin_off') setNote('bad', W.off_t, W.off_d, toPlugins());
    else if (state === 'unavailable') setNote('bad', W.unavail_t, why || '');
    else if (state === 'no_credential') setNote('bad', W.unpaired_t, W.unpaired_d);
    else if (state === 'offline') setNote('bad', W.offline_t, W.offline_d);
    else if (!ok) setNote('bad', W.bad_t, '');
    else $('dfNote').hidden = true;
    if (!ok) { drawnTree = null; return; } // 樹被蓋掉了:下一次讀到要重畫
    const rows = $('dfRows');
    rows.textContent = '';
    // 新的在上面(API 給的是舊的在前)
    for (const p of list.slice().reverse()) rows.appendChild(rowOf(p));
    $('dfEmpty').hidden = list.length > 0;
  }

  // ── 讀清單:只在開頁、事件、回到前景、建好之後 ──
  let busy = false, again = false;
  async function load() {
    if (document.hidden) return; // 藏起來不讀不畫:回到前景那一下會讀
    if (openId) { loadTree(); loadRes(); return; } // 打開了一個專案:讀的是它的樹(和卡在資源上)
    if (busy) { again = true; return; }
    busy = true;
    try {
      const r = await call('GET', '/api/v1/dev-flow/projects');
      if (r.ok && r.body && Array.isArray(r.body.projects)) { draw('ok', r.body.projects.filter((p) => p && typeof p === 'object')); loadBoard(); }
      else if (r.status === 409 && r.code === 'plugin_off') draw('plugin_off');
      else if (r.status === 503 && r.code === 'dev_flow_unavailable') draw('unavailable', null, r.message);
      else if (r.status === 401 || r.status === 403) draw('no_credential');
      else if (r.code === 'offline') draw('offline');
      else draw('bad');
    } finally {
      busy = false;
      if (again) { again = false; load(); }
    }
  }

  // ── 建一個專案 ──
  const newKey = () => {
    if (crypto.randomUUID) return crypto.randomUUID();
    const b = new Uint8Array(16); crypto.getRandomValues(b);
    return Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('');
  };
  let pending = null; // 連不上的那一次 {name, key}:同一個名字再按就送同一把鑰匙
  let sending = false;
  function say(text, good) { const m = $('dfMsg'); m.textContent = text; m.className = 'dfmsg' + (good ? ' ok' : ''); m.hidden = !text; }
  async function create(ev) {
    ev.preventDefault();
    if (sending) return;
    const name = $('dfName').value.trim(); // 前後的空白不算名字(AIB 會拒)
    if (!name) return say(W.e_empty);
    if ([...name].length > 200) return say(W.e_long);
    const key = pending && pending.name === name ? pending.key : newKey();
    pending = { name, key };
    sending = true; $('dfGo').disabled = true; $('dfGo').textContent = W.going; say('');
    let r;
    try { r = await call('POST', '/api/v1/act', { type: 'dev_flow_project_create', name, idem_key: key }); }
    finally { sending = false; $('dfGo').disabled = false; $('dfGo').textContent = W.go; }
    if (r.code === 'offline') return say(W.e_net); // 不確定有沒有建好:留著同一把鑰匙
    pending = null; // 有回答了(成功或拒絕):下一次是新的一次
    if (r.ok && r.body && r.body.project) {
      $('dfName').value = '';
      say(W.created + String(r.body.project.name || name), true);
      return load();
    }
    if (r.status === 409 && r.code === 'plugin_off') return draw('plugin_off');
    if (r.status === 503 && r.code === 'dev_flow_unavailable') return draw('unavailable', null, r.message);
    if (r.status === 409 && r.code === 'idem_conflict') return say(W.e_conflict);
    if (r.status === 400 && r.code === 'name') return say(W.e_name);
    if (r.status === 403) return say(W.e_page);
    if (r.status === 401) return draw('no_credential');
    return say(W.e_other);
  }

  // ── 專案裡的樹:手填小項目、任務、子任務與怎麼試(甲段其餘 §A,5.1.4)──
  let openId = '', openName = '', tree = null, drawnTree = null, treeBusy = false, treeAgain = false;
  // 畫面上開著的:展開「怎麼試」的那一項、正在寫「先不做」原因的那一項、「加在這下面」的那一項(空字串:沒有 / 最上層)
  const ui = { lines: '', skip: '', skipAsk: null, under: '', team: '', accept: '', rules: '', here: '' }; // here:從「等你」按「去看」打開的那一項(3.3.5)
  const fill = (t, o) => String(t).replace(/\{(\w+)\}/g, (m, k) => (k in o ? String(o[k]) : m));
  function el(tag, cls, text) { const e = document.createElement(tag); if (cls) e.className = cls; if (text !== undefined) e.textContent = text; return e; }
  function btn(text, fn, cls) { const b = el('button', 'k' + (cls ? ' ' + cls : ''), text); b.type = 'button'; b.addEventListener('click', fn); return b; }
  function treeSay(text, good) { const m = $(PROG.card ? 'dfCdActMsg' : 'dfTreeMsg'); // 卡片開著:話說在卡片裡,不說在它後面
    m.textContent = text; m.className = 'dfmsg' + (good ? ' ok' : ''); m.hidden = !text; }
  const items = () => (tree && Array.isArray(tree.items) ? tree.items.filter((i) => i && typeof i === 'object') : []);
  const kids = (parent) => items().filter((i) => (i.parent || '') === (parent || '')).sort((a, b) => a.ord - b.ord);
  // 是總綱、大項目、小項目、任務還是子任務,是不是任務:都照 AIB 給的 layer、task,不照 level 猜(3.3.6);沒有 layer 就不寫
  const LAYER = { outline: 'lv_outline', major: 'lv_major', minor: 'lv1', task: 'lv2', subtask: 'lv3' };
  const layerWord = (it) => (own(LAYER, it.layer) ? W[LAYER[it.layer]] : '');
  const brokenDown = () => items().some((i) => i.layer === 'outline');
  const depthUnder = (id) => kids(id).reduce((d, c) => Math.max(d, 1 + depthUnder(c.id)), 0);
  function under(id) { const out = new Set(); const walk = (p) => { for (const c of kids(p)) { out.add(c.id); walk(c.id); } }; walk(id); return out; }

  function openProject(p) {
    openId = String(p.id || ''); openName = String(p.name || '');
    ui.lines = ''; ui.skip = ''; ui.under = ''; ui.accept = ''; ui.rules = ''; ui.here = ''; if (!TEAM.running) ui.team = '';
    tree = null; drawnTree = null; treeSay('');
    PROG.got = {}; PROG.bad = {}; PROG.drawn = null;
    Object.assign(RB, { open: '', edit: null, preview: {}, previewBad: {}, undoTo: 0, adding: -1, shake: '' }); rbSay('');
    PROG.roles = {};
    RES.got = null; RES.bad = false; RES.clean = null; RES.coord = null; RES.msg = ''; RES.urgentAsk = ''; RES.drawn = '';
    SIDE.got = null; SIDE.bad = false; SIDE.drawn = null; SIDE.tab = 'running'; ADD.at = ''; ADD.note = ''; closeCard(); popHide();
    loadTree();
    loadRes();
    document.dispatchEvent(new CustomEvent('dfw:open', { detail: { id: openId } })); // 乙段 4.1:討論(dev-flow-talk.js)跟著打開
  }
  function closeProject(ev) {
    if (ev) ev.preventDefault();
    openId = ''; tree = null; drawnTree = null; drawn = null; BOARD.drawn = null; closeCard();
    $('dfTree').hidden = true;
    document.dispatchEvent(new CustomEvent('dfw:close'));
    load();
  }

  async function loadTree() {
    if (document.hidden || !openId) return; // 藏起來不讀不畫
    if (treeBusy) { treeAgain = true; return; }
    treeBusy = true;
    const of = openId;
    try {
      const r = await call('GET', '/api/v1/dev-flow/projects/' + encodeURIComponent(of) + '/items');
      if (of !== openId) return; // 讀的時候換了專案、關了:不畫到別的專案底下,也不說給別支聽(afb95 0f6ba4991 L1)
      if (r.ok && r.body && !openName && typeof r.body.name === 'string') openName = r.body.name; // 只帶 id 打開的(dfw:go)
      // 讀不到的情形和清單同一種畫法(draw);404:專案不在了,回清單
      if (r.ok && r.body && Array.isArray(r.body.items)) { tree = r.body; drawTree(); loadProg(); loadRb(); loadSide(); }
      else if (r.status === 404) closeProject();
      else if (r.code === 'plugin_off' || r.code === 'dev_flow_unavailable' || r.code === 'offline' || r.status === 401 || r.status === 403) {
        draw(r.code === 'plugin_off' ? 'plugin_off' : r.code === 'dev_flow_unavailable' ? 'unavailable' : r.code === 'offline' ? 'offline' : 'no_credential', null, r.message);
      } else treeSay(W.e_tree_read);
      if (r.ok) document.dispatchEvent(new CustomEvent('dfw:items', { detail: { project: of, rev: tree ? Number(tree.tree_rev) || 0 : 0 } })); // 名字讀到了、自己做完一件事:等你的清單(dev-flow-shell.js)跟著
    } finally {
      treeBusy = false;
      if (treeAgain) { treeAgain = false; loadTree(); }
    }
  }

  // 改樹的一次:每次新鑰匙;連不上之後同一件事再按,送同一把(不會改兩次)
  let actPending = null, acting = false;
  const WHY_WORDS = { not_current: 'e_not_current', empty_small_item: 'e_empty_item', revision_mismatch: 'e_stale', item_cycle: 'e_cycle', too_deep: 'e_deep', already_skipped: 'e_skipped', already_deferred: 'e_skipped', last_major: 'e_last', step_moved: 'e_moved', parent_deferred: 'e_up_aside', name: 'e_name', how_to_test: 'e_test', est_min: 'e_est', why: 'e_why', idem_conflict: 'e_conflict', task_rules_too_many: 'ta_e_many', line_text: 'rb_e_line' };
  // ask:正在做的先問(409 item_running),什麼都還沒寫
  async function send(body, done, ask) {
    if (acting) return;
    const sig = JSON.stringify(body);
    const key = actPending && actPending.sig === sig ? actPending.key : newKey();
    actPending = { sig, key };
    acting = true;
    let r;
    try { r = await call('POST', '/api/v1/act', Object.assign({}, body, { idem_key: key })); } finally { acting = false; }
    if (r.code === 'offline') return treeSay(W.e_net_act); // 不確定改了沒:留著同一把鑰匙
    actPending = null;
    if (r.ok) { treeSay(''); if (done) done(); drawnTree = null; return loadTree(); }
    if (ask && r.status === 409 && r.code === 'item_running') { treeSay(''); return ask(Array.isArray(r.body.running) ? r.body.running : []); }
    if (ui.skipAsk) { ui.skipAsk = null; drawTree(); } // 沒做成:回到打原因那一步,再按會重新問
    if (r.status === 409 && r.code === 'plugin_off') return draw('plugin_off');
    if (r.status === 401) return draw('no_credential');
    if (r.status === 403) return treeSay(W.e_page_act);
    if (r.code === 'test_line_missing') { treeSay(fill(W.e_line_gone, { n: Number(r.body.line) || '' })); return loadTree(); }
    const w = Object.prototype.hasOwnProperty.call(WHY_WORDS, r.code) ? WHY_WORDS[r.code] : '';
    treeSay(w ? W[w] : W.e_other_act);
    if (r.code === 'revision_mismatch' || r.code === 'step_moved') loadTree(); // 別處先改了:重讀
  }

  const moveTo = (it, parent, position) => send({ type: 'dev_flow_item_move', item: it.id, parent: parent || null, position, tree_rev: tree.tree_rev });

  function moveSelect(it) {
    const sel = el('select', 'dfsel');
    sel.setAttribute('aria-label', W.move_to);
    const add = (value, text) => { const o = el('option', '', text); o.value = value; sel.appendChild(o); };
    add('#', W.move_to);
    const mine = under(it.id), deep = depthUnder(it.id);
    if (it.parent) add('', W.top);
    for (const c of items().slice().sort((a, b) => a.level - b.level || a.ord - b.ord)) {
      if (c.id === it.id || mine.has(c.id) || c.id === (it.parent || '') || c.level + 1 + deep > 3) continue;
      add(c.id, [layerWord(c), String(c.name || '')].filter(Boolean).join(' · '));
    }
    sel.addEventListener('change', () => {
      if (sel.value === '#') return;
      const p = sel.value;
      moveTo(it, p, kids(p).filter((k) => k.id !== it.id).length + 1);
    });
    return sel;
  }

  // 打到一半的字放這裡:別人的進度一動、樹一變就重畫,字要還在(18992 12020eb69 M1);打開那一塊時從頭
  const TYPED = { skip: '', text: {}, gone: {}, more: '', was: '', turn: 0 }; // was:打開時那幾條的樣子;turn:每開、每關一次「先不做」加一,晚到的回答認得出不是這一次
  function linesBox(it) {
    const box = el('div', 'dflines');
    const rows = [];
    for (const l of Array.isArray(it.tests) ? it.tests : []) {
      const r = el('div', 'dfln');
      r.appendChild(el('span', 'dfno', fill(W.line_no, { n: Number(l.n) })));
      const inp = el('input', 'dfin'); inp.type = 'text'; inp.value = own(TYPED.text, l.n) ? TYPED.text[l.n] : String(l.text || ''); inp.setAttribute('aria-label', fill(W.line_no, { n: Number(l.n) }));
      inp.addEventListener('input', () => { TYPED.text[l.n] = inp.value; });
      r.hidden = TYPED.gone[l.n] === true;
      r.appendChild(inp);
      r.appendChild(btn(W.del, () => { TYPED.gone[l.n] = true; r.hidden = true; }));
      rows.push({ n: Number(l.n), inp, r });
      box.appendChild(r);
    }
    const more = el('textarea', 'dfin dfta'); more.placeholder = W.new_lines; more.rows = 2; more.value = TYPED.more;
    more.addEventListener('input', () => { TYPED.more = more.value; });
    box.appendChild(more);
    box.appendChild(btn(W.save, () => {
      // 留下的條帶原來的條號(改字不改號);拿掉的不送(AIB 留空號);新的不帶條號(AIB 給下一個沒用過的號)
      const tests = rows.filter((x) => !x.r.hidden).map((x) => ({ n: x.n, text: x.inp.value.trim() })).filter((x) => x.text);
      for (const t of more.value.split('\n').map((v) => v.trim()).filter(Boolean)) tests.push({ text: t });
      if (!tests.length) return treeSay(W.e_test);
      const now = JSON.stringify(it.tests); // 打字時別的頁面改過這幾條:先說,再按一次才蓋過去(18992 0e43706a7 N1)
      if (TYPED.was !== now) { TYPED.was = now; return treeSay(W.e_stale); }
      send({ type: 'dev_flow_item_edit', item: it.id, rev: it.rev, tests }, () => { ui.lines = ''; });
    }, 'g'));
    return box;
  }

  // 先不做(3.3.8):哪裡按都是同一個動作。自己的看 aside;upAside:上層先不做了;
  //   held:AIB 自己跟著先不做、下面還有人先不做的,加回下面任一項它就回來,單獨加回它沒有用
  const itemOf = (id) => items().find((i) => i.id === id);
  const upAside = (it) => { for (let p = itemOf(it.parent), n = 0; p && n < 6; p = itemOf(p.parent), n++) if (p.aside) return true; return false; };
  const held = (it) => !!it.aside && it.aside.by_flow === true && [...under(it.id)].some((id) => { const a = itemOf(id).aside; return !!a && a.by_flow !== true; });
  // 正在做的先問的那一列(3.3.9):樹、卡片、拆解頁同一支。確定要看過才按得到:
  //   真的畫出來 1 秒內「確定」不能按,焦點放第一句;時間到只把鈕打開,不重畫;別人讓畫面重畫,從第一次畫出來算起。
  //   席的代號不上畫面。送回去的是問過的那幾個(item / who / cell),照 AIB 給的順序,多了沒問過的 AIB 會再問
  const SHOWN = new WeakMap(), HOLD_MS = 1000;
  const runSeen = (ask) => ask.running.map((x) => ({ item: x.item, who: x.who, cell: x.cell }));
  function runAsk(ask, o) { // o:{ item, name(id), line, ok, cancel, yes, no }
    if (!SHOWN.has(ask)) SHOWN.set(ask, performance.now());
    const box = el('div', 'dfask dfrun'), b = el('div', 'dfbtns'), fresh = ask.running.filter((x) => x.new === true);
    if (fresh.length) box.appendChild(el('p', 'dfempty dfnew', W.run_changed));
    for (const x of fresh.concat(ask.running.filter((y) => y.new !== true))) {
      const p = el('p', 'dfempty'), name = x.item === o.item ? '' : o.name(x.item);
      if (x.new === true) p.appendChild(el('span', 'dflv', W.run_new));
      p.appendChild(el('span', '', (name ? name + ':' : '') + fill(o.line, { cell: HELP.cell(x) })));
      box.appendChild(p);
    }
    const first = box.querySelector('p'), left = SHOWN.get(ask) + HOLD_MS - performance.now(), go = btn(o.ok, o.yes, 'g');
    if (first) first.tabIndex = -1;
    if (left > 0) { go.disabled = true; setTimeout(() => { go.disabled = false; }, left); }
    b.appendChild(go); b.appendChild(btn(o.cancel, o.no));
    box.appendChild(b);
    return box;
  }
  // 重畫前先記焦點,畫完放回:剛問的放第一句(在別的框打字就不搶);問過的留在原來那一個(那一句、確定、取消)
  const runParts = (box) => Array.from(box.querySelectorAll('[tabindex], button'));
  function runHold(ask, find) {
    const now = document.activeElement, loose = !now || now === document.body, box = loose ? null : now.closest('.dfrun, .dfwhy');
    const i = box ? runParts(box).indexOf(now) : -1, fresh = !!ask && !SHOWN.has(ask);
    return () => {
      const to = ask && (box || (loose && fresh)) ? find() : null;
      if (!to) return;
      const all = runParts(to), at = fresh ? all[0] : all[i];
      if (at) (at.disabled ? all[0] : at).focus();
    };
  }
  function skipSend(it, asked) { // asked:問的那一次,確定時照它第一次送的那一份送,不重讀輸入框(18992 780960807 N2)
    const at = PROG.card, turn = TYPED.turn, body = asked ? Object.assign({}, asked.body, { running_ok: true, running_seen: runSeen(asked) }) : { type: 'dev_flow_item_defer', item: it.id, tree_rev: tree.tree_rev, reason: TYPED.skip.trim() };
    send(body, () => { ui.skip = ''; ui.skipAsk = null; }, (running) => {
      if (ui.skip !== it.id || PROG.card !== at || TYPED.turn !== turn) return; // 等回答時按了取消、換了或關了卡片:不問,當作取消
      ui.skipAsk = { item: it.id, running, body: asked ? asked.body : body }; drawTree();
    });
  }
  function skipBox(it) {
    if (ui.skipAsk && ui.skipAsk.item === it.id) {
      return runAsk(ui.skipAsk, {
        item: it.id, name: (id) => String((itemOf(id) || {}).name || ''), line: W.running, ok: W.skip_go, cancel: W.cancel,
        yes: () => { if (ui.skipAsk) skipSend(it, ui.skipAsk); }, no: () => { ui.skip = ''; ui.skipAsk = null; TYPED.turn += 1; drawTree(); },
      });
    }
    const f = el('div', 'dfln dfwhy');
    const inp = el('input', 'dfin'); inp.type = 'text'; inp.placeholder = W.skip_why; inp.setAttribute('aria-label', W.skip_why); inp.value = TYPED.skip;
    inp.addEventListener('input', () => { TYPED.skip = inp.value; });
    f.appendChild(inp);
    f.appendChild(btn(W.skip_go, () => {
      const why = inp.value.trim();
      if (!why || [...why].length > 200) return treeSay(W.e_why);
      skipSend(it);
    }, 'g'));
    f.appendChild(btn(W.cancel, () => { ui.skip = ''; TYPED.turn += 1; drawTree(); }));
    return f;
  }

  function itemRow(it, idx, count) {
    const li = el('li', 'dfit' + (it.aside || upAside(it) ? ' skip' : ''));
    li.setAttribute('data-item', it.id);
    const head = el('div', 'dfithead');
    if (layerWord(it)) head.appendChild(el('span', 'dflv', layerWord(it)));
    head.appendChild(el('span', 'dfnm', String(it.name || '')));
    if (it.est_min) head.appendChild(el('span', 'dfat', fill(W.min, { n: Number(it.est_min) })));
    if (it.aside) {
      const why = it.aside.by_flow === true ? W.why_all : String(it.aside.reason || '');
      const sk = el('span', 'dfst', why ? fill(W.skipped, { why }) : W.skip);
      sk.title = fmtAt(it.aside.at);
      head.appendChild(sk);
    } else if (upAside(it)) head.appendChild(el('span', 'dfst', W.up_aside)); // 上層先不做,下面的不能看起來還在做(aeb5c ede5d241e M1)
    li.appendChild(head);
    itemActs(li, it, idx, count);
    const sub = kids(it.id);
    if (sub.length) {
      const ul = el('ul', 'dftree dfsub');
      sub.forEach((c, i) => ul.appendChild(itemRow(c, i, sub.length)));
      li.appendChild(ul);
    }
    return li;
  }
  // 一項的動作:第 3 站的那一列和點開的卡片同一支(3.3.5 r3 M1);card:在卡片裡,「加在這下面」的表單在第 3 站,不放
  function itemActs(li, it, idx, count, card) {
    const bar = el('div', 'dfbtns');
    const up = btn(W.up, () => moveTo(it, it.parent, idx)); up.disabled = idx === 0; bar.appendChild(up);
    const down = btn(W.down, () => moveTo(it, it.parent, idx + 2)); down.disabled = idx === count - 1; bar.appendChild(down);
    if (!brokenDown()) bar.appendChild(moveSelect(it)); // 拆解過的樹只在同一個上層裡換順序
    if (typeof it.follows === 'string') bar.appendChild(assignSelect(it));
    const n = Array.isArray(it.tests) ? it.tests.length : 0;
    bar.appendChild(btn(fill(W.tests_btn, { n }), () => { ui.lines = ui.lines === it.id ? '' : it.id; Object.assign(TYPED, { text: {}, gone: {}, more: '', was: JSON.stringify(it.tests) }); drawTree(); }));
    const free = !it.aside && !upAside(it); // 自己或上層先不做了:沒有先不做、組隊、驗收
    if (free) bar.appendChild(btn(W.skip, () => { ui.skip = it.id; ui.skipAsk = null; TYPED.skip = ''; TYPED.turn += 1; drawTree(); }));
    else if (held(it)) bar.appendChild(el('span', 'dfat', W.back_below));
    else if (it.aside) bar.appendChild(btn(W.unskip, () => send({ type: 'dev_flow_item_undefer', item: it.id, tree_rev: tree.tree_rev })));
    if (!card && own(LAYER, it.layer) && it.layer !== (brokenDown() ? 'task' : 'subtask')) bar.appendChild(btn(W.under_here, () => { ui.under = it.id; drawTree(); $('dfAddName').focus(); }));
    if (free) { const tb = btn(W.t_team, () => { ui.team = ui.team === it.id ? '' : it.id; drawTree(); }); tb.disabled = TEAM.running; bar.appendChild(tb); }
    if (free && n) bar.appendChild(btn(W.a_btn, () => { ui.accept = ui.accept === it.id ? '' : it.id; if (ui.accept) accOpen(it); drawTree(); }));
    if (Array.isArray(it.task_rules) && isTask(it)) bar.appendChild(btn(fill(W.ta_btn, { n: it.task_rules.length }), () => { ui.rules = ui.rules === it.id ? '' : it.id; TR.item = ''; drawTree(); }));
    li.appendChild(bar);
    if (ui.rules === it.id) li.appendChild(taskRulesBox(it));
    if (ui.skip === it.id) li.appendChild(skipBox(it));
    if (ui.team === it.id) li.appendChild(teamBox(it));
    if (ui.lines === it.id) li.appendChild(linesBox(it));
    if (ui.accept === it.id) li.appendChild(accBox(it));
  }

  // ── 規章選單與另加規章(FLOW 2.2.1、2.2.3)──
  // 2.2.1 拆解頁每一列照哪一種規章:沒選的灰字「跟上層:X」。X 是 AIB 用 rulebook_of 找到的(follows;上一層的 follows,
  //   最上層是專案的 tree.rulebook),頁面不自己往上找。換了照補審先問(bfSend);送 null = 跟上層
  function aboveOf(it) { const p = it.parent ? items().find((x) => x.id === it.parent) : null; return p ? p.follows : tree && tree.rulebook; }
  function assignSelect(it) {
    const own = typeof it.assigned === 'string' && it.assigned ? it.assigned : '';
    const sel = el('select', 'dfsel' + (own ? '' : ' dffollow'));
    sel.setAttribute('aria-label', W.as_lab);
    const up = el('option', '', fill(W.as_follow, { name: rbNameOf(own ? aboveOf(it) : it.follows) }));
    up.value = '';
    sel.appendChild(up);
    for (const b of RB.list) if (!b.deleted || b.id === own) { const o = el('option', '', rbName(b)); o.value = String(b.id); sel.appendChild(o); }
    sel.value = own;
    sel.addEventListener('change', () => bfSend({ type: 'dev_flow_rulebook_assign', target: { item: it.id }, rulebook: sel.value || null }, loadTree));
    return sel;
  }
  // 2.2.3 任務另加規章:只有任務;只收 {text}、整份送、最多 10 條;只能加,下一步才看到
  const TR = { item: '', lines: [] };
  const isTask = (it) => it.task === true;
  function trDraw() { drawnTree = null; drawTree(); }
  function taskRulesBox(it) {
    if (TR.item !== it.id) { TR.item = it.id; TR.lines = it.task_rules.map((r) => String((r && r.text) || '')); }
    const box = el('div', 'dflines');
    box.appendChild(el('span', 'dfat', W.ta_note));
    TR.lines.forEach((t, j) => {
      const row = el('div', 'dfln');
      const inp = el('input', 'dfin');
      inp.type = 'text'; inp.maxLength = 200; inp.value = t;
      inp.addEventListener('input', () => { TR.lines[j] = inp.value; }); // 打字不重畫(重畫會掉游標)
      row.appendChild(inp);
      row.appendChild(btn(W.rb_del, () => { TR.lines.splice(j, 1); trDraw(); }));
      box.appendChild(row);
    });
    const bar = el('div', 'dfbtns');
    const add = btn(W.ta_add, () => { TR.lines.push(''); trDraw(); });
    add.disabled = TR.lines.length >= 10;
    bar.appendChild(add);
    bar.appendChild(btn(W.ta_save, () => taskRulesSave(it), 'g'));
    box.appendChild(bar);
    return box;
  }
  function taskRulesSave(it) {
    const rules = TR.lines.map((t) => String(t).trim()).filter(Boolean);
    if (rules.length > 10) return treeSay(W.ta_e_many);
    if (rules.some((t) => [...t].length > 200)) return treeSay(W.rb_e_line);
    send({ type: 'dev_flow_task_rules_set', item: it.id, rules: rules.map((text) => ({ text })) }, () => { ui.rules = ''; TR.item = ''; });
  }
  // ── 規章選單完 ──

  // 中文、日文、韓文組字到一半不重畫(重畫會斷),組完再畫(afb95 0e43706a7 N1)
  const IME = { el: null, due: false };
  const composing = () => !!IME.el && IME.el.isConnected && document.activeElement === IME.el;
  function drawTree() {
    if (composing()) { IME.due = true; return; }
    const sig = JSON.stringify([openId, tree, ui, TEAM.rows, TEAM.note, !!TEAM.brands, TEAM.fail]);
    if (document.hidden || sig === drawnTree || !tree) return; // 藏起來不畫;一樣不動
    drawnTree = sig;
    drawn = null;
    const back = runHold(ui.skipAsk, () => $(PROG.card ? 'dfCdActs' : 'dfTreeRows').querySelector('.dfrun'));
    $('dfNote').hidden = true; $('dfList').hidden = true; $('dfForm').hidden = true; $('dfTree').hidden = false;
    $('dfTreeName').textContent = openName;
    const rows = $('dfTreeRows');
    rows.textContent = '';
    const top = kids('');
    top.forEach((c, i) => rows.appendChild(itemRow(c, i, top.length)));
    $('dfTreeEmpty').hidden = top.length > 0;
    const at = items().find((i) => i.id === ui.under);
    if (!at) ui.under = '';
    $('dfAddHead').textContent = at ? fill(W.add_under, { name: String(at.name || '') }) : W.add_top;
    $('dfAddTop').hidden = !at;
    drawHere();
    if (PROG.card) drawActs();
    back();
  }
  // 點開的卡片:這一項的動作,合回、單子、等磁碟也在。進度變了只重畫後面這一列(row),上面打到一半的字和焦點不動
  const ACTS = { item: '', row: null };
  function drawActs(moved) {
    const box = $('dfCdActs'), it = items().find((i) => i.id === PROG.card), same = it ? kids(it.parent) : [];
    if (moved && it && ACTS.row && ACTS.item === it.id) return keepFocus(ACTS.row, () => actsRow(it));
    keepFocus(box, () => {
      box.textContent = ''; box.hidden = !it; ACTS.row = null;
      if (!it) return;
      box.appendChild(el('h3', '', W.cd_acts));
      itemActs(box, it, same.findIndex((i) => i.id === it.id), same.length, true);
      ACTS.item = it.id; ACTS.row = el('div', 'dfbtns dfcdrv'); box.appendChild(ACTS.row);
      actsRow(it);
      document.dispatchEvent(new CustomEvent('dfw:acts', { detail: { box, item: it.id } })); // 拆解、組隊那兩站的動作:外框放帶過去的鈕
    });
  }
  function actsRow(it) {
    const p = PROG.got[it.id], row = ACTS.row;
    row.textContent = '';
    if (p && p.resource && typeof p.resource === 'object') resRow(row, it, p.resource);
    if (PROG.more[it.id]) reviewRow(row, it, PROG.more[it.id]);
    row.hidden = !row.childNodes.length;
  }
  // 重畫後焦點回到同名的那一顆;不在了、不能按、同名的多一顆或少一顆,就放「關閉」,不放到別的動作上
  function keepFocus(box, redraw) {
    const name = (x) => [x.tagName, x.getAttribute('aria-label') || x.placeholder || (x.tagName === 'SELECT' ? '' : x.textContent)].join(' ');
    const now = document.activeElement, all = () => Array.from(box.querySelectorAll('button, select, input, textarea, summary'));
    const had = all().includes(now), key = had ? name(now) : '', was = all().filter((x) => name(x) === key), caret = had && typeof now.selectionStart === 'number' ? [now.selectionStart, now.selectionEnd] : null;
    redraw();
    if (!had) return;
    const like = all().filter((x) => name(x) === key), to = like.length === was.length ? like[was.indexOf(now)] : null;
    if (!to || to.disabled) return $('dfCardClose').focus();
    to.focus();
    if (caret) to.setSelectionRange(caret[0], caret[1]);
  }
  // 卡片開著時,要你回答的確認(dfAsk)搬進卡片,關了搬回去:不問在卡片後面
  function askMove(inCard) { const a = $('dfAsk'), to = $(inCard ? 'dfCdActs' : 'dfTreeMsg'); to.parentNode.insertBefore(a, to); }
  // 3.3.5「等你」那一段按「去看」:那一項的驗收、組隊就在那裡打開;同一支 accBox、teamBox,不另寫一份
  function drawHere() {
    const box = $('dfHere'), it = items().find((i) => i.id === ui.here);
    box.textContent = ''; box.hidden = !it;
    if (!it) return;
    const top = el('div', 'dfithead');
    top.appendChild(el('span', 'dfnm', String(it.name || '')));
    top.appendChild(btn(W.tr_fold, () => { ui.here = ''; ui.accept = ''; if (!TEAM.running) ui.team = ''; drawTree(); }));
    box.appendChild(top);
    if (ui.accept === it.id) box.appendChild(accBox(it));
    if (ui.team === it.id) box.appendChild(teamBox(it));
  }
  function showHere(id, what) {
    if (what === 'side') { // 同意新任務的鈕在左邊的樹,那個小項目的「加一個任務」裡
      const byId = {};
      for (const r of sideRows()) byId[r.id] = r;
      for (let p = byId[id], n = 0; p && n < 6; p = byId[p.parent || ''], n++) SIDE.open[p.id] = true;
      SIDE.fold = false; SIDE.tab = 'running'; ADD.at = id; ADD.note = '';
      sideKeep(); drawSide();
      return; // 捲到哪、焦點放哪:外框做(dev-flow-shell.js 的 land)
    }
    const it = items().find((i) => i.id === id);
    if (!it) return;
    ui.here = id; ui.accept = ''; if (!TEAM.running) ui.team = '';
    if (what === 'accept') { ui.accept = id; accOpen(it); } else if (!TEAM.running) ui.team = id;
    drawTree();
    document.dispatchEvent(new CustomEvent('dfw:at', { detail: { at: 'dev', fold: 'wait' } }));
  }

  function addItem(ev) {
    ev.preventDefault();
    const name = $('dfAddName').value.trim();
    if (!name) return treeSay(W.e_empty);
    if ([...name].length > 200) return treeSay(W.e_long);
    const how = $('dfAddTests').value.split('\n').map((v) => v.trim()).filter(Boolean).join('\n');
    if (!how) return treeSay(W.e_test);
    const est = $('dfAddEst').value.trim();
    const body = { type: 'dev_flow_item_add', project: openId, name, how_to_test: how };
    if (ui.under) body.parent = ui.under;
    if (est) {
      const m = Number(est);
      if (!Number.isInteger(m) || m < 1 || m > 10000) return treeSay(W.e_est);
      body.est_min = m;
    }
    send(body, () => { $('dfAddName').value = ''; $('dfAddTests').value = ''; $('dfAddEst').value = ''; });
  }

  // ── 進度(甲段其餘 做法 r2 §B,3.2.1 / 3.2.2):每個任務一列,直列不畫圖 ──
  const EV_PROG = ['dev_flow.step.moved', 'dev_flow.ticket.filed', 'dev_flow.ask', 'dev_flow.item.sent_back', 'dev_flow.lookback', 'dev_flow.run.aside']; // aib-core flowrec::event;帶 project_id
  const EV_BACK = ['seat.rejoined', 'seat.restarted']; // AI 回來了(revive.rs):等你叫回的那一列會變
  const PROG_STATE = { idle: 'p_idle', working: 'p_working', waiting: 'p_waiting', waiting_back: 'p_back', waiting_callback: 'p_callback', interrupted: 'p_off', wait_resource: 'p_res', waiting_you: 'p_you' };
  const PROG = { got: {}, bad: {}, more: {}, look: {}, roles: {}, drawn: null, draws: 0, busy: false, again: false, t: 0, shut: false }; // shut:那一段收著或不在那一站(3.3.5 L5),不逐項讀
  // R23:格的內部代號不上畫面;認得的換成四語的字,不認得的(新版規章的格)說「其他步驟」
  const CELL_WORD = { claim: 'c_claim', code: 'c_code', review_other: 'c_review', lookback: 'c_lookback', ask: 'c_ask' };
  const cellWord = (c) => W[Object.prototype.hasOwnProperty.call(CELL_WORD, c) ? CELL_WORD[c] : 'c_other'];
  // 任務照樹的順序;先不做的(自己或上層)不列,跟左樹算的同一份(put_aside,AIB 算)
  function tasks() { const out = []; const walk = (p) => { for (const c of kids(p)) { if (c.task === true && !c.put_aside) out.push(c); walk(c.id); } }; walk(''); return out; }
  function dur(ms) { const m = Math.floor((Number(ms) || 0) / 60000); if (m < 1) return W.d_lt1; const h = Math.floor(m / 60); return h ? fill(m % 60 ? W.d_hm : W.d_h, { h, m: m % 60 }) : fill(W.d_m, { m }); }
  function progRow(it, p, bad) {
    const li = el('li', 'dfrow dfpg');
    li.setAttribute('data-item', it.id);
    li.appendChild(el('span', 'dfnm', String(it.name || '')));
    const extra = Array.isArray(it.task_rules) ? it.task_rules.length : 0; // 2.2.3 任務名旁「+N 條」
    if (extra) li.appendChild(el('span', 'dfst', fill(W.ta_plus, { n: extra })));
    if (bad || !p) { li.appendChild(el('span', 'dfat', bad ? W.p_bad : W.loading)); return li; }
    const k = p.resting && p.state === 'working' ? 'p_resting' : Object.prototype.hasOwnProperty.call(PROG_STATE, p.state) ? PROG_STATE[p.state] : 'p_unknown';
    li.appendChild(el('span', 'dfst' + (p.state === 'waiting_callback' || p.state === 'waiting_you' || k === 'p_resting' ? ' bad' : ''), W[k]));
    if (p.resource && typeof p.resource === 'object') resRow(li, it, p.resource);
    li.appendChild(el('span', 'dfat', p.cell ? fill(W.p_cell, { cell: cellWord(String(p.cell)) }) : W.p_nocell));
    li.appendChild(el('span', 'dfat', fill(W.p_spent, { t: dur(p.ms) }) + (p.estimated ? W.p_est : '')));
    if (p.since) li.appendChild(el('span', 'dfat', fill(W.p_since, { at: fmtAt(p.since) })));
    // 7.1.2 6.4:回來之後等 AI 第一個動作(AIB 聽到它跑指令或改檔)才算做事;不出動作事件的 AI 就一直等
    if (p.state === 'waiting_back') li.appendChild(el('span', 'dfat', W.p_from_act));
    const cells = Array.isArray(p.cells) ? p.cells.filter((c) => c && typeof c === 'object') : [];
    if (cells.length) li.appendChild(el('span', 'dfat dfcells', cells.map((c) => cellWord(String(c.cell || '')) + ' ' + dur(c.ms)).join(' · ')));
    const m = PROG.more[it.id];
    if (m) reviewRow(li, it, m);
    if (p.cell === 'lookback') lookRow(li, PROG.look[it.id], it.id);
    if (typeof AibGraph === 'object' && AibGraph) { li.appendChild(btn(PG.id === it.id ? W.gr_close : W.gr_open, () => progGraph(it.id))); if (PG.id === it.id) li.appendChild(progGraphBox()); }
    return li;
  }
  // 2.3.4(做法 r3 §4):「看圖」= 這一輪那一版的唯讀圖(GET items/{id}/graph:哪一版、座標、線、每格顏色與時間都是 AIB 算的);
  //   一次開一張;已結束的一輪粒子不動。圖上方寫從第幾版開始、現在照第幾版(一樣就不寫);走過、這一版沒有的格列在圖下
  const PG = { id: '', got: null, bad: false, view: null };
  async function progGraph(id) {
    if (PG.id === id) { PG.id = ''; PG.got = null; PG.bad = false; PROG.drawn = null; return drawProg(); }
    PG.id = id; PG.got = null; PG.bad = false;
    await progGraphRead(id);
  }
  async function progGraphRead(id) {
    const r = await call('GET', '/api/v1/dev-flow/items/' + encodeURIComponent(id) + '/graph');
    if (PG.id !== id) return; // 讀的時候換了一張
    PG.got = r.ok && r.body && Array.isArray(r.body.cells) && r.body.layout ? r.body : null;
    PG.bad = !PG.got;
    PROG.drawn = null; drawProg();
  }
  function progGraphBox() {
    const box = el('div', 'df-graph');
    if (PG.view) { PG.view.destroy(); PG.view = null; }
    if (PG.bad) { box.appendChild(el('span', 'dfst bad', W.gr_bad)); return box; }
    const g = PG.got;
    if (!g) { box.appendChild(el('span', 'dfat', W.loading)); return box; }
    const n = Number(g.from_version) || 0, m = Number(g.version) || 0;
    if (n && m && n !== m) box.appendChild(el('p', 'df-graph-note', fill(W.gr_from_to, { n, m })));
    PG.view = AibGraph.create(box, { lang, editable: false, power: powerRead });
    PG.view.show(g, g.ended !== true);
    const miss = Array.isArray(g.missing) ? g.missing.map(String) : [];
    if (miss.length) box.appendChild(el('p', 'df-graph-note', fill(W.gr_missing, { list: miss.map(cellWord).join('、') })));
    return box;
  }
  // 電源:graph.js 只在開始畫粒子、回到看得見時叫它(R2 不計時);AIB 快取 5 秒
  async function powerRead() { const r = await call('GET', '/api/v1/power'); return r.ok && r.body ? r.body : null; }
  // 回頭看(FLOW 3.2.3 做法 r4 §4):第五格交的單,照 GET /api/v1/dev-flow/items/{id}/lookbacks 最後一張;
  //   主項目幾 % 是 AIB 算的;調整、建議、每則訊息怎麼處理、總結是 AI 的字,只走 textContent;不寫席號、訊息號(R23)
  function lookRow(li, l, id) {
    const box = el('div', 'dftk');
    box.appendChild(el('span', 'dflv', W.l_head));
    if (l === false) { box.appendChild(el('span', 'dfst bad', W.l_bad)); li.appendChild(box); return; }
    if (!l || typeof l !== 'object') { box.appendChild(el('span', 'dfat', W.l_wait)); li.appendChild(box); return; }
    const partial = l.status === 'partial';
    box.appendChild(el('span', 'dfst' + (partial ? ' bad' : ''), partial ? W.l_partial : W.l_ok));
    box.appendChild(el('span', 'dfat', fill(W.l_pct, { n: Number(l.done_pct) || 0 })));
    const moved = Array.isArray(l.others_moved) ? l.others_moved.length : 0;
    box.appendChild(el('span', 'dfat', fill(W.l_moved, { n: moved })));
    box.appendChild(el('div', 'dfbody', W.l_adjust + ' ' + String(l.adjust || '')));
    const sugg = Array.isArray(l.suggestions) ? l.suggestions.map(String) : [];
    box.appendChild(el('div', 'dfbody', sugg.length ? W.l_sugg + ' ' + sugg.join(' / ') : W.l_no_sugg));
    const read = Array.isArray(l.read) ? l.read.filter((x) => x && typeof x === 'object') : [];
    if (read.length) box.appendChild(el('div', 'dfbody', W.l_read + ' ' + read.map((x) => String(x.how || '')).join(' / ')));
    box.appendChild(el('div', 'dfbody', W.l_summary + ' ' + String(l.summary || '')));
    box.appendChild(cameOf(id, true)); cameMark(box);
    li.appendChild(box);
  }
  // 等資源(§C):差多少(AIB 已進位到 0.1 GB)或讀不到空間;等滿 24 小時是等你按。「再看一次」每按一次新鑰匙,送完重讀
  const gbText = (x) => String(Math.round(Number(x) * 10) / 10);
  function resWords(r) {
    const asked = r.state === 'asked', unread = r.short_gb === null || r.short_gb === undefined;
    if (unread) return asked ? W.p_you_unread : W.p_res_unread;
    return fill(asked ? W.p_you_short : W.p_res_short, { gb: gbText(r.short_gb) });
  }
  function resRow(li, it, r) {
    li.appendChild(el('span', 'dfat dfres', resWords(r)));
    const b = el('button', 'k', W.p_recheck);
    b.type = 'button';
    b.addEventListener('click', () => recheck(it));
    li.appendChild(b);
    // 3.4.4:空間不夠,列寫的那位 AI 自己資料夾裡可清的(清單在下面「卡在資源上」;那一段不在時不畫)
    const w = (PROG.roles[it.id] || [])[0];
    if (w && typeof listClean === 'function') li.appendChild(btn(W.q_clean, () => { if (PROG.card) { closeCard(); document.dispatchEvent(new CustomEvent('dfw:at', { detail: { at: 'dev', fold: 'res' } })); } listClean(w); }));
  }
  const RC = { busy: false, sent: 0 };
  async function recheck(it) {
    if (RC.busy) return;
    RC.busy = true;
    let r;
    try { r = await call('POST', '/api/v1/act', { type: 'dev_flow_item_recheck', item: it.id, idem_key: newKey() }); RC.sent++; } finally { RC.busy = false; }
    if (r && r.status === 409 && r.code === 'plugin_off') return draw('plugin_off');
    if (!r || !r.ok) treeSay(W.p_recheck_bad); // 連不上或沒看成:再按一次是新的一次(只是看,不會多做事)
    loadProg();
  }
  // 單子與審查(FLOW 3.1 做法 r3 §2、§5):每一欄標 AIB 核過 / AI 說的 / 沒辦法核(種類是 AIB 給的,頁面不自己判斷);
  //   「沒有測試紀錄」、範圍外標紅;單子內容是 AI 的字,只走 textContent。合回只在 AIB 說亮了(review.lit)才出現,
  //   按下只送項目和新鑰匙,合哪一顆頭碼由 AIB 帶(不由頁面帶);送完重讀進度
  const TK_KINDS = { claim: 'k_claim', done: 'k_done', review: 'k_review', verdict: 'k_verdict' };
  const TK_MARK = { checked: 'kd_checked', said: 'kd_said', cannot: 'kd_cannot' };
  const TK_FIELDS = ['head', 'head_now', 'files', 'out_of_scope', 'before_claim', 'before_commits', 'test_files', 'test_runs', 'uncommitted'];
  const TK = { open: {}, busy: false, steps: {} };
  // 2.2 §2 單子照的版本(〔r3 N1〕連當時 AI 讀的語言):發它的那一步 = 單子之前的最後一步(不算它自己推的那一步),
  //   那一步 AIB 記的規章、第幾版、語言;頁面不猜。打開單子才讀 steps
  async function tkSteps(id) {
    const r = await call('GET', '/api/v1/dev-flow/items/' + encodeURIComponent(id) + '/steps');
    if (r.ok && r.body && Array.isArray(r.body.steps)) { TK.steps[id] = r.body.steps.filter((x) => x && typeof x === 'object'); PROG.drawn = null; drawProg(); }
  }
  function stepOf(steps, t) { let got = null; for (const s of steps) if (s.ticket !== t.id && String(s.at) <= String(t.at)) got = s; return got; }
  function tkRulebook(s) {
    if (!s || typeof s.ruleset !== 'string') return '';
    const lg = AI_LANGS.find((x) => x[0] === s.ai_lang);
    return fill(W.tk_rb, { name: rbNameOf(s.ruleset), n: Number(s.ruleset_version) || '' }) + (lg ? ' · ' + lg[1] : '');
  }
  const own = (o, k) => !!o && typeof o === 'object' && Object.prototype.hasOwnProperty.call(o, k);
  const short8 = (v) => (typeof v === 'string' && /^[0-9a-f]{40}$/.test(v) ? v.slice(0, 8) : v);
  // 7.1.2 6.2:測試紀錄每條帶 AIB 給的 result(green / red / unclear / running / unheard / none_ran);舊的只有字的算看不出。綠的不加字(刀檔的綠是刀都咬到,不寫「通過」)
  const RUN_MARK = { red: 'r_red', unclear: 'r_unclear', running: 'r_running', unheard: 'r_unheard', none_ran: 'r_none_ran' };
  function runText(x) {
    if (!x || typeof x !== 'object') return String(x) + W.r_unclear;
    const k = x.result === 'unheard' && x.why === 'cut' ? 'r_cut' : own(RUN_MARK, x.result) ? RUN_MARK[x.result] : x.result === 'green' ? '' : 'r_unclear';
    return String(x.command || '') + (k ? W[k] : '');
  }
  const runsBad = (v) => Array.isArray(v) && v.some((x) => !x || typeof x !== 'object' || x.result !== 'green');
  function fieldText(name, v) {
    if (name === 'uncommitted') return W.f_uncommitted_v;
    if (name === 'test_runs' && Array.isArray(v) && v.length) return v.map(runText).join(', ');
    if (name === 'before_commits' && Array.isArray(v) && v.length) return v.map((x) => String(short8(told(x).commit))).join(', ');
    if (Array.isArray(v)) return v.length ? v.map((x) => String(short8(x))).join(', ') : W.f_none;
    return v === null || v === undefined ? '' : String(short8(v));
  }
  function fieldRow(box, name, f, kind) {
    if (!f || typeof f !== 'object') return;
    const noRuns = name === 'test_runs' && kind === 'done' && Array.isArray(f.value) && f.value.length === 0;
    // 7.1.2 6.1:領取前就 commit 的檔,和範圍外一樣標紅、不擋
    const outside = ['out_of_scope', 'before_claim', 'before_commits'].includes(name) && Array.isArray(f.value) && f.value.length > 0;
    const redRuns = name === 'test_runs' && kind === 'done' && runsBad(f.value);
    const mk = own(TK_MARK, f.kind) ? f.kind : 'cannot';
    const row = el('div', 'dftf' + (noRuns || outside || redRuns || mk === 'cannot' ? ' bad' : ''));
    row.appendChild(el('span', 'dfkd ' + mk, W[TK_MARK[mk]]));
    row.appendChild(el('span', 'dfat', W['f_' + name]));
    row.appendChild(el('span', 'dfnm', noRuns ? W.f_no_runs : fieldText(name, f.value)));
    box.appendChild(row);
    if (redRuns) box.appendChild(el('div', 'dftf bad', W.f_runs_alone));
  }
  function ticketBox(m, steps, item) {
    const box = el('div', 'dftk');
    const list = Array.isArray(m.tickets) ? m.tickets.filter((t) => t && typeof t === 'object') : [];
    if (!list.length) box.appendChild(el('p', 'dfempty', W.k_none));
    const lastDone = list.filter((t) => t.kind === 'done').pop();
    for (const t of list) {
      const one = el('div', 'dftone');
      one.appendChild(el('span', 'dflv', W[own(TK_KINDS, t.kind) ? TK_KINDS[t.kind] : 'k_other']));
      one.appendChild(el('span', 'dfat', fmtAt(t.at)));
      const ver = tkRulebook(stepOf(steps, t));
      if (ver) one.appendChild(el('span', 'dfat', ver));
      const c = own(m.checks, t.id) ? m.checks[t.id] : null;
      if (c && (c.verdict === 'pass' || c.verdict === 'fail')) one.appendChild(el('span', 'dfst' + (c.verdict === 'fail' ? ' bad' : ''), W[c.verdict === 'pass' ? 'v_pass' : 'v_fail']));
      const f = c && c.fields && typeof c.fields === 'object' ? c.fields : {};
      for (const name of TK_FIELDS) fieldRow(one, name, own(f, name) ? f[name] : null, t.kind);
      // 2.1.5「這一條不算」只在最新的完成單上:dev-flow-aside.js
      const aside = t === lastDone && window.dfAside ? window.dfAside.lines(item, own(f, 'test_runs') && f.test_runs ? f.test_runs.value : null, m.asides, loadProg) : null;
      if (aside) one.appendChild(aside);
      one.appendChild(el('pre', 'dfbody', String(t.body || '')));
      box.appendChild(one);
    }
    return box;
  }
  function reviewRow(li, it, m) {
    const v = m.review && typeof m.review === 'object' ? m.review : null;
    if (v && v.done) {
      const passed = Array.isArray(v.passed) ? v.passed.length : 0, waiting = Array.isArray(v.waiting) ? v.waiting.length : 0;
      li.appendChild(el('span', 'dfat', fill(W.m_passed, { n: passed, need: Number(v.need) || 0 })));
      if (waiting) li.appendChild(el('span', 'dfat', fill(W.m_wait, { n: waiting })));
      for (const b of Array.isArray(v.sent_back) ? v.sent_back : []) if (b && Number(b.times) >= 3) li.appendChild(el('span', 'dfst bad', fill(W.m_back, { n: Number(b.n), t: Number(b.times) })));
      if (v.lit === true && !heldRow(li, told(v.brings))) { const mb = el('button', 'k g', W.m_merge); mb.type = 'button'; mb.addEventListener('click', () => mergeBack(it)); li.appendChild(mb); }
      // 7.1.2 6.3:AIB 讀了寫的那位現在的版本;審過之後又改了、或讀不到,合回不亮(AIB 說的,頁面不自己判斷)
      if (v.moved === true) li.appendChild(el('span', 'dfst bad', W.m_moved));
      else if (v.not_here === true) li.appendChild(el('span', 'dfst bad', W.m_not_here));
      else if (v.now_unread === true) li.appendChild(el('span', 'dfst bad', W.m_now_unread));
    }
    const open = !!TK.open[it.id];
    const tb = el('button', 'k', open ? W.k_hide : W.k_show);
    tb.type = 'button';
    tb.addEventListener('click', () => { TK.open[it.id] = !open; PROG.drawn = null; drawProg(); if (!open) tkSteps(it.id); });
    li.appendChild(tb);
    if (open) li.appendChild(ticketBox(m, TK.steps[it.id] || [], it.id));
  }
  // 2.4.5 B r10b:按之前就說。會帶進還沒審過的任務或沒人認的提交 ⇒ 不亮合回,說在等哪一項(點了打開它的單子);
  //   只有沒記錄的提交 ⇒ 照亮,旁邊先說幾個、點開看是哪幾個。AIB 沒讀到就什麼都不說,按了 AIB 會再核一次
  function heldRow(li, b) {
    const on = listOf(b.items), why = strays(b);
    for (const x of on) {
      const i = items().find((y) => y.id === x.item);
      if (!i || !i.name) { li.appendChild(el('span', 'dfst', W.m_waits_other)); continue; }
      // 那一項自己已經審過、可以合回了,還是被擋:它審過的那一版沒有這些提交,再等也等不到
      const r = PROG.more[i.id] && PROG.more[i.id].review;
      const go = el('button', 'k', fill(r && r.lit === true ? W.m_lacks : W.m_waits, { name: i.name }));
      go.type = 'button';
      go.addEventListener('click', () => {
        const r2 = PROG.card ? sideRows().find((y) => y.id === i.id) : null;
        TK.open[i.id] = true; PROG.drawn = null;
        if (r2) return openCard(r2); // 在卡片裡:換成那一項的卡片,單子開著(aeb5c 12020eb69 L3)
        drawProg(); tkSteps(i.id);
      });
      li.appendChild(go);
    }
    for (const w of why) li.appendChild(el('span', 'dfst bad', w));
    if (on.length || why.length) return true;
    const u = told(b.unmarked), n = Number(u.n) || 0;
    if (n) {
      const d = el('details', 'dfat');
      d.appendChild(el('summary', '', fill(W.m_unseen, { n })));
      d.appendChild(el('span', 'dfat', (Array.isArray(u.commits) ? u.commits : []).map(String).join(', ')));
      li.appendChild(d);
    }
    return false;
  }
  // 合回的結果(2.4.5 B 做法 r8 一、r10b):會帶進誰的、卡在哪,照 AIB 回的代號寫;不認得的代號寫 m_bad,不露代號(R23)
  const MERGE_WHY = {
    merge_not_ready: 'm_not_ready', head_moved: 'm_head_moved', done_ref_moved: 'm_ref_moved', author_busy: 'm_base_busy',
    base_dirty: 'm_base_dirty', would_overwrite: 'm_in_way', merge_not_begun: 'm_not_begun', folder_in_use: 'm_in_use', git_too_old: 'm_old_git', merge_conflict: 'm_conflict', rollback_running: 'm_rolling', nothing_to_merge: 'm_nothing',
    another_folder: 'm_other_folder', folder_not_read: 'm_no_folder',
    settings_touched: 'm_settings', merge_left_half: 'm_half', base_unsafe: 'm_base_unsafe',
  };
  const sentences = (all) => all.join(/[\u3040-\u30ff\u4e00-\u9fff]/.test(W.m_no) ? '。' : '. ');
  const told = (v) => (v && typeof v === 'object' ? v : {});
  const listOf = (v) => (Array.isArray(v) ? v.map(told) : []);
  // 不是等哪一項審過,要那位 AI 再交一次的:沒人認的提交、改寫過的
  function strays(b) {
    const out = [], loose = listOf(b.nobody).reduce((n, x) => n + (Number(x.n) || 0), 0), redone = listOf(b.rewritten);
    if (loose) out.push(fill(W.m_loose, { n: loose }));
    if (redone.some((x) => x.own !== false)) out.push(W.m_rewritten);
    if (redone.some((x) => x.own === false)) out.push(W.m_rewritten_other);
    return out;
  }
  function mergedWord(body) {
    const b = told(body), n = Number(told(b.unmarked).n) || 0;
    const out = [W.m_merged];
    if (n) out.push(fill(W.m_unmarked, { n }));
    if (b.recorded === false) out.push(W.m_unkept);
    return sentences(out);
  }
  function mergeWhy(r) {
    const code = r ? r.code : '', status = r ? Number(r.status) || 0 : 0;
    if (!status || status >= 500) return W.m_unsure; // 沒等到結果:可能已經合了
    if (status === 400) return W.m_not_here;
    if (code === 'nothing_to_merge' && told(r.body).recorded === false) return sentences([W.m_nothing, W.m_unkept]);
    if (code === 'would_overwrite') return fill(W.m_in_way, { files: (Array.isArray(told(r.body).files) ? r.body.files : []).slice(0, 5).map(String).join('、') });
    if (code !== 'brings_unreviewed') return W[own(MERGE_WHY, code) ? MERGE_WHY[code] : 'm_bad'];
    const b = told(told(r.body).brings);
    const names = listOf(b.items).map((x) => { const i = items().find((y) => y.id === x.item); return i && i.name ? '「' + i.name + '」' : ''; }).filter(Boolean);
    const out = strays(b);
    if (names.length) out.unshift(fill(W.m_brings, { names: names.join('、') }));
    return out.length ? sentences([W.m_no].concat(out, W.m_then)) : W.m_bad;
  }
  async function mergeBack(it) {
    if (TK.busy) return;
    TK.busy = true;
    let r;
    try { r = await call('POST', '/api/v1/act', { type: 'dev_flow_merge_back', item: it.id, idem_key: newKey() }); } finally { TK.busy = false; }
    if (r && r.status === 409 && r.code === 'plugin_off') return draw('plugin_off');
    const good = !!(r && r.ok);
    treeSay(good ? mergedWord(r.body) : mergeWhy(r), good);
    loadProg();
  }
  function drawProg() {
    const list = tasks();
    const sig = JSON.stringify([openId, list.map((i) => [i.id, i.name, i.task_rules]), PROG.got, PROG.bad, PROG.more, PROG.look, TK.open]);
    if (document.hidden || sig === PROG.drawn) return; // 藏起來不畫;一樣不動
    PROG.drawn = sig;
    PROG.draws++;
    const rows = $('dfProgRows');
    rows.textContent = '';
    for (const it of list) rows.appendChild(progRow(it, PROG.got[it.id], PROG.bad[it.id]));
    $('dfProgEmpty').hidden = list.length > 0;
    if (PROG.card) drawActs(true);
  }
  async function loadProg() {
    if (document.hidden || !openId) return; // 藏起來不讀不畫:回到前景那一下會讀
    const list = tasks().filter((i) => !PROG.shut || i.id === PROG.card);
    if (PROG.shut && !list.length) return drawProg(); // 只有名字,打開那一段才逐項讀;點開的卡片只讀那一項
    if (PROG.busy) { PROG.again = true; return; }
    PROG.busy = true;
    try {
      const got = {}, bad = {}, more = {}, look = {}, roles = {};
      for (const it of list) {
        const r = await call('GET', '/api/v1/dev-flow/items/' + encodeURIComponent(it.id));
        if (r.ok && r.body && r.body.progress && typeof r.body.progress === 'object') got[it.id] = r.body.progress;
        else bad[it.id] = true;
        // 3.1:這一項的單子、AIB 填的欄、審查(沒有就不畫)
        if (r.ok && r.body && r.body.review && typeof r.body.review === 'object') more[it.id] = { tickets: r.body.tickets, checks: r.body.checks, review: r.body.review, asides: r.body.runs_aside };
        // 只讀卡片那一項時,它在等的那幾項也讀:等它審過、還是它審過的那一版沒有,要看它的審查(aeb5c 12020eb69 L4)
        if (it.id === PROG.card && more[it.id]) for (const b of listOf(told(more[it.id].review.brings).items)) { const o = items().find((i) => i.id === b.item); if (o && !list.includes(o)) list.push(o); }
        // 3.4 其餘:寫和審的 AI(稱呼它、清它的資料夾、可以叫急件的名單用)
        const ro = r.ok && r.body && r.body.roles && typeof r.body.roles === 'object' ? r.body.roles : null;
        if (ro) roles[it.id] = [].concat(Array.isArray(ro.write) ? ro.write : [], Array.isArray(ro.review) ? ro.review : []).filter((x) => typeof x === 'string');
        // 3.2.3:在第五格的任務讀它的回頭看單(最後一張;讀不到是 false)
        if (got[it.id] && got[it.id].cell === 'lookback') {
          const lr = await call('GET', '/api/v1/dev-flow/items/' + encodeURIComponent(it.id) + '/lookbacks');
          const all = lr.ok && lr.body && Array.isArray(lr.body.lookbacks) ? lr.body.lookbacks : null;
          look[it.id] = all ? all[all.length - 1] || null : false;
        }
      }
      PROG.got = got; PROG.bad = bad; PROG.more = more; PROG.look = look; PROG.roles = roles;
      drawProg();
      if (typeof drawRes === 'function') drawRes(); // 卡在資源上用任務稱呼 AI:讀到寫和審的那幾位就重畫一次
      for (const id of Object.keys(TK.open)) if (TK.open[id]) tkSteps(id); // 換步、交單了:開著的單子跟著重讀版本
      if (PG.id) progGraphRead(PG.id); // 開著的圖跟著換色
    } finally {
      PROG.busy = false;
      if (PROG.again) { PROG.again = false; loadProg(); }
    }
  }
  function pokeProg() { clearTimeout(PROG.t); PROG.t = setTimeout(loadProg, 250); } // 一串事件只讀一次
  // 串流的一塊:這個專案換步、交單、等你叫回,或 AI 回來了 → 重讀進度
  const progEvent = (blk) => !!openId && /^data:/m.test(blk) && (EV_PROG.some((t) => blk.includes('"type":"' + t + '"') && blk.includes('"project_id":"' + openId + '"')) || EV_BACK.some((t) => blk.includes('"type":"' + t + '"')));
  // ── 進度完 ──

  // ── 卡在資源上(乙段 3.4 其餘 做法 r3 §1–§4):讀 GET /api/v1/dev-flow/resources ──
  //   熱度只寫字(正常、偏熱、過熱、很熱、危險),不寫溫度;別台一律沒辦法核;只算經過 AIB 的,只看得到 Claude 的 AI。
  //   只在讀到樹、事件 dev_flow.queue.* / dev_flow.ask 來、回到前景時重讀;不輪詢、不計時(降溫由 AIB 的 dev_flow.resource_wait 看)。
  //   沒排隊就跑的編譯只有種類(AIB 不留指令的字),畫成 W['bypass_' + b.class]。AI 一律用它的任務稱呼,不寫席號(R23)。
  //   急件、可以叫急件的 AI、30 分鐘的回答、清哪些:每按一次新鑰匙。急件先在那一行問一次;清掉是看過清單才按
  //   (頁面裡的確認只是提示,不用瀏覽器的確認窗;AIB 只清這位 AI 自己資料夾裡可重做的)。
  //   3.4.5 持輪過久(做法 r2 §6):持輪列有 held_long 才標「持輪過久」;GET /api/v1/version 的 capabilities.acts 有
  //   dev_flow_queue_let_go 才畫「放掉它」(舊 AIB 不畫)。按了先在那一行問一次(只寫從席號算出的 AI 稱呼,不放 AI 寫的字),
  //   確認才送 {type, held: 讀到的 held_id, idem_key},取消什麼都不送;409 / 403 各一句。被放掉的輪寫「被誰放掉」。
  const EV_QUEUE = 'dev_flow.queue.';
  const HEAT_WORD = { normal: 'h_normal', warm: 'h_warm', hot: 'h_hot', very_hot: 'h_very_hot', danger: 'h_danger' };
  const BYPASS = ['cargo_build', 'cargo_test', 'cargo_clippy', 'cargo_check', 'npm_build', 'ssh_cargo'];
  const C_RESULT = { cleaned: 'r_cleaned', partly: 'r_partly', busy: 'r_busy', missing: 'r_missing' };
  const RES = { got: null, bad: false, busy: false, again: false, drawn: '', draws: 0, t: 0, clean: null, acting: false, msg: '', coord: null, urgentAsk: '', letGoAsk: '', acts: null };
  const taskOf = (id) => { const it = tree && Array.isArray(tree.items) ? tree.items.find((x) => x && x.id === id) : null; return it ? String(it.name || '') : W.q_other_task; };
  const sizeText = (b) => { const n = Number(b) || 0; return n >= 1e9 ? fill(W.c_gb, { n: Math.round(n / 1e8) / 10 }) : fill(W.c_mb, { n: Math.max(1, Math.round(n / 1e6)) }); };
  function heatText(h) {
    if (!h || typeof h !== 'object' || h.state !== 'read') return h && h.state === 'unsupported' ? W.h_unsupported : W.h_cannot;
    const w = own(HEAT_WORD, h.level) ? W[HEAT_WORD[h.level]] : W.h_none;
    return h.hot ? w + ' · ' + W.h_stop : w;
  }
  // 這位 AI 在這個專案寫或審的任務(用來稱呼它);不在就是「別的 AI」
  function aiName(seat) {
    for (const [item, seats] of Object.entries(PROG.roles)) if (Array.isArray(seats) && seats.includes(seat)) return fill(W.co_ai, { task: taskOf(item) });
    return W.co_other;
  }
  function resSay(text) { RES.msg = text; drawRes(); }
  async function resAct(body) {
    if (RES.acting) return null;
    RES.acting = true;
    let r;
    try { r = await call('POST', '/api/v1/act', Object.assign({ idem_key: newKey() }, body)); } finally { RES.acting = false; }
    if (r.status === 409 && r.code === 'plugin_off') { draw('plugin_off'); return null; }
    return r;
  }
  const actBad = (r) => (r.code === 'offline' ? W.e_net_act : r.code === 'page_only' || r.code === 'act_needs_a_paired_page' ? W.e_page_act : W.e_other_act);
  async function markUrgent(item) {
    RES.urgentAsk = '';
    const r = await resAct({ type: 'dev_flow_queue_urgent', task: item });
    if (r) resSay(r.ok ? '' : actBad(r));
    loadRes();
  }
  async function answerWait(p, word) {
    const r = await resAct({ type: 'dev_flow_wait_answer', task: p.item_id, word });
    if (!r) return;
    if (!r.ok) return resSay(actBad(r));
    resSay(word === 'other_host' ? W.q_other_host_later : '');
    if (word === 'clean') await listClean(p.seat_id);
    loadRes();
  }
  async function listClean(seat) {
    const r = await resAct({ type: 'dev_flow_cleanup_list', seat_id: seat });
    if (!r) return;
    if (!r.ok) return resSay(r.code === 'workdir_refused' || r.code === 'no_workdir' || r.code === 'not_named' ? W.c_refused : actBad(r));
    RES.clean = r.body && typeof r.body === 'object' ? Object.assign({ seat }, r.body) : null;
    resSay('');
  }
  async function confirmClean() {
    const c = RES.clean;
    if (!c) return;
    const r = await resAct({ type: 'dev_flow_cleanup_confirm', list_id: c.list_id });
    if (!r) return;
    RES.clean = null;
    if (r.ok) {
      const es = Array.isArray(r.body.entries) ? r.body.entries.filter((e) => e && typeof e === 'object') : [];
      const each = es.map((e) => String(e.name || '') + ' ' + (own(C_RESULT, e.result) ? W[C_RESULT[e.result]] : W.r_partly)).join(' · ');
      resSay(fill(W.c_done, { size: sizeText(r.body.freed_bytes) }) + (each ? ' — ' + each : ''));
    } else resSay(r.code === 'list_expired' || r.code === 'list_used' ? W.c_expired : r.code === 'workdir_changed' ? W.c_changed : actBad(r));
    loadRes();
    loadProg();
  }
  // 3.4.5:放掉持輪過久的那一輪(AIB 核是不是同一輪、送的是不是統籌;AI 不會被停)
  async function letGo(held) {
    RES.letGoAsk = '';
    const r = await resAct({ type: 'dev_flow_queue_let_go', held });
    if (r) resSay(r.ok ? '' : r.code === 'not_holding_now' ? W.q_letgo_moved : r.code === 'not_held_long' ? W.q_letgo_not_held : r.code === 'not_coordinator' ? W.q_letgo_who : actBad(r));
    loadRes();
  }
  const canLetGo = () => Array.isArray(RES.acts) && RES.acts.includes('dev_flow_queue_let_go');
  function letGoRow(h) {
    const bs = el('div', 'dfbtns');
    if (RES.letGoAsk === h.held_id) {
      bs.appendChild(el('span', 'dfat dfsaid', fill(W.q_letgo_confirm, { ai: aiName(h.seat_id) })));
      bs.appendChild(btn(W.q_letgo, () => letGo(h.held_id), 'g'));
      bs.appendChild(btn(W.cancel, () => { RES.letGoAsk = ''; drawRes(); }));
    } else bs.appendChild(btn(W.q_letgo, () => { RES.letGoAsk = h.held_id; drawRes(); }));
    return bs;
  }
  async function saveCoord() {
    const seats = [...(RES.coord || [])];
    const r = await resAct({ type: 'dev_flow_coordinators_set', seats });
    if (!r) return;
    if (r.ok) RES.coord = null;
    resSay(r.ok ? '' : actBad(r));
    loadRes();
  }
  function waitRow(p) {
    const d = el('div', 'dfqw');
    d.appendChild(el('span', 'dfnm', fill(W.q_wait, { task: taskOf(p.item_id), n: Number(p.ahead) || 0, min: Number(p.waited_min) || 0 })));
    if (p.urgent) d.appendChild(el('span', 'dfst bad', W.q_urgent_mark));
    if (p.why === 'heat') d.appendChild(el('span', 'dfst', W.q_why_heat));
    // AI 說的別台狀況:照登記的字寫,標「AI 說的」,AIB 不拿來判斷
    if (p.said && typeof p.said === 'object' && typeof p.said.text === 'string') d.appendChild(el('span', 'dfat dfsaid', fill(W.q_said, { text: p.said.text })));
    if (p.asked) d.appendChild(el('span', 'dfat', W.q_asked));
    const bs = el('div', 'dfbtns');
    if (!p.urgent && RES.urgentAsk === p.item_id) {
      bs.appendChild(el('span', 'dfat dfsaid', W.q_urgent_confirm));
      bs.appendChild(btn(W.q_urgent, () => markUrgent(p.item_id), 'g'));
      bs.appendChild(btn(W.cancel, () => { RES.urgentAsk = ''; drawRes(); }));
    } else if (!p.urgent) bs.appendChild(btn(W.q_urgent, () => { RES.urgentAsk = p.item_id; drawRes(); }));
    if (p.asked) for (const w of ['wait_more', 'other_host', 'clean']) bs.appendChild(btn(W['q_' + w], () => answerWait(p, w)));
    d.appendChild(bs);
    return d;
  }
  function queueRow(q) {
    const li = el('li', 'dfrow dfpg');
    const host = q.of === 'local' ? W.q_local : String(q.of || '');
    li.appendChild(el('span', 'dfnm', q.lane === 'merge' ? W.q_merge : fill(W.q_build, { host })));
    const h = q.holder && typeof q.holder === 'object' ? q.holder : null;
    const held = h ? fill(W.q_holder, { task: taskOf(h.item_id), min: Number(h.held_min) || 0 }) + (h.stop_asked ? ' · ' + W.q_stop_asked : '') : W.q_free;
    li.appendChild(el('span', 'dfat', held));
    if (h && h.held_long) {
      li.appendChild(el('span', 'dfst warn', W.q_held_long));
      if (typeof h.held_id === 'string' && h.held_id && canLetGo()) li.appendChild(letGoRow(h));
    }
    if (typeof q.median_min === 'number') li.appendChild(el('span', 'dfat', fill(W.q_median, { min: q.median_min })));
    const ws = Array.isArray(q.waiting) ? q.waiting.filter((p) => p && typeof p === 'object') : [];
    for (const p of ws) li.appendChild(waitRow(p));
    return li;
  }
  function bypassBox(box, list) {
    const bs = Array.isArray(list) ? list.filter((b) => b && typeof b === 'object' && BYPASS.includes(b.class)) : [];
    if (!bs.length) return;
    box.appendChild(el('h3', 'dfh3', W.bypass_head));
    const ul = el('ul', 'dfrows');
    for (const b of bs) ul.appendChild(el('li', 'dfrow', fill(W.bypass_row, { what: W['bypass_' + b.class], ai: aiName(b.seat_id), at: fmtAt(b.at) })));
    box.appendChild(ul);
  }
  // 3.4.5:被放掉的輪,寫是誰放掉的(頁面是「你」,AI 用它的任務稱呼)
  function letGoBox(box, list) {
    const ls = Array.isArray(list) ? list.filter((x) => x && typeof x === 'object') : [];
    if (!ls.length) return;
    box.appendChild(el('h3', 'dfh3', W.letgo_head));
    const ul = el('ul', 'dfrows');
    for (const x of ls) ul.appendChild(el('li', 'dfrow', fill(W.letgo_row, { ai: aiName(x.seat_id), by: x.by === 'page' ? W.letgo_by_page : aiName(x.by), at: fmtAt(x.at) })));
    box.appendChild(ul);
  }
  // 可以叫急件的 AI:本人勾好按存(每存一次是新的一筆,最後一筆算數);只從這一頁設
  function coordBox(box, now) {
    const on = RES.coord || new Set(Array.isArray(now) ? now : []);
    const all = new Set([...on]);
    for (const seats of Object.values(PROG.roles)) if (Array.isArray(seats)) for (const s of seats) all.add(s);
    box.appendChild(el('h3', 'dfh3', W.co_head));
    if (!all.size) { box.appendChild(el('p', 'dfempty', W.co_none)); return; }
    const d = el('div', 'dfbtns');
    for (const s of all) {
      const lab = el('label', 'dfchk');
      const c = el('input'); c.type = 'checkbox'; c.checked = on.has(s);
      c.addEventListener('change', () => { const n = new Set(on); if (c.checked) n.add(s); else n.delete(s); RES.coord = n; drawRes(); });
      lab.appendChild(c); lab.appendChild(el('span', '', aiName(s)));
      d.appendChild(lab);
    }
    if (RES.coord) d.appendChild(btn(W.co_save, saveCoord, 'g'));
    box.appendChild(d);
  }
  function cleanBox(box, c) {
    box.appendChild(el('h3', 'dfh3', fill(W.c_head, { ai: aiName(c.seat) })));
    const es = Array.isArray(c.entries) ? c.entries.filter((e) => e && typeof e === 'object') : [];
    if (!es.length) box.appendChild(el('p', 'dfempty', W.c_none));
    const ul = el('ul', 'dfrows');
    for (const e of es) ul.appendChild(el('li', 'dfrow', fill(W.c_row, { name: String(e.name || ''), size: sizeText(e.bytes) }) + (e.busy ? ' · ' + W.c_busy : '')));
    box.appendChild(ul);
    box.appendChild(el('p', 'dfempty', W.c_branches));
    const can = es.some((e) => !e.busy);
    if (can) box.appendChild(el('p', 'dfempty', W.c_confirm));
    const d = el('div', 'dfbtns');
    if (can) d.appendChild(btn(W.c_go, confirmClean, 'g'));
    d.appendChild(btn(W.cancel, () => { RES.clean = null; drawRes(); }));
    box.appendChild(d);
  }
  function drawRes() {
    const sig = JSON.stringify([openId, RES.got, RES.bad, RES.clean, RES.msg, RES.coord && [...RES.coord], PROG.roles, RES.urgentAsk, RES.letGoAsk, RES.acts, tree && tree.tree_rev]);
    if (document.hidden || sig === RES.drawn) return; // 藏起來不畫;一樣不動
    RES.drawn = sig;
    RES.draws++;
    const box = $('dfResBody');
    box.textContent = '';
    const m = $('dfResMsg'); m.textContent = RES.msg; m.hidden = !RES.msg;
    if (RES.bad || !RES.got) { box.appendChild(el('p', 'dfempty', RES.bad ? W.e_res : W.loading)); return; }
    const g = RES.got;
    const heat = el('div', 'dfrow');
    heat.appendChild(el('span', 'dfnm', W.h_label));
    heat.appendChild(el('span', 'dfst' + (g.heat && g.heat.hot ? ' bad' : ''), heatText(g.heat)));
    box.appendChild(heat);
    box.appendChild(el('p', 'dfempty', W.h_others + ' · ' + W.q_counted));
    const qs = Array.isArray(g.queues) ? g.queues.filter((q) => q && typeof q === 'object') : [];
    if (!qs.length) box.appendChild(el('p', 'dfempty', W.q_none));
    const rows = el('ol', 'dfrows');
    for (const q of qs) rows.appendChild(queueRow(q));
    box.appendChild(rows);
    if (RES.clean) cleanBox(box, RES.clean);
    bypassBox(box, g.bypass);
    letGoBox(box, g.let_go);
    coordBox(box, g.coordinators);
  }
  async function loadRes() {
    if (document.hidden || !openId) return; // 藏起來不讀:回到前景時 load() 會再讀
    if (RES.busy) { RES.again = true; return; }
    RES.busy = true;
    try {
      if (RES.acts === null) { // 這台 AIB 認得哪些 act:讀一次(放掉它看這個)
        const v = await call('GET', '/api/v1/version');
        const c = v.ok && v.body && v.body.capabilities;
        if (v.ok) RES.acts = c && Array.isArray(c.acts) ? c.acts : []; // 讀不到:下次再讀,這次不畫
      }
      const r = await call('GET', '/api/v1/dev-flow/resources');
      RES.bad = !(r.ok && r.body && typeof r.body === 'object');
      RES.got = RES.bad ? null : r.body;
      drawRes();
    } finally {
      RES.busy = false;
      if (RES.again) { RES.again = false; loadRes(); }
    }
  }
  function pokeRes() { clearTimeout(RES.t); RES.t = setTimeout(loadRes, 250); } // 一串事件只讀一次
  const resEvent = (blk) => !!openId && /^data:/m.test(blk) && (blk.includes('"type":"' + EV_QUEUE) || blk.includes('"type":"dev_flow.ask"'));
  // ── 卡在資源上完 ──

  // ── 組隊(甲段其餘 做法 r2 §D,5.2.3):選好誰寫、誰審,本人按「同意,開始做」才開;按下去只排隊,不要指紋 ──
  //   一位一位開(act seat_open,工作區開 AI 的同一條;完全權限的那位 AIB 自己跳指紋窗,一位一次、不合併),等 owner.answer 事件,不輪詢;
  //   開不成的標「沒開」、其他照開、不整批撤回;開好的才用 dev_flow_item_assign 記進這一項(誰設的 = 本人這一頁)。
  const TEAM_MODES = ['dgrs', 'work', 'safe']; // 頁面這裡開的三種權限(管主機、管網站要另外的欄,不在這裡)
  const TEAM_WAIT_MS = 900000; // 一張指紋單最多等 15 分(AIB 的單先到期就先收到 owner.answer)
  const OWNER_ANSWER = 'owner.answer'; // owner_ok.rs OWNER_ANSWER
  const TEAM = { item: '', rows: [], brands: null, personas: null, loading: false, fail: false, running: false, note: '', word: '', said: {}, waits: {}, there: '' };
  const T_BRAND = ['provider', 'provider_unsupported', 'mode', 'provider_mode_unsupported', 'not_logged_in', 'accounts_all_limited', 'preview_no_dgrs'];
  const T_FINGER = ['owner_check_not_approved', 'owner_check_unavailable', 'denied', 'expired', 'pair_touch_busy', 'pair_touch_cooling', 'pair_touch_limited'];
  function teamDraw() { drawnTree = null; drawTree(); }
  function teamBrand(id) { return (TEAM.brands || []).find((b) => b.id === id) || null; }
  // 測的 AI 要回報,只讀的沒有工具可回報(2.4.6)
  const modesOf = (r) => { const b = teamBrand(r.brand); return b ? b.modes.filter((m) => r.role !== 'tester' || m !== 'safe') : []; };
  function teamPick(role) {
    const all = TEAM.brands || [], b = all.find((x) => x.modes.includes('work')) || all[0] || { id: '', modes: [] }; // 先選能用流程工具的(afb95 1fadf591b N2)
    const want = 'work'; // 寫的、審的都預設沙盒開發:只讀的用不了流程的工具,審不了(aeb5c 32213f64b L3);完全權限要本人自己選(afb95 CD N3)
    return { role, brand: b.id, mode: b.modes.includes(want) ? want : b.modes[0] || '', persona: '', model: '', state: '', why: '', seat: '', key: '', nameKey: '' };
  }
  async function teamLoad() {
    if (TEAM.loading) return;
    TEAM.loading = true; TEAM.fail = false;
    try {
      const v = await call('GET', '/api/v1/version'), p = await call('GET', '/api/v1/personas');
      const pv = v.ok && v.body && v.body.capabilities && Array.isArray(v.body.capabilities.providers) ? v.body.capabilities.providers : null;
      const pp = p.ok && p.body ? (Array.isArray(p.body.personas) ? p.body.personas : Array.isArray(p.body) ? p.body : null) : null;
      if (!pv || !pp) { TEAM.fail = true; return; }
      TEAM.brands = pv.filter((b) => b && typeof b.id === 'string' && b.open !== false && Array.isArray(b.modes) && b.modes.some((m) => TEAM_MODES.includes(m)))
        .map((b) => ({ id: b.id, modes: TEAM_MODES.filter((m) => b.modes.includes(m)), models: (Array.isArray(b.models) ? b.models : []).map((m) => (m && typeof m.id === 'string' ? m.id : typeof m === 'string' ? m : '')).filter(Boolean) }));
      TEAM.personas = pp.filter((x) => x && typeof x.uid === 'string').map((x) => ({ uid: x.uid, name: String(x.display_name || x.name || x.uid) }));
    } finally { TEAM.loading = false; teamDraw(); }
  }
  function teamSelect(label, value, opts, set) {
    const sel = el('select', 'dfsel');
    sel.setAttribute('aria-label', label);
    for (const [v, t] of opts) { const o = el('option', '', t); o.value = v; if (v === value) o.selected = true; sel.appendChild(o); }
    sel.disabled = TEAM.running;
    sel.addEventListener('change', () => { set(sel.value); teamDraw(); });
    return sel;
  }
  function teamRow(r, i) {
    const row = el('div', 'dfln');
    const per = (TEAM.personas || []).find((x) => x.uid === r.persona);
    if (r.state) {
      row.appendChild(el('span', 'dflv', W['r_' + r.role]));
      row.appendChild(el('span', 'dfnm', [r.brand, W['m_' + r.mode] || '', per ? per.name : '', r.model].filter(Boolean).join(' · ')));
      row.appendChild(el('span', 'dfst' + (r.state === 'not' || r.state === 'unnamed' ? ' bad' : ''), W['s_' + r.state] || ''));
      if (r.why) row.appendChild(el('span', 'dfat', r.why === 'place' ? TEAM.word : W['n_' + r.why] || W.n_other));
      if (r.state === 'not' && !TEAM.running) row.appendChild(btn(W.t_retry, () => { r.state = ''; r.why = ''; teamDraw(); }));
      if (r.state === 'unnamed' && !TEAM.running) row.appendChild(btn(W.t_rename, async () => { TEAM.running = true; try { await teamName(TEAM.item, r); } finally { TEAM.running = false; teamDraw(); } }));
      return row;
    }
    const b = teamBrand(r.brand);
    row.appendChild(teamSelect(W.t_role, r.role, [['write', W.r_write], ['review', W.r_review], ['tester', W.r_tester]], (v) => { r.role = v; if (v === 'tester' && r.mode === 'safe') r.mode = modesOf(r)[0] || ''; }));
    row.appendChild(teamSelect(W.t_brand, r.brand, (TEAM.brands || []).map((x) => [x.id, x.id]), (v) => { const nb = teamBrand(v); r.brand = v; r.model = ''; if (nb && !modesOf(r).includes(r.mode)) r.mode = modesOf(r)[0] || ''; }));
    row.appendChild(teamSelect(W.t_mode, r.mode, modesOf(r).map((m) => [m, W['m_' + m]]), (v) => { r.mode = v; }));
    row.appendChild(teamSelect(W.t_persona, r.persona, [['', W.t_persona_pick]].concat((TEAM.personas || []).map((x) => [x.uid, x.name])), (v) => { r.persona = v; }));
    row.appendChild(teamSelect(W.t_model, r.model, [['', W.t_model_def]].concat((b ? b.models : []).map((m) => [m, m])), (v) => { r.model = v; }));
    const del = btn(W.t_del, () => { TEAM.rows.splice(i, 1); teamDraw(); }); del.disabled = TEAM.running; row.appendChild(del);
    return row;
  }
  // 這一項現在派了誰:AIB 說的;讀不到就不說(不說「還沒有」)
  async function teamThere(id) {
    const r = await call('GET', '/api/v1/dev-flow/items/' + encodeURIComponent(id)), ro = r.ok && r.body && r.body.roles;
    if (TEAM.item !== id || !ro || typeof ro !== 'object') return;
    const s = await call('GET', '/api/v1/seats?all=1');
    if (TEAM.item !== id || !s.ok || !Array.isArray(s.body.seats)) return;
    const name = (k) => { const x = s.body.seats.find((y) => y.seat_id === k); return x ? window.dfSeat(x, true) : W.ai_unknown; };
    const all = ['write', 'review'].flatMap((k) => (Array.isArray(ro[k]) ? ro[k] : []).map((x) => W['r_' + k] + ' ' + name(x)));
    TEAM.there = all.length ? fill(W.t_there, { who: all.join('、') }) : W.t_there_none;
    teamDraw();
  }
  function teamBox(it) {
    const box = el('div', 'dflines');
    if (TEAM.item !== it.id && !TEAM.running) { TEAM.item = it.id; TEAM.rows = []; TEAM.note = ''; TEAM.there = ''; teamThere(it.id); }
    if (TEAM.fail) { box.appendChild(el('span', 'dfat', W.t_load_bad)); box.appendChild(btn(W.t_reload, () => { TEAM.fail = false; teamDraw(); })); return box; }
    if (!TEAM.brands || !TEAM.personas) { box.appendChild(el('span', 'dfat', W.loading)); teamLoad(); return box; }
    if (!TEAM.brands.length) box.appendChild(el('span', 'dfat', W.t_no_brand));
    else if (!TEAM.personas.length) box.appendChild(el('span', 'dfat', W.t_no_persona));
    if (TEAM.there) box.appendChild(el('p', 'dfat', TEAM.there)); // 已經派好的先列出來,免得同一個角色又開一位
    TEAM.rows.forEach((r, i) => box.appendChild(teamRow(r, i)));
    if (TEAM.rows.some((r) => r.role === 'tester' && !r.state)) for (const t of window.dfTesters.warn) box.appendChild(el('p', 'dfat', t)); // 和「誰來測」同兩句,開之前就說
    const bar = el('div', 'dfbtns');
    const add = btn(W.t_add, () => { TEAM.rows.push(teamPick(TEAM.rows.some((r) => r.role === 'write') ? 'review' : 'write')); teamDraw(); });
    add.disabled = TEAM.running || !TEAM.brands.length || !TEAM.personas.length; bar.appendChild(add);
    const go = btn(W.t_go, () => teamStart(it.id), 'g'); go.disabled = TEAM.running; bar.appendChild(go);
    box.appendChild(bar);
    if (TEAM.note) box.appendChild(el('span', 'dfat', TEAM.note));
    return box;
  }
  // 串流的一塊:owner.answer 記下單號和結果(只有單號、結果,不讀別的),在等那一張的就叫醒
  function ownerSaid(blk) {
    if (!/^data:/m.test(blk) || !blk.includes('"type":"' + OWNER_ANSWER + '"')) return;
    let v = null;
    try { v = JSON.parse(blk.split('\n').filter((l) => l.startsWith('data:')).map((l) => l.slice(5)).join('\n')); } catch (e) { return; }
    const p = v && v.payload && typeof v.payload === 'object' ? v.payload : {};
    const ticket = typeof p.ticket === 'string' ? p.ticket : '', said = typeof p.outcome === 'string' ? p.outcome : '';
    if (!ticket) return;
    const kept = Object.keys(TEAM.said);
    if (kept.length >= 50) delete TEAM.said[kept[0]];
    TEAM.said[ticket] = said;
    if (TEAM.waits[ticket]) TEAM.waits[ticket](said);
  }
  // 等這一張指紋單的結果:事件先到就直接用;串流沒接上就不等(不輪詢)
  function ownerAnswer(ticket) {
    if (Object.prototype.hasOwnProperty.call(TEAM.said, ticket)) return Promise.resolve(TEAM.said[ticket]);
    if (PUSH.off) return Promise.resolve('no_stream');
    return new Promise((done) => {
      const t = setTimeout(() => { delete TEAM.waits[ticket]; done('timeout'); }, TEAM_WAIT_MS);
      TEAM.waits[ticket] = (said) => { clearTimeout(t); delete TEAM.waits[ticket]; done(said); };
    });
  }
  function teamNot(r, why) { r.state = 'not'; r.why = why; if (why !== 'net') r.key = ''; }
  function teamWhy(a) {
    if (a.code === 'offline') return 'net';
    const w = String((a.body && a.body.reason) || a.code || '');
    if (w === 'dgrs_needs_switch') return 'switch';
    if (T_BRAND.includes(w)) return 'brand';
    if (T_FINGER.includes(w)) return 'finger';
    return 'other';
  }
  // 開一位:走工作區開 AI 的同一條;202 = 要本人指紋(這一位自己的一張單),等到 owner.answer 是 approved 才帶單重送同一把鑰匙
  async function teamOpen(r) {
    if (!r.key) r.key = newKey();
    const body = { type: 'seat_open', provider: r.brand, mode: r.mode, persona_uid: r.persona, idem_key: r.key };
    if (r.model) body.model = r.model;
    if (r.role === 'write' && r.mode === 'work') { // 寫的人從專案的資料夾分一份自己的副本(2.4.5 B);還沒選好就不開
      const place = await window.dfFolder.ready();
      if (!place.owner) { TEAM.word = place.word; return teamNot(r, 'place'); }
      body.with_seat = place.owner; body.own_tree = true;
    }
    let a = await call('POST', '/api/v1/act', body);
    if (a.status === 202 && a.body && typeof a.body.ticket === 'string') {
      r.state = 'finger'; teamDraw();
      const said = await ownerAnswer(a.body.ticket);
      if (said !== 'approved') return teamNot(r, said === 'no_stream' ? 'stream' : 'finger');
      a = await call('POST', '/api/v1/act', Object.assign({}, body, { ticket: a.body.ticket }));
    }
    const s = a.ok && a.body && a.body.seat && typeof a.body.seat === 'object' ? a.body.seat : null;
    const id = s && typeof s.seat_id === 'string' ? s.seat_id : '';
    if (id && !a.body.session_error) { r.state = 'opened'; r.seat = id; r.why = ''; return; }
    teamNot(r, id ? 'start' : teamWhy(a));
  }
  // 記進這一項:開好的那一位、選的角色;連不上留同一把鑰匙
  async function teamName(item, r) {
    if (!r.nameKey) r.nameKey = newKey();
    const a = r.role === 'tester' ? await window.dfTesters.nameAll(item, r.seat) // 2.4.6:這一項底下每個要測的任務,它自己管鑰匙
      : await call('POST', '/api/v1/act', { type: 'dev_flow_item_assign', item, role: r.role, seat: r.seat, idem_key: r.nameKey });
    if (a.ok) { r.state = 'named'; r.why = a.kept ? 'kept' : ''; return; }
    if (a.code !== 'offline') r.nameKey = '';
    r.state = 'unnamed'; r.why = a.code === 'offline' ? 'net' : a.code === 'all_tested' ? 'kept' : a.code === 'nothing_to_test' ? (kids(item).some((k) => !isTask(k)) ? 'lower' : 'no_test') : 'other';
  }
  async function teamStart(item) {
    if (TEAM.running) return;
    const queue = TEAM.rows.filter((r) => !r.state);
    if (!queue.length) { TEAM.note = W.t_none; return teamDraw(); }
    if (queue.some((r) => !r.persona)) { TEAM.note = W.n_pick; return teamDraw(); } // 人格不替人先選:清單第一位多半跟這件事無關
    TEAM.running = true; TEAM.note = '';
    try {
      // 開好一位就把任務交給它,再開下一位:中途關掉頁面,最多一位還沒交到,不是整批開著沒事做
      for (const r of queue) { r.state = 'opening'; r.why = ''; teamDraw(); await teamOpen(r); if (r.state === 'opened') await teamName(item, r); teamDraw(); }
    } finally { TEAM.running = false; }
    const named = queue.filter((r) => r.state === 'named' || r.state === 'unnamed').length;
    TEAM.note = fill(W.t_done, { ok: named, no: queue.length - named });
    teamDraw(); teamThere(item);
    loadTree();
  }
  // ── 組隊完 ──

  // ── 驗收(甲段其餘 做法 r2 §E,6.1):每條怎麼試一個勾,全勾才能按「對」;「不對」要寫哪幾條、看到什麼,AIB 退回給寫的那位 ──
  //   「對」:AIB 叫本人確認的窗(202 + 單號),等 owner.answer 事件(不輪詢)是 approved 才帶單用同一把鑰匙重送;叫不出窗就說不能按。
  //   「不對」:至少一條、字不能空才送;每次新鑰匙,連不上之後同一件事再按送同一把。退回給誰、有沒有告訴它,照 AIB 的 sent_back 寫。
  const ACC = { item: '', got: null, bad: false, checked: {}, failing: false, failed: {}, saw: '', busy: false, note: '', okKey: '', notKey: null, cell: 'minor_accept' };
  function accDraw() { drawnTree = null; drawTree(); }
  function accSay(text) { ACC.note = text; accDraw(); }
  const accNums = (it) => (Array.isArray(it.tests) ? it.tests : []).map((l) => Number(l.n));
  // 還沒勾的條號(條號是 AIB 給的,照它的)
  function accLeft(it) { return accNums(it).filter((n) => !ACC.checked[n]); }
  function accOpen(it) {
    if (ACC.item !== it.id) Object.assign(ACC, { item: it.id, got: null, bad: false, checked: {}, failing: false, failed: {}, saw: '', note: '', okKey: '', notKey: null, cell: 'minor_accept' });
    accLoad(it.id);
  }
  async function accLoad(id) {
    const r = await call('GET', '/api/v1/dev-flow/items/' + encodeURIComponent(id));
    if (ACC.item !== id) return;
    if (r.ok && r.body && r.body.item) { ACC.got = r.body; ACC.bad = false; } else ACC.bad = true;
    const cell = await accCell(id, r.ok && r.body ? r.body.cell : null);
    if (ACC.item !== id) return;
    if (cell !== ACC.cell) Object.assign(ACC, { cell, okKey: '', notKey: null });
    accDraw();
  }
  // 2.2.4 你審:任務停在 review_person 那一格,按「對 / 不對」帶那一格的 key 過掉它;不然是小項目自己的驗收(minor_accept)。
  //   那一格是什麼種類照 AIB 給的:它照的規章(items/{id}/cells/{key}/prompt 回的 rulebook,rulebook_of 找的)裡那一格的 kind
  async function accCell(id, key) {
    if (typeof key !== 'string' || !key) return 'minor_accept';
    const p = await call('GET', '/api/v1/dev-flow/items/' + encodeURIComponent(id) + '/cells/' + encodeURIComponent(key) + '/prompt');
    if (!(p.ok && p.body && typeof p.body.rulebook === 'string')) return 'minor_accept';
    const b = await call('GET', '/api/v1/dev-flow/rulebooks/' + encodeURIComponent(p.body.rulebook));
    const c = b.ok && b.body && Array.isArray(b.body.cells) ? b.body.cells.find((x) => x && x.key === key) : null;
    return c && c.kind === 'review_person' ? key : 'minor_accept';
  }
  // 退回到哪(18992 31t r1 L1 / L2):通知真的送到了 → 已退回給收到的那位;寫的已封存 → 請換人(不會回來);
  // 寫的在、還沒送到 → AIB 會再送;寫的不在 → 等它回來;沒有寫的 → 到組隊指定(換人是本人自己做)
  function accSentWords(b) {
    const nameOf = (n) => (typeof n === 'string' && n ? n : W.a_who);
    const list = (Array.isArray(b.lines) ? b.lines : []).map(Number).join(W.a_sep);
    if (typeof b.delivered_to === 'string' && b.delivered_to) return fill(W.a_back_told, { who: nameOf(b.delivered_name), list });
    if (!b.writer) return W.a_back_none;
    const who = nameOf(b.writer_name);
    if (b.writer_archived === true) return fill(W.a_back_gone, { who });
    return b.told ? fill(W.a_back_sending, { who }) : fill(W.a_back_wait, { who });
  }
  const ACC_WHY = { backfill_pending: 'a_backfill', owner_check_unavailable: 'a_nowin', denied: 'a_denied', expired: 'a_denied', pair_touch_busy: 'a_denied', pair_touch_cooling: 'a_denied', pair_touch_limited: 'a_denied', content_changed: 'a_changed', no_done_ticket: 'a_none', done_sent_back: 'a_sent_back_first', item_deferred: 'a_deferred', lines: 'a_need_line', saw: 'a_need_saw', idem_conflict: 'e_conflict' };
  function accFail(r) {
    if (r.status === 409 && r.code === 'plugin_off') return draw('plugin_off');
    if (r.status === 401) return draw('no_credential');
    if (r.code === 'test_line_missing') { accSay(fill(W.e_line_gone, { n: Number(r.body && r.body.line) || '' })); return loadTree(); }
    if (r.code === 'not_waiting_on_this') { // 還有別的要先過:寫出是哪幾項(名字從樹來),重讀這一項在哪一格
      const waits = r.body && Array.isArray(r.body.waits) ? r.body.waits : [];
      const names = waits.map((x) => { const i = items().find((y) => x && y.id === x.item); return i ? String(i.name || '') : ''; }).filter(Boolean);
      accSay(fill(W.a_wait_first, { list: names.join(W.a_sep) }));
      return accLoad(ACC.item);
    }
    const w = Object.prototype.hasOwnProperty.call(ACC_WHY, r.code) ? ACC_WHY[r.code] : r.status === 403 ? 'e_page_act' : 'e_other_act';
    accSay(W[w]);
  }
  async function accOk(it) {
    if (ACC.busy || accLeft(it).length) return;
    if (!ACC.okKey) ACC.okKey = newKey();
    const body = { type: 'dev_flow_accept', item: it.id, verdict: 'ok', cell: ACC.cell, idem_key: ACC.okKey };
    ACC.busy = true; ACC.note = ''; accDraw();
    try {
      let r = await call('POST', '/api/v1/act', body);
      if (r.status === 202 && r.body && typeof r.body.ticket === 'string') {
        accSay(W.a_finger);
        const said = await ownerAnswer(r.body.ticket);
        if (said !== 'approved') { ACC.okKey = ''; return accSay(said === 'no_stream' ? W.a_stream : W.a_denied); }
        r = await call('POST', '/api/v1/act', Object.assign({}, body, { ticket: r.body.ticket }));
      }
      if (r.code === 'offline') return accSay(W.e_net_act); // 不確定有沒有做:留著同一把鑰匙
      ACC.okKey = '';
      if (r.ok) { ACC.checked = {}; accSay(W.a_passed); accLoad(it.id); loadProg(); return; }
      accFail(r);
    } finally { ACC.busy = false; accDraw(); }
  }
  async function accNotOk(it) {
    if (ACC.busy) return;
    const lines = accNums(it).filter((n) => ACC.failed[n]);
    if (!lines.length) return accSay(W.a_need_line);
    const saw = String(ACC.saw || '').trim();
    if (!saw || [...saw].length > 2000) return accSay(W.a_need_saw);
    const body = { type: 'dev_flow_accept', item: it.id, verdict: 'not_ok', lines, saw, cell: ACC.cell };
    const sig = JSON.stringify(body);
    const key = ACC.notKey && ACC.notKey.sig === sig ? ACC.notKey.key : newKey();
    ACC.notKey = { sig, key };
    ACC.busy = true; ACC.note = ''; accDraw();
    let r;
    try { r = await call('POST', '/api/v1/act', Object.assign({}, body, { idem_key: key })); } finally { ACC.busy = false; }
    if (r.code === 'offline') return accSay(W.e_net_act); // 不確定退回了沒:留著同一把鑰匙
    ACC.notKey = null;
    if (r.ok) { Object.assign(ACC, { failing: false, failed: {}, saw: '', checked: {}, note: '' }); accLoad(it.id); loadProg(); return; }
    accFail(r);
  }
  function accCheck(text, on, set) {
    const row = el('label', 'dfln');
    const cb = el('input'); cb.type = 'checkbox'; cb.checked = !!on;
    cb.addEventListener('change', () => set(cb.checked));
    row.appendChild(cb);
    row.appendChild(el('span', '', text));
    return row;
  }
  function accFailBox(it) {
    const f = el('div', 'dflines');
    f.appendChild(el('span', 'dfat', W.a_failed));
    for (const l of Array.isArray(it.tests) ? it.tests : []) {
      const n = Number(l.n);
      f.appendChild(accCheck(fill(W.a_line, { n, text: String(l.text || '') }), ACC.failed[n], (v) => { ACC.failed[n] = v; }));
    }
    const ta = el('textarea', 'dfin dfta'); ta.placeholder = W.a_saw; ta.setAttribute('aria-label', W.a_saw); ta.rows = 3; ta.value = ACC.saw;
    ta.addEventListener('input', () => { ACC.saw = ta.value; }); // 打字不重畫(重畫會掉游標)
    f.appendChild(ta);
    const go = btn(W.a_send, () => accNotOk(it), 'g'); go.disabled = ACC.busy; f.appendChild(go);
    return f;
  }
  function accBox(it) {
    const box = el('div', 'dflines');
    if (ACC.bad) { box.appendChild(el('span', 'dfat', W.a_bad_read)); return box; }
    if (!ACC.got) { box.appendChild(el('span', 'dfat', W.loading)); return box; }
    const sb = ACC.got.sent_back;
    if (sb && typeof sb === 'object' && sb.open) {
      box.appendChild(el('span', 'dfst bad', accSentWords(sb)));
      if (typeof sb.saw === 'string' && sb.saw) box.appendChild(el('span', 'dfat', fill(W.a_saw_was, { saw: sb.saw })));
    }
    box.appendChild(el('span', 'dfat', ACC.cell === 'minor_accept' ? W.a_head : W.a_head_person));
    for (const l of Array.isArray(it.tests) ? it.tests : []) {
      const n = Number(l.n);
      box.appendChild(accCheck(fill(W.a_line, { n, text: String(l.text || '') }), ACC.checked[n], (v) => { ACC.checked[n] = v; accDraw(); }));
    }
    const came = cameOf(it.id, true); // 按之前先看到沒過、沒跑、只有 AI 說的
    box.appendChild(came); cameMark(box);
    const left = accLeft(it);
    const bar = el('div', 'dfbtns');
    const ok = btn(W.a_ok, () => accOk(it), 'g');
    ok.disabled = left.length > 0 || ACC.busy;
    if (sb && typeof sb === 'object' && sb.open) ok.disabled = true; // 這張已按過不對(18992 31t r1 N3):等新的完成單
    bar.appendChild(ok);
    // 「不對」打開時,先把還沒勾的那幾條當成不對的(本人再改)
    const no = btn(W.a_not, () => { ACC.failing = !ACC.failing; if (ACC.failing && !accNums(it).some((n) => ACC.failed[n])) for (const n of left) ACC.failed[n] = true; accDraw(); });
    no.disabled = ACC.busy;
    bar.appendChild(no);
    box.appendChild(bar);
    if (left.length) box.appendChild(el('span', 'dfat', fill(W.a_left, { list: left.join(W.a_sep) })));
    if (ACC.failing) box.appendChild(accFailBox(it));
    if (ACC.note) box.appendChild(el('span', 'dfat', ACC.note));
    return box;
  }
  // ── 驗收完 ──

  // ── 流程規章(FLOW 2.1 做法 r2;規格 10.1、10.2;草圖 18 的直列頁)──
  // 規矩:
  //   1. 一格固定不固定看 AIB 給的 fixed(由種類決定);頁面先擋一次(晃一下、說原因),AIB 再核一次(fixed_cell_moved、review_out_of_range)。
  //   2. 「AI 會讀到的字」只顯示 GET …/cells/{key}/prompt?project= 回來的字,頁面不自己組(aeb5c r1 L1);存了之後才重抓。
  //   3. AI 讀的語言是專案的 ai_lang(dev_flow_ai_lang_set);頁面自己的語言只管按鈕和標題,從不送給 AIB。
  //   4. 只在打開專案、存了、事件(dev_flow.rulebook.changed、dev_flow.ai_lang.changed)、回到前景時重讀;不輪詢、不計時。
  //   5. 加、刪、移審查格一次就存成新的一版;改字按「存」。改了內建的一條就變成你的字({text}),不再跟著翻譯。
  const RB_DEFAULT = 'builtin:general'; // 沒點過別列:先看這個專案在用的那一種(rbFirst),沒有就看一般開發
  const EV_RB = ['dev_flow.rulebook.changed', 'dev_flow.ai_lang.changed', 'dev_flow.rulebook.list_changed'];
  const EV_GRAPH = 'dev_flow.graph.version_bumped'; // 2.3:圖出了新的一版(aib-core flowrec::event::GRAPH_VERSION_BUMPED):規章和圖一起重讀
  const EV_OWN = 'dev_flow.custom_cell.changed'; // 2.4.4:自己的格子加了、改了:清單和名字重讀
  const EV_MADE = 'dev_flow.breakdown.made'; // 拆解交了一版(aib-core flowrec::event)
  const EV_ASSIGNED = 'dev_flow.rulebook.assigned'; // 項目、專案換了規章:樹(follows)和清單(用在幾個小項目)都重讀
  const AI_LANGS = [['zh-TW', '繁體中文'], ['en', 'English'], ['ja', '日本語'], ['ko', '한국어']];
  const RB = { id: RB_DEFAULT, list: [], words: {}, named: {}, del: null, own: [], v: null, open: '', edit: null, kept: {}, preview: {}, previewBad: {}, turn: 0, reading: {}, lang: '', busy: false, again: false, sending: false, undoTo: 0, drag: -1, shake: '', adding: -1, addKind: '', graph: null, gview: null, map: false, wordOpen: false, drawn: '' };
  const RBW = () => window.dfRules || null; // dev-flow-rules.js:這一頁的字和每一格的數字;沒載到照樣能看能改
  const rbWord = (k) => { const w = RB.words[k]; return w && typeof w[lang] === 'string' ? w[lang] : String(k || ''); };
  // 2.2.4 清單的名字:內建沒改名的是詞 key(四語由 AIB 給,讀那一種時收進 RB.words);自己建的、改過名的是本人的字
  const rbName = (b) => (b.builtin ? rbWord(b.name) : String(b.name || ''));
  const rbNameOf = (id) => { const b = RB.list.find((x) => x.id === id); return b ? rbName(b) : W.rbl_unknown; };
  const RB_FIT = { 'builtin:general': 'rb_fit_general', 'builtin:fast': 'rbl_fit_fast', 'builtin:strict': 'rbl_fit_strict' };
  // 自己建的:AIB 記得從哪一種複製(copied_from)就寫「從 X 複製」;更早建的只知道是複製來的
  function rbFit(b) {
    if (b.builtin && RB_FIT[b.id]) return W[RB_FIT[b.id]];
    if (!b.builtin && String(b.copied_from || '').startsWith('template:')) return W.tp_from; // 2.1.5
    if (!b.builtin && typeof b.copied_from === 'string' && b.copied_from) return fill(W.rbl_fit_from, { name: rbNameOf(b.copied_from) });
    return W[b.copied ? 'rbl_fit_copied' : 'rbl_fit_own'];
  }
  // 格子的名字:圖給的詞 key(2.3 的新種類是 ui.graph.cell.*);沒讀到圖時照 2.1 的 ui.devflow.cell.*
  const gCell = (key) => (RB.graph && Array.isArray(RB.graph.cells) ? RB.graph.cells.find((x) => x && x.key === key) || null : null);
  // 2.4.4 自己的格子:名字是本人的字(textContent),用那一格現在的版本;讀不到就用「自訂格子」
  const ownOf = (c) => { const x = c && c.kind === 'custom' && RB.v ? RB.v.cells.find((y) => y && y.key === c.key) : null; const id = x && some(x.settings) ? x.settings.cell : ''; return id ? RB.own.find((o) => o.id === id) || null : null; };
  const cellName = (c) => { const o = ownOf(c); if (o) return String(o.body.name || ''); const g = gCell(c.key); return rbWord(g && typeof g.name_key === 'string' ? g.name_key : 'ui.devflow.cell.' + String(c.kind || '')); };
  const lineText = (l) => (l && typeof l.text === 'string' ? l.text : rbWord(l && l.key));
  const lineOut = (l, rule) => Object.assign(typeof l.text === 'string' ? { text: l.text } : { key: l.key }, rule ? { scope: l.scope === 'every' ? 'every' : 'this' } : {});
  // 送回去的格子:讀到的樣子,不帶 fixed(AIB 不收這個鍵);2.3 的 settings、exits 有寫才帶(沒寫 = 預設,不補寫)
  const some = (o) => !!o && typeof o === 'object' && !Array.isArray(o) && Object.keys(o).length > 0;
  const strip = (cells) => cells.filter((c) => c && typeof c === 'object').map((c) => Object.assign({ key: String(c.key || ''), kind: String(c.kind || ''), todo: (c.todo || []).map((l) => lineOut(l, false)), rules: (c.rules || []).map((r) => lineOut(r, true)) }, some(c.settings) ? { settings: c.settings } : {}, some(c.exits) ? { exits: c.exits } : {}));
  function rbSay(text, good) { if (PROG.card) return treeSay(text, good); const m = $('dfRbMsg'); m.textContent = text; m.className = 'dfmsg' + (good ? ' ok' : ''); m.hidden = !text; }
  async function loadRb() {
    if (document.hidden || !openId) return;
    if (RB.busy) { RB.again = true; return; }
    RB.busy = true;
    try {
      const l = await call('GET', '/api/v1/dev-flow/rulebooks');
      if (l.ok && l.body && Array.isArray(l.body.rulebooks)) RB.list = l.body.rulebooks.filter((x) => x && typeof x === 'object' && typeof x.id === 'string');
      rbFirst();
      if (!RB.list.some((x) => x.id === RB.id && !x.deleted)) rbTurn(RB_DEFAULT); // 看的那一種刪了:回一般開發,那一種沒存的字不帶過去
      for (const x of RB.list) { // 內建的名字是詞 key:每一種讀一次它的四語
        if (!x.builtin || x.id === RB.id || RB.named[x.id]) continue;
        const d = await call('GET', '/api/v1/dev-flow/rulebooks/' + encodeURIComponent(x.id));
        if (d.ok && d.body && d.body.words && typeof d.body.words === 'object') { Object.assign(RB.words, d.body.words); RB.named[x.id] = true; }
      }
      const own = await call('GET', '/api/v1/dev-flow/custom-cells');
      if (own.ok && own.body && Array.isArray(own.body.cells)) RB.own = own.body.cells.filter((x) => some(x) && typeof x.id === 'string' && some(x.body));
      const r = await call('GET', '/api/v1/dev-flow/rulebooks/' + encodeURIComponent(RB.id));
      if (r.ok && r.body && Array.isArray(r.body.cells) && r.body.version) { RB.v = r.body; Object.assign(RB.words, r.body.words || {}); RB.named[RB.id] = true; if (RB.seen !== RB.id + ':' + rbBase()) rbNewer(); RB.seen = RB.id + ':' + rbBase(); RB.preview = {}; RB.previewBad = {}; RB.turn += 1; } // 同一版重讀:打到一半的字留著;換了一版,只丟內容變了的那幾格
      else rbSay(W.rb_bad_read);
      // 2.3:同一版的圖(座標、線、出口都是 AIB 算的);讀不到就只畫清單
      const g = await call('GET', '/api/v1/dev-flow/rulebooks/' + encodeURIComponent(RB.id) + '/graph');
      RB.graph = g.ok && g.body && Array.isArray(g.body.cells) && g.body.layout ? g.body : null;
      if (RB.graph) { Object.assign(RB.words, RB.graph.words || {}); for (const x of RB.graph.cells) { const o = ownOf(x); if (o) x.name = String(o.body.name || ''); } }
      const s = await call('GET', '/api/v1/dev-flow/projects/' + encodeURIComponent(openId) + '/settings');
      if (s.ok && s.body && typeof s.body.ai_lang === 'string') RB.lang = s.body.ai_lang;
      if (rbSig() !== RB.drawn) drawRb(); // 一樣不重畫:正在打的字、焦點、捲到的位置都不動
      trDraw(); // 拆解頁的選單、「跟上層:X」的名字跟著清單
      loadCh(); // 改過的紀錄跟著規章一起重讀(2.6.3)
      rbWordRead();
    } finally {
      RB.busy = false;
      document.dispatchEvent(new CustomEvent('dfw:words')); // 格子、規章的名字讀到了:開著的卡片(dev-flow-card.js)補上
      if (RB.again) { RB.again = false; loadRb(); }
    }
  }
  async function loadPreview(key) {
    const now = () => JSON.stringify([openId, RB.id, RB.turn]), at = now(), one = at + key;
    if (!openId || RB.reading[one]) return; // 正在讀的不再送一次
    RB.reading[one] = true;
    let r;
    try { r = await call('GET', '/api/v1/dev-flow/rulebooks/' + encodeURIComponent(RB.id) + '/cells/' + encodeURIComponent(key) + '/prompt?project=' + encodeURIComponent(openId)); } finally { delete RB.reading[one]; }
    if (now() !== at) return; // 換了專案、換了一種規章、存了新的一版:回來的是舊字,不畫
    if (r.ok && r.body && typeof r.body.prompt === 'string') { RB.preview[key] = r.body.prompt; delete RB.previewBad[key]; } else RB.previewBad[key] = true;
    drawRbWord();
  }
  const RB_WHY = { name_taken: 'rbl_e_name', name_blank: 'rbl_e_name', name_too_long: 'rbl_e_long', builtin_kept: 'rbl_e_builtin', rulebook_gone: 'rbl_e_gone', rulebook_unknown: 'rbl_e_gone', replace_self: 'rbl_e_self', revision_mismatch: 'e_stale', fixed_cell_moved: 'rb_fixed_why', review_out_of_range: 'rb_range_why', cell_key_twice: 'rb_e_key', cell_key_does_not_read: 'rb_e_key', line_text: 'rb_e_line', line_key_or_text: 'rb_e_line', rulebook_too_big: 'rb_e_big', nothing_to_undo: 'rb_e_undo', ai_lang: 'rb_e_lang', idem_conflict: 'e_conflict' };
  // 2.3 的核對(aib-core graph 的代碼):照代碼說原因,不認得的說「沒辦法做」
  Object.assign(RB_WHY, { cell_kind_unknown: 'gr_e_kind', kind_not_in_rulebook: 'gr_e_kind', setting_unknown: 'gr_e_setting', setting_bad: 'gr_e_setting', exit_unknown: 'gr_e_range', exit_to_self: 'gr_e_self', exit_to_start: 'gr_e_start', exit_out_of_range: 'gr_e_range', review_fail_is_return: 'gr_e_review', retry_out_of_range: 'gr_e_retry', stop_not_here: 'gr_e_stop', exit_to_no_cell: 'gr_e_nocell', no_branch_in_rulebook: 'gr_e_branch', exit_not_joined: 'gr_e_joined', kind_not_joined: 'gr_e_kind', custom_place_not_joined: 'gr_own_where', custom_review_not_joined: 'gr_e_own_review', custom_ai_not_joined: 'gr_e_own_ai', custom_cell_unknown: 'gr_e_own_gone' });
  let rbPending = null; // 連不上的那一次:同一件事再按送同一把鑰匙(不會多一版)
  async function rbSend(body, done) {
    if (RB.sending) return;
    const sig = JSON.stringify(body);
    const key = rbPending && rbPending.sig === sig ? rbPending.key : newKey();
    rbPending = { sig, key };
    RB.sending = true;
    let r;
    try { r = await call('POST', '/api/v1/act', Object.assign({}, body, { idem_key: key })); } finally { RB.sending = false; }
    if (r.code === 'offline') return rbSay(W.e_net_act);
    rbPending = null;
    if (r.ok) { rbSay(''); if (done) done(r.body); return loadRb(); }
    rbFail(r, body, done);
  }
  function rbFail(r, body, done) {
    if (r.status === 409 && r.code === 'plugin_off') return draw('plugin_off');
    if (r.status === 401) return draw('no_credential');
    if (r.status === 403) return rbSay(W.e_page_act);
    if (r.code === 'backfill_changed') { // 確認之後數目或清單變了:不寫,照 AIB 現在的數目重問
      const base = Object.assign({}, body);
      delete base.backfill_ok;
      rbSay(W.bf_changed);
      return bfAsk(base, r.body, done);
    }
    if (r.code === 'name_taken' && r.body && r.body.what === 'cell') return rbSay(fill(W.tp_e_cell, { name: String(r.body.name || '') }));
    if (r.code === 'rulebook_in_use' && body.type === 'dev_flow_rulebook_delete') { // 有人在用:列出來、選換成哪一種
      const p = Array.isArray(r.body.projects) ? r.body.projects.length : 0, i = Array.isArray(r.body.items) ? r.body.items.length : 0;
      const to = RB.list.find((x) => x.id !== body.rulebook && !x.deleted);
      RB.del = { id: body.rulebook, p, i, to: to ? to.id : '' };
      rbSay('');
      return drawRb();
    }
    const w = Object.prototype.hasOwnProperty.call(RB_WHY, r.code) ? RB_WHY[r.code] : '';
    rbSay(w ? W[w] : W.e_other_act);
    if (r.code === 'revision_mismatch' || r.code === 'cell_key_twice' || r.code === 'cell_key_does_not_read' || r.code === 'rulebook_gone' || r.code === 'rulebook_unknown') loadRb();
    if (r.code === 'name_taken' && body.type === 'dev_flow_rulebook_undelete') rbSay(W.rbl_e_name_back);
    if (r.code === 'name_taken' || r.code === 'name_blank') drawRb(); // 重複或空白:保留舊的名字
  }
  // 2.2 §2 補審先問:會動到位置的(改格子、還原、指定、刪除換掉、取消刪除)先帶 dry_run 送,AIB 不寫任何東西;
  //   會補審 N 個 → 問;按「確認」才帶 backfill_ok {n, items_sha}(AIB 回的原樣)再送;0 個直接送;按「取消」= 不送
  const BF = { ask: null, busy: false };
  async function bfSend(body, done) {
    if (BF.busy || RB.sending) return;
    BF.busy = true;
    let r;
    try { r = await call('POST', '/api/v1/act', Object.assign({}, body, { dry_run: true, idem_key: newKey() })); } finally { BF.busy = false; }
    if (r.code === 'offline') return rbSay(W.e_net_act);
    if (!(r.ok && r.body && r.body.dry_run === true)) return rbFail(r, body, done);
    if (Number(r.body.backfill) > 0) return bfAsk(body, r.body, done);
    rbSend(body, done);
  }
  function bfAsk(body, c, done) {
    const of = (body.target && body.target.item) || '';
    if (PROG.card && PROG.card !== of) return trDraw(); // 等回答時換了卡片:不問,當作取消(afb95 f89aa58c6 L1)
    BF.ask = { body, done, n: Number(c && c.backfill) || 0, items: c && Array.isArray(c.items) ? c.items.map(String) : [], sha: String((c && c.items_sha) || '') };
    drawAsk();
  }
  function bfYes() {
    const a = BF.ask;
    if (!a) return;
    BF.ask = null; drawAsk();
    rbSend(Object.assign({}, a.body, { backfill_ok: { n: a.n, items_sha: a.sha } }), a.done);
  }
  const bfItem = () => (BF.ask && BF.ask.body.target && BF.ask.body.target.item) || '';
  function bfNo() { const of = bfItem(); BF.ask = null; drawAsk(); if (of) trDraw(); } // 選單回到沒換的那一種
  function drawAsk() {
    const box = $('dfAsk');
    box.textContent = '';
    box.hidden = !BF.ask;
    if (!BF.ask) return;
    box.appendChild(el('b', '', fill(W.bf_ask, { n: BF.ask.n })));
    box.appendChild(el('span', 'dfat', W.bf_why));
    const names = BF.ask.items.map((id) => { const i = items().find((x) => x.id === id); return i ? String(i.name || '') : ''; }).filter(Boolean);
    if (names.length) box.appendChild(el('span', 'dfat', names.join(W.a_sep))); // 這個專案裡的那幾個(名字從樹來)
    const bar = el('div', 'dfbtns');
    bar.appendChild(btn(W.bf_ok, bfYes, 'g'));
    bar.appendChild(btn(W.cancel, bfNo));
    box.appendChild(bar);
  }
  // 2.2.4 規章清單:新增(從一般開發)、複製這一種、改名、刪除(有人在用先選換成哪一種)、取消刪除
  function rbPick(id) {
    RB.first = openId;
    if (id === RB.id) return;
    rbTurn(id);
    loadRb();
  }
  // 打開一個專案的第一次,先看它在用的那一種(aeb5c ede5d241e L1);之後不替人換,正在打字也不換
  function rbFirst() {
    const id = tree && typeof tree.rulebook === 'string' ? tree.rulebook : '';
    if (!id || RB.first === openId || rbTyped()) return;
    RB.first = openId;
    if (RB.list.some((x) => x.id === id && !x.deleted)) rbTurn(id);
  }
  function rbTurn(id) {
    if (id === RB.id) return;
    const lost = rbTyped();
    Object.assign(RB, { id, v: null, del: null, open: '', edit: null, kept: {}, preview: {}, previewBad: {}, undoTo: 0, adding: -1, shake: '' });
    rbSay(lost ? W.rb_lost : '');
  }
  function rbNameIn() {
    const name = $('dfRbNew').value.trim();
    if (!name) { rbSay(W.rbl_e_name); return ''; }
    if ([...name].length > 40) { rbSay(W.rbl_e_long); return ''; }
    return name;
  }
  function rblCreate(from) {
    const name = rbNameIn();
    if (!name) return;
    rblSend(from ? { name, from } : { name });
  }
  // 2.1.5 把「AIB 開發」加進來:名字沒打就用範本的,字用這一頁的語言
  function rblAdd() {
    const typed = $('dfRbNew').value.trim(), name = typed ? rbNameIn() : W.tp_name;
    if (name) rblSend({ name, template: 'aib_dev', lang });
  }
  function rblSend(what) {
    rbSend(Object.assign({ type: 'dev_flow_rulebook_create' }, what), (b) => {
      $('dfRbNew').value = '';
      const w = b && Array.isArray(b.written) ? b.written.find((x) => x && x.rulebook && typeof x.rulebook.id === 'string') : null;
      if (w) rbPick(w.rulebook.id);
    });
  }
  function rblRename() {
    const name = rbNameIn();
    if (name) rbSend({ type: 'dev_flow_rulebook_rename', rulebook: RB.id, name }, () => { $('dfRbNew').value = ''; });
  }
  function rblDelete(id) { bfSend({ type: 'dev_flow_rulebook_delete', rulebook: id }, () => { RB.del = null; }); }
  function rblReplace() {
    const d = RB.del;
    if (!d || !d.to) return;
    bfSend({ type: 'dev_flow_rulebook_delete', rulebook: d.id, replace_with: d.to }, () => { RB.del = null; });
  }
  function rblUndelete(id) {
    bfSend({ type: 'dev_flow_rulebook_undelete', rulebook: id }, (b) => {
      const n = b && Array.isArray(b.not_restored) ? b.not_restored.length : 0;
      if (n) rbSay(fill(W.rbl_not_restored, { n }), true); // 刪了之後你又改過的,不換回來
    });
  }
  const rbBase = () => Number(RB.v && RB.v.version && RB.v.version.version) || 0;
  function rbSave(cells, done) { bfSend({ type: 'dev_flow_rulebook_edit', rulebook: RB.id, base_version: rbBase(), cells }, done); }
  // 固定格硬拖:晃一下、說原因(晃完 animationend 自己停,不計時)
  function rbShake(key, why) { RB.shake = key; rbSay(why); drawRb(); }
  function rbMove(from, to) {
    const cells = strip(RB.v.cells);
    if (to < 0 || to >= cells.length || from === to) return;
    if (RB.v.cells[from] && RB.v.cells[from].fixed === true) return rbShake(cells[from].key, W.rb_fixed_why);
    const [c] = cells.splice(from, 1);
    cells.splice(to, 0, c);
    const p = cells.findIndex((x) => x.kind === 'plan'), l = cells.findIndex((x) => x.kind === 'lookback');
    if (to <= p || to >= l) return rbShake(c.key, W.rb_range_why);
    rbSave(cells);
  }
  function rbDelete(i) {
    const cells = strip(RB.v.cells);
    if (RB.v.cells[i] && RB.v.cells[i].fixed === true) return rbShake(cells[i].key, W.rb_fixed_why);
    const before = rbBase();
    cells.splice(i, 1);
    rbSave(cells, () => { RB.undoTo = before; });
  }
  // 取消刪除:送回刪之前那一版的格子(又是新的一版,只加)
  async function rbUndoDelete() {
    if (!RB.undoTo) return;
    const r = await call('GET', '/api/v1/dev-flow/rulebooks/' + encodeURIComponent(RB.id) + '?version=' + RB.undoTo);
    if (!(r.ok && r.body && Array.isArray(r.body.cells))) return rbSay(W.rb_bad_read);
    rbSave(strip(r.body.cells), () => { RB.undoTo = 0; });
  }
  const OWN = 'own:'; // 選單裡自己的格子:own:<id>
  function rbAdd(i, kind) {
    const cells = strip(RB.v.cells);
    let n = 1;
    const own = kind.startsWith(OWN) ? kind.slice(OWN.length) : '', pre = own ? 'own_' : 'review_'; // 2.4.4:自己的格子;前面的「問你」由 AIB 補
    while (cells.some((c) => c.key === pre + n)) n++;
    cells.splice(i, 0, Object.assign({ key: pre + n, kind: own ? 'custom' : kind, todo: [], rules: [] }, own ? { settings: { cell: own } } : {}));
    RB.adding = -1;
    rbSave(cells);
  }
  function rbSaveCell(i) {
    const cells = strip(RB.v.cells);
    const E = RB.edit;
    if (!E || !cells[i]) return;
    const filled = (l) => typeof l.text !== 'string' || l.text.trim() !== ''; // 空的新一條不存
    cells[i].todo = E.todo.filter(filled).map((l) => lineOut(l, false));
    cells[i].rules = E.rules.filter(filled).map((r) => lineOut(r, true));
    if (E.settings) { if (some(E.settings)) cells[i].settings = E.settings; else delete cells[i].settings; }
    if (E.fail !== undefined) gFailTo(cells[i], E.fail);
    E.sent = rbFresh(cells[i]).was; E.at = rbNow(E); // 送出那時的樣子:之後又打的字不算存過
    rbSave(cells, (b) => { E.was = E.at; rbSay(fill(W.rb_saved, { n: b && b.version ? b.version.version : '' }), true); });
  }
  function lineRow(list, j, rule) {
    const row = el('div', 'dfln');
    const inp = el('input', 'dfin');
    inp.type = 'text'; inp.maxLength = 200; inp.value = lineText(list[j]);
    // 改了內建的那一條:存成你打的字,不再跟著翻譯(aeb5c r1 M1);打字不重畫
    inp.addEventListener('input', () => { list[j] = rule ? { text: inp.value, scope: list[j].scope } : { text: inp.value }; });
    row.appendChild(inp);
    if (rule) {
      const sel = el('select', 'dfsel');
      for (const sc of ['this', 'every']) { const o = el('option', '', sc === 'this' ? W.rb_this : W.rb_every); o.value = sc; sel.appendChild(o); }
      sel.value = list[j].scope === 'every' ? 'every' : 'this';
      sel.addEventListener('change', () => { list[j] = Object.assign({}, list[j], { scope: sel.value }); });
      row.appendChild(sel);
    }
    row.appendChild(btn(W.rb_up, () => { if (j > 0) { [list[j - 1], list[j]] = [list[j], list[j - 1]]; drawRb(); } }));
    row.appendChild(btn(W.rb_down, () => { if (j < list.length - 1) { [list[j + 1], list[j]] = [list[j], list[j + 1]]; drawRb(); } }));
    row.appendChild(btn(W.rb_del, () => { list.splice(j, 1); drawRb(); }));
    return row;
  }
  // 點一格:要做的事、規章(審查格多「什麼時候、誰來審」)自己打開;收著的那一塊只換標題旁的字
  function rbOpen(key) {
    if (key !== RB.open) { rbKeep(); RB.open = key; } // 再按同一格、換一格再回來:打到一半的字都還在
    document.dispatchEvent(new CustomEvent('dfw:unfold', { detail: { keys: ['rb_todo', 'rb_rule', 'rb_who'] } }));
    drawRb(); rbWordRead();
  }
  const rbCell = () => (RB.v ? RB.v.cells.find((c) => c && c.key === RB.open) || null : null);
  const rbReview = (c) => { const g = c && gCell(c.key); return g ? g.review === true : /^review_/.test(String((c && c.kind) || '')); };
  // 沒存的字:E.was 是打開時(或存好時)的樣子,和現在不同就是打過
  const rbNow = (E) => JSON.stringify([E.todo, E.rules, E.fail === undefined ? '' : E.fail, E.settings || E.set0]);
  const rbTyped = () => [RB.edit].concat(Object.values(RB.kept)).some((E) => E && E.was !== rbNow(E));
  function rbKeep() { if (RB.edit) RB.kept[RB.open] = RB.edit; RB.edit = null; }
  function rbEdit(c) {
    if (!RB.edit) RB.edit = RB.kept[c.key] || null;
    if (!RB.edit) RB.edit = rbFresh(c);
    return RB.edit;
  }
  function rbFresh(c) { const E = { todo: (c.todo || []).map((l) => lineOut(l, false)), rules: (c.rules || []).map((r) => lineOut(r, true)), set0: some(c.settings) ? c.settings : {} }; E.was = rbNow(E); return E; }
  // 換了一版:那一格的內容和打字前(或自己剛存的)一樣,沒存的字就留著;真的變了、沒了才丟,丟了說一聲
  function rbNewer() {
    rbKeep();
    const kept = {}; let lost = false;
    for (const [k, E] of Object.entries(RB.kept)) {
      const c = RB.v.cells.find((x) => x && x.key === k), was = c ? rbFresh(c).was : '', mine = !!c && was === E.sent;
      if (rbNow(E) === E.was || (mine && rbNow(E) === E.at)) continue; // 沒有沒存的字:照新的一版畫
      if (mine || (c && was === E.was)) { E.was = was; kept[k] = E; } else lost = true;
    }
    RB.kept = kept;
    if (lost) rbSay(W.rb_lost);
  }
  function rbSaveBar(box, i, both) { const bar = el('div', 'dfbtns'); bar.appendChild(btn(W.rb_save, () => rbSaveCell(i), 'g')); if (both) bar.appendChild(el('span', 'dfempty', W.rb_both)); box.appendChild(bar); }
  function rbType(box, j) { const x = box.querySelectorAll('input')[j]; if (x) x.focus(); } // 加了一條:游標就在那一條裡
  // 3 要做的事、4 要守的規章、審查格的「什麼時候、誰來審」:同一格、同一份沒存的字,哪一塊按「存」都一起存
  function drawRbCell() {
    const c = rbCell(), todo = $('dfRbTodo'), rules = $('dfRbRules'), who = $('dfRbWho');
    todo.textContent = ''; rules.textContent = ''; who.textContent = '';
    if (!c) return;
    const i = RB.v.cells.indexOf(c), E = rbEdit(c), review = rbReview(c);
    if (c.kind === 'custom') { // 2.4.4:要做什麼在那一格自己的版本裡,不在規章
      const o = ownOf(c);
      if (o) todo.appendChild(el('p', 'dfbody', String(o.body.todo || '')));
      todo.appendChild(el('span', 'dfat', W.gr_own_todo));
    } else {
      E.todo.forEach((l, j) => todo.appendChild(lineRow(E.todo, j, false)));
      todo.appendChild(btn(W.rb_add_line, () => { E.todo.push({ text: '' }); drawRb(); rbType(todo, E.todo.length - 1); }));
    }
    gSettings(todo, c, E);
    if (!review) gNext(todo, c, i, E);
    rbSaveBar(todo, i, true);
    E.rules.forEach((r, j) => rules.appendChild(lineRow(E.rules, j, true)));
    rules.appendChild(btn(W.rb_add_rule, () => { E.rules.push({ text: '', scope: 'this' }); drawRb(); rbType(rules, E.rules.length - 1); }));
    rbSaveBar(rules, i, true);
    if (review) {
      if (RBW()) RBW().who(who, c.kind);
      gNext(who, c, i, E);
      const g = gCell(c.key);
      if (g && g.exit_joined === true) rbSaveBar(who, i); // 退回到哪裡選得了才有得存
    }
  }
  // 5 AI 會讀到的字:打開了才讀(讀不到的,下一次有事發生再試);AIB 給的字原樣顯示(textContent)
  function rbWordRead() { const k = RB.open; if (RB.wordOpen && k && RB.v && RB.preview[k] === undefined) { drawRbWord(); loadPreview(k); } }
  function drawRbWord() {
    const k = RB.open;
    $('dfRbWord').textContent = RB.previewBad[k] ? W.rb_preview_bad : RB.preview[k] === undefined ? W.loading : RB.preview[k];
  }
  // 2.3.2 卡片的設定:照 AIB 給的這一種的設定鍵畫欄位(字、數字、要不要);值照原樣存在 E.settings,存的時候 AIB 再核
  const S_WORD = { what: 'gr_s_what', question: 'gr_s_question', title: 'gr_s_title', with_time: 'gr_s_with_time', words: 'gr_s_words', keep_days: 'gr_s_keep_days', rules_checked: 'gr_s_rules_checked', rules_least: 'gr_s_rules_least', rules_all: 'gr_s_rules_all' };
  const S_OF = { R1: 'gr_w_R1', claim: 'gr_w_claim', web: 'gr_w_web' }; // 2.1.5 一項設定裡的字;不認得的照原樣
  const sWord = (w) => W[chOwn(S_OF, w) ? S_OF[w] : ''] || String(w);
  function gSettings(box, c, E) {
    const g = RB.graph || {}, k = [g.palette, g.fixed].map((l) => (Array.isArray(l) ? l.find((x) => x && x.kind === c.kind) : null)).find(Boolean);
    if (c.kind === 'custom' || c.kind === 'ask') return; // 2.4.4:裡面是格子的代號,AIB 管
    const keys = k && Array.isArray(k.settings) ? k.settings.filter((x) => x && typeof x.key === 'string' && x.type && typeof x.type === 'object') : [];
    if (!keys.length) return;
    if (!E.settings) E.settings = Object.assign({}, some(c.settings) ? c.settings : {});
    box.appendChild(el('h3', '', W.gr_set));
    for (const sk of keys) {
      if (Array.isArray(sk.type.words)) { // 2.1.5 勾哪幾個;一個都沒勾 = 沒有這項設定
        box.appendChild(el('span', 'dfat', W[S_WORD[sk.key]] || W.gr_set));
        for (const w of sk.type.words) {
          const one = el('label', 'dfln'), tick = el('input'), on = () => (Array.isArray(E.settings[sk.key]) ? E.settings[sk.key] : []);
          tick.type = 'checkbox'; tick.checked = on().includes(w);
          tick.addEventListener('change', () => { const all = sk.type.words.filter((x) => (x === w ? tick.checked : on().includes(x))); if (all.length) E.settings[sk.key] = all; else delete E.settings[sk.key]; });
          one.appendChild(tick); one.appendChild(el('span', '', sWord(w))); box.appendChild(one);
        }
        continue;
      }
      const row = el('label', 'dfln');
      row.appendChild(el('span', 'dfat', W[S_WORD[sk.key]] || W.gr_set));
      const inp = el('input', 'dfin');
      if (sk.type.flag) {
        inp.type = 'checkbox'; inp.checked = E.settings[sk.key] === true;
        inp.addEventListener('change', () => { E.settings[sk.key] = inp.checked; });
      } else if (sk.type.rules) {
        inp.type = 'text'; inp.maxLength = 120; inp.placeholder = 'R16 R18 R21';
        inp.value = Array.isArray(E.settings[sk.key]) ? E.settings[sk.key].join(' ') : '';
        inp.addEventListener('input', () => { const all = inp.value.toUpperCase().split(/[^A-Z0-9]+/).filter(Boolean); if (all.length) E.settings[sk.key] = Array.from(new Set(all)); else delete E.settings[sk.key]; });
      } else if (Array.isArray(sk.type.int)) {
        inp.type = 'number'; inp.min = String(sk.type.int[0]); inp.max = String(sk.type.int[1]); inp.step = '1';
        inp.value = E.settings[sk.key] === undefined ? '' : String(E.settings[sk.key]);
        inp.addEventListener('input', () => { const n = Number(inp.value); if (inp.value === '') delete E.settings[sk.key]; else E.settings[sk.key] = Number.isInteger(n) ? n : inp.value; });
      } else {
        inp.type = 'text'; inp.maxLength = Number(sk.type.text) || 200;
        inp.value = typeof E.settings[sk.key] === 'string' ? E.settings[sk.key] : '';
        inp.addEventListener('input', () => { if (inp.value === '') delete E.settings[sk.key]; else E.settings[sk.key] = inp.value; });
      }
      row.appendChild(inp);
      box.appendChild(row);
    }
  }
  // 2.3.5 卡片最下面「接下去」:成功在規章圖固定接下一格(灰字);失敗四種選一(審查格只有退回到哪一格)。
  //   值是 AIB 給的這一格現在的失敗(寫的或預設的);能退回的格子不在頁面判斷,存的時候 AIB 核(exit_out_of_range 等)
  const failSig = (f) => (!f || typeof f !== 'object' ? 'notify' : f.goto ? 'goto:' + String(f.goto) : f.retry ? 'retry:' + Number(f.retry) : f.stop ? 'stop' : 'notify');
  function gFailTo(cell, sig) {
    const ex = Object.assign({}, some(cell.exits) ? cell.exits : {});
    const f = sig === 'stop' ? { stop: true } : /^retry:[12]$/.test(sig) ? { retry: Number(sig.slice(6)) } : /^goto:/.test(sig) ? { goto: sig.slice(5) } : { notify: true };
    ex.fail = f;
    cell.exits = ex;
  }
  function gNext(box, c, i, E) {
    const g = gCell(c.key);
    if (!g) return;
    box.appendChild(el('h3', '', W.gr_next));
    box.appendChild(el('span', 'dfat', W.gr_ok_next));
    const row = el('label', 'dfln');
    row.appendChild(el('span', 'dfat', g.review === true ? W.gr_review_back : W.gr_fail));
    if (g.exit_joined !== true) { // 步進機還不照這一格寫下的失敗走(AIB 說的):只顯示現在照哪一個走,不給選
      const back = some(g.fail) && g.fail.goto ? RB.v.cells.find((x) => x && x.key === g.fail.goto) : null;
      row.appendChild(el('span', 'dfat', back ? (g.review === true ? cellName(back) : fill(W.gr_f_goto, { name: cellName(back) })) : W.gr_f_notify));
      row.title = W.gr_e_joined;
      box.appendChild(row);
      return;
    }
    const sel = el('select', 'dfsel');
    const opts = [];
    if (g.review !== true) { opts.push(['notify', W.gr_f_notify], ['retry:1', W.gr_f_retry1], ['retry:2', W.gr_f_retry2]); if (g.can_stop === true) opts.push(['stop', W.gr_f_stop]); }
    const to = Array.isArray(g.fail_to) ? g.fail_to : []; // 能退回到哪幾格由 AIB 給
    for (const x of RB.v.cells) if (x && to.includes(x.key)) opts.push(['goto:' + x.key, g.review === true ? cellName(x) : fill(W.gr_f_goto, { name: cellName(x) })]);
    for (const [v, t] of opts) { const o = el('option', '', t); o.value = v; sel.appendChild(o); }
    sel.value = E.fail !== undefined ? E.fail : failSig(g.fail);
    sel.addEventListener('change', () => { E.fail = sel.value; });
    row.appendChild(sel);
    box.appendChild(row);
  }
  // 2.3:規章的圖(graph.js 畫,座標、線由 AIB 給)。點一格 = 打開它的卡片;拖出口接到別格 = 改那一格的出口存成新的一版
  function gDraw() {
    const host = $('dfGraph');
    if (RB.gview) { RB.gview.destroy(); RB.gview = null; }
    host.textContent = '';
    const can = !!(RB.graph && typeof AibGraph === 'object' && AibGraph);
    $('dfRbMap').hidden = !can; $('dfRbMap').textContent = RB.map ? W.rb_cards : W.gr_open;
    host.hidden = !can || !RB.map; $('dfCells').hidden = !host.hidden; // 圖和卡片二選一
    if (host.hidden) return;
    RB.gview = AibGraph.create(host, {
      lang, editable: true,
      canConnect: async (from, exit) => {
        const g = gCell(from);
        if (exit === 'fail' && !(g && g.exit_joined === true)) { rbSay(W.gr_e_joined); return { cells: [] }; }
        const r = await call('GET', '/api/v1/dev-flow/rulebooks/' + encodeURIComponent(RB.id) + '/graph/can-connect?from=' + encodeURIComponent(from) + '&exit=' + exit + '&version=' + rbBase());
        return r.ok && r.body ? r.body : { cells: [] };
      },
      onConnect: gConnect,
      onPick: rbOpen,
      onSay: (t) => rbSay(t),
    });
    RB.gview.show(RB.graph, false);
  }
  // 拖好了:成功線在規章圖永遠是下一格,不寫進規章(aeb5c 2.3 L1:寫了,之後在中間插一格、刪一格就被拒);失敗線 = 這一格的失敗退回到放開的那一格
  function gConnect(from, exit, to) {
    const cells = strip(RB.v.cells), c = cells.find((x) => x.key === from);
    if (!c) return;
    if (exit !== 'fail') { rbSay(W.gr_ok_next); return; }
    gFailTo(c, 'goto:' + to);
    rbSave(cells, (b) => rbSay(fill(W.gr_connected, { n: b && b.version ? b.version.version : '' }), true));
  }
  function plusRow(i) {
    const li = el('li', 'dfplus');
    const kinds = (Array.isArray(RB.v.kinds) ? RB.v.kinds : []).filter((k) => !(RB.v.fixed_kinds || []).includes(k));
    const sel = el('select', 'dfsel');
    for (const k of kinds) { const o = el('option', '', rbWord('ui.devflow.cell.' + k)); o.value = k; sel.appendChild(o); }
    if (RB.own.length) { // 2.4.4:名字是本人的字
      const g = el('optgroup'); g.label = W.gr_own;
      for (const x of RB.own) { const o = el('option', '', String(x.body.name || '')); o.value = OWN + x.id; g.appendChild(o); }
      sel.appendChild(g);
      li.title = W.gr_own_where;
    }
    li.appendChild(sel);
    if (RB.own.length) li.appendChild(el('span', 'dfat', W.gr_own_where));
    li.appendChild(btn(W.rb_add_go, () => rbAdd(i, sel.value), 'g'));
    li.appendChild(btn(W.cancel, () => { RB.adding = -1; drawRb(); }));
    return li;
  }
  // 一格一張卡:審查不佔站號、金色;「過了 N / 全部」由 dev-flow-rules.js 填進 data-passed 那一格
  function cellRow(c, i, no, plus) {
    const on = RB.open === c.key, review = rbReview(c);
    const li = el('li', 'dfcell ' + (c.fixed === true ? 'fixed' : 'movable') + (review ? ' rv' : '') + (on ? ' on' : '') + (RB.shake === c.key ? ' shake' : ''));
    li.draggable = true;
    li.addEventListener('dragstart', (e) => {
      if (c.fixed === true) { e.preventDefault(); return rbShake(c.key, W.rb_fixed_why); }
      RB.drag = i; e.dataTransfer.effectAllowed = 'move'; rbSay(W.rb_drag, true);
    });
    // 拖的時候只換金線的位置,不重畫(重畫會打斷拖曳)
    li.addEventListener('dragover', (e) => {
      if (RB.drag < 0) return;
      e.preventDefault();
      for (const x of $('dfCells').querySelectorAll('.over')) x.classList.remove('over');
      li.classList.add('over');
    });
    li.addEventListener('drop', (e) => { e.preventDefault(); const from = RB.drag; RB.drag = -1; rbSay(''); if (from >= 0 && from !== i) rbMove(from, i); else drawRb(); });
    li.addEventListener('dragend', () => { if (RB.drag >= 0) { RB.drag = -1; rbSay(''); drawRb(); } });
    li.addEventListener('animationend', () => { if (RB.shake === c.key) { RB.shake = ''; li.classList.remove('shake'); } });
    const head = btn('', () => rbOpen(c.key), 'dfcellhead');
    head.setAttribute('data-k', 'cell:' + c.key); head.setAttribute('aria-pressed', on ? 'true' : 'false');
    head.appendChild(el('span', 'dfgold', review ? W.rb_review : String(no)));
    head.appendChild(el('span', 'dfnm', cellName(c)));
    head.appendChild(el('span', c.fixed === true ? 'dflock' : 'dfmove', c.fixed === true ? W.rb_locked : W.rb_movable));
    const passed = el('span', 'dfat dfpassed'); passed.setAttribute('data-passed', c.key); head.appendChild(passed);
    li.appendChild(head);
    if (plus) { // 兩格中間的「+」
      const b = btn(W.rb_add_review, () => { RB.adding = i; drawRb(); }, 'dfadd');
      b.title = W.rb_add_review_t; b.setAttribute('aria-label', W.rb_add_review_t); li.appendChild(b);
    }
    if (c.fixed !== true) { // 鍵盤:格子下方的往前、往後、刪掉
      const bar = el('div', 'dfbtns');
      for (const [t, fn] of [[W.rb_up, () => rbMove(i, i - 1)], [W.rb_down, () => rbMove(i, i + 1)], [W.rb_del, () => rbDelete(i)]]) { const b = btn(t, fn); b.setAttribute('data-k', t + ':' + c.key); bar.appendChild(b); }
      li.appendChild(bar);
    }
    return li;
  }
  // 窄畫面:選到的那一格下面一行,說變的在下面哪裡;按了才捲過去(aeb5c L1)
  function downRow(c) {
    const li = el('li', 'dfdown'), n = c.kind === 'custom' ? 1 : (c.todo || []).length;
    const b = btn(fill(W.rb_below, { n, m: (c.rules || []).length }), () => rbGo('rb_todo')); b.setAttribute('data-k', 'down');
    li.appendChild(b); return li;
  }
  function rbGo(key) { document.dispatchEvent(new CustomEvent('dfw:unfold', { detail: { keys: [key], go: true } })); }
  function rbBack() { if (RB.map && !$('dfGraph').hidden) { rbGo('rb_flow'); return; } const b = Array.from($('dfCells').querySelectorAll('.dfcellhead')).find((x) => x.getAttribute('aria-pressed') === 'true'); document.dispatchEvent(new CustomEvent('dfw:unfold', { detail: { keys: ['rb_flow'] } })); if (b) { b.scrollIntoView({ block: 'center' }); b.focus({ preventScroll: true }); } }
  // 規章清單(10.3、2.2.4):每一種一列,幾格審查照 AIB 算的(reviews);「用在」由 dev-flow-rules.js 填這個專案的任務數,讀不到才寫一共幾個小項(minors)。
  //   「點開看」和「這個專案改用」是兩顆不同的鈕;刪了的灰著、可以取消刪除
  function drawRbList(tb) {
    const pr = tree && typeof tree.rulebook === 'string' ? tree.rulebook : '';
    for (const b of RB.list) {
      const on = b.id === RB.id, li = el('li', 'dfrow dfrbl' + (on ? ' on' : '') + (b.deleted ? ' gone' : '')), act = el('div', 'dfbtns');
      li.appendChild(el('span', 'dfnm', rbName(b) + (on ? ' · ' + fill(W.rb_version, { n: rbBase() || Number(b.latest_version) || '' }) : '') + (b.deleted ? ' · ' + W.rbl_deleted : '')));
      li.appendChild(el('span', 'dfat', rbFit(b)));
      li.appendChild(el('span', 'dfat', fill(W.rb_n_reviews, { n: Number(b.reviews) || 0 })));
      const used = el('span', 'dfat', fill(W.rb_n_minors, { n: Number(b.minors) || 0 })); used.setAttribute('data-used', b.id); used.setAttribute('data-minors', used.textContent); li.appendChild(used);
      const put = (t, fn) => { const k = btn(t, fn); k.setAttribute('data-k', t + ':' + b.id); act.appendChild(k); };
      if (b.deleted) put(W.rbl_undelete, () => rblUndelete(b.id));
      else {
        if (on) act.appendChild(el('span', 'dfst', W.rb_shown)); else put(W.rb_show, () => rbPick(b.id));
        if (b.id === pr) act.appendChild(el('span', 'dfst gold', W.rb_in_use)); else if (pr) put(W.rb_use, () => bfSend({ type: 'dev_flow_rulebook_assign', target: { project: openId }, rulebook: b.id }, loadTree));
      }
      li.appendChild(act);
      tb.appendChild(li);
    }
    // 2.1.5 AIB 的範本:還沒有從它加進來的才列;加進來的是一份自己的規章
    if (RB.list.length && !RB.list.some((b) => !b.deleted && b.copied_from === 'template:aib_dev')) {
      const li = el('li', 'dfrow dfrbl dftpl'), act = el('div', 'dfbtns'), k = btn(W.tp_add, rblAdd);
      k.setAttribute('data-k', 'tp:aib_dev'); act.appendChild(k);
      li.appendChild(el('span', 'dfnm', W.tp_name)); li.appendChild(el('span', 'dfat', W.tp_fit)); li.appendChild(el('span', 'dfat', W.tp_note)); li.appendChild(act);
      tb.appendChild(li);
    }
    const cur = RB.list.find((x) => x.id === RB.id);
    $('dfRbDel').hidden = !cur || !!cur.builtin;
    const d = RB.del, box = $('dfRbDelBox');
    box.textContent = '';
    box.hidden = !d;
    if (!d) return;
    box.appendChild(el('span', 'dfat', fill(W.rbl_in_use, { p: d.p, i: d.i })));
    const sel = el('select', 'dfsel');
    sel.setAttribute('aria-label', W.as_lab);
    for (const x of RB.list) if (x.id !== d.id && !x.deleted) { const o = el('option', '', rbName(x)); o.value = x.id; sel.appendChild(o); }
    sel.value = d.to;
    sel.addEventListener('change', () => { d.to = sel.value; });
    box.appendChild(sel);
    const bar = el('div', 'dfbtns');
    bar.appendChild(btn(W.rbl_replace_go, rblReplace, 'g'));
    bar.appendChild(btn(W.rbl_replace_no, () => { RB.del = null; drawRb(); }));
    box.appendChild(bar);
  }
  const rbSig = () => JSON.stringify([RB.id, RB.list, RB.v, RB.graph, RB.own, RB.lang, RB.open, RB.adding, RB.undoTo, RB.del, RB.map, tree && tree.rulebook, Object.keys(RB.words).length]);
  // 重畫後焦點留在原來那一顆(同一種鈕、同一格)
  function drawRb() {
    if (!$('dfRb')) return;
    const at = document.activeElement, k = at && at.getAttribute ? at.getAttribute('data-k') : null;
    rbDraw();
    const to = k ? Array.from($('dfRb').querySelectorAll('[data-k]')).find((x) => x.getAttribute('data-k') === k) : null;
    if (to) to.focus({ preventScroll: true });
    document.dispatchEvent(new CustomEvent('dfw:rules'));
  }
  function rbDraw() {
    const v = RB.v;
    const tb = $('dfRbTable'), cl = $('dfCells');
    tb.textContent = ''; cl.textContent = '';
    drawRbList(tb);
    if (v && !rbCell()) { RB.open = v.cells.length && v.cells[0] ? String(v.cells[0].key) : ''; RB.edit = null; } // 還沒點過:先看第一格
    gDraw(); drawRbCell(); drawRbWord();
    RB.drawn = rbSig();
    if (!v) return;
    const cells = v.cells.filter((c) => c && typeof c === 'object');
    const sel = $('dfLang');
    if (!sel.options.length) for (const [code, name] of AI_LANGS) { const o = el('option', '', name); o.value = code; sel.appendChild(o); }
    sel.value = RB.lang || 'zh-TW';
    const p = cells.findIndex((c) => c.kind === 'plan'), l = cells.findIndex((c) => c.kind === 'lookback');
    let no = 0;
    cells.forEach((c, i) => {
      const may = i > p && i <= l; // 「+」只在寫做法之後、回頭看之前
      if (may && RB.adding === i) cl.appendChild(plusRow(i));
      if (!rbReview(c)) no += 1;
      cl.appendChild(cellRow(c, i, no, may && RB.adding !== i));
      if (RB.open === c.key) cl.appendChild(downRow(c));
    });
    $('dfNoReview').textContent = W.rb_no_review;
    $('dfNoReview').hidden = v.no_review !== true;
    $('dfUndoDel').hidden = !RB.undoTo;
    $('dfUndoRestore').hidden = !(v.version && v.version.note === 'restore_default');
  }
  // dev-flow-rules.js 要畫標題旁的字、過了幾個、每一格花多久:規章是哪一種、有哪幾格、看的是哪一格
  const rbView = () => { const c = rbCell(), n = RB.list.filter((x) => !x.deleted).length; return { id: RB.id, name: RB.list.some((x) => x.id === RB.id) ? rbNameOf(RB.id) : '', kinds: n, project: (tree && tree.rulebook) || '', cells: RB.v ? RB.v.cells.filter(some).map((x) => ({ key: x.key, kind: x.kind, name: cellName(x), review: rbReview(x) })) : null, at: c ? { name: cellName(c), review: rbReview(c), kind: c.kind, todo: c.kind === 'custom' ? 1 : (c.todo || []).length, rules: (c.rules || []).length } : null }; };
  // ── 改過的紀錄(FLOW 2.6 做法 r2 §3)──
  // 1. 每一版是誰、什麼時候、改了哪一格的哪一部分,都是 AIB 比好的(GET …/rulebooks/{id}/changes),頁面不自己比;只有部分的名字,沒有字。
  // 2. 「跟前一版並排看」讀那兩版的格子(GET …/rulebooks/{id}?version=n),只能看;存過的一版不會再變,讀過的就留著。
  // 3. 跟著規章一起重讀(打開專案、存了、事件、回到前景),不輪詢、不計時;一樣不重畫;換看別的規章就清掉。
  // 4. 格子照「那一版」的種類叫名字(同一個 key 刪了再加可能是別種);不知道就說「一格」,不顯示 key。
  const CH_STEP = 10; // 一次畫幾版(新的在上面)
  const CH = { id: '', list: null, bad: '', shown: CH_STEP, open: 0, body: {}, sideBad: false, kinds: new Map(), drawn: '', busy: false, again: false };
  const CH_PART = { kind: 'ch_p_kind', todo: 'rb_todo', rules: 'rb_rules', settings: 'gr_set', exits: 'gr_next' };
  const CH_DID = { added: 'ch_added', removed: 'ch_removed', moved: 'ch_moved', changed: 'ch_changed' };
  const chOwn = (o, k) => (Object.prototype.hasOwnProperty.call(o, k) ? o[k] : '');
  const chParts = (c) => (Array.isArray(c.parts) ? c.parts : []).map((p) => W[chOwn(CH_PART, String(p)) || 'ch_p_other']).join(W.a_sep);
  const chBy = (by) => W[by === 'aib' ? 'ch_by_aib' : /^page(:|$)/.test(String(by)) ? 'ch_by_you' : 'ch_by_other']; // 頁面的代號不顯示
  const chWord = (k) => { const w = RB.words[k]; return w && typeof w[lang] === 'string' ? w[lang] : ''; };
  const chCell = (kind) => (kind && (chWord('ui.devflow.cell.' + kind) || chWord('ui.graph.cell.' + kind))) || W.ch_cell;
  const chRead = (b) => (b && Array.isArray(b.versions) && b.versions.length && b.versions.every((v) => v && typeof v === 'object' && Number.isInteger(v.version) && Array.isArray(v.changes)) ? b.versions : null);
  // 從現在這一版往回走:加過的、刪過的、換過種類的格,再往前就不知道是哪一種了
  function chKinds() {
    const at = new Map(), now = new Map(), vs = CH.list || [];
    if (!vs.length || rbBase() !== vs[vs.length - 1].version) return at;
    for (const c of RB.v.cells) if (c && typeof c === 'object') now.set(String(c.key), String(c.kind || ''));
    for (const v of vs.slice().reverse()) {
      at.set(v.version, new Map(now));
      for (const c of v.changes) if (c && (c.change === 'added' || c.change === 'removed' || (Array.isArray(c.parts) && c.parts.includes('kind')))) now.delete(String(c.cell));
    }
    return at;
  }
  function chName(n, key) {
    const c = CH.body[n] ? CH.body[n].find((x) => x.key === key) : null;
    const kind = c ? String(c.kind || '') : (CH.kinds.get(n) || new Map()).get(key);
    return chCell(kind || (RB.v && Array.isArray(RB.v.fixed_kinds) && RB.v.fixed_kinds.includes(key) ? key : '')); // 固定格的 key 就是它的種類
  }
  function chLine(n, c) {
    const did = c && typeof c === 'object' ? chOwn(CH_DID, String(c.change)) : '';
    if (!did) return W.ch_other;
    return fill(W[did], { cell: chName(c.change === 'removed' ? n - 1 : n, String(c.cell)), parts: chParts(c) });
  }
  async function loadCh() {
    if (CH.id !== RB.id) { Object.assign(CH, { id: RB.id, list: null, bad: '', shown: CH_STEP, open: 0, body: {}, sideBad: false, kinds: new Map() }); drawCh(); }
    if (document.hidden || !openId) return;
    if (CH.busy) { CH.again = true; return; }
    CH.busy = true;
    try {
      const id = RB.id;
      const r = await call('GET', '/api/v1/dev-flow/rulebooks/' + encodeURIComponent(id) + '/changes');
      if (id === RB.id && id === CH.id) { // 讀的時候換看別的了:那一份不畫
        const got = r.ok ? chRead(r.body) : null; // 最新的一頁(AIB 一次最多給 50 版);讀過的舊版接得上就留著(存過的不會再變)
        const old = got && CH.list ? CH.list.filter((v) => v.version < got[0].version) : [];
        CH.list = got && old.length && old[old.length - 1].version === got[0].version - 1 ? old.concat(got) : got;
        CH.bad = CH.list ? '' : r.code === 'offline' ? W.offline_t : W.ch_bad;
        CH.kinds = chKinds();
        drawCh();
      }
    } finally {
      CH.busy = false;
      if (CH.again) { CH.again = false; loadCh(); }
    }
  }
  async function chOpen(n) {
    CH.open = CH.open === n ? 0 : n; CH.sideBad = false;
    drawCh();
    if (!CH.open) return;
    const id = CH.id;
    for (const k of [n - 1, n]) {
      if (CH.body[k]) continue;
      const r = await call('GET', '/api/v1/dev-flow/rulebooks/' + encodeURIComponent(id) + '?version=' + k);
      if (id !== CH.id) return;
      if (!(r.ok && r.body && Array.isArray(r.body.cells))) { if (CH.open === n) { CH.sideBad = true; drawCh(); } return; }
      CH.body[k] = r.body.cells.filter((c) => c && typeof c === 'object');
      Object.assign(RB.words, r.body.words || {}); // 那一版內建句子的四語
    }
    drawCh();
  }
  // 並排的一格:名字、這一版怎麼了、要做的事、規章、設定、接下去;都是字,沒有能按的
  function chSideCell(n, c, i, tags, parts) {
    const li = el('li', 'dfchcell' + (tags.length ? ' diff' : ''));
    const head = el('div', 'dfchhead');
    head.appendChild(el('span', 'dfgold', String(i + 1)));
    head.appendChild(el('span', 'dfnm', chCell(String(c.kind || ''))));
    for (const t of tags) head.appendChild(el('span', 'dfmove', t));
    li.appendChild(head);
    const row = (name, text) => { const p = el('div', 'dfchln'); p.appendChild(el('span', 'dfat', name)); p.appendChild(el('span', 'dfnm', text)); li.appendChild(p); };
    const words = (l) => (l && typeof l.text === 'string' ? l.text : chWord(l && l.key) || W.ch_line_unread);
    for (const l of Array.isArray(c.todo) ? c.todo : []) row(W.rb_todo, words(l));
    for (const r of Array.isArray(c.rules) ? c.rules : []) row(W.rb_rules, words(r) + ' · ' + (r && r.scope === 'every' ? W.rb_every : W.rb_this));
    const set = some(c.settings) ? c.settings : {};
    for (const k of Object.keys(set)) {
      if (!chOwn(S_WORD, k)) row(W.gr_set, W.ch_set_other);
      else row(W[S_WORD[k]], set[k] === true ? W.gr_yes : set[k] === false ? W.ch_default : Array.isArray(set[k]) ? set[k].map(sWord).join('、') : String(set[k]));
    }
    if (parts.includes('settings') && !Object.keys(set).length) row(W.gr_set, W.ch_default);
    const ex = some(c.exits) ? c.exits : {};
    if (typeof ex.ok === 'string') row(W.gr_next, fill(W.ch_ok_to, { name: chName(n, ex.ok) }));
    if (ex.fail || parts.includes('exits')) {
      const f = failSig(ex.fail);
      row(W.gr_fail, !ex.fail ? W.ch_default : /^goto:/.test(f) ? fill(W.gr_f_goto, { name: chName(n, f.slice(5)) }) : W[{ 'retry:1': 'gr_f_retry1', 'retry:2': 'gr_f_retry2', stop: 'gr_f_stop' }[f] || 'gr_f_notify']);
    }
    return li;
  }
  function chSide(v) {
    const box = el('div', 'dfchside');
    const n = v.version, was = CH.body[n - 1], now = CH.body[n];
    if (CH.sideBad) { box.appendChild(el('p', 'dfwarn', W.ch_side_bad)); return box; }
    if (!was || !now) { box.appendChild(el('p', 'dfempty', W.loading)); return box; }
    box.appendChild(el('p', 'dfat', W.ch_side_note));
    const two = el('div', 'dfchtwo');
    for (const [k, cells] of [[n - 1, was], [n, now]]) {
      const col = el('div', 'dfchcol');
      col.appendChild(el('h3', '', fill(W.rb_version, { n: k })));
      const ol = el('ol', 'dfcells');
      cells.forEach((c, i) => {
        const tags = [], parts = [];
        for (const x of v.changes) {
          if (!x || x.cell !== c.key) continue;
          if (x.change === 'added') tags.push(W.ch_t_added);
          else if (x.change === 'removed') tags.push(W.ch_t_removed);
          else if (x.change === 'moved') tags.push(W.ch_t_moved);
          else if (x.change === 'changed') { tags.push(fill(W.ch_t_changed, { parts: chParts(x) })); if (Array.isArray(x.parts)) parts.push(...x.parts); }
          else tags.push(W.ch_other);
        }
        ol.appendChild(chSideCell(k, c, i, tags, parts));
      });
      col.appendChild(ol);
      two.appendChild(col);
    }
    box.appendChild(two);
    return box;
  }
  function chRow(v) {
    const li = el('li', 'dfrow dfchrow');
    li.appendChild(el('span', 'dfst', fill(W.rb_version, { n: v.version })));
    const what = el('div', 'dfchwhat');
    const first = v.version === 1 && v.changes.every((c) => c && c.change === 'added');
    const says = first ? [fill(W.ch_first, { n: v.changes.length })] : v.changes.length ? v.changes.map((c) => chLine(v.version, c)) : [W.ch_same];
    for (const t of says) what.appendChild(el('span', 'dfnm', t));
    li.appendChild(what);
    li.appendChild(el('span', 'dfat', [chBy(v.by), fmtAt(v.at)].filter(Boolean).join(' · ')));
    if (v.version > 1) {
      const on = CH.open === v.version;
      const b = btn(on ? W.ch_side_close : W.ch_side, () => chOpen(v.version));
      b.setAttribute('aria-expanded', on ? 'true' : 'false');
      li.appendChild(b);
      if (on) li.appendChild(chSide(v));
    }
    return li;
  }
  function drawCh() {
    const sig = JSON.stringify([CH.id, CH.list, CH.bad, CH.shown, CH.open, Object.keys(CH.body), CH.sideBad, rbBase(), Object.keys(RB.words).length]);
    if (sig === CH.drawn) return; // 一樣不動
    CH.drawn = sig;
    const note = $('dfChNote'), rows = $('dfChRows'), more = $('dfChMore');
    note.textContent = CH.bad || W.loading; note.hidden = !!CH.list;
    rows.textContent = '';
    const list = (CH.list || []).slice().reverse();
    for (const v of list.slice(0, CH.shown)) rows.appendChild(chRow(v));
    const left = (list.length ? list[0].version : 0) - CH.shown; // 一版一列,第 1 版是最舊的;還沒讀到的也算
    more.hidden = left <= 0;
    if (left > 0) more.textContent = fill(W.ch_more, { n: Math.min(left, CH_STEP) });
  }
  async function chMore() {
    const first = CH.list && CH.list.length ? CH.list[0].version : 1, id = CH.id;
    if (first > 1 && CH.shown + CH_STEP > CH.list.length) { // 手上的不夠一次畫的:再讀更舊的一頁
      const r = await call('GET', '/api/v1/dev-flow/rulebooks/' + encodeURIComponent(id) + '/changes?before=' + first);
      if (id !== CH.id || !CH.list || CH.list[0].version !== first) return; // 換看別的,或已經接上了
      const got = r.ok ? chRead(r.body) : null;
      if (!got || got[got.length - 1].version !== first - 1) return rbSay(W.ch_bad);
      CH.list = got.concat(CH.list); CH.kinds = chKinds();
    }
    CH.shown += CH_STEP; drawCh();
  }
  // ── 改過的紀錄完 ──
  // ── 流程規章完 ──

  // ── 左邊的樹與全部專案(FLOW 3.3.1、3.3.5、3.3.6;做法-9ad07 r3 §1、§2、§6、§7)──
  // 1. 左邊的樹讀 GET /api/v1/dev-flow/projects/{id}/tree:每一列的狀態、點、進度、寫的 AI 都是 AIB 算好的,頁面只畫。
  //    分頁 執行中 / 完成 / 取消,括號裡的數 = 那一頁的列數;先不做的(連同底下)只在「取消」。
  // 2. 展開、收起記在 localStorage(只記項目 id 與收起來沒有,不記名字)。收起來是 40px 寬的小樹:上面一圈是專案完成度,
  //    一列一點(綠做完、藍進行中、金等待、空心還沒開始);滑過或 Tab 到一點,出小框寫名字與進度,Esc 收;點一下開卡片。
  //    窄螢幕(<720px)小樹橫在上面(css)。
  // 3. 點一列 = 送卡片請求 GET /api/v1/dev-flow/items/{id}/card、開一個空殼(卡片內容是 3.3.2,還沒做;請求不在也只畫殼)。
  // 4. 全部專案讀 GET /api/v1/dev-flow/board:分頁 等你 / 進行中 / 完成 / 取消,等你的排最前面,寫等驗收、等同意各幾件;
  //    每個專案一條站點小點、完成幾件、正在做的 AI、最後更新。讀不到就留著原來的清單。
  // 5. 小項目下「加一個任務」(3.3.5):送 dev_flow_task_propose;寫這一項的 AI 估好時間(分鐘與原因,AI 的字只走 textContent)
  //    才能按「同意」,走本人確認的窗(R24,202 帶單,等 owner.answer 事件再帶單用同一把鑰匙重送);同意了 AIB 才排進樹裡。
  // 只在打開、事件、回到前景時讀(R13、R15);藏起來不讀不畫;一樣不重畫(SIDE.draws、BOARD.draws 數畫了幾次)。
  const SIDE_KEY = 'aib.devflow.tree'; // localStorage:{fold: 收起來沒有, open: [展開的項目 id]};不記名字
  const SIDE = { got: null, bad: false, tab: 'running', open: {}, fold: false, pop: '', drawn: null, draws: 0, busy: false, again: false, t: 0 };
  const SIDE_TABS = [['running', 'tr_running'], ['done', 'tr_done'], ['cancelled', 'tr_cancelled']];
  const DOT_WORD = { done: 'dot_done', working: 'dot_working', waiting: 'dot_waiting', idle: 'dot_idle' };
  const BRAND_NAME = { claude: 'Claude', codex: 'Codex', agy: 'Antigravity', grok: 'Grok', copilot: 'Copilot' }; // 同 ws.js 的品牌顯示名
  const CARD = { id: '', from: null }; // from:打開它的那一顆,關了焦點還回去
  // 18992 r1 L1:提出、估好各有事件(aib-core flowrec::event,只帶 id);這個專案的來了就重讀樹,AI 估好「同意」就亮
  const EV_PROPOSAL = ['dev_flow.proposal.put', 'dev_flow.proposal.estimated', 'dev_flow.cell.reported', 'dev_flow.cell.not_run', 'dev_flow.receipt.changed']; // 後三種(2.4.6):自己的格子有結果了,任務不一定有動
  const sideEvent = (blk) => !!openId && /^data:/m.test(blk) && EV_PROPOSAL.some((t) => blk.includes('"project_id":"' + openId + '"') && blk.includes('"type":"' + t + '"'));
  const ADD = { at: '', key: '', sig: '', busy: false, note: '', keys: {} };
  function sideKeep() {
    try { localStorage.setItem(SIDE_KEY, JSON.stringify({ fold: SIDE.fold, open: Object.keys(SIDE.open).filter((k) => SIDE.open[k]).slice(0, 500) })); } catch (e) { /* 存不了:這一次照樣用 */ }
  }
  function sideRestore() {
    let v = null;
    try { v = JSON.parse(localStorage.getItem(SIDE_KEY) || 'null'); } catch (e) { v = null; }
    if (!v || typeof v !== 'object') return;
    SIDE.fold = v.fold === true;
    for (const id of Array.isArray(v.open) ? v.open : []) if (typeof id === 'string' && /^df(i_\w{1,64}|b_[0-9a-f]{16}-\d{1,3})$/.test(id)) SIDE.open[id] = true; // dfb_:AI 拆出來的
  }
  const sideRows = () => (SIDE.got && Array.isArray(SIDE.got.rows) ? SIDE.got.rows.filter((r) => r && typeof r === 'object' && typeof r.id === 'string') : []);
  // R23:不認得的品牌只寫「未知品牌」,不寫 id
  const aiWord = (ai) => (ai && typeof ai === 'object' ? (own(BRAND_NAME, String(ai.brand)) ? BRAND_NAME[ai.brand] : W.ai_unknown) : '');
  const progWord = (p) => (p && typeof p === 'object' ? fill(W.tr_prog, { done: Number(p.done) || 0, total: Number(p.total) || 0 }) : '');
  function dotOf(r) { return own(DOT_WORD, String(r.dot)) ? String(r.dot) : 'idle'; }
  // 一列在這一頁看得到:狀態是這一頁的,而且它上面同一頁的每一層都展開著
  function sideShown(r, byId) {
    if (r.state !== SIDE.tab) return false;
    for (let p = byId[r.parent || ''], n = 0; p && n < 3; p = byId[p.parent || ''], n++) if (p.state === SIDE.tab && !SIDE.open[p.id]) return false;
    return true;
  }
  async function loadSide() {
    const id = openId;
    if (document.hidden || !id) return; // 藏起來不讀不畫(左邊的樹)
    if (SIDE.busy) { SIDE.again = true; return; }
    SIDE.busy = true;
    try {
      const r = await call('GET', '/api/v1/dev-flow/projects/' + encodeURIComponent(id) + '/tree');
      if (openId !== id) return; // 讀的時候換了專案:這一份不是它的,finally 再讀一次
      if (r.ok && r.body && Array.isArray(r.body.rows)) { SIDE.got = r.body; SIDE.bad = false; } else SIDE.bad = true;
      drawSide();
      if (window.dfCame) window.dfCame.put(SIDE.bad ? null : SIDE.got.rows); // 2.4.6 自己的格子做得怎麼樣:每一處都讀這一份
    } finally {
      SIDE.busy = false;
      if (SIDE.again || openId !== id) { SIDE.again = false; loadSide(); }
    }
  }
  function pokeSide() { clearTimeout(SIDE.t); SIDE.t = setTimeout(loadSide, 250); } // 一串事件只讀一次
  function sideTabs(rows) {
    const bar = $('dfSideTabs');
    bar.textContent = '';
    for (const [tab, word] of SIDE_TABS) {
      const n = rows.filter((r) => r.state === tab).length;
      const b = btn(fill(W[word], { n }), () => { SIDE.tab = tab; drawSide(); }, SIDE.tab === tab ? 'on' : '');
      b.setAttribute('role', 'tab'); b.setAttribute('aria-selected', SIDE.tab === tab ? 'true' : 'false');
      bar.appendChild(b);
    }
  }
  // 2.4.6:自己的格子做得怎麼樣,只放位置,字由 dev-flow-came.js 填(五種結果只在那裡換成字)
  function cameOf(id, box) { const x = el(box ? 'div' : 'span', box ? 'dfcame' : 'dfcamec'); x.setAttribute(box ? 'data-came-box' : 'data-came', id); x.hidden = true; return x; }
  const cameMark = (at) => { if (window.dfCame) window.dfCame.mark(at); };
  function sideRow(r, rows) {
    const li = el('li', 'dfsr lay' + (Number(r.level) || 1));
    li.setAttribute('role', 'treeitem'); li.setAttribute('data-item', r.id); li.setAttribute('aria-level', String(Number(r.level) || 1));
    const has = rows.some((c) => c.parent === r.id && c.state === SIDE.tab);
    if (has) {
      const t = btn('', () => { SIDE.open[r.id] = !SIDE.open[r.id]; sideKeep(); drawSide(); }, 'dftg');
      t.setAttribute('aria-label', SIDE.open[r.id] ? W.tr_close : W.tr_open); t.title = SIDE.open[r.id] ? W.tr_close : W.tr_open;
      t.setAttribute('aria-expanded', SIDE.open[r.id] ? 'true' : 'false');
      li.appendChild(t);
    } else li.appendChild(el('span', 'dftg0', '')); // 底下沒有東西:沒有箭頭,名字照樣對齊
    li.appendChild(el('span', 'dfdot ' + dotOf(r), ''));
    if (layerWord(r)) li.appendChild(el('span', 'dfly ' + r.layer, layerWord(r))); // 總綱、大項、小項、任務(3.3.5 r2)
    li.appendChild(btn(String(r.name || ''), () => openCard(r), 'dfsn'));
    if (r.progress) {
      const pg = el('progress', 'dfpbar');
      pg.max = Math.max(1, Number(r.progress.total) || 0); pg.value = Number(r.progress.done) || 0;
      pg.setAttribute('aria-label', progWord(r.progress));
      li.appendChild(pg);
      li.appendChild(el('span', 'dfat', progWord(r.progress)));
    } else if (r.at) li.appendChild(el('span', 'dfat', HELP.cell(r.at)));
    li.appendChild(cameOf(r.id));
    if (r.ai) li.appendChild(el('span', 'dfai', aiWord(r.ai)));
    if (Array.isArray(r.empty) && r.empty.length) li.appendChild(el('span', 'dfst', fill(W.tr_empty, { names: r.empty.map(String).join('、') })));
    if (r.layer === 'minor' && r.state === 'running') li.appendChild(btn(W.q_add, () => { ADD.at = ADD.at === r.id ? '' : r.id; ADD.note = ''; drawSide(); }));
    if (ADD.at === r.id) li.appendChild(addBox(r));
    return li;
  }
  // 收起來的小樹:一圈(專案完成度),總綱、大項是圈(走到幾 %,中間是第幾個),小項是光點;任務不畫(3.3.5 r2)
  function ring(p) {
    const done = Number(p && p.done) || 0, total = Number(p && p.total) || 0;
    const NS = 'http://www.w3.org/2000/svg', svg = document.createElementNS(NS, 'svg');
    svg.setAttribute('viewBox', '0 0 36 36'); svg.setAttribute('class', 'dfring'); svg.setAttribute('role', 'img');
    svg.setAttribute('aria-label', fill(W.tr_all, { done, total }));
    for (const [cls, part] of [['bg', 100], ['fg', total ? Math.round((100 * done) / total) : 0]]) {
      const c = document.createElementNS(NS, 'circle');
      c.setAttribute('cx', '18'); c.setAttribute('cy', '18'); c.setAttribute('r', '15.9155'); c.setAttribute('pathLength', '100');
      c.setAttribute('class', cls); c.setAttribute('stroke-dasharray', part + ' 100');
      svg.appendChild(c);
    }
    return svg;
  }
  // 自己和上面每一層
  function upOf(id) { const out = [], rows = sideRows(); for (let r = rows.find((x) => x.id === id), n = 0; r && n < 6; r = rows.find((x) => x.id === r.parent), n++) out.push(r.id); return out; }
  // 第幾個:每一層在同一個上層裡排第幾,和卡片上的編號同一個算法(dev_flow_card.rs 的 number_of)
  function numOf(r) {
    const rows = sideRows(), out = [];
    for (let x = r, n = 0; x && n < 6; x = rows.find((y) => y.id === x.parent), n++) { const up = x.parent || ''; out.unshift(rows.filter((y) => (y.parent || '') === up).findIndex((y) => y.id === x.id) + 1); }
    return out.join('.');
  }
  function popShow(r, dot) {
    SIDE.pop = r.id;
    const p = $('dfPop');
    p.textContent = '';
    p.appendChild(el('b', '', String(r.name || '')));
    if (layerWord(r)) p.appendChild(el('span', '', layerWord(r) + ' ' + numOf(r)));
    p.appendChild(el('span', '', W[DOT_WORD[dotOf(r)]] + (r.progress ? ' · ' + progWord(r.progress) : '')));
    p.hidden = false;
    dot.setAttribute('aria-describedby', 'dfPop');
  }
  function popHide() { SIDE.pop = ''; $('dfPop').hidden = true; }
  function miniDraw(rows) {
    const m = $('dfMini');
    m.textContent = '';
    m.appendChild(ring(SIDE.got && SIDE.got.progress));
    const live = new Set(rows.filter((r) => dotOf(r) === 'working').flatMap((r) => upOf(r.id))); // 有人在做的那些,和它們上面每一層
    for (const r of rows) {
      if (r.state === 'cancelled' || r.layer === 'task' || r.layer === 'subtask') continue;
      const big = r.layer === 'outline' || r.layer === 'major', dot = dotOf(r);
      const half = dot === 'idle' && r.progress && Number(r.progress.done) > 0; // 做到一半,現在沒有人在做
      const d = btn('', () => openCard(r), (big ? 'dfmj ' : 'dfdot ') + dot + (half ? ' half' : ''));
      if (big) { d.appendChild(ring(r.progress)); d.appendChild(el('span', 'dfmn', numOf(r).split('.').pop())); }
      d.setAttribute('data-item', r.id); d.setAttribute('data-live', live.has(r.id) ? '1' : '');
      d.setAttribute('aria-label', [String(r.name || ''), layerWord(r) && layerWord(r) + ' ' + numOf(r), W[DOT_WORD[dot]], progWord(r.progress)].filter(Boolean).join(' · '));
      d.addEventListener('mouseenter', () => popShow(r, d));
      d.addEventListener('focus', () => popShow(r, d));
      d.addEventListener('mouseleave', popHide);
      d.addEventListener('blur', popHide);
      m.appendChild(d);
    }
  }
  // 重新拆過以前提的任務:它的小項目已經不在樹裡,排不進去,只說要重新提
  function oldProposal(q) {
    const li = el('li', 'dfsr');
    li.setAttribute('role', 'treeitem');
    li.appendChild(el('span', 'dfsn', String(q.name || '')));
    li.appendChild(el('span', 'dfat', W.q_state_old));
    return li;
  }
  function drawSide() {
    const sig = JSON.stringify([openId, SIDE.got, SIDE.bad, SIDE.tab, SIDE.open, SIDE.fold, ADD.at, ADD.note, ADD.busy, sideRows().map((r) => (r.at ? HELP.cell(r.at) : ''))]);
    if (document.hidden || sig === SIDE.drawn) return; // 藏起來不畫;一樣不動
    SIDE.drawn = sig; SIDE.draws++;
    const rows = sideRows(), byId = {};
    for (const r of rows) byId[r.id] = r;
    $('dfSide').className = 'dfside' + (SIDE.fold ? ' fold' : '');
    const fold = $('dfFold');
    fold.textContent = SIDE.fold ? '»' : W.tr_fold; fold.setAttribute('aria-label', SIDE.fold ? W.tr_unfold : W.tr_fold); fold.setAttribute('aria-expanded', SIDE.fold ? 'false' : 'true');
    $('dfMini').hidden = !SIDE.fold;
    $('dfSideTabs').hidden = SIDE.fold;
    const list = $('dfSideRows');
    list.textContent = ''; list.hidden = SIDE.fold;
    if (!SIDE.fold) popHide();
    sideTabs(rows);
    const shown = rows.filter((r) => sideShown(r, byId));
    for (const r of shown) list.appendChild(sideRow(r, rows));
    if (SIDE.tab === 'running') for (const q of SIDE.got && Array.isArray(SIDE.got.proposals) ? SIDE.got.proposals : []) if (q && q.stale === true) list.appendChild(oldProposal(q));
    const empty = $('dfSideEmpty');
    empty.textContent = SIDE.bad ? W.tr_bad : W.tr_none; empty.hidden = SIDE.fold || (!SIDE.bad && shown.length > 0);
    if (SIDE.fold) miniDraw(rows);
    cameMark(list);
    document.dispatchEvent(new CustomEvent('dfw:side')); // 等你的數字與粒子由外框放(dev-flow-shell.js)
  }
  function sideFold() { SIDE.fold = !SIDE.fold; sideKeep(); drawSide(); }

  // 卡片(3.3.2):這裡開殼、畫名字,內容由 dev-flow-card.js 讀與畫('dfw:card');Esc、點外面、「關閉」收。
  // 格子名(本人自己的格子寫本人取的名字,由 AIB 照那一步的規章版本給)、時間、多久、品牌、狀態、規章名從這裡給,兩支同一個算法(R24);規章的字還沒讀到時用這一頁自己的格子字
  const HELP = {
    cell: (c) => { if (c && c.name) return String(c.name); const k = String((c && (c.kind || c.cell)) || ''); for (const p of ['ui.devflow.cell.', 'ui.graph.cell.']) if (own(RB.words, p + k)) return rbWord(p + k); return cellWord(k); },
    at: (t) => fmtAt(t), short: (t) => fmtShort(t), dur: (ms) => dur(ms), brand: (ai) => aiWord(ai),
    dotClass: (d) => dotOf({ dot: d }), dot: (d) => W[DOT_WORD[dotOf({ dot: d })]],
    came: window.dfCame || null, // 2.4.6:一格的點和字,和樹同一支
    book: (b) => { const n = rbName({ builtin: /^ui\./.test(String(b.name)), name: b.name }); return n && !/^ui\./.test(n) ? n : W.rbl_unknown; },
    open: (r) => openCard(r),
  };
  function openCard(r) {
    CARD.id = r.id; PROG.card = r.id;
    const box = $('dfCard');
    if (BF.ask && bfItem() !== r.id) bfNo(); // 別項的問題不帶進這張卡片(afb95 12020eb69 L3)
    if (ui.skipAsk && ui.skipAsk.item !== r.id) ui.skipAsk = null;
    if (box.hidden) { CARD.from = document.activeElement; askMove(true); }
    $('dfCardName').textContent = String(r.name || '');
    box.hidden = false;
    $('dfCardClose').focus();
    $('dfCdActMsg').hidden = true; drawTree(); drawActs(); loadProg();
    document.dispatchEvent(new CustomEvent('dfw:card', { detail: { id: r.id, project: openId, help: HELP } }));
  }
  function closeCard() {
    const from = CARD.from;
    if (CARD.id) askMove(false);
    if (BF.ask) bfNo(); // 沒按確認就關掉:當作取消
    CARD.id = ''; CARD.from = null; PROG.card = ''; ui.skipAsk = null;
    $('dfCard').hidden = true;
    if (ui.lines || ui.skip) trDraw(); // 樹上也開著同一塊:字跟卡片裡打的一樣
    document.dispatchEvent(new CustomEvent('dfw:card-close'));
    if (from && from.isConnected) from.focus(); // 樹重畫過、那一顆不在了就不動
  }
  function sideKey(ev) {
    if (ev.key !== 'Escape' || ev.isComposing || ev.keyCode === 229) return; // 組字中的 Esc 是給輸入法的
    if (!$('dfCard').hidden) closeCard();
    else if (SIDE.pop) popHide();
  }

  // 3.3.5 加一個任務:提出 → 寫這一項的 AI 估時間 → 本人「同意」(確認的窗)→ AIB 排進樹裡
  const Q_WHY = { not_current: 'e_not_current', not_estimated: 'q_not_est', already_accepted: 'q_already', revision_mismatch: 'e_stale', item_done: 'q_item_done', item_deferred: 'q_deferred', already_skipped: 'q_skipped', not_small_item: 'q_not_small', name: 'e_name', how_to_test: 'e_test', owner_check_unavailable: 'a_nowin', denied: 'a_denied', expired: 'a_denied', content_changed: 'q_changed', idem_conflict: 'e_conflict' };
  const qWords = (r) => W[own(Q_WHY, r.code) ? Q_WHY[r.code] : r.status === 403 ? 'e_page_act' : 'e_other_act'];
  function addSay(t) { ADD.note = t; SIDE.drawn = null; drawSide(); }
  async function addSend(body, keyOf) {
    const sig = JSON.stringify(body);
    if (!ADD.keys[keyOf] || ADD.keys[keyOf].sig !== sig) ADD.keys[keyOf] = { sig, key: newKey() };
    const full = Object.assign({}, body, { idem_key: ADD.keys[keyOf].key });
    let r = await call('POST', '/api/v1/act', full);
    if (r.status === 202 && r.body && typeof r.body.ticket === 'string') {
      addSay(W.a_finger);
      const said = await ownerAnswer(r.body.ticket);
      if (said !== 'approved') { delete ADD.keys[keyOf]; return { ok: false, status: 0, code: said === 'no_stream' ? 'no_stream' : 'denied', body: {} }; }
      r = await call('POST', '/api/v1/act', Object.assign({}, full, { ticket: r.body.ticket }));
    }
    if (r.code !== 'offline') delete ADD.keys[keyOf]; // 連不上:不確定有沒有做,同一件事再按送同一把
    return r;
  }
  async function propose(r, name, how) {
    if (ADD.busy) return;
    if (!name || [...name].length > 200) return addSay(W.e_name);
    if (!how) return addSay(W.e_test);
    ADD.busy = true;
    let a;
    try { a = await addSend({ type: 'dev_flow_task_propose', parent: r.id, name, how_to_test: how }, 'p:' + r.id); } finally { ADD.busy = false; }
    if (a.code === 'offline') return addSay(W.e_net_act);
    if (!a.ok) return addSay(qWords(a));
    addSay(r.ai ? W.q_proposed : W.q_no_ai);
    loadSide();
  }
  async function agree(q) {
    if (ADD.busy) return;
    ADD.busy = true; addSay('');
    let a;
    try { a = await addSend({ type: 'dev_flow_task_accept', proposal: q.id, rev: q.rev }, 'a:' + q.id); } finally { ADD.busy = false; }
    if (a.code === 'offline') return addSay(W.e_net_act);
    if (a.code === 'no_stream') return addSay(W.a_stream);
    if (!a.ok) { addSay(qWords(a)); if (a.code === 'revision_mismatch' || a.code === 'already_accepted') loadSide(); return; }
    addSay(W.q_in);
    loadSide(); loadTree();
  }
  function qState(q) {
    if (q.item) return W.q_state_in;
    const e = q.estimate && typeof q.estimate === 'object' ? q.estimate : null;
    if (q.estimated && e) return fill(W.q_state_est, { m: Number(e.minutes) || 0 });
    return e ? W.q_state_again : W.q_state_wait;
  }
  function addBox(r) {
    const box = el('div', 'dflines dfqbox');
    const name = el('input', 'dfin'); name.type = 'text'; name.placeholder = W.add_name; name.setAttribute('aria-label', W.add_name);
    const how = el('textarea', 'dfin dfta'); how.rows = 2; how.placeholder = W.add_tests; how.setAttribute('aria-label', W.add_tests);
    box.appendChild(name); box.appendChild(how);
    const go = btn(W.q_go, () => propose(r, name.value.trim(), how.value.split('\n').map((v) => v.trim()).filter(Boolean).join('\n')), 'g');
    go.disabled = ADD.busy; box.appendChild(go);
    const mine = (SIDE.got && Array.isArray(SIDE.got.proposals) ? SIDE.got.proposals : []).filter((q) => q && q.parent === r.id);
    for (const q of mine) {
      const line = el('div', 'dfln dfq');
      line.appendChild(el('span', 'dfnm', String(q.name || '')));
      line.appendChild(el('span', 'dfst', qState(q)));
      const e = q.estimate && typeof q.estimate === 'object' ? q.estimate : null;
      if (q.estimated && e && typeof e.why === 'string') line.appendChild(el('span', 'dfat', e.why)); // AI 的字:只走 textContent
      if (q.estimated && !q.item) { const ok = btn(W.q_agree, () => agree(q), 'g'); ok.disabled = ADD.busy; line.appendChild(ok); }
      box.appendChild(line);
    }
    if (!r.ai) box.appendChild(el('span', 'dfat', W.q_no_ai));
    if (ADD.note) box.appendChild(el('span', 'dfat', ADD.note));
    return box;
  }

  // 全部專案(3.3.6):AIB 排好的順序(等你最前),分頁只是篩
  const BOARD = { got: null, tab: 'waiting', drawn: null, draws: 0, busy: false, again: false, t: 0 };
  const BOARD_TABS = [['waiting', 'b_waiting'], ['running', 'b_running'], ['done', 'b_done'], ['cancelled', 'b_cancelled']];
  const BOARD_ST = ['draft', 'dev', 'done']; // 站點小點:AIB 現在有的三站
  const ST_WORD = { draft: 'st_draft', dev: 'st_dev', done: 'st_done' };
  async function loadBoard() {
    if (document.hidden || openId) return;
    if (BOARD.busy) { BOARD.again = true; return; }
    BOARD.busy = true;
    try {
      const r = await call('GET', '/api/v1/dev-flow/board');
      BOARD.got = r.ok && r.body && Array.isArray(r.body.projects) ? r.body.projects.filter((p) => p && typeof p === 'object') : null;
      drawBoard();
    } finally {
      BOARD.busy = false;
      if (BOARD.again) { BOARD.again = false; loadBoard(); }
    }
  }
  function pokeBoard() { clearTimeout(BOARD.t); BOARD.t = setTimeout(loadBoard, 250); }
  const boardEvent = (blk) => !openId && /^data:/m.test(blk) && /"type":"(?:dev_flow\.|seat\.merged_back")/.test(blk); // 等你的每一種都跟著變(afb95):流程的每一種事件、合回
  function boardRow(p) {
    const li = el('li', 'dfrow dfbd');
    li.appendChild(el('span', 'dfnm', String(p.name || '')));
    const st = el('span', 'dfsts');
    const at = BOARD_ST.indexOf(String(p.station_now || ''));
    const been = (s) => s !== 'draft' || (Array.isArray(p.walked) && p.walked.includes(s)); // 沒做過的站不說做完,和打開專案時同一份(walked)
    BOARD_ST.forEach((s, i) => { const d = el('span', 'dfdot ' + (i < at || p.station_now === 'done' ? (been(s) ? 'done' : 'idle') : i === at ? 'working' : 'idle'), ''); d.title = W[ST_WORD[s]]; st.appendChild(d); });
    st.setAttribute('aria-label', at >= 0 ? W[ST_WORD[BOARD_ST[at]]] : '');
    li.appendChild(st);
    const ai = Array.isArray(p.ai) ? p.ai.map(aiWord).filter(Boolean) : [];
    if (typeof p.total === 'number') li.appendChild(el('span', 'dfat', fill(W.tr_prog, { done: Number(p.done) || 0, total: p.total }))); // 沒讀到的不寫 0(R25)
    if (Array.isArray(p.ai)) li.appendChild(el('span', 'dfai', ai.length ? fill(W.b_ai, { list: ai.join(W.a_sep) }) : W.b_no_ai));
    if (p.last_at) li.appendChild(el('span', 'dfat', fill(W.b_last, { at: fmtAt(p.last_at) })));
    const w = p.waiting && typeof p.waiting === 'object' ? p.waiting : {};
    const n = Number(p.waiting_total) || 0;
    if (n) {
      const parts = [];
      if (Number(w.accept)) parts.push(fill(W.b_accept, { n: Number(w.accept) }));
      if (Number(w.agree)) parts.push(fill(W.b_agree, { n: Number(w.agree) }));
      if (Number(w.guard)) parts.push(fill(W.b_guard, { n: Number(w.guard) }));
      const more = n - (Number(w.accept) || 0) - (Number(w.agree) || 0) - (Number(w.guard) || 0);
      if (more > 0) parts.push(fill(W.b_else, { n: more })); // 合回、派人、用量…:打開專案就看得到是哪幾件
      li.appendChild(el('span', 'dfst gold', parts.join(W.a_sep)));
    }
    if (p.unreadable) li.appendChild(el('span', 'dfst', W.b_unread)); // 讀不到不當作 0(R25)
    if (p.station_now && (p.tab === 'running' || p.tab === 'waiting')) {
      const stop = at >= 0 ? W[ST_WORD[BOARD_ST[at]]] : W.c_other;
      li.appendChild(el('span', 'dfat dfstop', fill(W.b_stop, { st: stop }))); // 18992 r1 L2:「還有 N 件沒定」等有真的未定數(4.1 / 2.5)才寫
    }
    li.appendChild(btn(W.open, () => openProject(p)));
    return li;
  }
  function drawBoard() {
    const sig = JSON.stringify([BOARD.got, BOARD.tab]);
    if (document.hidden || openId || sig === BOARD.drawn) return;
    BOARD.drawn = sig; BOARD.draws++;
    const all = BOARD.got;
    $('dfBoardTabs').hidden = !all; $('dfBoardRows').hidden = !all; $('dfRows').hidden = !!all; // 讀不到:留著原來的清單
    if (!all) return;
    const bar = $('dfBoardTabs');
    bar.textContent = '';
    if (!all.some((p) => p.tab === BOARD.tab)) BOARD.tab = (BOARD_TABS.find(([t]) => all.some((p) => p.tab === t)) || ['waiting'])[0];
    for (const [tab, word] of BOARD_TABS) {
      const n = all.filter((p) => p.tab === tab).length;
      const b = btn(fill(W[word], { n }), () => { BOARD.tab = tab; drawBoard(); }, BOARD.tab === tab ? 'on' : '');
      b.setAttribute('role', 'tab'); b.setAttribute('aria-selected', BOARD.tab === tab ? 'true' : 'false');
      bar.appendChild(b);
    }
    const rows = $('dfBoardRows');
    rows.textContent = '';
    for (const p of all.filter((x) => x.tab === BOARD.tab)) rows.appendChild(boardRow(p));
  }
  // ── 左邊的樹完 ──

  // ── 事件串流(同 ws.js pushLoop:fetch 讀,要帶憑證,不用 EventSource)──
  const PUSH = { last: '', fails: 0, up: false, off: false, t: 0 };
  function poke() { clearTimeout(PUSH.t); PUSH.t = setTimeout(load, 250); } // 一串事件只讀一次
  async function pushLoop() {
    if (PUSH.off || !token()) return;
    try {
      const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
      const h = tabH({ Accept: 'text/event-stream', Authorization: 'Bearer ' + token() });
      if (PUSH.last) h['Last-Event-ID'] = PUSH.last;
      const r = await fetch('/api/v1/events/stream', { headers: h, cache: 'no-store', credentials: 'omit' });
      if (r.status === 404 || r.status === 405 || r.status === 501 || r.status === 401 || r.status === 403) { PUSH.off = true; return; } // 沒有這條:只在回到前景時讀
      if (!r.ok || !r.body) throw new Error(String(r.status));
      PUSH.fails = 0;
      if (PUSH.up) { poke(); document.dispatchEvent(new CustomEvent('dfw:again')); } // 斷線又接上:斷著時的事件可能漏了,補讀一次(開著的卡片也是)
      PUSH.up = true;
      const rd = r.body.getReader(), dec = new TextDecoder();
      let buf = '';
      for (;;) {
        const { value, done } = await rd.read();
        if (done) break;
        buf += dec.decode(value, { stream: true }).replace(/\r\n/g, '\n');
        let i;
        while ((i = buf.indexOf('\n\n')) >= 0) {
          const blk = buf.slice(0, i); buf = buf.slice(i + 2);
          for (const ln of blk.split('\n')) if (ln.startsWith('id:')) PUSH.last = ln.slice(3).trim();
          if (/^data:/m.test(blk) && blk.includes('"type":"' + EV_CREATED + '"')) poke();
          if (progEvent(blk)) pokeProg();
          if (resEvent(blk)) pokeRes();
          if (progEvent(blk)) pokeSide(); // 左邊的樹(3.3.1)跟著重讀
          if (boardEvent(blk)) pokeBoard();
          if (sideEvent(blk)) pokeSide();
          if (ui.accept && progEvent(blk)) accLoad(ui.accept); // 驗收開著:這個專案交單、退回了,重讀那一項
          if (openId && EV_RB.some((t) => blk.includes('"type":"' + t + '"'))) loadRb(); // 規章改了、AI 讀的語言換了:重讀(預覽跟著重抓)
          else if (openId && (blk.includes('"type":"' + EV_GRAPH + '"') || blk.includes('"type":"' + EV_OWN + '"'))) loadRb();
          if (openId && blk.includes('"type":"' + EV_MADE + '"')) { loadTree(); pokeSide(); } // AI 拆好了:兩棵樹都重讀,不然還寫著「還沒有小項」
          if (openId && blk.includes('"type":"' + EV_ASSIGNED + '"')) loadTree(); // 換了規章:樹(跟上層 X)、清單都重讀
          ownerSaid(blk);
          document.dispatchEvent(new CustomEvent('dfw:event', { detail: blk })); // 討論只聽這裡轉的,不另接串流
        }
      }
    } catch (e) { /* 斷線:下面重連 */ }
    if (PUSH.off) return;
    setTimeout(pushLoop, Math.min(30000, 1000 * 2 ** Math.min(5, PUSH.fails++)));
  }

  // ── 開頁 ──
  document.documentElement.lang = lang;
  document.title = W.title;
  $('dfTitle').textContent = W.title;
  $('dfBack').textContent = W.back;
  $('dfAllHead').textContent = W.all;
  $('dfEmpty').textContent = W.empty;
  $('dfNewHead').textContent = W.newHead;
  $('dfNameLab').textContent = W.nameLab;
  $('dfGo').textContent = W.go;
  $('dfTreeBack').textContent = W.back_all;
  $('dfTreeEmpty').textContent = W.tree_empty;
  $('dfAddHead').textContent = W.add_top;
  $('dfAddNameLab').textContent = W.add_name;
  $('dfAddTestsLab').textContent = W.add_tests;
  $('dfAddEstLab').textContent = W.add_est;
  $('dfAddGo').textContent = W.add_go;
  $('dfAddTop').textContent = W.add_top;
  $('dfProgHead').textContent = W.prog_head;
  $('dfProgEmpty').textContent = W.prog_empty;
  $('dfLangLab').textContent = W.rb_lang;
  $('dfRestore').textContent = W.rb_restore;
  $('dfUndoRestore').textContent = W.rb_undo_restore;
  $('dfUndoDel').textContent = W.rb_undo_del;
  $('dfLang').addEventListener('change', () => rbSend({ type: 'dev_flow_ai_lang_set', project: openId, ai_lang: $('dfLang').value }));
  $('dfRestore').addEventListener('click', () => bfSend({ type: 'dev_flow_rulebook_edit', rulebook: RB.id, base_version: rbBase(), restore: 'default' }));
  $('dfUndoRestore').addEventListener('click', () => bfSend({ type: 'dev_flow_rulebook_edit', rulebook: RB.id, base_version: rbBase(), restore: 'undo' }));
  $('dfUndoDel').addEventListener('click', rbUndoDelete);
  $('dfChHead').textContent = W.ch_head;
  $('dfChMore').addEventListener('click', chMore);
  $('dfRbNewLab').textContent = W.rbl_name_lab;
  $('dfRbNewGo').textContent = W.rbl_new;
  $('dfRbCopy').textContent = W.rbl_copy;
  $('dfRbRename').textContent = W.rbl_rename;
  $('dfRbDel').textContent = W.rbl_delete;
  $('dfRbNewGo').addEventListener('click', () => rblCreate(''));
  $('dfRbCopy').addEventListener('click', () => rblCreate(RB.id));
  $('dfRbRename').addEventListener('click', rblRename);
  $('dfRbDel').addEventListener('click', () => rblDelete(RB.id));
  $('dfRbMap').addEventListener('click', () => { RB.map = !RB.map; drawRb(); });
  $('dfRbBack').textContent = W.rb_back; $('dfRbBack').addEventListener('click', rbBack);
  $('dfRbWordNote').textContent = W.rb_preview_note;
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && RB.drag >= 0) { RB.drag = -1; rbSay(''); drawRb(); } }); // Esc 取消拖曳
  $('dfResHead').textContent = W.res_head;
  $('dfSideHead').textContent = W.tr_head;
  $('dfCardClose').textContent = W.card_close;
  setNote('', W.loading, '');
  $('dfForm').addEventListener('submit', create);
  $('dfAddForm').addEventListener('submit', addItem);
  $('dfTreeBack').addEventListener('click', closeProject);
  $('dfAddTop').addEventListener('click', () => { ui.under = ''; drawTree(); });
  $('dfFold').addEventListener('click', sideFold);
  document.addEventListener('dfw:words', drawSide); // 格子的字讀到了:樹上的格子名補上(名字沒變就不重畫)
  $('dfCardClose').addEventListener('click', closeCard);
  $('dfCard').addEventListener('click', (ev) => { if (ev.target === $('dfCard')) closeCard(); }); // 點外面收
  document.addEventListener('keydown', sideKey);
  document.addEventListener('compositionstart', (ev) => { IME.el = ev.target; });
  document.addEventListener('compositionend', () => { IME.el = null; if (IME.due) { IME.due = false; setTimeout(drawTree, 0); } });
  sideRestore();
  document.addEventListener('visibilitychange', () => { if (!document.hidden) load(); });
  load();
  pushLoop();
  document.addEventListener('dfw:here', (ev) => { const d = ev.detail || {}; showHere(String(d.item || ''), String(d.what || '')); });
  document.addEventListener('dfw:did', () => { if (openId) loadTree(); }); // 別支程式改了樹(拆解那一站的先不做、加回來、調順序):這裡的樹也重讀
  document.addEventListener('dfw:uncard', closeCard); // 外框把人帶到別站
  document.addEventListener('dfw:go', (ev) => { const p = ev.detail; if (p && p.id && String(p.id) !== openId) openProject(p); }); // 別支程式指定打開哪個專案;只帶 id 也行:名字隨樹讀回來,沒有這個專案照舊回清單
  document.addEventListener('dfw:open-card', (ev) => { const id = ev.detail && ev.detail.id, it = items().find((i) => i.id === id); if (it) openCard(it); }); // 「每個 AI 走到哪」點一列(3.3.7)
  document.addEventListener('dfw:seen', (ev) => { // 外框:進度、卡在資源上那兩段現在看不看得到(都要逐項讀的那一份)
    const was = PROG.shut;
    PROG.shut = !(ev.detail && ev.detail.items === true);
    if (was && !PROG.shut) loadProg();
    RB.wordOpen = !!ev.detail && Array.isArray(ev.detail.rules) && ev.detail.rules.includes('rb_word'); // 收著不讀 AI 會讀到的字
    rbWordRead();
  });
  window.dfUp = upOf; window.dfRulebook = rbView; // 規章頁現在看的:dev-flow-rules.js 用
  // 席的名字:沒改過的內建那一位,照頁面的語言寫(aeb5c ede5d241e L2);人自己取的字一個都不動
  // 選單、名單裡每一位都帶席碼:AIB 只給同名的第二位起加,先開的那一位沒有,就分不出誰是誰(真機 1223)
  const codeOf = (o) => (typeof o.seat_id === 'string' ? o.seat_id.replace(/^(seat_|old_)/, '').slice(0, 5) : '');
  window.dfSeat = (s, brand) => {
    const o = s || {}, p = o.persona || {}, own = String(p.name || o.name || ''), d = String(o.display || '');
    const tail = p.uid && own && d.startsWith(own + ' · ') ? d.slice(own.length + 3).split(' · ') : []; // 品牌 · 權限 · 同名第二位起的短碼(seats.rs display)
    return [p.uid === 'aib000' && own === 'AIB 夥伴' ? W.def_ai : own, brand && own && o.provider ? aiWord({ brand: o.provider }) : '', tail[2] || (brand ? codeOf(o) : '')].filter(Boolean).join(' · ');
  };
  window.dfName = (id) => { const it = items().find((i) => i.id === id); return it ? String(it.name || '') : ''; };
  window.dfHelp = HELP; // 時間、多久、品牌的字:dev-flow-seats.js 用同一份
  window.dfCell = HELP.cell; // 格子的名字:dev-flow-folder.js 也用這一支
  window.dfRun = { ask: runAsk, hold: runHold, seen: runSeen }; // 正在做的先問的那一列:dev-flow-split.js 也用這一支
})();
