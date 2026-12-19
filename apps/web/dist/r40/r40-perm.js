// r40 席位面板的「權限」頁接真的權限(b58db 12-15;9ad07 派工 R40_TODO perm.switch,r40 = r40b 100%)
// r40b 的頁(shell.js perm()):上面「常用」一排、下面「一般 / 高風險」每一項一個開關、「把現在這組存成常用」。shell.js(39ac5)不改:r40-data.js 把 perm 換成這裡的。
// aibd 的權限是「模板」(08de5 perm_apply.rs;ws.js ptSeatBox / ptApply / ptSave 已在用):
//   現在 = seat_perm_log {seat_id} 的 now(底 + 每一項開或關);重開後生效的 = pending
//   常用 = perm_template_list 的模板;按一個 = perm_template_apply {seat_id, tpl_uid, rev}(調高要本人驗證,走 r40owner;
//          調高調低都是再啟動這一位之後才生效 —— 照 aibd 回的寫,不說「已生效」);底跟這一位不同的模板不能套(要開一位新的)
//   把現在這組存成常用 = perm_template_add {name, base, items}(本人驗證)
//   一項一項開關:aibd 沒有(只能整個模板換)⇒ 開關照實畫現在的狀態,點下去說「這個功能還沒接上」(perm.item,no_backend)
//   r40b 的「主機設定」這一項 aibd 沒有 ⇒ 寫「—」
// 只重畫這個窗(#over 裡的 .box.sp.pm),不叫整頁重畫。
(function () {
  'use strict';
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const ST = { act: null, ver: null, get: null, tpl: null, log: {}, mode: {}, busy: false, msg: '', bad: false, naming: false, sw: null, turn: {}, tt: null, gap: 3000 }; // sw = 正在換的那一項 {k, want, phase: 'finger' | 'send' | 'restart'}
  const has = (t) => { const v = ST.ver && ST.ver(), c = v && v.capabilities; return !!(c && Array.isArray(c.acts) && c.acts.includes(t)); };
  // aibd perm_tpl::ITEMS(11 項)與 r40b PI 的對照:r40b 多一項 hostadm(主機設定),aibd 沒有
  const AIBD = ['chat', 'code', 'own', 'cmd', 'persona', 'brain', 'any', 'anycmd', 'net', 'push', 'host'];
  const MODE = { safe: '討論研究', work: '沙盒開發', dgrs: '完全權限', host: '管理主機', site: '管理網站' }; // R22:值是 tr 的鍵
  const GIVES = { safe: ['chat'], work: ['chat', 'code', 'own', 'cmd', 'brain'], dgrs: ['chat', 'code', 'own', 'cmd', 'brain', 'any', 'anycmd', 'net', 'push'] }; // ws.js PT_GIVES
  const WHY = { template_name: '名稱要 1–20 個字,不能跟四種模式同名', template_unknown: '這個模板已經不在了(可能別的分頁刪了)', template_changed: '這個模板剛被改過,已重新讀一次;請再看一下', template_name_taken: '名稱跟另一個模板重複', // R22:值是 tr 的鍵
    item_not_enforceable: '有幾項這一版還沒有,AIB 沒有套', seat_not_found: '找不到這一位', seat_archived: '這一位已封存', page_only: '只有這台內建的頁面能改權限', // R22:值是 tr 的鍵
    template_base_differs: '換底模式請開一位新的(模板的底跟這一位現在的不同)', template_more_than_given: '模板關了這一版還關不掉的項目', invalid_request: '送出的內容不對,請重新整理再試', // R22:值是 tr 的鍵
    dgrs_needs_switch: '這台的頁面不能開完全權限(沒有問你,也沒有改)', template_base: '管主機的這一位權限是固定的', mode_unknown: '這一位的模式讀不到,沒有改', seat_busy: '它正在做事,等這一輪做完再改(沒有改)', seat_restarting: 'AIB 正在重新啟動這一位,等它回來再改(沒有改)', // R22:值是 tr 的鍵
    perm_changed: '權限剛被改過,已重新讀一次;請再看一下', request_used: '這個請求已經用過了,請再按一次', window_too_long: '確認窗的字太長,AIB 不送(沒有改)', owner_check_not_approved: '沒有通過本人驗證(沒有改)', stop_unconfirmed: '沒確認它停了,沒有改', internal: 'AIB 出錯了,沒有確定有沒有改;請重開這個窗看一下', // R22:值是 tr 的鍵
    work_cwd_outside_root: '它的工作資料夾不是 AIB 建的,開發的席不能用;要開發請另開一席', // R22:值是 tr 的鍵
    work_cwd_gone: '它的資料夾現在不在,開不起來;請先把資料夾放回來', // R22:值是 tr 的鍵
    seat_not_read: '剛才讀不到它的紀錄,什麼都沒改;等一下再試一次', // R22:值是 tr 的鍵
    codex_work_own_folder: '它不在自己的資料夾,Codex 的開發席只能用自己的資料夾;要開發請另開一席', // R22:值是 tr 的鍵
    work_cwd_unread: '這次讀不到它的工作資料夾在哪裡,不知道能不能用來開發;等一下再試一次' }; // R22:值是 tr 的鍵;工作資料夾不合(18992 work_folder.rs:要開時擋、降下來時放在 lowered_further)
  const RESTART = { restart_after_turn: '它這一輪做完才會再啟動', stop_unconfirmed: '沒確認它停了,請到它那格看一下', restart_failed: '再啟動沒成功,請按「再啟動」' }; // R22:值是 tr 的鍵
  // R22 四語(39ac5 12-17,9ad07 r41):中文那句就是鍵(MODE、WHY、RESTART、shell 的 PI 名稱與說明都是);en / ja / ko 照表換,{x} 換成值;語言看 <html lang>,表裡沒有的照中文
  const TR = {
    en: { '它的資料夾現在不在,開不起來;請先把資料夾放回來': 'Its folder is not there now, so it cannot start; put the folder back first', '剛才讀不到它的紀錄,什麼都沒改;等一下再試一次': 'Its record could not be read just now, so nothing was changed; try again in a moment', '它的工作資料夾不是 AIB 建的,開發的席不能用;要開發請另開一席': 'Its work folder was not made by AIB, so a development AI can’t use it; open another one for development', '它不在自己的資料夾,Codex 的開發席只能用自己的資料夾;要開發請另開一席': 'It is not in its own folder, and a Codex development AI can only use its own; open another one for development', '這次讀不到它的工作資料夾在哪裡,不知道能不能用來開發;等一下再試一次': 'Its work folder could not be read this time, so it is not known whether it can be used for development; try again in a moment', '沒有停在沙盒開發:{w}。': 'It did not stay at Sandbox dev: {w}. ', '關掉「{x}」其中任何一項,就會降到討論研究:它只能讀和討論,不能改檔或跑指令;手上要寫程式的事會做不了。': 'Turning off any one of "{x}" moves it down to Discuss & research: it can only read and discuss, not edit files or run commands, so any coding work it has will not get done.', 'AIB 正在重新啟動這一位,等它回來再改(沒有改)': 'AIB is restarting this AI. Change this once it is back (nothing changed)', '它正在做事,等這一輪做完再改': 'It is busy. Change this after the turn finishes', '關掉「{x}」會降到討論研究:它只能讀和討論,不能改檔或跑指令;手上要寫程式的事會做不了。': 'Turning off "{x}" moves it down to Discuss & research: it can only read and discuss, not edit files or run commands, so any coding work it has will not get done.', '討論研究': 'Discuss & research', '沙盒開發': 'Sandbox dev', '完全權限': 'Full permission', '管理主機': 'Host admin', '管理網站': 'Site admin', '名稱要 1–20 個字,不能跟四種模式同名': 'The name must be 1–20 characters and cannot match a mode name', '這個模板已經不在了(可能別的分頁刪了)': 'This template no longer exists (another tab may have deleted it)', '這個模板剛被改過,已重新讀一次;請再看一下': 'This template was just changed and has been reloaded. Please check it again', '名稱跟另一個模板重複': 'Another template already has this name', '有幾項這一版還沒有,AIB 沒有套': 'Some items are not available in this version, so AIB did not apply it', '找不到這一位': 'This AI cannot be found', '這一位已封存': 'This AI is archived', '只有這台內建的頁面能改權限': 'Only the built-in page on this computer can change permissions', '換底模式請開一位新的(模板的底跟這一位現在的不同)': 'To change the base mode, open a new AI (this template has a different base from this AI)', '模板關了這一版還關不掉的項目': 'The template turns off items this version cannot turn off yet', '送出的內容不對,請重新整理再試': 'What was sent is not valid. Reload the page and try again', '這台的頁面不能開完全權限(沒有問你,也沒有改)': 'The page on this computer cannot turn on Full permission (you were not asked and nothing changed)', '管主機的這一位權限是固定的': 'This host-managing AI has fixed permissions', '這一位的模式讀不到,沒有改': 'Could not read this AI\'s mode; nothing changed', '它正在做事,等這一輪做完再改(沒有改)': 'It is busy. Change this after the turn finishes (nothing changed)', '權限剛被改過,已重新讀一次;請再看一下': 'Permissions were just changed and have been reloaded. Please check again', '這個請求已經用過了,請再按一次': 'This request was already used. Press it again', '確認窗的字太長,AIB 不送(沒有改)': 'The confirmation text is too long, so AIB did not send it (nothing changed)', '沒有通過本人驗證(沒有改)': 'The owner check was not passed (nothing changed)', '沒確認它停了,沒有改': 'It was not confirmed to have stopped; nothing changed', 'AIB 出錯了,沒有確定有沒有改;請重開這個窗看一下': 'AIB hit an error and it is not certain whether anything changed. Reopen this window to check', '它這一輪做完才會再啟動': 'It restarts after this turn finishes', '沒確認它停了,請到它那格看一下': 'It was not confirmed to have stopped. Check its panel', '再啟動沒成功,請按「再啟動」': 'The restart failed. Press "Restart"', '沒有變(權限跟現在一樣)': 'No change (same permissions as now)', 'AIB 正在再啟動這一位,啟動完才生效': 'AIB is restarting this AI; it takes effect once it is back', '驗證過了;再啟動這一位之後才生效': 'Verified; takes effect after this AI restarts', '({w})': ' ({w})', '再啟動這一位之後才生效': 'Takes effect after this AI restarts', '送出中…': 'Sending…', '等你按指紋': 'Waiting for your fingerprint', '重新啟動中': 'Restarting', '重開後打開': 'On after restart', '重開後關掉': 'Off after restart', '用模板換權限:這一版 AIB 還沒有(要新版 AIB)': 'Changing permissions with templates: not in this AIB version yet (needs a newer AIB)', '讀取中…': 'Loading…', '底 {m}': 'Base: {m}', ' · 要開一位新的': ' · needs a new AI', '還沒有常用的權限;下面「把現在這組存成常用」存一組': 'No usual permission sets yet. Save one with "Save this set as usual" below', '把現在這組存成常用': 'Save this set as usual', '取個名字': 'Give it a name', '常用權限的名字': 'Name for the usual permission set', '存起來': 'Save', '現在:{m}': 'Now: {m}', ' · 有一組再啟動後才生效': ' · a set takes effect after restart', '權限讀不到:{w}': 'Could not read permissions: {w}', '這一位的權限:這一版 AIB 還沒給': 'This AI\'s permissions: not provided by this AIB version', '權限': 'Permissions', '{n} · 席位 {c}': '{n} · seat {c}', '‹ 返回': '‹ Back', '關閉': 'Close', '常用': 'Usual', '一般': 'General', '高風險': 'High risk', '打開要按指紋': 'Turning on needs your fingerprint', '打開一項要本人驗證;關掉不用。都是重新啟動這一位之後才生效。': 'Turning an item on needs the owner check; turning it off does not. Either way it takes effect after this AI restarts.', '換權限要整組換(上面的常用);調高要本人驗證,調高調低都是再啟動這一位之後才生效。': 'Permissions change as a whole set (the usual sets above). Raising needs the owner check; raising or lowering takes effect after this AI restarts.', '正在重新啟動這一位,對話會接回來': 'Restarting this AI; the conversation continues', '已改成新的權限,但重新啟動沒成功{w};它停著,請按「開啟本席」': 'Changed to the new permissions, but the restart failed{w}. It is stopped; press "Open this seat"', '已改成新的權限;它停下了,要你按「開啟本席」才會用新的權限回來': 'Changed to the new permissions. It has stopped; press "Open this seat" to bring it back with them', '把 {n}({c})的「{k}」從關到開': 'Turn "{k}" on for {n} ({c})', '把 {n}({c})的「{k}」從開到關': 'Turn "{k}" off for {n} ({c})', ':從 {a} 到 {b}': ': from {a} to {b}', '之後': 'After', '重新啟動這一位才生效': 'Takes effect when this AI restarts', '一起打開': 'Also turned on', '一起關掉': 'Also turned off', '已關掉「{k}」,降到{m},一起關掉:{x}。{r}': 'Turned "{k}" off and moved down to {m}; also turned off: {x}. {r}', '、': ', ', '已打開「{k}」:{r}': 'Turned "{k}" on: {r}', '已關掉「{k}」:{r}': 'Turned "{k}" off: {r}', '沒有打開「{k}」:{w}': '"{k}" was not turned on: {w}', '沒有關掉「{k}」:{w}': '"{k}" was not turned off: {w}', '把常用「{t}」套到 {n}({c}):從 {a} 到 {b}': 'Apply usual set "{t}" to {n} ({c}): from {a} to {b}', '已套用「{t}」:{r}': 'Applied "{t}": {r}', '沒有套用:{w}': 'Not applied: {w}', '把「{t}」套到 {n}': 'Apply "{t}" to {n}', '新增常用權限「{t}」': 'Add usual permission set "{t}"', '已存成常用「{t}」': 'Saved as usual set "{t}"', '沒有存:{w}': 'Not saved: {w}', '連不上': 'Cannot connect', '對話、叫別的 AI': 'Chat, call other AIs', '一定要開': 'Always on', '寫程式': 'Write code', '改程式碼,提交到自己的分支': 'Edit code, commit to its own branch', '讀寫自己的資料夾': 'Read and write its own folder', '它自己那一份': 'Its own copy only', '跑常用指令': 'Run common commands', '測試、格式檢查這類': 'Tests, format checks and the like', '更新第二大腦': 'Update the second brain', '把筆記寫進它綁的大腦': 'Write notes into its linked brain', '學到的寫回人格': 'Write what it learned into the persona', '先提案,你同意才寫': 'Proposes first; writes only after you agree', '自己上網': 'Go online by itself', '查資料、下載': 'Look things up, download', '讀寫其他資料夾': 'Read and write other folders', '整台電腦,包括別的專案': 'The whole computer, including other projects', '跑任何指令': 'Run any command', '安裝、刪除都可以': 'Including installs and deletes', '推送到 GitHub': 'Push to GitHub', '送出程式碼、開 PR': 'Send code, open PRs', '連主機': 'Connect to hosts', '使用已經指派給它的主機': 'Use hosts already assigned to it', '主機設定': 'Host settings', '新增、設定、移除主機或站台': 'Add, set up or remove hosts and sites' },
    ja: { '它的資料夾現在不在,開不起來;請先把資料夾放回來': 'フォルダが今は見つからないため、起動できません。先にフォルダを元に戻してください', '剛才讀不到它的紀錄,什麼都沒改;等一下再試一次': '今この席の記録を読めなかったため、何も変更していません。少し待ってからもう一度試してください', '它的工作資料夾不是 AIB 建的,開發的席不能用;要開發請另開一席': '作業フォルダが AIB の作ったものではないため、開発の席では使えません。開発するには別の席を開いてください', '它不在自己的資料夾,Codex 的開發席只能用自己的資料夾;要開發請另開一席': '自分専用のフォルダにいません。Codex の開発の席は専用フォルダしか使えません。開発するには別の席を開いてください', '這次讀不到它的工作資料夾在哪裡,不知道能不能用來開發;等一下再試一次': '今回は作業フォルダの場所を読めず、開発に使えるか分かりません。少し待ってからもう一度試してください', '沒有停在沙盒開發:{w}。': '「サンドボックス開発」にはなりませんでした:{w}。', '關掉「{x}」其中任何一項,就會降到討論研究:它只能讀和討論,不能改檔或跑指令;手上要寫程式的事會做不了。': '「{x}」のどれか一つでもオフにすると議論・調査に下がります:読むことと議論だけになり、ファイルの変更やコマンドの実行はできません。手元のコーディング作業はできなくなります。', 'AIB 正在重新啟動這一位,等它回來再改(沒有改)': 'AIB がこの AI を再起動中です。戻ってから変更してください(変更していません)', '它正在做事,等這一輪做完再改': '作業中です。このターンが終わってから変更してください', '關掉「{x}」會降到討論研究:它只能讀和討論,不能改檔或跑指令;手上要寫程式的事會做不了。': '「{x}」をオフにすると議論・調査に下がります:読むことと議論だけになり、ファイルの変更やコマンドの実行はできません。手元のコーディング作業はできなくなります。', '討論研究': '議論・調査', '沙盒開發': 'サンドボックス開発', '完全權限': 'フル権限', '管理主機': 'ホスト管理', '管理網站': 'サイト管理', '名稱要 1–20 個字,不能跟四種模式同名': '名前は1〜20文字で、モード名と同じにはできません', '這個模板已經不在了(可能別的分頁刪了)': 'このテンプレートはもうありません(別のタブで削除された可能性があります)', '這個模板剛被改過,已重新讀一次;請再看一下': 'このテンプレートは変更されたため読み込み直しました。もう一度確認してください', '名稱跟另一個模板重複': '同じ名前のテンプレートがすでにあります', '有幾項這一版還沒有,AIB 沒有套': 'このバージョンにまだない項目があるため、AIB は適用しませんでした', '找不到這一位': 'このAIが見つかりません', '這一位已封存': 'このAIはアーカイブ済みです', '只有這台內建的頁面能改權限': '権限を変更できるのは、このパソコンの内蔵ページだけです', '換底模式請開一位新的(模板的底跟這一位現在的不同)': '基本モードを変えるには新しいAIを開いてください(このテンプレートの基本はこのAIと違います)', '模板關了這一版還關不掉的項目': 'テンプレートが、このバージョンではまだオフにできない項目をオフにしています', '送出的內容不對,請重新整理再試': '送信内容が正しくありません。再読み込みしてもう一度お試しください', '這台的頁面不能開完全權限(沒有問你,也沒有改)': 'このパソコンのページではフル権限をオンにできません(確認は出ておらず、何も変わっていません)', '管主機的這一位權限是固定的': 'ホストを管理するこのAIの権限は固定です', '這一位的模式讀不到,沒有改': 'このAIのモードを読み取れないため、変更していません', '它正在做事,等這一輪做完再改(沒有改)': '作業中です。このターンが終わってから変更してください(変更していません)', '權限剛被改過,已重新讀一次;請再看一下': '権限が変更されたため読み込み直しました。もう一度確認してください', '這個請求已經用過了,請再按一次': 'このリクエストは使用済みです。もう一度押してください', '確認窗的字太長,AIB 不送(沒有改)': '確認ウィンドウの文字が長すぎるため、AIB は送信しませんでした(変更していません)', '沒有通過本人驗證(沒有改)': '本人確認を通過しませんでした(変更していません)', '沒確認它停了,沒有改': '停止を確認できなかったため、変更していません', 'AIB 出錯了,沒有確定有沒有改;請重開這個窗看一下': 'AIB でエラーが起き、変更されたかどうか確かではありません。このウィンドウを開き直して確認してください', '它這一輪做完才會再啟動': 'このターンが終わってから再起動します', '沒確認它停了,請到它那格看一下': '停止を確認できませんでした。このAIの枠を確認してください', '再啟動沒成功,請按「再啟動」': '再起動に失敗しました。「再起動」を押してください', '沒有變(權限跟現在一樣)': '変更なし(今と同じ権限です)', 'AIB 正在再啟動這一位,啟動完才生效': 'AIB がこのAIを再起動しています。起動後に有効になります', '驗證過了;再啟動這一位之後才生效': '確認済みです。このAIの再起動後に有効になります', '({w})': '({w})', '再啟動這一位之後才生效': 'このAIの再起動後に有効になります', '送出中…': '送信中…', '等你按指紋': '指紋の確認を待っています', '重新啟動中': '再起動中', '重開後打開': '再起動後にオン', '重開後關掉': '再起動後にオフ', '用模板換權限:這一版 AIB 還沒有(要新版 AIB)': 'テンプレートでの権限変更:このバージョンの AIB にはまだありません(新しい AIB が必要です)', '讀取中…': '読み込み中…', '底 {m}': '基本 {m}', ' · 要開一位新的': ' · 新しいAIが必要', '還沒有常用的權限;下面「把現在這組存成常用」存一組': 'いつもの権限はまだありません。下の「今の組み合わせをいつものとして保存」で保存できます', '把現在這組存成常用': '今の組み合わせをいつものとして保存', '取個名字': '名前を付ける', '常用權限的名字': 'いつもの権限の名前', '存起來': '保存', '現在:{m}': '現在:{m}', ' · 有一組再啟動後才生效': ' · 再起動後に有効になる組み合わせがあります', '權限讀不到:{w}': '権限を読み取れません:{w}', '這一位的權限:這一版 AIB 還沒給': 'このAIの権限:このバージョンの AIB はまだ提供していません', '權限': '権限', '{n} · 席位 {c}': '{n} · 席 {c}', '‹ 返回': '‹ 戻る', '關閉': '閉じる', '常用': 'いつもの', '一般': '一般', '高風險': '高リスク', '打開要按指紋': 'オンにするには指紋が必要', '打開一項要本人驗證;關掉不用。都是重新啟動這一位之後才生效。': '項目をオンにするには本人確認が必要で、オフは不要です。どちらもこのAIの再起動後に有効になります。', '換權限要整組換(上面的常用);調高要本人驗證,調高調低都是再啟動這一位之後才生效。': '権限は組み合わせごとに変更します(上のいつもの)。上げるには本人確認が必要で、上げても下げてもこのAIの再起動後に有効になります。', '正在重新啟動這一位,對話會接回來': 'このAIを再起動しています。会話は続きます', '已改成新的權限,但重新啟動沒成功{w};它停著,請按「開啟本席」': '新しい権限に変更しましたが、再起動に失敗しました{w}。停止中なので「この席を開く」を押してください', '已改成新的權限;它停下了,要你按「開啟本席」才會用新的權限回來': '新しい権限に変更しました。停止したので、「この席を開く」を押すと新しい権限で戻ります', '把 {n}({c})的「{k}」從關到開': '{n}({c})の「{k}」をオフからオンに', '把 {n}({c})的「{k}」從開到關': '{n}({c})の「{k}」をオンからオフに', ':從 {a} 到 {b}': ':{a} から {b} へ', '之後': 'その後', '重新啟動這一位才生效': 'このAIを再起動すると有効になります', '一起打開': '一緒にオン', '一起關掉': '一緒にオフ', '已關掉「{k}」,降到{m},一起關掉:{x}。{r}': '「{k}」をオフにして{m}に下げました。一緒にオフ:{x}。{r}', '、': '、', '已打開「{k}」:{r}': '「{k}」をオンにしました:{r}', '已關掉「{k}」:{r}': '「{k}」をオフにしました:{r}', '沒有打開「{k}」:{w}': '「{k}」はオンになっていません:{w}', '沒有關掉「{k}」:{w}': '「{k}」はオフになっていません:{w}', '把常用「{t}」套到 {n}({c}):從 {a} 到 {b}': 'いつもの「{t}」を {n}({c})に適用:{a} から {b} へ', '已套用「{t}」:{r}': '「{t}」を適用しました:{r}', '沒有套用:{w}': '適用していません:{w}', '把「{t}」套到 {n}': '「{t}」を {n} に適用', '新增常用權限「{t}」': 'いつもの権限「{t}」を追加', '已存成常用「{t}」': 'いつもの「{t}」として保存しました', '沒有存:{w}': '保存していません:{w}', '連不上': '接続できません', '對話、叫別的 AI': '会話、ほかのAIを呼ぶ', '一定要開': '常にオン', '寫程式': 'コードを書く', '改程式碼,提交到自己的分支': 'コードを変更し、自分のブランチにコミット', '讀寫自己的資料夾': '自分のフォルダを読み書き', '它自己那一份': '自分の分だけ', '跑常用指令': 'よく使うコマンドを実行', '測試、格式檢查這類': 'テスト、書式チェックなど', '更新第二大腦': 'セカンドブレインを更新', '把筆記寫進它綁的大腦': 'つながったブレインにメモを書く', '學到的寫回人格': '学んだことをペルソナに書き戻す', '先提案,你同意才寫': 'まず提案し、同意後に書きます', '自己上網': '自分でネットを使う', '查資料、下載': '調べもの、ダウンロード', '讀寫其他資料夾': 'ほかのフォルダを読み書き', '整台電腦,包括別的專案': 'パソコン全体(ほかのプロジェクトも含む)', '跑任何指令': '任意のコマンドを実行', '安裝、刪除都可以': 'インストールや削除も可能', '推送到 GitHub': 'GitHub にプッシュ', '送出程式碼、開 PR': 'コードを送信、PR を作成', '連主機': 'ホストに接続', '使用已經指派給它的主機': '割り当て済みのホストを使う', '主機設定': 'ホスト設定', '新增、設定、移除主機或站台': 'ホストやサイトの追加・設定・削除' },
    ko: { '它的資料夾現在不在,開不起來;請先把資料夾放回來': '폴더가 지금 없어서 시작할 수 없습니다. 먼저 폴더를 되돌려 놓으세요', '剛才讀不到它的紀錄,什麼都沒改;等一下再試一次': '방금 이 자리의 기록을 읽지 못해 아무것도 바꾸지 않았습니다. 잠시 뒤 다시 시도하세요', '它的工作資料夾不是 AIB 建的,開發的席不能用;要開發請另開一席': '작업 폴더를 AIB가 만든 것이 아니어서 개발 자리에서는 쓸 수 없습니다. 개발하려면 다른 자리를 여세요', '它不在自己的資料夾,Codex 的開發席只能用自己的資料夾;要開發請另開一席': '자기 폴더에 있지 않습니다. Codex 개발 자리는 자기 폴더만 쓸 수 있습니다. 개발하려면 다른 자리를 여세요', '這次讀不到它的工作資料夾在哪裡,不知道能不能用來開發;等一下再試一次': '이번에는 작업 폴더가 어디인지 읽지 못해 개발에 쓸 수 있는지 알 수 없습니다. 잠시 뒤 다시 시도하세요', '沒有停在沙盒開發:{w}。': '샌드박스 개발에 머물지 않았습니다: {w}. ', '關掉「{x}」其中任何一項,就會降到討論研究:它只能讀和討論,不能改檔或跑指令;手上要寫程式的事會做不了。': '"{x}" 중 하나라도 끄면 토론·조사로 내려갑니다: 읽고 토론만 할 수 있고 파일 수정이나 명령 실행은 못 합니다. 맡은 코딩 작업은 할 수 없게 됩니다.', 'AIB 正在重新啟動這一位,等它回來再改(沒有改)': 'AIB가 이 AI를 다시 시작하는 중입니다. 돌아온 뒤 바꾸세요(바뀌지 않았습니다)', '它正在做事,等這一輪做完再改': '작업 중입니다. 이번 차례가 끝난 뒤 바꾸세요', '關掉「{x}」會降到討論研究:它只能讀和討論,不能改檔或跑指令;手上要寫程式的事會做不了。': '"{x}"을(를) 끄면 토론·조사로 내려갑니다: 읽고 토론만 할 수 있고 파일 수정이나 명령 실행은 못 합니다. 맡은 코딩 작업은 할 수 없게 됩니다.', '討論研究': '토론·조사', '沙盒開發': '샌드박스 개발', '完全權限': '전체 권한', '管理主機': '호스트 관리', '管理網站': '사이트 관리', '名稱要 1–20 個字,不能跟四種模式同名': '이름은 1–20자이며 모드 이름과 같을 수 없습니다', '這個模板已經不在了(可能別的分頁刪了)': '이 템플릿은 더 이상 없습니다(다른 탭에서 지웠을 수 있습니다)', '這個模板剛被改過,已重新讀一次;請再看一下': '이 템플릿이 방금 바뀌어 다시 읽었습니다. 다시 확인하세요', '名稱跟另一個模板重複': '같은 이름의 템플릿이 이미 있습니다', '有幾項這一版還沒有,AIB 沒有套': '이 버전에 아직 없는 항목이 있어 AIB가 적용하지 않았습니다', '找不到這一位': '이 AI를 찾을 수 없습니다', '這一位已封存': '이 AI는 보관되었습니다', '只有這台內建的頁面能改權限': '권한은 이 컴퓨터의 내장 페이지에서만 바꿀 수 있습니다', '換底模式請開一位新的(模板的底跟這一位現在的不同)': '기본 모드를 바꾸려면 새 AI를 여세요(이 템플릿의 기본이 이 AI와 다릅니다)', '模板關了這一版還關不掉的項目': '템플릿이 이 버전에서 아직 끌 수 없는 항목을 끕니다', '送出的內容不對,請重新整理再試': '보낸 내용이 올바르지 않습니다. 새로 고친 뒤 다시 시도하세요', '這台的頁面不能開完全權限(沒有問你,也沒有改)': '이 컴퓨터의 페이지에서는 전체 권한을 켤 수 없습니다(묻지 않았고 바뀐 것도 없습니다)', '管主機的這一位權限是固定的': '호스트를 관리하는 이 AI의 권한은 고정입니다', '這一位的模式讀不到,沒有改': '이 AI의 모드를 읽지 못해 바꾸지 않았습니다', '它正在做事,等這一輪做完再改(沒有改)': '작업 중입니다. 이번 차례가 끝난 뒤 바꾸세요(바뀌지 않았습니다)', '權限剛被改過,已重新讀一次;請再看一下': '권한이 방금 바뀌어 다시 읽었습니다. 다시 확인하세요', '這個請求已經用過了,請再按一次': '이 요청은 이미 사용되었습니다. 다시 누르세요', '確認窗的字太長,AIB 不送(沒有改)': '확인 창의 글이 너무 길어 AIB가 보내지 않았습니다(바뀌지 않았습니다)', '沒有通過本人驗證(沒有改)': '본인 확인을 통과하지 못했습니다(바뀌지 않았습니다)', '沒確認它停了,沒有改': '멈췄는지 확인하지 못해 바꾸지 않았습니다', 'AIB 出錯了,沒有確定有沒有改;請重開這個窗看一下': 'AIB에서 오류가 나서 바뀌었는지 확실하지 않습니다. 이 창을 다시 열어 확인하세요', '它這一輪做完才會再啟動': '이번 차례가 끝난 뒤 다시 시작합니다', '沒確認它停了,請到它那格看一下': '멈췄는지 확인하지 못했습니다. 해당 칸을 확인하세요', '再啟動沒成功,請按「再啟動」': '다시 시작하지 못했습니다. 「다시 시작」을 누르세요', '沒有變(權限跟現在一樣)': '바뀐 것 없음(지금과 같은 권한)', 'AIB 正在再啟動這一位,啟動完才生效': 'AIB가 이 AI를 다시 시작하는 중입니다. 시작된 뒤 적용됩니다', '驗證過了;再啟動這一位之後才生效': '확인했습니다. 이 AI를 다시 시작한 뒤 적용됩니다', '({w})': '({w})', '再啟動這一位之後才生效': '이 AI를 다시 시작한 뒤 적용됩니다', '送出中…': '보내는 중…', '等你按指紋': '지문 확인을 기다리는 중', '重新啟動中': '다시 시작하는 중', '重開後打開': '다시 시작 후 켜짐', '重開後關掉': '다시 시작 후 꺼짐', '用模板換權限:這一版 AIB 還沒有(要新版 AIB)': '템플릿으로 권한 바꾸기: 이 AIB 버전에는 아직 없습니다(새 AIB 필요)', '讀取中…': '불러오는 중…', '底 {m}': '기본 {m}', ' · 要開一位新的': ' · 새 AI 필요', '還沒有常用的權限;下面「把現在這組存成常用」存一組': '자주 쓰는 권한이 아직 없습니다. 아래 「지금 조합을 자주 씀으로 저장」으로 저장하세요', '把現在這組存成常用': '지금 조합을 자주 씀으로 저장', '取個名字': '이름 붙이기', '常用權限的名字': '자주 쓰는 권한 이름', '存起來': '저장', '現在:{m}': '지금: {m}', ' · 有一組再啟動後才生效': ' · 다시 시작 후 적용될 조합이 있습니다', '權限讀不到:{w}': '권한을 읽지 못했습니다: {w}', '這一位的權限:這一版 AIB 還沒給': '이 AI의 권한: 이 AIB 버전은 아직 제공하지 않습니다', '權限': '권한', '{n} · 席位 {c}': '{n} · 자리 {c}', '‹ 返回': '‹ 돌아가기', '關閉': '닫기', '常用': '자주 씀', '一般': '일반', '高風險': '고위험', '打開要按指紋': '켜려면 지문 필요', '打開一項要本人驗證;關掉不用。都是重新啟動這一位之後才生效。': '항목을 켜려면 본인 확인이 필요하고 끌 때는 필요 없습니다. 모두 이 AI를 다시 시작한 뒤 적용됩니다.', '換權限要整組換(上面的常用);調高要本人驗證,調高調低都是再啟動這一位之後才生效。': '권한은 조합 단위로 바꿉니다(위의 자주 씀). 올리려면 본인 확인이 필요하고, 올리든 내리든 이 AI를 다시 시작한 뒤 적용됩니다.', '正在重新啟動這一位,對話會接回來': '이 AI를 다시 시작하는 중입니다. 대화는 이어집니다', '已改成新的權限,但重新啟動沒成功{w};它停著,請按「開啟本席」': '새 권한으로 바꿨지만 다시 시작하지 못했습니다{w}. 멈춰 있으니 「이 자리 열기」를 누르세요', '已改成新的權限;它停下了,要你按「開啟本席」才會用新的權限回來': '새 권한으로 바꿨습니다. 멈췄으니 「이 자리 열기」를 누르면 새 권한으로 돌아옵니다', '把 {n}({c})的「{k}」從關到開': '{n}({c})의 「{k}」을(를) 꺼짐에서 켜짐으로', '把 {n}({c})的「{k}」從開到關': '{n}({c})의 「{k}」을(를) 켜짐에서 꺼짐으로', ':從 {a} 到 {b}': ': {a}에서 {b}(으)로', '之後': '그다음', '重新啟動這一位才生效': '이 AI를 다시 시작하면 적용됩니다', '一起打開': '함께 켜짐', '一起關掉': '함께 꺼짐', '已關掉「{k}」,降到{m},一起關掉:{x}。{r}': '「{k}」을(를) 끄고 {m}(으)로 낮췄습니다. 함께 꺼짐: {x}. {r}', '、': ', ', '已打開「{k}」:{r}': '「{k}」을(를) 켰습니다: {r}', '已關掉「{k}」:{r}': '「{k}」을(를) 껐습니다: {r}', '沒有打開「{k}」:{w}': '「{k}」을(를) 켜지 않았습니다: {w}', '沒有關掉「{k}」:{w}': '「{k}」을(를) 끄지 않았습니다: {w}', '把常用「{t}」套到 {n}({c}):從 {a} 到 {b}': '자주 쓰는 「{t}」을(를) {n}({c})에 적용: {a}에서 {b}(으)로', '已套用「{t}」:{r}': '「{t}」을(를) 적용했습니다: {r}', '沒有套用:{w}': '적용하지 않았습니다: {w}', '把「{t}」套到 {n}': '「{t}」을(를) {n}에 적용', '新增常用權限「{t}」': '자주 쓰는 권한 「{t}」 추가', '已存成常用「{t}」': '자주 씀 「{t}」(으)로 저장했습니다', '沒有存:{w}': '저장하지 않았습니다: {w}', '連不上': '연결할 수 없습니다', '對話、叫別的 AI': '대화, 다른 AI 부르기', '一定要開': '항상 켜짐', '寫程式': '코드 작성', '改程式碼,提交到自己的分支': '코드를 고치고 자기 브랜치에 커밋', '讀寫自己的資料夾': '자기 폴더 읽기·쓰기', '它自己那一份': '자기 몫만', '跑常用指令': '자주 쓰는 명령 실행', '測試、格式檢查這類': '테스트, 형식 검사 등', '更新第二大腦': '세컨드 브레인 업데이트', '把筆記寫進它綁的大腦': '연결된 브레인에 메모 쓰기', '學到的寫回人格': '배운 것을 페르소나에 다시 쓰기', '先提案,你同意才寫': '먼저 제안하고 동의하면 씁니다', '自己上網': '스스로 인터넷 사용', '查資料、下載': '자료 찾기, 다운로드', '讀寫其他資料夾': '다른 폴더 읽기·쓰기', '整台電腦,包括別的專案': '컴퓨터 전체, 다른 프로젝트 포함', '跑任何指令': '어떤 명령이든 실행', '安裝、刪除都可以': '설치·삭제도 가능', '推送到 GitHub': 'GitHub에 푸시', '送出程式碼、開 PR': '코드 보내기, PR 열기', '連主機': '호스트 연결', '使用已經指派給它的主機': '이미 배정된 호스트 사용', '主機設定': '호스트 설정', '新增、設定、移除主機或站台': '호스트나 사이트 추가·설정·제거' },
  };
  const lg = () => { const l = String((document.documentElement && document.documentElement.lang) || 'zh-TW'); return TR[l] ? l : TR[l.split('-')[0]] ? l.split('-')[0] : ''; };
  const tr = (s, v) => { const T = TR[lg()], o = (T && T[s]) || s; return v ? o.replace(/\{(\w+)\}/g, (m, k) => (k in v ? String(v[k]) : m)) : o; };
  const mn = (m) => tr(MODE[m] || m || '—');
  const code = (e) => String((e && ((e.body && e.body.error && e.body.error.code) || (e.body && e.body.reason) || e.code)) || '');
  const why = (e) => (window.r40owner && window.r40owner.said(e)) || (WHY[code(e)] && tr(WHY[code(e)])) || code(e) || tr('連不上');
  // 套模板的回應(ws.js ptRes):沒有 done 欄;沒說就是「再啟動這一位之後才生效」
  function res(r) {
    const w = r ? Object.keys(RESTART).find((k) => r[k]) : '';
    if (r && r.unchanged) return tr('沒有變(權限跟現在一樣)');
    if (r && r.restarting) return tr('AIB 正在再啟動這一位,啟動完才生效');
    if (r && r.pending_restart) return tr('驗證過了;再啟動這一位之後才生效') + (w ? tr('({w})', { w: tr(RESTART[w]) }) : '');
    return tr('再啟動這一位之後才生效');
  }
  const full = (c) => (window.R40_FULL && window.R40_FULL[c]) || '';
  const items = (o) => { const r = {}; for (const k of AIBD) r[k] = !!(o && o[k] === true); return r; };
  const same = (a, b) => AIBD.every((k) => !!a[k] === !!b[k]);

  /** 這一位是不是正在一輪裡:GET /api/v1/usage 那一席的列 turn_started_at 非 null(18992 12-17,跟 409 seat_busy 讀同一個紀錄)。讀不到 ⇒ 不知道,照常可按,送出後 409 那句還在 */
  function readTurn(sid) {
    if (!ST.get) return Promise.resolve();
    return ST.get('/api/v1/usage').then((u) => { ST.turn[sid] = ((u && u.usage) || []).some((r) => r && r.seat_id === sid && !!r.turn_started_at); }, () => { delete ST.turn[sid]; });
  }
  /** 權限頁開著就每 3 秒(跟對話頁 r40-chat-data 讀 usage 同間隔)再讀一次:開始做事就畫灰、做完就放回來;窗關了就停。
   *  r43(aeb5c VERIFY-r42-86911aa61f L1):原本只在打開時就在做事才讀,閒著打開、之後才開始做事的不會變灰 */
  function turnTick() {
    if (ST.tt || typeof setTimeout !== 'function') return;
    if (!(cur && full(cur.code))) return;
    ST.tt = setTimeout(() => { ST.tt = null; const box = document.getElementById('over'), sid = cur && full(cur.code); if (!sid || !box || !box.querySelector('[data-r40perm]')) return; readTurn(sid).then(() => { paint(); turnTick(); }); }, ST.gap);
  }
  async function load(sid) {
    const jobs = [readTurn(sid)];
    if (has('seat_perm_log')) jobs.push(ST.act({ type: 'seat_perm_log', seat_id: sid }).then((r) => { ST.log[sid] = { now: (r && r.now) || null, pending: (r && r.pending) || null }; }, (e) => { ST.log[sid] = { err: why(e) }; }));
    else ST.log[sid] = { err: '' };
    if (has('perm_template_list') && !ST.tpl) jobs.push(ST.act({ type: 'perm_template_list' }).then((r) => { ST.tpl = Array.isArray(r && r.templates) ? r.templates.filter((t) => t && typeof t.tpl_uid === 'string' && typeof t.name === 'string') : []; }, () => { ST.tpl = []; }));
    if (ST.get && !ST.mode[sid]) jobs.push(ST.get('/api/v1/seats?all=1').then((r) => { for (const s of (r && r.seats) || []) if (s && s.seat_id) ST.mode[s.seat_id] = String(s.mode || ''); }, () => {}));
    await Promise.all(jobs);
    paint(); turnTick();
  }
  /** 這一位現在的 {base, items, tpl_uid}:有 seat_perm_log 的 now 用它;沒有(用模式開的)照模式實際給的 */
  function nowOf(sid) {
    const L = ST.log[sid], n = L && L.now;
    if (n && n.items) return { base: String(n.base || ST.mode[sid] || ''), items: items(n.items), tpl: n.tpl_uid || '' };
    const m = (n && n.base) || ST.mode[sid] || ''; if (!GIVES[m]) return null;
    const it = {}; for (const k of AIBD) it[k] = GIVES[m].includes(k); return { base: m, items: it, tpl: '' };
  }

  function html(o) {
    const sid = full(o.code), L = ST.log[sid], N = sid ? nowOf(sid) : null, P = L && L.pending && L.pending.items ? items(L.pending.items) : null;
    const PI = typeof window.__r40PI !== 'undefined' ? window.__r40PI : [], RISK = window.__r40RISK || [];
    const sw = ([k, n, t]) => {
      const known = AIBD.includes(k), on = !!(N && known && N.items[k]), pend = P && known && !!P[k] !== on;
      // 開關照 aibd 讀到的「現在」畫(不先翻成想要的):送出中 / 等指紋 / 重新啟動中只寫在旁邊那格
      const w = ST.sw && ST.sw.sid === sid && ST.sw.k === k ? ST.sw : null;
      const em = !known ? '—' : w ? tr(SWSAY[w.phase]) : pend ? (P[k] ? tr('重開後打開') : tr('重開後關掉')) : '';
      const live = known && canSw();
      // 正在做事畫灰要看得出來(afb95 REVIEW-r43-permlive N2:原本只有開關圖 .5 透明,截圖看不出):整列轉灰、字也淡;shell.css 是產生檔,用 data-st(r40-st 套成 style)
      const dim = live && !!ST.turn[sid];
      // aibd 沒有的項目(主機設定 hostadm)畫灰、旁邊寫「—」:按了也不會送(39ac5 12-17 r42,9ad07 派第 4 件)
      return `<button class="sw" role="switch" aria-checked="${on}" data-r40pk="${k}"${live ? '' : ' data-todo="perm.item"'}${dim ? ' data-st="filter:grayscale(1);opacity:.55"' : ''} ${k === 'chat' || !known || !N || (live && (NOSW.includes(k) || ST.busy || !!ST.sw || !!ST.turn[sid])) ? 'disabled' : ''}><span><b>${esc(tr(n))}</b><small>${esc(tr(t))}</small></span><em>${esc(em)}</em><svg viewBox="0 0 46 26" aria-hidden="true"><rect width="46" height="26" rx="13"/><circle cx="13" cy="13" r="10"/></svg></button>`;
    };
    const T = ST.tpl || [], canApply = has('perm_template_apply');
    const pms = !has('perm_template_list') ? `<p class="dim sm">${esc(tr('用模板換權限:這一版 AIB 還沒有(要新版 AIB)'))}</p>`
      : !ST.tpl ? `<p class="dim sm">${esc(tr('讀取中…'))}</p>`
        : T.length ? `<div class="pms">${T.map((t) => { const it = items(t.items), diff = N && t.base !== N.base, cur = !!(N && (N.tpl === t.tpl_uid || (t.base === N.base && same(it, N.items)))); const no = diff && !canSw(); const tb = !!ST.turn[sid]; return `<button data-r40ps="${esc(t.tpl_uid)}" aria-pressed="${cur}"${no || tb || !canApply || ST.busy || ST.sw ? ' disabled' : ''}${no ? ` title="${esc(tr(WHY.template_base_differs))}"` : ''}><b>${esc(t.name)}</b><small>${esc(tr('底 {m}', { m: mn(t.base) }))}${no ? esc(tr(' · 要開一位新的')) : ''}</small></button>`; }).join('')}</div>`
          : `<p class="dim sm">${esc(tr('還沒有常用的權限;下面「把現在這組存成常用」存一組'))}</p>`;
    const matched = N && T.some((t) => t.base === N.base && same(items(t.items), N.items));
    const save = !N || matched || !has('perm_template_add') ? '' : !ST.naming ? `<button class="link pmsv" data-r40pmsave>${esc(tr('把現在這組存成常用'))}</button>` : `<form class="pmf" data-r40pmf><input class="field" id="r40pmn" maxlength="20" placeholder="${esc(tr('取個名字'))}" aria-label="${esc(tr('常用權限的名字'))}"><button class="s">${esc(tr('存起來'))}</button></form>`;
    const head = N ? `<p class="dim sm">${esc(tr('現在:{m}', { m: mn(N.base) }))}${L && L.pending ? esc(tr(' · 有一組再啟動後才生效')) : ''}</p>${ST.turn[sid] && (canSw() || has('perm_template_apply')) ? `<p class="sm" role="status" data-r40pturn>${esc(tr('它正在做事,等這一輪做完再改'))}</p>` : ''}` : `<p class="dim sm">${esc(L ? (L.err ? tr('權限讀不到:{w}', { w: L.err }) : tr('這一位的權限:這一版 AIB 還沒給')) : tr('讀取中…'))}</p>`;
    // 關掉會降到討論研究的那幾項(aibd 不擋、也不算手上有幾件;18992 12-17:不寫 N,寫通用的提醒)。不止一項時寫「其中任何一項」:關掉一項就會降,不是三項都要關(afb95 附錄 5 N1)
    const toSafe = N && canSw() && N.base !== 'safe' ? PI.filter(([k]) => AIBD.includes(k) && k !== 'brain' && !NOSW.includes(k) && N.items[k] && GIVES[N.base] && GIVES[N.base].includes(k) && lowerFor(N.base, k) === 'safe').map(([, n]) => tr(n)) : [];
    const safeSay = toSafe.length ? `<p class="dim sm" data-r40psafe>${esc(toSafe.length > 1 ? tr('關掉「{x}」其中任何一項,就會降到討論研究:它只能讀和討論,不能改檔或跑指令;手上要寫程式的事會做不了。', { x: toSafe.join(tr('、')) }) : tr('關掉「{x}」會降到討論研究:它只能讀和討論,不能改檔或跑指令;手上要寫程式的事會做不了。', { x: toSafe.join(tr('、')) }))}</p>` : '';
    const msg = ST.msg ? `<p class="sm" role="status"${ST.bad ? ' data-st="color:var(--red)"' : ''}>${esc(ST.msg)}</p>` : '';
    return `<div class="ov"><div class="box sp pm" role="dialog" aria-modal="true" aria-labelledby="pmt" data-r40perm><header><div><h2 id="pmt">${esc(tr('權限'))}</h2><span class="dim sm">${esc(tr('{n} · 席位 {c}', { n: o.n, c: o.code }))}</span></div><div class="hb"><button class="s" data-pmback>${esc(tr('‹ 返回'))}</button><button class="s" data-a="closeov">${esc(tr('關閉'))}</button></div></header>`
      + `${head}<h3>${esc(tr('常用'))}</h3>${pms}${save}${msg}`
      + `<div class="sp2"><section><h3>${esc(tr('一般'))}</h3>${PI.filter((x) => !RISK.includes(x[0])).map(sw).join('')}${safeSay}</section><section class="rk"><h3>${esc(tr('高風險'))} <span class="dim">${esc(tr('打開要按指紋'))}</span></h3>${PI.filter((x) => RISK.includes(x[0])).map(sw).join('')}<p class="dim sm">${esc(canSw() ? tr('打開一項要本人驗證;關掉不用。都是重新啟動這一位之後才生效。') : tr('換權限要整組換(上面的常用);調高要本人驗證,調高調低都是再啟動這一位之後才生效。'))}</p></section></div></div></div>`;
  }
  // 一項一項開關(r41 2;18992 seat_perm_set {seat_id, items(11 項全送), idem_key, ticket?},deny_unknown_fields,不送 base)
  //   aibd 自己挑模式:安全 < 沙盒 < 完全權限 裡最低、能給到每一項打開的那個;那個模式給的都會一起開(只有第二大腦能在模式裡關)。回的 items 才是這一位真的有的
  //   人格提案(persona)、連主機(host)沒有模式給 ⇒ 409 item_not_enforceable,開關畫灰;主機設定(hostadm)aibd 沒有 ⇒「—」
  //   afb95:調高只能從本人的頁面發起、確認句寫名字 + 五碼 +「從 X 到 Y」、取消 / 逾時 / 失敗開關照原樣、調低不用指紋也不能擋
  //   調高 = 202 + ticket(r40owner 照常跑;重送帶同一個 idem_key,r40owner 是同一個 body 再加 ticket)
  const SW_ACT = 'seat_perm_set';
  const canSw = () => has(SW_ACT);
  const NOSW = ['chat', 'persona', 'host'];
  const SWSAY = { send: '送出中…', finger: '等你按指紋', restart: '重新啟動中' }; // R22:值是 tr 的鍵
  const idem = () => (window.crypto && crypto.randomUUID ? crypto.randomUUID() : 'r40pm-' + Date.now().toString(36) + Math.random().toString(16).slice(2));
  /** 這組 items 會落在哪個模式(照 aibd:最低、能給到每一項打開的;第二大腦不算) */
  /** 比 from 低、不給 k 的模式裡最高的那個(沒有:空字) */
  const lowerFor = (from, k) => { const L = ['safe', 'work', 'dgrs'], i = L.indexOf(from); return i > 0 ? L.slice(0, i).reverse().find((m) => !GIVES[m].includes(k)) || '' : ''; };
  const modeFor = (it) => ['safe', 'work', 'dgrs'].find((m) => AIBD.every((k) => k === 'brain' || !it[k] || GIVES[m].includes(k))) || '';
  /** seat_perm_set 的回應寫成一句(不說已生效,除非 aibd 說正在重開) */
  function swRes(r, raise) {
    // 降到沙盒開發而它的資料夾不能用來開發 ⇒ aibd 再降到討論研究(lowered_further = 原因的代碼):先說為什麼
    if (r && r.lowered_further) return tr('沒有停在沙盒開發:{w}。', { w: WHY[r.lowered_further] ? tr(WHY[r.lowered_further]) : String(r.lowered_further) }) + swRes(Object.assign({}, r, { lowered_further: null }), raise);
    if (r && r.unchanged) return tr('沒有變(權限跟現在一樣)');
    if (r && r.restarting) return tr('正在重新啟動這一位,對話會接回來');
    if (r && r.restart_failed) return tr('已改成新的權限,但重新啟動沒成功{w};它停著,請按「開啟本席」', { w: r.why ? tr('({w})', { w: String(r.why) }) : '' });
    if (r && r.stopped && r.restart_asks_owner) return tr('已改成新的權限;它停下了,要你按「開啟本席」才會用新的權限回來');
    return raise ? tr('驗證過了;再啟動這一位之後才生效') : tr('再啟動這一位之後才生效');
  }
  async function send(sid, o, it, what, more) {
    const r = await window.r40owner.act(SW_ACT, { seat_id: sid, items: it, idem_key: idem() }, what, more);
    // 回的 items 是這一位真的有的:先照它畫，再讀一次 seat_perm_log
    if (r && r.items && typeof r.items === 'object') ST.log[sid] = Object.assign({}, ST.log[sid], { now: { base: String(r.mode || (ST.log[sid] && ST.log[sid].now && ST.log[sid].now.base) || ''), items: items(r.items) } });
    if (r && r.mode) ST.mode[sid] = String(r.mode);
    return r;
  }
  async function toggle(k) {
    const o = cur, sid = o && full(o.code), N = sid ? nowOf(sid) : null;
    if (!sid || !N || !AIBD.includes(k) || NOSW.includes(k) || ST.busy || ST.sw || !canSw() || ST.turn[sid]) return;
    const want = !N.items[k], name = tr(((window.__r40PI || []).find((x) => x[0] === k) || [k, k])[1]);
    const it = Object.assign(items(N.items), { [k]: want }), from = N.base;
    // 關掉的是現在這個模式一定給的(模式裡只有第二大腦能關):只關這一項 aibd 會回「沒有變」(aeb5c 12-17 L2)⇒ 降到不給這一項的模式,那個模式不給的一起關,一次送出
    const down = !want && k !== 'brain' && GIVES[from] && GIVES[from].includes(k) ? lowerFor(from, k) : '';
    const drop = down ? AIBD.filter((x) => x !== k && it[x] && !GIVES[down].includes(x)) : [];
    for (const x of drop) it[x] = false;
    const to = modeFor(it);
    // 換模式時一起打開的那幾項照實寫
    const also = to && to !== from && GIVES[to] ? GIVES[to].filter((x) => x !== k && x !== 'brain' && !N.items[x]).map((x) => tr(((window.__r40PI || []).find((y) => y[0] === x) || [x, x])[1])) : [];
    ST.sw = { sid, k, want, phase: want ? 'finger' : 'send' }; ST.msg = ''; ST.bad = false; paint();
    const what = (want ? tr('把 {n}({c})的「{k}」從關到開', { n: o.n, c: o.code, k: name }) : tr('把 {n}({c})的「{k}」從開到關', { n: o.n, c: o.code, k: name })) + (to && to !== from ? tr(':從 {a} 到 {b}', { a: mn(from), b: mn(to) }) : '');
    const nameOf = (x) => tr(((window.__r40PI || []).find((y) => y[0] === x) || [x, x])[1]);
    let dropN = drop.map(nameOf);
    const more = [[tr('之後'), tr('重新啟動這一位才生效')]].concat(also.length ? [[tr('一起打開'), also.join(tr('、'))]] : [], dropN.length ? [[tr('一起關掉'), dropN.join(tr('、'))]] : []);
    try {
      const r = await send(sid, o, it, what, more);
      if (r && r.restarting) { ST.sw.phase = 'restart'; paint(); }
      // 真的落在哪個模式、關了哪幾項,照 aibd 回的寫(aeb5c 12-19 M:頁面自己算的會說錯)
      const got = r && MODE[r.mode] ? r.mode : to;
      if (!want && r && r.items && typeof r.items === 'object') dropN = AIBD.filter((x) => x !== k && N.items[x] && r.items[x] !== true).map(nameOf);
      ST.msg = (want ? tr('已打開「{k}」:{r}', { k: name, r: swRes(r, want) }) : dropN.length && !(r && r.unchanged) ? tr('已關掉「{k}」,降到{m},一起關掉:{x}。{r}', { k: name, m: mn(got), x: dropN.join(tr('、')), r: swRes(r, want) }) : tr('已關掉「{k}」:{r}', { k: name, r: swRes(r, want) })); ST.bad = !!(r && r.restart_failed);
    } catch (e) { ST.msg = (want ? tr('沒有打開「{k}」:{w}', { k: name, w: why(e) }) : tr('沒有關掉「{k}」:{w}', { k: name, w: why(e) })); ST.bad = true; }
    ST.sw = null; paint(); load(sid);
  }
  let cur = null;
  function paint() {
    const box = document.getElementById('over'), o = cur; if (!box || !o) return;
    if (box.innerHTML && !box.querySelector('[data-r40perm]')) return; // 別的窗(本人驗證)在上面時先不畫
    const b = box.querySelector('.box.sp'), top = b ? b.scrollTop : 0, h = html(o);
    if (b && box.innerHTML === h) return;
    box.innerHTML = h;
    const nb = box.querySelector('.box.sp'); if (nb) nb.scrollTop = top;
    if (ST.naming) { const i = document.getElementById('r40pmn'); if (i) i.focus(); } else { const k = box.querySelector('[data-pmback]'); if (k && !box.contains(document.activeElement)) k.focus({ preventScroll: true }); }
  }
  /** shell 的 perm() 換成這個:開這一位的權限頁 */
  function open() {
    const o = typeof S === 'object' && S && Array.isArray(S.open) ? S.open.find((x) => x.code === S.sp) : null; if (!o) return;
    if (cur !== o) { ST.msg = ''; ST.naming = false; }
    cur = o; const box = document.getElementById('over'); if (box) box.innerHTML = '';
    paint();
    const sid = full(o.code); if (sid) load(sid);
  }
  async function apply(uid) {
    const o = cur, sid = o && full(o.code), t = (ST.tpl || []).find((x) => x.tpl_uid === uid); if (!sid || !t || ST.busy || ST.turn[sid]) return;
    ST.busy = true; ST.msg = tr('送出中…'); ST.bad = false; paint();
    // 底不同的常用組:照 18992 改送 seat_perm_set {items}(調高一樣要指紋;存常用組時按過的不算)
    const N = nowOf(sid);
    if (N && t.base !== N.base && canSw()) {
      const it = items(t.items), to = modeFor(it);
      try { const r = await send(sid, o, it, tr('把常用「{t}」套到 {n}({c}):從 {a} 到 {b}', { t: t.name, n: o.n, c: o.code, a: mn(N.base), b: mn(to || t.base) }), [[tr('之後'), tr('重新啟動這一位才生效')]]); const up = ['safe', 'work', 'dgrs'].indexOf(to) > ['safe', 'work', 'dgrs'].indexOf(N.base); ST.msg = tr('已套用「{t}」:{r}', { t: t.name, r: swRes(r, up) }); ST.bad = !!(r && r.restart_failed); }
      catch (e) { ST.msg = tr('沒有套用:{w}', { w: why(e) }); ST.bad = true; }
      ST.busy = false; paint(); load(sid); return;
    }
    try { const r = await window.r40owner.act('perm_template_apply', { seat_id: sid, tpl_uid: t.tpl_uid, rev: t.rev }, tr('把「{t}」套到 {n}', { t: t.name, n: o.n })); ST.msg = tr('已套用「{t}」:{r}', { t: t.name, r: res(r) }); ST.bad = false; }
    catch (e) { ST.msg = tr('沒有套用:{w}', { w: why(e) }); ST.bad = true; if (code(e) === 'template_changed' || code(e) === 'template_unknown') ST.tpl = null; }
    ST.busy = false; paint(); load(sid);
  }
  async function save(name) {
    const o = cur, sid = o && full(o.code), N = sid ? nowOf(sid) : null; if (!N || ST.busy) return;
    const nm = String(name || '').replace(/[\u0000-\u001f\u007f]/g, '').trim();
    if (!nm || Array.from(nm).length > 20 || Object.values(MODE).includes(nm) || Object.keys(MODE).includes(nm)) { ST.msg = tr(WHY.template_name); ST.bad = true; return paint(); }
    ST.busy = true; ST.naming = false; ST.msg = ''; paint();
    try { await window.r40owner.act('perm_template_add', { name: nm, base: N.base, items: N.items }, tr('新增常用權限「{t}」', { t: nm })); ST.msg = tr('已存成常用「{t}」', { t: nm }); ST.bad = false; ST.tpl = null; }
    catch (e) { ST.msg = tr('沒有存:{w}', { w: why(e) }); ST.bad = true; }
    ST.busy = false; paint(); load(sid);
  }
  document.addEventListener('click', (e) => {
    const t = e.target.closest && e.target.closest('[data-r40perm] [data-r40ps],[data-r40perm] [data-r40pmsave],[data-r40perm] [data-r40pk]:not([data-todo])');
    if (!t) return;
    e.preventDefault(); e.stopImmediatePropagation();
    if (t.disabled) return;
    if (t.hasAttribute('data-r40pk')) toggle(t.dataset.r40pk);
    else if (t.hasAttribute('data-r40pmsave')) { ST.naming = true; paint(); } else apply(t.dataset.r40ps);
  }, true);
  document.addEventListener('submit', (e) => { if (!(e.target.matches && e.target.matches('[data-r40pmf]'))) return; e.preventDefault(); e.stopImmediatePropagation(); const i = document.getElementById('r40pmn'); save(i ? i.value : ''); }, true);

  // 設定窗下排沒有「權限」(shell spBtns() 抄的是舊 ws.js 標頭的鈕,r40 的對話層沒有那排;39ac5 12-16 r41 2):自己補一顆，按了開這一位的權限頁
  function addBtn() {
    const box = document.getElementById('over'), spa = box && box.querySelector('.box.sp:not(.pm) .spa');
    if (!spa || spa.querySelector('[data-r40pmopen]') || [...spa.querySelectorAll('[data-spa]')].some((x) => /權限/.test(x.textContent) || x.textContent.includes(tr('權限')))) return; // R22:值是 tr 的鍵(認 shell 自己那顆鈕:中文字,或 r40-i18n 換過的這一語的字;afb95 N1)
    spa.insertAdjacentHTML('afterbegin', `<button class="s" type="button" data-r40pmopen>${esc(tr('權限'))}</button>`);
  }
  document.addEventListener('click', (e) => { const t = e.target.closest && e.target.closest('[data-r40pmopen]'); if (!t) return; e.preventDefault(); e.stopImmediatePropagation(); open(); }, true);
  let mo = null;
  let tries = 0;
  const watch = () => { const box = document.getElementById('over'); if (mo) return; if (!box) { if (++tries < 40 && typeof setTimeout === 'function') setTimeout(watch, 300); return; } mo = new MutationObserver(addBtn); mo.observe(box, { childList: true, subtree: true }); addBtn(); };
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', watch); else watch();

  window.r40perm = {
    init(o) { ST.act = o.act; ST.get = o.get || null; ST.ver = typeof o.ver === 'function' ? o.ver : null; },
    open, _st: ST, _html: html, _TR: TR, tr, _toggle: toggle, _nowOf: nowOf, _res: res, _apply: apply, _save: save, // ws-static 在 vm 裡實跑
  };
  if (window.__r40permHook) window.__r40permHook();
})();
