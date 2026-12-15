// AI 開發流程:這個專案做在誰的資料夾、換資料夾(dev-flow.html 打開一個專案後的「做在誰的資料夾」;2.4.5 B 做法 r12a §3、r12c §6、r12d §2)。
// 規矩:
//   1. 只用 /api/v1:讀 GET /api/v1/dev-flow/projects/{id}/folder(帶 ?to= 就是「換過去會怎樣」)、/items(名稱)、GET /api/v1/seats(名字);
//      寫 POST /api/v1/act:dev_flow_project_folder、seat_restart(crates/aibd/docs/dev-flow-api.md)。能不能換、帶什麼過去全是 AIB 算的,這裡不算。
//   2. 不輪詢(R15、R16):打開專案、回到前景、換了步、合回、自己做完一件事時讀一次;藏起來不讀不畫。
//   3. 名稱、檔名是別人的字:一律 textContent。AIB 的回答沒有路徑,這裡也不顯示路徑。
//   4. 換之前先出確認窗,照 AIB 說的逐行寫;送出時帶那張名單的雜湊,名單變了 AIB 不做、請真人再看一次。
//   5. 每按一次新鑰匙;連不上之後同一件事再按,送同一把(不會做兩次)。
//   6. 組隊要開寫的 AI 之前問 window.dfFolder.ready():給主人,或一句下一步。
//   7. 畫面不出現內部名字(R23);字四語(R22),四語同 docs/i18n/GLOSSARY-aib2.json 的 ui.devflow.folder.*。
'use strict';
(() => {
  const KEY = 'aib.page_credential'; // 同 dev-flow.js:配對交換頁存在這個分頁的 sessionStorage
  const EV_READ = ['dev_flow.step.moved', 'dev_flow.rollback.ended', 'seat.merged_back'];
  const W_ALL = {
    'zh-TW': { f_head: '做在誰的資料夾', f_in: '做在「{name}」的資料夾', f_none: '先開一位『沙盒開發』的 AI,再回來組隊。目前只能做在 AIB 開的資料夾,還不能用你自己登記的專案。', f_unread: '讀不到以前做好的碼在哪一位的資料夾,先不能選。', f_stopped: '「{name}」停著。先把這一位再啟動,才能請人來寫。', f_restart: '再啟動', f_gone: '「{name}」的資料夾不在了,這個專案要換一個資料夾。', f_change: '換資料夾', f_to: '換到誰的資料夾', f_from_to: '從「{a}」的資料夾換到「{b}」的資料夾', f_first: '做在「{b}」的資料夾', f_done: '已經做好的 {n} 項會一起帶過去', f_loose: '其中 {n} 個提交不屬於任何任務,沒有人審過', f_dirty: '「{a}」的資料夾裡有還沒提交的改動,這些不會帶過去', f_behind_gone: '讀不到舊資料夾,裡面的東西不會帶過去', f_behind: '還沒有合回過東西,舊資料夾裡的不會帶過去', f_push: '這幾個檔推上 GitHub 之後會自動執行:{files}', f_also: '這幾個專案也做在這兩個資料夾裡:{names}', f_leave: '這幾項正在寫,換過去以後要換一位重新領:{names}', f_back: '退回的這幾項,寫好的碼不會帶過去,要重寫:{names}', f_aside: '先不做的這幾項,加回來之後也要重新領:{names}', f_keep: '舊資料夾不會刪', f_go: '換過去', f_pick: '就用這個', f_no: '先不要', f_moved: '換好了。正在寫的幾項,請換一位重新領。', f_moved_all: '換好了', f_c_same_folder: '已經在這裡了', f_c_merged_elsewhere: '以前做好的碼在「{name}」的資料夾,先選這一位。', f_c_folder_not_usable: '這一位的資料夾現在不能用。請選別位,或新開一位。', f_c_rollback_running: '一鍵退回正在跑,跑完再換。', f_c_author_busy: '等「{name}」這一輪做完再換。', f_c_old_folder_unread: '舊資料夾讀不到,做好的碼帶不過去。這個專案不能換;要接著做,請開新專案。', f_c_new_folder_unsafe: '「{b}」的資料夾裡有會讓別的程式跟著跑的設定,不能用。請選別位,或新開一位。', f_c_work_not_merged: '這幾項先收好,再來換:', f_c_settings_touched: '這幾個檔會改變 AI 的設定,不能帶過去:{files}。這個專案不能換;要接著做,請開新專案。', f_c_folder_has_other_work: '「{b}」的資料夾裡已經有別的東西。請選別位,或新開一位。', f_c_merge_left_half: '「{b}」的資料夾停在合併一半,先請那位 AI 處理完。', f_c_new_folder_dirty: '「{b}」的資料夾裡有還沒提交的改動:{files}。先請那位 AI 提交。', f_c_would_overwrite: '「{b}」的資料夾裡有同名的檔,會被蓋掉:{files}。先請那位 AI 移開。', f_c_list_changed: '名單變了,請再看一次。', f_c_brought: '碼已經放進「{b}」的資料夾,專案還沒換。請再看一次名單。', f_c_other: '現在不能換,請稍後再試。', f_n_wait_review: '等審的 AI 審完;審的 AI 不在了,就換一位審', f_n_merge: '按「合回」;合不回去就按「不對」退回', f_n_merge_or_send_back: '按「合回」,或按「不對」退回', f_n_finish_cell: '先走完那一格', f_back_warn: '按「不對」退回的,寫好的碼不會帶過去,要重寫。', f_choose: '選一位', f_kept: '記好了,做在「{b}」的資料夾', f_kept_some: '記好了,做在「{b}」的資料夾。列出來的那幾項,請換一位重新領。', f_not_there: '這幾項的碼不在「{b}」的資料夾,要換一位重新領:{names}', f_loose_unread: '讀不到裡面有沒有沒人審過的提交', f_dirty_unread: '讀不到「{a}」的資料夾有沒有還沒提交的改動;有的話不會帶過去', f_h_redo: '不會過去、要重來的', f_h_note: '請留意', f_all: '全部列出來', f_archived: '「{name}」已經封存。按「換資料夾」選別位。', f_old_copies: '這幾項的 AI 用的還是從以前的資料夾分的副本,請換一位重新領:{names}', f_more: '還有 {n} 項', f_need: '先在「做在誰的資料夾」那裡選好一位。', f_e_read: '讀不到這個專案做在哪裡', f_e_net: '連不上 AIB,不確定做了沒;再按一次不會做兩次', f_e_page: '這一頁不能做這件事,請在這台電腦的 AIB 裡打開' },
    'en': { f_head: 'Whose folder it is made in', f_in: 'Made in {name}\'s folder', f_none: 'Open an AI in “Sandbox dev” first, then come back to make the team. For now work is made only in a folder AIB opened, not in a project you registered.', f_unread: 'Whose folder the finished work is in could not be read, so none can be chosen yet.', f_stopped: '{name} is stopped. Start it again before asking others to write.', f_restart: 'Start again', f_gone: '{name}\'s folder is gone; this project needs another one.', f_change: 'Change folder', f_to: 'Move to whose folder', f_from_to: 'From {a}\'s folder to {b}\'s folder', f_first: 'To be made in {b}\'s folder', f_done: 'The {n} finished task(s) go along', f_loose: '{n} of the commits belong to no task; nobody reviewed them', f_dirty: '{a}\'s folder has changes not committed; they stay there', f_behind_gone: 'The old folder could not be read; what is in it does not go along', f_behind: 'Nothing was merged yet; what is in the old folder does not go along', f_push: 'These files run by themselves once pushed to GitHub: {files}', f_also: 'These projects are made in one of the two folders too: {names}', f_leave: 'These are being written; after the move another AI has to claim them again: {names}', f_back: 'These were sent back; what was written does not go along and is written again: {names}', f_aside: 'These are set to not now; once brought back they are claimed again: {names}', f_keep: 'The old folder is not deleted', f_go: 'Move it', f_pick: 'Use this one', f_no: 'Not now', f_moved: 'Moved. Have another AI claim the tasks that were being written.', f_moved_all: 'Moved', f_c_same_folder: 'It is there already', f_c_merged_elsewhere: 'The finished work is in {name}\'s folder; choose that one first.', f_c_folder_not_usable: 'That AI\'s folder cannot be used now. Choose another, or open a new one.', f_c_rollback_running: 'A rollback is running; move when it ends.', f_c_author_busy: 'Move when {name} has finished its turn.', f_c_old_folder_unread: 'The old folder could not be read, so the finished work cannot go along. This project cannot move; start a new project to go on.', f_c_new_folder_unsafe: '{b}\'s folder has settings that would run other programs, so it is not used. Choose another, or open a new one.', f_c_work_not_merged: 'Finish these first, then move:', f_c_settings_touched: 'These files change an AI\'s settings and cannot go along: {files}. This project cannot move; start a new project to go on.', f_c_folder_has_other_work: '{b}\'s folder has other things in it already. Choose another, or open a new one.', f_c_merge_left_half: '{b}\'s folder stopped halfway through a merge; have that AI finish it first.', f_c_new_folder_dirty: '{b}\'s folder has changes not committed: {files}. Have that AI commit them first.', f_c_would_overwrite: '{b}\'s folder has files of the same name that would be written over: {files}. Have that AI move them first.', f_c_list_changed: 'The list changed; look at it again.', f_c_brought: 'The work is in {b}\'s folder; the project has not moved yet. Look at the list again.', f_c_other: 'It cannot move now; try again later.', f_n_wait_review: 'wait for the reviewing AI; if it is gone, name another', f_n_merge: 'press “Merge back”; if it cannot be merged, press “Not right” to send it back', f_n_merge_or_send_back: 'press “Merge back”, or “Not right” to send it back', f_n_finish_cell: 'finish the step it is in first', f_back_warn: 'What is sent back does not go along and is written again.', f_choose: 'Choose one', f_kept: 'Noted: it is made in {b}\'s folder', f_kept_some: 'Noted: it is made in {b}\'s folder. Have another AI claim the tasks that were listed.', f_not_there: 'The work of these is not in {b}\'s folder; another AI has to claim them again: {names}', f_loose_unread: 'Could not read whether some of the commits were never reviewed', f_dirty_unread: 'Could not read whether {a}\'s folder has changes not committed; any would stay there', f_h_redo: 'Stays behind or is done again', f_h_note: 'Please note', f_all: 'List them all', f_archived: '{name} is archived. Press “Change folder” and choose another.', f_old_copies: 'The AI on these still works in a copy of the earlier folder; have another AI claim them again: {names}', f_more: '{n} more', f_need: 'Choose one under “Whose folder it is made in” first.', f_e_read: 'Could not read where this project is made', f_e_net: 'AIB did not answer, so it may or may not be done; pressing again does not do it twice', f_e_page: 'This page cannot do it; open it in AIB on this computer' },
    'ja': { f_head: 'だれのフォルダーで作るか', f_in: '「{name}」のフォルダーで作っています', f_none: '先に「サンドボックス開発」の AI を開いてから、チームを作ってください。今は AIB が開いたフォルダーでだけ作れます。登録した自分のプロジェクトはまだ使えません。', f_unread: 'できあがったコードがだれのフォルダーにあるか読み取れないため、まだ選べません。', f_stopped: '「{name}」は止まっています。書き手を呼ぶ前に、もう一度起動してください。', f_restart: 'もう一度起動', f_gone: '「{name}」のフォルダーがなくなりました。別のフォルダーに移してください。', f_change: 'フォルダーを変える', f_to: 'だれのフォルダーに移すか', f_from_to: '「{a}」のフォルダーから「{b}」のフォルダーへ', f_first: '「{b}」のフォルダーで作ります', f_done: 'できあがった {n} 件も一緒に移します', f_loose: 'そのうち {n} 個のコミットはどのタスクのものでもなく、だれもレビューしていません', f_dirty: '「{a}」のフォルダーにまだコミットしていない変更があります。それは移りません', f_behind_gone: '元のフォルダーを読み取れないため、中のものは移りません', f_behind: 'まだ何もマージしていないため、元のフォルダーの中のものは移りません', f_push: 'GitHub にプッシュすると自動で実行されるファイル:{files}', f_also: '次のプロジェクトもこの 2 つのフォルダーのどちらかで作っています:{names}', f_leave: '次の作業は書いている途中です。移したあと、別の AI にもう一度引き受けてもらいます:{names}', f_back: '差し戻した次の作業は、書いたコードが移らないため書き直しになります:{names}', f_aside: '後回しにした次の作業も、戻したあともう一度引き受けてもらいます:{names}', f_keep: '元のフォルダーは削除しません', f_go: '移す', f_pick: 'これを使う', f_no: '今はしない', f_moved: '移しました。書いている途中だった作業は、別の AI にもう一度引き受けてもらってください。', f_moved_all: '移しました', f_c_same_folder: 'もうここにあります', f_c_merged_elsewhere: 'できあがったコードは「{name}」のフォルダーにあります。先にそちらを選んでください。', f_c_folder_not_usable: 'この AI のフォルダーは今は使えません。別の AI を選ぶか、新しく開いてください。', f_c_rollback_running: 'ロールバックの実行中です。終わってから移してください。', f_c_author_busy: '「{name}」の今の作業が終わってから移してください。', f_c_old_folder_unread: '元のフォルダーを読み取れず、できあがったコードを移せません。このプロジェクトは移せないので、続けるには新しいプロジェクトを作ってください。', f_c_new_folder_unsafe: '「{b}」のフォルダーには別のプログラムを動かす設定があるため使えません。別の AI を選ぶか、新しく開いてください。', f_c_work_not_merged: '先に次の作業を片づけてから移してください:', f_c_settings_touched: '次のファイルは AI の設定を変えるため移せません:{files}。このプロジェクトは移せないので、続けるには新しいプロジェクトを作ってください。', f_c_folder_has_other_work: '「{b}」のフォルダーにはもう別のものがあります。別の AI を選ぶか、新しく開いてください。', f_c_merge_left_half: '「{b}」のフォルダーはマージの途中で止まっています。先にその AI に終わらせてもらってください。', f_c_new_folder_dirty: '「{b}」のフォルダーにまだコミットしていない変更があります:{files}。先にその AI にコミットしてもらってください。', f_c_would_overwrite: '「{b}」のフォルダーに同じ名前のファイルがあり、上書きされます:{files}。先にその AI に移動してもらってください。', f_c_list_changed: '一覧が変わりました。もう一度確かめてください。', f_c_brought: 'コードはもう「{b}」のフォルダーに入りましたが、プロジェクトはまだ移っていません。一覧をもう一度確かめてください。', f_c_other: '今は移せません。しばらくしてからもう一度試してください。', f_n_wait_review: 'レビューする AI を待つ。いなくなったら別の AI に替える', f_n_merge: '「マージする」を押す。できなければ「違う」を押して差し戻す', f_n_merge_or_send_back: '「マージする」か、「違う」を押して差し戻す', f_n_finish_cell: '今のマスを先に終わらせる', f_back_warn: '差し戻した作業のコードは移らず、書き直しになります。', f_choose: '選んでください', f_kept: '記録しました。「{b}」のフォルダーで作ります', f_kept_some: '記録しました。「{b}」のフォルダーで作ります。一覧にあった作業は、別の AI にもう一度引き受けてもらってください。', f_not_there: '次の作業のコードは「{b}」のフォルダーにありません。別の AI にもう一度引き受けてもらいます:{names}', f_loose_unread: 'だれもレビューしていないコミットがあるか読み取れません', f_dirty_unread: '「{a}」のフォルダーにまだコミットしていない変更があるか読み取れません。あっても移りません', f_h_redo: '移らないもの・やり直すもの', f_h_note: '気をつけること', f_all: 'すべて表示', f_archived: '「{name}」はアーカイブ済みです。「フォルダーを変える」を押して別の AI を選んでください。', f_old_copies: '次の作業の AI は、まだ以前のフォルダーのコピーを使っています。別の AI にもう一度引き受けてもらってください:{names}', f_more: 'ほか {n} 件', f_need: '先に「だれのフォルダーで作るか」で選んでください。', f_e_read: 'このプロジェクトをどこで作っているか読み取れません', f_e_net: 'AIB につながりません。もう一度押しても二重にはなりません', f_e_page: 'このページではできません。このコンピューターの AIB で開いてください' },
    'ko': { f_head: '누구의 폴더에서 만들지', f_in: '“{name}”의 폴더에서 만드는 중', f_none: '먼저 ‘샌드박스 개발’ AI를 열고 돌아와 팀을 만드세요. 지금은 AIB가 연 폴더에서만 만들 수 있고, 직접 등록한 프로젝트는 아직 쓸 수 없습니다.', f_unread: '완성된 코드가 누구의 폴더에 있는지 읽지 못해 아직 고를 수 없습니다.', f_stopped: '“{name}”이(가) 멈춰 있습니다. 작성자를 부르기 전에 다시 시작하세요.', f_restart: '다시 시작', f_gone: '“{name}”의 폴더가 없어졌습니다. 이 프로젝트는 다른 폴더로 옮겨야 합니다.', f_change: '폴더 바꾸기', f_to: '누구의 폴더로 옮길지', f_from_to: '“{a}”의 폴더에서 “{b}”의 폴더로', f_first: '“{b}”의 폴더에서 만듭니다', f_done: '완성된 {n}개도 함께 옮깁니다', f_loose: '그중 커밋 {n}개는 어떤 작업에도 속하지 않고 아무도 검토하지 않았습니다', f_dirty: '“{a}”의 폴더에 커밋하지 않은 변경이 있습니다. 그것은 옮기지 않습니다', f_behind_gone: '예전 폴더를 읽지 못해 그 안의 것은 옮기지 않습니다', f_behind: '아직 병합한 것이 없어 예전 폴더 안의 것은 옮기지 않습니다', f_push: 'GitHub에 푸시하면 저절로 실행되는 파일: {files}', f_also: '이 프로젝트들도 두 폴더 중 하나에서 만들고 있습니다: {names}', f_leave: '작성 중인 작업입니다. 옮긴 뒤 다른 AI가 다시 맡아야 합니다: {names}', f_back: '반려된 작업입니다. 작성한 코드는 옮기지 않아 다시 써야 합니다: {names}', f_aside: '나중에 하기로 한 작업도 되돌린 뒤 다시 맡아야 합니다: {names}', f_keep: '예전 폴더는 지우지 않습니다', f_go: '옮기기', f_pick: '이것으로 하기', f_no: '지금은 안 함', f_moved: '옮겼습니다. 작성 중이던 작업은 다른 AI가 다시 맡게 하세요.', f_moved_all: '옮겼습니다', f_c_same_folder: '이미 여기에 있습니다', f_c_merged_elsewhere: '완성된 코드는 “{name}”의 폴더에 있습니다. 먼저 그쪽을 고르세요.', f_c_folder_not_usable: '그 AI의 폴더는 지금 쓸 수 없습니다. 다른 AI를 고르거나 새로 여세요.', f_c_rollback_running: '되돌리기가 실행 중입니다. 끝난 뒤 옮기세요.', f_c_author_busy: '“{name}”의 이번 차례가 끝난 뒤 옮기세요.', f_c_old_folder_unread: '예전 폴더를 읽지 못해 완성된 코드를 옮길 수 없습니다. 이 프로젝트는 옮길 수 없으니 계속하려면 새 프로젝트를 만드세요.', f_c_new_folder_unsafe: '“{b}”의 폴더에 다른 프로그램을 실행시키는 설정이 있어 쓸 수 없습니다. 다른 AI를 고르거나 새로 여세요.', f_c_work_not_merged: '먼저 다음 작업을 정리한 뒤 옮기세요:', f_c_settings_touched: '다음 파일은 AI 설정을 바꾸므로 옮길 수 없습니다: {files}. 이 프로젝트는 옮길 수 없으니 계속하려면 새 프로젝트를 만드세요.', f_c_folder_has_other_work: '“{b}”의 폴더에 이미 다른 것이 있습니다. 다른 AI를 고르거나 새로 여세요.', f_c_merge_left_half: '“{b}”의 폴더가 병합 도중에 멈춰 있습니다. 먼저 그 AI가 마무리하게 하세요.', f_c_new_folder_dirty: '“{b}”의 폴더에 커밋하지 않은 변경이 있습니다: {files}. 먼저 그 AI가 커밋하게 하세요.', f_c_would_overwrite: '“{b}”의 폴더에 같은 이름의 파일이 있어 덮어쓰게 됩니다: {files}. 먼저 그 AI가 옮기게 하세요.', f_c_list_changed: '목록이 바뀌었습니다. 다시 확인하세요.', f_c_brought: '코드는 이미 “{b}”의 폴더에 들어갔지만 프로젝트는 아직 옮기지 않았습니다. 목록을 다시 확인하세요.', f_c_other: '지금은 옮길 수 없습니다. 잠시 뒤 다시 시도하세요.', f_n_wait_review: '검토하는 AI를 기다리기. 없어졌으면 다른 AI로 바꾸기', f_n_merge: '‘병합’을 누르기. 병합할 수 없으면 ‘틀림’을 눌러 반려하기', f_n_merge_or_send_back: '‘병합’ 또는 ‘틀림’을 눌러 반려하기', f_n_finish_cell: '지금 있는 칸을 먼저 끝내기', f_back_warn: '반려한 작업의 코드는 옮기지 않아 다시 써야 합니다.', f_choose: '한 명 고르기', f_kept: '기록했습니다. “{b}”의 폴더에서 만듭니다', f_kept_some: '기록했습니다. “{b}”의 폴더에서 만듭니다. 목록에 있던 작업은 다른 AI가 다시 맡게 하세요.', f_not_there: '다음 작업의 코드는 “{b}”의 폴더에 없습니다. 다른 AI가 다시 맡아야 합니다: {names}', f_loose_unread: '아무도 검토하지 않은 커밋이 있는지 읽지 못했습니다', f_dirty_unread: '“{a}”의 폴더에 커밋하지 않은 변경이 있는지 읽지 못했습니다. 있어도 옮기지 않습니다', f_h_redo: '옮기지 않거나 다시 해야 하는 것', f_h_note: '유의할 것', f_all: '모두 보기', f_archived: '“{name}”은(는) 보관되었습니다. ‘폴더 바꾸기’를 눌러 다른 AI를 고르세요.', f_old_copies: '다음 작업의 AI는 아직 예전 폴더의 사본을 쓰고 있습니다. 다른 AI가 다시 맡게 하세요: {names}', f_more: '외 {n}개', f_need: '먼저 ‘누구의 폴더에서 만들지’에서 고르세요.', f_e_read: '이 프로젝트를 어디서 만드는지 읽지 못했습니다', f_e_net: 'AIB에 연결되지 않았습니다. 다시 눌러도 두 번 하지 않습니다', f_e_page: '이 페이지에서는 할 수 없습니다. 이 컴퓨터의 AIB에서 여세요' },
  };
  const lang = (() => { try { const v = localStorage.getItem('aib.ws.lang'); if (/^(zh-TW|en|ja|ko)$/.test(v)) return v; } catch (e) { /* 讀不到就看瀏覽器 */ } const l = String((navigator.languages && navigator.languages[0]) || navigator.language || '').toLowerCase(); return /^zh/.test(l) ? 'zh-TW' : /^ja/.test(l) ? 'ja' : /^ko/.test(l) ? 'ko' : /^en/.test(l) ? 'en' : 'zh-TW'; })();
  const W = W_ALL[lang];
  const $ = (id) => document.getElementById(id);
  const fill = (t, o) => String(t).replace(/\{(\w+)\}/g, (m, k) => (k in o ? String(o[k]) : m));
  const newKey = () => {
    if (crypto.randomUUID) return crypto.randomUUID();
    const b = new Uint8Array(16); crypto.getRandomValues(b);
    return Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('');
  };
  const arr = (v) => (Array.isArray(v) ? v : []);
  function el(tag, cls, text) { const e = document.createElement(tag); if (cls) e.className = cls; if (text !== undefined) e.textContent = text; return e; }
  function btn(text, fn, cls) { const b = el('button', 'k' + (cls ? ' ' + cls : ''), text); b.type = 'button'; b.disabled = S.acting; b.addEventListener('click', fn); return b; }
  function token() { try { return sessionStorage.getItem(KEY) || ''; } catch (e) { return ''; } }
  async function call(method, path, body) {
    const t = token();
    if (!t) return { ok: false, status: 401, code: 'no_credential', body: {} };
    const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
    const h = tabH({ Accept: 'application/json', Authorization: 'Bearer ' + t });
    const init = { method, headers: h, cache: 'no-store', credentials: 'omit' };
    if (body !== undefined) { h['Content-Type'] = 'application/json'; init.body = JSON.stringify(body); }
    let r;
    try { r = await fetch(path, init); } catch (e) { return { ok: false, status: 0, code: 'offline', body: {} }; }
    let j = null;
    try { j = await r.json(); } catch (e) { j = null; }
    const o = j && typeof j === 'object' ? j : {};
    return { ok: r.ok, status: r.status, code: typeof o.code === 'string' ? o.code : '', body: o };
  }

  // got:AIB 說做在哪;to:選的那一位;win:換過去會怎樣(AIB 算的);open:正在換
  const S = { id: '', got: null, names: {}, items: [], to: '', win: null, open: false, full: false, cut: false, again: false, acting: false, pending: null, note: '', good: false };
  const base = () => '/api/v1/dev-flow/projects/' + encodeURIComponent(S.id);
  // 名字:名單上的;封存的不在名單上,用 AIB 記的那個;都沒有就寫短碼,不留空格
  const nameOf = (seat) => { const o = S.got && S.got.owner; return S.names[seat] || (o && o.seat === seat && o.name ? String(o.name) : '') || String(seat || '').replace(/^[a-z]+_/, '').slice(0, 5); };
  // 先寫 5 個,其餘寫「還有幾項」,下面有一顆「全部列出來」(afb95:按之前要看的不能看不到)
  const FEW = 5;
  function few(list) {
    if (S.full || list.length <= FEW) return list;
    S.cut = true;
    return list.slice(0, FEW).concat([fill(W.f_more, { n: list.length - FEW })]);
  }
  const listed = (v) => few(arr(v).map(String)).join('、');
  const itemOf = (id) => { const x = S.items.find((y) => y.id === id); return x ? String(x.name || '') : String(id || ''); };
  function say(text, good) { S.note = text; S.good = !!good; draw(); }

  // 正在讀的時候再叫一次:讀完再讀一遍,等的人等到最後那一遍
  let reading = null;
  function load() {
    if (document.hidden || !S.id) return Promise.resolve(); // 藏起來不讀不畫
    S.again = true;
    if (!reading) reading = (async () => { try { while (S.again && S.id && !document.hidden) { S.again = false; await readOnce(); } } finally { reading = null; } })();
    return reading;
  }
  async function readOnce() {
    const id = S.id;
    const f = await call('GET', base() + '/folder');
    const i = await call('GET', base() + '/items');
    const s = await call('GET', '/api/v1/seats');
    if (id !== S.id) return; // 讀的時候換了專案
    S.got = f.ok && Array.isArray(f.body.choices) ? f.body : null;
    S.items = i.ok ? arr(i.body.items) : [];
    S.names = {};
    for (const x of s.ok ? arr(s.body.seats) : []) if (x && typeof x.seat_id === 'string') S.names[x.seat_id] = window.dfSeat(x);
    if (!S.got) S.note = W.f_e_read; else if (S.note === W.f_e_read) S.note = ''; // 讀到了,那句舊的收掉
    const all = others();
    if (all.includes(S.to)) {
      if (S.win && S.win.can !== true) await ask(S.to); else draw(); // 剛才不能換的(例:那位在忙),再問一次
      return;
    }
    S.to = ''; S.win = null;
    // 只有一位可選才先選好;兩位以上等真人選
    if (S.got && !S.got.owner && all.length === 1) await ask(all[0]); else draw();
  }
  // 可以選的:現在那一位不列
  function others() { const g = S.got; return g ? arr(g.choices).filter((s) => !g.owner || s !== g.owner.seat) : []; }

  async function ask(to) {
    const id = S.id;
    S.to = to; S.win = null; S.full = false; S.note = ''; draw();
    if (!to) return;
    const r = await call('GET', base() + '/folder?to=' + encodeURIComponent(to));
    if (S.to !== to || S.id !== id) return; // 又選了別位、換了專案
    if (!r.ok) { S.to = ''; say(W.f_e_read); return; } // 選單回到「選一位」,才能再選同一位
    S.win = r.body; draw();
  }

  // 不能換的原因:照 AIB 的代號寫;不認得的代號寫 f_c_other,不露代號(R23)
  function whyNot(v, to, whole) {
    const code = String(v.code || ''), k = code === 'folder_not_read' ? 'f_unread' : code === 'list_changed' && v.brought === true ? 'f_c_brought' : 'f_c_' + code;
    const t = Object.prototype.hasOwnProperty.call(W, k) ? W[k] : W.f_c_other;
    return fill(t, { name: nameOf(v.seat), b: nameOf(to), files: whole ? arr(v.files).map(String).join('、') : listed(v.files) });
  }
  // 先收掉的那幾項:每一項自己的下一步
  function stuck(v) {
    const out = few(arr(v.tasks).map((x) => itemOf(x.item) + (x.next === 'finish_cell' && x.kind ? ' · ' + window.dfCell(x) : '') + ' · ' + (W['f_n_' + x.next] || W.f_n_finish_cell))); // 停在哪一格寫出來(18992)
    if (arr(v.tasks).some((x) => x.next === 'merge' || x.next === 'merge_or_send_back')) out.push(W.f_back_warn);
    return out;
  }
  // 確認窗分三段(r12c 第 6 節的順序):換到哪、帶幾項;不會過去、要重來的;知道一下。空的那一段不寫
  function parts(v) {
    const a = nameOf(v.from), b = nameOf(v.to), first = v.way === 'first', bring = v.way === 'bring';
    const top = [], redo = [], note = [];
    const names = (f) => listed(arr(v.leave).filter(f).map((x) => itemOf(x.item)));
    const put = (to, word, list) => { if (list) to.push(fill(word, { b, names: list })); };
    if (bring && v.merged) top.push(fill(W.f_done, { n: v.merged }));
    if (v.way === 'behind') redo.push(v.why === 'old_folder_unread' ? W.f_behind_gone : W.f_behind);
    if (v.not_committed === true) redo.push(fill(W.f_dirty, { a }));
    else if (bring && v.not_committed !== false) redo.push(fill(W.f_dirty_unread, { a })); // 讀不到要說,不當作沒有
    if (first) put(redo, W.f_not_there, names(() => true));
    else {
      put(redo, W.f_leave, names((x) => !x.back && !x.aside));
      put(redo, W.f_back, names((x) => x.back && !x.aside));
      put(redo, W.f_aside, names((x) => x.aside));
    }
    if (bring && typeof v.of_no_task !== 'number') note.push(W.f_loose_unread);
    else if (bring && v.of_no_task) note.push(fill(W.f_loose, { n: v.of_no_task }));
    put(note, W.f_push.replace('{files}', '{names}'), listed(v.on_push));
    put(note, W.f_also, listed(v.also));
    if (!first) note.push(W.f_keep);
    return [[first ? fill(W.f_first, { b }) : fill(W.f_from_to, { a, b }), top], [W.f_h_redo, redo], [W.f_h_note, note]].filter((p, i) => !i || p[1].length);
  }

  // 一次動作:每次新鑰匙;連不上之後同一件事再按,送同一把
  async function act(body) {
    if (S.acting) return null;
    const sig = JSON.stringify(body), key = S.pending && S.pending.sig === sig ? S.pending.key : newKey();
    S.pending = { sig, key };
    S.acting = true; draw();
    let r;
    try { r = await call('POST', '/api/v1/act', Object.assign({}, body, { idem_key: key })); } finally { S.acting = false; }
    if (r.code !== 'offline') S.pending = null;
    return r;
  }
  async function move() {
    const v = S.win, to = S.to;
    if (!v || v.can !== true) return false;
    const r = await act({ type: 'dev_flow_project_folder', project: S.id, to, list_sha256: v.list_sha256 });
    if (!r) return false;
    if (r.ok) {
      S.win = null; S.open = false; S.to = ''; await load();
      document.dispatchEvent(new CustomEvent('dfw:did')); // 換了夾:等你的清單重讀
      const some = r.body.let_go > 0;
      say(v.way === 'first' ? fill(some ? W.f_kept_some : W.f_kept, { b: nameOf(to) }) : some ? W.f_moved : W.f_moved_all, true);
      return true;
    }
    if (r.code === 'offline') { say(W.f_e_net); return false; }
    if (r.status === 403) { say(W.f_e_page); return false; }
    const why = r.status === 409 ? whyNot(r.body, to, true) : W.f_c_other;
    await ask(to); say(why); // 名單再讀一次,原因留著
    return false;
  }
  async function restart(seat) {
    const r = await act({ type: 'seat_restart', seat_id: seat });
    if (r && !r.ok) { say(r.code === 'offline' ? W.f_e_net : W.f_c_other); return; }
    load();
  }

  // 組隊要開寫的 AI 之前問:{ owner } 或 { word: 下一步 }。還沒記的專案,選好的那一位在這裡記下來
  async function ready() {
    const seen = S.win && S.win.can === true ? S.win.list_sha256 : ''; // 畫面上那一份,真人看過的
    await load();
    const g = S.got;
    if (!g) return { owner: '', word: W.f_e_read };
    if (g.owner) return g.owner.runs ? { owner: g.owner.seat, word: '' } : { owner: '', word: fill(g.owner.archived ? W.f_archived : g.owner.there ? W.f_stopped : W.f_gone, { name: nameOf(g.owner.seat) }) };
    if (!S.to) return { owner: '', word: others().length ? S.note || W.f_need : g.merged ? W.f_unread : W.f_none }; // 兩位以上沒選過:請真人選,不替他選
    const to = S.to;
    await ask(to);
    if (!S.win || S.win.can !== true) return { owner: '', word: S.win ? [whyNot(S.win, to, true)].concat(stuck(S.win)).join(' ') : S.note || W.f_need };
    if (arr(S.win.leave).length && S.win.list_sha256 !== seen) return { owner: '', word: W.f_c_list_changed }; // 有要重新領的、又不是剛才那一份:先請真人看過(afb95)
    if (!await move()) return { owner: '', word: S.note || W.f_need };
    const now = S.got && S.got.owner;
    return now && now.runs ? { owner: now.seat, word: '' } : { owner: '', word: fill(W.f_stopped, { name: nameOf(to) }) };
  }

  function pickRow(all, first) {
    const row = el('div', 'dfline dfcoll'), sel = el('select', 'dfsel');
    sel.setAttribute('aria-label', first ? W.f_head : W.f_to);
    const none = el('option', '', first ? W.f_choose : W.f_to); none.value = ''; none.selected = !S.to; sel.appendChild(none);
    for (const s of all) { const o = el('option', '', nameOf(s)); o.value = s; o.selected = s === S.to; sel.appendChild(o); }
    sel.disabled = S.acting;
    sel.addEventListener('change', () => ask(sel.value));
    row.appendChild(sel);
    return row;
  }
  function allBtn(box) {
    if (!S.cut) return;
    const bar = el('div', 'dfbtns'); bar.appendChild(btn(W.f_all, () => { S.full = true; draw(); })); box.appendChild(bar);
    S.cut = false;
  }
  function windowBox(v, to) {
    const box = el('div', 'dfit dffold');
    if (v.can !== true) {
      box.appendChild(el('p', 'dfwarn', whyNot(v, to)));
      const ul = el('ul', 'dfrows'); for (const t of stuck(v)) ul.appendChild(el('li', 'dfempty', t));
      if (ul.childNodes.length) box.appendChild(ul);
      return box;
    }
    for (const [head, rows] of parts(v)) { box.appendChild(el('h3', 'dfh3', head)); for (const t of rows) box.appendChild(el('p', 'dfempty', t)); }
    allBtn(box); // 先看得到全部,再按(afb95)
    const bar = el('div', 'dfbtns');
    bar.appendChild(btn(v.way === 'first' ? W.f_pick : W.f_go, move, 'g'));
    if (v.way !== 'first') bar.appendChild(btn(W.f_no, () => { S.open = false; S.win = null; S.to = ''; draw(); }));
    box.appendChild(bar);
    return box;
  }
  function draw() {
    const g = S.got, box = $('dfPlaceBody');
    S.cut = false;
    $('dfPlace').hidden = !S.id || (!g && !S.note);
    box.textContent = '';
    if (g) {
      const o = g.owner, all = others();
      if (o) {
        const name = nameOf(o.seat), row = el('div', 'dfline dfcoll');
        row.appendChild(el('span', 'dfnm', fill(o.there ? W.f_in : W.f_gone, { name })));
        if (o.archived) row.appendChild(el('span', 'dfat', fill(W.f_archived, { name }))); // 封存的不能再啟動,不給那顆
        else if (o.there && !o.runs) { row.appendChild(el('span', 'dfat', fill(W.f_stopped, { name }))); row.appendChild(btn(W.f_restart, () => restart(o.seat))); }
        if (!S.open) row.appendChild(btn(W.f_change, () => { S.open = true; S.note = ''; draw(); }));
        box.appendChild(row);
        if (arr(g.old_copies).length) box.appendChild(el('p', 'dfempty', fill(W.f_old_copies, { names: listed(arr(g.old_copies).map(itemOf)) })));
        if (S.open && !all.length) box.appendChild(el('p', 'dfempty', W.f_none));
      } else if (!all.length) box.appendChild(el('p', 'dfempty', g.merged ? W.f_unread : W.f_none));
      if (all.length && (!o || S.open)) box.appendChild(pickRow(all, !o));
      if (S.win && S.to) box.appendChild(windowBox(S.win, S.to));
    }
    allBtn(box);
    if (S.note) box.appendChild(el('p', 'dfmsg' + (S.good ? ' ok' : ''), S.note));
  }

  document.addEventListener('dfw:open', (ev) => {
    Object.assign(S, { id: String((ev.detail && ev.detail.id) || ''), got: null, items: [], to: '', win: null, open: false, pending: null, note: '' });
    $('dfPlace').hidden = true;
    load();
  });
  document.addEventListener('dfw:close', () => { S.id = ''; S.got = null; S.win = null; $('dfPlace').hidden = true; });
  document.addEventListener('dfw:event', (ev) => {
    const blk = String(ev.detail || '');
    if (!S.id || !/^data:/m.test(blk)) return;
    if (EV_READ.some((t) => blk.includes('"type":"' + t + '"'))) load();
  });
  document.addEventListener('visibilitychange', () => { if (!document.hidden) load(); });
  $('dfPlaceHead').textContent = W.f_head;
  window.dfFolder = { ready };
})();
