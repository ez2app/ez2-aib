// r41 席位設定窗的「AI 模型」:選了別的版本先問，確定才換(39ac5 12-16;9ad07 r41 1,Andy 甲)
// shell.js 的 choose() 在開著的席(PK.u = '+…')選模型時先問這支 differs();不一樣就交給 ask(),shell 不再自己改。
//   問的窗 = r40b sys() 那種(.ov > .sys,畫在 #over,蓋掉設定窗):「把 <名稱> 從 <舊> 換成 <新>?換了會重新啟動這一位，對話會接回來」
//   確定 → act seat_model_set {seat_id, model, idem_key}(跟 ws.js 標頭「換模型」同一個 act;dgrs 席 202 要本人驗證，走 r40owner)
//   取消 / Esc → 回設定窗，選的還是原本那個(沒改 o.c)
//   成功才改這一位的模型欄;失敗寫為什麼，模型欄不動。aibd 說「換了但重開沒成功」那幾種照實寫，也算換了。
(function () {
  'use strict';
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  // R22 四語(39ac5 12-17,9ad07 r41):中文那句就是鍵;en / ja / ko 照表換,{x} 換成值;語言看 <html lang>(同 r40-fold、r40data.brainWhy),表裡沒有的照中文
  const TR = {
    en: { '這一頁現在不能換模型;AIB 剛更新過的話,請重新配對': 'This page can\'t change the model right now. If AIB was just updated, pair it again', '這次沒有換成,還用原本的;請再試一次': 'It didn\'t change this time and still uses the old one. Try again', '不確定有沒有換成。先看左邊那一位現在用哪個模型': 'Not sure whether it changed. Check on the left which model it uses now', '預設 · {v}': 'Default · {v}', '已換好:{m} · 重新啟動過,這是新的一段對話': 'Done: {m} · restarted, this is a new conversation', '換了會重新啟動這一位,它不會記得前面聊的;原本的對話留在紀錄裡': 'This restarts this AI and it won\'t remember the earlier conversation; the old one stays in the record', '重新啟動這一位,它不會記得前面聊的': 'Restarts this AI; it won\'t remember the earlier conversation', '這個帳號沒有列出模型;有沒有這些,開了才知道': 'This account doesn\'t list its models. You\'ll know which ones work once the seat opens', '會換成新的模型,對話接著。可能要重新啟動一次': 'Changes to the new model and keeps the conversation. It may restart once', '會接回同一段對話,改用新的模型': 'Goes back to the same conversation with the new model', '會重新啟動一次,它不會記得前面聊的': 'Restarts once and won\'t remember the earlier conversation', '會用新的模型開,它不會記得前面聊的': 'Opens with the new model and won\'t remember the earlier conversation', '。重新啟動要按 1 次指紋': '. A restart needs 1 fingerprint', '。': '.', '這個帳號不能用這個模型': 'This account cannot use this model', '這個名字對不到模型': 'This name does not match a model', '這個帳號沒有列預設的模型': 'This account lists no default model', '這一席還沒記到是哪個帳號;哪些不能用還不知道': 'No account is recorded for this seat yet, so which models are unavailable is not known', '已經是 {m},沒有送出': 'Already {m}; nothing sent', '從 {a} 換成 {b} · 比較貴': 'From {a} to {b} · costs more', '從 {a} 換成 {b}': 'From {a} to {b}', '當場換，不用重新啟動': 'Switches right away; no restart', '已換好:{m} · 當場換,沒有重新啟動': 'Done: {m} · switched right away, no restart', '已換好:{m} · 重新啟動過,對話接回來了': 'Done: {m} · restarted, the conversation continues', '已換成 {m} · 這一輪做完就用新的': 'Changed to {m} · used once this turn finishes', '已換好:{m}': 'Done: {m}', '它正在做事,等這一輪做完再換': 'It is busy. Change it after this turn finishes', '模型名稱不對': 'The model name is not valid', '送出的內容不對,請重新整理再試': 'What was sent is not valid. Reload the page and try again', '只有這台內建的頁面能換模型': 'Only the built-in page on this computer can change the model',
      '這一位沒有模式,換不了': 'This AI has no mode, so it cannot be changed', '找不到這一位': 'This AI cannot be found', '這一位已封存': 'This AI is archived', '這個版本不在清單裡,重開這個窗讀新清單再選': 'This version is not on the list. Reopen this window to load the new list, then choose again',
      '模型換了,但重新啟動沒成功;請按「開啟本席」': 'The model was changed, but the restart failed. Press "Open this seat"', '模型換了,但沒確認它停了;請到它那格看一下': 'The model was changed, but it was not confirmed to have stopped. Check its panel', '模型換了,正在重新啟動': 'The model was changed. Restarting',
      '換 AI 模型': 'Change AI model', '把 {n} 從 {a} 換成 {b}?': 'Change {n} from {a} to {b}?', '換了會重新啟動這一位。Grok 換模型會開一段新對話(Grok 不接受沿用原本的對話),原本的對話留在紀錄裡': 'This restarts this AI. Changing the Grok model starts a new conversation (Grok cannot continue the old one); the old conversation stays in the record',
      '換了會重新啟動這一位,對話會接回來': 'This restarts this AI; the conversation continues where it left off', '席位 {c}': 'Seat {c}', '取消': 'Cancel', '確定': 'Confirm',
      '沒換成:找不到這一位的完整席號,請重新整理': 'Not changed: the full seat id of this AI was not found. Reload the page', '沒換成:讀不到預設是哪個版本,請直接選一個版本': 'Not changed: could not tell which version the default is. Pick a version directly',
      '換成 {m}:送出中…': 'Changing to {m}: sending…', '把 {n}({c})從 {a} 換成 {b}': 'Change {n} ({c}) from {a} to {b}', '之後': 'After', '重新啟動這一位,Grok 開一段新對話,原本的對話留在紀錄裡': 'Restarts this AI; Grok starts a new conversation and the old one stays in the record',
      '重新啟動這一位,對話會接回來': 'Restarts this AI; the conversation continues', '這一席的資料還沒讀到,沒有送出;請再選一次': "This seat's data hasn't loaded yet; nothing was sent. Please choose again", '上一次換模型還在送,這次沒有送出;等它寫好再選': 'The previous model change is still being sent; this one was not sent. Choose again when it finishes', '換成 {m}:確認中…': 'Switching to {m}: checking…', '{b} 換模型要重新啟動這一位;請在席位設定換': 'Changing the {b} model restarts this AI; change it in the seat settings', '這一席沒辦法當場換成 {m}(要重新啟動);請在席位設定換': 'This seat cannot switch to {m} right away (it needs a restart); change it in the seat settings', '沒換成:{w}': 'Not changed: {w}', '這次沒換:你後來又選了別的版本,照後來那次換': 'Not changed this time: you picked another version right after, so that one is used', '沒有通過本人驗證': 'The owner check was not passed', '沒有回應': 'No response' },
    ja: { '這一頁現在不能換模型;AIB 剛更新過的話,請重新配對': 'このページでは今モデルを変更できません。AIB を更新したばかりなら、もう一度ペアリングしてください', '這次沒有換成,還用原本的;請再試一次': '今回は切り替わらず、元のままです。もう一度お試しください', '不確定有沒有換成。先看左邊那一位現在用哪個模型': '変更できたか分かりません。左側で今のモデルを確認してください', '預設 · {v}': '既定 · {v}', '已換好:{m} · 重新啟動過,這是新的一段對話': '切り替え完了:{m} · 再起動し、新しい会話になりました', '換了會重新啟動這一位,它不會記得前面聊的;原本的對話留在紀錄裡': 'このAIを再起動します。これまでの会話は引き継がれません。元の会話は記録に残ります', '重新啟動這一位,它不會記得前面聊的': 'このAIを再起動します。これまでの会話は引き継がれません', '這個帳號沒有列出模型;有沒有這些,開了才知道': 'このアカウントはモデルの一覧を出していません。使えるかどうかは開くと分かります', '會換成新的模型,對話接著。可能要重新啟動一次': '新しいモデルに切り替え、会話は続きます。一度再起動することがあります', '會接回同一段對話,改用新的模型': '同じ会話に戻り、新しいモデルを使います', '會重新啟動一次,它不會記得前面聊的': '一度再起動し、これまでの会話は引き継がれません', '會用新的模型開,它不會記得前面聊的': '新しいモデルで開きます。これまでの会話は引き継がれません', '。重新啟動要按 1 次指紋': '。再起動には指紋が 1 回必要です', '。': '。', '這個帳號不能用這個模型': 'このアカウントではこのモデルを使えません', '這個名字對不到模型': 'この名前に合うモデルがありません', '這個帳號沒有列預設的模型': 'このアカウントには既定のモデルがありません', '這一席還沒記到是哪個帳號;哪些不能用還不知道': 'この席のアカウントはまだ記録されていません。使えないモデルはまだ分かりません', '已經是 {m},沒有送出': 'すでに {m} です。送信していません', '從 {a} 換成 {b} · 比較貴': '{a} から {b} へ · 料金が高くなります', '從 {a} 換成 {b}': '{a} から {b} へ', '當場換，不用重新啟動': 'その場で切り替えます。再起動しません', '已換好:{m} · 當場換,沒有重新啟動': '切り替え完了:{m} · その場で切り替え、再起動なし', '已換好:{m} · 重新啟動過,對話接回來了': '切り替え完了:{m} · 再起動し、会話は続いています', '已換成 {m} · 這一輪做完就用新的': '{m} に変更 · このターンが終わると新しい版を使います', '已換好:{m}': '切り替え完了:{m}', '它正在做事,等這一輪做完再換': '作業中です。このターンが終わってから変更してください', '模型名稱不對': 'モデル名が正しくありません', '送出的內容不對,請重新整理再試': '送信内容が正しくありません。再読み込みしてもう一度お試しください', '只有這台內建的頁面能換模型': 'モデルを変更できるのは、このパソコンの内蔵ページだけです',
      '這一位沒有模式,換不了': 'このAIにはモードがないため変更できません', '找不到這一位': 'このAIが見つかりません', '這一位已封存': 'このAIはアーカイブ済みです', '這個版本不在清單裡,重開這個窗讀新清單再選': 'このバージョンは一覧にありません。このウィンドウを開き直し、新しい一覧から選んでください',
      '模型換了,但重新啟動沒成功;請按「開啟本席」': 'モデルは変更しましたが、再起動に失敗しました。「この席を開く」を押してください', '模型換了,但沒確認它停了;請到它那格看一下': 'モデルは変更しましたが、停止を確認できませんでした。このAIの枠を確認してください', '模型換了,正在重新啟動': 'モデルを変更しました。再起動しています',
      '換 AI 模型': 'AIモデルを変更', '把 {n} 從 {a} 換成 {b}?': '{n} を {a} から {b} に変更しますか?', '換了會重新啟動這一位。Grok 換模型會開一段新對話(Grok 不接受沿用原本的對話),原本的對話留在紀錄裡': 'このAIを再起動します。Grok はモデルを変えると新しい会話になります(Grok は元の会話を引き継げません)。元の会話は記録に残ります',
      '換了會重新啟動這一位,對話會接回來': 'このAIを再起動します。会話はそのまま続きます', '席位 {c}': '席 {c}', '取消': 'キャンセル', '確定': '確定',
      '沒換成:找不到這一位的完整席號,請重新整理': '変更していません:このAIの完全な席番号が見つかりません。再読み込みしてください', '沒換成:讀不到預設是哪個版本,請直接選一個版本': '変更していません:既定がどのバージョンか読み取れません。バージョンを直接選んでください',
      '換成 {m}:送出中…': '{m} に変更:送信中…', '把 {n}({c})從 {a} 換成 {b}': '{n}({c})を {a} から {b} に変更', '之後': 'その後', '重新啟動這一位,Grok 開一段新對話,原本的對話留在紀錄裡': 'このAIを再起動します。Grok は新しい会話を始め、元の会話は記録に残ります',
      '重新啟動這一位,對話會接回來': 'このAIを再起動します。会話は続きます', '這一席的資料還沒讀到,沒有送出;請再選一次': 'この席の情報をまだ読み込めていないため送信していません。もう一度選んでください', '上一次換模型還在送,這次沒有送出;等它寫好再選': '前回のモデル変更を送信中のため、今回は送信していません。終わってから選んでください', '換成 {m}:確認中…': '{m} に切り替え:確認中…', '{b} 換模型要重新啟動這一位;請在席位設定換': '{b} のモデル変更にはこの AI の再起動が必要です。席の設定で変えてください', '這一席沒辦法當場換成 {m}(要重新啟動);請在席位設定換': 'この席はその場で {m} に切り替えられません(再起動が必要)。席の設定で変えてください', '沒換成:{w}': '変更していません:{w}', '這次沒換:你後來又選了別的版本,照後來那次換': '今回は変更していません。直後に別の版を選んだので、そちらを使います', '沒有通過本人驗證': '本人確認を通過しませんでした', '沒有回應': '応答がありません' },
    ko: { '這一頁現在不能換模型;AIB 剛更新過的話,請重新配對': '이 페이지에서는 지금 모델을 바꿀 수 없습니다. AIB를 방금 업데이트했다면 다시 페어링하세요', '這次沒有換成,還用原本的;請再試一次': '이번에는 바뀌지 않아 원래 모델을 씁니다. 다시 시도하세요', '不確定有沒有換成。先看左邊那一位現在用哪個模型': '바뀌었는지 확실하지 않습니다. 왼쪽에서 지금 모델을 확인하세요', '預設 · {v}': '기본 · {v}', '已換好:{m} · 重新啟動過,這是新的一段對話': '바꿨습니다: {m} · 다시 시작했고 새 대화입니다', '換了會重新啟動這一位,它不會記得前面聊的;原本的對話留在紀錄裡': '이 AI를 다시 시작하며 이전 대화는 기억하지 못합니다. 원래 대화는 기록에 남습니다', '重新啟動這一位,它不會記得前面聊的': '이 AI를 다시 시작합니다. 이전 대화는 기억하지 못합니다', '這個帳號沒有列出模型;有沒有這些,開了才知道': '이 계정은 모델 목록을 알려 주지 않습니다. 쓸 수 있는지는 열어 봐야 압니다', '會換成新的模型,對話接著。可能要重新啟動一次': '새 모델로 바꾸고 대화는 이어집니다. 한 번 다시 시작할 수 있습니다', '會接回同一段對話,改用新的模型': '같은 대화로 돌아가 새 모델을 씁니다', '會重新啟動一次,它不會記得前面聊的': '한 번 다시 시작하며 이전 대화는 기억하지 못합니다', '會用新的模型開,它不會記得前面聊的': '새 모델로 열며 이전 대화는 기억하지 못합니다', '。重新啟動要按 1 次指紋': '. 다시 시작하려면 지문 1회가 필요합니다', '。': '.', '這個帳號不能用這個模型': '이 계정에서는 이 모델을 쓸 수 없습니다', '這個名字對不到模型': '이 이름과 맞는 모델이 없습니다', '這個帳號沒有列預設的模型': '이 계정에는 기본 모델이 없습니다', '這一席還沒記到是哪個帳號;哪些不能用還不知道': '이 자리의 계정이 아직 기록되지 않아 어떤 모델을 쓸 수 없는지 아직 모릅니다', '已經是 {m},沒有送出': '이미 {m}입니다. 보내지 않았습니다', '從 {a} 換成 {b} · 比較貴': '{a}에서 {b}(으)로 · 더 비쌉니다', '從 {a} 換成 {b}': '{a}에서 {b}(으)로', '當場換，不用重新啟動': '바로 바꿉니다. 다시 시작하지 않습니다', '已換好:{m} · 當場換,沒有重新啟動': '바꿨습니다: {m} · 바로 바꿈, 다시 시작 안 함', '已換好:{m} · 重新啟動過,對話接回來了': '바꿨습니다: {m} · 다시 시작했고 대화는 이어집니다', '已換成 {m} · 這一輪做完就用新的': '{m}(으)로 바꿈 · 이번 차례가 끝나면 새 버전을 씁니다', '已換好:{m}': '바꿨습니다: {m}', '它正在做事,等這一輪做完再換': '작업 중입니다. 이번 차례가 끝난 뒤 바꾸세요', '模型名稱不對': '모델 이름이 올바르지 않습니다', '送出的內容不對,請重新整理再試': '보낸 내용이 올바르지 않습니다. 새로 고친 뒤 다시 시도하세요', '只有這台內建的頁面能換模型': '모델은 이 컴퓨터의 내장 페이지에서만 바꿀 수 있습니다',
      '這一位沒有模式,換不了': '이 AI는 모드가 없어 바꿀 수 없습니다', '找不到這一位': '이 AI를 찾을 수 없습니다', '這一位已封存': '이 AI는 보관되었습니다', '這個版本不在清單裡,重開這個窗讀新清單再選': '이 버전은 목록에 없습니다. 이 창을 다시 열어 새 목록에서 고르세요',
      '模型換了,但重新啟動沒成功;請按「開啟本席」': '모델은 바꿨지만 다시 시작하지 못했습니다. 「이 자리 열기」를 누르세요', '模型換了,但沒確認它停了;請到它那格看一下': '모델은 바꿨지만 멈췄는지 확인하지 못했습니다. 해당 칸을 확인하세요', '模型換了,正在重新啟動': '모델을 바꿨습니다. 다시 시작하는 중입니다',
      '換 AI 模型': 'AI 모델 바꾸기', '把 {n} 從 {a} 換成 {b}?': '{n}을(를) {a}에서 {b}(으)로 바꿀까요?', '換了會重新啟動這一位。Grok 換模型會開一段新對話(Grok 不接受沿用原本的對話),原本的對話留在紀錄裡': '이 AI를 다시 시작합니다. Grok은 모델을 바꾸면 새 대화가 시작됩니다(Grok은 원래 대화를 이어 가지 못합니다). 원래 대화는 기록에 남습니다',
      '換了會重新啟動這一位,對話會接回來': '이 AI를 다시 시작합니다. 대화는 그대로 이어집니다', '席位 {c}': '자리 {c}', '取消': '취소', '確定': '확인',
      '沒換成:找不到這一位的完整席號,請重新整理': '바꾸지 않았습니다: 이 AI의 전체 자리 번호를 찾지 못했습니다. 새로 고치세요', '沒換成:讀不到預設是哪個版本,請直接選一個版本': '바꾸지 않았습니다: 기본값이 어느 버전인지 읽지 못했습니다. 버전을 직접 고르세요',
      '換成 {m}:送出中…': '{m}(으)로 바꾸기: 보내는 중…', '把 {n}({c})從 {a} 換成 {b}': '{n}({c})을(를) {a}에서 {b}(으)로 바꾸기', '之後': '그다음', '重新啟動這一位,Grok 開一段新對話,原本的對話留在紀錄裡': '이 AI를 다시 시작합니다. Grok은 새 대화를 시작하고 원래 대화는 기록에 남습니다',
      '重新啟動這一位,對話會接回來': '이 AI를 다시 시작합니다. 대화는 이어집니다', '這一席的資料還沒讀到,沒有送出;請再選一次': '이 자리의 정보를 아직 읽지 못해 보내지 않았습니다. 다시 고르세요', '上一次換模型還在送,這次沒有送出;等它寫好再選': '이전 모델 변경을 보내는 중이라 이번 것은 보내지 않았습니다. 끝난 뒤 다시 고르세요', '換成 {m}:確認中…': '{m}(으)로 바꾸기: 확인 중…', '{b} 換模型要重新啟動這一位;請在席位設定換': '{b} 모델을 바꾸려면 이 AI를 다시 시작해야 합니다. 자리 설정에서 바꾸세요', '這一席沒辦法當場換成 {m}(要重新啟動);請在席位設定換': '이 자리는 {m}(으)로 바로 바꿀 수 없습니다(다시 시작 필요). 자리 설정에서 바꾸세요', '沒換成:{w}': '바꾸지 않았습니다: {w}', '這次沒換:你後來又選了別的版本,照後來那次換': '이번에는 바꾸지 않았습니다. 바로 뒤에 다른 버전을 골라서 그쪽으로 바꿉니다', '沒有通過本人驗證': '본인 확인을 통과하지 못했습니다', '沒有回應': '응답이 없습니다' },
  };
  const lg = () => { const l = String((document.documentElement && document.documentElement.lang) || 'zh-TW'); return TR[l] ? l : TR[l.split('-')[0]] ? l.split('-')[0] : ''; };
  const tr = (s, v) => { const T = TR[lg()], o = (T && T[s]) || s; return v ? o.replace(/\{(\w+)\}/g, (m, k) => (k in v ? String(v[k]) : m)) : o; };
  const $o = () => document.getElementById('over');
  /* global S, panel, modelName */
  const openOf = (u) => { try { return S.open.find((o) => o.c && o.c.u === u) || null; } catch (e) { return null; } };
  // 左欄 / 開著的席那格的名字(o.model)照開頁那條(shell modelName,含「· 最新」);nameOf 去掉「最新」只給句子用(aeb5c C8 對照組:釘 haiku 的席被拒後回 Haiku,少了「· 最新」)
  const colName = (b, m) => { try { return String(modelName(b, m)); } catch (e) { return m || '—'; } };
  const nameOf = (b, m) => { try { return ((x, L) => (x.endsWith(L) ? x.slice(0, -L.length) : x))(String(modelName(b, m)), window.r40data && r40data.tr ? r40data.tr(' · 最新') : ' · 最新'); } catch (e) { return m || '—'; } }; // 「最新」只在選單上寫(R22:鍵在 r40data 的表)
  const full = (c) => (window.R40_FULL && window.R40_FULL[c]) || '';
  // 換不成(沒有換):照 ws.js MSW_NOT;換了但沒接回來:照 ws.js mswFail 的 keep:false 那幾種
  const NOT = { seat_busy: '它正在做事,等這一輪做完再換', seat_model_shape: '模型名稱不對', seat_model_fields: '送出的內容不對,請重新整理再試', seat_model_built_in_page_only: '這一頁現在不能換模型;AIB 剛更新過的話,請重新配對', model_not_live: '這次沒有換成,還用原本的;請再試一次', no_mode: '這一位沒有模式,換不了', seat_not_found: '找不到這一位', seat_archived: '這一位已封存', model_unknown: '這個版本不在清單裡,重開這個窗讀新清單再選' }; // R22:值是 tr 的鍵
  const HALF = { restart_refused: '模型換了,但重新啟動沒成功;請按「開啟本席」', stop_unconfirmed: '模型換了,但沒確認它停了;請到它那格看一下', seat_running: '模型換了,正在重新啟動' }; // R22:值是 tr 的鍵
  const codeOf = (e) => { const c0 = String((e && (e.code || (e.body && e.body.code))) || ''), r = String((e && (e.reason || (e.body && e.body.reason))) || ''); return !c0 || ((c0 === 'forbidden' || c0 === 'not_implemented') && r) ? r : c0; };
  let ask0 = null, busy = '', note = null, shut = 0; // note = {code, text, bad, until};shut = 到 until 時收掉那一句的單發計時(不輪詢)
  const OK_MS = 6000; // 換好那一句留 6 秒就收(9ad07 r45 P3:10 秒後還寫著不對)
  // 換好以後照 aibd 回的那條路寫(model_live.rs / seat_model.rs):restart ⇒ 重新啟動過;live + at next_turn ⇒ 這一輪做完才用;live ⇒ 當場換;其他 ⇒ 只寫換好
  //   重新啟動以後只有 claude 接得回原本的對話(revive.rs rejoin_with;codex 只送 thread/start,沒實測過 ⇒ 當成不記得):別家照實寫
  const keeps = (b) => b === 'claude';
  const doneText = (r, m) => (r && r.restart === true ? tr('已換好:{m} · 重新啟動過,對話接回來了', { m }) : r && r.live === true && r.at === 'next_turn' ? tr('已換成 {m} · 這一輪做完就用新的', { m }) : r && r.live === true ? tr('已換好:{m} · 當場換,沒有重新啟動', { m }) : tr('已換好:{m}', { m }));
  const doneOf = (r, m, b) => (r && r.restart === true && !keeps(b) ? tr('已換好:{m} · 重新啟動過,這是新的一段對話', { m }) : doneText(r, m));
  const arm = () => { if (shut && typeof clearTimeout === 'function') clearTimeout(shut); shut = note ? setTimeout(() => { shut = 0; inject(); }, Math.max(0, note.until - Date.now()) + 50) : 0; };
  // 按完驗證，驗證窗把設定窗換掉了 ⇒ 結果沒人看得到(aeb5c r44 實走 L,9ad07 C):
  //   做完(換好或沒換成)把那一位的設定窗開回來，結果寫在原本那格下面;別的窗正開著就不搶，只在那一位的對話裡留一行(r40-cmd 的淡字)
  /* global CW */
  const reopen = (code) => { try { const b = document.getElementById('over'), sp = b && b.querySelector('.box.sp'); if (typeof panel === 'function' && (sp ? S.sp === code : !(b && b.children.length))) { S.sp = code; panel(); } } catch (e) { /* 外框不在 */ } inject(); };
  const tell = (sid, text, bad) => { try { const w = typeof CW === 'object' && CW && CW.f ? CW.f.contentWindow : null; if (sid && w && w.__r40Cmd && typeof w.__r40Cmd._say === 'function') w.__r40Cmd._say(sid, text, bad ? 'warn' : ''); } catch (e) { /* 對話框不在 */ } };
  // r45 當場換(b58db 12-17,9ad07 派;afb95 同意當場換不叫指紋，條件之一:換成比較貴的要寫出新、舊名字)
  //   aibd 能當場換(r40data.liveModel)⇒ 不再一律問「換了會重新啟動」:確定比較便宜 / 一樣 ⇒ 直接換;比較貴或不知道貴不貴 ⇒ 問，寫「從 舊 換成 新 · 比較貴」
  //   回應 {live, restart, at, from, to}:照 doneText 寫 aibd 走的那條路,6 秒後收掉(要本人驗證時 r40owner 照舊叫)
  // 9ad07 r45 P3:aibd 只對「claude、正在跑」的席當場換(model_live::plan),別家一律重新啟動 ⇒ 確認窗只有 claude 才寫「當場換」
  const live = (b) => { const R = window.r40data; return b === 'claude' && !!(R && typeof R.liveModel === 'function' && R.liveModel()); };
  const pricier = (b, x, y) => { const R = window.r40data, a = R && R.modelRank ? R.modelRank(b, x) : null, c = R && R.modelRank ? R.modelRank(b, y) : null; return a == null || c == null ? null : c > a; };

  // C7 第五顆(aeb5c 走 C6;9ad07):席換了模型,外框這一份當場跟著改 —— 左欄(o.mid / o.model)、設定窗那格(o.c:第一次開設定窗才做出來,之後一直沿用)、
  //   人格卡的席(r40data.D.people[].s[].m),有改才重畫;設定窗正開著這一席就重畫設定窗(沒開不替人打開)。chat !== false ⇒ 聊天框那一席也改(__seatModelPut)
  //   叫它的三條路:聊天框 /model(cmdSet)、席位設定(go)、聊天框每次讀 seats(ws.js loadCore → r40model.sync;別的分頁 / 別席換的在這裡跟上)
  //   限制:外框自己沒有「模型換了」的事件,只靠這三條;聊天框沒在讀 seats 的時候(背景分頁)別處換的要等它下一次讀。回 true = 有改
  // afb95 M1(C8 審;aeb5c 實走重現):aibd 對「預設」的席回 model null(聊天框交過來是 '')⇒ 空的當「預設」:mid = ''、名字照預設名,不跳過
  //   (原本 '' 直接 return:預設席 /model sonnet 被拒(409)後 aibd 回到 null,左欄和設定那格停在 Sonnet 到重新整理)
  function seatModel(sid, m, chat) {
    if (!sid || typeof m !== 'string') return false;
    const c5 = String(sid).replace(/^seat_/, '').slice(0, 5); let ch = false;
    // AI 頁那一位選的正是這一席、選的又是原本的模型 ⇒ 跟著改;不改的話下次「一起開啟」會把別處換好的模型當成「你要換回去」送出去
    try { for (const p of S.A || []) if (p && p.seat && (full(p.seat) ? full(p.seat) === sid : p.seat === c5)) { const x = (p.s || []).find((y) => y && y.id === p.seat); if (x && x.m !== m && String(p.model || '') === String(x.m || '')) p.model = m; } } catch (e) { /* 外框還沒好 */ }
    try {
      for (const o of S.open) {
        const f = full(o.code); if (f ? f !== sid : o.code !== c5) continue; // afb95 N2:知道完整席號就比完整的,不只比前 5 碼
        if (o.mid !== m) { o.mid = m; o.model = colName(o.brand, m); ch = true; }
        if (o.c && o.c.model !== m) { o.c.model = m; ch = true; }
        if (o.c && Array.isArray(o.c.s)) for (const x of o.c.s) if (x && x.id === o.code && x.m !== m) { x.m = m; ch = true; }
      }
    } catch (e) { /* 外框還沒好 */ }
    try { for (const p of (window.r40data && r40data.D && r40data.D.people) || []) for (const x of (p && p.s) || []) if (x && (full(x.id) ? full(x.id) === sid : x.id === c5) && x.m !== m) { x.m = m; ch = true; } } catch (e) { /* 沒有人格資料 */ }
    if (chat !== false) { try { const w = typeof CW === 'object' && CW && CW.f ? CW.f.contentWindow : null; if (w && typeof w.__seatModelPut === 'function') w.__seatModelPut(sid, m); } catch (e) { /* 對話框不在 */ } }
    if (ch) {
      try { if (typeof draw === 'function') draw(); } catch (e) { /* 外框不在 */ }
      try { const b = $o(); if (b && b.querySelector('.box.sp') && S.sp === c5 && typeof panel === 'function') panel(); } catch (e) { /* 設定窗關了 */ }
      inject();
    }
    return ch;
  }
  // 聊天框每次讀 seats 交過來 [{seat_id, model}]:跟外框不一樣的照 aibd 改(不再回頭改聊天框)
  const sync = (L) => { let ch = false; for (const x of Array.isArray(L) ? L : []) if (x && x.seat_id && typeof x.model === 'string' && seatModel(String(x.seat_id), x.model, false)) ch = true; return ch; };
  const chatReload = () => { try { const w = typeof CW === 'object' && CW && CW.f ? CW.f.contentWindow : null; if (w && typeof w.__wsReload === 'function') w.__wsReload(); } catch (e) { /* 對話框不在 */ } };
  /** 開著的席選了一個模型:跟現在的不同才要問(同一個 = 照 shell 原本的路，什麼都不送) */
  function differs(u, v) {
    const o = openOf(u), i = String(v).indexOf(':'); if (i < 0) return false;
    // aeb5c VERIFY-r45-pv7-model L(b)(Andy r44 連選兩次沒反應):找不到這一席 ⇒ 不回 false(回 false = shell 只在頁面上改字、不送 act、也不說),交給 ask 明講沒送出
    if (!o || !o.c) return true;
    const b = String(v).slice(0, i), m = String(v).slice(i + 1);
    // 同一版的另一個寫法(別名 opus = 說過的 claude-opus-5-5)不算換
    const R = window.r40data, cur = String(o.c.model || ''), mm = m || (R && R.dfltId ? R.dfltId(b) : ''); // 選「預設」= 它實際用的那一版
    const d = b === o.c.brand && m !== cur && !(R && R.sameVer && R.sameVer(b, mm, cur));
    // C7 第五顆(aeb5c 走 C6 第 3 點):不一樣才交給 ask;一樣時 shell 照 r40b 只在頁面上改字、不送也不說 ⇒ 這裡寫一句,選了不會「沒反應也沒字」
    if (!d && b === o.c.brand) { note = { code: o.code, text: tr('已經是 {m},沒有送出', { m: nameOf(b, m || cur) }), bad: false, until: OK_MS + Date.now() }; arm(); } // until 寫法跟別處不同:39ac5 / modelres 的刀錨在那兩句,要唯一
    return d;
  }
  // aibd 當場換的條件(model_live::plan):claude、正在跑、要的版本在這一席這一段自己說過的清單裡(seat_skills 的 models,同一份 models_of_seat)
  //   ⇒ 確認窗先問 seat_skills,清單裡有才寫「當場換」;讀不到 / 沒說過 / 不在清單 ⇒ 照重新啟動寫(aibd 也會走重新啟動)
  const LIVE_WAIT_MS = 1500;
  // afb95 M1(REVIEW-r45-p123 附錄 1、2):只為了挑一句字的唯讀查詢,走頁面一般的 POST /api/v1/act,不經 r40owner
  //   ⇒ 不會叫指紋窗、不送重新配對;不是 200(202、403、pair_carried…)一律當沒有清單
  const tabH = (h) => (typeof AIB_PAGE === 'object' && AIB_PAGE ? AIB_PAGE.tabH(h) : h); // X-AIB-Tab:共用 aib-page.js(9ad07 12-15)
  async function plainAct(body) {
    const f = window.fetch; if (typeof f !== 'function') return null;
    let t = ''; try { t = sessionStorage.getItem('aib.page_credential') || ''; } catch (e) { /* 讀不到:照樣送,aibd 會拒 */ }
    const r = await f.call(window, '/api/v1/act', { method: 'POST', headers: tabH({ Authorization: 'Bearer ' + t, 'Content-Type': 'application/json' }), body: JSON.stringify(body), cache: 'no-store', credentials: 'omit' });
    return r && r.status === 200 ? r.json().catch(() => null) : null;
  }
  async function liveSeat(code, m) {
    const sid = full(code); if (!sid || !m) return false;
    // 9ad07:aibd 慢的時候不能讓人選了模型卻什麼都沒出現 ⇒ 最多等 LIVE_WAIT_MS,到了就照重新啟動寫(單發計時,不輪詢)
    const late = new Promise((ok) => setTimeout(() => ok(null), LIVE_WAIT_MS));
    try { const r = await Promise.race([plainAct({ type: 'seat_skills', seat_id: sid }), late]); const L = r && Array.isArray(r.models) ? r.models : []; return L.some((x) => x && (x.value === m || x.resolvedModel === m)); } catch (e) { return false; }
  }
  async function ask(u, v) {
    const o = openOf(u), box = $o(), i = String(v).indexOf(':'); if (i < 0) return;
    // L(b):不送的路都寫一句(原本 return 什麼都沒有)
    const here = () => { try { return S.sp; } catch (e) { return ''; } };
    if (!o || !o.c) { note = { code: here(), text: tr('這一席的資料還沒讀到,沒有送出;請再選一次'), bad: true, until: Date.now() + 60000 }; return back(); }
    if (busy) { note = { code: o.code, text: tr('上一次換模型還在送,這次沒有送出;等它寫好再選'), bad: true, until: Date.now() + 60000 }; return back(); }
    if (!box) return; // 設定窗不在 = 選單也不在(這條路叫不到)
    const b = String(v).slice(0, i), m = String(v).slice(i + 1), was = String(o.c.model || '');
    const R1 = window.r40data, mm = m || (R1 && R1.dfltId ? R1.dfltId(b) : '');
    const a0 = ask0 = { u, b, m, was, code: o.code, n: o.n, live: false };
    if (live(b)) { note = { code: o.code, text: tr('換成 {m}:確認中…', { m: nameOf(b, m) }), bad: false, until: Date.now() + 60000 }; inject(); const ok = await liveSeat(o.code, mm); if (ask0 !== a0) return; a0.live = ok; note = null; inject(); } // 等的時候又選了別的:照後來那次;等的那一下也寫一句
    if (ask0.live) {
      const R0 = window.r40data, p = pricier(b, was, m || (R0 && R0.dfltId ? R0.dfltId(b) : ''));
      if (p === false) return go(); // 當場換、不比較貴:不問
      box.innerHTML = `<div class="ov"><div class="sys" role="dialog" aria-modal="true" aria-labelledby="r40mt"><h2 id="r40mt">${esc(tr('換 AI 模型'))}</h2>`
        + `<p data-r40mq>${esc(p ? tr('從 {a} 換成 {b} · 比較貴', { a: nameOf(b, was), b: nameOf(b, m) }) : tr('從 {a} 換成 {b}', { a: nameOf(b, was), b: nameOf(b, m) }))}${esc(tr('當場換，不用重新啟動'))}</p>`
        + `<small>${esc(tr('席位 {c}', { c: o.code }))}</small>`
        + `<div class="acts"><button class="s" type="button" data-r40m="no">${esc(tr('取消'))}</button><button class="s g" type="button" data-r40m="yes">${esc(tr('確定'))}</button></div></div></div>`;
      box.querySelector('[data-r40m="no"]').focus();
      return;
    }
    box.innerHTML = `<div class="ov"><div class="sys" role="dialog" aria-modal="true" aria-labelledby="r40mt"><h2 id="r40mt">${esc(tr('換 AI 模型'))}</h2>`
      + `<p data-r40mq>${esc(tr('把 {n} 從 {a} 換成 {b}?', { n: o.n, a: nameOf(b, was), b: nameOf(b, m) }))}${esc(b === 'grok' ? tr('換了會重新啟動這一位。Grok 換模型會開一段新對話(Grok 不接受沿用原本的對話),原本的對話留在紀錄裡') : keeps(b) ? tr('換了會重新啟動這一位,對話會接回來') : tr('換了會重新啟動這一位,它不會記得前面聊的;原本的對話留在紀錄裡'))}</p>`
      + `<small>${esc(tr('席位 {c}', { c: o.code }))}</small>`
      + `<div class="acts"><button class="s" type="button" data-r40m="no">${esc(tr('取消'))}</button><button class="s g" type="button" data-r40m="yes">${esc(tr('確定'))}</button></div></div></div>`;
    box.querySelector('[data-r40m="no"]').focus();
  }
  const back = () => { ask0 = null; try { if (typeof panel === 'function') panel(); } catch (e) { /* 設定窗關了 */ } inject(); };
  async function go() {
    const a = ask0, o = a && openOf(a.u), sid = o && full(o.code);
    if (!a || !o || !window.r40owner) return back();
    if (!sid) { note = { code: a.code, text: tr('沒換成:找不到這一位的完整席號,請重新整理'), bad: true, until: Date.now() + 60000 }; return back(); }
    busy = a.code; ask0 = null;
    const id = window.crypto && crypto.randomUUID ? crypto.randomUUID() : String(Date.now()) + Math.random().toString(16).slice(2);
    // 預設(不指定)不能拿來換:seat_model_set 一定要給一個版本;預設那一項帶它實際用的版本(r40data.dfltId),讀不到就不送
    const m = a.m || (window.r40data && r40data.dfltId ? r40data.dfltId(a.b) : '');
    const put = () => { o.c.model = m; o.mid = m; o.model = colName(a.b, m); seatModel(sid, m); };
    if (!m) { busy = ''; note = { code: a.code, text: tr('沒換成:讀不到預設是哪個版本,請直接選一個版本'), bad: true, until: Date.now() + 60000 }; return back(); }
    note = { code: a.code, text: tr('換成 {m}:送出中…', { m: nameOf(a.b, a.m) }), bad: false, until: Date.now() + 60000 }; back();
    try {
      const r = await window.r40owner.act('seat_model_set', { seat_id: sid, model: m, idem_key: id }, tr('把 {n}({c})從 {a} 換成 {b}', { n: a.n, c: a.code, a: nameOf(a.b, a.was), b: nameOf(a.b, a.m) }), [[tr('之後'), a.live ? tr('當場換，不用重新啟動') : a.b === 'grok' ? tr('重新啟動這一位,Grok 開一段新對話,原本的對話留在紀錄裡') : keeps(a.b) ? tr('重新啟動這一位,對話會接回來') : tr('重新啟動這一位,它不會記得前面聊的')]]);
      put(); note = { code: a.code, text: doneText(r, nameOf(a.b, a.m)), bad: false, until: Date.now() + OK_MS };
      if (window.r40data && typeof window.r40data.verRefresh === 'function') window.r40data.verRefresh().catch(() => {}); // M2:換過去之後 aibd 可能剛知道這個別名是哪一版;重讀 /version,左欄與下拉不用 ⌘R
      note.text = doneOf(r, nameOf(a.b, a.m), a.b); // 照品牌寫有沒有接回對話
    } catch (e) {
      const c = codeOf(e);
      // 18992:同一席 5 秒內連換兩次,第一次回 409 model_superseded(restart:false):不是失敗,不寫「沒換成」,等後來那次的結果(那次自己會寫)
      if (c === 'model_superseded') note = { code: a.code, text: tr('這次沒換:你後來又選了別的版本,照後來那次換'), bad: false, until: Date.now() + 60000 };
      else if (HALF[c]) { put(); note = { code: a.code, text: tr(HALF[c]), bad: c !== 'seat_running', until: Date.now() + 60000 }; }
      else note = { code: a.code, text: tr('沒換成:{w}', { w: (window.r40owner && window.r40owner.said(e)) || (NOT[c] && tr(NOT[c])) || (/^(finger|owner_check)_/.test(c) ? tr('沒有通過本人驗證') : '') || c || tr('沒有回應') }), bad: true, until: Date.now() + 60000 };
    }
    busy = '';
    tell(sid, note.text, note.bad); reopen(a.code); arm(); chatReload();
  }
  // 設定窗畫好後，在模型那欄下面寫一句(送出中 / 已換好 / 沒換成)
  function inject() {
    const box = $o(), sp = box && box.querySelector('.box.sp:not(.pm) .fds'); if (!sp) return;
    let c = ''; try { c = S.sp; } catch (e) { return; }
    const p = sp.parentNode.querySelector('[data-r40mnote]');
    const want = note && note.code === c && Date.now() < note.until ? note : null;
    if (!want) { if (p) p.remove(); return; }
    const h = `<p class="${want.bad ? 'bad' : 'dim'} sm" data-r40mnote role="status">${esc(want.text)}</p>`;
    // 記住自己寫過的那一段,不拿 outerHTML 比:瀏覽器讀回來是 data-r40mnote="",永遠不相等 ⇒ 觀察器不停重寫,整頁鎖死(Andy 12-17 20:54)
    if (p && p.__h === h) return;
    if (p) p.remove();
    sp.insertAdjacentHTML('afterend', h);
    const q = sp.parentNode.querySelector('[data-r40mnote]'); if (q) q.__h = h;
  }
  document.addEventListener('click', (e) => {
    const t = e.target.closest && e.target.closest('[data-r40m]'); if (!t) return;
    e.preventDefault(); e.stopImmediatePropagation();
    if (t.dataset.r40m === 'yes') go(); else back();
  }, true);
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && document.querySelector('#over [data-r40m="no"]')) { e.preventDefault(); e.stopImmediatePropagation(); back(); } }, true);
  let mo = null;
  const watch = () => { const box = $o(); if (mo) return; if (!box) return void setTimeout(watch, 300); mo = new MutationObserver(inject); mo.observe(box, { childList: true, subtree: true }); inject(); };
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', watch); else watch();
  // M4(aeb5c VERIFY-r45-pv7-model;Andy 15:18 打 /model fable 之後還是 opus):對話框的 /model 不再當一句話丟給 CLI(真 CLI 不吃打字的 /model),
  //   改走跟席位設定同一條 act seat_model_set。只做「當場換」:claude、aibd 能當場換、要的版本在這一席自己說過的清單裡(seat_skills,同 ask)。
  //   別家(codex / grok / copilot …)或這一席不能當場換 ⇒ 要重新啟動這一位(dgrs / 主機席還要本人驗證):對話框不替人做,回一句請到席位設定換(那裡有確認窗)
  //   回 {text, bad}:text 空 = 不用寫(後面又選了別的,照後來那次)
  async function cmdSet(sid, b, m) {
    const c5 = String(sid || '').replace(/^seat_/, '').slice(0, 5), nm = nameOf(b, m);
    if (!sid || !m || !window.r40owner) return { text: tr('沒換成:{w}', { w: tr('沒有回應') }), bad: true };
    if (!live(b)) return { text: tr('{b} 換模型要重新啟動這一位;請在席位設定換', { b }), bad: true };
    const L = await (async () => { try { const r = await plainAct({ type: 'seat_skills', seat_id: sid }); return r && Array.isArray(r.models) ? r.models : null; } catch (e) { return null; } })();
    if (!L || !L.some((x) => x && (x.value === m || x.resolvedModel === m))) return { text: tr('這一席沒辦法當場換成 {m}(要重新啟動);請在席位設定換', { m: nm }), bad: true };
    const id = window.crypto && crypto.randomUUID ? crypto.randomUUID() : String(Date.now()) + Math.random().toString(16).slice(2);
    try {
      const r = await window.r40owner.act('seat_model_set', { seat_id: sid, model: m, idem_key: id }, tr('把 {n}({c})從 {a} 換成 {b}', { n: c5, c: c5, a: '—', b: nm }), [[tr('之後'), tr('當場換，不用重新啟動')]]);
      if (window.r40data && typeof window.r40data.verRefresh === 'function') window.r40data.verRefresh().catch(() => {}); // M2:對話框 /model 換好也重讀
      seatModel(sid, m); chatReload(); // C7 第五顆:左欄、設定那格、挑選窗、/model「現在用的」當場跟著變,不用 ⌘R
      return { text: doneText(r, nm), bad: false };
    } catch (e) {
      const c = codeOf(e);
      if (HALF[c] && c !== 'model_superseded') seatModel(sid, m); // 跟席位設定 go() 一樣:這一輪做完才換 / 換了但沒重新啟動成功,都算換了
      chatReload(); // 沒換成(或被放回)也請聊天框重讀 seats:兩邊照 aibd 記的對齊
      if (c === 'model_superseded') return { text: '', bad: false };
      if (c === 'model_not_live') return { text: tr('這一席沒辦法當場換成 {m}(要重新啟動);請在席位設定換', { m: nm }), bad: true };
      if (HALF[c]) return { text: tr(HALF[c]), bad: c !== 'seat_running' };
      return { text: tr('沒換成:{w}', { w: (window.r40owner && window.r40owner.said(e)) || (NOT[c] && tr(NOT[c])) || (/^(finger|owner_check)_/.test(c) ? tr('沒有通過本人驗證') : '') || c || tr('沒有回應') }), bad: true };
    }
  }
  // 預覽 8 斜線指令放行(9ad07;18992 FACTS-claude-commands-act-18992-1218:清單裡的送進管道都被當指令接,清單外的被當一般文字交給模型):
  //   這一席自己報的指令清單(seat_skills 的 skills[].name / aliases)。afb95 S1:清單只決定送不送、怎麼說,不給任何權限;
  //   S3 名字完整相等、小寫比,不准前綴;名字或別名帶空白 / 隱形字元 / 超過 64 字 ⇒ 那一整列丟掉(不截)。60 秒內不重讀;還沒說過的 8 秒後可再問;不輪詢
  const CMDS = new Map();
  const okName = (n) => typeof n === 'string' && n.length > 0 && n.length <= 64 && /^[\p{L}\p{N}][\p{L}\p{N}:._-]*$/u.test(n);
  function cmdLoad(sid) {
    if (!sid) return; const o = CMDS.get(sid) || { names: null, at: 0, busy: false }; CMDS.set(sid, o);
    if (o.busy || (o.at && Date.now() - o.at < (o.names ? 60000 : 8000))) return;
    o.busy = true;
    Promise.resolve().then(() => plainAct({ type: 'seat_skills', seat_id: sid })).then((r) => {
      const L = r && Array.isArray(r.skills) ? r.skills : null; if (!L) return;
      const N = new Set();
      for (const x of L) { const ns = [x && x.name].concat(x && Array.isArray(x.aliases) ? x.aliases : []); if (ns.every(okName)) ns.forEach((n) => N.add(n.toLowerCase())); }
      o.names = N;
    }, () => { /* 讀不到:照「清單還沒到」 */ }).then(() => { o.busy = false; o.at = Date.now(); });
  }
  // true = 清單裡有;false = 清單到了、沒有;null = 清單還沒到(照送,那一行照實寫「已交給」)
  function cmdKnown(sid, name) { const o = CMDS.get(sid); if (!o || !o.names) { cmdLoad(sid); return null; } return o.names.has(String(name).toLowerCase()); }
  // r46 每帳號模型清單(18992 DESIGN-model-rows-per-account r2;afb95 M3 / M4,9ad07):席位設定的模型挑選窗照「這一席跑的帳號」列
  //   page act models_of {seat_id}(開著的席)/ {brand}(新席、預設);aibd 沒有這個 act(capabilities.acts 沒列)⇒ 照今天的 MODELS(不分帳號)。
  //   不能用(unavailable)的列:灰、點不到、寫原因(aibd 不擋,這是頁面的選擇 M4);這一席沒記到帳號(account null)⇒ 照 MODELS 列、一列都不灰、上面寫一句實話。
  //   開挑選窗時讀(同一個鍵 8 秒內不重讀),讀到有變才重畫挑選窗;不輪詢、不掛事件(18992 r2 第 3 點)
  const MO = new Map();
  const MO_WHY = { not_available: '這個帳號不能用這個模型', unknown_model_id: '這個名字對不到模型' }; // R22:值是 tr 的鍵
  const moHas = () => { try { const A = window.r40data && window.r40data._ver && window.r40data._ver.capabilities && window.r40data._ver.capabilities.acts; return Array.isArray(A) && A.includes('models_of'); } catch (e) { return false; } };
  // 挑選窗給短碼;對話框 /model(r40-cmd)給完整席號
  const moKey = (b, seat) => { const sid = seat && seat !== 'new' ? (/^seat_[0-9a-f]{16}$/.test(seat) ? seat : full(seat)) : ''; return sid ? 'seat:' + sid : 'brand:' + b; };
  const okId = (x) => typeof x === 'string' && x.length > 0 && x.length <= 128 && !/[\s\u0000-\u001f]/.test(x);
  function moRedraw() { try { if (typeof PK !== 'undefined' && PK && PK.f === 'model' && typeof drawPick === 'function') drawPick(); } catch (e) { /* 挑選窗不在 */ } }
  function moLoad(b, seat) {
    if (!b || !moHas()) return null;
    const k = moKey(b, seat), o = MO.get(k) || { r: null, at: 0, busy: false, p: Promise.resolve() }; MO.set(k, o);
    if (!o.busy && (!o.at || Date.now() - o.at >= 8000)) {
      o.busy = true;
      const body = k.startsWith('seat:') ? { type: 'models_of', seat_id: k.slice(5) } : { type: 'models_of', brand: b };
      o.p = Promise.resolve().then(() => plainAct(body)).then((r) => {
        if (!r || typeof r !== 'object' || !Array.isArray(r.models) || r.brand !== b) return;
        const ch = JSON.stringify(r) !== JSON.stringify(o.r); o.r = r; if (ch) moRedraw();
      }, () => { /* 讀不到:照 MODELS */ }).then(() => { o.busy = false; o.at = Date.now(); });
    }
    return o.r;
  }
  const moName = (m) => (typeof m.version_label === 'string' && m.version_label && okId(m.model_id) ? m.version_label + '(' + m.model_id + ')' : okId(m.model_id) ? m.model_id : m.id);
  // 挑選窗的模型列:[[值, 名字, 小字, 灰]];L = 今天的 MODELS[b]([[值, 名字]])。沒有 act / 還沒讀到 / 沒記到帳號 ⇒ L 照列、不灰
  function mRows(b, seat, L) {
    const base = (Array.isArray(L) ? L : []).map(([k, n]) => [k, n, '', false]), r = moLoad(b, seat);
    if (!r || !r.account) return base;
    const d = base.filter((x) => x[0] === '').map(([k, n]) => {
      // 第一列是「預設」,要寫出來:只寫型號的話,清單裡會有兩個一樣的名字
      const v = r.default_resolves; if (v && typeof v === 'object' && (okId(v.model_id) || okId(v.model))) return [k, tr('預設 · {v}', { v: moName({ id: v.model || v.model_id, model_id: v.model_id, version_label: v.version_label }) }), '', false];
      return [k, n, r.default_why === 'no_default_listed' ? tr('這個帳號沒有列預設的模型') : '', false];
    });
    const seen = new Set(), rows = [];
    for (const m of r.models) { if (!m || !okId(m.id) || m.id === 'default' || seen.has(m.id)) continue; seen.add(m.id); rows.push([m.id, moName(m), m.unavailable === true ? tr(MO_WHY[m.why] || MO_WHY.not_available) : '', m.unavailable === true]); }
    // 有帳號、但帳號一個模型都沒列(沒讀到過、這一家不給清單):照頁面自己的清單,不能讓選單是空的;上面那一句說開了才知道(mNote)
    return d.concat(rows.length ? rows : base.filter((x) => x[0] !== ''));
  }
  // 對話框 /model 選單(r40-cmd):這一次讀完(或本來就沒在讀)時 resolve,選單開著就照新的重畫;不輪詢
  function mReady(b, seat) { if (!moHas()) return Promise.resolve(); moLoad(b, seat); const o = MO.get(moKey(b, seat)); return o ? o.p.then(() => {}, () => {}) : Promise.resolve(); }
  // 挑選窗上面那一句:這一席沒記到帳號 ⇒ 實話;其他 ⇒ ''
  function mNote(b, seat) { const r = moLoad(b, seat); if (r && r.account && !r.models.some((m) => m && okId(m.id) && m.id !== 'default')) return tr('這個帳號沒有列出模型;有沒有這些,開了才知道'); return r && !r.account && r.why === 'no_account_recorded' ? tr('這一席還沒記到是哪個帳號;哪些不能用還不知道') : ''; }
  // 「一次設定好,一起開啟」裡,開過的席位選了別的模型(原本按了沒有送出,也沒有說):
  //   swap(a) = 要換 ⇒ {was, m};沒改 / 開新席位 / 已封存 / 換了別家 ⇒ null。同一版的另一個寫法不算換(同 differs)
  function swap(a) {
    if (!a || !a.seat || a.seat === 'new') return null;
    const x = (a.s || []).find((y) => y && y.id === a.seat); if (!x || x.old || (x.ai && x.ai !== a.brand)) return null;
    const R = window.r40data, was = String(x.m || ''), m = String(a.model || ''), df = (v) => v || (R && R.dfltId ? R.dfltId(a.brand) : ''), mm = df(m), ww = df(was);
    return m === was || (mm && mm === ww) || (R && R.sameVer && R.sameVer(a.brand, mm, ww)) ? null : { was, m, on: !!x.on, mode: x.mode || '' };
  }
  // 按下去之前就寫會怎樣(shell.js hint):照品牌、照它現在在跑還是停著;完全權限重新啟動要本人驗證
  function hint(a) {
    const w = swap(a); if (!w) return '';
    const t = keeps(a.brand) ? (w.on ? tr('會換成新的模型,對話接著。可能要重新啟動一次') : tr('會接回同一段對話,改用新的模型')) : w.on ? tr('會重新啟動一次,它不會記得前面聊的') : tr('會用新的模型開,它不會記得前面聊的');
    return t + (asks(a) ? tr('。重新啟動要按 1 次指紋') : '') + tr('。');
  }
  // 換模型會不會叫指紋:完全權限、管主機的席重新啟動都要本人(aibd page_owner)
  function asks(a) { const w = swap(a); return !!w && (w.mode === 'dgrs' || w.mode === 'host'); }
  const halfWhy = (e) => { const T = window.r40stop && window.r40stop._t, w = T && T.refusedSay ? T.refusedSay(e && e.body && e.body.message) : ''; return w ? '(' + (window.r40i18n && typeof window.r40i18n.t === 'function' ? window.r40i18n.t(w) : w) + ')' : ''; };
  // 送出同一條 act seat_model_set(要指紋的走 r40owner);回 aibd 的回應,換不成就丟出來(e.say = 給人看的一句)。模型寫進去了但沒重新啟動成功的(HALF):頁面照樣改成新的,再丟
  async function put1(sid, b, w, n) {
    const R = window.r40data, m = w.m || (R && R.dfltId ? R.dfltId(b) : ''), nm = nameOf(b, m), bad = (code, say) => Object.assign(new Error(code), { code, say });
    if (!sid) throw bad('seat_not_found', tr('沒換成:找不到這一位的完整席號,請重新整理'));
    if (!m) throw bad('no_default', tr('沒換成:讀不到預設是哪個版本,請直接選一個版本'));
    if (!window.r40owner) throw bad('no_owner', tr('沒換成:{w}', { w: tr('沒有回應') }));
    const id = window.crypto && crypto.randomUUID ? crypto.randomUUID() : String(Date.now()) + Math.random().toString(16).slice(2), c5 = String(sid).replace(/^seat_/, '').slice(0, 5);
    try {
      const r = await window.r40owner.act('seat_model_set', { seat_id: sid, model: m, idem_key: id }, tr('把 {n}({c})從 {a} 換成 {b}', { n, c: c5, a: nameOf(b, w.was), b: nm }), [[tr('之後'), keeps(b) ? tr('重新啟動這一位,對話會接回來') : tr('重新啟動這一位,它不會記得前面聊的')]]);
      seatModel(sid, m); chatReload(); if (R && typeof R.verRefresh === 'function') R.verRefresh().catch(() => {});
      return Object.assign({ say: doneOf(r, nm, b) }, r && typeof r === 'object' ? r : {});
    } catch (e) {
      const c = codeOf(e); if (HALF[c]) seatModel(sid, m); chatReload();
      if (c === 'model_superseded') return { say: tr('這次沒換:你後來又選了別的版本,照後來那次換') };
      throw Object.assign(e, { code: (e && e.code) || c, busy: c === 'seat_busy', say: HALF[c] ? tr(HALF[c]) + (c === 'restart_refused' ? halfWhy(e) : '') : !c && !(e && e.status) ? tr('不確定有沒有換成。先看左邊那一位現在用哪個模型') : tr('沒換成:{w}', { w: (window.r40owner && window.r40owner.said(e)) || (NOT[c] && tr(NOT[c])) || (/^(finger|owner_check)_/.test(c) ? tr('沒有通過本人驗證') : '') || c || tr('沒有回應') }) });
    }
  }
  window.r40model = { differs, ask, go, inject, cmdSet, cmdLoad, cmdKnown, seatModel, sync, mRows, mNote, moLoad, mReady, swap, hint, asks, put1, keeps, _st: () => ({ ask: ask0, busy, note, shut: !!shut }), _done: doneText, _TR: TR, tr };
})();
