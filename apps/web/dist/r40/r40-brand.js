// r40 席位設定窗「AI 品牌」(b58db 12-17;Andy「AI 模型上方，應該要有個 AI 品牌，這能切換成不同的 AI 品牌，切換後要生物辨識才可切換」,
//   換了對話怎麼接 Andy 選 1:同一席重開新對話、先讀交接摘要，舊對話留著)。shell.js choose() 交過來(r40-split S45b / S54b)。
// 流程:選了別家 ⇒ r40owner.act('seat_brand_set', {seat_id, brand}):aibd 回 202 + ticket ⇒ 本人驗證窗(改前 / 改後 / 之後),
//   按完帶 ticket 重送;取消 / 拒絕 / 逾時 / 叫不出驗證窗 一律「沒有改動」+ 原因，不退回別的確認方式。
// aibd 還沒有 seat_brand_set(capabilities.acts 沒列)⇒ 不送，寫「這版 AIB 還不能換品牌，沒有改動」(R40_TODO seat.brand_set,後端 18992 q_69a55fc2)
(function () {
  'use strict';
  const $o = () => document.getElementById('over');
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  // R22 四語：中文那句就是鍵;{x} 換成值;語言看 <html lang>
  const TR = {
    en: { '會送到哪裡': 'Where it goes', '它的資料夾現在不在,開不起來;請先把資料夾放回來': 'Its folder is not there now, so it cannot start; put the folder back first', '剛才讀不到它的紀錄,什麼都沒改;等一下再試一次': 'Its record could not be read just now, so nothing was changed; try again in a moment', '它的工作資料夾不是 AIB 建的,開發的席不能用;要開發請另開一席': 'Its work folder was not made by AIB, so a development AI can’t use it; open another one for development', '它不在自己的資料夾,Codex 的開發席只能用自己的資料夾;要開發請另開一席': 'It is not in its own folder, and a Codex development AI can only use its own; open another one for development', '這次讀不到它的工作資料夾在哪裡,不知道能不能用來開發;等一下再試一次': 'Its work folder could not be read this time, so it is not known whether it can be used for development; try again in a moment',
      '這版 AIB 還不能換品牌，沒有改動': 'This AIB version cannot switch brands yet. Nothing was changed', '把 {n}({c})從 {a} 換成 {b}': 'Switch {n} ({c}) from {a} to {b}', '改前': 'Before', '改後': 'After', '之後': 'Then',
      '同一席重開一段新對話，先讀交接摘要;原本的對話留著可看': 'The same seat starts a new conversation and reads a handoff summary first; the old conversation stays viewable',
      '換成 {b}:等你本人確認…': 'Switching to {b}: waiting for you to confirm…', '已換成 {b},重新開始中(先讀交接摘要)': 'Switched to {b}; starting again (reading the handoff summary first)',
      '沒有改動:{w}': 'Nothing was changed: {w}', '它正在做事，等這一輪做完再換': 'It is working; switch after this round', '這台還沒登入這一家': 'This computer is not signed in to that brand',
      '已經是這一家': 'It already uses that brand', '送出的內容不對': 'What was sent is not valid', '找不到這一位的完整席號，請重新整理': 'The full seat id was not found; please reload', '沒有回應': 'No response',
      '這台現在叫不出驗證窗': 'This computer cannot show the check window right now', '驗證窗按了拒絕': 'Deny was pressed in the check window', '確認單過期了': 'The confirmation expired', '確認單和這次的改動對不上': 'The confirmation does not match this change', '驗證窗放不下改前改後': 'The check window cannot fit before and after', '找不到這一位，請重新整理': 'This seat was not found; please reload', '它正在重開，等一下再換': 'It is restarting; try again in a moment', '這一席現在的模式，那一家不支援': 'That brand does not support the current mode of this seat', '驗證窗沒有確認': 'The check window was not confirmed', '那一家開不起來，已用原本的品牌接回原本的對話': 'That brand could not start; the seat went back to its original brand and conversation', '還在等驗證窗確認': 'Still waiting for the check window', '已換成 {b},重新開始中(交接摘要由 AIB 整理，不是 AI 自己寫的)': 'Switched to {b}; starting again (the handoff summary was put together by AIB, not written by the AI)', '這一位已封存': 'This seat is archived', '那一家還沒準備好': 'That brand is not ready yet', '新品牌開不起來，已回到原本的品牌和對話': 'The new brand could not start; back on the original brand and conversation', '新品牌開不起來，這一位停著(沒有兩個品牌同時跑);到它的停止卡處理': 'The new brand could not start; this seat is stopped (two brands never run at once). Handle it from its stop card', '沒有換品牌;這一位可能停著，看它的停止卡': 'The brand was not switched; this seat may be stopped. Check its stop card', '這一位剛好被別的動作改了，沒有換品牌;這一位停著，按重開接回': 'Something else changed this seat at the same moment; the brand was not switched. This seat is stopped; press Restart to bring it back', '交接摘要寫不出來，沒有換品牌;這一位停著，按重開接回': 'The handoff summary could not be written; the brand was not switched. This seat is stopped; press Restart to bring it back', '這一位的權限還在等重開，沒有改動;先重開這一位再換品牌': 'This seat still has permissions waiting for a restart. Nothing was changed; restart it first, then switch brands', '這一位有關掉的權限，新品牌擋不住，沒有改動': 'This seat has permissions turned off that the new brand cannot enforce. Nothing was changed', '已換成 {b},但交接摘要沒打進新對話;按「重送首句」補送': 'Switched to {b}, but the handoff summary did not reach the new conversation; press "Resend first line"', '重送首句': 'Resend first line', '已重送首句': 'First line resent', '首句沒送出:{w}': 'The first line was not sent: {w}', '新品牌在這個權限下讀不到交接單檔;不指定交接單再換一次(由 AIB 整理摘要)': 'The new brand cannot read the handoff file with these permissions; switch again without choosing a handoff (AIB writes the summary)', '讀不到，以驗證窗為準': 'Not available; the check window is what counts' },
    ja: { '會送到哪裡': '送り先', '它的資料夾現在不在,開不起來;請先把資料夾放回來': 'フォルダが今は見つからないため、起動できません。先にフォルダを元に戻してください', '剛才讀不到它的紀錄,什麼都沒改;等一下再試一次': '今この席の記録を読めなかったため、何も変更していません。少し待ってからもう一度試してください', '它的工作資料夾不是 AIB 建的,開發的席不能用;要開發請另開一席': '作業フォルダが AIB の作ったものではないため、開発の席では使えません。開発するには別の席を開いてください', '它不在自己的資料夾,Codex 的開發席只能用自己的資料夾;要開發請另開一席': '自分専用のフォルダにいません。Codex の開発の席は専用フォルダしか使えません。開発するには別の席を開いてください', '這次讀不到它的工作資料夾在哪裡,不知道能不能用來開發;等一下再試一次': '今回は作業フォルダの場所を読めず、開発に使えるか分かりません。少し待ってからもう一度試してください',
      '這版 AIB 還不能換品牌，沒有改動': 'この AIB ではまだブランドを切り替えられません。何も変更していません', '把 {n}({c})從 {a} 換成 {b}': '{n}({c})を {a} から {b} に切り替える', '改前': '変更前', '改後': '変更後', '之後': 'その後',
      '同一席重開一段新對話，先讀交接摘要;原本的對話留著可看': '同じ席で新しい会話を始め、まず引き継ぎ要約を読みます。元の会話は残り、見られます',
      '換成 {b}:等你本人確認…': '{b} に切り替え:本人確認を待っています…', '已換成 {b},重新開始中(先讀交接摘要)': '{b} に切り替えました。再開中(まず引き継ぎ要約を読みます)',
      '沒有改動:{w}': '何も変更していません:{w}', '它正在做事，等這一輪做完再換': '作業中です。この回が終わってから切り替えてください', '這台還沒登入這一家': 'このパソコンはそのブランドにログインしていません',
      '已經是這一家': 'すでにそのブランドです', '送出的內容不對': '送信内容が正しくありません', '找不到這一位的完整席號，請重新整理': '席の完全な番号が見つかりません。再読み込みしてください', '沒有回應': '応答がありません',
      '這台現在叫不出驗證窗': 'このパソコンでは今、確認ウィンドウを出せません', '驗證窗按了拒絕': '確認ウィンドウで拒否されました', '確認單過期了': '確認の期限が切れました', '確認單和這次的改動對不上': '確認内容がこの変更と一致しません', '驗證窗放不下改前改後': '確認ウィンドウに変更前後が収まりません', '找不到這一位，請重新整理': 'この席が見つかりません。再読み込みしてください', '它正在重開，等一下再換': '再起動中です。少し待ってから切り替えてください', '這一席現在的模式，那一家不支援': 'この席の今のモードはそのブランドでは使えません', '驗證窗沒有確認': '確認ウィンドウで確認されませんでした', '那一家開不起來，已用原本的品牌接回原本的對話': 'そのブランドを起動できませんでした。元のブランドで元の会話に戻しました', '還在等驗證窗確認': '確認ウィンドウの確認を待っています', '已換成 {b},重新開始中(交接摘要由 AIB 整理，不是 AI 自己寫的)': '{b} に切り替えました。再開中(引き継ぎ要約は AI ではなく AIB がまとめたものです)', '這一位已封存': 'この席はアーカイブ済みです', '那一家還沒準備好': 'そのブランドはまだ準備できていません', '新品牌開不起來，已回到原本的品牌和對話': '新しいブランドを起動できませんでした。元のブランドと会話に戻しました', '新品牌開不起來，這一位停著(沒有兩個品牌同時跑);到它的停止卡處理': '新しいブランドを起動できませんでした。この席は停止中です(2 つのブランドが同時に動くことはありません)。停止カードから対応してください', '沒有換品牌;這一位可能停著，看它的停止卡': 'ブランドは切り替えていません。この席は停止しているかもしれません。停止カードを確認してください', '這一位剛好被別的動作改了，沒有換品牌;這一位停著，按重開接回': '同時に別の操作でこの席が変更されたため、ブランドは切り替えていません。この席は停止中です。再起動で戻してください', '交接摘要寫不出來，沒有換品牌;這一位停著，按重開接回': '引き継ぎ要約を書けなかったため、ブランドは切り替えていません。この席は停止中です。再起動で戻してください', '這一位的權限還在等重開，沒有改動;先重開這一位再換品牌': 'この席の権限はまだ再起動待ちです。何も変更していません。先に再起動してからブランドを切り替えてください', '這一位有關掉的權限，新品牌擋不住，沒有改動': 'この席にはオフにした権限があり、新しいブランドでは守れません。何も変更していません', '已換成 {b},但交接摘要沒打進新對話;按「重送首句」補送': '{b} に切り替えましたが、引き継ぎ要約が新しい会話に入りませんでした。「最初の一文を再送」を押してください', '重送首句': '最初の一文を再送', '已重送首句': '最初の一文を再送しました', '首句沒送出:{w}': '最初の一文を送れませんでした:{w}', '新品牌在這個權限下讀不到交接單檔;不指定交接單再換一次(由 AIB 整理摘要)': '新しいブランドはこの権限では引き継ぎファイルを読めません。引き継ぎを指定せずにもう一度切り替えてください(AIB が要約します)', '讀不到，以驗證窗為準': '読み取れません。確認ウィンドウの内容が正です' },
    ko: { '會送到哪裡': '보내는 곳', '它的資料夾現在不在,開不起來;請先把資料夾放回來': '폴더가 지금 없어서 시작할 수 없습니다. 먼저 폴더를 되돌려 놓으세요', '剛才讀不到它的紀錄,什麼都沒改;等一下再試一次': '방금 이 자리의 기록을 읽지 못해 아무것도 바꾸지 않았습니다. 잠시 뒤 다시 시도하세요', '它的工作資料夾不是 AIB 建的,開發的席不能用;要開發請另開一席': '작업 폴더를 AIB가 만든 것이 아니어서 개발 자리에서는 쓸 수 없습니다. 개발하려면 다른 자리를 여세요', '它不在自己的資料夾,Codex 的開發席只能用自己的資料夾;要開發請另開一席': '자기 폴더에 있지 않습니다. Codex 개발 자리는 자기 폴더만 쓸 수 있습니다. 개발하려면 다른 자리를 여세요', '這次讀不到它的工作資料夾在哪裡,不知道能不能用來開發;等一下再試一次': '이번에는 작업 폴더가 어디인지 읽지 못해 개발에 쓸 수 있는지 알 수 없습니다. 잠시 뒤 다시 시도하세요',
      '這版 AIB 還不能換品牌，沒有改動': '이 AIB 버전은 아직 브랜드를 바꿀 수 없습니다. 아무것도 바뀌지 않았습니다', '把 {n}({c})從 {a} 換成 {b}': '{n}({c})을(를) {a}에서 {b}(으)로 바꾸기', '改前': '변경 전', '改後': '변경 후', '之後': '그다음',
      '同一席重開一段新對話，先讀交接摘要;原本的對話留著可看': '같은 자리에서 새 대화를 시작하고 먼저 인수인계 요약을 읽습니다. 원래 대화는 남아 있어 볼 수 있습니다',
      '換成 {b}:等你本人確認…': '{b}(으)로 바꾸기: 본인 확인을 기다리는 중…', '已換成 {b},重新開始中(先讀交接摘要)': '{b}(으)로 바꿨습니다. 다시 시작하는 중(먼저 인수인계 요약을 읽음)',
      '沒有改動:{w}': '아무것도 바뀌지 않았습니다: {w}', '它正在做事，等這一輪做完再換': '작업 중입니다. 이번 차례가 끝난 뒤 바꾸세요', '這台還沒登入這一家': '이 컴퓨터는 그 브랜드에 로그인하지 않았습니다',
      '已經是這一家': '이미 그 브랜드입니다', '送出的內容不對': '보낸 내용이 올바르지 않습니다', '找不到這一位的完整席號，請重新整理': '자리의 전체 번호를 찾지 못했습니다. 새로고침하세요', '沒有回應': '응답이 없습니다',
      '這台現在叫不出驗證窗': '이 컴퓨터에서는 지금 확인 창을 띄울 수 없습니다', '驗證窗按了拒絕': '확인 창에서 거부를 눌렀습니다', '確認單過期了': '확인 기한이 지났습니다', '確認單和這次的改動對不上': '확인 내용이 이번 변경과 맞지 않습니다', '驗證窗放不下改前改後': '확인 창에 변경 전후가 다 들어가지 않습니다', '找不到這一位，請重新整理': '이 자리를 찾지 못했습니다. 새로고침하세요', '它正在重開，等一下再換': '다시 시작하는 중입니다. 잠시 후 바꾸세요', '這一席現在的模式，那一家不支援': '그 브랜드는 이 자리의 현재 모드를 지원하지 않습니다', '驗證窗沒有確認': '확인 창에서 확인되지 않았습니다', '那一家開不起來，已用原本的品牌接回原本的對話': '그 브랜드를 시작하지 못해 원래 브랜드로 원래 대화에 다시 연결했습니다', '還在等驗證窗確認': '확인 창의 확인을 기다리는 중입니다', '已換成 {b},重新開始中(交接摘要由 AIB 整理，不是 AI 自己寫的)': '{b}(으)로 바꿨습니다. 다시 시작하는 중(인수인계 요약은 AI가 아니라 AIB가 정리했습니다)', '這一位已封存': '이 자리는 보관되었습니다', '那一家還沒準備好': '그 브랜드는 아직 준비되지 않았습니다', '新品牌開不起來，已回到原本的品牌和對話': '새 브랜드를 시작하지 못해 원래 브랜드와 대화로 돌아갔습니다', '新品牌開不起來，這一位停著(沒有兩個品牌同時跑);到它的停止卡處理': '새 브랜드를 시작하지 못했습니다. 이 자리는 멈춰 있습니다(두 브랜드가 동시에 돌지 않음). 멈춤 카드에서 처리하세요', '沒有換品牌;這一位可能停著，看它的停止卡': '브랜드를 바꾸지 않았습니다. 이 자리가 멈춰 있을 수 있으니 멈춤 카드를 확인하세요', '這一位剛好被別的動作改了，沒有換品牌;這一位停著，按重開接回': '같은 순간 다른 동작이 이 자리를 바꿔 브랜드를 바꾸지 않았습니다. 이 자리는 멈춰 있으니 다시 시작을 눌러 되돌리세요', '交接摘要寫不出來，沒有換品牌;這一位停著，按重開接回': '인수인계 요약을 쓰지 못해 브랜드를 바꾸지 않았습니다. 이 자리는 멈춰 있으니 다시 시작을 눌러 되돌리세요', '這一位的權限還在等重開，沒有改動;先重開這一位再換品牌': '이 자리의 권한이 아직 다시 시작을 기다리고 있습니다. 아무것도 바뀌지 않았습니다. 먼저 다시 시작한 뒤 브랜드를 바꾸세요', '這一位有關掉的權限，新品牌擋不住，沒有改動': '이 자리에는 새 브랜드가 막을 수 없는 꺼진 권한이 있습니다. 아무것도 바뀌지 않았습니다', '已換成 {b},但交接摘要沒打進新對話;按「重送首句」補送': '{b}(으)로 바꿨지만 인수인계 요약이 새 대화에 들어가지 않았습니다. "첫 문장 다시 보내기"를 누르세요', '重送首句': '첫 문장 다시 보내기', '已重送首句': '첫 문장을 다시 보냈습니다', '首句沒送出:{w}': '첫 문장을 보내지 못했습니다: {w}', '新品牌在這個權限下讀不到交接單檔;不指定交接單再換一次(由 AIB 整理摘要)': '새 브랜드는 이 권한으로 인수인계 파일을 읽을 수 없습니다. 인수인계를 지정하지 말고 다시 바꾸세요(AIB가 요약 정리)', '讀不到，以驗證窗為準': '읽을 수 없음. 확인 창 내용을 기준으로 하세요' },
  };
  const lg = () => { const l = String((document.documentElement && document.documentElement.lang) || 'zh-TW'); return TR[l] ? l : TR[l.split('-')[0]] ? l.split('-')[0] : ''; };
  const tr = (s, v) => { const T = TR[lg()], o = (T && T[s]) || s; return v ? o.replace(/\{(\w+)\}/g, (m, k) => (k in v ? String(v[k]) : m)) : o; };
  /* global S, panel, AIS, modelName */
  const openOf = (u) => { try { return S.open.find((o) => o.c && o.c.u === u) || null; } catch (e) { return null; } };
  const full = (c) => (window.R40_FULL && window.R40_FULL[c]) || '';
  const bName = (b) => { try { return (typeof AIS === 'object' && AIS && AIS[b]) || b; } catch (e) { return b; } };
  const mName = (b, m) => { try { return String(modelName(b, m || '')); } catch (e) { return m || '—'; } };
  // 18992 定案(12-17):capabilities.seat_brand_set:true;也認 acts 裡列了 seat_brand_set
  const can = () => { const v = window.r40data && window.r40data._ver, C = v && v.capabilities, A = C && C.acts; return !!C && (C.seat_brand_set === true || (Array.isArray(A) && A.includes('seat_brand_set'))); };
  const NOT = { seat_busy: '它正在做事，等這一輪做完再換', brand_not_logged_in: '這台還沒登入這一家', same_brand: '已經是這一家', bad_seat_brand: '送出的內容不對',
    owner_check_unavailable: '這台現在叫不出驗證窗', owner_declined: '驗證窗按了拒絕', owner_check_expired: '確認單過期了', ticket_mismatch: '確認單和這次的改動對不上', window_text_too_long: '驗證窗放不下改前改後',
    seat_not_found: '找不到這一位，請重新整理', seat_restarting: '它正在重開，等一下再換', mode_not_on_brand: '這一席現在的模式，那一家不支援', owner_check_not_approved: '驗證窗沒有確認',
    owner_check_pending: '還在等驗證窗確認', seat_archived: '這一位已封存', brand_not_ready: '那一家還沒準備好',
    handoff_unreadable_on_brand: '新品牌在這個權限下讀不到交接單檔;不指定交接單再換一次(由 AIB 整理摘要)' };
  // 18992 12-17:下面這幾個是先停了席才發生的(那一位真的停了)或要照 9ad07 的句子 ⇒ 整句照寫，不套「沒有改動:」
  const FULL = { bsf_back: '新品牌開不起來，已回到原本的品牌和對話', bsf_stopped: '新品牌開不起來，這一位停著(沒有兩個品牌同時跑);到它的停止卡處理',
    stop_unconfirmed: '沒有換品牌;這一位可能停著，看它的停止卡', seat_changed: '這一位剛好被別的動作改了，沒有換品牌;這一位停著，按重開接回',
    summary_not_written: '交接摘要寫不出來，沒有換品牌;這一位停著，按重開接回', perm_pending: '這一位的權限還在等重開，沒有改動;先重開這一位再換品牌',
    // 工作資料夾不合(18992 work_folder.rs,換品牌前就擋);字和權限頁同一句
    work_cwd_gone: '它的資料夾現在不在,開不起來;請先把資料夾放回來',
    seat_not_read: '剛才讀不到它的紀錄,什麼都沒改;等一下再試一次',
    work_cwd_outside_root: '它的工作資料夾不是 AIB 建的,開發的席不能用;要開發請另開一席',
    codex_work_own_folder: '它不在自己的資料夾,Codex 的開發席只能用自己的資料夾;要開發請另開一席',
    work_cwd_unread: '這次讀不到它的工作資料夾在哪裡,不知道能不能用來開發;等一下再試一次',
    item_not_enforceable_on_brand: '這一位有關掉的權限，新品牌擋不住，沒有改動' };
  const codeOf = (e) => String((e && ((e.body && (e.body.reason || e.body.code)) || e.code)) || '');
  let busy = '', note = null; // note = {code, text, bad, until}
  // 按完驗證，驗證窗把設定窗換掉了 ⇒ 結果沒人看得到(aeb5c r44 實走 L,9ad07 C):
  //   做完(換好或沒換成)把那一位的設定窗開回來，結果寫在原本那格下面;別的窗正開著就不搶，只在那一位的對話裡留一行(r40-cmd 的淡字)
  /* global CW */
  const reopen = (code) => { try { const b = document.getElementById('over'), sp = b && b.querySelector('.box.sp'); if (typeof panel === 'function' && (sp ? S.sp === code : !(b && b.children.length))) { S.sp = code; panel(); } } catch (e) { /* 外框不在 */ } inject(); };
  const tell = (sid, text, bad) => { try { const w = typeof CW === 'object' && CW && CW.f ? CW.f.contentWindow : null; if (sid && w && w.__r40Cmd && typeof w.__r40Cmd._say === 'function') w.__r40Cmd._say(sid, text, bad ? 'warn' : ''); } catch (e) { /* 對話框不在 */ } };

  async function ask(u, b) {
    const o = openOf(u); if (!o || !o.c || busy) return;
    const was = String(o.c.brand || o.brand || ''); if (!b || b === was) return; // 同一家:什麼都不送
    const say = (text, bad, ms) => { note = { code: o.code, text, bad, until: Date.now() + (ms || 60000) }; back(); };
    if (!can() || !window.r40owner) return say(tr('這版 AIB 還不能換品牌，沒有改動'), true);
    const sid = full(o.code); if (!sid) return say(tr('沒有改動:{w}', { w: tr('找不到這一位的完整席號，請重新整理') }), true);
    busy = o.code; say(tr('換成 {b}:等你本人確認…', { b: bName(b) }), false);
    const after = bName(b), gt = (() => { try { return window.r40data.goes({ u, brand: b }) || ''; } catch (e) { return ''; } })(), goes = gt ? [[tr('會送到哪裡'), gt]] : []; // 按之前看得到新的那一家會拿到什麼
    try {
      // body 只放 aibd 收的欄位(多一個就 400 bad_seat_brand;18992 定案):seat_id、brand;model / handoff_at 不帶 ⇒ 新品牌用預設模型、交接由 aibd 判斷
      //   aibd 第一次回了 shown(席 / 品牌 / 對話)就照它畫;沒給時「改前」不寫頁面自己記的品牌 / 模型(可能跟驗證窗對不上;afb95 REVIEW-r43-integ N1),寫讀不到
      const r = await window.r40owner.act('seat_brand_set', { seat_id: sid, brand: b }, tr('把 {n}({c})從 {a} 換成 {b}', { n: o.n, c: o.code, a: bName(was), b: bName(b) }),
        (first) => (first && Array.isArray(first.shown) && first.shown.length ? goes : [[tr('改前'), tr('讀不到，以驗證窗為準')], [tr('改後'), after], [tr('之後'), tr('同一席重開一段新對話，先讀交接摘要;原本的對話留著可看')]].concat(goes)));
      if (!r || r.done === false) throw Object.assign(new Error('owner_check_pending'), { code: 'owner_check_pending' }); // 沒說換好 ⇒ 不當成換了
      o.c.brand = b; o.brand = b; o.c.model = ''; o.mid = ''; o.model = mName(b, '');
      // afb95 r2 L1(18992 349d9d656b):摘要首句沒打進去(first_line:false)時 aibd 回 summary_line ⇒ 給「重送首句」,按了用一般的 seat_input 送這一行;沒這欄就不出鈕
      const rs = r.first_line === false && r.handoff === 'aibd_summary' && typeof r.summary_line === 'string' && r.summary_line ? { sid: String(r.seat_id || sid), line: r.summary_line } : null;
      note = { code: o.code, resend: rs, text: rs ? tr('已換成 {b},但交接摘要沒打進新對話;按「重送首句」補送', { b: bName(b) }) : r.handoff === 'aibd_summary' ? tr('已換成 {b},重新開始中(交接摘要由 AIB 整理，不是 AI 自己寫的)', { b: bName(b) }) : tr('已換成 {b},重新開始中(先讀交接摘要)', { b: bName(b) }), bad: false, until: Date.now() + 60000 };
    } catch (e) {
      const c = codeOf(e), O = window.r40owner, ow = O && O._SAY && O._SAY[c] && typeof O.tr === 'function' ? O.tr(O._SAY[c]) : '';
      const bd = (e && e.body) || {}, f = c === 'brand_start_failed' ? (bd.back === true ? FULL.bsf_back : FULL.bsf_stopped) : FULL[c]; // back 不是 true 就當停著(寧可叫人去看)
      note = { code: o.code, text: f ? tr(f) : tr('沒有改動:{w}', { w: (NOT[c] && tr(NOT[c])) || ow || c || tr('沒有回應') }), bad: true, until: Date.now() + 60000 }; // 不退回別的確認方式
    }
    busy = '';
    tell(sid, note.text, note.bad); reopen(o.code);
  }
  function back() { try { if (S.sp && document.querySelector('#over .box.sp') && typeof panel === 'function') panel(); } catch (e) { /* 設定窗關了 */ } inject(); }
  // 設定窗畫好後，在「AI 品牌」那格下面寫一句(等確認 / 已換 / 沒有改動)
  function inject() {
    const box = $o(), sp = box && box.querySelector('.box.sp:not(.pm) .fds'); if (!sp) return;
    let c = ''; try { c = S.sp; } catch (e) { return; }
    const p = sp.parentNode.querySelector('[data-r40bnote]'), want = note && note.code === c && Date.now() < note.until ? note : null;
    if (!want) { if (p) p.remove(); return; }
    const h = `<p class="${want.bad ? 'bad' : 'dim'} sm" data-r40bnote role="status">${esc(want.text)}${want.resend ? ` <button class="s" type="button" data-r40bresend ${busy ? 'disabled' : ''}>${esc(tr('重送首句'))}</button>` : ''}</p>`;
    // 記住自己寫過的那一段,不拿 outerHTML 比:瀏覽器讀回來是 data-r40bnote="",永遠不相等 ⇒ 觀察器不停重寫,整頁鎖死(Andy 12-17 20:54)
    if (p && p.__h === h) return;
    if (p) p.remove();
    sp.insertAdjacentHTML('afterend', h);
    const q = sp.parentNode.querySelector('[data-r40bnote]'); if (q) q.__h = h;
  }
  async function resend() {
    const n = note; if (!n || !n.resend || busy || !window.r40owner) return;
    busy = n.code; inject();
    try { await window.r40owner.act('seat_input', { seat_id: n.resend.sid, text: n.resend.line }, tr('重送首句'));
      note = { code: n.code, text: tr('已重送首句'), bad: false, until: Date.now() + 20000 }; }
    catch (e) { const c = codeOf(e); note = { code: n.code, resend: n.resend, text: tr('首句沒送出:{w}', { w: c || tr('沒有回應') }), bad: true, until: Date.now() + 60000 }; }
    busy = ''; back();
  }
  document.addEventListener('click', (e) => { const t = e.target && e.target.closest && e.target.closest('[data-r40bresend]'); if (!t) return; e.preventDefault(); resend(); });
  let mo = null;
  const watch = () => { const box = $o(); if (mo) return; if (!box) return void setTimeout(watch, 300); mo = new MutationObserver(inject); mo.observe(box, { childList: true, subtree: true }); inject(); };
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', watch); else watch();
  window.r40brand = { ask, inject, can, resend, _st: () => ({ busy, note }), _TR: TR, tr };
})();
