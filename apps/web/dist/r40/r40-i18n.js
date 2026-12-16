// r40 畫面四語(39ac5 12-17 r41,9ad07 q_20dcdb7d「通用一道」):產生出來的 19 個檔不動,這支在畫好以後換「看得到的字」。
//   只換表裡整句一模一樣的字(文字、title、placeholder、aria-label);表裡沒有的一律不動(寧可少包,不要包錯)。
//   程式裡的資料與比對都不碰:只換 DOM 上給人看的那一份,原文記在這支自己的 WeakMap,換回中文照原文放回。
//   不換:輸入框、可編輯的地方、script / style / code、標了 data-no-t 的、對話內容(ws.js .msg 的內文、群組 .gz-mtx)。
//   語言照 <html lang>(r40 外框 S53、r40-chat-data、r40-flow-data 會設);換了就整頁重換一次。
  //   P 是帶數字 / 名字的句子:{n} {m} 只收數字開頭的一段(4:43、29G、47%),{x} {y} 收任何字(名字照原樣,是表裡的字就也換);字面多的先比。
(() => {
  if (window.r40i18n) return;
  // 每一條:中文(鍵) → [English, 日本語, 한국어]。為什麼在表裡:外框上方分頁、左欄、設定窗、對話框輸入 / 送出 / 鎖定列、儀表列、AI 頁與專案頁上方最常看到的字
  //   (12-17 在測試 aibd 上走五個畫面抓的,看得到的中文 332 種裡挑的;人格名、專案名、分類名是使用者的資料,不在表裡)
  const T = {
    // 上方分頁與頂列
    '專案': ['Projects', 'プロジェクト', '프로젝트'],
    '排程': ['Schedule', 'スケジュール', '일정'],
    '預覽': ['Preview', 'プレビュー', '미리보기'],
    '設定': ['Settings', '設定', '설정'],
    '這台 Mac': ['This Mac', 'この Mac', '이 Mac'],
    '這台 Windows': ['This Windows PC', 'この Windows', '이 Windows'],
    '主要功能': ['Main features', '主な機能', '주요 기능'],
    '這個網頁連到的電腦': ['The computer this page is connected to', 'このページがつながっているコンピューター', '이 페이지가 연결된 컴퓨터'],
    '換語系': ['Change language', '言語を変える', '언어 바꾸기'],
    '繁體中文': ['Traditional Chinese', '繁体中国語', '번체 중국어'],
    '通知': ['Notifications', '通知', '알림'],
    '排程 · AI 排程外掛': ['Schedule · AI schedule plugin', 'スケジュール · AI スケジュールプラグイン', '일정 · AI 일정 플러그인'],
    '專案 · AI 開發流程外掛': ['Projects · AI dev flow plugin', 'プロジェクト · AI 開発フロープラグイン', '프로젝트 · AI 개발 흐름 플러그인'],
    'AIB 多 AI 工作區': ['AIB multi-AI workspace', 'AIB マルチ AI ワークスペース', 'AIB 멀티 AI 작업 공간'],
    '分頁': ['Tabs', 'タブ', '탭'],
    '上一頁': ['Previous page', '前のページ', '이전 페이지'],
    '下一頁': ['Next page', '次のページ', '다음 페이지'],
    '取消': ['Cancel', 'キャンセル', '취소'],
    '新增': ['Add', '追加', '추가'],
    '收起': ['Collapse', '折りたたむ', '접기'],
    '展開': ['Expand', '展開', '펼치기'],
    '收合': ['Collapse', '折りたたむ', '접기'],
    // 左欄
    '收成功能列': ['Shrink to the feature bar', '機能バーに縮める', '기능 막대로 줄이기'],
    '左右拖拉;點兩下收成功能列': ['Drag left or right; double-click to shrink to the feature bar', '左右にドラッグ。ダブルクリックで機能バーに縮める', '좌우로 끌기. 두 번 클릭하면 기능 막대로 줄어듭니다'],
    '左欄寬度': ['Left column width', '左列の幅', '왼쪽 열 너비'],
    '專案和已開啟的 AI': ['Projects and open AIs', 'プロジェクトと開いている AI', '프로젝트와 열린 AI'],
    '左欄要看什麼': ['What the left column shows', '左列に表示するもの', '왼쪽 열에 보일 것'],
    '共同對話': ['Group chat', 'みんなの会話', '공동 대화'],
    '大家一起的對話': ['The conversation with everyone', 'みんなでの会話', '모두 함께하는 대화'],
    '多 AI 對話': ['Multi-AI chat', 'マルチ AI 会話', '멀티 AI 대화'],
    '加 AI': ['Add AI', 'AI を追加', 'AI 추가'],
    '閒置中': ['Idle', '待機中', '대기 중'],
    '在跑': ['Running', '実行中', '실행 중'],
    '使用中': ['In use', '使用中', '사용 중'],
    '主機': ['Hosts', 'ホスト', '호스트'],
    '外掛': ['Plugins', 'プラグイン', '플러그인'],
    '佈景': ['Theme', 'テーマ', '테마'],
    '功能': ['Features', '機能', '기능'],
    'AI 登入': ['AI sign-in', 'AI ログイン', 'AI 로그인'],
    '主機、功能、AI 登入': ['Hosts, features, AI sign-in', 'ホスト、機能、AI ログイン', '호스트, 기능, AI 로그인'],
    '放進分類': ['Put in a category', '分類に入れる', '분류에 넣기'],
    '全部收合': ['Collapse all', 'すべて折りたたむ', '모두 접기'],
    '全部展開': ['Expand all', 'すべて展開', '모두 펼치기'],
    '新增同一層的分類': ['Add a category at the same level', '同じ階層に分類を追加', '같은 단계에 분류 추가'],
    '改名字': ['Rename', '名前を変える', '이름 바꾸기'],
    '置頂': ['Pin to top', '一番上に固定', '맨 위에 고정'],
    '固定在最上面': ['Pin to the top', '一番上に固定', '맨 위에 고정'],
    '全部': ['All', 'すべて', '전체'],
    '分類': ['Categories', '分類', '분류'],
    '固定': ['Pinned', '固定', '고정'],
    '已勾選': ['Selected', '選択済み', '선택됨'],
    '個專案、': ['projects, ', '件のプロジェクト、', '개 프로젝트, '],
    '位 AI': ['AIs', '人の AI', '개 AI'],
    // 專案頁上方
    '專案的分類': ['Project categories', 'プロジェクトの分類', '프로젝트 분류'],
    '還沒分類': ['Uncategorized', 'まだ分類していない', '아직 분류 안 됨'],
    '這次要做哪些專案?': ['Which projects this time?', '今回はどのプロジェクトをやりますか?', '이번에는 어떤 프로젝트를 할까요?'],
    '按專案上的圖釘,就會固定在最上面': ['Press the pin on a project to keep it at the top', 'プロジェクトのピンを押すと一番上に固定されます', '프로젝트의 핀을 누르면 맨 위에 고정됩니다'],
    '其他專案': ['Other projects', 'その他のプロジェクト', '다른 프로젝트'],
    '還沒有動靜,照名字排': ['No activity yet, sorted by name', 'まだ動きなし、名前順', '아직 활동 없음, 이름순'],
    '沒有使用紀錄': ['No usage yet', '使用記録なし', '사용 기록 없음'],
    '先不選專案,直接選 AI': ['Skip the project, pick AIs directly', 'プロジェクトは選ばず、AI を選ぶ', '프로젝트 없이 바로 AI 고르기'],
    '找專案': ['Find a project', 'プロジェクトを探す', '프로젝트 찾기'],
    '新專案名稱': ['New project name', '新しいプロジェクト名', '새 프로젝트 이름'],
    // AI 頁上方
    'AI的分類': ['AI categories', 'AI の分類', 'AI 분류'],
    '要開哪些 AI?': ['Which AIs to open?', 'どの AI を開きますか?', '어떤 AI를 열까요?'],
    '把常用的 AI 拖到這裡,就會固定在最上面': ['Drag the AIs you use often here to keep them at the top', 'よく使う AI をここにドラッグすると一番上に固定されます', '자주 쓰는 AI를 여기로 끌면 맨 위에 고정됩니다'],
    '最近開過': ['Recently opened', '最近開いた', '최근 연 것'],
    '新到舊': ['Newest first', '新しい順', '최신순'],
    '其他 AI': ['Other AIs', 'その他の AI', '다른 AI'],
    '還沒開過,照名字排': ['Never opened, sorted by name', 'まだ開いていない、名前順', '아직 연 적 없음, 이름순'],
    '還沒用過': ['Not used yet', 'まだ使っていない', '아직 안 씀'],
    '還沒開過': ['Not opened yet', 'まだ開いていない', '아직 안 열림'],
    '勾選這位': ['Select this one', 'これを選ぶ', '이 AI 선택'],
    '席位': ['Seats', '席', '자리'],
    'AI 品牌': ['AI brand', 'AI ブランド', 'AI 브랜드'],
    'AI 模型': ['AI model', 'AI モデル', 'AI 모델'],
    '第二大腦': ['Second brain', 'セカンドブレイン', '세컨드 브레인'],
    '角色': ['Role', '役割', '역할'],
    '先不指定': ['Not set for now', '今は指定しない', '지금은 지정 안 함'],
    '先勾選要開的 AI': ['First select the AIs to open', 'まず開く AI を選んでください', '먼저 열 AI를 선택하세요'],
    '找 AI': ['Find an AI', 'AI を探す', 'AI 찾기'],
    // 設定窗(一位 AI)
    '數據': ['Stats', 'データ', '데이터'],
    '現在': ['Now', '現在', '지금'],
    '對話用量': ['Chat usage', '会話の使用量', '대화 사용량'],
    '這半小時都在做什麼': ['What it did in the last half hour', 'この 30 分間にしていたこと', '지난 30분 동안 한 일'],
    '權限': ['Permissions', '権限', '권한'],
    '開啟本席': ['Open this seat', 'この席を開く', '이 자리 열기'],
    '關閉本席': ['Close this seat', 'この席を閉じる', '이 자리 닫기'],
    'Token 消耗': ['Token use', 'トークン消費', '토큰 사용'],
    '剛開的席位,還沒有紀錄。': ['This seat just opened; no records yet.', '開いたばかりの席なので、まだ記録がありません。', '방금 연 자리라 아직 기록이 없습니다.'],
    // 設定頁
    '自動鎖定': ['Auto lock', '自動ロック', '자동 잠금'],
    '有在動就不倒數。閒置到時間才鎖,鎖了畫面會蓋住,AI 會繼續工作。': ['No countdown while you are active. It locks only after the idle time; the screen is covered and the AIs keep working.', '操作している間はカウントしません。放置が続くとロックし、画面は隠れますが AI は作業を続けます。', '움직이는 동안은 세지 않습니다. 대기 시간이 지나야 잠기며, 화면은 가려지고 AI는 계속 일합니다.'],
    '10 秒(試用)': ['10 s (try it)', '10 秒(お試し)', '10초(체험)'],
    '1 分': ['1 min', '1 分', '1분'],
    '5 分': ['5 min', '5 分', '5분'],
    '15 分': ['15 min', '15 分', '15분'],
    '30 分': ['30 min', '30 分', '30분'],
    '一閒置就鎖': ['Lock as soon as idle', '放置したらすぐロック', '대기하면 바로 잠금'],
    '電腦鎖屏或睡眠時,AIB 也一起鎖': ['Lock AIB too when the computer locks or sleeps', 'コンピューターのロックやスリープで AIB もロック', '컴퓨터가 잠기거나 잠자기 하면 AIB도 잠금'],
    '解鎖的時候': ['When unlocked', 'ロック解除のとき', '잠금 해제할 때'],
    '開席、開專案、改設定都': ['Opening seats, projects and changing settings ', '席・プロジェクトを開く、設定を変えるのは', '자리·프로젝트 열기, 설정 바꾸기는'],
    '不用再按指紋': ['need no more fingerprint', 'もう指紋は不要', '더 이상 지문이 필요 없음'],
    '刪除、花錢、送到外面:要不要每次都問,等你決定。': ['Deleting, spending money, sending outside: whether to ask every time is up to you.', '削除・課金・外部への送信:毎回確認するかはあなたが決めます。', '삭제, 비용 지출, 외부 전송: 매번 물을지는 당신이 정합니다.'],
    '開新席位時': ['When opening a new seat', '新しい席を開くとき', '새 자리를 열 때'],
    '可以做到哪裡': ['What it may do', 'どこまでできるか', '어디까지 할 수 있는지'],
    '安全:動檔案前先問': ['Safe: ask before touching files', '安全:ファイルを触る前に確認', '안전: 파일을 건드리기 전에 묻기'],
    '完全權限': ['Full permission', 'フル権限', '전체 권한'],
    '本人確認方式': ['How you confirm it is you', '本人確認の方法', '본인 확인 방법'],
    '這次 AIB 啟動時沒有讀到本人確認的金鑰:現在不能做本人確認,也不能改方式。': ['AIB did not read the owner-check key when it started: confirming it is you, or changing how, is not possible now.', '今回の AIB 起動時に本人確認の鍵が読めませんでした。いまは本人確認も方法の変更もできません。', '이번 AIB 시작 때 본인 확인 키를 읽지 못했습니다. 지금은 본인 확인도, 방식 변경도 할 수 없습니다.'],
    '自動接續上限': ['Auto-continue limit', '自動継続の上限', '자동 이어가기 한도'],
    '目前不限:AI 做完寫的下一步,會一直自動接著送給它。': ['No limit now: the next step an AI writes when done keeps being sent back to it automatically.', '現在は無制限:AI が書いた次の一歩は、自動でずっとその AI に送られます。', '지금은 제한 없음: AI가 끝내고 쓴 다음 단계가 계속 자동으로 그 AI에게 보내집니다.'],
    '開上限': ['Set a limit', '上限を設ける', '한도 켜기'],
    '每次改這個設定,所有席都從 0 重新算。': ['Each change to this setting restarts the count at 0 for every seat.', 'この設定を変えるたびに、すべての席が 0 から数え直します。', '이 설정을 바꿀 때마다 모든 자리가 0부터 다시 셉니다.'],
    'AI 互傳上限': ['AI-to-AI message limit', 'AI 同士の送信上限', 'AI 간 전송 한도'],
    '標準': ['Standard', '標準', '표준'],
    '放寬': ['Relaxed', '緩め', '완화'],
    'AIB 狀態': ['AIB status', 'AIB の状態', 'AIB 상태'],
    '● 執行中': ['● Running', '● 実行中', '● 실행 중'],
    '結束 AIB': ['Quit AIB', 'AIB を終了', 'AIB 종료'],
    '其他設定': ['Other settings', 'その他の設定', '기타 설정'],
    '舊畫面還留著,需要時從這裡打開。': ['The old screen is still here; open it from here when needed.', '旧画面も残っています。必要なときはここから開いてください。', '이전 화면도 남아 있습니다. 필요하면 여기서 여세요.'],
    '打開舊畫面': ['Open the old screen', '旧画面を開く', '이전 화면 열기'],
    '同時可以有很多個預覽': ['You can have many previews at once', '同時にいくつもプレビューを持てます', '여러 미리보기를 동시에 둘 수 있습니다'],
    '排程外掛還在開發中': ['The schedule plugin is still in development', 'スケジュールプラグインは開発中です', '일정 플러그인은 아직 개발 중입니다'],
    '新增一個預覽': ['Add a preview', 'プレビューを追加', '미리보기 추가'],
    '預覽清單(樣本)': ['Preview list (sample)', 'プレビュー一覧(サンプル)', '미리보기 목록(샘플)'],
    '示意': ['Example', '例', '예시'],
    '每個預覽一列、各自開關與同意': ['One row per preview, each with its own switch and consent', 'プレビューごとに 1 行、それぞれにスイッチと同意', '미리보기마다 한 줄, 각자 켜기와 동의'],
    '能看': ['Viewable', '見られる', '볼 수 있음'],
    '已定版': ['Finalized', '確定済み', '확정됨'],
    '能用中': ['Usable', '使える', '사용 가능'],
    '已進正式': ['In the release', '正式版に入った', '정식 반영됨'],
    '樣本,沒有執行檔': ['Sample, no executable', 'サンプル、実行ファイルなし', '샘플, 실행 파일 없음'],
    '樣本，沒有執行檔': ['Sample, no executable', 'サンプル、実行ファイルなし', '샘플, 실행 파일 없음'],
    '第二個預覽(樣本)': ['Second preview (sample)', '2 つ目のプレビュー(サンプル)', '두 번째 미리보기(샘플)'],
    '清單是空的時 AIB 給的示意列,不能起': ['An example row AIB shows while the list is empty; it cannot be started', '一覧が空のとき AIB が見せる例の行で、起動できません', '목록이 비었을 때 AIB가 보여 주는 예시 줄이라 시작할 수 없습니다'],
    '閒置中(自動分的格子,左右鍵可移位)': ['Idle (an automatic box; arrow keys move it)', '待機中(自動の枠。左右キーで移動)', '대기 중(자동 칸, 좌우 키로 이동)'],
    '新增格子:新增一個你自己命名的格子': ['New box: add a box you name yourself', '枠を追加:自分で名前を付ける枠を追加', '칸 추가: 직접 이름 붙인 칸 추가'],
    // 對話框:輸入、送出、鎖定列、儀表列
    '+ AI 夥伴': ['+ AI partner', '+ AI パートナー', '+ AI 파트너'],
    '+ 新增格子': ['+ New box', '+ 枠を追加', '+ 칸 추가'],
    '新增 AI 夥伴': ['Add an AI partner', 'AI パートナーを追加', 'AI 파트너 추가'],
    '新增一個你自己命名的格子': ['Add a box you name yourself', '自分で名前を付ける枠を追加', '직접 이름 붙인 칸 추가'],
    '再加一位 AI': ['Add one more AI', 'AI をもう一人追加', 'AI 하나 더 추가'],
    'AI 在做什麼': ['What the AIs are doing', 'AI がしていること', 'AI가 하는 일'],
    'AI 現在在做什麼': ['What the AIs are doing now', 'AI がいましていること', 'AI가 지금 하는 일'],
    '圖示大小': ['Icon size', 'アイコンの大きさ', '아이콘 크기'],
    '圖示:小': ['Icon: small', 'アイコン:小', '아이콘: 작게'],
    '圖示:中': ['Icon: medium', 'アイコン:中', '아이콘: 보통'],
    '圖示:大': ['Icon: large', 'アイコン:大', '아이콘: 크게'],
    '📸 截圖': ['📸 Screenshot', '📸 スクリーンショット', '📸 스크린샷'],
    '待決': ['Pending', '保留中', '대기 결정'],
    // 待決分頁(39ac5 12-17 英文實走):標題列與空的時候;卡上「照建議」(席的選項另標 data-no-t 不換)
    '再點一次 / 點外面 / Esc 關': ['Click again / click outside / Esc to close', 'もう一度クリック / 外をクリック / Esc で閉じる', '다시 클릭 / 바깥 클릭 / Esc로 닫기'],
    '現在沒有等你決定的': ['Nothing is waiting for your decision', 'あなたの判断待ちはありません', '지금 결정을 기다리는 것이 없습니다'],
    '照建議': ['Go with the suggestion', '提案どおり', '제안대로'],
    '剛剛': ['just now', 'たった今', '방금'],
    '指令': ['Commands', 'コマンド', '명령'],
    '送出': ['Send', '送信', '보내기'],
    '連按兩次 Enter 送出': ['Press Enter twice to send', 'Enter を 2 回で送信', 'Enter 두 번으로 보내기'],
    '向上打開收藏清單': ['Open the saved list upward', '保存リストを上に開く', '저장 목록을 위로 열기'],
    '把對話收成一行': ['Shrink the chat to one line', '会話を 1 行にたたむ', '대화를 한 줄로 접기'],
    '把下面的 AI 收起來': ['Hide the AIs below', '下の AI をしまう', '아래 AI 접기'],
    '點開可以馬上鎖定或改時間': ['Open to lock now or change the time', '開くとすぐロック・時間変更できます', '열어서 바로 잠그거나 시간을 바꿀 수 있습니다'],
    '這台電腦的即時狀況': ['This computer right now', 'このコンピューターの現在の状況', '이 컴퓨터의 실시간 상황'],
    '記憶體': ['Memory', 'メモリ', '메모리'],
    '空間': ['Disk', 'ディスク', '디스크'],
    '點開看最近 10 分鐘': ['Open to see the last 10 minutes', '開いて直近 10 分を見る', '열어서 최근 10분 보기'],
    '拿掉': ['Remove', '外す', '빼기'],
    '加小工具': ['Add a widget', 'ウィジェットを追加', '위젯 추가'],
    '加小工具:拖到「|」右邊固定、左邊收合': ['Add a widget: drag right of "|" to pin, left to fold', 'ウィジェット追加:「|」の右で固定、左でたたむ', '위젯 추가: 「|」 오른쪽은 고정, 왼쪽은 접기'],
    '固定顯示的小工具': ['Pinned widgets', '固定表示のウィジェット', '고정된 위젯'],
    '右邊固定(一直看得到),左邊收合(展開才看得到)': ['Right side pinned (always visible), left side folded (visible when expanded)', '右は固定(常に表示)、左はたたむ(展開で表示)', '오른쪽은 고정(항상 보임), 왼쪽은 접힘(펼치면 보임)'],
    '展開:看「|」左邊收合的小工具': ['Expand: see the widgets folded left of "|"', '展開:「|」の左にたたんだウィジェットを見る', '펼치기: 「|」 왼쪽에 접힌 위젯 보기'],
  };
  // 帶數字 / 名字的句子:{x} 照原樣(是表裡的字也換)。為什麼在表裡:同上,只是句子裡有會變的數字或名字
  const P = [
    ['語系:{x}', ['Language: {x}', '言語:{x}', '언어: {x}']],
    ['{n} 秒', ['{n} s', '{n} 秒', '{n}초']],
    ['{n} 分前', ['{n} min ago', '{n} 分前', '{n}분 전']],
    ['{n} 時前', ['{n} h ago', '{n} 時間前', '{n}시간 전']],
    ['待決 · {n} 件', ['Pending · {n}', '保留中 · {n} 件', '대기 결정 · {n}건']],
    ['{n} 分', ['{n} min', '{n} 分', '{n}분']],
    ['閒置中{x}', ['Idle {x}', '待機中 {x}', '대기 중 {x}']],
    ['還有 {n} 個分頁', ['{n} more tabs', 'ほかに {n} タブ', '탭 {n}개 더']],
    ['可看、還不能用 {n} 項', ['{n} viewable, not usable yet', '見られるがまだ使えない {n} 件', '볼 수 있지만 아직 못 쓰는 {n}개']],
    ['還沒進正式版的版本,開在另一個位址、另一份資料。{n} 個(清單還是空的:下面是 AIB 給的示意列,不能起)', ['Versions not in the release yet, opened at another address with separate data. {n} (the list is still empty: below are example rows from AIB that cannot be started)', 'まだ正式版に入っていないバージョン。別のアドレス・別のデータで開きます。{n} 件(一覧はまだ空です。下は AIB の例の行で、起動できません)', '아직 정식에 들어가지 않은 버전으로, 다른 주소와 다른 데이터로 엽니다. {n}개(목록은 아직 비어 있음: 아래는 AIB 예시 줄이라 시작할 수 없음)']],
    ['整艙上限與 40 輪上限仍在:整艙一小時合計 {n} 封會先停,兩位夥伴來回 {m} 輪沒有人插話也會停。', ['The cabin limit and the 40-round limit still apply: the whole cabin stops at {n} messages an hour, and two partners stop after {m} rounds with nobody else stepping in.', '艙全体の上限と 40 往復の上限は残ります:艙全体で 1 時間 {n} 通に達すると止まり、2 人が {m} 往復だれも割り込まなくても止まります。', '전체 한도와 40회 한도는 그대로입니다: 전체가 한 시간에 {n}통이면 멈추고, 두 파트너가 아무도 끼어들지 않고 {m}회 주고받아도 멈춥니다.']],
    ['· 版本 {x} · 紀錄檔:AIB 資料夾裡的 aibd.log', ['· version {x} · log: aibd.log in the AIB folder', '· バージョン {x} · ログ:AIB フォルダの aibd.log', '· 버전 {x} · 기록: AIB 폴더의 aibd.log']],
    ['用系統十字框選一塊螢幕(AIB);選好直接附上,點縮圖 ✎ 再標註 · {x}', ['Select an area of the screen with the system crosshair (AIB); it is attached right away, click the thumbnail ✎ to mark it up · {x}', 'システムの十字カーソルで画面を範囲選択(AIB)。選ぶとそのまま添付、サムネイルの ✎ で注釈 · {x}', '시스템 십자선으로 화면 영역 선택(AIB); 고르면 바로 첨부, 썸네일 ✎ 로 표시 · {x}']],
    ['閒置,{n} 後鎖定', ['Idle, locks in {n}', '待機中、{n} 後にロック', '대기 중, {n} 후 잠금']],
    ['{n} 後鎖定', ['Locks in {n}', '{n} 後にロック', '{n} 후 잠금']],
    ['{n} 後鎖定,點開可以馬上鎖定或改時間', ['Locks in {n}; open to lock now or change the time', '{n} 後にロック。開くとすぐロック・時間変更できます', '{n} 후 잠금, 열어서 바로 잠그거나 시간 변경']],
    ['{n} 位 AI', ['{n} AIs', 'AI {n} 人', 'AI {n}개']],
    ['{n} 位', ['{n}', '{n} 人', '{n}개']],
    ['剩 {n}', ['{n} left', '残り {n}', '{n} 남음']],
    ['找 {n} 個專案', ['Find among {n} projects', '{n} 件のプロジェクトから探す', '프로젝트 {n}개에서 찾기']],
    ['找 {n} 位 AI', ['Find among {n} AIs', '{n} 人の AI から探す', 'AI {n}개에서 찾기']],
    ['{n} 個專案', ['{n} projects', 'プロジェクト {n} 件', '프로젝트 {n}개']],
    ['{n} 個人格', ['{n} personas', 'ペルソナ {n} 件', '페르소나 {n}개']],
    ['全部 {n} 位', ['All {n}', '全 {n} 人', '전체 {n}개']],
    ['有 {n} 個 AI 使用中', ['{n} AI in use', '{n} 件の AI が使用中', 'AI {n}개 사용 중']],
    ['這個人格有 {n} 個 AI 使用中', ['This persona has {n} AI in use', 'このペルソナで {n} 件の AI が使用中', '이 페르소나의 AI {n}개 사용 중']],
    ['{n} 在跑 / 共 {m} 席', ['{n} running / {m} seats', '{n} 実行中 / 全 {m} 席', '{n} 실행 중 / 총 {m}자리']],
    ['最近專案 {n}', ['Recent projects {n}', '最近のプロジェクト {n}', '최근 프로젝트 {n}']],
    ['這位的席位 · {n} 席', ['Its seats · {n}', 'この AI の席 · {n} 席', '이 AI의 자리 · {n}']],
    ['最近開過 {x}', ['Last opened {x}', '最終オープン {x}', '최근 열림 {x}']],
    ['開 {x} 的個別對話', ['Open the private chat with {x}', '{x} との個別会話を開く', '{x}와의 개별 대화 열기']],
    ['改 {x} 的名字', ['Rename {x}', '{x} の名前を変える', '{x} 이름 바꾸기']],
    ['把 {x} 放進分類', ['Put {x} in a category', '{x} を分類に入れる', '{x}를 분류에 넣기']],
    ['置頂 {x}', ['Pin {x} to top', '{x} を一番上に固定', '{x} 맨 위에 고정']],
    ['勾選 {x}', ['Select {x}', '{x} を選ぶ', '{x} 선택']],
    ['在 {x} 旁邊新增同一層的分類', ['Add a category next to {x}', '{x} の隣に同じ階層の分類を追加', '{x} 옆에 같은 단계 분류 추가']],
    ['{x} 的設定', ['Settings of {x}', '{x} の設定', '{x} 설정']],
    ['席位:{x} 使用中', ['Seat: {x} in use', '席:{x} 使用中', '자리: {x} 사용 중']],
    ['AI 品牌:{x}', ['AI brand: {x}', 'AI ブランド:{x}', 'AI 브랜드: {x}']],
    ['AI 模型:{x}', ['AI model: {x}', 'AI モデル:{x}', 'AI 모델: {x}']],
    ['第二大腦:{x}', ['Second brain: {x}', 'セカンドブレイン:{x}', '세컨드 브레인: {x}']],
    ['角色:{x}', ['Role: {x}', '役割:{x}', '역할: {x}']],
    ['記憶體 {n},點開看最近 10 分鐘', ['Memory {n}; open to see the last 10 minutes', 'メモリ {n}。開いて直近 10 分を見る', '메모리 {n}, 열어서 최근 10분 보기']],
    ['空間 剩 {n},點開看最近 10 分鐘', ['Disk {n} left; open to see the last 10 minutes', 'ディスク残り {n}。開いて直近 10 分を見る', '디스크 {n} 남음, 열어서 최근 10분 보기']],
    ['從上緣拿掉「{x}」', ['Remove "{x}" from the top edge', '上端から「{x}」を外す', '위쪽에서 「{x}」 빼기']],
    ['席位 {x} · 沒有綁專案', ['Seat {x} · no project bound', '席 {x} · プロジェクト未設定', '자리 {x} · 프로젝트 없음']],
    ['AIB · 目前版本 {x}', ['AIB · current version {x}', 'AIB · 現在のバージョン {x}', 'AIB · 현재 버전 {x}']],
    ['預設 · {x}', ['Default · {x}', '既定 · {x}', '기본 · {x}']],
    ['閒置中 {x}', ['Idle {x}', '待機中 {x}', '대기 중 {x}']],
    ['目前:每位夥伴一小時最多傳 {n} 封。', ['Now: each partner sends at most {n} messages an hour.', '現在:各パートナーは 1 時間に最大 {n} 通まで。', '지금: 파트너마다 한 시간에 최대 {n}통.']],
    ['寫給大家;要誰接手就 @ 誰({x} 送出 · ↑ 叫回送出紀錄 · 貼上 / 拖入圖片也可)', ['Write to everyone; @ whoever should take it ({x} to send · ↑ recalls sent · paste / drop images too)', 'みんなへ。引き継いでほしい相手に @({x} で送信 · ↑ で送信履歴 · 画像の貼り付け / ドロップも可)', '모두에게; 맡길 사람은 @ ({x} 보내기 · ↑ 보낸 기록 · 이미지 붙여넣기 / 끌어놓기 가능)']],
  ];
  // 同一個字在不同地方意思不同的,只在那個地方換(其他地方照中文):「關閉」在設定窗的關窗鈕是 Close,在互傳上限是「關掉」;小中大只換對話框的圖示大小
  const CTX = [
    ['關閉', '[data-a="closeov"]', ['Close', '閉じる', '닫기']],
    ['小', '.rmz', ['S', '小', '소']],
    ['中', '.rmz', ['M', '中', '중']],
    ['大', '.rmz', ['L', '大', '대']],
  ];
  const LGS = { en: 0, ja: 1, ko: 2 };
  const lg = () => { const l = String(document.documentElement.lang || '').toLowerCase().split('-')[0]; return l in LGS ? LGS[l] : -1; };
  const esc = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const NUM = '([0-9][0-9.,:]*[A-Za-z%]*)';
  const PR = P.map(([zh, to]) => { const names = []; const re = new RegExp('^' + zh.split(/(\{[a-z]\})/).map((p) => (/^\{[a-z]\}$/.test(p) ? (names.push(p), /\{[nm]\}/.test(p) ? NUM : '(.+?)') : esc(p))).join('') + '$'); return [re, names, to, zh.replace(/\{[a-z]\}/g, '').length]; })
    .sort((a, b) => b[3] - a[3]); // 字面多的先比(「全部 {n} 位」比「{n} 位」先)
  /** 一句:表裡有就換,帶數字 / 名字的照 P;都沒有回 null */
  function one(s, i) {
    if (Object.prototype.hasOwnProperty.call(T, s)) return T[s][i];
    for (const [re, names, to] of PR) {
      const m = re.exec(s); if (!m) continue;
      let out = to[i]; names.forEach((k, j) => { const v = m[j + 1], w = v.length < s.length ? one(v, i) : null; out = out.split(k).join(w == null ? v : w); });
      return out;
    }
    return null;
  }
  /** 給外面用:照現在的 <html lang> 換一句(前後空白照留);不在表裡就原樣 */
  function t(s) { const i = lg(); if (i < 0 || typeof s !== 'string') return s; const m = /^(\s*)([\s\S]*?)(\s*)$/.exec(s); const o = m[2] ? one(m[2], i) : null; return o == null ? s : m[1] + o + m[3]; }
  const SKIP = 'script,style,code,pre,[contenteditable=""],[contenteditable="true"],[data-no-t],.msg .body,.msg .btx,.msg-pv,.msg-det-in,.gz-mtx,.nwho,#fpcbox,#over .sys,[data-r40v],.dqbox,.dq,.dw,.askt,.askq,.r40cs,#r40cs,.schat,.ssum,.sdl';
  //   .nwho:待決卡上標的是哪一席(名字不換);#fpcbox、#over .sys、[data-r40v]:指紋 / 本人驗證窗,字以系統視窗為準;.dqbox .dq .dw .askt .askq:待決 / 要你決定的卡;.r40cs:簽核單欄;
  //   .schat .ssum .sdl:流程頁的討論、結論、草稿。這些是本人拿來做決定的字(aibd / 席寫的),整塊不換(afb95 M1)
  const ATTRS = ['title', 'placeholder', 'aria-label'];
  const txt = new WeakMap(), att = new WeakMap(); // 原文:文字節點 → {zh, out};元素 → {屬性: {zh, out}}
  const skip = (el) => !el || (el.closest && el.closest(SKIP));
  const BOX = 'textarea,input'; // 輸入框:裡面打的字不換,提示字(placeholder)與說明照換
  function doText(n, i) {
    const cur = n.nodeValue, k = txt.get(n);
    const zh = k && cur === k.out ? k.zh : cur; // 不是上次換上去的那句 ⇒ 程式換了新的中文
    if (!/[㐀-鿿]/.test(zh)) { if (k) txt.delete(n); return; }
    let out = i < 0 ? zh : t2(zh, i);
    if (i >= 0 && out === zh) { const z = zh.trim(), c = CTX.find((x) => x[0] === z && n.parentElement && n.parentElement.closest(x[1])); if (c) out = zh.replace(z, c[2][i]); }
    if (out === zh) { if (k) txt.delete(n); if (cur !== zh) n.nodeValue = zh; return; }
    txt.set(n, { zh, out }); if (cur !== out) { n.nodeValue = out; if (last.push(zh) > 20) last.shift(); }
    keep(n.parentElement); keepText(n);
  }
  // 程式讀回 textContent 跟中文比 ⇒ 讀到的還是中文原文,寫照舊(這支自己讀 nodeValue,不受影響)。逐處(12-17 查 r40 全部的 .js):
  //   chat-frame40 text()「不一樣就重寫」(共同對話、N 位 AI;不這樣會互相改到卡住)、chat-lock40 鎖定列 b.lastChild(文字節點)、
  //   r40-perm 認設定窗的「權限」鈕(/權限/)、shell rooms h4.firstChild(閒置中)、shell 卡片的 SMALL 狀態字。
  //   其他讀回的(訊息內文、人名、專案名、分類名、ws 鈕上的「停止」「再按一次」)不在表裡,不會被換。
  const TC = Object.getOwnPropertyDescriptor(Node.prototype, 'textContent');
  function keep(el) {
    if (!el || Object.prototype.hasOwnProperty.call(el, 'textContent')) return;
    Object.defineProperty(el, 'textContent', { configurable: true,
      get() { const c = this.firstChild; if (c && c === this.lastChild && c.nodeType === 3) { const k = txt.get(c); if (k && c.nodeValue === k.out) return k.zh; } return TC.get.call(this); },
      set(v) { TC.set.call(this, v); } });
  }
  function keepText(n) {
    if (Object.prototype.hasOwnProperty.call(n, 'textContent')) return;
    Object.defineProperty(n, 'textContent', { configurable: true,
      get() { const k = txt.get(this), v = this.nodeValue; return k && v === k.out ? k.zh : v; },
      set(v) { TC.set.call(this, v); } });
  }
  function t2(s, i) { const m = /^(\s*)([\s\S]*?)(\s*)$/.exec(s); const o = m[2] ? one(m[2], i) : null; return o == null ? s : m[1] + o + m[3]; }
  function doAttrs(el, i) {
    let rec = att.get(el);
    for (const a of ATTRS) {
      if (!el.hasAttribute(a)) { if (rec) delete rec[a]; continue; }
      const cur = el.getAttribute(a), k = rec && rec[a];
      const zh = k && cur === k.out ? k.zh : cur;
      const out = i < 0 || !/[㐀-鿿]/.test(zh) ? zh : t2(zh, i);
      if (out === zh) { if (rec) delete rec[a]; if (cur !== zh) el.setAttribute(a, zh); continue; }
      if (!rec) att.set(el, (rec = {})); rec[a] = { zh, out }; if (cur !== out) el.setAttribute(a, out);
    }
  }
  function pass(root, i) {
    if (!root) return;
    if (root.nodeType === 3) { if (!skip(root.parentElement) && !root.parentElement.closest(BOX)) doText(root, i); return; }
    if (root.nodeType !== 1 && root.nodeType !== 9 && root.nodeType !== 11) return;
    const top = root.nodeType === 1 ? root : null;
    if (top && skip(top)) return;
    if (top) doAttrs(top, i);
    const doc = root.ownerDocument || root;
    if (top && top.matches(BOX)) return;
    const tw = doc.createTreeWalker(root, 5, { acceptNode: (n) => (n.nodeType === 1 && n.matches(SKIP) ? 2 : n.nodeType === 3 && n.parentElement && n.parentElement.matches(BOX) ? 2 : 1) }); // 1 元素 + 4 文字;SKIP 的整枝跳過,輸入框裡的字跳過
    let n; while ((n = tw.nextNode())) { if (n.nodeType === 3) doText(n, i); else doAttrs(n, i); }
  }
  let now = -1;
  // 保險:跟別的程式互相改來改去(一秒內被叫 300 次以上)就停手,畫面留中文,不讓頁面卡住
  let runs = 0, win = 0, inWin = 0, stopped = '';
  const last = [];
  // 效能(9ad07 12-17):只處理新增 / 變動的那幾個節點;同一幀收齊了再一次做(requestAnimationFrame,畫面更新前);不用計時器。
  //   中文時不掛這個觀察器(只看 <html lang> 有沒有換)
  const qT = new Set(), qA = new Set(), qN = new Set();
  let raf = 0, flushes = 0;
  const mo = new MutationObserver((ms) => {
    runs++;
    const t0 = Date.now(); if (t0 - win > 1000) { win = t0; inWin = 0; }
    if (++inWin > 300) { mo.disconnect(); stopped = 'loop'; qT.clear(); qA.clear(); qN.clear(); return; }
    for (const m of ms) {
      if (m.type === 'attributes') qA.add(m.target);
      else if (m.type === 'characterData') qT.add(m.target);
      else for (const a of m.addedNodes) qN.add(a);
    }
    if (!raf) raf = requestAnimationFrame(flush);
  });
  function flush() {
    raf = 0; flushes++;
    const i = now; if (i < 0 || stopped) { qT.clear(); qA.clear(); qN.clear(); return; }
    for (const a of qN) { if (a.nodeType === 3 ? !skip(a.parentElement) : !(a.parentElement && skip(a.parentElement))) pass(a, i); }
    for (const n of qT) { const p = n.parentElement; if (!skip(p) && !(p && p.closest(BOX))) doText(n, i); }
    for (const e of qA) if (!skip(e)) doAttrs(e, i);
    qT.clear(); qA.clear(); qN.clear();
  }
  /** <html lang> 換了:中文 ⇒ 拔掉觀察器、照原文全部放回;其他三種 ⇒ 掛上觀察器、整頁換一次 */
  function sync() {
    const i = lg(); if (i === now) return;
    now = i;
    if (i < 0) { mo.disconnect(); if (raf) { cancelAnimationFrame(raf); raf = 0; } qT.clear(); qA.clear(); qN.clear(); }
    else if (!stopped) mo.observe(document.documentElement, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ATTRS });
    if (document.body) pass(document.body, i);
  }
  const all = () => { now = -2; sync(); };
  const lw = new MutationObserver(sync);
  function start() { lw.observe(document.documentElement, { attributes: true, attributeFilter: ['lang'] }); sync(); }
  if (document.body) start(); else document.addEventListener('DOMContentLoaded', start, { once: true });
  window.r40i18n = { t, _T: T, _P: P, _CTX: CTX, _pass: pass, _all: all, _doText: doText, _doAttrs: doAttrs, get _runs() { return runs; }, get _flushes() { return flushes; }, get _on() { return now; }, get _stopped() { return stopped; }, _last: last };
})();
