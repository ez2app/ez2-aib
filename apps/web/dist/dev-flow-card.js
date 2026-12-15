// AI 開發流程:一個項目的卡片(dev-flow.html 的 #dfCard;FLOW 3.3.2、3.3.3 做法 r3 與補 r4;規定 R2、R15、R16、R19、R22、R23、R24)。
// 規矩:
//   1. 只用 /api/v1。讀:GET /api/v1/dev-flow/items/{id}/card、…/items/{id}/timeline?kind=&before=(crates/aibd/docs/dev-flow-api.md)。
//      寫只有一種:記一筆 POST /api/v1/act {type:'dev_flow_note_add', item, text, idem_key};連不上之後同一段字再按,送同一把鑰匙(不會兩筆)。
//      這裡沒有「換到下一格」的按鈕:換格只憑單子(規格 9A)。打到一半的字依項目留在這一頁,關了再開還在,重畫不動它。
//   2. 不輪詢、不計時(R2、R15、R16):卡片打開('dfw:card')、這個專案的事件('dfw:event')、回到前景時讀;藏起來不讀不畫;一樣不重畫。
//   3. 一次只讀一輪;讀的時候又有事件,讀完再讀一次;事件串流斷了又接上('dfw:again')也補讀一次;換了項目或種類(S.turn 不同),先前還沒回來的那一次停掉,答案一律不畫。
//   4. 沒有資料的段不畫,不留一排「—」(9A)。原話、單子、任務名稱都是別人的字:一律 textContent。
//   5. 誰說的:只有 person 與 page: 開頭的是「你」;AIB 自己記的寫 AIB;認不得的不寫,不猜是你。格子名、時間、多久、AI 的品牌、狀態的字由 dev-flow.js 隨 'dfw:card' 給(R24 同一處算);不認得的品牌寫「未知品牌」,不寫 id(R23)。
//   6. 最下面「每個 AI 用了多少」(3.3.4):表就是曲線的文字版;曲線是每個 AI 的累計(寫出 + 新讀),重讀大一到兩個級距,只在表裡。
//      數字全由 AIB 給,這裡只相加;沒有數字就寫沒有,不寫 0。這張卡片第一次看到圖時畫一次(1.1 秒),之後重讀只換數字。
//      名字四處(表、線尾、圖例、讀出來的那一行)同一支 nameOf。
//   7. 字四語(R22),四語同 docs/i18n/GLOSSARY-aib2.json 的 ui.devflow.card.*。
'use strict';
(() => {
  const KEY = 'aib.page_credential'; // 同 dev-flow.js:配對交換頁存在這個分頁的 sessionStorage
  const EV = '"type":"dev_flow.';
  const KINDS = ['words', 'agree', 'ticket', 'review', 'council']; // dev_flow_timeline.rs KINDS
  const LV = { outline: 'lv_outline', major: 'lv_major', minor: 'lv_minor', task: 'lv_task', subtask: 'lv_subtask' }; // 照 AIB 給的 layer,沒有就不寫
  const WHAT = ['said', 'note', 'not_ok', 'ok', 'claim', 'done', 'opened', 'too_few', 'summarizer_failed', 'you_ok', 'you_back'];
  const W_ALL = {
    'zh-TW': { lv_outline: "總綱", lv_major: "大項", lv_minor: "小項", lv_task: "任務", lv_subtask: "子任務", number: "編號 {n}", cell_of: "在「{cell}」,第 {n} 格,共 {of} 格", up: "上面", below: "底下的項目", st_cancelled: "先不做", skip_why: "先不做的原因:{why}", why_all: "任務都先不做", ask: "真人需求", ask_up: "這一項沒有自己的原話,這是上一層的。", you: "你", ai_says: "AI 建議", an_ai: "一個 AI", aib: "AIB", agreed: "{at} 你同意了這份草稿", part: "這一項負責的部分:{text}", stations: "走到哪一格", passed_by: "這次不用", times: "進來 {n} 次", sent_back: "退回 {n} 次", worked: "做了 {t}", waited: "等了 {t}", stopped: "中斷 {t}", since_work: "{at} 開始做,還在做", since_wait: "{at} 開始等,還在等", since_wait_resource: "{at} 開始等電腦有空間,還在等", since_interrupted: "{at} 中斷,還沒接著做", places: "底下的任務在哪一格", tasks: "{n} 個任務", done_of: "做完 {done} 個,共 {total} 個", not_begun: "還沒開始 {n} 個", basics: "基本資料", b_write: "負責", b_review: "審查", b_rulebook: "流程規章", b_est: "預計", est_missing: "還有 {n} 個任務沒有估", b_spent: "實際", b_back: "退回", n_times: "{n} 次", b_last: "最後更新", b_needs: "要先等", need_done: "做完了", need_open: "還沒做完", b_tests: "怎麼試", line: "時間線", k_all: "全部 {n}", k_words: "你的話 {n}", k_agree: "同意 {n}", k_ticket: "單子 {n}", k_review: "審查 {n}", k_council: "遇事不決 {n}", line_none: "這一種還沒有紀錄。", more: "看更早的", w_said: "討論裡說", w_note: "記一筆", w_not_ok: "驗收說不對", w_draft_ok: "同意草稿第 {n} 版", w_ok: "驗收說對", w_claim: "交了領取單", w_done: "交了完成單", w_not_python: "交了完成單，AIB 沒有收：多了 {n} 個 Python 檔，做的 AI 要改掉再交", w_not_read: "交了完成單，AIB 沒有收：讀不到它帶進來的檔", w_not_runs: "交了完成單，AIB 沒有收：讀不到它跑過的測試。叫它重跑沒有用，請把 AIB 關掉再開一次", w_not_taken: "交了完成單，AIB 沒有收", w_review_pass: "審查:通過", w_review_fail: "審查:退回", w_review_none: "審查:還沒有結論", w_opened: "開始問幾個 AI", w_go: "結論:可以開工", w_revise: "結論:改了再開工", w_stop: "結論:不要開工", w_concluded: "有了結論", w_too_few: "回答不夠,沒有結論", w_summarizer_failed: "整理沒有完成,沒有結論", w_you_ok: "照結論走", w_you_back: "退回重問", w_other: "其他紀錄", on_item: "在「{name}」", on_below: "在底下的項目", lines_bad: "不對的是第 {list} 條", notes: "你記的一筆", note_sent: "{at} 交給 {who},還沒回應", note_acked: "{at} {who} 回應:{how}", note_waits: "還沒送到", note_woken: "叫了 {n} 次,還沒送到", reading: "讀取中…", e_read: "讀不到這張卡片,連上後會再讀。", e_gone: "這一項已經不在現在的拆解裡。", e_line: "時間線讀不到,連上後會再讀。", n_lab: "記一筆", n_ph: "寫給做這一項的 AI,它下一步就會看到", n_go: "記下", n_going: "記下中…", n_ok: "記好了。", n_hidden: "有看不見的字(多半是貼上帶來的),那一段請自己打。", n_closed: "這一項做完了或先不做,不能再記。", n_net: "沒有得到確定的回答,不知道記下了沒有。再按一次不會變成兩筆。", n_page: "這一頁不能記,請從工作區重新打開。", n_bad: "沒有記下,請再試一次。", u_head: "每個 AI 用了多少", u_out: "寫出", u_fresh: "新讀", u_reread: "重讀", u_worked: "做了多久", u_when: "從什麼時候到什麼時候", u_unit: "單位是 token。一輪 = 叫它一次,到它停下來。", u_write: "{name}(寫)", u_review: "{name}(審)", u_none: "沒有數字", u_some_none: "其中 {n} 輪沒有數字", u_no_helpers: "其中 {n} 輪不含它叫的小幫手", u_running: "{at} 到現在,還在做", u_chart: "累計:寫出 + 新讀", u_keys: "移到線上,或按左右鍵,看每一輪。", u_cut: "前面 {n} 輪沒有畫出來,它們的量已經算在線的起點", u_tip: "{name} · {at} · 這一輪 {one} · 累計 {all}", u_tip_none: "{name} · {at} · 這一輪沒有數字", u_split: "這一輪同時做好幾項,平均分", u_stopped: "程式中途停了,沒有記到用量", who_tests: "誰來測、這次不跑", none_yet: "還沒有結果" },
    'en': { lv_outline: "Outline", lv_major: "Major item", lv_minor: "Small item", lv_task: "Task", lv_subtask: "Subtask", number: "No. {n}", cell_of: "At “{cell}”, cell {n} of {of}", up: "Above", below: "Items below", st_cancelled: "Not now", skip_why: "Why not now: {why}", why_all: "All its tasks are set aside", ask: "What you asked for", ask_up: "This item has no words of its own; these are from the item above.", you: "You", ai_says: "AI suggests", an_ai: "An AI", aib: "AIB", agreed: "You agreed to this draft, {at}", part: "This item’s part: {text}", stations: "Where it is", passed_by: "Not needed this time", times: "Entered ×{n}", sent_back: "Sent back ×{n}", worked: "Worked {t}", waited: "Waited {t}", stopped: "Interrupted {t}", since_work: "Working since {at}", since_wait: "Waiting since {at}", since_wait_resource: "Waiting for room on the computer since {at}", since_interrupted: "Interrupted since {at}, not taken up again", places: "Where the tasks below are", tasks: "Tasks: {n}", done_of: "{done} of {total} done", not_begun: "{n} not started", basics: "Basics", b_write: "Does it", b_review: "Reviews it", b_rulebook: "Rules", b_est: "Estimate", est_missing: "{n} tasks not estimated", b_spent: "Actual", b_back: "Sent back", n_times: "×{n}", b_last: "Last change", b_needs: "Waits for", need_done: "done", need_open: "not done yet", b_tests: "How to test", line: "Timeline", k_all: "All {n}", k_words: "Your words {n}", k_agree: "Agreed {n}", k_ticket: "Tickets {n}", k_review: "Reviews {n}", k_council: "Council {n}", line_none: "Nothing of this kind yet.", more: "Show earlier", w_said: "Said in the discussion", w_note: "Left a note", w_not_ok: "Said it is not right", w_draft_ok: "Agreed to draft {n}", w_ok: "Said it is right", w_claim: "Handed in the claim", w_done: "Handed in the done report", w_not_python: "Handed in, and AIB did not take it: it brings {n} Python file(s); the AI doing it changes them and hands in again", w_not_read: "Handed in, and AIB did not take it: the files it brings could not be read", w_not_runs: "Handed in, and AIB did not take it: the tests it ran could not be read. Running them again does not help; close AIB and open it again", w_not_taken: "Handed in, and AIB did not take it", w_review_pass: "Review: passed", w_review_fail: "Review: sent back", w_review_none: "Review: no result yet", w_opened: "Asked several AIs", w_go: "Conclusion: go", w_revise: "Conclusion: revise first", w_stop: "Conclusion: do not start", w_concluded: "Concluded", w_too_few: "Too few answers, no conclusion", w_summarizer_failed: "Not summed up, no conclusion", w_you_ok: "Going by the conclusion", w_you_back: "To be asked again", w_other: "Another record", on_item: "On “{name}”", on_below: "On an item below", lines_bad: "Not right: {list}", notes: "Your notes", note_sent: "Given to {who} {at}, no answer yet", note_acked: "{who} answered {at}: {how}", note_waits: "Not delivered yet", note_woken: "Told {n} times, not delivered yet", reading: "Reading…", e_read: "This card could not be read; it is read again once connected.", e_gone: "This item is no longer in the breakdown.", e_line: "The timeline could not be read; it is read again once connected.", n_lab: "Leave a note", n_ph: "For the AI that works on this; it sees it at its next step", n_go: "Save", n_going: "Saving…", n_ok: "Saved.", n_hidden: "It has characters nobody can see (usually from a paste); type that part by hand.", n_closed: "This item is done or put aside; no note can be left.", n_net: "No sure answer came back, so it may or may not be saved. Pressing again will not save it twice.", n_page: "No note can be left from this page; open it again from the workspace.", n_bad: "Not saved. Please try again.", u_head: "What each AI used", u_out: "Written", u_fresh: "Newly read", u_reread: "Read again", u_worked: "Time worked", u_when: "From when to when", u_unit: "Counted in tokens. One turn = from when it is told something until it stops.", u_write: "{name} (writes)", u_review: "{name} (reviews)", u_none: "No number", u_some_none: "{n} turn(s) have no number", u_no_helpers: "{n} turn(s) leave out the helpers it started", u_running: "{at} until now, still working", u_chart: "Running total: written + newly read", u_keys: "Point at a line, or press the left and right keys, to see each turn.", u_cut: "The first {n} turn(s) are not drawn; what they used is in where each line starts", u_tip: "{name} · {at} · this turn {one} · total {all}", u_tip_none: "{name} · {at} · no number for this turn", u_split: "This turn worked on several items; split evenly", u_stopped: "The program stopped midway; its use was not recorded", who_tests: "Who tests it, or do not run it", none_yet: "No result yet" },
    'ja': { lv_outline: "総綱", lv_major: "大項目", lv_minor: "小項目", lv_task: "タスク", lv_subtask: "サブタスク", number: "番号 {n}", cell_of: "「{cell}」、{of} マス中 {n} マス目", up: "上の項目", below: "下の項目", st_cancelled: "後回し", skip_why: "後回しの理由:{why}", why_all: "タスクがすべて後回し", ask: "あなたの要望", ask_up: "この項目自体の言葉はありません。上の項目のものです。", you: "あなた", ai_says: "AI の提案", an_ai: "ある AI", aib: "AIB", agreed: "{at} にこの下書きを承認しました", part: "この項目の担当部分:{text}", stations: "いまどのマスか", passed_by: "今回は不要", times: "{n} 回入った", sent_back: "差し戻し {n} 回", worked: "作業 {t}", waited: "待ち {t}", stopped: "中断 {t}", since_work: "{at} から作業中", since_wait: "{at} から待機中", since_wait_resource: "{at} からコンピューターの空き待ち", since_interrupted: "{at} に中断、まだ再開していません", places: "下のタスクがいるマス", tasks: "{n} 件のタスク", done_of: "{total} 件中 {done} 件完了", not_begun: "未着手 {n} 件", basics: "基本情報", b_write: "担当", b_review: "レビュー", b_rulebook: "規則", b_est: "見積もり", est_missing: "見積もりなし {n} 件", b_spent: "実際", b_back: "差し戻し", n_times: "{n} 回", b_last: "最終更新", b_needs: "先に必要", need_done: "完了", need_open: "未完了", b_tests: "試し方", line: "タイムライン", k_all: "すべて {n}", k_words: "あなたの言葉 {n}", k_agree: "承認 {n}", k_ticket: "票 {n}", k_review: "レビュー {n}", k_council: "相談 {n}", line_none: "この種類の記録はまだありません。", more: "前の記録を見る", w_said: "話し合いでの発言", w_note: "メモを残した", w_not_ok: "確認で「違う」と回答", w_draft_ok: "下書き第 {n} 版を承認", w_ok: "確認で「正しい」と回答", w_claim: "受け取り票を提出", w_done: "完了票を提出", w_not_python: "完了票を出しましたが AIB は受け取りませんでした：Python ファイルが {n} 個増えています。担当の AI が直して出し直します", w_not_read: "完了票を出しましたが AIB は受け取りませんでした：持ち込むファイルを読めません", w_not_runs: "完了票を出しましたが AIB は受け取りませんでした：実行したテストを読めません。再実行しても直りません。AIB を開き直してください", w_not_taken: "完了票を出しましたが AIB は受け取りませんでした", w_review_pass: "レビュー:合格", w_review_fail: "レビュー:差し戻し", w_review_none: "レビュー:結論はまだ", w_opened: "いくつかの AI に相談を開始", w_go: "結論:着手してよい", w_revise: "結論:直してから着手", w_stop: "結論:着手しない", w_concluded: "結論が出た", w_too_few: "回答不足で結論なし", w_summarizer_failed: "まとめられず結論なし", w_you_ok: "結論どおり進む", w_you_back: "聞き直し", w_other: "その他の記録", on_item: "「{name}」で", on_below: "下の項目で", lines_bad: "違うのは {list} 番", notes: "あなたのメモ", note_sent: "{at} に {who} へ渡した、まだ返事なし", note_acked: "{at} {who} の返事:{how}", note_waits: "まだ届いていません", note_woken: "{n} 回知らせましたが、まだ届いていません", reading: "読み込み中…", e_read: "このカードを読めません。つながったらもう一度読みます。", e_gone: "この項目は今の分解にありません。", e_line: "タイムラインを読めません。つながったらもう一度読みます。", n_lab: "メモを残す", n_ph: "この項目を担当する AI へ。次の作業で読みます", n_go: "残す", n_going: "保存中…", n_ok: "残しました。", n_hidden: "見えない文字が含まれています(貼り付けが原因のことが多いです)。その部分は手で入力してください。", n_closed: "この項目は完了したか後回しのため、メモを残せません。", n_net: "はっきりした返事がなく、残せたか分かりません。もう一度押しても二重にはなりません。", n_page: "このページからは残せません。ワークスペースから開き直してください。", n_bad: "残せませんでした。もう一度お試しください。", u_head: "各 AI の使用量", u_out: "書いた量", u_fresh: "新しく読んだ量", u_reread: "読み直した量", u_worked: "作業時間", u_when: "いつからいつまで", u_unit: "単位はトークンです。1 回 = 指示を受けてから止まるまで。", u_write: "{name}(作成)", u_review: "{name}(レビュー)", u_none: "数字なし", u_some_none: "うち {n} 回は数字なし", u_no_helpers: "うち {n} 回は呼んだ補助 AI を含みません", u_running: "{at} から今も作業中", u_chart: "累計:書いた量 + 新しく読んだ量", u_keys: "線に合わせるか左右キーで、1 回ごとの量が見られます。", u_cut: "最初の {n} 回は描いていません。その分は線の始点に入っています", u_tip: "{name} · {at} · この回 {one} · 累計 {all}", u_tip_none: "{name} · {at} · この回は数字なし", u_split: "この回は複数の項目を作業したため、均等に分けています", u_stopped: "途中でプログラムが止まり、使用量は記録されていません", who_tests: "だれがテストするか・今回は実行しない", none_yet: "まだ結果がありません" },
    'ko': { lv_outline: "총강", lv_major: "큰 항목", lv_minor: "작은 항목", lv_task: "작업", lv_subtask: "하위 작업", number: "번호 {n}", cell_of: "“{cell}”, {of}칸 중 {n}번째", up: "위 항목", below: "아래 항목", st_cancelled: "나중에", skip_why: "나중에 하는 이유: {why}", why_all: "작업이 모두 나중에", ask: "당신의 요구", ask_up: "이 항목에는 따로 하신 말이 없어 위 항목의 것을 보여 줍니다.", you: "당신", ai_says: "AI 제안", an_ai: "한 AI", aib: "AIB", agreed: "{at}에 이 초안에 동의했습니다", part: "이 항목이 맡은 부분: {text}", stations: "지금 어느 칸인지", passed_by: "이번에는 필요 없음", times: "{n}번 들어옴", sent_back: "반려 {n}번", worked: "작업 {t}", waited: "대기 {t}", stopped: "중단 {t}", since_work: "{at}부터 작업 중", since_wait: "{at}부터 대기 중", since_wait_resource: "{at}부터 컴퓨터의 빈자리를 기다리는 중", since_interrupted: "{at}에 중단됨, 아직 이어서 하지 않음", places: "아래 작업이 있는 칸", tasks: "작업 {n}개", done_of: "{total}개 중 {done}개 완료", not_begun: "시작 전 {n}개", basics: "기본 정보", b_write: "담당", b_review: "검토", b_rulebook: "규칙", b_est: "예상", est_missing: "예상 없는 작업 {n}개", b_spent: "실제", b_back: "반려", n_times: "{n}번", b_last: "마지막 변경", b_needs: "먼저 필요", need_done: "완료", need_open: "아직 안 끝남", b_tests: "시험 방법", line: "타임라인", k_all: "전체 {n}", k_words: "당신의 말 {n}", k_agree: "동의 {n}", k_ticket: "표 {n}", k_review: "검토 {n}", k_council: "자문 {n}", line_none: "이 종류의 기록은 아직 없습니다.", more: "이전 기록 보기", w_said: "논의에서 한 말", w_note: "메모를 남김", w_not_ok: "확인에서 아니라고 함", w_draft_ok: "초안 {n}판에 동의", w_ok: "확인에서 맞다고 함", w_claim: "수령표를 냄", w_done: "완료표를 냄", w_not_python: "완료표를 냈지만 AIB가 받지 않음: Python 파일이 {n}개 늘었음. 맡은 AI가 고쳐서 다시 냄", w_not_read: "완료표를 냈지만 AIB가 받지 않음: 들어올 파일을 읽지 못함", w_not_runs: "완료표를 냈지만 AIB가 받지 않음: 실행한 테스트를 읽지 못함. 다시 실행해도 소용없으니 AIB를 껐다 다시 켜세요", w_not_taken: "완료표를 냈지만 AIB가 받지 않음", w_review_pass: "검토: 통과", w_review_fail: "검토: 반려", w_review_none: "검토: 아직 결론 없음", w_opened: "여러 AI에게 묻기 시작", w_go: "결론: 시작해도 됨", w_revise: "결론: 고친 뒤 시작", w_stop: "결론: 시작하지 않음", w_concluded: "결론이 나옴", w_too_few: "답이 모자라 결론 없음", w_summarizer_failed: "정리하지 못해 결론 없음", w_you_ok: "결론대로 진행", w_you_back: "다시 묻기", w_other: "기타 기록", on_item: "“{name}”에서", on_below: "아래 항목에서", lines_bad: "틀린 항목: {list}", notes: "당신의 메모", note_sent: "{at}에 {who}에게 전달, 아직 답 없음", note_acked: "{at} {who}의 답: {how}", note_waits: "아직 전달되지 않음", note_woken: "{n}번 알렸지만 아직 전달되지 않음", reading: "읽는 중…", e_read: "이 카드를 읽을 수 없습니다. 연결되면 다시 읽습니다.", e_gone: "이 항목은 지금 분해에 없습니다.", e_line: "타임라인을 읽을 수 없습니다. 연결되면 다시 읽습니다.", n_lab: "메모 남기기", n_ph: "이 항목을 맡은 AI에게. 다음 단계에서 봅니다", n_go: "남기기", n_going: "저장 중…", n_ok: "남겼습니다.", n_hidden: "보이지 않는 글자가 있습니다(대개 붙여넣기 때문). 그 부분은 직접 입력하세요.", n_closed: "이 항목은 끝났거나 나중에 하기로 했으므로 메모를 남길 수 없습니다.", n_net: "확실한 답을 받지 못해 저장되었는지 알 수 없습니다. 다시 눌러도 두 번 저장되지 않습니다.", n_page: "이 페이지에서는 남길 수 없습니다. 워크스페이스에서 다시 여세요.", n_bad: "저장하지 못했습니다. 다시 시도하세요.", u_head: "AI별 사용량", u_out: "쓴 양", u_fresh: "새로 읽은 양", u_reread: "다시 읽은 양", u_worked: "작업 시간", u_when: "언제부터 언제까지", u_unit: "단위는 토큰입니다. 한 차례 = 지시를 받고 멈출 때까지.", u_write: "{name}(작성)", u_review: "{name}(검토)", u_none: "숫자 없음", u_some_none: "그중 {n}차례는 숫자 없음", u_no_helpers: "그중 {n}차례는 부른 도우미 AI가 빠져 있음", u_running: "{at}부터 지금도 작업 중", u_chart: "누적: 쓴 양 + 새로 읽은 양", u_keys: "선에 올리거나 좌우 키를 누르면 차례별로 볼 수 있습니다.", u_cut: "앞의 {n}차례는 그리지 않았으며, 그 양은 선의 시작점에 들어 있습니다", u_tip: "{name} · {at} · 이번 차례 {one} · 누적 {all}", u_tip_none: "{name} · {at} · 이번 차례는 숫자 없음", u_split: "이번 차례는 여러 항목을 함께 작업해 똑같이 나눴습니다", u_stopped: "중간에 프로그램이 멈춰 사용량이 기록되지 않았습니다", who_tests: "누가 테스트할지, 이번에는 실행 안 함", none_yet: "아직 결과 없음" },
  };
  const lang = (() => { try { const v = localStorage.getItem('aib.ws.lang'); if (/^(zh-TW|en|ja|ko)$/.test(v)) return v; } catch (e) { /* 讀不到就看瀏覽器 */ } const l = String((navigator.languages && navigator.languages[0]) || navigator.language || ''); return /^ja/i.test(l) ? 'ja' : /^ko/i.test(l) ? 'ko' : /^zh/i.test(l) ? 'zh-TW' : 'en'; })();
  const W = W_ALL[lang];
  const $ = (id) => document.getElementById(id);
  const fill = (t, o) => String(t).replace(/\{(\w+)\}/g, (m, k) => (k in o ? String(o[k]) : m));
  const arr = (v) => (Array.isArray(v) ? v.filter((x) => x && typeof x === 'object') : []);
  const obj = (v) => (v && typeof v === 'object' && !Array.isArray(v) ? v : {});
  const has = (o, k) => Object.prototype.hasOwnProperty.call(o, k);
  function el(tag, cls, text) { const e = document.createElement(tag); if (cls) e.className = cls; if (text !== undefined) e.textContent = text; return e; }
  function token() { try { return sessionStorage.getItem(KEY) || ''; } catch (e) { return ''; } }
  const newKey = () => {
    if (crypto.randomUUID) return crypto.randomUUID();
    const b = new Uint8Array(16); crypto.getRandomValues(b);
    return Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('');
  };
  async function call(method, path, body, signal) {
    const t = token();
    if (!t) return { ok: false, status: 401, body: {} };
    const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
    const init = { method, headers: tabH({ Accept: 'application/json', Authorization: 'Bearer ' + t }), cache: 'no-store', credentials: 'omit' };
    if (signal) init.signal = signal;
    if (body !== undefined) { init.headers['Content-Type'] = 'application/json'; init.body = JSON.stringify(body); }
    let r;
    try { r = await fetch(path, init); } catch (e) { return { ok: false, status: 0, body: {} }; }
    let j = null;
    try { j = await r.json(); } catch (e) { j = null; }
    return { ok: r.ok, status: r.status, body: obj(j) };
  }

  const get = (path) => call('GET', path, undefined, S.stop.signal);

  // H = dev-flow.js 給的小幫手 { cell, at, short, dur, brand, dot, book, open };S.turn:換項目、換種類就加一
  let H = null;
  const S = { id: '', project: '', turn: 0, stop: new AbortController(), card: null, kind: '', lines: [], counts: null, next: '', busy: false, again: false, reading: false, paging: false, drawn: '', err: '', lineErr: '' };
  function turned() { S.turn++; S.stop.abort(); S.stop = new AbortController(); } // 前一項還在讀的停掉,新的不必等它
  const KEYS = {}; // 畫出來的按鈕,依它做什麼記:重畫後焦點回到同一顆
  function btn(key, text, fn, cls) {
    const b = el('button', 'k' + (cls ? ' ' + cls : ''), text);
    b.type = 'button'; b.setAttribute('data-k', key); b.addEventListener('click', fn); KEYS[key] = b;
    return b;
  }
  const lineUrl = (before) => {
    const q = [];
    if (S.kind) q.push('kind=' + encodeURIComponent(S.kind));
    if (before) q.push('before=' + encodeURIComponent(before));
    return '/api/v1/dev-flow/items/' + encodeURIComponent(S.id) + '/timeline' + (q.length ? '?' + q.join('&') : '');
  };
  // 重讀只拿最新一頁;先前往下翻過的接在後面,兩頁接不上就從最新一頁重來。
  // 單子、審查、記的一筆只加不改;原話是照現在這一版拆解挑的,草稿換了一版(load)就不接舊的
  function taken(b) {
    const got = arr(b.lines), ids = new Set(got.map((l) => l.id));
    const meet = S.lines.some((l) => ids.has(l.id));
    const old = meet ? S.lines.filter((l) => !ids.has(l.id)) : [];
    if (!old.length) S.next = typeof b.next === 'string' ? b.next : '';
    S.lines = got.concat(old);
    S.counts = obj(b.counts);
  }
  async function load() {
    if (document.hidden || !S.id) return; // 藏起來不讀不畫
    if (S.busy) { S.again = true; return; } // 讀完再讀一次
    S.busy = true;
    const turn = S.turn;
    try {
      const c = await get('/api/v1/dev-flow/items/' + encodeURIComponent(S.id) + '/card');
      if (turn !== S.turn) return; // 換了項目或種類:這個答案晚了
      S.err = c.ok ? '' : c.status === 404 ? W.e_gone : W.e_read;
      if (c.ok) {
        if (S.card && obj(S.card.ask).draft_version !== obj(c.body.ask).draft_version) { S.lines = []; S.next = ''; }
        S.card = c.body;
      }
      else if (c.status === 404) { S.card = null; S.lines = []; S.counts = null; }
      if (S.card) {
        const t = await get(lineUrl(''));
        if (turn !== S.turn) return;
        S.reading = false; S.lineErr = t.ok ? '' : W.e_line;
        if (t.ok) taken(t.body);
      }
      draw();
    } finally {
      S.busy = false;
      if (S.again || (S.id && turn !== S.turn)) { S.again = false; load(); }
    }
  }
  async function more() {
    if (S.paging || !S.next) return;
    S.paging = true;
    const turn = S.turn, from = S.next;
    try {
      const t = await get(lineUrl(from));
      if (turn !== S.turn || from !== S.next) return;
      S.lineErr = t.ok ? '' : W.e_line;
      if (t.ok) {
        const ids = new Set(S.lines.map((l) => l.id));
        S.lines = S.lines.concat(arr(t.body.lines).filter((l) => !ids.has(l.id)));
        S.next = typeof t.body.next === 'string' ? t.body.next : '';
      }
      draw();
    } finally { S.paging = false; }
  }
  function pick(kind) { S.kind = kind; turned(); S.lines = []; S.next = ''; S.reading = true; draw(); load(); } // 還沒讀到不說成沒有

  // ── 記一筆 ──
  const NOTE = { text: {}, pending: {}, sending: false, say: '' }; // 依項目各一份:text 打到一半的字;pending 不確定記下沒有的那一筆與它的鑰匙
  const NOTE_WHY = { text_hidden: 'n_hidden', item_done: 'n_closed', already_skipped: 'n_closed', not_found: 'n_closed' };
  function noteDraw() {
    $('dfCdNote').hidden = !S.card || S.card.state !== 'running';
    $('dfCdGo').disabled = NOTE.sending; $('dfCdGo').textContent = NOTE.sending ? W.n_going : W.n_go;
    $('dfCdSay').textContent = NOTE.say;
  }
  async function noteSend(ev) {
    ev.preventDefault();
    const item = S.id, text = $('dfCdText').value;
    if (NOTE.sending || !item || !text.trim()) return;
    const was = NOTE.pending[item], key = was && was.text === text ? was.key : newKey();
    NOTE.pending[item] = { text, key }; NOTE.sending = true; NOTE.say = ''; noteDraw();
    let r;
    try { r = await call('POST', '/api/v1/act', { type: 'dev_flow_note_add', item, text, idem_key: key }); } finally { NOTE.sending = false; }
    const unsure = r.status === 0 || r.status >= 500;
    if (!unsure) delete NOTE.pending[item]; // 沒有回答、AIB 自己出錯:不確定記下沒有,留著同一把
    const why = r.body.code;
    const said = r.ok ? W.n_ok : unsure ? W.n_net : has(NOTE_WHY, why) ? W[NOTE_WHY[why]] : r.status === 401 || r.status === 403 ? W.n_page : W.n_bad;
    if (r.ok && NOTE.text[item] === text) delete NOTE.text[item];
    if (S.id === item) { // 這時開著別的項目:那一項的字和話不動
      NOTE.say = said;
      if (r.ok && $('dfCdText').value === text) $('dfCdText').value = '';
    }
    noteDraw();
    if (r.ok) load();
  }

  // ── 畫 ──
  const brands = () => { const b = obj(obj(S.card).basics), out = {}; for (const a of arr(b.write).concat(arr(b.review))) out[a.seat] = H.brand(a); return out; };
  const aiOf = (id) => { const b = brands(); id = String(id || '').replace(/^seat:/, ''); return has(b, id) ? b[id] : W.an_ai; };
  const whoOf = (l) => { const by = String(l.by || ''); return /^(person$|page:)/.test(by) ? W.you : by === 'aibd' ? W.aib : /^(seat:|seat_|ext_)/.test(by) ? aiOf(by) : ''; };
  function spent(o) {
    const out = [];
    for (const k of ['worked', 'waited', 'stopped']) if (Number(o[k + '_ms']) > 0) out.push(fill(W[k], { t: H.dur(o[k + '_ms']) }));
    return out;
  }
  function part(head) { const s = el('section', 'dfcds'); s.appendChild(el('h3', '', head)); return s; }
  const meta = (words) => el('span', 'dfcdm', words.filter(Boolean).join(' · '));
  function go(key, i) { return btn(key + ':' + i.id, String(i.name || ''), () => H.open({ id: i.id, name: i.name, dot: i.dot }), 'dfcdgo'); }

  function topOf(c) {
    const s = el('div', 'dfcdtop');
    const words = [c.state === 'cancelled' ? W.st_cancelled : H.dot(c.dot), has(LV, c.layer) ? W[LV[c.layer]] : '', fill(W.number, { n: String(c.number || '') })];
    const at = obj(c.at);
    if (at.cell) words.push(fill(W.cell_of, { cell: H.cell(at), n: Number(at.n) || 0, of: Number(at.of) || 0 }));
    s.appendChild(el('span', 'dfdot ' + H.dotClass(c.dot), ''));
    s.appendChild(meta(words));
    const up = arr(c.up);
    if (up.length) {
      const p = el('div', 'dfcdup');
      p.appendChild(el('span', 'dfcdm', W.up));
      for (const i of up) p.appendChild(go('up', i));
      s.appendChild(p);
    }
    const why = obj(c.aside).by_flow === true ? W.why_all : obj(c.aside).reason;
    if (why) s.appendChild(el('p', 'dfcdt', fill(W.skip_why, { why })));
    return s;
  }
  function askOf(a) {
    const s = part(W.ask);
    if (a.from_parent) s.appendChild(el('p', 'dfcdm', W.ask_up));
    for (const r of arr(a.rows)) {
      const you = r.said_by === 'you' && r.quote;
      const q = el('blockquote', 'dfcdq' + (you ? '' : ' ai'));
      q.appendChild(el('p', 'dfcdt', String((you ? r.quote : r.text) || r.quote || '')));
      q.appendChild(meta([you ? W.you : W.ai_says, r.at ? H.at(r.at) : '']));
      s.appendChild(q);
    }
    if (a.part) s.appendChild(el('p', 'dfcdt', fill(W.part, { text: a.part })));
    if (obj(a.agreed).at) s.appendChild(el('p', 'dfcdm', fill(W.agreed, { at: H.at(a.agreed.at) })));
    return s;
  }
  function stationsOf(list) {
    const s = part(W.stations), ol = el('ol', 'dfcdst');
    for (const [i, c] of list.entries()) {
      const since = obj(c.since), n = Number(c.times) || 0;
      const came = H.came && c.came && typeof c.came === 'object' ? c.came : null; // 2.4.6 自己的格子:照 AIB 給的結果,進過不等於過
      const next = obj(list[i + 1]), before = c.kind === 'ask' && next.kind === 'custom' && (!next.came || next.came.result === 'not_run'); // 那一格前面的問你:那一格沒跑、沒結果,它也不算過
      const none = c.kind === 'custom' && !came; // 進去過但沒有結果(還沒回報就被退回、換過代號)、或那一支沒載到:空心,寫出來
      const dot = c.now ? (since.kind === 'work' ? 'working' : 'waiting') : came ? H.came.dot(came) : n && !none && !before ? 'done' : 'idle';
      const li = el('li', c.now ? 'now' : n ? '' : 'off');
      if (c.now) li.setAttribute('aria-current', 'step');
      li.appendChild(el('span', 'dfdot ' + dot, ''));
      li.appendChild(el('span', 'dfcdn', H.cell(c)));
      const w = [];
      if (none && n && !c.now) w.push(W.none_yet);
      if (c.passed_by) w.push(W.passed_by);
      if (since.at && has(W, 'since_' + since.kind)) w.push(fill(W['since_' + since.kind], { at: H.at(since.at) }));
      w.push(...spent(c));
      if (n > 1) w.push(fill(W.times, { n }));
      if (Number(c.sent_back) > 0) w.push(fill(W.sent_back, { n: c.sent_back }));
      if (w.length) li.appendChild(meta(w));
      if (came) for (const t of H.came.words(came)) li.appendChild(el('p', 'dfcamew', t));
      ol.appendChild(li);
    }
    s.appendChild(ol);
    // 2.4.6 有自己創造的格子:誰來測、這次不跑在「開發」那一站;沒有測的 AI 的格,那裡會說沒有
    if (list.some((c) => c.kind === 'custom') && obj(S.card).state === 'running') s.appendChild(btn('test', W.who_tests, () => window.dfTesters.open(S.id)));
    return s;
  }
  function placesOf(p) {
    const s = part(W.places), ul = el('ul', 'dfcdst');
    const n0 = Number(p.not_begun) || 0;
    s.appendChild(el('p', 'dfcdm', [fill(W.done_of, { done: Number(p.done) || 0, total: Number(p.total) || 0 }), n0 ? fill(W.not_begun, { n: n0 }) : ''].filter(Boolean).join(' · ')));
    for (const c of arr(p.cells)) {
      const li = el('li', '');
      li.appendChild(el('span', 'dfdot working', ''));
      li.appendChild(el('span', 'dfcdn', H.cell(c)));
      li.appendChild(meta([fill(W.tasks, { n: Number(c.tasks) || 0 })]));
      ul.appendChild(li);
    }
    if (arr(p.cells).length) s.appendChild(ul);
    return s;
  }
  function basicsOf(b) {
    const s = part(W.basics), dl = el('dl', 'dfcdb');
    const row = (k, v) => { dl.appendChild(el('dt', '', W[k])); const d = el('dd', '', typeof v === 'string' ? v : undefined); if (typeof v !== 'string') for (const x of v) d.appendChild(x); dl.appendChild(d); };
    for (const k of ['write', 'review']) if (arr(b[k]).length) row('b_' + k, arr(b[k]).map(H.brand).join(' · '));
    if (obj(b.rulebook).id) row('b_rulebook', H.book(b.rulebook));
    if (Number(b.est_min) > 0) row('b_est', H.dur(b.est_min * 60000) + (Number(b.est_missing) > 0 ? ' · ' + fill(W.est_missing, { n: b.est_missing }) : ''));
    const t = spent(b);
    if (t.length) row('b_spent', t.join(' · '));
    if (Number(b.sent_back) > 0) row('b_back', fill(W.n_times, { n: b.sent_back }));
    if (b.last_at) row('b_last', H.at(b.last_at));
    if (arr(b.needs).length) row('b_needs', arr(b.needs).map((n) => { const p = el('div', 'dfcdneed'); p.appendChild(go('need', n)); p.appendChild(meta([n.done ? W.need_done : W.need_open])); return p; }));
    if (arr(b.tests).length) row('b_tests', arr(b.tests).map((x) => el('div', '', x.n + '. ' + String(x.text || '') + (Number(x.sent_back) > 0 ? ' · ' + fill(W.sent_back, { n: x.sent_back }) : ''))));
    if (!dl.childNodes.length) return null;
    s.appendChild(dl);
    return s;
  }
  function whatOf(l) {
    if (l.what === 'draft_ok') return fill(W.w_draft_ok, { n: Number(l.version) || 0 });
    if (l.what === 'review') return W[l.verdict === 'pass' ? 'w_review_pass' : l.verdict === 'fail' ? 'w_review_fail' : 'w_review_none'];
    if (l.what === 'concluded') return W[['go', 'revise', 'stop'].includes(l.verdict) ? 'w_' + l.verdict : 'w_concluded'];
    if (l.what === 'not_taken') return l.why === 'python' ? fill(W.w_not_python, { n: Number(l.files) || 0 }) : l.why === 'not_read' ? W.w_not_read : l.why === 'runs_not_read' ? W.w_not_runs : W.w_not_taken; // 2.1.5:AIB 自己查了不收(dev_flow_steps.rs BRINGS_PYTHON、NOT_READ、RUNS_NOT_READ)
    return WHAT.includes(l.what) ? W['w_' + l.what] : W.w_other;
  }
  function lineOf(c) {
    const s = part(W.line), bar = el('div', 'dfcdk'), n = S.counts || {};
    const all = KINDS.reduce((a, k) => a + (Number(n[k]) || 0), 0);
    for (const k of [''].concat(KINDS)) {
      const num = k ? Number(n[k]) || 0 : all;
      if (k && !num && S.kind !== k) continue; // 沒有的種類不畫
      const b = btn('kind:' + k, fill(W[k ? 'k_' + k : 'k_all'], { n: num }), () => pick(k), S.kind === k ? 'on' : '');
      b.setAttribute('aria-pressed', S.kind === k ? 'true' : 'false');
      bar.appendChild(b);
    }
    s.appendChild(bar);
    if (S.lineErr) s.appendChild(el('p', 'dfcdm', S.lineErr));
    else if (!S.lines.length) s.appendChild(el('p', 'dfcdm', S.reading ? W.reading : W.line_none));
    const ol = el('ol', 'dfcdl'), under = {};
    for (const i of arr(c.below)) under[i.id] = i.name;
    for (const l of S.lines) {
      const li = el('li', 'k-' + (KINDS.includes(l.kind) ? l.kind : 'other'));
      li.appendChild(el('span', 'dfcdn', whatOf(l)));
      const on = l.item && l.item !== c.id ? (has(under, l.item) ? fill(W.on_item, { name: under[l.item] }) : W.on_below) : '';
      const bad = Array.isArray(l.lines) && l.lines.length ? fill(W.lines_bad, { list: l.lines.join(/^(zh-TW|ja)$/.test(lang) ? '、' : ', ') }) : '';
      li.appendChild(meta([whoOf(l), l.at ? H.at(l.at) : '', on, bad]));
      if (l.text) li.appendChild(el('p', 'dfcdt', String(l.text)));
      ol.appendChild(li);
    }
    s.appendChild(ol);
    if (S.next) s.appendChild(btn('more', W.more, more, ''));
    return s;
  }
  function notesOf(list) {
    const s = part(W.notes);
    for (const n of list) {
      const q = el('blockquote', 'dfcdq');
      q.appendChild(el('p', 'dfcdt', String(n.text || '')));
      q.appendChild(meta([n.at ? H.at(n.at) : '']));
      const w = arr(n.with);
      if (!w.length) q.appendChild(el('p', 'dfcdm', Number(n.woken) > 0 ? fill(W.note_woken, { n: n.woken }) : W.note_waits));
      for (const x of w) q.appendChild(el('p', 'dfcdm', x.acked_at ? fill(W.note_acked, { at: H.at(x.acked_at), who: aiOf(x.seat), how: String(x.how || '') }) : fill(W.note_sent, { at: H.at(x.sent_at), who: aiOf(x.seat) })));
      s.appendChild(q);
    }
    return s;
  }
  function belowOf(list) {
    const s = part(W.below), ul = el('ul', 'dfcdst');
    for (const i of list) {
      const li = el('li', i.state === 'cancelled' ? 'off' : '');
      li.appendChild(el('span', 'dfdot ' + H.dotClass(i.dot), ''));
      li.appendChild(go('below', i));
      li.appendChild(meta([i.state === 'cancelled' ? W.st_cancelled : H.dot(i.dot), obj(i.at).cell ? H.cell(i.at) : '']));
      ul.appendChild(li);
    }
    s.appendChild(ul);
    return s;
  }

  // ── 每個 AI 用了多少(3.3.4)──
  const U = { at: '', played: false, look: null }; // at:停在哪一輪(重畫還在);played:這張卡片動過一次了;look:看它進到畫面沒有
  const NS = 'http://www.w3.org/2000/svg', HIGH = 190, LEFT = 46, TOP = 12, LOW = 24;
  const num = (n) => { try { return new Intl.NumberFormat(lang, { notation: 'compact', maximumFractionDigits: 1 }).format(n); } catch (e) { return String(n); } };
  const both = (r) => (Number(r.output) || 0) + (Number(r.fresh) || 0);
  const hasNum = (r) => typeof r.output === 'number';
  function nameOf(u) {
    const brand = H.brand(u), as = u.role === 'write' ? fill(W.u_write, { name: brand }) : u.role === 'review' ? fill(W.u_review, { name: brand }) : brand;
    return u.n ? as + ' ' + u.n : as;
  }
  const hue = (i) => 'c' + Math.min(i, 4); // 第五個起同一個灰,靠線尾的名字認;順序照 AIB 給的(誰先開始),不因重讀換色
  function svg(tag, cls, at) { const e = document.createElementNS(NS, tag); if (cls) e.setAttribute('class', cls); for (const k of Object.keys(at || {})) e.setAttribute(k, String(at[k])); return e; }
  function whenOf(u) {
    const a = u.start_at ? H.short(u.start_at) : '', b = u.end_at ? H.short(u.end_at) : '';
    return u.running ? fill(W.u_running, { at: a }) : b && b !== a ? a + ' – ' + b : a;
  }
  function usageTable(seats) {
    const t = el('table', 'dfcdu'), head = el('tr', '');
    for (const k of ['', 'u_out', 'u_fresh', 'u_reread', 'u_worked', 'u_when']) { const h = el('th', '', k ? W[k] : 'AI'); h.setAttribute('scope', 'col'); head.appendChild(h); }
    t.appendChild(head);
    seats.forEach((u, i) => {
      const r = el('tr', ''), who = el('th', '');
      who.setAttribute('scope', 'row');
      if (seats.length > 1) who.appendChild(el('i', 'dfcdc ' + hue(i), ''));
      who.appendChild(el('span', '', nameOf(u)));
      r.appendChild(who);
      if (hasNum(u)) for (const k of ['output', 'fresh', 'reread']) r.appendChild(el('td', 'n', num(Number(u[k]) || 0)));
      else { const d = el('td', 'dfcdm', W.u_none); d.setAttribute('colspan', '3'); r.appendChild(d); }
      r.appendChild(el('td', '', Number(u.worked_ms) > 0 ? H.dur(u.worked_ms) : ''));
      r.appendChild(el('td', '', whenOf(u)));
      t.appendChild(r);
      const less = [hasNum(u) && Number(u.unknown) > 0 ? fill(W.u_some_none, { n: u.unknown }) : '', Number(u.no_helpers) > 0 ? fill(W.u_no_helpers, { n: u.no_helpers }) : ''].filter(Boolean);
      if (less.length) { const l = el('tr', 'less'), d = el('td', 'dfcdm', less.join(' · ')); d.setAttribute('colspan', '6'); l.appendChild(d); t.appendChild(l); }
    });
    const box = el('div', 'dfcdub'); box.appendChild(t);
    return box;
  }
  const lineId = (u) => u.seat + '|' + u.role; // 同一個 AI 又寫又審是兩條(AIB 分兩列給)
  // 每一輪一點:這個 AI 到那一刻一共多少。沒有數字的輪也有一點(線是平的),讀出來寫沒有數字
  function pointsOf(seats, rounds) {
    const sum = {}, out = [];
    for (const u of seats) sum[lineId(u)] = Number(u.before) || 0;
    for (const r of rounds) {
      const id = lineId(r);
      if (r.state !== 'ended' || !has(sum, id)) continue;
      sum[id] += both(r);
      out.push({ key: id + '|' + r.end_at, id, r, x: Date.parse(r.end_at), from: Date.parse(r.start_at), sum: sum[id] });
    }
    return out.filter((p) => Number.isFinite(p.x) && Number.isFinite(p.from)).sort((a, b) => a.x - b.x);
  }
  function usageChart(seats, rounds, cut) {
    const pts = pointsOf(seats, rounds);
    if (pts.filter((p) => hasNum(p.r)).length < 2) return null; // 少於兩輪有數字:沒有線可看
    const wide = Math.max(300, Number($('dfCdBody').clientWidth) || 720), right = Math.min(150, Math.round(wide * 0.3));
    const x0 = Math.min(...pts.map((p) => p.from)), x1 = Math.max(...pts.map((p) => p.x)), top = Math.max(1, ...pts.map((p) => p.sum));
    const X = (t) => LEFT + (x1 > x0 ? (t - x0) / (x1 - x0) : 1) * (wide - LEFT - right), Y = (v) => TOP + (1 - v / top) * (HIGH - TOP - LOW);
    const g = svg('svg', 'dfcdg', { viewBox: '0 0 ' + wide + ' ' + HIGH, width: wide, height: HIGH, 'aria-hidden': 'true' });
    const word = (cls, x, y, text) => { const t = svg('text', cls, { x, y }); t.textContent = text; g.appendChild(t); return t; };
    for (const v of [0, top / 2, top]) { g.appendChild(svg('line', 'grid', { x1: LEFT, x2: wide - right, y1: Y(v), y2: Y(v) })); word('ax e', LEFT - 6, Y(v) + 4, num(v)); }
    if (wide - LEFT - right > 220) word('ax', LEFT, HIGH - 6, H.short(new Date(x0).toISOString())); // 窄的只寫右邊那一個
    word('ax e', wide - right, HIGH - 6, H.short(new Date(x1).toISOString()));
    const ends = [];
    seats.forEach((u, i) => {
      const own = pts.filter((p) => p.id === lineId(u));
      if (!own.some((p) => hasNum(p.r))) return;
      const b = Number(u.before) || 0, last = own[own.length - 1];
      let d = 'M' + X(Math.min(...own.map((p) => p.from))).toFixed(1) + ' ' + Y(b).toFixed(1);
      for (const p of own) d += ' L' + X(p.x).toFixed(1) + ' ' + Y(p.sum).toFixed(1);
      if (last.x < x1) g.appendChild(svg('line', 'rest ' + hue(i), { x1: X(last.x), x2: wide - right, y1: Y(last.sum), y2: Y(last.sum) })); // 做完以後就平了
      g.appendChild(svg('path', 'run ' + hue(i), { d, pathLength: 1 }));
      g.appendChild(svg('circle', 'end ' + hue(i) + (u.running ? ' on' : ''), { cx: X(last.x), cy: Y(last.sum), r: 4 }));
      ends.push({ name: nameOf(u), y: Y(last.sum) });
    });
    // 線尾直接寫名字;太近的往上推開
    ends.sort((a, b) => b.y - a.y);
    let floor = HIGH - LOW + 4;
    for (const e of ends) { e.y = Math.min(e.y + 4, floor); floor = e.y - 15; word('nm', wide - right + 8, e.y, e.name); }
    const bar = svg('line', 'bar', { y1: TOP, y2: HIGH - LOW }), ring = svg('circle', 'ring', { r: 5 });
    g.appendChild(bar); g.appendChild(ring);
    const box = el('div', 'dfcdgb'), say = el('p', 'dfcdm', W.u_keys);
    box.setAttribute('tabindex', '0'); box.setAttribute('role', 'group'); box.setAttribute('aria-label', W.u_chart); box.setAttribute('data-k', 'chart'); KEYS.chart = box;
    say.setAttribute('aria-live', 'polite');
    const show = (i) => {
      const p = pts[i];
      for (const e of [bar, ring]) e.setAttribute('visibility', p ? 'visible' : 'hidden');
      U.at = p ? p.key : '';
      if (!p) { say.textContent = W.u_keys; return; }
      bar.setAttribute('x1', X(p.x)); bar.setAttribute('x2', X(p.x)); ring.setAttribute('cx', X(p.x)); ring.setAttribute('cy', Y(p.sum));
      const u = seats.find((s) => lineId(s) === p.id), o = { name: nameOf(u), at: H.short(p.r.end_at), one: num(both(p.r)), all: num(p.sum) };
      say.textContent = [fill(hasNum(p.r) ? W.u_tip : W.u_tip_none, o), p.r.why === 'stopped' ? W.u_stopped : '', p.r.split ? W.u_split : ''].filter(Boolean).join(' · ');
    };
    const now = () => pts.findIndex((p) => p.key === U.at);
    box.addEventListener('keydown', (ev) => {
      const i = now(), n = pts.length, to = { ArrowRight: i < 0 ? 0 : Math.min(n - 1, i + 1), ArrowLeft: i < 0 ? n - 1 : Math.max(0, i - 1), Home: 0, End: n - 1 };
      if (!has(to, ev.key)) return;
      ev.preventDefault(); show(to[ev.key]);
    });
    g.addEventListener('pointermove', (ev) => {
      const r = g.getBoundingClientRect(), x = (ev.clientX - r.left) * wide / (r.width || wide), y = (ev.clientY - r.top) * HIGH / (r.height || HIGH);
      let best = -1, far = Infinity;
      pts.forEach((p, i) => { const d = Math.hypot(X(p.x) - x, (Y(p.sum) - y) / 3); if (d < far) { far = d; best = i; } }); // 左右為主,上下分得出是哪一條
      show(best);
    });
    show(now());
    box.appendChild(el('p', 'dfcdm', W.u_chart)); box.appendChild(g); box.appendChild(say);
    if (cut > 0) box.appendChild(el('p', 'dfcdm', fill(W.u_cut, { n: cut })));
    play(box);
    return box;
  }
  // 第一次看到才畫,一次;看不看得到由瀏覽器說,沒有這個功能就直接是畫好的
  function play(box) {
    if (U.look) { U.look.disconnect(); U.look = null; }
    if (U.played || typeof IntersectionObserver !== 'function') return;
    box.classList.add('uwait');
    U.look = new IntersectionObserver((all) => {
      if (document.hidden || !all.some((e) => e.isIntersecting)) return;
      U.played = true; U.look.disconnect(); U.look = null;
      box.classList.remove('uwait'); box.classList.add('ugo');
    }, { threshold: 0.4 });
    U.look.observe(box);
  }
  function usageOf(u) {
    const s = part(W.u_head), seats = arr(u.seats);
    s.appendChild(usageTable(seats));
    s.appendChild(el('p', 'dfcdm', W.u_unit));
    const g = usageChart(seats, arr(u.rounds), Number(u.cut) || 0);
    if (g) s.appendChild(g);
    return s;
  }
  function draw() {
    if (document.hidden || !S.id) return;
    const c = S.card, book = obj(obj(c && c.basics).rulebook);
    const cells = c ? [c.at].concat(arr(c.stations), arr(obj(c.places).cells), arr(c.below).map((i) => i.at)) : [];
    const names = c ? arr(cells).map((x) => H.cell(x)).concat(book.id ? H.book(book) : '') : [];
    const now = JSON.stringify([c, names, S.lines, S.counts, S.kind, S.next, S.err, S.lineErr, S.reading]);
    if (now === S.drawn) return; // 一樣不重畫
    S.drawn = now;
    const m = $('dfCdMsg'), body = $('dfCdBody');
    const f = document.activeElement, at = f && f.getAttribute ? f.getAttribute('data-k') : null;
    m.textContent = S.err; m.hidden = !S.err;
    for (const k of Object.keys(KEYS)) delete KEYS[k];
    body.textContent = '';
    $('dfCardNote').hidden = !!(c || S.err);
    noteDraw();
    if (!c) return;
    $('dfCardName').textContent = String(c.name || '');
    const b = basicsOf(obj(c.basics));
    body.appendChild(topOf(c));
    if (c.ask) body.appendChild(askOf(obj(c.ask)));
    if (arr(c.stations).length) body.appendChild(stationsOf(arr(c.stations)));
    if (c.places) body.appendChild(placesOf(obj(c.places)));
    if (b) body.appendChild(b);
    if (arr(c.notes).length) body.appendChild(notesOf(arr(c.notes)));
    if (arr(c.below).length) body.appendChild(belowOf(arr(c.below)));
    if (arr(obj(c.usage).seats).length) body.appendChild(usageOf(c.usage));
    body.appendChild(lineOf(c));
    if (at && KEYS[at]) KEYS[at].focus();
    else if (at) $('dfCardClose').focus(); // 那一顆不在了:焦點不掉到卡片後面
  }

  function shut() { S.id = ''; turned(); S.card = null; S.lines = []; S.counts = null; S.next = ''; S.kind = ''; S.drawn = ''; S.err = ''; S.lineErr = ''; S.again = false; S.reading = false; U.at = ''; U.played = false; if (U.look) { U.look.disconnect(); U.look = null; } $('dfCdBody').textContent = ''; $('dfCdMsg').hidden = true; NOTE.say = ''; noteDraw(); }
  document.addEventListener('dfw:card', (ev) => {
    const d = obj(ev.detail);
    shut();
    H = d.help; S.id = String(d.id || ''); S.project = String(d.project || '');
    $('dfCardNote').textContent = W.reading; $('dfCardNote').hidden = false;
    $('dfCardIn').scrollTop = 0;
    $('dfCdText').value = NOTE.text[S.id] || '';
    if (S.busy) S.again = true; else load();
  });
  document.addEventListener('dfw:card-close', shut);
  document.addEventListener('dfw:words', draw); // 格子的名字讀到了:不重讀卡片,名字變了才重畫
  document.addEventListener('dfw:again', () => load()); // 事件串流斷了又接上:斷著時的可能漏了
  // 這個專案的事件才重讀;退回、單子那幾種事件不帶專案,也重讀
  document.addEventListener('dfw:event', (ev) => {
    const blk = String(ev.detail || '');
    if (!S.id || !/^data:/m.test(blk) || !blk.includes(EV)) return;
    if (!blk.includes('"project_id":') || blk.includes('"project_id":"' + S.project + '"')) load();
  });
  document.addEventListener('visibilitychange', () => { if (!document.hidden) load(); });
  $('dfCdNote').addEventListener('submit', noteSend);
  $('dfCdText').addEventListener('input', () => { if (S.id) NOTE.text[S.id] = $('dfCdText').value; });
  $('dfCdLab').textContent = W.n_lab; $('dfCdText').placeholder = W.n_ph;
  // Tab 留在卡片裡(aria-modal):最後一顆再按回到「關閉」
  $('dfCard').addEventListener('keydown', (ev) => {
    if (ev.key !== 'Tab') return;
    const all = [$('dfCardClose')].concat(Array.from($('dfAsk').querySelectorAll('button')), Array.from($('dfCdActs').querySelectorAll('button, select, input, textarea, summary')).filter((x) => !x.disabled), Array.from($('dfCdBody').querySelectorAll('button, [tabindex="0"]')), $('dfCdNote').hidden ? [] : [$('dfCdText'), $('dfCdGo')]);
    const to = ev.shiftKey && document.activeElement === all[0] ? all[all.length - 1] : !ev.shiftKey && document.activeElement === all[all.length - 1] ? all[0] : null;
    if (to) { ev.preventDefault(); to.focus(); }
  });
})();
