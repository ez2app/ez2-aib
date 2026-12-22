// r40 流程頁的六站接到能用(aib-專案與排程 12-23 乙線)。
// 做法:六站的動作只有一份,就是完整頁(dev-flow.html 和它的 dev-flow*.js):指紋、版次、同一把鑰匙重送、事件串流都在那裡。
//   這一支把完整頁的區塊放進這一頁的右邊,上面那一排站、左邊的樹、走到哪的圖照舊是 flow.js 畫的,兩邊的「看哪一站」互相跟著走。
// 這一支自己只補完整頁沒有的:
//   1. 一位能收整理的 AI 都沒有時,當場請一位(用現有的 seat_open);打好的字留著,不會不見。
//   2. 不能收整理的 AI(只讀的,沒有流程工具)選不到,旁邊寫原因。
//   3. 審查固定兩位:完整頁的組隊只有一位審的,第二位在這裡開。Grok、Copilot、Antigravity 不能選來審,旁邊寫原因。
//   4. 每一站上面一行「下一步」:要本人做的事(確認草稿、確認怎麼試…)不必自己找。
//   5. 排隊中的 AI 照實說,不算開好。
// 規矩:只用 /api/v1(R14);不輪詢(R2、R15),只聽完整頁轉來的事件(dfw:event)、自己做完事、回到前景時才重讀,藏起來不讀不畫;
//   人和 AI 的字只走 textContent;對某一位 AI 做事,名字、席碼、送出去的 seat_id 都取自同一列 GET /api/v1/seats。
/* global r40flow, r40talk, demo:writable, cur:writable, pg:writable, stn:writable, V, N, SUB, T, ALL, UP, TASKS, OPEN, R, DISC, walk, leaves, el, sec, btn, acts, card, one, table, dim, flowV, BOOKS, lives, find, newOne, now, nav:writable, draw:writable, open1:writable, side, flows, state */
(function () {
  'use strict';
  const FL = window.r40flow, KEY = 'aib.page_credential', HOLD = 'aib.r40.flow.first', D = '/api/v1/dev-flow';
  const tok = () => { try { return sessionStorage.getItem(KEY) || ''; } catch (e) { return ''; } };
  // 四語(R22):鍵是中文原句
  const TR = {
    en: {
      '還有 {n} 個小項的「怎麼試」沒確認。確認之後 AI 就不能改它,最後照這一份試。': '“How to test” is not confirmed for {n} items. Once you confirm it, no AI can change it, and the final check follows it.',
      '選好做在誰的資料夾、誰寫、誰審,存成新版本。': 'Choose whose folder to work in, who writes and who reviews, and save it as a new version.',
      '隊伍存好了。看過沒問題,就按「同意,開始做」。': 'The team is saved. If it looks right, agree to start.',
      '還有 {n} 個任務不到兩位審查。在下面開第二位。': '{n} tasks have fewer than two reviewers. Open the second one below.',
      '還有 {n} 個任務不到兩位審查。按「{b}」,只會開還沒開的那一位。': '{n} tasks have fewer than two reviewers. Press “{b}”; it opens only the one that is not open yet.',
      '沒有事等你,但有 {n} 位 AI 在排隊,還沒開始。停掉一位別的 AI,它才會動。': 'Nothing waits for you, but {n} AIs are in the queue and have not started. They move when another AI stops.',
      '兩位審查都選好了,還有人在排隊:{n}': 'Both reviewers are chosen; some are still in the queue: {n}',
      '停著,不會回話': 'stopped, so it will not answer',
      '已經不在了': 'it is gone',
      '找不到這張人格卡,重新整理再選一次': 'this persona card was not found; reload and choose again',
      '這張人格卡封存了,換一張': 'this persona card is archived; choose another',
      '同時能開的位子和排隊都滿了,先停掉一位': 'every place and the queue are full; stop one first',
      '那一位沒有開著': 'that one is not open',
      '原因 AIB 沒說清楚': 'AIB did not say clearly why',
      '給回報問題用的代號': 'Code for reporting a problem',
      '先選一張人格卡': 'choose a persona card first',
      '讀不到它用哪一組算力,到它的頭像看。': 'Could not read which account it runs on; look at its avatar.',
      '主帳號': 'main account',
      '它用的是 API Key「{n}」,照用量算錢。': 'It runs on the API key “{n}”, which is paid by use.',
      '它用的是「{n}」的訂閱額度。': 'It runs on the subscription of “{n}”.',
      '草稿確認好了,{b} 正在做事;拆好這裡會自己更新。': 'The draft is confirmed and {b} is at work; this page updates by itself when the tasks are there.',
      '草稿確認好了,{b} 還沒開始拆。等一下還是沒動,就按「再請它拆」。': 'The draft is confirmed, but {b} has not started breaking it down. If nothing happens in a moment, ask it again.',
      '草稿確認好了,可是負責拆解的 {b} 沒在跑,不會動。先再啟動它,或在下面換一位。': 'The draft is confirmed, but {b}, who breaks it down, is not running. Start it again, or choose another below.',
      '確認草稿': 'Confirm the draft',
      '再請它拆': 'Ask it again',
      '再啟動': 'Start it again',
      '(剛剛沒讀到,這是之前的)': '(could not be read just now; this is from before)',
      '已經再請它一次。': 'Asked again.',
      '沒有送出:{w}': 'Not sent: {w}',
      '正在再啟動 {n}…': 'Starting {n} again…',
      '再啟動好了:{n}': 'Started again: {n}',
      '沒有再啟動:{w}': 'Not started again: {w}',
      '人格卡': 'Persona card',
      'AI 都停著。再啟動一位,或在下面請一位,你打的字會留著。': 'Every AI is stopped. Start one again or invite one below; what you typed is kept.',
      '收整理的 {n} 停著,不會回話。再啟動它,或在右邊換一位。': '{n}, who keeps the notes, is stopped and will not answer. Start it again, or choose another on the right.',
      '把沒交成的再交一次': 'Give it the missing tasks again',
      '第一位審查沒有開成,第二位先不開。開好第一位再按下面這一顆。': 'The first reviewer was not opened, so the second waits. Open the first, then press the button below.',
      '讀不到人格卡,先用內建的那一張。': 'The persona cards could not be read, so the built-in one is used.',
      '這張人格卡剛改過,先到人格那裡重新整理,再請一次': 'this persona card was just changed; refresh the personas, then invite again',
      '有 {n} 個任務還沒有人寫。到那個任務的「組隊」指派誰寫、誰審。': 'Nobody writes {n} tasks yet. Name who writes and who reviews under Team on the task.', '指派誰寫': 'Name who writes',
      '每個任務都要兩位審過才算過。上面那一位之外,這裡再選一位。這台只有一家能審,換一張人格卡,看的角度比較不一樣。': 'Every task needs two reviewers. Besides the one above, choose another here. Only one brand can review on this computer; another persona card looks from another side.',
      'Windows 還沒有這種 AI 要的沙盒,這台開不了': 'Windows does not have the sandbox this AI needs yet, so it cannot be opened here',
      '這台少了沙盒要用的 bwrap 或 socat,先裝好': 'bwrap or socat, which the sandbox needs, is missing here; install it first',
      '這台沒有這種 AI 要的沙盒': 'this computer does not have the sandbox this AI needs',
      '有 {n} 件事等你,在「等你」那一段。': '{n} things wait for you, in the “For you” part.',
      '這台裝的版本還不能用': 'the version installed here cannot be used yet',
      'AI 開發流程外掛關著': 'The AI Dev Flow plugin is off',
      '專案的六站是這個外掛的功能。外掛關著時,這裡什麼都不會做,已經存好的專案都還在。': 'The six project stages belong to this plugin. While it is off nothing happens here; projects already saved are still there.',
      '按左下角「功能」,在「外掛」打開「AI 開發流程」,再回來這裡。': 'Press “Features” at the bottom left, turn on AI Dev Flow under “Plugins”, then come back here.',
      '開好了,再看一次': 'It is on, look again',
      '下一步': 'Next', '等你 {n}': '{n} for you', '看「{s}」': 'Look at “{s}”',
      '先請一位 AI 來談,談好了再整理成草稿。': 'First invite an AI to talk; when you are done, turn it into a draft.',
      '說清楚要做什麼、怎樣算做好;談好了就到「草稿」整理成一版。': 'Say what to make and what counts as done; then go to Draft and turn it into a version.',
      '按「整理成草稿」,把談好的存成一版。': 'Press “Make a draft” to save what was agreed as a version.',
      '看過第 {v} 版沒問題,就按「{b}」;要在跑 AIB 的那台電腦驗證是你本人。': 'If version {v} looks right, press “{b}”; you confirm it is you on the computer that runs AIB.',
      '去確認': 'Confirm them',
      '沒有事等你,AI 自己在走。': 'Nothing waits for you; the AIs carry on by themselves.',
      '全部做完了,可以在這裡回頭看、退回或清理。': 'Everything is done; look back, roll back or clean up here.',
      '誰來談': 'Who joins the talk', '第一位負責收整理,把談好的記到右邊。': 'The first one keeps the notes and records what is agreed on the right.', '要做什麼?先說一句': 'What should be made? Say one sentence first',
      '收整理': 'keeps the notes', '只能一起談,不能收整理:它是只讀的,沒有流程工具': 'can only join the talk, not keep notes: it is read-only and has no flow tools', '開始討論': 'Start the talk',
      '一位 AI 都還沒開。在這裡請一位就好,你打的字會留著。': 'No AI is open yet. Invite one here; what you typed is kept.', '開著的 AI 都是只讀的,不能收整理。再請一位能做事的,你打的字會留著。': 'The open AIs are all read-only and cannot keep notes. Invite one that can work; what you typed is kept.',
      '請 {b}': 'Invite {b}', '正在開 {b}…': 'Opening {b}…', '等你在跑 AIB 的那台電腦驗證…': 'Waiting for you to confirm on the computer that runs AIB…',
      '開好了:{n}': 'Open now: {n}', '{n} 在排隊,第 {k} 位(同時最多 {m} 位在跑)。停掉一位,它才會開始。': '{n} is in the queue, number {k} (at most {m} run at once). It starts when another one stops.',
      '{n} 開了,但沒有起來:{w}': '{n} was opened but did not start: {w}', '沒有開成:{w}': 'Not opened: {w}', '你先送的那句話:': 'What you said first:', '正在開始討論…': 'Starting the talk…', '先勾一位能收整理的 AI。': 'First tick an AI that can keep notes.',
      '沒有開始:{w}': 'Not started: {w}', '正在建專案…': 'Creating the project…', '那句話還沒送出去:{w}': 'That sentence was not sent: {w}', '再送一次': 'Send it again',
      '收整理的 {n} 是只讀的,記不下整理。在右邊換一位能做事的。': '{n}, who keeps the notes, is read-only and cannot record them. Choose another one on the right that can work.', '收整理的 {n} 已經不在了。在右邊換一位。': '{n}, who kept the notes, is gone. Choose another one on the right.',
      '這台還沒裝它的程式': 'its program is not installed here', '這台還沒登入它': 'not signed in on this computer', '這台電腦還沒允許從網頁開能做事的 AI': 'this computer does not yet allow AIs that can work to be opened from the page', '這台還沒設定好它': 'not set up on this computer', '現在不能開': 'cannot be opened now', '這個版本還不支援': 'not supported in this version',
      '連不上 AIB': 'cannot reach AIB', '你沒有同意,或時間過了': 'you did not agree, or the time ran out', '這台電腦不能確認是你本人': 'this computer cannot confirm that it is you', '這個品牌的帳號都到上限了': 'every account of this brand is at its limit', 'AIB 沒有收:{c}': 'AIB did not take it: {c}', '原因 AIB 沒說': 'AIB gave no reason',
      '第二位審查': 'Second reviewer', '每個任務都要兩位審過才算過。上面那一位之外,這裡再選一位;換不同品牌,比較不會漏看同一個地方。': 'Every task needs two reviewers. Besides the one above, choose another here; a different brand is less likely to miss the same thing.',
      '品牌': 'Brand', '人格': 'Persona', '同意,開始做': 'Agree and start', '按「同意,開始做」時一起開這一位': 'Open this one too when I agree to start', '現在開這一位': 'Open this one now', '審查的兩位都到齊了:{n}': 'Both reviewers are here: {n}', '現在有 {n} 位審查,還差 {k} 位。': '{n} reviewers now, {k} more needed.',
      '先按上面的「同意,開始做」,第一位審查開好後再開這一位。': 'Agree to start above first; open this one after the first reviewer is open.', '正在把任務交給 {n}…': 'Giving the tasks to {n}…', '{n} 會一起審,{k} 個任務。': '{n} will review too, {k} tasks.', '{n} 開好了,但有 {k} 個任務沒交給它:{w}': '{n} is open, but {k} tasks were not given to it: {w}',
      '這一位沒有流程工具,交不出拆解,請換一位': 'It has no flow tool, so it cannot hand in a breakdown; choose another', '還交不出審查單,不能選來審': 'cannot hand in a review yet, so it cannot review', '還沒有任務可以審。': 'There is no task to review yet.',
      '{n} 在排隊,第 {k} 位,還沒有真的開始。停掉一位別的 AI,它才會動。': '{n} is in the queue, number {k}, and has not started. It moves when another AI stops.', '有 AI 在排隊': 'An AI is in the queue',
      '你要試的': 'For you to try', '小項': 'Item', '照這個試': 'How to try it', '現在': 'Now', '去試': 'Try it', '等你試': 'waits for you to try', '做好了': 'done', '還沒做完': 'not finished', '等你叫的時候再試;一次一項': 'one at a time, when it says it waits for you',
      '這一項能做的事': 'What you can do with this item', '照哪一種做': 'Which way of working', '改規章、換一種': 'Change the rules, or choose another', '點一步,到「流程規章」看它要做什麼、要守什麼': 'Press a step to see in Flow rules what it does and what it must keep to',
      '要改規章,先開一個專案;這裡先給你看現在有哪幾種。': 'To change the rules, create a project first; for now this shows the ones there are.', '流程規章': 'Flow rules', '{n} 步': '{n} steps', '讀不到這個專案的流程,重新整理再試一次。': 'Could not read this project\'s flow. Reload the page and try again.',
      '這位 AI': 'this AI',
      '輪到 {b},可是它停著,不會動。': 'It is {b}\'s turn, but it is stopped and will not move.',
      '一共有 {n} 位停著。': '{n} are stopped in all.',
      '有 {n} 個任務,寫的那一位已經收起來了,沒有人接著寫。到那個任務的「組隊」換一位。': 'The writer of {n} tasks was put away, so nobody goes on with them. Name another one under Team on that task.',
      '換一位寫': 'Name another writer',
      '有 {n} 個任務驗收過了,做好的東西還沒合回專案的資料夾。打開那個任務,按「合回」。': '{n} tasks are accepted, but the work is not yet merged into the project\'s folder. Open that task and press “Merge back”.',
      '去合回': 'Open it to merge',
      '草稿確認好了,{b} 在排隊,輪到它才會開始拆。停掉一位別的 AI,它才會動。': 'The draft is confirmed. {b} is in the queue and starts breaking it down when its turn comes, once another AI stops.',
      '再啟動之後,它也會接著做「{p}」沒做完的事。': 'Once started it also goes on with what it left unfinished in “{p}”.',
      '下面這一份是照舊的草稿拆的,不能拿來開工。等它照新的草稿拆好,這裡會自己更新。': 'What is below was made from the older draft and work cannot start from it. This updates by itself once the new draft is broken down.',
      '草稿改過了,要等 AI 照新的草稿重新拆好': 'the draft has changed; an AI has to break the new one down first',
      '換一位來收整理': 'Choose another one to keep the notes',
      '換一位來拆解': 'Choose another one to break it down',
      '選一位': 'Choose one',
      '換這一位': 'Use this one',
      '不在這個討論裡的也可以選,換了就會加進來,看得到前面談過的。': 'One that is not in this talk can be chosen too: it joins and can read what was said before.',
      '沒有開著又能做事的 AI。先在下面請一位。': 'No open AI can do this. Invite one below first.',
      '換好了:{n}': 'Changed to {n}',
      '換好了:{n}。已經請它拆了。': 'Changed to {n}, and it was asked to break the draft down.',
      '沒有換成:{w}': 'Not changed: {w}',
      '它之前的對話接不回去了,換一位': 'its earlier conversation cannot be resumed; use another one',
      '它的程式起不來': 'its program does not start',
      '它的資料夾現在不能用': 'its folder cannot be used now',
      '它的資料夾已經有別的 AI 在寫,先停掉那一位': 'another AI already writes in its folder; stop that one first',
      '它正在起來,等一下再看': 'it is starting; look again in a moment',
      '它的程式版本或設定現在不能用,到它的頭像看': 'its program version or settings cannot be used now; see its avatar',
      '已經收起來了,換一位': 'it was put away; use another one',
      '{n} 起來了,正在排隊,第 {k} 位。': '{n} was started and is in the queue, number {k}.',
    },
    ja: {
      '還有 {n} 個小項的「怎麼試」沒確認。確認之後 AI 就不能改它,最後照這一份試。': '「試し方」がまだ確認されていない小項目が {n} 件あります。確認すると AI は変更できなくなり、最後はこの内容で試します。',
      '選好做在誰的資料夾、誰寫、誰審,存成新版本。': 'どのフォルダーで作業するか、誰が書き誰がレビューするかを選び、新しい版として保存します。',
      '隊伍存好了。看過沒問題,就按「同意,開始做」。': 'チームは保存済みです。問題がなければ同意して始めます。',
      '還有 {n} 個任務不到兩位審查。在下面開第二位。': 'レビュー役が 2 人に満たないタスクが {n} 件あります。下で 2 人目を開いてください。',
      '還有 {n} 個任務不到兩位審查。按「{b}」,只會開還沒開的那一位。': 'レビュー役が 2 人に満たないタスクが {n} 件あります。「{b}」を押すと、まだ開いていない人だけを開きます。',
      '沒有事等你,但有 {n} 位 AI 在排隊,還沒開始。停掉一位別的 AI,它才會動。': 'あなたを待っていることはありませんが、AI {n} 人が順番待ちで、まだ始まっていません。ほかの AI が止まると動きます。',
      '兩位審查都選好了,還有人在排隊:{n}': 'レビュー役 2 人は決まりましたが、順番待ちがいます:{n}',
      '停著,不會回話': '止まっているため、返事はありません',
      '已經不在了': 'もういません',
      '找不到這張人格卡,重新整理再選一次': 'このペルソナカードが見つかりません。読み込み直して選び直してください',
      '這張人格卡封存了,換一張': 'このペルソナカードは保管済みです。別のものを選んでください',
      '同時能開的位子和排隊都滿了,先停掉一位': '同時に動ける枠も順番待ちもいっぱいです。先に 1 人止めてください',
      '那一位沒有開著': 'その AI は開いていません',
      '原因 AIB 沒說清楚': '理由は AIB からはっきり示されていません',
      '給回報問題用的代號': '問題を報告するときの番号',
      '先選一張人格卡': '先にペルソナカードを選んでください',
      '讀不到它用哪一組算力,到它的頭像看。': 'どのアカウントで動いているか読めません。アイコンで確認してください。',
      '主帳號': 'メインのアカウント',
      '它用的是 API Key「{n}」,照用量算錢。': 'API キー「{n}」で動きます。使った分だけ料金がかかります。',
      '它用的是「{n}」的訂閱額度。': '「{n}」のサブスクリプションの枠で動きます。',
      '草稿確認好了,{b} 正在做事;拆好這裡會自己更新。': '下書きは確認済みです。{b} が作業中で、分け終わるとここは自動で更新されます。',
      '草稿確認好了,{b} 還沒開始拆。等一下還是沒動,就按「再請它拆」。': '下書きは確認済みですが、{b} はまだ分け始めていません。しばらく動かなければ「もう一度頼む」を押してください。',
      '草稿確認好了,可是負責拆解的 {b} 沒在跑,不會動。先再啟動它,或在下面換一位。': '下書きは確認済みですが、分解担当の {b} は動いていません。もう一度起動するか、下で別の AI に替えてください。',
      '確認草稿': '下書きを確認',
      '再請它拆': 'もう一度頼む',
      '再啟動': 'もう一度起動',
      '(剛剛沒讀到,這是之前的)': '(いま読めなかったため、前の内容です)',
      '已經再請它一次。': 'もう一度頼みました。',
      '沒有送出:{w}': '送れませんでした:{w}',
      '正在再啟動 {n}…': '{n} をもう一度起動しています…',
      '再啟動好了:{n}': 'もう一度起動しました:{n}',
      '沒有再啟動:{w}': 'もう一度起動できませんでした:{w}',
      '人格卡': 'ペルソナカード',
      'AI 都停著。再啟動一位,或在下面請一位,你打的字會留著。': 'AI はすべて止まっています。もう一度起動するか、下で 1 人呼んでください。入力した文は残ります。',
      '收整理的 {n} 停著,不會回話。再啟動它,或在右邊換一位。': 'まとめ役の {n} は止まっていて返事をしません。もう一度起動するか、右で別の AI に替えてください。',
      '把沒交成的再交一次': '渡せなかった分をもう一度渡す',
      '第一位審查沒有開成,第二位先不開。開好第一位再按下面這一顆。': '1 人目のレビュー役が開けなかったため、2 人目はまだ開きません。1 人目を開いてから下のボタンを押してください。',
      '讀不到人格卡,先用內建的那一張。': 'ペルソナカードを読めないため、内蔵のものを使います。',
      '這張人格卡剛改過,先到人格那裡重新整理,再請一次': 'このペルソナカードは変更されたばかりです。ペルソナを読み込み直してから、もう一度呼んでください',
      '有 {n} 個任務還沒有人寫。到那個任務的「組隊」指派誰寫、誰審。': '書き手のいないタスクが {n} 件あります。そのタスクの「チーム」で、書く人とレビューする人を指定してください。', '指派誰寫': '書き手を指定',
      '每個任務都要兩位審過才算過。上面那一位之外,這裡再選一位。這台只有一家能審,換一張人格卡,看的角度比較不一樣。': 'どのタスクも 2 人のレビューが必要です。上の 1 人に加えて、ここでもう 1 人選びます。このパソコンでレビューできるブランドは 1 つだけなので、別のペルソナカードにすると見る角度が変わります。',
      'Windows 還沒有這種 AI 要的沙盒,這台開不了': 'Windows にはこの AI に必要なサンドボックスがまだないため、ここでは開けません',
      '這台少了沙盒要用的 bwrap 或 socat,先裝好': 'サンドボックスに必要な bwrap か socat が入っていません。先に入れてください',
      '這台沒有這種 AI 要的沙盒': 'このパソコンにはこの AI に必要なサンドボックスがありません',
      '有 {n} 件事等你,在「等你」那一段。': 'あなたを待っていることが {n} 件あります。「あなた待ち」にあります。',
      '這台裝的版本還不能用': '入っているバージョンはまだ使えません',
      'AI 開發流程外掛關著': 'AI 開発フローのプラグインはオフです',
      '專案的六站是這個外掛的功能。外掛關著時,這裡什麼都不會做,已經存好的專案都還在。': 'プロジェクトの 6 つの段階はこのプラグインの機能です。オフの間ここでは何も行いません。保存済みのプロジェクトは残っています。',
      '按左下角「功能」,在「外掛」打開「AI 開發流程」,再回來這裡。': '左下の「機能」を押し、「プラグイン」で AI 開発フローをオンにしてから、ここに戻ってください。',
      '開好了,再看一次': 'オンにしたので見直す',
      '下一步': '次にすること', '等你 {n}': 'あなた待ち {n}', '看「{s}」': '「{s}」を見る',
      '先請一位 AI 來談,談好了再整理成草稿。': 'まず AI を 1 人呼んで話し合い、まとまったら下書きにします。',
      '說清楚要做什麼、怎樣算做好;談好了就到「草稿」整理成一版。': '何を作るか、何をもって完成とするかを話し、まとまったら「下書き」で 1 版にします。',
      '按「整理成草稿」,把談好的存成一版。': '「下書きにまとめる」を押すと、決まったことが 1 版として保存されます。',
      '看過第 {v} 版沒問題,就按「{b}」;要在跑 AIB 的那台電腦驗證是你本人。': '第 {v} 版に問題がなければ「{b}」を押します。AIB が動いているパソコンで本人確認をします。',
      '去確認': '確認する',
      '沒有事等你,AI 自己在走。': 'あなたを待っていることはありません。AI が進めています。',
      '全部做完了,可以在這裡回頭看、退回或清理。': 'すべて完了しました。ここで見直し、取り消し、片付けができます。',
      '誰來談': '誰と話すか', '第一位負責收整理,把談好的記到右邊。': '最初の AI がまとめ役になり、決まったことを右に記録します。', '要做什麼?先說一句': '何を作りますか。まず一言どうぞ',
      '收整理': 'まとめ役', '只能一起談,不能收整理:它是只讀的,沒有流程工具': '話し合いだけ参加できます。読み取り専用でフローの道具がないため、まとめ役にはなれません', '開始討論': '話し合いを始める',
      '一位 AI 都還沒開。在這裡請一位就好,你打的字會留著。': 'まだ AI が開いていません。ここで 1 人呼べます。入力した文はそのまま残ります。', '開著的 AI 都是只讀的,不能收整理。再請一位能做事的,你打的字會留著。': '開いている AI はすべて読み取り専用で、まとめ役になれません。作業できる AI を呼んでください。入力した文は残ります。',
      '請 {b}': '{b} を呼ぶ', '正在開 {b}…': '{b} を開いています…', '等你在跑 AIB 的那台電腦驗證…': 'AIB が動いているパソコンでの本人確認を待っています…',
      '開好了:{n}': '開きました:{n}', '{n} 在排隊,第 {k} 位(同時最多 {m} 位在跑)。停掉一位,它才會開始。': '{n} は順番待ちの {k} 番目です(同時に動けるのは {m} 人まで)。ほかの AI が止まると始まります。',
      '{n} 開了,但沒有起來:{w}': '{n} は開きましたが、起動しませんでした:{w}', '沒有開成:{w}': '開けませんでした:{w}', '你先送的那句話:': '最初に言ったこと:', '正在開始討論…': '話し合いを始めています…', '先勾一位能收整理的 AI。': 'まとめ役になれる AI を選んでください。',
      '沒有開始:{w}': '始められませんでした:{w}', '正在建專案…': 'プロジェクトを作っています…', '那句話還沒送出去:{w}': 'その文はまだ送られていません:{w}', '再送一次': 'もう一度送る',
      '收整理的 {n} 是只讀的,記不下整理。在右邊換一位能做事的。': 'まとめ役の {n} は読み取り専用で記録できません。右で作業できる AI に替えてください。', '收整理的 {n} 已經不在了。在右邊換一位。': 'まとめ役だった {n} はもういません。右で別の AI に替えてください。',
      '這台還沒裝它的程式': 'このパソコンにプログラムが入っていません', '這台還沒登入它': 'このパソコンでログインしていません', '這台電腦還沒允許從網頁開能做事的 AI': 'このパソコンでは、作業できる AI をページから開くことがまだ許可されていません', '這台還沒設定好它': 'このパソコンでまだ設定されていません', '現在不能開': 'いまは開けません', '這個版本還不支援': 'この版ではまだ使えません',
      '連不上 AIB': 'AIB につながりません', '你沒有同意,或時間過了': '同意されなかったか、時間切れです', '這台電腦不能確認是你本人': 'このパソコンでは本人確認ができません', '這個品牌的帳號都到上限了': 'このブランドのアカウントはすべて上限です', 'AIB 沒有收:{c}': 'AIB が受け付けませんでした:{c}', '原因 AIB 沒說': '理由は AIB から示されていません',
      '第二位審查': '2 人目のレビュー', '每個任務都要兩位審過才算過。上面那一位之外,這裡再選一位;換不同品牌,比較不會漏看同一個地方。': 'どのタスクも 2 人のレビューが必要です。上の 1 人に加えて、ここでもう 1 人選びます。違うブランドのほうが同じ見落としをしにくくなります。',
      '品牌': 'ブランド', '人格': 'ペルソナ', '同意,開始做': '同意して始める', '按「同意,開始做」時一起開這一位': '同意して始めるときに、この AI も開く', '現在開這一位': 'いま開く', '審查的兩位都到齊了:{n}': 'レビュー役が 2 人そろいました:{n}', '現在有 {n} 位審查,還差 {k} 位。': 'レビュー役は {n} 人、あと {k} 人必要です。',
      '先按上面的「同意,開始做」,第一位審查開好後再開這一位。': '先に上で同意して始め、1 人目のレビュー役が開いてから開きます。', '正在把任務交給 {n}…': '{n} にタスクを渡しています…', '{n} 會一起審,{k} 個任務。': '{n} もレビューします。タスク {k} 件。', '{n} 開好了,但有 {k} 個任務沒交給它:{w}': '{n} は開きましたが、{k} 件のタスクを渡せませんでした:{w}',
      '這一位沒有流程工具,交不出拆解,請換一位': 'フローのツールがなく分解を提出できません。別の AI を選んでください', '還交不出審查單,不能選來審': 'まだレビュー票を出せないため選べません', '還沒有任務可以審。': 'レビューするタスクがまだありません。',
      '{n} 在排隊,第 {k} 位,還沒有真的開始。停掉一位別的 AI,它才會動。': '{n} は順番待ちの {k} 番目で、まだ始まっていません。ほかの AI が止まると動きます。', '有 AI 在排隊': '順番待ちの AI がいます',
      '你要試的': 'あなたが試すもの', '小項': '小項目', '照這個試': '試し方', '現在': 'いま', '去試': '試す', '等你試': 'あなたが試すのを待っています', '做好了': '完了', '還沒做完': 'まだ終わっていません', '等你叫的時候再試;一次一項': '待ちと出たものから 1 つずつ',
      '這一項能做的事': 'この項目でできること', '照哪一種做': '進め方', '改規章、換一種': '規則を変える、別のものにする', '點一步,到「流程規章」看它要做什麼、要守什麼': '段階を押すと、「フロー規則」ですることと守ることを見られます',
      '要改規章,先開一個專案;這裡先給你看現在有哪幾種。': '規則を変えるには先にプロジェクトを作ります。ここではいまある種類を見られます。', '流程規章': 'フロー規則', '{n} 步': '{n} 段階', '讀不到這個專案的流程,重新整理再試一次。': 'このプロジェクトのフローを読めません。ページを読み込み直してください。',
      '這位 AI': 'この AI',
      '輪到 {b},可是它停著,不會動。': '{b} の番ですが、止まっているので進みません。',
      '一共有 {n} 位停著。': '全部で {n} 人が止まっています。',
      '有 {n} 個任務,寫的那一位已經收起來了,沒有人接著寫。到那個任務的「組隊」換一位。': '書き手がもういないタスクが {n} 件あり、続きを書く AI がいません。そのタスクの「チーム」で別の AI を指定してください。',
      '換一位寫': '書き手を替える',
      '有 {n} 個任務驗收過了,做好的東西還沒合回專案的資料夾。打開那個任務,按「合回」。': '受け入れ済みのタスク {n} 件の成果が、まだプロジェクトのフォルダーにマージされていません。そのタスクを開いて「マージする」を押してください。',
      '去合回': '開いてマージする',
      '草稿確認好了,{b} 在排隊,輪到它才會開始拆。停掉一位別的 AI,它才會動。': '下書きは確認済みです。{b} は順番待ちで、ほかの AI が止まって番が来たら分け始めます。',
      '再啟動之後,它也會接著做「{p}」沒做完的事。': '起動すると、「{p}」のやり残しも続けます。',
      '下面這一份是照舊的草稿拆的,不能拿來開工。等它照新的草稿拆好,這裡會自己更新。': '下の内容は古い下書きから分けたもので、これでは作業を始められません。新しい下書きで分け終わると自動で更新されます。',
      '草稿改過了,要等 AI 照新的草稿重新拆好': '下書きが変わりました。AI が新しい下書きで分け直すまで待ってください',
      '換一位來收整理': 'まとめ役を替える',
      '換一位來拆解': '分解の担当を替える',
      '選一位': '1 人選ぶ',
      '換這一位': 'この AI に替える',
      '不在這個討論裡的也可以選,換了就會加進來,看得到前面談過的。': 'この話し合いにいない AI も選べます。替えると参加し、これまでの内容も読めます。',
      '沒有開著又能做事的 AI。先在下面請一位。': 'いま動いていて作業できる AI がいません。先に下で 1 人呼んでください。',
      '換好了:{n}': '{n} に替えました',
      '換好了:{n}。已經請它拆了。': '{n} に替え、分解を頼みました。',
      '沒有換成:{w}': '替えられませんでした:{w}',
      '它之前的對話接不回去了,換一位': '以前の会話を続けられません。別の AI に替えてください',
      '它的程式起不來': 'プログラムが起動しません',
      '它的資料夾現在不能用': 'フォルダーがいま使えません',
      '它的資料夾已經有別的 AI 在寫,先停掉那一位': 'そのフォルダーでは別の AI が書いています。先にそちらを止めてください',
      '它正在起來,等一下再看': '起動しているところです。少し待って見直してください',
      '它的程式版本或設定現在不能用,到它的頭像看': 'プログラムの版か設定がいま使えません。アイコンで確認してください',
      '已經收起來了,換一位': 'すでにしまわれています。別の AI に替えてください',
      '{n} 起來了,正在排隊,第 {k} 位。': '{n} を起動しました。順番待ちの {k} 番目です。',
    },
    ko: {
      '還有 {n} 個小項的「怎麼試」沒確認。確認之後 AI 就不能改它,最後照這一份試。': '“시험 방법”이 확인되지 않은 소항목이 {n}개 있습니다. 확인하면 AI가 바꿀 수 없고, 마지막에 이대로 시험합니다.',
      '選好做在誰的資料夾、誰寫、誰審,存成新版本。': '누구의 폴더에서 할지, 누가 쓰고 누가 검토할지 골라 새 버전으로 저장하세요.',
      '隊伍存好了。看過沒問題,就按「同意,開始做」。': '팀이 저장됐습니다. 문제가 없으면 동의하고 시작하세요.',
      '還有 {n} 個任務不到兩位審查。在下面開第二位。': '검토자가 두 명이 안 되는 작업이 {n}개 있습니다. 아래에서 두 번째 검토자를 여세요.',
      '還有 {n} 個任務不到兩位審查。按「{b}」,只會開還沒開的那一位。': '검토자가 두 명이 안 되는 작업이 {n}개 있습니다. “{b}”을(를) 누르면 아직 열리지 않은 검토자만 엽니다.',
      '沒有事等你,但有 {n} 位 AI 在排隊,還沒開始。停掉一位別的 AI,它才會動。': '당신을 기다리는 일은 없지만 AI {n}명이 대기 중이며 아직 시작하지 않았습니다. 다른 AI가 멈추면 움직입니다.',
      '兩位審查都選好了,還有人在排隊:{n}': '검토자 두 명을 정했지만 아직 대기 중인 AI가 있습니다: {n}',
      '停著,不會回話': '멈춰 있어 답하지 않습니다',
      '已經不在了': '이제 없습니다',
      '找不到這張人格卡,重新整理再選一次': '이 페르소나 카드를 찾지 못했습니다. 새로 고쳐 다시 고르세요',
      '這張人格卡封存了,換一張': '보관된 페르소나 카드입니다. 다른 카드를 고르세요',
      '同時能開的位子和排隊都滿了,先停掉一位': '동시에 열 수 있는 자리와 대기열이 모두 찼습니다. 먼저 하나를 멈추세요',
      '那一位沒有開著': '그 AI는 열려 있지 않습니다',
      '原因 AIB 沒說清楚': 'AIB가 이유를 분명히 알려 주지 않았습니다',
      '給回報問題用的代號': '문제를 알릴 때 쓰는 코드',
      '先選一張人格卡': '먼저 페르소나 카드를 고르세요',
      '讀不到它用哪一組算力,到它的頭像看。': '어느 계정으로 실행되는지 읽지 못했습니다. 아바타에서 확인하세요.',
      '主帳號': '기본 계정',
      '它用的是 API Key「{n}」,照用量算錢。': 'API 키 “{n}”로 실행되며 사용한 만큼 요금이 듭니다.',
      '它用的是「{n}」的訂閱額度。': '“{n}”의 구독 한도로 실행됩니다.',
      '草稿確認好了,{b} 正在做事;拆好這裡會自己更新。': '초안이 확인됐고 {b}이(가) 작업 중입니다. 나누기가 끝나면 이곳이 자동으로 바뀝니다.',
      '草稿確認好了,{b} 還沒開始拆。等一下還是沒動,就按「再請它拆」。': '초안은 확인됐지만 {b}이(가) 아직 나누기를 시작하지 않았습니다. 잠시 뒤에도 움직이지 않으면 “다시 부탁”을 누르세요.',
      '草稿確認好了,可是負責拆解的 {b} 沒在跑,不會動。先再啟動它,或在下面換一位。': '초안은 확인됐지만 분해를 맡은 {b}이(가) 실행 중이 아닙니다. 다시 시작하거나 아래에서 다른 AI로 바꾸세요.',
      '確認草稿': '초안 확인',
      '再請它拆': '다시 부탁',
      '再啟動': '다시 시작',
      '(剛剛沒讀到,這是之前的)': '(방금 읽지 못해 이전 내용입니다)',
      '已經再請它一次。': '다시 부탁했습니다.',
      '沒有送出:{w}': '보내지 못했습니다: {w}',
      '正在再啟動 {n}…': '{n} 다시 시작하는 중…',
      '再啟動好了:{n}': '다시 시작했습니다: {n}',
      '沒有再啟動:{w}': '다시 시작하지 못했습니다: {w}',
      '人格卡': '페르소나 카드',
      'AI 都停著。再啟動一位,或在下面請一位,你打的字會留著。': 'AI가 모두 멈춰 있습니다. 하나를 다시 시작하거나 아래에서 부르세요. 입력한 글은 남습니다.',
      '收整理的 {n} 停著,不會回話。再啟動它,或在右邊換一位。': '정리 담당 {n}이(가) 멈춰 있어 답하지 않습니다. 다시 시작하거나 오른쪽에서 다른 AI로 바꾸세요.',
      '把沒交成的再交一次': '넘기지 못한 작업 다시 넘기기',
      '第一位審查沒有開成,第二位先不開。開好第一位再按下面這一顆。': '첫 번째 검토자가 열리지 않아 두 번째는 열지 않았습니다. 첫 번째를 연 뒤 아래 버튼을 누르세요.',
      '讀不到人格卡,先用內建的那一張。': '페르소나 카드를 읽지 못해 내장 카드를 씁니다.',
      '這張人格卡剛改過,先到人格那裡重新整理,再請一次': '이 페르소나 카드가 방금 바뀌었습니다. 페르소나를 새로 고친 뒤 다시 부르세요',
      '有 {n} 個任務還沒有人寫。到那個任務的「組隊」指派誰寫、誰審。': '아직 쓰는 AI가 없는 작업이 {n}개 있습니다. 그 작업의 “팀”에서 쓰는 AI와 검토자를 지정하세요.', '指派誰寫': '쓰는 AI 지정',
      '每個任務都要兩位審過才算過。上面那一位之外,這裡再選一位。這台只有一家能審,換一張人格卡,看的角度比較不一樣。': '모든 작업은 두 명이 검토해야 통과합니다. 위의 한 명 외에 여기서 한 명 더 고르세요. 이 컴퓨터에서는 한 브랜드만 검토할 수 있으니 다른 페르소나 카드를 고르면 보는 각도가 달라집니다.',
      'Windows 還沒有這種 AI 要的沙盒,這台開不了': 'Windows에는 이 AI에 필요한 샌드박스가 아직 없어 여기서는 열 수 없습니다',
      '這台少了沙盒要用的 bwrap 或 socat,先裝好': '샌드박스에 필요한 bwrap 또는 socat이 없습니다. 먼저 설치하세요',
      '這台沒有這種 AI 要的沙盒': '이 컴퓨터에는 이 AI에 필요한 샌드박스가 없습니다',
      '有 {n} 件事等你,在「等你」那一段。': '당신을 기다리는 일이 {n}건 있습니다. “당신 대기”에 있습니다.',
      '這台裝的版本還不能用': '설치된 버전은 아직 쓸 수 없습니다',
      'AI 開發流程外掛關著': 'AI 개발 흐름 플러그인이 꺼져 있습니다',
      '專案的六站是這個外掛的功能。外掛關著時,這裡什麼都不會做,已經存好的專案都還在。': '프로젝트의 여섯 단계는 이 플러그인의 기능입니다. 꺼져 있는 동안 여기서는 아무 일도 하지 않으며, 저장된 프로젝트는 그대로 있습니다.',
      '按左下角「功能」,在「外掛」打開「AI 開發流程」,再回來這裡。': '왼쪽 아래 “기능”을 누르고 “플러그인”에서 AI 개발 흐름을 켠 뒤 여기로 돌아오세요.',
      '開好了,再看一次': '켰으니 다시 보기',
      '下一步': '다음 할 일', '等你 {n}': '당신 대기 {n}', '看「{s}」': '“{s}” 보기',
      '先請一位 AI 來談,談好了再整理成草稿。': '먼저 AI 한 명을 불러 이야기하고, 정리되면 초안으로 만드세요.',
      '說清楚要做什麼、怎樣算做好;談好了就到「草稿」整理成一版。': '무엇을 만들지, 무엇이 완성인지 이야기하고, 정리되면 “초안”에서 한 버전으로 만드세요.',
      '按「整理成草稿」,把談好的存成一版。': '“초안으로 정리”를 누르면 정한 내용이 한 버전으로 저장됩니다.',
      '看過第 {v} 版沒問題,就按「{b}」;要在跑 AIB 的那台電腦驗證是你本人。': '{v}번째 버전에 문제가 없으면 “{b}”를 누르세요. AIB가 실행되는 컴퓨터에서 본인 확인을 합니다.',
      '去確認': '확인하러 가기',
      '沒有事等你,AI 自己在走。': '당신을 기다리는 일이 없습니다. AI가 알아서 진행합니다.',
      '全部做完了,可以在這裡回頭看、退回或清理。': '모두 끝났습니다. 여기서 돌아보기, 되돌리기, 정리를 할 수 있습니다.',
      '誰來談': '누가 이야기할까요', '第一位負責收整理,把談好的記到右邊。': '첫 번째 AI가 정리를 맡아, 정한 내용을 오른쪽에 기록합니다.', '要做什麼?先說一句': '무엇을 만들까요? 먼저 한마디 하세요',
      '收整理': '정리 담당', '只能一起談,不能收整理:它是只讀的,沒有流程工具': '이야기에만 참여할 수 있습니다. 읽기 전용이라 흐름 도구가 없어 정리를 맡을 수 없습니다', '開始討論': '논의 시작',
      '一位 AI 都還沒開。在這裡請一位就好,你打的字會留著。': '아직 열린 AI가 없습니다. 여기서 한 명을 부르면 됩니다. 입력한 글은 그대로 남습니다.', '開著的 AI 都是只讀的,不能收整理。再請一位能做事的,你打的字會留著。': '열린 AI가 모두 읽기 전용이라 정리를 맡을 수 없습니다. 작업할 수 있는 AI를 부르세요. 입력한 글은 남습니다.',
      '請 {b}': '{b} 부르기', '正在開 {b}…': '{b} 여는 중…', '等你在跑 AIB 的那台電腦驗證…': 'AIB가 실행되는 컴퓨터에서 확인하기를 기다립니다…',
      '開好了:{n}': '열렸습니다: {n}', '{n} 在排隊,第 {k} 位(同時最多 {m} 位在跑)。停掉一位,它才會開始。': '{n}은(는) 대기열 {k}번째입니다(동시에 최대 {m}명 실행). 다른 AI가 멈추면 시작합니다.',
      '{n} 開了,但沒有起來:{w}': '{n}은(는) 열렸지만 시작되지 않았습니다: {w}', '沒有開成:{w}': '열지 못했습니다: {w}', '你先送的那句話:': '먼저 한 말:', '正在開始討論…': '논의를 시작하는 중…', '先勾一位能收整理的 AI。': '정리를 맡을 수 있는 AI를 먼저 고르세요.',
      '沒有開始:{w}': '시작하지 못했습니다: {w}', '正在建專案…': '프로젝트를 만드는 중…', '那句話還沒送出去:{w}': '그 말은 아직 보내지 못했습니다: {w}', '再送一次': '다시 보내기',
      '收整理的 {n} 是只讀的,記不下整理。在右邊換一位能做事的。': '정리 담당 {n}은(는) 읽기 전용이라 기록할 수 없습니다. 오른쪽에서 작업할 수 있는 AI로 바꾸세요.', '收整理的 {n} 已經不在了。在右邊換一位。': '정리 담당이던 {n}은(는) 이제 없습니다. 오른쪽에서 다른 AI로 바꾸세요.',
      '這台還沒裝它的程式': '이 컴퓨터에 프로그램이 설치되지 않았습니다', '這台還沒登入它': '이 컴퓨터에서 로그인하지 않았습니다', '這台電腦還沒允許從網頁開能做事的 AI': '이 컴퓨터에서는 작업할 수 있는 AI를 페이지에서 여는 것이 아직 허용되지 않았습니다', '這台還沒設定好它': '이 컴퓨터에서 아직 설정되지 않았습니다', '現在不能開': '지금은 열 수 없습니다', '這個版本還不支援': '이 버전에서는 아직 지원하지 않습니다',
      '連不上 AIB': 'AIB에 연결할 수 없습니다', '你沒有同意,或時間過了': '동의하지 않았거나 시간이 지났습니다', '這台電腦不能確認是你本人': '이 컴퓨터에서는 본인 확인을 할 수 없습니다', '這個品牌的帳號都到上限了': '이 브랜드의 계정이 모두 한도에 도달했습니다', 'AIB 沒有收:{c}': 'AIB가 받지 않았습니다: {c}', '原因 AIB 沒說': 'AIB가 이유를 알려 주지 않았습니다',
      '第二位審查': '두 번째 검토자', '每個任務都要兩位審過才算過。上面那一位之外,這裡再選一位;換不同品牌,比較不會漏看同一個地方。': '모든 작업은 두 명이 검토해야 통과합니다. 위의 한 명 외에 여기서 한 명 더 고르세요. 다른 브랜드이면 같은 곳을 놓칠 가능성이 줄어듭니다.',
      '品牌': '브랜드', '人格': '페르소나', '同意,開始做': '동의하고 시작', '按「同意,開始做」時一起開這一位': '동의하고 시작할 때 이 AI도 함께 열기', '現在開這一位': '지금 열기', '審查的兩位都到齊了:{n}': '검토자 두 명이 모두 있습니다: {n}', '現在有 {n} 位審查,還差 {k} 位。': '검토자가 {n}명이고 {k}명 더 필요합니다.',
      '先按上面的「同意,開始做」,第一位審查開好後再開這一位。': '먼저 위에서 동의하고 시작한 뒤, 첫 번째 검토자가 열리면 여세요.', '正在把任務交給 {n}…': '{n}에게 작업을 넘기는 중…', '{n} 會一起審,{k} 個任務。': '{n}도 함께 검토합니다. 작업 {k}개.', '{n} 開好了,但有 {k} 個任務沒交給它:{w}': '{n}은(는) 열렸지만 작업 {k}개를 넘기지 못했습니다: {w}',
      '這一位沒有流程工具,交不出拆解,請換一位': '흐름 도구가 없어 분해를 낼 수 없습니다. 다른 AI를 고르세요', '還交不出審查單,不能選來審': '아직 검토서를 낼 수 없어 고를 수 없습니다', '還沒有任務可以審。': '아직 검토할 작업이 없습니다.',
      '{n} 在排隊,第 {k} 位,還沒有真的開始。停掉一位別的 AI,它才會動。': '{n}은(는) 대기열 {k}번째이며 아직 시작하지 않았습니다. 다른 AI가 멈추면 움직입니다.', '有 AI 在排隊': '대기 중인 AI가 있습니다',
      '你要試的': '당신이 시험할 것', '小項': '소항목', '照這個試': '시험 방법', '現在': '지금', '去試': '시험하기', '等你試': '당신의 시험을 기다림', '做好了': '완료', '還沒做完': '아직 끝나지 않음', '等你叫的時候再試;一次一項': '기다린다고 나온 것부터 하나씩',
      '這一項能做的事': '이 항목에서 할 수 있는 일', '照哪一種做': '진행 방식', '改規章、換一種': '규칙 바꾸기, 다른 것 고르기', '點一步,到「流程規章」看它要做什麼、要守什麼': '단계를 누르면 “흐름 규칙”에서 할 일과 지킬 것을 볼 수 있습니다',
      '要改規章,先開一個專案;這裡先給你看現在有哪幾種。': '규칙을 바꾸려면 먼저 프로젝트를 만드세요. 여기서는 지금 있는 종류를 볼 수 있습니다.', '流程規章': '흐름 규칙', '{n} 步': '{n}단계', '讀不到這個專案的流程,重新整理再試一次。': '이 프로젝트의 흐름을 읽지 못했습니다. 페이지를 새로 고쳐 다시 시도하세요.',
      '這位 AI': '이 AI',
      '輪到 {b},可是它停著,不會動。': '{b} 차례지만 멈춰 있어 진행되지 않습니다.',
      '一共有 {n} 位停著。': '모두 {n}명이 멈춰 있습니다.',
      '有 {n} 個任務,寫的那一位已經收起來了,沒有人接著寫。到那個任務的「組隊」換一位。': '쓰던 AI가 이제 없는 작업이 {n}개 있어 이어서 쓸 AI가 없습니다. 그 작업의 “팀”에서 다른 AI를 지정하세요.',
      '換一位寫': '쓰는 AI 바꾸기',
      '有 {n} 個任務驗收過了,做好的東西還沒合回專案的資料夾。打開那個任務,按「合回」。': '인수한 작업 {n}개의 결과가 아직 프로젝트 폴더에 병합되지 않았습니다. 그 작업을 열어 “병합”을 누르세요.',
      '去合回': '열어서 병합하기',
      '草稿確認好了,{b} 在排隊,輪到它才會開始拆。停掉一位別的 AI,它才會動。': '초안은 확인됐습니다. {b}은(는) 대기 중이며, 다른 AI가 멈춰 차례가 오면 나누기를 시작합니다.',
      '再啟動之後,它也會接著做「{p}」沒做完的事。': '다시 시작하면 “{p}”에서 끝내지 못한 일도 이어서 합니다.',
      '下面這一份是照舊的草稿拆的,不能拿來開工。等它照新的草稿拆好,這裡會自己更新。': '아래 내용은 이전 초안으로 나눈 것이라 이것으로는 작업을 시작할 수 없습니다. 새 초안으로 다시 나누면 자동으로 바뀝니다.',
      '草稿改過了,要等 AI 照新的草稿重新拆好': '초안이 바뀌었습니다. AI가 새 초안으로 다시 나눌 때까지 기다려야 합니다',
      '換一位來收整理': '정리 담당 바꾸기',
      '換一位來拆解': '분해 담당 바꾸기',
      '選一位': '한 명 고르기',
      '換這一位': '이 AI로 바꾸기',
      '不在這個討論裡的也可以選,換了就會加進來,看得到前面談過的。': '이 논의에 없는 AI도 고를 수 있습니다. 바꾸면 참여해서 앞의 대화도 읽을 수 있습니다.',
      '沒有開著又能做事的 AI。先在下面請一位。': '지금 열려 있고 이 일을 할 수 있는 AI가 없습니다. 먼저 아래에서 부르세요.',
      '換好了:{n}': '{n}(으)로 바꿨습니다',
      '換好了:{n}。已經請它拆了。': '{n}(으)로 바꾸고 나누기를 부탁했습니다.',
      '沒有換成:{w}': '바꾸지 못했습니다: {w}',
      '它之前的對話接不回去了,換一位': '이전 대화를 이어 갈 수 없습니다. 다른 AI로 바꾸세요',
      '它的程式起不來': '프로그램이 시작되지 않습니다',
      '它的資料夾現在不能用': '폴더를 지금 쓸 수 없습니다',
      '它的資料夾已經有別的 AI 在寫,先停掉那一位': '그 폴더에서 다른 AI가 이미 쓰고 있습니다. 먼저 그 AI를 멈추세요',
      '它正在起來,等一下再看': '시작하는 중입니다. 잠시 뒤 다시 보세요',
      '它的程式版本或設定現在不能用,到它的頭像看': '프로그램 버전이나 설정을 지금 쓸 수 없습니다. 아바타에서 확인하세요',
      '已經收起來了,換一位': '이미 보관됐습니다. 다른 AI로 바꾸세요',
      '{n} 起來了,正在排隊,第 {k} 位。': '{n}을(를) 시작했고 대기열 {k}번째입니다.',
    },
  };
  // 語言跟外框同一個:外框的 <html lang>,讀不到就用這一頁的
  const lgOk = (c) => (/^(zh-TW|en|ja|ko)$/.test(c) ? c : /^en/.test(c) ? 'en' : /^ja/.test(c) ? 'ja' : /^ko/.test(c) ? 'ko' : 'zh-TW');
  const outer = () => { try { return window.top !== window && window.top.document ? window.top.document.documentElement : null; } catch (e) { return null; } };
  const lg = () => lgOk(String((outer() || document.documentElement).lang || ''));
  const tr = (s, o) => { const L = TR[lg()], t = (L && L[s]) || s; return o ? t.replace(/\{(\w+)\}/g, (m, k) => (k in o ? String(o[k]) : m)) : t; };

  const arr = (v) => (Array.isArray(v) ? v : []);
  const own = (o, k) => Object.prototype.hasOwnProperty.call(o, k);
  const $i = (id) => document.getElementById(id);
  const newKey = () => { if (crypto.randomUUID) return crypto.randomUUID(); const b = new Uint8Array(16); crypto.getRandomValues(b); return Array.from(b, (x) => x.toString(16).padStart(2, '0')).join(''); };

  // ── 讀與寫 ──
  async function call(method, path, body) {
    const t = tok(); if (!t) return { ok: false, status: 401, code: 'no_credential', body: {} };
    const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
    const h = tabH({ Accept: 'application/json', Authorization: 'Bearer ' + t }), init = { method, headers: h, cache: 'no-store', credentials: 'omit' };
    if (body !== undefined) { h['Content-Type'] = 'application/json'; init.body = JSON.stringify(body); }
    let r; try { r = await fetch(path, init); } catch (e) { return { ok: false, status: 0, code: 'offline', body: {} }; }
    const j = await r.json().catch(() => null), o = j && typeof j === 'object' ? j : {};
    if (r.status === 409 && o.code === 'plugin_off') turnOff();
    return { ok: r.ok, status: r.status, code: typeof o.code === 'string' ? o.code : '', body: o };
  }
  // 本人驗證:等 owner.answer 那一件事件(不輪詢);還沒接上完整頁的串流就等不到,照實說
  const SAID = {}, WAITS = {};
  function heard(blk) {
    if (!/"type":"owner\.answer"/.test(blk)) return;
    let v = null; try { v = JSON.parse(blk.split('\n').filter((l) => l.startsWith('data:')).map((l) => l.slice(5)).join('\n')); } catch (e) { return; }
    const p = (v && v.payload) || {}; if (typeof p.ticket !== 'string' || !p.ticket) return;
    const k = Object.keys(SAID); if (k.length >= 50) delete SAID[k[0]];
    SAID[p.ticket] = String(p.outcome || ''); if (WAITS[p.ticket]) { WAITS[p.ticket](SAID[p.ticket]); delete WAITS[p.ticket]; }
  }
  // 電腦睡著超過 15 分鐘會當成過期:那一單不送,人再按一次是新的一次(可以接受,丁線 12-23 看過)
  const answered = (ticket) => (own(SAID, ticket) ? Promise.resolve(SAID[ticket]) : new Promise((done) => { const t = setTimeout(() => { delete WAITS[ticket]; done('expired'); }, 900000); WAITS[ticket] = (s) => { clearTimeout(t); done(s); }; }));
  // 一次動作一把鑰匙;連不上時不知道做了沒,同一件事再按送同一把;要本人驗證的,同意了才帶單、用同一把鑰匙再送
  const KEYS = {};
  async function act(body, onFinger) {
    if (LV.off) return { ok: false, status: 409, code: 'plugin_off', body: {} }; // 外掛關了:什麼都不送
    const sig = JSON.stringify(body), key = KEYS[sig] || (KEYS[sig] = newKey());
    let r = await call('POST', '/api/v1/act', Object.assign({}, body, { idem_key: key }));
    if (r.status === 202 && typeof r.body.ticket === 'string') {
      if (onFinger) onFinger();
      const said = await answered(r.body.ticket);
      if (said !== 'approved') { delete KEYS[sig]; return { ok: false, status: 403, code: 'denied', body: {} }; }
      r = await call('POST', '/api/v1/act', Object.assign({}, body, { idem_key: key, ticket: r.body.ticket }));
    }
    if (r.code !== 'offline') delete KEYS[sig];
    return r;
  }
  const WHY = { offline: '連不上 AIB', denied: '你沒有同意,或時間過了', expired: '你沒有同意,或時間過了', owner_check_not_approved: '你沒有同意,或時間過了', owner_check_unavailable: '這台電腦不能確認是你本人', accounts_all_limited: '這個品牌的帳號都到上限了', not_logged_in: '這台還沒登入它', not_installed: '這台還沒裝它的程式', not_set_up: '這台還沒設定好它', not_built: '這個版本還不支援', plugin_off: 'AI 開發流程外掛關著', work_seats_off: '這台電腦還沒允許從網頁開能做事的 AI', dgrs_needs_switch: '這台電腦還沒允許從網頁開能做事的 AI', read_only_here: '這個版本還不支援', not_here: '這台還沒裝它的程式', version_not_usable: '這台裝的版本還不能用', collector_cannot_collect: '只能一起談,不能收整理:它是只讀的,沒有流程工具', sandbox_not_on_windows: 'Windows 還沒有這種 AI 要的沙盒,這台開不了', sandbox_tools_missing: '這台少了沙盒要用的 bwrap 或 socat,先裝好', sandbox_not_here: '這台沒有這種 AI 要的沙盒', no_flow_tool: '還交不出審查單,不能選來審', breaker_cannot_break: '這一位沒有流程工具,交不出拆解,請換一位', stopped: '停著,不會回話', gone: '已經不在了', persona_missing: '找不到這張人格卡,重新整理再選一次', persona_changed: '這張人格卡剛改過,先到人格那裡重新整理,再請一次', persona_archived: '這張人格卡封存了,換一張', session_queue_full: '同時能開的位子和排隊都滿了,先停掉一位', seat_not_open: '那一位沒有開著', breakdown_outdated: '草稿改過了,要等 AI 照新的草稿重新拆好', seat_not_found: '已經不在了', seat_archived: '已經收起來了,換一位', shared_folder_writers_full: '它的資料夾已經有別的 AI 在寫,先停掉那一位', no_conversation_id: '它之前的對話接不回去了,換一位', provider_cannot_resume: '它之前的對話接不回去了,換一位', start_failed: '它的程式起不來', folder_refused: '它的資料夾現在不能用', seat_held_by_another_start: '它正在起來,等一下再看' }; // R22:值是 tr 的鍵
  // 認不得的代號:不把後端的英文原句放出來,寫「沒說清楚」,代號收在展開裡(code)
  const why = (r) => { const c0 = String((r && r.body && r.body.reason) || (r && r.code) || ''), m = String((r && r.body && r.body.message) || ''), c = c0 === 'restart_refused' && own(WHY, m) ? m : c0; if (own(WHY, c)) { LV.code = ''; return tr(WHY[c]); } if (c0 === 'restart_refused' && /_(version|flags|setup|env|mcp|hooks|settings|unlisted|unnamed|taken)$/.test(m)) { LV.code = m; return tr('它的程式版本或設定現在不能用,到它的頭像看'); } LV.code = [c || (r && r.status) || '', String((r && r.body && r.body.message) || '').slice(0, 200)].filter(Boolean).join(' · '); return tr('原因 AIB 沒說清楚'); };
  const code = () => { if (!LV.code) return []; const d = el('details', 'lvcode'); d.append(el('summary', '', tr('給回報問題用的代號')), el('p', 'shint', LV.code)); return [d]; };

  // ── 哪一位 AI:名字、席碼、能不能做都從同一列席位來 ──
  const BRAND = { claude: 'Claude', codex: 'Codex', grok: 'Grok', copilot: 'Copilot', agy: 'Antigravity' };
  const brandOf = (b) => BRAND[b] || String(b || '');
  const code5 = (id) => String(id || '').replace(/^seat[_:](seat_)?/, '').slice(0, 5);
  const seatId = (k) => String(k || '').replace(/^seat:/, '');
  const LV = { on: false, off: false, bad: false, at: 0, seats: [], personas: [], next: null, wait: null, talk: null, split: null, team: null, first: '', auto: false, persona: '', noCards: false, code: '', stale: false, ask: '', askKind: '', swap: '', asking: false, pick: null, openSay: '', openBad: false, opening: '', talkSay: '', talking: false, rev: { brand: '', persona: '', want: true, armed: false, left: null, say: '', busy: false }, due: false, must: false };
  const seatRow = (id) => LV.seats.find((s) => s.seat_id === seatId(id)) || null;
  const nameAt = (id) => { const s = seatRow(id); return s ? seatName(s) : code5(id); };
  const seatName = (s) => (s ? [(s.persona && s.persona.name) || s.name || '', brandOf(s.provider), code5(s.seat_id)].filter(Boolean).join(' · ') : tr('這位 AI'));
  // 誰能收整理、哪一家能開、哪一家能審、缺幾位、下一步是什麼:都是 AIB 說的(GET …/next,dev_flow_next.rs),這一頁只顯示
  const said = (L, k, v) => arr(L).find((x) => x && x[k] === v) || null;
  const nextOf = (k) => (LV.next && LV.next[k]) || null;
  const canNote = (s) => { const x = said(nextOf('collect'), 'seat', s.seat_id); return !!x && x.can === true; };
  const whyOf = (x) => (!x ? tr('原因 AIB 沒說清楚') : x.can === true ? '' : own(WHY, x.why) ? tr(WHY[x.why]) : tr('現在不能開'));

  async function readSeats() {
    const r = await call('GET', '/api/v1/seats');
    if (r.ok) LV.seats = arr(r.body.seats).filter((s) => s && typeof s.seat_id === 'string' && s.state !== 'ARCHIVED');
    return r.ok;
  }
  async function readPersonas() {
    const p = await call('GET', '/api/v1/personas'); LV.noCards = !p.ok;
    LV.personas = arr(p.ok ? (Array.isArray(p.body.personas) ? p.body.personas : p.body) : []).filter((x) => x && typeof x.uid === 'string');
  }
  // 人格卡:一張都沒有的電腦只有內建那一張,就用它;有卡的電腦由人選,不自動停在第一張
  //   人格卡讀不到(檔案壞了):aibd 還是收內建那一張,就用它,並照實說
  const onlyCard = () => (LV.noCards ? 'aib000' : LV.personas.length === 1 && LV.personas[0].builtin === true ? LV.personas[0].uid : '');
  const cardName = (p) => String(p.display_name || p.name || p.uid);
  const cardOpts = () => [['', tr('先選一張人格卡')], ...LV.personas.map((p) => [p.uid, cardName(p)])];
  /** 開好的那一位用哪一組算力:照 aibd 的帳號表(acct_list);讀不到就說讀不到 */
  async function paidBy(id) {
    const r = await call('POST', '/api/v1/act', { type: 'acct_list' }), m = r.ok && r.body.seat_running, v = m && typeof m === 'object' ? String(m[id] || '') : '';
    const P = v && arr(r.body.providers).find((p) => p && p.provider === v.split(':')[0]), a = P && arr(P.accounts).find((x) => x && (x.id === v || (x.first && v === P.provider + ':first')));
    if (!a) return tr('讀不到它用哪一組算力,到它的頭像看。'); const n = a.label_kind === 'default' || !a.label ? tr('主帳號') : String(a.label);
    return a.method === 'api_key' ? tr('它用的是 API Key「{n}」,照用量算錢。', { n }) : tr('它用的是「{n}」的訂閱額度。', { n });
  }
  /** 開一位:回 {seat} 或 {why};開了沒起來、在排隊,都照實說 */
  async function openSeat(provider, persona, say) {
    if (!persona) return { why: tr('先選一張人格卡') };
    const b = brandOf(provider); say(tr('正在開 {b}…', { b }));
    await call('GET', D + '/projects'); // 開席這個動作不歸外掛管,所以開之前先問一次外掛還開著沒有(別的視窗可能剛關掉)
    const r = await act({ type: 'seat_open', provider, mode: 'work', persona_uid: persona }, () => say(tr('等你在跑 AIB 的那台電腦驗證…')));
    const s = r.ok && r.body.seat && typeof r.body.seat.seat_id === 'string' ? r.body.seat : null;
    if (!s) return { why: tr('沒有開成:{w}', { w: why(r) }) };
    await readSeats();
    const row = seatRow(s.seat_id) || s, n = seatName(row);
    if (r.body.session_error) { const e = r.body.session_error; return { why: tr('{n} 開了,但沒有起來:{w}', { n, w: why({ code: e.why || e.code, body: { message: e.message } }) }) }; }
    const paid = await paidBy(s.seat_id);
    if (row.queue) return { seat: row, paid, queued: tr('{n} 在排隊,第 {k} 位(同時最多 {m} 位在跑)。停掉一位,它才會開始。', { n, k: row.queue.position, m: row.queue.limit }) };
    return { seat: row, paid };
  }

  // ── 打好的字:還沒送出去的那一句留在這個分頁(重新整理、換站都不會不見)──
  const held = () => { try { const v = JSON.parse(sessionStorage.getItem(HOLD) || 'null'); return v && typeof v === 'object' ? v : null; } catch (e) { return null; } };
  const hold = (v) => { try { if (v) sessionStorage.setItem(HOLD, JSON.stringify(v)); else sessionStorage.removeItem(HOLD); } catch (e) { /* 存不了:這一頁沒關之前還在 */ } };

  // 新專案:建好就到那個專案的頁(六站都在那裡),第一句帶過去
  const toProject = (pid) => { if (/^[A-Za-z0-9_-]{1,80}$/.test(pid)) location.replace('flow.html?project=' + encodeURIComponent(pid)); };
  async function start(d, t) {
    d.real = 1; d.err = ''; d.d.talk.push(['你', t, now()]); d.wait = tr('正在建專案…'); drawNow(); // R22:鍵在 flow.js 畫的時候換('你')
    const r = await act({ type: 'dev_flow_project_create', name: String(d.d.name || t).slice(0, 200) }), pid = r.ok && r.body.project ? String(r.body.project.id || '') : '';
    if (!pid) { d.wait = ''; d.err = tr('沒有開始:{w}', { w: why(r) }); d.d.talk.pop(); return drawNow(); }
    hold({ pid, t, auto: 1 }); toProject(pid);
  }

  // ── 上面那一排站、左邊的樹、走到哪的圖:flow.js 畫的,資料換新 ──
  function regrow() { // R.tree 換了一棵:flow.js 開頁時算好的那幾張表照著換
    const top = R.tree; if (top !== T) { for (const k of Object.keys(T)) delete T[k]; Object.assign(T, top); R.tree = T; if (FL._T) FL._T.top = T; }
    ALL.length = 0; UP.clear(); walk(T, null); TASKS.splice(0, TASKS.length, ...leaves(T));
    if (cur) cur = cur === T ? T : ALL.find((n) => n.id && n.id === cur.id) || null;
    SUB[0] = '說過的話 ' + R.you.length + ' 則'; SUB[1] = '規格存了 ' + R.spec.length + ' 份'; SUB[2] = TASKS.length + ' 個任務'; // R22:鍵在 r40-i18n.js
  }

  const AT = ['talk', 'draft', 'split', 'team', 'dev', 'done'];
  const stageNow = () => { const i = AT.indexOf(String((LV.wait && LV.wait.at) || '')); return i >= 0 ? i : FL.stage; };
  const waitsAt = (k) => arr(LV.wait && LV.wait.waiting).filter((w) => w && w.station === AT[k]);
  const go = (k) => { demo = null; cur = null; stn = -1; LV.at = pg = k; draw(); };

  // 每一站的「下一步」:要做的事是 AIB 判斷的那一種(next.kind),這裡只有字和帶到哪裡
  const SAY = { // R22:值是 tr 的鍵
    invite: '先請一位 AI 來談,談好了再整理成草稿。', // R22:值是 tr 的鍵
    talk: '說清楚要做什麼、怎樣算做好;談好了就到「草稿」整理成一版。', // R22:值是 tr 的鍵
    make_draft: '按「整理成草稿」,把談好的存成一版。', // R22:值是 tr 的鍵
    confirm_draft: '看過第 {v} 版沒問題,就按「{b}」;要在跑 AIB 的那台電腦驗證是你本人。', // R22:值是 tr 的鍵
    breaking: '草稿確認好了,{b} 正在做事;拆好這裡會自己更新。', // R22:值是 tr 的鍵
    ask_breaker: '草稿確認好了,{b} 還沒開始拆。等一下還是沒動,就按「再請它拆」。', // R22:值是 tr 的鍵
    breaker_queued: '草稿確認好了,{b} 在排隊,輪到它才會開始拆。停掉一位別的 AI,它才會動。', // R22:值是 tr 的鍵
    breaker_off: '草稿確認好了,可是負責拆解的 {b} 沒在跑,不會動。先再啟動它,或在下面換一位。', // R22:值是 tr 的鍵
    confirm_tests: '還有 {n} 個小項的「怎麼試」沒確認。確認之後 AI 就不能改它,最後照這一份試。', // R22:值是 tr 的鍵
    make_team: '選好做在誰的資料夾、誰寫、誰審,存成新版本。', // R22:值是 tr 的鍵
    agree_team: '隊伍存好了。看過沒問題,就按「同意,開始做」。', // R22:值是 tr 的鍵
    assign_writer: '有 {n} 個任務還沒有人寫。到那個任務的「組隊」指派誰寫、誰審。', // R22:值是 tr 的鍵
    reviewers: '還有 {n} 個任務不到兩位審查。在下面開第二位。', // R22:值是 tr 的鍵
    for_you: '有 {n} 件事等你,在「等你」那一段。', // R22:值是 tr 的鍵
    writer_gone: '有 {n} 個任務,寫的那一位已經收起來了,沒有人接著寫。到那個任務的「組隊」換一位。', // R22:值是 tr 的鍵
    seat_off: '輪到 {b},可是它停著,不會動。', // R22:值是 tr 的鍵
    queued: '沒有事等你,但有 {n} 位 AI 在排隊,還沒開始。停掉一位別的 AI,它才會動。', // R22:值是 tr 的鍵
    working: '沒有事等你,AI 自己在走。', // R22:值是 tr 的鍵
    merge_left: '有 {n} 個任務驗收過了,做好的東西還沒合回專案的資料夾。打開那個任務,按「合回」。', // R22:值是 tr 的鍵
    done: '全部做完了,可以在這裡回頭看、退回或清理。', // R22:值是 tr 的鍵
  };
  // 停著的那一位在別的專案還有事:再啟動之後它會接著做,按之前先說(AIB 說的 elsewhere)
  const elsewhere = (L) => (arr(L).length ? ' ' + tr('再啟動之後,它也會接著做「{p}」沒做完的事。', { p: arr(L).slice(0, 3).join('」「') }) : '');
  const also = (id) => (said(nextOf('collect'), 'seat', seatId(id)) || {}).elsewhere;
  function nextLine(k) {
    const x = nextOf('next'); if (!x || !own(SAY, x.kind)) return null;
    const b = document.querySelector('#dfDrafts .k.g'), i = AT.indexOf(x.station), br = nextOf('breaker'), split = /^(breaking|ask_breaker|breaker_queued|breaker_off)$/.test(x.kind), t = tr(SAY[x.kind], { n: x.n, v: x.version, b: split ? (br ? nameAt(br.seat) : tr('這位 AI')) : x.kind === 'seat_off' ? nameAt(x.seat) : b ? b.textContent : tr('確認草稿') }) + (x.kind === 'seat_off' ? (x.n > 1 ? ' ' + tr('一共有 {n} 位停著。', { n: x.n }) : '') + elsewhere(x.elsewhere) : x.kind === 'breaker_off' && br && br.why === 'stopped' ? elsewhere(also(br.seat)) : '');
    if (i !== k) return [t, tr('看「{s}」', { s: N[i] }), () => go(i)];
    if (x.kind === 'confirm_tests') return canShow(x.item) ? [t, tr('去確認'), () => showItem(x.item)] : [t];
    if (x.kind === 'assign_writer' && x.item) return [t, tr('指派誰寫'), () => openCard({ id: x.item })];
    if (x.kind === 'writer_gone' && x.item) return [t, tr('換一位寫'), () => openCard({ id: x.item })];
    if (x.kind === 'reviewers' && byTeam()) { const g = goBtn(), w = g ? g.textContent : tr('同意,開始做'); return [tr('還有 {n} 個任務不到兩位審查。按「{b}」,只會開還沒開的那一位。', { n: x.n, b: w }), ...(g && !g.disabled ? [w, () => g.click()] : [])]; }
    if (x.kind === 'merge_left' && x.item) return [t, tr('去合回'), () => openCard({ id: x.item })];
    if (x.kind === 'seat_off' && x.seat) return [t, tr('再啟動'), () => again(x.seat)];
    if (x.kind === 'ask_breaker') return [t, tr('再請它拆'), askBreaker];
    if (x.kind === 'breaker_off' && br && br.why === 'stopped') return [t, tr('再啟動'), () => again(br.seat)];
    return [t];
  }
  function nextBar(k) {
    const L = nextLine(k), d = el('div', 'lvnext'); if (!L) return [];
    d.setAttribute('role', 'status'); d.append(el('b', '', tr('下一步')), el('span', '', L[0] + ((k === 2 || k === 4) && LV.ask ? ' ' + LV.ask : '') + (LV.stale ? ' ' + tr('(剛剛沒讀到,這是之前的)') : ''))); if (L[2]) { const b = btn(L[1], L[2], 1); b.type = 'button'; b.dataset.f = 'lvnext'; b.disabled = LV.asking; d.append(b); }
    return [d];
  }
  // 「確認怎麼試」那一顆:只有拆解出來、還沒確認的小項才有(dev-flow-split.js 把它放在那一列最後);沒有就不帶人去,也不把焦點放到別的鈕上
  const canShow = (id) => !!(LV.split && LV.split.breakdown && arr(LV.split.items).some((x) => x && x.id === id && x.layer === 'minor' && !x.tests_locked));
  function showItem(id) { const box = $i('dfSplitTree'), li = canShow(id) && box && [...box.querySelectorAll('[data-id]')].find((x) => x.dataset.id === id), b = li && li.querySelector('.dfbtns .k:last-child'); if (!b) return; li.scrollIntoView({ block: 'center' }); b.focus({ preventScroll: true }); }
  // 叫它拆的信只在確認草稿時寄一次;沒收到、沒動,就在這裡再寄一次
  async function askBreaker() {
    if (LV.asking) return; LV.asking = true; LV.ask = ''; drawNow();
    const r = await act({ type: 'dev_flow_breakdown_ask', project: FL.project }); LV.asking = false;
    LV.ask = r.ok ? tr('已經再請它一次。') : tr('沒有送出:{w}', { w: why(r) }); await fresh();
  }
  // 停著的:再啟動同一位(照原來的席位,不另開一位)
  async function again(id) {
    if (LV.asking) return; LV.asking = true; LV.ask = LV.openSay = tr('正在再啟動 {n}…', { n: nameAt(id) }); LV.openBad = false; drawNow();
    const r = await act({ type: 'seat_restart', seat_id: seatId(id) }, () => { LV.ask = LV.openSay = tr('等你在跑 AIB 的那台電腦驗證…'); draw(1); }); LV.asking = false; const up = r.ok || r.code === 'seat_running'; LV.openBad = !up; if (up) { LV.code = ''; await readSeats(); } const q = up && (seatRow(id) || {}).queue;
    LV.ask = LV.openSay = q ? tr('{n} 起來了,正在排隊,第 {k} 位。', { n: nameAt(id), k: q.position }) : up ? tr('再啟動好了:{n}', { n: nameAt(id) }) : tr('沒有再啟動:{w}', { w: why(r) }); await fresh();
  }
  // 開了卻在排隊的:三個地方都看得到,不當作開好
  function queueBar() { const mine = arr(nextOf('queued')); if (!mine.length) return []; const d = el('div', 'lvnext warn'); d.setAttribute('role', 'status'); d.append(el('b', '', tr('有 AI 在排隊')), el('span', '', mine.map((q) => tr('{n} 在排隊,第 {k} 位,還沒有真的開始。停掉一位別的 AI,它才會動。', { n: seatName(seatRow(q.seat)), k: q.position })).join(' '))); return [d]; }

  // ── 討論:誰來談、沒有 AI 就當場請一位 ──
  function inviteRow() {
    const w = el('div', 'lvbrands'), who = LV.persona || onlyCard();
    if (LV.noCards) w.append(el('p', 'lvwarn', tr('讀不到人格卡,先用內建的那一張。')));
    if (!onlyCard()) w.append(pickSel(tr('人格卡'), LV.persona, cardOpts(), (v) => { LV.persona = v; }));
    for (const p of arr(nextOf('open'))) { const no = whyOf(p) || (who ? '' : tr('先選一張人格卡')), b = btn(tr('請 {b}', { b: brandOf(p.brand) }), () => invite(p.brand)); b.type = 'button'; b.disabled = !!no || !!LV.opening; b.dataset.f = 'lvb' + p.brand; const c = el('span', 'lvbr'); c.append(b, ...(no ? [el('small', '', no)] : [])); w.append(c); }
    return w;
  }
  async function invite(p) {
    if (LV.opening) return; LV.opening = p; LV.openBad = false;
    const say = (t) => { LV.openSay = t; draw(1); };
    let mine = ''; LV.code = ''; drawNow();
    try {
      const r = await openSeat(p, LV.persona || onlyCard(), say); LV.openBad = !!r.why; LV.openSay = r.why || [r.queued || tr('開好了:{n}', { n: seatName(r.seat) }), r.paid].join(' ');
      if (r.seat && !r.why) { LV.pick = [r.seat.seat_id].concat(arr(LV.pick).filter((x) => x !== r.seat.seat_id)); if (LV.talk && LV.talk.talk) LV.swap = r.seat.seat_id; if (!r.queued) mine = r.seat.seat_id; }
    } finally { LV.opening = ''; }
    await fresh();
    // 新專案帶過來的第一句:只有剛在這裡請來的這一位,才接著自動開始;別的 AI 正在做別的事,一定由人勾、由人按
    if (mine && LV.auto && LV.talk && !LV.talk.talk && LV.first.trim() && picked()[0] === seatRow(mine)) { LV.auto = false; await openTalk(); }
  }
  const off = (s) => { const x = said(nextOf('collect'), 'seat', s.seat_id); return !!x && x.why === 'stopped'; };
  const picked = () => { const P = arr(LV.pick).map(seatRow).filter((s) => s && !off(s)); return P.filter(canNote).concat(P.filter((s) => !canNote(s))); }; // 收整理的排第一位
  function whoTalks() {
    const S = LV.seats.slice().sort((a, b) => canNote(b) - canNote(a) || off(a) - off(b)), able = S.some(canNote), P = picked(), f = el('form', 'lvwho'), t = el('textarea', 'lvin');
    t.rows = 2; t.maxLength = 4000; t.value = LV.first; t.placeholder = tr('要做什麼?先說一句'); t.setAttribute('aria-label', t.placeholder); t.dataset.f = 'lvfirst';
    t.oninput = () => { LV.first = t.value; hold(Object.assign({ pid: FL.project, t: t.value }, LV.auto ? { auto: 1 } : {})); };
    const L = el('div', 'lvseats'); L.setAttribute('role', 'group'); L.setAttribute('aria-label', tr('誰來談'));
    for (const s of S) {
      const r = el('label', 'lvseat' + (canNote(s) ? '' : ' weak')), c = el('input'); c.type = 'checkbox'; c.checked = P.includes(s); c.disabled = LV.talking || off(s); c.dataset.f = 'lvs' + s.seat_id;
      c.onchange = () => { LV.pick = c.checked ? arr(LV.pick).concat(s.seat_id) : arr(LV.pick).filter((x) => x !== s.seat_id); drawNow(); };
      r.append(c, el('span', '', seatName(s))); if (P[0] === s && canNote(s)) r.append(el('em', '', tr('收整理'))); if (!canNote(s)) r.append(el('small', '', off(s) ? tr(WHY.stopped) : tr('只能一起談,不能收整理:它是只讀的,沒有流程工具'))); if (s.queue) r.append(el('small', '', tr('{n} 在排隊,第 {k} 位(同時最多 {m} 位在跑)。停掉一位,它才會開始。', { n: code5(s.seat_id), k: s.queue.position, m: s.queue.limit }))); L.append(r); if (off(s)) { const g = btn(tr('再啟動'), () => again(s.seat_id)); g.type = 'button'; g.disabled = LV.asking; g.dataset.f = 'lvu' + s.seat_id; g.setAttribute('aria-label', tr('再啟動') + ' ' + seatName(s)); L.append(g); const e = elsewhere(also(s.seat_id)).trim(); if (e) L.append(el('small', 'lvalso', e)); }
    }
    const ok = btn(tr('開始討論'), null, 1); ok.type = 'submit'; ok.disabled = LV.talking || !P.length || !canNote(P[0]);
    f.onsubmit = (e) => { e.preventDefault(); openTalk(); };
    f.append(t, ...(able ? [el('p', 'shint', tr('第一位負責收整理,把談好的記到右邊。'))] : [el('p', 'lvwarn', S.some((s) => !off(s)) ? tr('開著的 AI 都是只讀的,不能收整理。再請一位能做事的,你打的字會留著。') : S.length ? tr('AI 都停著。再啟動一位,或在下面請一位,你打的字會留著。') : tr('一位 AI 都還沒開。在這裡請一位就好,你打的字會留著。'))]), L, inviteRow());
    const say = el('p', LV.openBad ? 'lvwarn' : 'shint', LV.talkSay || LV.openSay); say.setAttribute('role', 'status'); f.append(say, ...code(), acts(ok), ...(able && !P.some(canNote) ? [el('p', 'shint', tr('先勾一位能收整理的 AI。'))] : []));
    return sec('›', tr('誰來談'), '', card(f));
  }
  async function openTalk() {
    const P = picked(); if (LV.talking || !P.length || !canNote(P[0])) return;
    LV.talking = true; LV.talkSay = tr('正在開始討論…'); drawNow();
    const r = await act({ type: 'dev_flow_talk_open', project: FL.project, members: P.slice(0, 7).map((s) => s.seat_id), lang: lg() });
    LV.talking = false; LV.talkSay = r.ok ? '' : tr('沒有開始:{w}', { w: why(r) });
    if (r.ok) { await sendFirst(String((r.body.talk && r.body.talk.thread_id) || '')); reread(); }
    refresh(1);
  }
  // 第一句:討論開好就送;沒送成就留著,旁邊一顆「再送一次」
  async function sendFirst(tid) {
    const t = LV.first.trim(); if (!tid || !t) return hold(null);
    const r = await act({ type: 'thread_send', thread_id: tid, body: t, to: 'all' });
    if (r.ok) { LV.first = ''; LV.talkSay = ''; hold(null); } else LV.talkSay = tr('那句話還沒送出去:{w}', { w: why(r) });
  }
  const reread = () => document.dispatchEvent(new CustomEvent('dfw:event', { detail: 'data: {"type":"thread.posted"}' })); // 請討論那一塊重讀一次(它只聽事件)
  // 收整理的、負責拆解的不在了或停著:換一位。不在這個討論裡的也可以,AIB 會讓它加進來(join)
  function swapRow(what) {
    const now = nextOf(what === 'talk' ? 'collector' : 'breaker'), S = LV.seats.filter((s) => canNote(s) && !(now && seatId(now.seat) === s.seat_id)), f = el('div', 'lvswap'); if (!S.some((s) => s.seat_id === LV.swap)) LV.swap = '';
    f.append(el('b', '', tr(what === 'talk' ? '換一位來收整理' : '換一位來拆解')));
    if (S.length) { const g = btn(tr('換這一位'), () => swap(what), 1); g.type = 'button'; g.dataset.f = 'lvswapgo'; g.disabled = LV.asking || !LV.swap; f.append(pickSel(tr('這位 AI'), LV.swap, [['', tr('選一位')], ...S.map((s) => [s.seat_id, seatName(s)])], (v) => { LV.swap = v; }), g, el('p', 'shint', tr('不在這個討論裡的也可以選,換了就會加進來,看得到前面談過的。'))); }
    else f.append(el('p', 'shint', tr('沒有開著又能做事的 AI。先在下面請一位。')));
    const say = el('p', LV.openBad ? 'lvwarn' : 'shint', LV.openSay); say.setAttribute('role', 'status'); f.append(inviteRow(), say, ...code()); return f;
  }
  async function swap(what) {
    if (LV.asking || !LV.swap) return; LV.asking = true; const id = LV.swap, n = nameAt(id); drawNow();
    const r = await act(what === 'talk' ? { type: 'dev_flow_collector_set', project: FL.project, seat: id, join: true, lang: lg() } : { type: 'dev_flow_breaker_set', project: FL.project, seat: id, join: true });
    LV.asking = false; LV.openBad = !r.ok; // 換好的那一位,AIB 自己會寄信請它拆(草稿在等的時候),這裡不再請一次,不然它收到兩封
    LV.ask = LV.openSay = !r.ok ? tr('沒有換成:{w}', { w: why(r) }) : tr(what === 'talk' ? '換好了:{n}' : '換好了:{n}。已經請它拆了。', { n }); if (r.ok) { LV.swap = ''; reread(); } await fresh();
  }
  // 拆解站:負責拆的不會動,就在這裡換;現在這一份是照舊草稿拆的,先說不能開工
  const oldNote = () => (LV.next && LV.next.outdated === true ? [el('p', 'lvwarn', tr('下面這一份是照舊的草稿拆的,不能拿來開工。等它照新的草稿拆好,這裡會自己更新。'))] : []);
  const splitTop = () => ((nextOf('next') || {}).kind === 'breaker_off' ? [...oldNote(), swapRow('split')] : oldNote());
  function talkTop() {
    if (!LV.talk) return []; if (!LV.talk.talk) return [whoTalks()];
    const o = [], c = nextOf('collector'), s = c && seatRow(c.seat);
    if (c && !c.can) o.push(c.why === 'gone' || !s ? ['收整理的 {n} 已經不在了。在右邊換一位。', code5(c.seat)] : c.why === 'stopped' ? ['收整理的 {n} 停著,不會回話。再啟動它,或在右邊換一位。', seatName(s), s.seat_id] : ['收整理的 {n} 是只讀的,記不下整理。在右邊換一位能做事的。', seatName(s)]); // R22:值是 tr 的鍵
    const L = o.map(([t, n, id]) => { const p = el('p', 'lvwarn', tr(t, { n })); if (id) { const b = btn(tr('再啟動'), () => again(id), 1); b.type = 'button'; b.disabled = LV.asking; p.append(' ', b, elsewhere(also(id))); } return p; });
    if (c && !c.can) L.push(swapRow('talk'));
    if (LV.first.trim()) { const d = el('div', 'lvnext warn'); d.append(el('b', '', tr('你先送的那句話:')), el('span', '', LV.first.trim() + (LV.talkSay ? ' · ' + LV.talkSay : '')), btn(tr('再送一次'), async () => { await sendFirst(LV.talk.talk.thread_id); reread(); drawNow(); }, 1)); L.push(d); }
    return L;
  }

  // ── 組隊:第二位審查 ──
  const review = () => nextOf('review') || { need: 2, seats: [], tasks: [], brands: [], can_add: false };
  const revWhy = (b) => { const x = said(review().brands, 'brand', b); return x && !x.can && (x.why === 'read_only_here' || x.why === 'no_flow_tool') ? tr('還交不出審查單,不能選來審') : whyOf(x); };
  function pickSel(label, val, opts, set) { const w = el('label', 'lvsel'), s = el('select', 'lvin'); s.dataset.f = 'lv' + label; for (const [v, t, off] of opts) { const o = el('option', '', t); o.value = v; o.disabled = !!off; o.selected = v === val; s.append(o); } s.disabled = LV.rev.busy; s.onchange = () => { set(s.value); drawNow(); }; w.append(el('span', '', label), s); return w; }
  // 上面那張組隊表排了幾位審的(沒有小項可勾的那幾列):有兩位,就由「同意,開始做」自己開兩位;這張卡只補沒開成的
  const twoRows = () => [...document.querySelectorAll('#dfTeamBody > .dftm')].filter((x) => !x.querySelector('.dfpick')).length > 1;
  // AIB 說得出這一隊每一位開了沒(`…/team` 的 opened):就照它說的,補開也按組隊那一顆,這張卡不另開一位、也不自己猜
  const byTeam = () => !!(LV.team && LV.team.team && Array.isArray(LV.team.opened));
  const goBtn = () => [...document.querySelectorAll('#dfTeamBody .dfbtns > .g')].pop();
  function secondReviewer() {
    if (byTeam()) return [];
    const Tm = LV.team, X = LV.rev, Q = review(), L = arr(Q.seats), plan = Tm && Tm.team && Tm.team.plan; if (!Tm || (!plan && !Q.can_add && !L.length) || (!L.length && !Q.can_add && twoRows())) return []; // 還沒有隊伍、也還沒有人寫,或上面那張表自己就排了兩位、還沒按同意:先不出現
    const pr = (plan && plan.reviewer2) || (plan && plan.reviewer) || {}, first = String(((plan && plan.reviewer) || {}).brand || ''); if (!X.brand && plan && plan.reviewer2) X.brand = String(plan.reviewer2.brand || '');
    if (L.length >= Q.need && !arr(Q.tasks).length) return [sec('›', tr('第二位審查'), '', card(one(tr(L.some((x) => said(nextOf('queued'), 'seat', x)) ? '兩位審查都選好了,還有人在排隊:{n}' : '審查的兩位都到齊了:{n}', { n: L.map((x) => seatName(seatRow(x))).join('、') })), ...(X.say ? [el('p', 'shint', X.say)] : [])))];
    const B = arr(Tm.brands), ok = B.filter((b) => !revWhy(b.brand));
    if (!ok.some((b) => b.brand === X.brand)) X.brand = (ok.find((b) => b.brand !== first) || ok[0] || { brand: '' }).brand;
    const Ps = arr(Tm.personas).length ? Tm.personas : LV.personas; if (!Ps.some((p) => p.uid === X.persona)) X.persona = String((Ps.some((p) => p.uid === pr.persona) && pr.persona) || onlyCard());
    const f = el('div', 'lvrev'), ck = el('label', 'lvseat'), c = el('input'); c.type = 'checkbox'; c.checked = X.want; c.disabled = X.busy; c.dataset.f = 'lvwant'; c.onchange = () => { X.want = c.checked; }; ck.append(c, el('span', '', tr('按「同意,開始做」時一起開這一位')));
    const g = btn(X.left ? tr('把沒交成的再交一次') : tr('現在開這一位'), () => openSecond(), 1); g.type = 'button'; g.dataset.f = 'lvrevgo'; g.disabled = X.busy || (!X.left && (!X.brand || !X.persona || !Q.can_add));
    f.append(pickSel(tr('品牌'), X.brand, B.map((b) => { const no = revWhy(b.brand); return [b.brand, brandOf(b.brand) + (no ? ' · ' + no : ''), no]; }), (v) => { X.brand = v; }), pickSel(tr('人格'), X.persona, [['', tr('先選一張人格卡')], ...Ps.map((p) => [p.uid, cardName(p)])], (v) => { X.persona = v; }));
    const say = el('p', 'shint', X.say || (L.length || Q.can_add ? tr('現在有 {n} 位審查,還差 {k} 位。', { n: L.length, k: Math.max(1, Q.need - L.length) }) : tr('先按上面的「同意,開始做」,第一位審查開好後再開這一位。'))); say.setAttribute('role', 'status');
    return [sec('›', tr('第二位審查'), '', card(el('p', 'shint', tr(ok.length > 1 ? '每個任務都要兩位審過才算過。上面那一位之外,這裡再選一位;換不同品牌,比較不會漏看同一個地方。' : '每個任務都要兩位審過才算過。上面那一位之外,這裡再選一位。這台只有一家能審,換一張人格卡,看的角度比較不一樣。')), f, ...(L.length || Q.can_add ? [] : [ck]), say, ...code(), acts(g)))];
  }
  async function openSecond() {
    const X = LV.rev; if (X.busy || (!X.left && !X.brand)) return; X.busy = true; X.armed = false; LV.code = ''; const say = (t) => { X.say = t; draw(1); }; X.say = ''; drawNow();
    try {
      let id = X.left && X.left.seat, T1 = X.left && X.left.tasks, more = '';
      if (!id) { // 還沒開:開一位。開好、任務沒交成的,下一次只重交給同一位,不再開
        T1 = arr(review().tasks).slice(); if (!T1.length) return say(tr('還沒有任務可以審。'));
        const o = await openSeat(X.brand, X.persona, say); if (!o.seat || o.why) return say(o.why);
        id = o.seat.seat_id; more = [o.queued, o.paid].filter(Boolean).join(' ');
      }
      const n = nameAt(id), no = []; say(tr('正在把任務交給 {n}…', { n })); let w = '';
      for (const item of T1) { const r = await act({ type: 'dev_flow_item_assign', item, role: 'review', seat: id }); if (!r.ok) { no.push(item); w = why(r); } }
      X.left = no.length ? { seat: id, tasks: no } : null;
      X.say = [no.length ? tr('{n} 開好了,但有 {k} 個任務沒交給它:{w}', { n, k: no.length, w }) : tr('{n} 會一起審,{k} 個任務。', { n, k: T1.length }), more].filter(Boolean).join(' ');
      document.dispatchEvent(new CustomEvent('dfw:did'));
    } finally { X.busy = false; await fresh(); }
  }
  // 按「同意,開始做」時勾了要第二位:記住,第一位審查開好、任務派完就開;沒開成要說
  async function after() {
    const X = LV.rev; await fresh(); if (byTeam()) X.armed = false; if (!X.armed || !X.want || X.busy) return; const Q = review(), kind = String((nextOf('next') || {}).kind || '');
    if (Q.can_add) { if (twoRows()) { X.armed = false; return; } return openSecond(); }
    if (arr(Q.seats).length > 1) X.armed = false; else if (!arr(Q.seats).length && kind && !/^(agree_team|make_team|confirm_tests)$/.test(kind)) { X.say = tr('第一位審查沒有開成,第二位先不開。開好第一位再按下面這一顆。'); draw(1); }
  }
  function wayCard() { const f = BOOKS[0]; if (!f || !f.cells || !f.cells.length) return []; const w = flowV(0), b = btn(tr('改規章、換一種'), () => $i('rule').click()); w.classList.add('lvflow'); w.onclick = () => $i('rule').click(); return [sec('›', tr('照哪一種做'), f.n + ' · ' + tr('{n} 步', { n: f.cells.length }), card(w, el('p', 'shint', tr('點一步,到「流程規章」看它要做什麼、要守什麼')), acts(b)))]; }

  // ── 完成:你要試的 ──
  function tryList() {
    const W = arr(LV.wait && LV.wait.waiting).filter((w) => w && (w.kind === 'accept' || w.kind === 'answer') && w.item), M = ALL.filter((n) => n.k === '小項'); if (!M.length) return []; // R22:鍵在 r40-flow-core.js(樹的層級)
    const under = (n) => [n, ...n.kids.flatMap(under)];
    return [sec('›', tr('你要試的'), tr('等你叫的時候再試;一次一項'), table('48px minmax(120px,1fr) minmax(0,1.4fr) 132px', ['', tr('小項'), tr('照這個試'), tr('現在')], M.map((n) => { const w = W.find((x) => under(n).some((y) => y.id === x.item)), b = w && btn(tr('去試'), () => { go(4); document.dispatchEvent(new CustomEvent('dfw:lead', { detail: { kind: w.kind, item: w.item } })); }, 1); if (b) { b.type = 'button'; b.title = tr('等你試'); } return [dim(n.no), el('b', '', n.name), el('span', 'lvtest', n.test || '—'), b || dim(state(n) === 3 ? tr('做好了') : tr('還沒做完'))]; })))];
  }

  // ── 一站一站 ──
  const head = (t) => { const h = el('div', 'shead'); h.append(el('b', '', t)); return h; };
  const V0 = V.slice();
  const TOP = [() => talkTop(), () => [], () => splitTop(), () => [...oldNote(), ...queueBar(), ...wayCard(), ...secondReviewer()], () => { const o = V0[4](), k = o.find((x) => x.classList && x.classList.contains('kp')); return [...queueBar(), ...(k ? [k] : []), lives()]; }, () => tryList(), () => []];
  function top(k) { return [head(k === 6 ? tr('流程規章') : T.name), ...(LV.bad ? [el('p', 'lvwarn', tr('讀不到這個專案的流程,重新整理再試一次。'))] : k < 6 ? nextBar(k) : []), ...TOP[k]()]; }
  const bookOnly = () => [head(tr('流程規章')), el('p', 'lvwarn', tr('要改規章,先開一個專案;這裡先給你看現在有哪幾種。')), ...BOOKS.map((b, i) => sec('›', b.n, tr('{n} 步', { n: b.cells.length }), card(flowV(i))))];
  for (let k = 0; k <= 6; k++) V[k] = () => {
    if (k === 6) return LV.on ? top(6) : tok() ? bookOnly() : V0[6]();
    if (!LV.on || demo) return V0[k]();
    if (k === 4 && cur) { const o = V0[4](), b = btn(tr('這一項能做的事'), () => openCard(cur), 1); b.type = 'button'; o.splice(1, 0, acts(b)); return o; }
    return top(k);
  };
  const openCard = (n) => { if (n && n.id) document.dispatchEvent(new CustomEvent('dfw:open-card', { detail: { id: n.id } })); };

  const nav0 = nav;
  nav = function () {
    if (!LV.on || demo) return nav0();
    const n = $i('nav'), s = stageNow(), at = pg === 6 ? -1 : cur ? 4 : pg; n.textContent = '';
    N.forEach((t, k) => {
      const done = s === 5 || (k < s && arr(FL.walked).includes(k)) || (k < s && k >= 4), w = waitsAt(k).length, b = el('button', (done ? 'past' : k === s ? 'cur' : '') + (k === at ? ' on' : ''));
      b.append(el('i', '', k + 1), el('b', '', t), el('small', w ? 'lvw' : '', w ? tr('等你 {n}', { n: w }) : SUB[k] || '')); b.type = 'button'; b.title = tr('看「{s}」', { s: t }); if (k === at) b.setAttribute('aria-current', 'step'); b.dataset.f = 'lvn' + k; b.onclick = () => go(k); n.append(b);
    });
  };

  // 正在打字、正在選:多行、單行的格子和選單;勾選框、按鈕、選檔案不算
  const typing = () => { const a = document.activeElement; return !!a && $i('body').contains(a) && (/^(TEXTAREA|SELECT)$/.test(a.tagName) || (a.tagName === 'INPUT' && !/^(checkbox|radio|button|submit|file|range|color)$/.test(a.type || 'text'))); };
  // 人自己按的、自己選的:馬上畫(選單選完焦點還在選單上;有的瀏覽器按鈕不拿焦點)
  function drawNow() { LV.must = true; draw(1); }
  const draw0 = draw;
  draw = function (stay) {
    if (LV.off) return offPage();
    if (tok() && demo && demo.pid && !demo.wait && !demo.err) { if (demo.pid !== FL.project) return toProject(String(demo.pid)); demo = null; pg = LV.at; } // 真的專案都在自己那一頁走,不走示範的畫面
    if (LV.on && !demo && !cur && pg === 4 && LV.at !== 4) pg = LV.at; // 左邊按回整個專案:回到剛才看的那一站
    const must = LV.must; LV.must = false; if (LV.on && stay && !must && typing()) { LV.due = true; side(); nav(); return flows(); } // 正在打字、正在選:先不換,離開那一格再畫
    LV.due = false; const f = document.activeElement && $i('body').contains(document.activeElement) ? document.activeElement.dataset.f : '';
    draw0(stay); if (f) { const e = [...$i('body').querySelectorAll('[data-f]')].find((x) => x.dataset.f === f); if (e) e.focus({ preventScroll: true }); }
    show();
  };
  $i('body').addEventListener('focusout', () => setTimeout(() => { if (LV.due && !typing()) draw(1); }, 0));
  // 看完整記錄、點兩下:用真的卡片(寫的、審的、時間、用量、能做的事),不用 flow.js 那張(負責的人是寫死的)
  const open10 = open1; open1 = function (n) { return LV.on && n && n !== T && cur === n ? openCard(n) : open10(n); };
  let was = 4; $i('rule').onclick = () => { if (LV.on) { if (pg !== 6) { was = pg; LV.at = pg = 6; } else LV.at = pg = was === 6 ? 4 : was; cur = null; demo = null; } else pg = pg === 6 ? 4 : 6; draw(); };

  // ── 外掛關著:六站、開 AI、送出都不出現;開著時中途被關,收掉畫面、停下、說明 ──
  function turnOff() {
    if (LV.off) return; LV.off = true; LV.on = false; clearTimeout(tm); demo = null; cur = null;
    draw(); if (!host) return;
    host.hidden = true; host.inert = true; const c = $i('lvCard'); if (c) { c.hidden = true; c.inert = true; }
    location.reload(); // 完整頁那幾支還接著事件串流:整頁重開,它們就都停了(重開之後這裡一樣是關著的說明)
  }
  function offPage() {
    if (!host) css('r40-flow-live.css'); // 直接打網址、外掛關著:樣式還沒載,左邊會空一欄
    $i('mid').classList.add('lvoff'); $i('side').textContent = ''; $i('nav').textContent = ''; $i('nav').hidden = true; $i('rule').hidden = true; $i('mark').textContent = '';
    const a = btn(tr('開好了,再看一次'), () => location.reload(), 1); a.type = 'button';
    $i('body').replaceChildren(head(tr('AI 開發流程外掛關著')), card(one(tr('專案的六站是這個外掛的功能。外掛關著時,這裡什麼都不會做,已經存好的專案都還在。')), el('p', 'shint', tr('按左下角「功能」,在「外掛」打開「AI 開發流程」,再回來這裡。')), acts(a)));
  }

  // ── 完整頁的那些區塊:放進右邊,跟著上面那一排站 ──
  let host = null, synced = false;
  function show() {
    if (!host) return; const on = LV.on && !demo && !cur; host.hidden = !on; $i('mid').classList.toggle('lv', LV.on); if (!on) return;
    host.dataset.at = pg === 6 ? 'rules' : AT[pg]; const b = pg === 6 ? $i('dfRulesGo') : document.querySelector('#dfStations [data-at="' + AT[pg] + '"]'), is = pg === 6 ? b && b.getAttribute('aria-pressed') === 'true' : b && b.classList.contains('on');
    if (b && !is) { synced = true; b.click(); synced = false; }
  }
  function follow() { // 完整頁自己換站(按「去看」、打開專案時停在做到的那一站):上面那一排跟著
    if (synced || !LV.on || demo) return; const r = $i('dfRulesGo').getAttribute('aria-pressed') === 'true', b = document.querySelector('#dfStations .dfstb.on'), k = r ? 6 : b ? AT.indexOf(b.dataset.at) : -1;
    if (k >= 0 && k !== pg) { cur = null; LV.at = pg = k; draw(1); }
  }
  // 選單裡不能選的:照樣列,寫原因
  function guard() {
    const c = $i('dfCollectorSel'); if (c) for (const o of c.options) { const s = seatRow(o.value), x = said(nextOf('collect'), 'seat', o.value), no = s && x && !x.can; if (s) { const t = seatName(s) + (no ? ' · ' + whyOf(x) : ''); if (o.textContent !== t) o.textContent = t; } if (o.disabled !== !!no) o.disabled = !!no; }
    const mark = (sel) => { for (const o of sel.options) if (!o.disabled && said(review().brands, 'brand', o.value) && revWhy(o.value)) { o.disabled = true; o.textContent = brandOf(o.value) + ' · ' + revWhy(o.value); } };
    const tm = [...document.querySelectorAll('#dfTeamBody > .dftm')], rv = tm[tm.length - 1]; if (rv && !rv.querySelector('.dfpick')) { const b = rv.querySelector('select'); if (b) mark(b); }
    for (const row of document.querySelectorAll('#lvHost .dfln')) { const S = row.querySelectorAll('select'); if (S.length > 2 && S[0].value === 'review' && [...S[0].options].some((o) => o.value === 'tester')) mark(S[1]); }
    // 負責拆解的選單停在現在那一位,不停在清單第一位(順手按下去會叫到別人)
    const br = $i('dfBreakerSel'), who = LV.split && LV.split.breaker, id = who ? seatId(typeof who === 'string' ? who : who.seat) : ''; if (br && id && br.dataset.lv !== id && [...br.options].some((o) => o.value === id)) { br.value = id; br.dataset.lv = id; }
    // 照舊草稿拆的那一份:確認怎麼試、存隊伍、同意都先按不下去(AIB 也會擋),不讓人白驗證一次
    const old = !!(LV.next && LV.next.outdated === true); for (const b of document.querySelectorAll('#dfSplitTree .dfbtns .k, #dfTeamBody .k')) if (old && !b.disabled) { b.disabled = true; b.dataset.lvold = '1'; b.title = tr('草稿改過了,要等 AI 照新的草稿重新拆好'); } else if (!old && b.dataset.lvold) { b.disabled = false; delete b.dataset.lvold; b.title = ''; }
    // 給 AI 看的那一則(收整理的說明)不放在對話裡
    for (const li of document.querySelectorAll('#dfPosts [data-post]')) if (LV.intro && LV.intro.has(li.dataset.post) !== li.hidden) li.hidden = LV.intro.has(li.dataset.post);
  }

  async function mount() {
    const r = await fetch('../dev-flow.html', { cache: 'no-store', credentials: 'same-origin' }).catch(() => null), doc = r && r.ok ? new DOMParser().parseFromString(await r.text(), 'text/html') : null, main = doc && doc.querySelector('.dfmain'), bar = doc && doc.querySelector('.dfbar'); if (!main) return false;
    for (const l of doc.querySelectorAll('link[rel=stylesheet]')) { const h = l.getAttribute('href'); if (h && h !== 'ws.css') css('../' + h); }
    css('r40-flow-live.css');
    host = el('div', 'dfw'); host.id = 'lvHost'; host.hidden = true; const gone = el('div'); gone.hidden = true; if (bar) gone.append(document.importNode(bar, true)); host.append(gone, document.importNode(main, true)); $i('body').after(host);
    const cd = host.querySelector('#dfCard'); if (cd) { const w = el('div', 'dfw'); w.id = 'lvCard'; w.append(cd); document.body.append(w); } // 卡片蓋在整頁上,看別的畫面時也打得開
    const say = host.querySelector('#dfSayText'); if (say) { const K = 'aib.r40.flow.say.' + FL.project; try { say.value = sessionStorage.getItem(K) || ''; } catch (e) { /* 讀不到就是空的 */ } addEventListener('pagehide', () => { try { if (say.value) sessionStorage.setItem(K, say.value); else sessionStorage.removeItem(K); } catch (e) { /* 存不了 */ } }); }
    // 完整頁那幾支開頁時各自看一次工作區的語言;這一頁要跟外框同一個 ⇒ 只在它們載入的那一下答外框的,不改存著的那一份
    const P = Object.getPrototypeOf(localStorage), get = P.getItem, L = lg(); P.getItem = function (k) { return k === 'aib.ws.lang' ? L : get.call(this, k); };
    let ok = true;
    try { for (const s of doc.querySelectorAll('script[src]')) { const h = s.getAttribute('src'); if (!/^[a-z-]+\.js$/.test(h) || h === 'aib-page.js' || h === 'dropguard.js') continue; if (!(await load('../' + h))) ok = false; } } finally { P.getItem = get; }
    document.documentElement.lang = L;
    if (!ok) return false;
    document.addEventListener('dfw:event', (e) => { const b = String(e.detail || ''); heard(b); if (/"type":"(dev_flow\.|seat\.|session\.|thread\.posted|queue\.)/.test(b)) poke(); });
    document.addEventListener('dfw:again', poke); document.addEventListener('dfw:did', after);
    new MutationObserver(follow).observe(host.querySelector('.dfpane'), { subtree: true, attributes: true, attributeFilter: ['aria-current', 'aria-pressed'] });
    let q = 0; new MutationObserver(() => { if (!q) q = requestAnimationFrame(() => { q = 0; guard(); }); }).observe(host, { subtree: true, childList: true });
    document.dispatchEvent(new CustomEvent('dfw:go', { detail: { id: FL.project, name: T.name } }));
    return true;
  }
  const css = (h) => { const l = document.createElement('link'); l.rel = 'stylesheet'; l.href = h; document.head.append(l); };
  const load = (h) => new Promise((ok) => { const s = document.createElement('script'); s.src = h; s.onload = () => ok(true); s.onerror = () => ok(false); document.body.append(s); });

  // ── 重讀:事件來了、自己做完事、回到前景;一串事件只讀一次,藏起來不讀 ──
  let tm = 0, busy = null, dirty = false;
  function poke() { if (document.hidden) { dirty = true; return; } clearTimeout(tm); tm = setTimeout(() => refresh(), 700); }
  async function read() {
    const p = D + '/projects/' + encodeURIComponent(FL.project), g = async (x) => { const r = await call('GET', x); return r.ok ? r.body : null; };
    const [w, t, s, m, x] = await Promise.all([g(p + '/waiting'), g(p + '/talk'), g(p + '/breakdown'), g(p + '/team'), g(p + '/next'), readSeats()]);
    LV.wait = w || LV.wait; LV.talk = t || LV.talk; LV.split = s || LV.split; LV.team = m || LV.team; LV.next = x || LV.next; LV.stale = !x && !!LV.next; LV.bad = !w && !LV.wait;
    const kd = x && x.next ? String(x.next.kind) + ' ' + String(x.next.seat || '') : LV.askKind; if (kd !== LV.askKind) { if (LV.askKind && !LV.asking) LV.ask = ''; LV.askKind = kd; }
    if (LV.rev.left && !LV.rev.busy && LV.seats.length && !seatRow(LV.rev.left.seat)) LV.rev.left = null; // 交到一半那一位收起來了:放掉,才能開別位
    if (x && LV.team && LV.team.team && !arr(review().seats).length) LV.rev.armed = true; // 看過「一位審的都還沒有」:之後第一位一開好,就輪到第二位
    if (LV.talk && LV.talk.talk) { const th = await g('/api/v1/threads/' + encodeURIComponent(LV.talk.talk.thread_id)); if (th) LV.intro = new Set(arr(th.posts).filter((x) => x && (x.auto === 'collector_intro' || x.flow === 'collector_intro')).map((x) => String(x.message_id || ''))); }
  }
  function refresh(now1) {
    if (busy) { dirty = true; return busy; }
    busy = (async () => {
      try { await read(); if (LV.on) draw(1); guard(); if (!now1 || FL._T) { await FL.load(FL.project); await FL.fill(); regrow(); FL.stage = stageNow(); } } catch (e) { FL.errors.push(String(e.message || e)); } finally { busy = null; }
      if (LV.on) { draw(1); guard(); }
      if (dirty && !document.hidden) { dirty = false; poke(); }
    })(); return busy;
  }
  // 做完一件事之後要的是新的:正在讀的那一次可能是之前的,等它完再讀一次
  async function fresh() { if (busy) await busy; return refresh(1); }
  document.addEventListener('visibilitychange', () => { if (!document.hidden && LV.on && dirty) { dirty = false; poke(); } });

  // ── 深淺色、語言跟外框 ──
  const O = outer(), theme = () => { const l = (O || document.documentElement).dataset.theme === 'light'; if (l) document.documentElement.dataset.theme = 'light'; else if (O) delete document.documentElement.dataset.theme; };
  if (O) { theme(); let L = lg(); new MutationObserver(() => { theme(); if (lg() !== L) { L = lg(); if (LV.on) location.reload(); else draw(1); } }).observe(O, { attributes: true, attributeFilter: ['data-theme', 'lang'] }); }

  window.r40live = { LV, tr, _TR: TR, _act: act, _heard: heard, _next: nextLine, _start: start, _openSeat: openSeat, _refresh: () => refresh(1), _after: after, _cards: readPersonas, _ready: null };
  if (!tok()) return;
  if (window.r40talk) window.r40talk.start = start;
  document.addEventListener('visibilitychange', () => { if (!document.hidden && !LV.off) call('GET', D + '/projects'); }); // 回到這一頁:外掛被關掉了就停下
  window.r40live._ready = (async () => {
    await call('GET', D + '/projects'); if (LV.off) return false; // 外掛關著:直接打網址也一樣,什麼都不出現
    if (!FL.real || !FL.project) { css('r40-flow-live.css'); if (!demo && FL.errors.length === 0) newOne(); return false; } // 一個專案都沒有:直接問想做什麼
    const h = held(); if (h && h.pid === FL.project) LV.first = String(h.t || '');
    LV.at = pg = Math.max(0, FL.stage); LV.on = true; draw();
    const ok = await mount(); if (!ok) { LV.bad = true; return draw(1), false; }
    await Promise.all([read(), readPersonas()]); if (LV.off) return false;
    LV.pick = []; LV.auto = !!(h && h.pid === FL.project && h.auto); draw(1); guard(); // 一位都不先勾:正在跑的 AI 多半在做別的事
    return true;
  })();
})();
