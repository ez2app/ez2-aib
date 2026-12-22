// r40 頭像左下「算力來源」小標(b58db 12-15;Andy 定，9ad07 SPEC-host-plugin-seat-source A)
// 右下 = AI 品牌(照舊);左下 = 這一席現在花哪一組帳號:API Key 畫鑰匙、訂閱(OAuth)畫循環箭頭，跟右下同大小。
//   顏色照實際：正常 / 快用完 / 到上限(aibd accounts[].level ok | near | full;訂閱的 5 小時 / 每週 ≥ 80% 這裡另算)；指定的那組到上限、暫用下一組 = 警告色。
//   滑過:哪一組、本月已用 / 上限(或 5 小時 / 每週 %)、指定或照順序。點小標 → 選這一席的來源:預設(照 AI 登入順序)或指定某一組。
//   點兩下頭像照舊「打開本席」:小標的點擊在捕獲階段就吃掉，不傳給頭像。
// 資料:acct_list 的 seat_running {席: 帳號 id | <家>:first}(實際在跑)、providers[].accounts;沒有 seat_running 這一席 = 小標不畫。
// 指定(18992 7c5dae45fc):acct_list.seat_pinned[席] = {id, label, state: on_pin | pin_full | pin_next_start | pin_gone};不在裡面 = 預設(照 AI 登入順序)。
//   換 = act seat_acct_pin {seat_id, id | null},一律要本人驗證(r40owner.act 叫驗證窗、帶 ticket 重送);回 {done, next_start} 或 {nothing}(就是現在這組)。
//   該席下次重開生效，對話照樣帶過去;帶 now ⇒ aibd 先列出會停掉什麼，本人確認後就停、換、接著做(回 switched / why)。佔著測試機、收據沒回、讀不到工作 ⇒ 409,一律不停。
//   多帳號接力沒開(relay_unavailable)⇒ 只能用主帳號(Andy 12-22),選項與鈕都不能按，寫原因。
//   舊 aibd 沒有 seat_pinned ⇒ 小標照畫實際來源，選窗寫「這個功能還沒接上」(seat_acct_order 已收掉，不接)。
// 畫法:shell.js 的 sav() 與對話框 chat-group40 的 av() 叫 tag(席)(r40-split S31 / r40-chat C29);資料一變只換已畫好的小標屬性，不叫整塊重畫。
(function () {
  'use strict';
  const tok = () => { try { return sessionStorage.getItem('aib.page_credential') || ''; } catch (e) { return ''; } };
  const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
  const post = (b) => fetch('/api/v1/act', { method: 'POST', headers: tabH({ Authorization: 'Bearer ' + tok(), 'Content-Type': 'application/json' }), body: JSON.stringify(b), cache: 'no-store', credentials: 'omit' })
    .then((r) => (r.ok ? r.json() : Promise.reject(new Error('HTTP ' + r.status))));
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  // R22 四語(b58db 12-17,9ad07 r41:跟 39ac5 的 r40data.tr 同一套):中文那句就是鍵,{x} 換成值;語言看 <html lang>,表裡沒有的照中文
  const TR = {
    en: { '你按了停止，所以沒有再開起來': 'you pressed Stop, so it was not started again', '按住 ⠿ 上下拖排這一席自己的順序:第 1 組最先用，它到上限就照順序暫用下一組，小標變警告色，恢復後這一席下次重開回到它。改這裡 = 改花哪一組的錢，要本人驗證。': 'Hold ⠿ and drag to set this seat’s own order: account 1 is used first; at its limit the next in order is used for now and the badge turns to a warning colour, and once it recovers this seat goes back to it at its next restart. Changing this changes whose money is spent, so you confirm it yourself.', '「現在就換」會先停下這一席正在做的事，再用新帳號開一段新的對話:這一家換帳號不會把前面的對話帶過去。按下去會先列出要停掉什麼，你確認了才停。': '“Switch now” first stops what this seat is doing, then starts a new conversation on the new account: with this provider the earlier conversation does not carry over. It lists what will be stopped, and stops only after you confirm.', '換好了:這一席下次重開時用「{w}」。': 'Done: this seat uses "{w}" from its next restart.', '好，下一輪就會再試這一組。': 'OK, this one is tried again on the next turn.', '換好了:這一席已經用「{w}」開了一段新的對話。': 'Done: this seat has started a new conversation on "{w}".', '手上的工作': 'What it is doing', '手上沒有工作': 'Nothing is being worked on', '正在做的這一輪會停掉': 'The turn it is working on will be stopped', '背景的 {n} 個程式會停掉': '{n} background programs will be stopped', '這一席現在停著，會直接用新帳號開起來': 'This seat is stopped now and will be started on the new account', '確認後才停下這一席，換好帳號再接著同一段對話': 'It is stopped only after you confirm, then carries on in the same conversation on the new account', '確認後才停下這一席;這一家換帳號會開一段新的對話，前面的對話不會帶過去': 'It is stopped only after you confirm; with this provider a new conversation starts and the earlier one does not carry over', '它剛剛又開始做事，跟你看到的不一樣，所以沒有停;再按一次會重新列給你看': 'it began something you were not shown, so it was not stopped; press again to see the new list', '帳號剛有變動，請關掉再打開這個窗': 'the accounts just changed; close and open this window again', '這組帳號已經不在了': 'that account is gone', 'AIB 寫不進帳號紀錄': 'AIB could not write the account record', '有測試機沒回應，不知道這一席有沒有佔著，所以沒有停它;等測試機連得上，或讓它下次重開再換': 'a test machine did not answer, so whether this seat holds it is unknown and it was not stopped; try once the machine answers, or let it switch at its next restart', '先用這組': 'Used first', '點一下:這一席先用這組': 'Click: this seat uses this one first', '往前': 'Move up', '往後': 'Move down', '把「{n}」往前': 'Move "{n}" up', '把「{n}」往後': 'Move "{n}" down', '目前沒有開「多帳號接力」，這一席只能用主帳號:到上限會停下來，不會自動換。現在用別組的話，下次重開會回到主帳號。選帳號要打開後才能用;以前選的都留著。': 'Multi-account relay is off right now, so this seat can only use the main account: it stops at the limit instead of switching. If it is on another account now, it goes back to the main one at its next restart. Choosing an account needs the relay on; what you chose before is kept.', '目前沒有多帳號接力，這一席只能用主帳號:到上限會停下來，不會自動換。現在用別組的話，下次重開會回到主帳號。': 'Multi-account relay is not available right now, so this seat can only use the main account: it stops at the limit instead of switching. If it is on another account now, it goes back to the main one at its next restart.', '現在就換': 'Switch now', '下次重開再換': 'Switch at next restart', '「現在就換」會先停下這一席正在做的事，換好帳號再接著同一段對話;按下去會先列出要停掉什麼，你確認了才停。': '“Switch now” first stops what this seat is doing, then carries on in the same conversation on the new account. It lists what will be stopped, and stops only after you confirm.', '這把 Key 沒有能擋住花費的上限:換過去後會一直花，到你換掉為止。要有上限，先到「AI 登入」設。': 'Nothing caps what this key spends: once switched, it keeps spending until you change it. For a cap, set one under “AI sign-in” first.', '把 {s} 現在就換到「{w}」': 'Switch {s} to "{w}" now', '換好了:這一席已經用「{w}」接著做。': 'Done: this seat is now going on with "{w}".', '選好了，但現在沒換成:{w}。這一席下次重開時用「{p}」。': 'Saved, but it did not switch now: {w}. This seat uses "{p}" from its next restart.', '多帳號接力沒開': 'multi-account relay is off', '目前沒有多帳號接力': 'multi-account relay is not available right now', '那一組現在到上限或已停用': 'that one is at its limit or disabled now', '這一席要由你自己停下再開': 'you have to stop and start this seat yourself', '它佔著測試機，或在排隊;用完再換': 'it holds a test machine or is queued for one; switch when it is done', '它有收據還沒回來;等它回來再換': 'a receipt of its work is still under way; switch when it is back', '讀不到它現在在做什麼，所以沒有停它': 'what it is doing could not be read, so it was not stopped', '沒確認它停好了': 'it was not confirmed as stopped', '它正在重開，等一下再換': 'it is restarting; try again in a moment', '停好了，但沒有開起來;請在左欄「已關閉的 AI」按「再啟動」': 'it was stopped but did not start; press “Start again” under “Closed AIs” on the left', '帳號名稱太長，驗證窗寫不下;先到「AI 登入」改短': 'the account’s name is too long for the check window; shorten it under “AI sign-in” first', '到「外掛」打開': 'Turn it on under Plugins', '已指定「{p}」，但「多帳號接力」沒開，先不會用': '"{p}" is chosen, but multi-account relay is off, so it is not used yet', '正在用': 'In use', '付款有問題': 'Payment problem', '登入失效': 'Login no longer valid', '設了上限才會自動用;在這裡排第一就會用它，花費沒有上限': 'Used automatically only with a cap; put first here it is used, with no spending cap', '算不出花費，不會自動用;在這裡排第一才用': 'Its cost cannot be counted, so it is never used automatically; only when put first here', '主帳號': 'Main account', '{p} 原本的登入': '{p} original sign-in', '訂閱': 'Subscription', '已停用': 'Disabled', '本月已用 {a} / 上限 {b}': 'Used {a} of {b} this month', '本月已用 {a} · 沒設上限': 'Used {a} this month · no cap', '本月用量 —': 'Usage this month —', '5 小時已用 {n}%': '{n}% of 5 hours used', '每週已用 {n}%': '{n}% of the week used', '用量 —': 'Usage —', '到上限 · {t} 恢復': 'At limit · back at {t}', '到上限': 'At limit', '算力來源:{n}({h})': 'Compute source: {n} ({h})', '指定的那組到上限，暫用下一組(指定的是「{p}」{l})': 'The chosen one is at its limit; using the next one for now (chosen: "{p}"{l})', '指定的那組已移除，照順序(原本指定「{p}」;點小標重新選)': 'The chosen one was removed; going in order (it was "{p}"; click the badge to choose again)', '已指定「{p}」:下次重開這一席才換': 'Chosen "{p}": switches when this seat next restarts', '這一席指定用這一組': 'This seat is set to use this one', '照 AI 登入的順序': 'In AI sign-in order', '點這個小標換來源': 'Click this badge to change the source', '點這裡換來源': 'Click here to change the source', '算力來源': 'Compute source', '暫用下一組': 'Using the next one', '指定': 'Chosen', '照順序': 'In order', '現在': 'Now', '預設(照 AI 登入順序)': 'Default (AI sign-in order)', '排前面的到上限才換下一組': 'Moves to the next only when the one ahead hits its limit', '{s} 用哪一組算力': 'Compute source for {s}', '現在在用:{n}({h})': 'In use now: {n} ({h})', ' 指定來源:這個功能還沒接上': ' Choosing a source: not connected yet', '關閉': 'Close', '取消': 'Cancel', '送出中…': 'Sending…', '把 {s} 的算力來源換成「{w}」': 'Change the compute source of {s} to "{w}"', '指定的就是現在這一組，沒有改。': 'That is already the chosen one; nothing changed.', '換好了:這一席下次重開時用「{w}」,對話照樣帶過去。': 'Done: this seat uses "{w}" from its next restart, and the conversation carries over.', '沒有換:{w}': 'Not changed: {w}', '連不上': 'Cannot connect' },
    ja: { '你按了停止，所以沒有再開起來': '停止を押したため、再び起動していません', '按住 ⠿ 上下拖排這一席自己的順序:第 1 組最先用，它到上限就照順序暫用下一組，小標變警告色，恢復後這一席下次重開回到它。改這裡 = 改花哪一組的錢，要本人驗證。': '⠿ を押したまま動かすと、この席だけの順番にできます。1 番を先に使い、上限になると次を一時的に使ってバッジが警告色になり、回復すると次の再起動で戻ります。ここを変えると費用の出どころが変わるため、本人確認が必要です。', '「現在就換」會先停下這一席正在做的事，再用新帳號開一段新的對話:這一家換帳號不會把前面的對話帶過去。按下去會先列出要停掉什麼，你確認了才停。': '「今すぐ切り替える」は、この席の作業をいったん止め、新しいアカウントで新しい会話を始めます。この会社ではそれまでの会話は引き継がれません。止めるものを先に表示し、確認してから止めます。', '換好了:這一席下次重開時用「{w}」。': '変更しました。この席は次の再起動から「{w}」を使います。', '好，下一輪就會再試這一組。': '次のターンでこのアカウントをもう一度試します。', '換好了:這一席已經用「{w}」開了一段新的對話。': '切り替えました。この席は「{w}」で新しい会話を始めました。', '手上的工作': '今の作業', '手上沒有工作': '作業はありません', '正在做的這一輪會停掉': '作業中のターンは止まります', '背景的 {n} 個程式會停掉': 'バックグラウンドの {n} 個のプログラムは止まります', '這一席現在停著，會直接用新帳號開起來': 'この席は今止まっているため、新しいアカウントでそのまま起動します', '確認後才停下這一席，換好帳號再接著同一段對話': '確認してからこの席を止め、アカウントを替えて同じ会話を続けます', '確認後才停下這一席;這一家換帳號會開一段新的對話，前面的對話不會帶過去': '確認してからこの席を止めます。この会社では新しい会話になり、それまでの会話は引き継がれません', '它剛剛又開始做事，跟你看到的不一樣，所以沒有停;再按一次會重新列給你看': '表示した後に新しい作業を始めたため、止めていません。もう一度押すと新しい内容を表示します', '帳號剛有變動，請關掉再打開這個窗': 'アカウントが変わりました。この画面を開き直してください', '這組帳號已經不在了': 'そのアカウントはもうありません', 'AIB 寫不進帳號紀錄': 'AIB がアカウントの記録に書き込めません', '有測試機沒回應，不知道這一席有沒有佔著，所以沒有停它;等測試機連得上，或讓它下次重開再換': 'テスト機が応答せず、この席が使用中か分からないため止めていません。つながってからもう一度試すか、次の再起動で切り替えてください', '先用這組': '最初に使う', '點一下:這一席先用這組': 'クリック:この席はこれを最初に使います', '往前': '上へ', '往後': '下へ', '把「{n}」往前': '「{n}」を上へ', '把「{n}」往後': '「{n}」を下へ', '目前沒有開「多帳號接力」，這一席只能用主帳號:到上限會停下來，不會自動換。現在用別組的話，下次重開會回到主帳號。選帳號要打開後才能用;以前選的都留著。': '今は「アカウントリレー」がオフなので、この席はメインアカウントしか使えません。上限になると止まり、自動では切り替わりません。今ほかのアカウントを使っている場合は、次の再起動でメインに戻ります。アカウントを選ぶにはオンにしてください。以前の選択は残っています。', '目前沒有多帳號接力，這一席只能用主帳號:到上限會停下來，不會自動換。現在用別組的話，下次重開會回到主帳號。': '今は「アカウントリレー」を使えないため、この席はメインアカウントしか使えません。上限になると止まり、自動では切り替わりません。今ほかのアカウントを使っている場合は、次の再起動でメインに戻ります。', '現在就換': '今すぐ切り替える', '下次重開再換': '次の再起動で切り替える', '「現在就換」會先停下這一席正在做的事，換好帳號再接著同一段對話;按下去會先列出要停掉什麼，你確認了才停。': '「今すぐ切り替える」は、この席の作業をいったん止め、アカウントを替えてから同じ会話を続けます。止めるものを先に表示し、確認してから止めます。', '這把 Key 沒有能擋住花費的上限:換過去後會一直花，到你換掉為止。要有上限，先到「AI 登入」設。': 'このキーの費用を止める上限はありません。切り替えると、変更するまで費用がかかり続けます。上限が必要なら、先に「AI ログイン」で設定してください。', '把 {s} 現在就換到「{w}」': '{s} を今すぐ「{w}」に切り替える', '換好了:這一席已經用「{w}」接著做。': '切り替えました。この席は「{w}」で続けています。', '選好了，但現在沒換成:{w}。這一席下次重開時用「{p}」。': '選択は保存しましたが、今は切り替わっていません:{w}。この席は次の再起動から「{p}」を使います。', '多帳號接力沒開': 'アカウントリレーがオフです', '目前沒有多帳號接力': '今はアカウントリレーを使えません', '那一組現在到上限或已停用': 'そのアカウントは今、上限か停止中です', '這一席要由你自己停下再開': 'この席は自分で止めて開き直す必要があります', '它佔著測試機，或在排隊;用完再換': 'テスト機を使用中か順番待ちです。終わってから切り替えてください', '它有收據還沒回來;等它回來再換': 'まだ戻っていないレシートがあります。戻ってから切り替えてください', '讀不到它現在在做什麼，所以沒有停它': '今の作業を読み取れないため、止めていません', '沒確認它停好了': '止まったことを確認できていません', '它正在重開，等一下再換': '再起動中です。少し待ってから切り替えてください', '停好了，但沒有開起來;請在左欄「已關閉的 AI」按「再啟動」': '止まりましたが、起動していません。左の「終了した AI」で「再起動」を押してください', '帳號名稱太長，驗證窗寫不下;先到「AI 登入」改短': 'アカウント名が長すぎて確認画面に入りません。「AI ログイン」で短くしてください', '到「外掛」打開': '「プラグイン」でオンにする', '已指定「{p}」，但「多帳號接力」沒開，先不會用': '「{p}」を指定済みですが、「アカウントリレー」がオフなのでまだ使いません', '正在用': '使用中', '付款有問題': '支払いに問題があります', '登入失效': 'ログインが無効です', '設了上限才會自動用;在這裡排第一就會用它，花費沒有上限': '自動で使うのは上限があるときだけです。ここで指定すると、上限なしで使います', '算不出花費，不會自動用;在這裡排第一才用': '費用が分からないため自動では使いません。ここで指定したときだけ使います', '主帳號': 'メインアカウント', '{p} 原本的登入': '{p} 元のログイン', '訂閱': 'サブスクリプション', '已停用': '停止中', '本月已用 {a} / 上限 {b}': '今月の使用 {a} / 上限 {b}', '本月已用 {a} · 沒設上限': '今月の使用 {a} · 上限なし', '本月用量 —': '今月の使用量 —', '5 小時已用 {n}%': '5 時間で {n}% 使用', '每週已用 {n}%': '週 {n}% 使用', '用量 —': '使用量 —', '到上限 · {t} 恢復': '上限到達 · {t} に回復', '到上限': '上限到達', '算力來源:{n}({h})': '計算リソース: {n}({h})', '指定的那組到上限，暫用下一組(指定的是「{p}」{l})': '指定したものが上限のため、次のものを一時使用(指定:「{p}」{l})', '指定的那組已移除，照順序(原本指定「{p}」;點小標重新選)': '指定したものは削除されたため順番どおり(元の指定「{p}」;バッジを押して選び直し)', '已指定「{p}」:下次重開這一席才換': '「{p}」を指定: この席を次に再起動したときに切り替え', '這一席指定用這一組': 'この席はこれを使うよう指定', '照 AI 登入的順序': 'AI ログインの順番どおり', '點這個小標換來源': 'このバッジを押して切り替え', '點這裡換來源': 'ここを押して切り替え', '算力來源': '計算リソース', '暫用下一組': '次を一時使用', '指定': '指定', '照順序': '順番どおり', '現在': '現在', '預設(照 AI 登入順序)': '既定(AI ログインの順番)', '排前面的到上限才換下一組': '前のものが上限になったら次へ', '{s} 用哪一組算力': '{s} が使う計算リソース', '現在在用:{n}({h})': '現在使用中: {n}({h})', ' 指定來源:這個功能還沒接上': ' ソースの指定: まだつながっていません', '關閉': '閉じる', '取消': 'キャンセル', '送出中…': '送信中…', '把 {s} 的算力來源換成「{w}」': '{s} の計算リソースを「{w}」に変更', '指定的就是現在這一組，沒有改。': 'すでにそれが指定されています。変更はありません。', '換好了:這一席下次重開時用「{w}」,對話照樣帶過去。': '完了: この席は次の再起動から「{w}」を使い、会話は引き継がれます。', '沒有換:{w}': '変更されませんでした: {w}', '連不上': '接続できません' },
    ko: { '你按了停止，所以沒有再開起來': '중지를 눌러서 다시 시작하지 않았습니다', '按住 ⠿ 上下拖排這一席自己的順序:第 1 組最先用，它到上限就照順序暫用下一組，小標變警告色，恢復後這一席下次重開回到它。改這裡 = 改花哪一組的錢，要本人驗證。': '⠿를 누른 채 끌면 이 자리만의 순서를 정할 수 있습니다. 1번을 먼저 쓰고, 한도에 도달하면 다음 것을 잠시 쓰며 배지가 경고색으로 바뀌고, 복구되면 다음에 다시 열 때 돌아갑니다. 여기를 바꾸면 어느 계정의 돈을 쓰는지가 바뀌므로 본인 확인이 필요하며.', '「現在就換」會先停下這一席正在做的事，再用新帳號開一段新的對話:這一家換帳號不會把前面的對話帶過去。按下去會先列出要停掉什麼，你確認了才停。': '「지금 전환」은 이 자리가 하던 일을 먼저 멈추고 새 계정으로 새 대화를 시작합니다. 이 회사는 계정을 바꾸면 이전 대화가 이어지지 않습니다. 무엇을 멈추는지 먼저 보여 주고, 확인한 뒤에만 멈춥니다.', '換好了:這一席下次重開時用「{w}」。': '바꿨습니다. 이 자리는 다음에 다시 열 때부터 「{w}」을(를) 씁니다.', '好，下一輪就會再試這一組。': '다음 차례에 이 계정을 다시 시도합니다.', '換好了:這一席已經用「{w}」開了一段新的對話。': '전환했습니다. 이 자리는 「{w}」(으)로 새 대화를 시작했습니다.', '手上的工作': '하고 있는 일', '手上沒有工作': '하고 있는 일이 없습니다', '正在做的這一輪會停掉': '지금 하는 차례는 멈춥니다', '背景的 {n} 個程式會停掉': '백그라운드 프로그램 {n}개가 멈춥니다', '這一席現在停著，會直接用新帳號開起來': '이 자리는 지금 멈춰 있어 새 계정으로 바로 시작합니다', '確認後才停下這一席，換好帳號再接著同一段對話': '확인한 뒤에 이 자리를 멈추고, 계정을 바꿔 같은 대화를 이어 갑니다', '確認後才停下這一席;這一家換帳號會開一段新的對話，前面的對話不會帶過去': '확인한 뒤에 이 자리를 멈춥니다. 이 회사는 새 대화가 시작되고 이전 대화는 이어지지 않습니다', '它剛剛又開始做事，跟你看到的不一樣，所以沒有停;再按一次會重新列給你看': '보여 드린 뒤에 새 작업을 시작해서 멈추지 않았습니다. 다시 누르면 새 목록을 보여 드립니다', '帳號剛有變動，請關掉再打開這個窗': '계정이 방금 바뀌었습니다. 이 창을 닫고 다시 여세요', '這組帳號已經不在了': '그 계정은 더 이상 없습니다', 'AIB 寫不進帳號紀錄': 'AIB가 계정 기록에 쓰지 못했습니다', '有測試機沒回應，不知道這一席有沒有佔著，所以沒有停它;等測試機連得上，或讓它下次重開再換': '테스트 기기가 응답하지 않아 이 자리가 쓰고 있는지 알 수 없어 멈추지 않았습니다. 기기가 연결되면 다시 하거나 다음에 다시 열 때 전환하세요', '先用這組': '먼저 사용', '點一下:這一席先用這組': '클릭: 이 자리는 이것을 먼저 씁니다', '往前': '위로', '往後': '아래로', '把「{n}」往前': '「{n}」을(를) 위로', '把「{n}」往後': '「{n}」을(를) 아래로', '目前沒有開「多帳號接力」，這一席只能用主帳號:到上限會停下來，不會自動換。現在用別組的話，下次重開會回到主帳號。選帳號要打開後才能用;以前選的都留著。': '지금은 「계정 릴레이」가 꺼져 있어 이 자리는 기본 계정만 쓸 수 있습니다. 한도에 도달하면 멈추고 자동으로 바뀌지 않습니다. 지금 다른 계정을 쓰고 있다면 다음에 다시 열 때 기본 계정으로 돌아갑니다. 계정을 고르려면 켜야 하며, 전에 고른 것은 그대로 남아 있습니다.', '目前沒有多帳號接力，這一席只能用主帳號:到上限會停下來，不會自動換。現在用別組的話，下次重開會回到主帳號。': '지금은 「계정 릴레이」를 쓸 수 없어 이 자리는 기본 계정만 쓸 수 있습니다. 한도에 도달하면 멈추고 자동으로 바뀌지 않습니다. 지금 다른 계정을 쓰고 있다면 다음에 다시 열 때 기본 계정으로 돌아갑니다.', '現在就換': '지금 전환', '下次重開再換': '다음에 다시 열 때 전환', '「現在就換」會先停下這一席正在做的事，換好帳號再接著同一段對話;按下去會先列出要停掉什麼，你確認了才停。': '「지금 전환」은 이 자리가 하던 일을 먼저 멈추고, 계정을 바꾼 뒤 같은 대화를 이어 갑니다. 무엇을 멈추는지 먼저 보여 주고, 확인한 뒤에만 멈춥니다.', '這把 Key 沒有能擋住花費的上限:換過去後會一直花，到你換掉為止。要有上限，先到「AI 登入」設。': '이 키의 지출을 막는 한도가 없습니다. 전환하면 바꿀 때까지 계속 지출됩니다. 한도가 필요하면 먼저 「AI 로그인」에서 설정하세요.', '把 {s} 現在就換到「{w}」': '{s}을(를) 지금 「{w}」(으)로 전환', '換好了:這一席已經用「{w}」接著做。': '전환했습니다. 이 자리는 「{w}」(으)로 이어서 하고 있습니다.', '選好了，但現在沒換成:{w}。這一席下次重開時用「{p}」。': '선택은 저장했지만 지금은 전환되지 않았습니다: {w}. 이 자리는 다음에 다시 열 때부터 「{p}」을(를) 씁니다.', '多帳號接力沒開': '계정 릴레이가 꺼져 있습니다', '目前沒有多帳號接力': '지금은 계정 릴레이를 쓸 수 없습니다', '那一組現在到上限或已停用': '그 계정은 지금 한도에 도달했거나 중지되었습니다', '這一席要由你自己停下再開': '이 자리는 직접 멈추고 다시 열어야 합니다', '它佔著測試機，或在排隊;用完再換': '테스트 기기를 쓰고 있거나 대기 중입니다. 끝난 뒤 전환하세요', '它有收據還沒回來;等它回來再換': '아직 돌아오지 않은 영수증이 있습니다. 돌아온 뒤 전환하세요', '讀不到它現在在做什麼，所以沒有停它': '지금 하는 일을 읽을 수 없어 멈추지 않았습니다', '沒確認它停好了': '멈췄는지 확인하지 못했습니다', '它正在重開，等一下再換': '다시 여는 중입니다. 잠시 후 전환하세요', '停好了，但沒有開起來;請在左欄「已關閉的 AI」按「再啟動」': '멈췄지만 시작되지 않았습니다. 왼쪽 「닫힌 AI」에서 「다시 시작」을 누르세요', '帳號名稱太長，驗證窗寫不下;先到「AI 登入」改短': '계정 이름이 너무 길어 확인 창에 들어가지 않습니다. 「AI 로그인」에서 줄이세요', '到「外掛」打開': '「플러그인」에서 켜기', '已指定「{p}」，但「多帳號接力」沒開，先不會用': '「{p}」을(를) 지정했지만 「계정 릴레이」가 꺼져 있어 아직 쓰지 않습니다', '正在用': '사용 중', '付款有問題': '결제 문제', '登入失效': '로그인 무효', '設了上限才會自動用;在這裡排第一就會用它，花費沒有上限': '한도가 있을 때만 자동으로 씁니다. 여기서 지정하면 한도 없이 씁니다', '算不出花費，不會自動用;在這裡排第一才用': '비용을 알 수 없어 자동으로 쓰지 않습니다. 여기서 지정할 때만 씁니다', '主帳號': '기본 계정', '{p} 原本的登入': '{p} 원래 로그인', '訂閱': '구독', '已停用': '사용 중지됨', '本月已用 {a} / 上限 {b}': '이번 달 사용 {a} / 한도 {b}', '本月已用 {a} · 沒設上限': '이번 달 사용 {a} · 한도 없음', '本月用量 —': '이번 달 사용량 —', '5 小時已用 {n}%': '5시간 {n}% 사용', '每週已用 {n}%': '주간 {n}% 사용', '用量 —': '사용량 —', '到上限 · {t} 恢復': '한도 도달 · {t}에 복구', '到上限': '한도 도달', '算力來源:{n}({h})': '컴퓨팅 소스: {n}({h})', '指定的那組到上限，暫用下一組(指定的是「{p}」{l})': '지정한 것이 한도라 다음 것을 임시 사용(지정:「{p}」{l})', '指定的那組已移除，照順序(原本指定「{p}」;點小標重新選)': '지정한 것이 삭제되어 순서대로 사용(원래 지정「{p}」;배지를 눌러 다시 선택)', '已指定「{p}」:下次重開這一席才換': '「{p}」 지정: 이 자리를 다음에 다시 시작할 때 전환', '這一席指定用這一組': '이 자리는 이것을 쓰도록 지정됨', '照 AI 登入的順序': 'AI 로그인 순서대로', '點這個小標換來源': '이 배지를 눌러 소스 변경', '點這裡換來源': '여기를 눌러 소스 변경', '算力來源': '컴퓨팅 소스', '暫用下一組': '다음 것 임시 사용', '指定': '지정', '照順序': '순서대로', '現在': '현재', '預設(照 AI 登入順序)': '기본(AI 로그인 순서)', '排前面的到上限才換下一組': '앞의 것이 한도에 도달해야 다음으로', '{s} 用哪一組算力': '{s}의 컴퓨팅 소스', '現在在用:{n}({h})': '지금 사용 중: {n}({h})', ' 指定來源:這個功能還沒接上': ' 소스 지정: 아직 연결되지 않음', '關閉': '닫기', '取消': '취소', '送出中…': '보내는 중…', '把 {s} 的算力來源換成「{w}」': '{s}의 컴퓨팅 소스를 「{w}」(으)로 변경', '指定的就是現在這一組，沒有改。': '이미 지정된 것이라 바꾸지 않았습니다.', '換好了:這一席下次重開時用「{w}」,對話照樣帶過去。': '완료: 이 자리는 다음 재시작부터 「{w}」을(를) 쓰고 대화는 그대로 이어집니다.', '沒有換:{w}': '변경되지 않음: {w}', '連不上': '연결할 수 없음' },
  };
  const lgOf = () => { const l = String((document.documentElement && document.documentElement.lang) || 'zh-TW'); return TR[l] ? l : TR[l.split('-')[0]] ? l.split('-')[0] : ''; };
  const tr = (k, v) => { const T = TR[lgOf()], o = (T && T[k]) || k; return v ? o.replace(/\{(\w+)\}/g, (m, x) => (x in v ? String(v[x]) : m)) : o; };
  const NAME = { claude: 'Claude', codex: 'Codex', agy: 'Antigravity', grok: 'Grok', copilot: 'Copilot', gemini: 'Gemini' };
  const nowS = () => Math.floor(Date.now() / 1000);
  const p2 = (n) => String(n).padStart(2, '0');
  const when = (u) => { const d = new Date(u * 1000), t = new Date(); return (d.toDateString() === t.toDateString() ? '' : (d.getMonth() + 1) + '/' + d.getDate() + ' ') + p2(d.getHours()) + ':' + p2(d.getMinutes()); };
  const usd = (v) => '$' + (Math.round(Number(v) * 100) / 100).toFixed(2);

  // 指定的讀寫(18992 7c5dae45fc seat_pinned / seat_acct_pin)
  const PIN = {
    can: (d) => !!d && !!d.seat_pinned && typeof d.seat_pinned === 'object' && !Array.isArray(d.seat_pinned),
    get(d, key) { const v = PIN.can(d) ? d.seat_pinned[key] : null; return v && typeof v === 'object' && typeof v.id === 'string' && v.id ? v : null; },
    act: (key, id, now, ids) => ['seat_acct_pin', Object.assign({ seat_id: key }, ids ? { ids } : { id: id || null }, now ? { now: true } : {})], // now = 「現在就換」:停下這一席、換好接著同一段對話
  };

  let D = null, at = 0, loading = null;
  const load = (force) => {
    if (!force && D && Date.now() - at < 60000) return Promise.resolve(D);
    if (loading) return loading;
    loading = post({ type: 'acct_list' }).then((r) => { D = r && typeof r === 'object' ? r : null; at = Date.now(); return D; }, () => D).finally(() => { loading = null; paint(); try { const c = chatDoc(), r = c && c.defaultView && c.defaultView.__r40Relay; if (r && r.full) r.full(); } catch (e) { /* 對話頁不在 */ } });
    return loading;
  };
  const SR = () => (D && D.seat_running && typeof D.seat_running === 'object' && !Array.isArray(D.seat_running) ? D.seat_running : null);
  // 頁面上的席碼(fa75f / fa75f… / seat_fa75f…)對到 seat_running 的鍵
  function seatKey(id) {
    const m = SR(); if (!m || !id) return '';
    const s = String(id).replace(/^seat_/, '');
    if (s.length < 5) return '';
    return Object.keys(m).find((k) => k === id || k.replace(/^seat_/, '') === s) || Object.keys(m).find((k) => k.replace(/^seat_/, '').startsWith(s)) || '';
  }
  const accts = (pv) => { const P = D && Array.isArray(D.providers) ? D.providers.find((p) => p && p.provider === pv) : null; return P && Array.isArray(P.accounts) ? P.accounts.filter((a) => a && typeof a.id === 'string') : []; };
  const acctOf = (v) => { if (typeof v !== 'string' || !v) return null; const pv = v.split(':')[0]; return accts(pv).find((a) => a.id === v || (a.first && v === pv + ':first')) || null; };
  const isKey = (a) => a.method === 'api_key';
  // r42(18992 195e17085b label_kind):aibd 的預設名("default",每家第一組的「主帳號」)照這一頁的語言;owner 或沒這欄(舊 aibd)照 label
  const lbOf = (o) => (o && o.label_kind === 'default' ? tr('主帳號') : o && o.label);
  const nameOf = (a, pv) => lbOf(a) || (a.first ? tr('{p} 原本的登入', { p: NAME[pv] || pv }) : a.id);
  const howOf = (a) => (isKey(a) ? 'API Key' + (a.key_last4 ? ' …' + String(a.key_last4).slice(-4) : '') : tr('訂閱'));
  const pctMax = (a) => { const L = (Array.isArray(a.usage) ? a.usage : []).filter((x) => x && typeof x.used_pct === 'number' && !x.stale); return L.length ? Math.max(...L.map((x) => x.used_pct)) : null; };
  const capPct = (a) => (Number(a.cap_usd) > 0 && Number.isFinite(Number(a.spent_usd)) ? Number(a.spent_usd) / Number(a.cap_usd) * 100 : null);
  // aibd 給 level(ok / near / full)就只照它，不自己算(9ad07 12-15);舊 aibd 沒有 level 才照自己算(Key 本月花費 / 上限、訂閱 5 小時 / 每週 % ≥ 80)
  const atLimit = (a) => a.level ? a.level === 'full' || Number(a.disabled_at) > 0 : a.state === 'limit' || Number(a.limited_until) > nowS() || !!a.cap_reached || Number(a.disabled_at) > 0;
  const nearLimit = (a) => { if (a.level) return a.level === 'near'; const p = isKey(a) ? capPct(a) : pctMax(a); return p != null && p >= 80; };
  function useLine(a) {
    if (Number(a.disabled_at) > 0) return tr('已停用');
    if (isKey(a)) return Number(a.cap_usd) > 0 ? tr('本月已用 {a} / 上限 {b}', { a: usd(a.spent_usd || 0), b: usd(a.cap_usd) }) : Number.isFinite(Number(a.spent_usd)) ? tr('本月已用 {a} · 沒設上限', { a: usd(a.spent_usd) }) : tr('本月用量 —');
    const L = Array.isArray(a.usage) ? a.usage : [], f = (n) => L.find((x) => x && (x.name === n) && typeof x.used_pct === 'number');
    const h = f('five_hour'), w = f('seven_day');
    return h || w ? [h ? tr('5 小時已用 {n}%', { n: Math.round(h.used_pct) }) : '', w ? tr('每週已用 {n}%', { n: Math.round(w.used_pct) }) : ''].filter(Boolean).join(' · ') : tr('用量 —');
  }
  const limitLine = (a) => (!(Number(a.disabled_at) > 0) && a.trouble ? (a.trouble === 'payment' ? tr('付款有問題') : tr('登入失效')) : Number(a.limited_until) > nowS() ? tr('到上限 · {t} 恢復', { t: when(Number(a.limited_until)) }) : Number(a.disabled_at) > 0 ? tr('已停用') : tr('到上限'));

  // 一席的樣子:null = 不畫
  function info(id) {
    const key = seatKey(id); if (!key) return null;
    const v = SR()[key], a = acctOf(v); if (!a) return null;
    const pv = String(v).split(':')[0], P = PIN.get(D, key), pa = P ? acctOf(P.id) : null, pn = P ? lbOf(P) || (pa ? nameOf(pa, pv) : P.id) : '';
    // 指定的樣子照 aibd 的 state:pin_full = 那組到上限、照順序暫用(警告色);pin_gone = 那組刪掉了(警告色);pin_next_start = 下次重開換過去
    const away = !!P && (P.state === 'pin_full' || P.state === 'pin_gone');
    const st = atLimit(a) ? 'lim' : away || nearLimit(a) ? 'warn' : 'ok';
    const L = [tr('算力來源:{n}({h})', { n: nameOf(a, pv), h: howOf(a) }), atLimit(a) ? limitLine(a) : useLine(a)];
    if (P && P.state === 'pin_full') L.push(tr('指定的那組到上限，暫用下一組(指定的是「{p}」{l})', { p: pn, l: pa ? ',' + limitLine(pa) : '' }));
    else if (P && P.state === 'pin_gone') L.push(tr('指定的那組已移除，照順序(原本指定「{p}」;點小標重新選)', { p: pn }));
    else if (P && P.state === 'pin_kept') L.push(tr('已指定「{p}」，但「多帳號接力」沒開，先不會用', { p: pn }));
    else if (P && P.state === 'pin_next_start') L.push(tr('已指定「{p}」:下次重開這一席才換', { p: pn }));
    else L.push(P ? tr('這一席指定用這一組') : tr('照 AI 登入的順序'));
    L.push(tr('點這個小標換來源'));
    return { key, pv, a, st, kind: isKey(a) ? 'key' : 'sub', tip: L.join('\n') };
  }
  const ICON = {
    key: '<svg viewBox="0 0 16 16" aria-hidden="true"><circle cx="5.2" cy="8" r="2.9"/><path d="M8.1 8H14M12 8v2.6M14 8v1.8"/></svg>',
    sub: '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3.2 7.2A4.9 4.9 0 0 1 12 5l1 1.2M13 3v3.2H9.8M12.8 8.8A4.9 4.9 0 0 1 4 11l-1-1.2M3 13V9.8h3.2"/></svg>',
  };
  const cls = (x) => 'r40src k-' + x.kind + ' st-' + x.st;
  // shell.js sav() / chat-group40 av() 呼叫;還沒讀到資料先放一個藏起來的位子，讀到再填
  // 右上角的外掛角標(widgets/r40-badge.js,插槽 seat-badge)跟著同一條路畫
  const bdg = (id) => (window.r40badge ? window.r40badge.html(id) : '');
  function tag(id) {
    if (!D) load();
    const x = D ? info(id) : null;
    if (!x) return `<span class="r40src" data-r40src="${esc(id)}" hidden></span>` + bdg(id);
    return `<span class="${cls(x)}" data-r40src="${esc(id)}" title="${esc(x.tip)}">${ICON[x.kind]}</span>` + bdg(id);
  }
  // 設定窗裡「算力來源」那一格(shell.js panel() 的設定區;外觀跟模型 / 第二大腦 / 角色那幾格一樣):
  //   點它開同一個選來源的窗 ⇒ 同一支 act、同一個指紋規則(r40owner.act);關掉回到設定窗。讀不到這一席的帳號 ⇒ 「—」、不能點
  let ROWBACK = null;
  function row(id, back) {
    if (!D) load();
    ROWBACK = typeof back === 'function' ? back : null;
    const x = D ? info(id) : null;
    if (!x) return `<button class="fd r40srcrow" type="button" disabled data-r40srcrow="${esc(id)}"><em>${esc(tr('算力來源'))}</em><b>—</b></button>`;
    const P = PIN.get(D, x.key), sm = x.st === 'lim' ? tr('到上限') : P && (P.state === 'pin_full' || P.state === 'pin_gone') ? tr('暫用下一組') : P ? tr('指定') : tr('照順序');
    return `<button class="fd r40srcrow st-${x.st}" type="button" data-r40srcrow="${esc(id)}" aria-haspopup="dialog" title="${esc(x.tip.replace(tr('點這個小標換來源'), tr('點這裡換來源')))}"><em>${esc(tr('算力來源'))}</em><b>${esc(nameOf(x.a, x.pv))} · ${esc(howOf(x.a))} <small>${esc(sm)}</small></b></button>`;
  }
  // 只換變了的屬性(效能守則 5):外框與對話框兩份文件
  function paintIn(doc) {
    if (!doc) return;
    for (const e of doc.querySelectorAll('[data-r40src]')) {
      const x = D ? info(e.dataset.r40src) : null;
      if (!x) { if (!e.hidden) e.hidden = true; continue; }
      const c = cls(x);
      if (e.className !== c) { e.className = c; e.innerHTML = ICON[x.kind]; }
      if (e.hidden) e.hidden = false;
      if (e.title !== x.tip) e.title = x.tip;
    }
  }
  const chatDoc = () => { try { const f = document.querySelector('#chat iframe'); return f && f.contentDocument; } catch (e) { return null; } };
  function paint() { paintIn(document); paintIn(chatDoc()); }

  // 現在為什麼不接力(aibd acct_list.relay_unavailable 的代碼);'' = 開著。舊 aibd 只有 plugin_on
  const offWhy = () => (!D ? '' : typeof D.relay_unavailable === 'string' ? D.relay_unavailable : D.relay_unavailable === undefined && D.plugin_on === false ? 'plugin_off' : '');
  // API Key 不會自動用的那句(aibd accounts[].not_auto)
  const naLine = (a) => (!a.not_auto ? '' : (a.not_auto === 'key_spend_not_counted' ? tr('算不出花費，不會自動用;在這裡排第一才用') : tr('設了上限才會自動用;在這裡排第一就會用它，花費沒有上限')));

  // ── 選來源的窗(外框 #over,r40b sys() 那種確認窗)
  let M = null; // {id, key, pv, ids(null = 預設), foc, busy, msg}
  const $o = () => document.getElementById('over');
  const seatName = (id) => { try { const s = String(id).replace(/^seat_/, ''), o = S.open.find((x) => String(x.code).replace(/^seat_/, '').startsWith(s) || s.startsWith(String(x.code).replace(/^seat_/, ''))); return o ? o.n : s.slice(0, 5); } catch (e) { return String(id).replace(/^seat_/, '').slice(0, 5); } }; // eslint-disable-line no-undef
  // 這一席的順序(Andy 12-22「都能用拖曳調整」):第 1 組 = 這一席用的那組,後面 = 到上限時依序接的;M.ids = null 是預設(照 AI 登入順序)。
  //   aibd 的 seat_orders[席].order 是現在實際照的整串;舊的只指定一組 = 那組排第一、後面照 AI 登入順序
  const famIds = (pv) => accts(pv).map((a) => a.id);
  const first = (ids, id) => [id].concat(ids.filter((x) => x !== id));
  function curIds(key, pv) {
    const P = PIN.get(D, key); if (!P) return null;
    const all = famIds(pv), o = D.seat_orders && D.seat_orders[key], L = o && Array.isArray(o.order) ? o.order.filter((x) => all.includes(x)) : [];
    return L.length === all.length && L.length ? L : first(all, P.id).filter((x) => all.includes(x));
  }
  const same = (a, b) => (a === null || b === null ? a === b : a.join('\n') === b.join('\n'));
  // 送出去的:跟「AI 登入順序,只把一組提到最前」一樣 ⇒ 只送那一組(之後 AI 登入改順序,後面幾組跟著);不一樣才送整串
  const bodyOf = (m) => (m.ids === null ? [null, null] : same(m.ids, first(famIds(m.pv), m.ids[0])) ? [m.ids[0], null] : [m.ids[0], m.ids]);
  function drawMenu() {
    const box = $o(); if (!box || !M || (window.r40sort && window.r40sort.dragging())) return;
    const x = info(M.id); if (!x) { close(); return; }
    const so = window.r40sort, can = PIN.can(D), off = offWhy(), dis = M.busy || off ? ' disabled' : '', cur = curIds(x.key, x.pv), gone = (PIN.get(D, x.key) || {}).state === 'pin_gone';
    const all = accts(x.pv), ids = M.ids || famIds(x.pv), L = ids.map((i) => all.find((a) => a.id === i)).filter(Boolean), own = M.ids !== null, logo = so ? so.logo(x.pv, true) + ' ' : '';
    const tags = (a, k) => [a.id === x.a.id ? tr('正在用') : '', own && k === 0 ? tr('先用這組') : ''].filter(Boolean).map((s) => `<em>${esc(s)}</em>`).join('');
    const row = (a, k) => { const s = atLimit(a) ? 'lim' : nearLimit(a) ? 'warn' : '', nm = esc(nameOf(a, x.pv)), q = so ? so.cells(x.pv, a) : '', sub = [atLimit(a) ? limitLine(a) : isKey(a) || !q ? useLine(a) : '', naLine(a)].filter(Boolean).join(' · ');
      return `<div class="r40srco${own && k === 0 ? ' on' : ''}" data-r40srcd="${k}"><span class="r40on">${so && L.length > 1 && !dis ? so.grip('') : ''}<span class="order">${k + 1}</span></span>`
        + `<button type="button" class="r40srcb" data-r40dgok data-r40srcv="${esc(a.id)}" aria-pressed="${own && k === 0}" title="${esc(tr('點一下:這一席先用這組'))}"${dis}><b>${logo}${nm} · ${esc(howOf(a))}</b>${sub ? `<small class="${s}">${esc(sub)}</small>` : ''}${q}</button>`
        + `<span class="r40srct">${tags(a, k)}${L.length > 1 ? `<span class="r40srcm2"><button type="button" data-r40srcu="${k}:-1" aria-label="${esc(tr('把「{n}」往前', { n: nameOf(a, x.pv) }))}"${dis || (k === 0 ? ' disabled' : '')}>${esc(tr('往前'))}</button><button type="button" data-r40srcu="${k}:1" aria-label="${esc(tr('把「{n}」往後', { n: nameOf(a, x.pv) }))}"${dis || (k === L.length - 1 ? ' disabled' : '')}>${esc(tr('往後'))}</button></span>` : ''}</span></div>`; };
    const changed = gone || !same(M.ids, cur), pk = own ? all.find((a) => a.id === M.ids[0]) : null, can1 = can && !off && !M.busy, noGo = !can1 || (!changed && (!pk || pk.id === x.a.id)), again = !!(pk && pk.trouble && !changed); // again = 付款 / 登入處理好了，再選一次就馬上再試
    box.innerHTML = `<div class="ov"><div class="sys r40srcm" role="dialog" aria-modal="true" aria-labelledby="r40srct"><h2 id="r40srct">${esc(tr('{s} 用哪一組算力', { s: seatName(M.id) }))}</h2>`
      + `<p class="sm">${so ? esc(tr('現在在用:{n}({h})', { n: '\u0001', h: howOf(x.a) })).replace('\u0001', () => so.logo(x.pv) + ' ' + esc(nameOf(x.a, x.pv))) : esc(tr('現在在用:{n}({h})', { n: nameOf(x.a, x.pv), h: howOf(x.a) }))}</p>`
      + `<div class="r40srcl"><button type="button" class="r40srco r40srcdf${own ? '' : ' on'}" aria-pressed="${!own}" data-r40srcv=""${dis}><b>${esc(tr('預設(照 AI 登入順序)'))}</b><small>${esc(tr('排前面的到上限才換下一組'))}</small></button>${L.map(row).join('')}</div>`
      + (off ? `<p class="sm bad" role="status" data-r40rloff="${esc(off)}">${esc(off === 'plugin_off' ? tr('目前沒有開「多帳號接力」，這一席只能用主帳號:到上限會停下來，不會自動換。現在用別組的話，下次重開會回到主帳號。選帳號要打開後才能用;以前選的都留著。') : tr('目前沒有多帳號接力，這一席只能用主帳號:到上限會停下來，不會自動換。現在用別組的話，下次重開會回到主帳號。'))}</p>${off === 'plugin_off' ? `<button class="s" type="button" data-r40srcx="plug">${esc(tr('到「外掛」打開'))}</button>` : ''}`
        : `<p class="sm dim">${esc(tr('按住 ⠿ 上下拖排這一席自己的順序:第 1 組最先用，它到上限就照順序暫用下一組，小標變警告色，恢復後這一席下次重開回到它。改這裡 = 改花哪一組的錢，要本人驗證。'))}</p>${can ? `<p class="sm dim">${esc(x.pv === 'claude' ? tr('「現在就換」會先停下這一席正在做的事，換好帳號再接著同一段對話;按下去會先列出要停掉什麼，你確認了才停。') : tr('「現在就換」會先停下這一席正在做的事，再用新帳號開一段新的對話:這一家換帳號不會把前面的對話帶過去。按下去會先列出要停掉什麼，你確認了才停。'))}</p>` : ''}`)
      + (!off && pk && pk.not_auto ? `<p class="sm bad" role="status" data-r40nocap>${esc(tr('這把 Key 沒有能擋住花費的上限:換過去後會一直花，到你換掉為止。要有上限，先到「AI 登入」設。'))}</p>` : '')
      + (can ? '' : `<p class="sm">${window.r40data && window.r40data.todo ? window.r40data.todo('seat.src') : ''}${esc(tr(' 指定來源:這個功能還沒接上'))}</p>`)
      + (M.msg ? `<p class="sm ${M.msg.bad ? 'bad' : ''}" role="status">${esc(M.msg.text)}</p>` : '')
      + `<div class="acts"><button class="s" type="button" data-r40srcx="no">${esc(M.msg && !M.msg.bad ? tr('關閉') : tr('取消'))}</button><button class="s" type="button" data-r40srcx="yes"${!can1 || !(changed || again) ? ' disabled' : ''}>${esc(tr('下次重開再換'))}</button><button class="s g" type="button" data-r40srcx="now"${noGo ? ' disabled' : ''}>${esc(M.busy ? tr('送出中…') : tr('現在就換'))}</button></div></div></div>`;
    const f = (M.foc && box.querySelector(M.foc)) || (!off && box.querySelector('.r40srco.on [data-r40srcv], .r40srcdf.on')) || box.querySelector('[data-r40srcx="no"]'); M.foc = ''; if (f) f.focus();
  }
  // 把第 k 組挪到第 to 個;從「預設」挪 = 開始用這一席自己的順序
  function mv(k, to) {
    if (!M || M.busy || offWhy()) return;
    const L = (M.ids || famIds(M.pv)).slice(); if (k < 0 || to < 0 || k >= L.length || to >= L.length || k === to) return;
    L.splice(to, 0, L.splice(k, 1)[0]); M.ids = L; M.msg = null;
  }
  const sortOn = () => { if (sortOn.done || !window.r40sort) return; sortOn.done = true;
    window.r40sort.drag({ sel: '[data-r40srcd]', n: (el) => +el.dataset.r40srcd, can: () => !!M && !M.busy && !offWhy(), key: (k) => (M ? (M.ids || famIds(M.pv))[k] || '' : ''), same: (x, y) => !!M && y >= 0 && y < famIds(M.pv).length,
      done: (x, y) => { mv(x, y); drawMenu(); }, busy: (on) => { if (!on) drawMenu(); } });
    if (M) drawMenu(); };
  sortOn();
  // 從設定窗(連點兩下頭像)打開的:關掉選來源的窗就回到那個設定窗(9ad07 r41 空檔第 2 項)
  let BACK = null;
  function close() { const box = $o(); if (box && box.querySelector('.r40srcm')) box.innerHTML = ''; M = null; const b = BACK; BACK = null; if (typeof b === 'function') b(); }
  async function open(id, back) {
    if (!D) await load(true);
    const x = info(id); if (!x) return;
    BACK = typeof back === 'function' ? back : null;
    M = { id, key: x.key, pv: x.pv, ids: curIds(x.key, x.pv), foc: '', busy: false, msg: null };
    drawMenu();
    load(true).then(() => { if (M && !M.busy) drawMenu(); }); // 打開時再讀一次，顯示最新的用量
  }
  // aibd 為什麼沒換(seat_acct_pin 的 reason / why);不認得的照代碼寫
  const NO = { plugin_off: '多帳號接力沒開', relay_unavailable: '目前沒有多帳號接力', account_full: '那一組現在到上限或已停用', waits_for_owner: '這一席要由你自己停下再開', lease_held_or_queued: '它佔著測試機，或在排隊;用完再換', receipt_in_flight: '它有收據還沒回來;等它回來再換', lease_unknown: '有測試機沒回應，不知道這一席有沒有佔著，所以沒有停它;等測試機連得上，或讓它下次重開再換', receipt_unknown: '讀不到它現在在做什麼，所以沒有停它', procs_unread: '讀不到它現在在做什麼，所以沒有停它', stop_unconfirmed: '沒確認它停好了', seat_restarting: '它正在重開，等一下再換', seat_not_running: '你按了停止，所以沒有再開起來', restart_refused: '停好了，但沒有開起來;請在左欄「已關閉的 AI」按「再啟動」', window_text_too_long: '帳號名稱太長，驗證窗寫不下;先到「AI 登入」改短', seat_work_changed: '它剛剛又開始做事，跟你看到的不一樣，所以沒有停;再按一次會重新列給你看', account_disabled: '那一組現在到上限或已停用', stopped_for_disabled_account: '那一組現在到上限或已停用', order_changed: '帳號剛有變動，請關掉再打開這個窗', no_account: '這組帳號已經不在了', book_not_written: 'AIB 寫不進帳號紀錄' }; // R22:值是 tr 的鍵
  const noSaid = (c) => (Object.prototype.hasOwnProperty.call(NO, c) ? tr(NO[c]) : String(c || ''));
  // 驗證窗上 aibd 的字是中文(值照 aibd 原樣);其他語言在後面用這一頁的字再說一次:花費沒有上限、會停掉什麼、對話接不接得上(shown 每列的 c)
  function moreOf(first) {
    if (!lgOf()) return [];
    const out = [];
    for (const r of (first && Array.isArray(first.shown) ? first.shown : [])) {
      const c = r && r.c; if (!c || (typeof c !== 'object' && c !== 'no_cap')) continue;
      if (c === 'no_cap') out.push(['', tr('這把 Key 沒有能擋住花費的上限:換過去後會一直花，到你換掉為止。要有上限，先到「AI 登入」設。')]);
      else if ('runs' in c) out.push([tr('手上的工作'), !c.runs ? tr('這一席現在停著，會直接用新帳號開起來') : [c.turn ? tr('正在做的這一輪會停掉') : '', c.procs > 0 ? tr('背景的 {n} 個程式會停掉', { n: c.procs }) : ''].filter(Boolean).join(' · ') || tr('手上沒有工作')]);
      else if ('keeps' in c) out.push(['', c.keeps ? tr('確認後才停下這一席，換好帳號再接著同一段對話') : tr('確認後才停下這一席;這一家換帳號會開一段新的對話，前面的對話不會帶過去')]);
    }
    return out;
  }
  async function save(now) {
    if (!M || M.busy || offWhy() || !window.r40owner || !PIN.can(D)) return;
    const m = M, L = accts(m.pv), a = m.ids && L.find((y) => y.id === m.ids[0]), what = a ? nameOf(a, m.pv) : tr('預設(照 AI 登入順序)');
    const [type, body] = PIN.act(m.key, bodyOf(m)[0], now, bodyOf(m)[1]);
    m.busy = true; m.msg = null; drawMenu();
    try {
      const r = await window.r40owner.act(type, body, now ? tr('把 {s} 現在就換到「{w}」', { s: seatName(m.id), w: what }) : tr('把 {s} 的算力來源換成「{w}」', { s: seatName(m.id), w: what }), moreOf);
      m.msg = r && r.nothing ? { text: a && a.trouble ? tr('好，下一輪就會再試這一組。') : tr('指定的就是現在這一組，沒有改。') } : r && r.switched === false ? { bad: true, text: tr('選好了，但現在沒換成:{w}。這一席下次重開時用「{p}」。', { w: noSaid(r.why), p: what }) }
        : { text: r && r.switched ? (m.pv === 'claude' ? tr('換好了:這一席已經用「{w}」接著做。', { w: what }) : tr('換好了:這一席已經用「{w}」開了一段新的對話。', { w: what })) : m.pv === 'claude' ? tr('換好了:這一席下次重開時用「{w}」,對話照樣帶過去。', { w: what }) : tr('換好了:這一席下次重開時用「{w}」。', { w: what }) };
    } catch (e) {
      m.msg = { bad: true, text: tr('沒有換:{w}', { w: window.r40owner.said(e) || (e && NO[e.code] && noSaid(e.code)) || (e && e.body && e.body.message) || (e && e.code) || tr('連不上') }) };
    }
    m.busy = false;
    await load(true);
    if (M === m) { if (!m.msg.bad) m.ids = curIds(m.key, m.pv); drawMenu(); }
  }
  // 小標的點擊在捕獲階段吃掉，頭像的單擊 / 雙擊照舊
  function onClick(e) {
    const rw = e.type === 'click' && e.target && e.target.closest && e.target.closest('[data-r40srcrow]');
    if (rw && !rw.disabled) { e.preventDefault(); e.stopImmediatePropagation(); open(rw.dataset.r40srcrow, ROWBACK); return; }
    const t = e.target && e.target.closest && e.target.closest('[data-r40src]');
    if (!t || t.hidden) return;
    e.preventDefault(); e.stopImmediatePropagation();
    if (e.type === 'click') open(t.dataset.r40src);
  }
  for (const k of ['click', 'dblclick', 'pointerdown', 'mousedown']) window.addEventListener(k, onClick, true);
  document.addEventListener('click', (e) => {
    if (!M) return;
    const o = e.target.closest && e.target.closest('[data-r40srcv]');
    if (o) { e.preventDefault(); e.stopImmediatePropagation(); if (!M.busy && !offWhy()) { const v = o.dataset.r40srcv, L = M.ids || famIds(M.pv), k = L.indexOf(v); if (!v) M.ids = null; else if (k === 0) M.ids = L.slice(); else mv(k, 0); M.msg = null; drawMenu(); } return; }
    const u = e.target.closest && e.target.closest('[data-r40srcu]');
    if (u) { e.preventDefault(); e.stopImmediatePropagation(); const m = /^(\d+):(-?1)$/.exec(u.dataset.r40srcu); if (!u.disabled && m) { const to = +m[1] + Number(m[2]); mv(+m[1], to); M.foc = `[data-r40srcu="${to}:${m[2]}"]:not(:disabled)`; drawMenu(); } return; }
    const b = e.target.closest && e.target.closest('[data-r40srcx]');
    if (b) { e.preventDefault(); e.stopImmediatePropagation(); if (b.disabled) return; if (b.dataset.r40srcx === 'yes' || b.dataset.r40srcx === 'now') save(b.dataset.r40srcx === 'now'); else if (b.dataset.r40srcx === 'plug') { if (!M.busy) { BACK = null; close(); if (typeof lbOpen === 'function' && LBC !== 'plug') lbOpen('plug'); } } else if (!M.busy) close(); }
  }, true);
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && M && !M.busy) { e.preventDefault(); e.stopImmediatePropagation(); close(); } }, true);
  // 60 秒讀一次;看不到這一頁就不讀
  setInterval(() => { const c = chatDoc(); if (!document.hidden && (document.querySelector('[data-r40src]') || (c && c.querySelector('[data-r40src]')))) load(); }, 60000);
  document.addEventListener('visibilitychange', () => { if (!document.hidden) load(); });
  // 額度用完的那一席(r40-aislots 的狀態字、r40-relay 的卡片與對話行都問這一支):什麼時候可以再用、會不會自己接著做。只讀 aibd 給的，不猜。
  //   since = 對話頁第一次看到它撞到額度(毫秒):這一份比那時候舊 ⇒ 馬上重讀一次，讀到以前寫還不知道，不當成已經恢復。held = 它按過「這次不換」(沒給就照這一份的 relay_held)
  //   null = 它的帳號現在沒有到上限(剛恢復、已經換過);{at 幾點(秒，0 = 不知道), sure 那一家說的恢復時間(不是 = aibd 到時候再試一次), on 會不會自己接著做(null = 沒讀到), why ''/payment/login/cap/disabled,
  //     all 這一家沒有別組可以換(或這一席不換), late 用完以後才開接力:aibd 每分鐘看一次,同一家還有能用的帳號就會自己倒數換過去;都用完了的這一次照沒開的寫,
  //     soon 用完以後才開、還有別的帳號:等一下會自己換(開了三分鐘還沒換 ⇒ 不再這樣說), free 同一家還有能用的帳號}
  let FT = 0; const OFF = {}, ONAT = {}, SOON_S = 180;
  const sureOf = (a) => (Array.isArray(a.usage) ? a.usage : []).some((x) => x && (x.stale !== true || Number(x.used_pct) >= 100) && Math.abs(Number(x.resets_at) - Number(a.limited_until)) <= 300);
  function full(code, since, held) {
    const old = Number(since) > at; // 讀這一份的時候它還沒撞到
    if (Date.now() - FT > (old ? 5000 : 15000) && (old || Date.now() - at > 60000)) { FT = Date.now(); load(old); }
    if (old) return { at: 0, sure: false, on: null, why: '' };
    const k = D ? seatKey(code) : '', v = k ? SR()[k] : '', a = k ? acctOf(v) : null, t = nowS(); let on = D ? !offWhy() : null, late = false;
    if (on === false) { OFF[k] = since || 1; delete ONAT[k]; } else if (on && OFF[k] && OFF[k] === (since || 1)) { on = false; late = true; ONAT[k] = ONAT[k] || t; }
    if (!a) return { at: 0, sure: false, on, why: '' };
    if (!atLimit(a)) return null;
    let back = Number(a.limited_until) || 0, sure = sureOf(a); if (back && back <= t) return null; // 這一份讀進來以後時間到了
    const why = Number(a.disabled_at) > 0 ? 'disabled' : a.trouble ? String(a.trouble) : !back && a.cap_reached ? 'cap' : '';
    const pv = String(v).split(':')[0], P = (D.providers || []).find((p) => p && p.provider === pv), stay = held === undefined ? Array.isArray(D.relay_held) && D.relay_held.includes(k) : !!held, all = stay || !!(P && P.all_full === true), e = !stay && all ? Number(P.earliest_reset) || 0 : 0, free = !stay && !!P && P.all_full === false; // 不換的那一席只等自己的帳號;沒讀到還有沒有別組 = 不說有
    if (on && !why && e > t && (!back || e < back)) { back = e; sure = accts(pv).some((x) => Number(x.limited_until) === e && sureOf(x)); } // 接力開著:同一家哪一組先恢復就先用哪一組
    return { at: back, sure, on, why, all, late, free, soon: late && free && !why && t - ONAT[k] < SOON_S };
  }
  // 它還停在「這次不換」嗎(你傳了話，aibd 就放掉，沒有事件);這一份比 t0(秒)舊、沒讀到 = null
  const heldNow = (code, t0) => (D && at / 1000 > t0 + 2 && Array.isArray(D.relay_held) ? D.relay_held.includes(seatKey(code)) : null);
  window.r40src = {
    full, when, heldNow,
    /** 這一席現在用的是哪一個帳號(只拿來把同一個帳號的登入過期併成一張);不知道 = '' */
    acctKey(code) { const k = D && SR() ? seatKey(code) : ''; return k ? String(SR()[k] || '') : ''; },
    acct: () => load(), // LOGO 小卡滑過才讀,一分鐘內用同一份
    /** 要在這一家開新的:{full 額度用完, at 幾點恢復(秒,0 = 不知道), say 用量一句};沒讀到 = null。接力沒開只看第一組 */
    brand(pv) {
      const P = D && Array.isArray(D.providers) ? D.providers.find((p) => p && p.provider === pv) : null; if (!P) return null;
      const t = nowS(), A = accts(pv), f = offWhy() ? A.find((a) => a.first) || A[0] : A.find((a) => !atLimit(a)) || A[0], so = window.r40sort, say = so && so.say && (f || pv === 'copilot' || pv === 'grok') ? so.say(pv, f || { usage: [] }) : '';
      const until = P.all_full === true ? Number(P.earliest_reset) || 0 : offWhy() && f ? Number(f.limited_until) || 0 : 0;
      return { full: P.all_full === true ? !(until && until <= t) : until > t, at: until > t ? until : 0, say };
    },
    /** 這一席現在用的那個帳號的用量,一句話;沒在跑、沒讀到、沒量過 = '' */
    quota(code, brand) { const k = seatKey(code), a = k ? acctOf(SR()[k]) : null, so = window.r40sort; if (brand === 'copilot' || brand === 'grok') return so && so.say ? so.say(brand, { usage: [] }) : ''; return a && so && so.say ? so.say(String(SR()[k]).split(':')[0], a) : ''; },
    _sort: sortOn, _m: () => M, tag, row, paint, open, load, onClick, _TR: TR, tr, _info: info, _pin: PIN, _set: (d) => { D = d; at = Date.now(); } };
})();
