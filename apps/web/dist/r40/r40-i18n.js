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
    // r45 佈景:底色、重點色、自訂(39ac5;9ad07 派,Andy 同意外觀)
    '底色': ['Background', '背景色', '배경색'],
    '藍': ['Blue', '青', '파랑'],
    '綠': ['Green', '緑', '초록'],
    '奶油(護眼)': ['Cream (easy on the eyes)', 'クリーム(目にやさしい)', '크림(눈 보호)'],
    '粉玫瑰金': ['Rose gold', 'ローズゴールド', '로즈 골드'],
    '＋ 自訂': ['＋ Custom', '＋ カスタム', '＋ 사용자 지정'],
    '名稱': ['Name', '名前', '이름'],
    '顏色': ['Colour', '色', '색'],
    '存起來': ['Save', '保存', '저장'],
    '刪掉': ['Delete', '削除', '삭제'],
    '我的底色': ['My background', 'マイ背景色', '내 배경색'],
    '我的重點色': ['My accent', 'マイアクセント色', '내 강조색'],
    '內建的只能改名稱;要別的顏色,請按「＋ 自訂」另存一個。': ['Built-in ones can only be renamed. For another colour, press "＋ Custom" and save a new one.', '内蔵のものは名前だけ変えられます。別の色は「＋ カスタム」で新しく保存してください。', '기본 항목은 이름만 바꿀 수 있습니다. 다른 색은 "＋ 사용자 지정"으로 새로 저장하세요.'],
    '選一個底色就好,卡片、線和字會自動配。': ['Just pick a background; cards, lines and text are matched automatically.', '背景色を選ぶだけで、カード・線・文字は自動で合わせます。', '배경색만 고르면 카드·선·글자는 자동으로 맞춥니다.'],
    '選一個顏色就好,其餘深淺自動配。': ['Just pick a colour; the lighter and darker shades are matched automatically.', '色を選ぶだけで、濃淡は自動で合わせます。', '색만 고르면 나머지 명암은 자동으로 맞춥니다.'],
    '先取一個名稱': ['Give it a name first', '先に名前を付けてください', '먼저 이름을 정하세요'],
    '色碼要像 #d9a3ac 這樣': ['The colour code should look like #d9a3ac', '色コードは #d9a3ac のように入力してください', '색 코드는 #d9a3ac 처럼 입력하세요'],
    // r45 送出紀錄記次數 + 自動進最愛(39ac5;Andy 12-17 21:48)
    '依次數': ['By count', '回数順', '횟수순'],
    '不要加': ['Remove', '外す', '빼기'], // 只給自動加入最愛那顆;「不要」是全頁字對照,會換掉核准的拒絕鈕(afb95 M1)
    '自動加入': ['Added automatically', '自動で追加', '자동 추가'],
    // r44 自訂格:描述與自動放(39ac5;Andy 12-17 18:1x)
    // 編輯格子整窗與格子上的舊字(9ad07 12-17 補 R22)
    '編輯格子': ['Edit box', 'ボックスを編集', '칸 편집'],
    '新增格子': ['Add box', 'ボックスを追加', '칸 추가'],
    '這一版 AIB 還不支援自訂格子': ['This AIB version does not support custom boxes yet', 'この版の AIB はまだカスタムボックスに対応していません', '이 버전의 AIB는 아직 사용자 칸을 지원하지 않습니다'],
    '一鍵套用範本': ['Apply the template', 'テンプレートを一括適用', '템플릿 한 번에 적용'],
    '總經理、指揮軍師、開發、審查、跑腿 五格(同名的不重建;之後可改名、刪掉)': ['Five boxes: general manager, strategist, development, review, errands (names that already exist are not made again; you can rename or delete them later)', '総經理・指揮軍師・開發・審查・跑腿 の 5 つ(同名は作り直しません。あとで名前の変更や削除ができます)', '총경리·지휘 군사·개발·심사·심부름 5칸(같은 이름은 다시 만들지 않음; 나중에 이름 변경·삭제 가능)'],
    '圖示(可不選)': ['Icon (optional)', 'アイコン(任意)', '아이콘(선택)'],
    '上傳 SVG…': ['Upload SVG…', 'SVG をアップロード…', 'SVG 업로드…'],
    'SVG 檔,最多 32 KB,要有 viewBox;可以會動': ['SVG file, up to 32 KB, with a viewBox; it may be animated', 'SVG ファイル、32 KB まで、viewBox 必須。アニメーション可', 'SVG 파일, 최대 32 KB, viewBox 필요; 움직여도 됨'],
    '底色(10 種,亮色主題另有一份)': ['Background colour (10 choices; the light theme has its own set)', '背景色(10 種類。ライトテーマには別のセット)', '배경색(10가지; 밝은 테마는 따로 한 벌)'],
    '自訂': ['Custom', 'カスタム', '사용자 지정'],
    '做事時也留在家(只在頭像亮狀態,不搬走)': ['Stay home while working (only the avatar shows the state; it does not move)', '作業中もホームにいる(アバターに状態を表示するだけで移動しない)', '일하는 동안에도 집에 머묾(아바타에 상태만 표시, 이동 안 함)'],
    '做事也留在家': ['Stays home while working', '作業中もホーム', '일할 때도 집에'],
    '圖示動畫': ['Icon animation', 'アイコンのアニメーション', '아이콘 애니메이션'],
    '滑過才動': ['Animate on hover', 'マウスを乗せたときだけ動く', '마우스를 올릴 때만 움직임'],
    '有 AI 在做事時才動': ['Animate while an AI is working', 'AI が作業中のときだけ動く', 'AI가 일할 때만 움직임'],
    '一直動': ['Always animate', '常に動く', '항상 움직임'],
    '一直動會多吃一點電。': ['Always animating uses a little more power.', '常に動かすと少し電力を多く使います。', '항상 움직이면 전력을 조금 더 씁니다.'],
    '刪掉這格': ['Delete this box', 'このボックスを削除', '이 칸 삭제'],
    '確定刪掉?裡面的 AI 都會沒有家': ['Delete it? The AIs in it will have no home', '削除しますか?中の AI はホームがなくなります', '삭제할까요? 안의 AI는 집이 없어집니다'],
    '儲存': ['Save', '保存', '저장'],
    '建立': ['Create', '作成', '만들기'],
    '請給這格一個名字': ['Give this box a name', 'このボックスに名前を付けてください', '이 칸에 이름을 붙이세요'],
    '不放圖示': ['No icon', 'アイコンなし', '아이콘 없음'],
    '上傳的圖示': ['Uploaded icon', 'アップロードしたアイコン', '업로드한 아이콘'],
    '上傳中…': ['Uploading…', 'アップロード中…', '업로드 중…'],
    '已上傳': ['Uploaded', 'アップロードしました', '업로드했습니다'],
    '超過 32 KB': ['Over 32 KB', '32 KB を超えています', '32 KB를 넘습니다'],
    '拖曳可移動 · 點一下編輯': ['Drag to move · click to edit', 'ドラッグで移動 · クリックで編集', '끌어서 이동 · 클릭해서 편집'],
    '出門中': ['Out working', '外出中', '외출 중'],
    '在等你': ['Waiting for you', 'あなた待ち', '당신을 기다림'],
    '不要家(照狀態自動排)': ['No home (placed by state automatically)', 'ホームなし(状態で自動配置)', '집 없음(상태로 자동 배치)'],
    '先新增一個格子…': ['Add a box first…', '先にボックスを追加…', '먼저 칸 추가…'],
    '只有本人的頁面能改格子': ['Only the owner\'s page can change boxes', '本人のページでのみボックスを変更できます', '본인 페이지에서만 칸을 바꿀 수 있습니다'],
    '格子沒存進 AIB,等一下再試': ['The boxes were not saved to AIB; try again in a moment', 'ボックスを AIB に保存できませんでした。少ししてからもう一度', '칸이 AIB에 저장되지 않았습니다. 잠시 뒤 다시 시도하세요'],
    '只有本人的頁面能上傳圖示': ['Only the owner\'s page can upload icons', '本人のページでのみアイコンをアップロードできます', '본인 페이지에서만 아이콘을 업로드할 수 있습니다'],
    '圖示沒傳上去,等一下再試': ['The icon was not uploaded; try again in a moment', 'アイコンをアップロードできませんでした。少ししてからもう一度', '아이콘이 업로드되지 않았습니다. 잠시 뒤 다시 시도하세요'],
    '這一版 AIB 還不支援上傳圖示': ['This AIB version does not support icon uploads yet', 'この版の AIB はまだアイコンのアップロードに対応していません', '이 버전의 AIB는 아직 아이콘 업로드를 지원하지 않습니다'],
    '這不是 SVG': ['This is not an SVG', 'これは SVG ではありません', '이것은 SVG가 아닙니다'],
    '這不是能讀的 SVG': ['This SVG cannot be read', '読めない SVG です', '읽을 수 없는 SVG입니다'],
    'SVG 要有 viewBox': ['The SVG needs a viewBox', 'SVG には viewBox が必要です', 'SVG에 viewBox가 있어야 합니다'],
    '要是 UTF-8 的文字檔': ['It must be a UTF-8 text file', 'UTF-8 のテキストファイルにしてください', 'UTF-8 텍스트 파일이어야 합니다'],
    'AIB 沒有回圖示': ['AIB did not return the icon', 'AIB からアイコンが返りませんでした', 'AIB가 아이콘을 돌려주지 않았습니다'],
    '描述(最多 60 個字,滑過格子會看到;關鍵詞用「、」或空格分開)': ['Description (up to 60 characters, shown when you hover the box; separate keywords with spaces)', '説明(60 文字まで。ボックスにマウスを乗せると表示。キーワードは空白で区切る)', '설명(최대 60자, 칸 위에 마우스를 올리면 보임; 키워드는 공백으로 구분)'],
    '依照格名與描述自動放 AI(比對人格名、角色、分類、狀態列;拖出去的不再自動放)': ['Put AIs in automatically by box name and description (matched against persona name, role, category and status line; an AI you drag out is not put back)', 'ボックス名と説明で AI を自動で入れる(ペルソナ名・役割・分類・状態行と照合。ドラッグで出した AI は戻さない)', '칸 이름과 설명으로 AI 자동 배치(페르소나 이름·역할·분류·상태 줄과 비교; 끌어낸 AI는 다시 넣지 않음)'],
    '自動放': ['Auto', '自動', '자동'],
    '交回自動放(依格名與描述)': ['Back to automatic (by box name and description)', '自動に戻す(ボックス名と説明で)', '자동 배치로 되돌리기(칸 이름과 설명으로)'],
    '這一版 AIB 還不能存描述與自動放': ['This AIB version cannot save descriptions or automatic placement yet', 'この版の AIB では説明と自動配置をまだ保存できません', '이 버전의 AIB는 아직 설명과 자동 배치를 저장할 수 없습니다'],
    '這一版 AIB 還不能存格子的描述與自動放;其他照存': ['This AIB version cannot save box descriptions or automatic placement yet; everything else was saved', 'この版の AIB ではボックスの説明と自動配置をまだ保存できません。ほかは保存しました', '이 버전의 AIB는 아직 칸 설명과 자동 배치를 저장할 수 없습니다. 나머지는 저장했습니다'],
    '依格名與描述自動放進來的(拖出去就不再自動放)': ['Put here automatically by box name and description (drag it out and it stays out)', 'ボックス名と説明で自動で入りました(ドラッグで出せば戻しません)', '칸 이름과 설명으로 자동 배치됨(끌어내면 다시 넣지 않음)'],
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
    // r42(39ac5 12-17 r41 真 build 實走):AI 的其他狀態(左欄每一席、下方「AI 在做的事」的格子)與答題後的提示
    '等你決定': ['Waiting for you', 'あなたの判断待ち', '결정 대기'],
    '寫程式': ['Coding', 'コーディング', '코딩'],
    '執行測試': ['Running tests', 'テスト実行中', '테스트 실행'],
    '審核中': ['Reviewing', 'レビュー中', '검토 중'],
    '查資料': ['Researching', '調べもの', '자료 조사'],
    '想與回覆': ['Thinking & replying', '考えて返信', '생각하고 답하기'],
    '等別席': ['Waiting for another seat', 'ほかの席を待機', '다른 자리 대기'],
    '已回答': ['Answered', '回答しました', '답함'],
    '已交給它,這一回合結束就收到': ['Handed over; it gets it when this turn ends', '渡しました。このターンが終わると届きます', '전달했습니다. 이번 차례가 끝나면 받습니다'],
    '那一席換了題目,看新的那張': ['That seat changed the question; see the new card', 'その席は質問を変えました。新しいカードを見てください', '그 자리가 질문을 바꿨습니다. 새 카드를 보세요'],
    '已經答過了': ['Already answered', '回答済みです', '이미 답했습니다'],
    '在跑': ['Running', '実行中', '실행 중'],
    '使用中': ['In use', '使用中', '사용 중'],
    // r46 每帳號模型清單(b58db 12-18):模型挑選窗灰列的字與上面那一句
    '不能用': ['Not available', '使用不可', '사용 불가'],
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
    '在開發什麼': ['What is being built', '開発中の内容', '개발 중인 내용'],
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
    // 第 3 項(39ac5 12-17 英文實走):左下六個面板(主機 / AI 登入 / 外掛 / 佈景 / SKILL / GitHub)、整頁、新增語系窗、一起開啟窗
    '整頁打開': ['Open full page', '全画面で開く', '전체 화면으로 열기'],
    '收起 ↓': ['Collapse ↓', 'たたむ ↓', '접기 ↓'],
    '這台、登記的伺服器(只檢查連線)和其他 AIB 主機;網站放在它所在的主機底下': ['This computer, registered servers (connection check only) and other AIB hosts; a site is listed under the host it runs on', 'このパソコン、登録したサーバー(接続の確認のみ)とほかの AIB ホスト。サイトは動いているホストの下に並びます', '이 컴퓨터, 등록한 서버(연결만 확인)와 다른 AIB 호스트; 사이트는 그 사이트가 있는 호스트 아래에 표시됩니다'],
    '● 在線': ['● Online', '● オンライン', '● 온라인'],
    '本機': ['This computer', 'このパソコン', '이 컴퓨터'],
    'Ez2 主機': ['Ez2 hosts', 'Ez2 ホスト', 'Ez2 호스트'],
    '還沒有': ['None yet', 'まだありません', '아직 없음'],
    '貼測試碼加一台': ['Paste a test code to add one', 'テストコードを貼って追加', '테스트 코드를 붙여 넣어 추가'],
    '檢查連線': ['Check connection', '接続を確認', '연결 확인'],
    '+ 新增一台主機': ['+ Add a host', '+ ホストを追加', '+ 호스트 추가'],
    '沒開「多帳號接力」:到「外掛」打開,才能登入多組帳號、到上限自動換下一組': ['"Multi-account relay" is off: turn it on under "Plugins" to sign in to several accounts and switch to the next one automatically at the limit', '「複数アカウントのリレー」がオフです。「プラグイン」でオンにすると、複数のアカウントでログインでき、上限で次のアカウントに自動で切り替わります', '"다중 계정 릴레이"가 꺼져 있습니다: "플러그인"에서 켜야 여러 계정으로 로그인하고 한도에 닿으면 다음 계정으로 자동 전환됩니다'],
    '先用哪個(到上限就換下一個)· 每週剩多少': ['Which goes first (the next one takes over at the limit) · left this week', '使う順番(上限で次へ)· 今週の残り', '사용 순서(한도에 닿으면 다음으로) · 이번 주 남은 양'],
    '沒量過': ['Not measured', '未計測', '측정 안 함'],
    '重綁': ['Re-link', '再連携', '다시 연결'],
    '緊急停用': ['Emergency stop', '緊急停止', '긴급 중지'],
    '+ 登入另一個帳號': ['+ Sign in to another account', '+ 別のアカウントでログイン', '+ 다른 계정으로 로그인'],
    '裝了哪些、開或關;關掉時它帶來的上方頁一起收': ['What is installed, on or off; turning one off also removes the top pages it added', '入っているもの、オン / オフ。オフにすると、それが加えた上部のページも一緒に消えます', '설치된 것과 켜기 / 끄기; 끄면 그것이 추가한 위쪽 페이지도 함께 사라집니다'],
    '已關閉': ['Off', 'オフ', '꺼짐'],
    '開著': ['On', 'オン', '켜짐'],
    '卡住提醒': ['Stuck alert', '停滞アラート', '멈춤 알림'],
    '剛剛升級': ['Just updated', 'アップデートしたばかり', '방금 업데이트함'],
    '正式版': ['Release', '正式版', '정식 버전'],
    '預覽版': ['Preview', 'プレビュー版', '미리보기 버전'],
    '升級': ['Update', 'アップデート', '업데이트'],
    '清理空間': ['Free up space', '空き容量の確保', '공간 정리'],
    '效能與溫度': ['Performance and temperature', 'パフォーマンスと温度', '성능과 온도'],
    '多帳號接力': ['Multi-account relay', '複数アカウントのリレー', '다중 계정 릴레이'],
    'AI 開發流程': ['AI dev flow', 'AI 開発フロー', 'AI 개발 흐름'],
    'AIB 主機': ['AIB hosts', 'AIB ホスト', 'AIB 호스트'],
    '清理空間:只列 AI 工具留下的舊版、下載快取與紀錄檔,你勾、你確認,才搬進 AIB 的垃圾桶(7 天後才真的刪)': ['Free up space: lists only old versions, download caches and logs left by AI tools; nothing moves to the AIB trash until you tick it and confirm (really deleted after 7 days)', '空き容量の確保:AI ツールが残した古いバージョン、ダウンロードキャッシュ、ログだけを並べます。あなたが選んで確認してから AIB のごみ箱へ移します(本当に消えるのは 7 日後)', '공간 정리: AI 도구가 남긴 옛 버전, 다운로드 캐시, 로그 파일만 보여 줍니다. 직접 고르고 확인해야 AIB 휴지통으로 옮깁니다(7일 뒤에 실제로 삭제)'],
    '效能與溫度:熱或記憶體吃緊時只降 AIB 自己開的程式的優先順序、太熱時暫不開新席;優化鈕列出要做的事,你確認才做': ['Performance and temperature: when it runs hot or memory is tight, only programs AIB started get a lower priority, and no new seats open while it is too hot; the optimize button lists what it will do and waits for your OK', 'パフォーマンスと温度:熱いときやメモリが足りないときは AIB が起動したプログラムの優先度だけを下げ、熱すぎる間は新しい席を開きません。最適化ボタンはやることを並べ、あなたが確認してから実行します', '성능과 온도: 뜨겁거나 메모리가 부족하면 AIB가 연 프로그램의 우선순위만 낮추고, 너무 뜨거우면 새 자리를 열지 않습니다; 최적화 버튼은 할 일을 보여 주고 확인해야 실행합니다'],
    '多帳號接力:同一家 AI 先登入好幾組帳號,一組用到上限,新開的席自動改用下一組;加、刪、排順序都要你確認': ['Multi-account relay: sign in to several accounts of the same AI; when one hits its limit, newly opened seats use the next one; adding, removing and reordering all need your OK', '複数アカウントのリレー:同じ AI に複数のアカウントでログインしておき、1 つが上限に達すると新しく開く席は次のアカウントを使います。追加・削除・並べ替えはあなたの確認が必要です', '다중 계정 릴레이: 같은 AI에 여러 계정으로 로그인해 두고, 한 계정이 한도에 닿으면 새로 여는 자리가 다음 계정을 씁니다; 추가, 삭제, 순서 변경은 모두 확인이 필요합니다'],
    '帶來:左欄「專案」的開發流程': ['Adds: the dev flow under "Projects" in the left column', '追加:左欄「プロジェクト」の開発フロー', '추가: 왼쪽 열 "프로젝트"의 개발 흐름'],
    '帶來:左欄「專案」的開發流程 · AI 開發流程:把一件事拆成小項目,AI 照規章一步一步做、交單、互審,你驗收': ['Adds: the dev flow under "Projects" in the left column · AI dev flow: splits a job into small items; the AIs follow the rules step by step, hand in, review each other, and you accept', '追加:左欄「プロジェクト」の開発フロー · AI 開発フロー:作業を小さな項目に分け、AI がルールどおり一歩ずつ進め、提出し、相互レビューし、あなたが受け入れます', '추가: 왼쪽 열 "프로젝트"의 개발 흐름 · AI 개발 흐름: 일을 작은 항목으로 나누고, AI가 규칙대로 한 단계씩 진행하고 제출하고 서로 검토하며, 당신이 승인합니다'],
    'AIB 主機:其他主機的 CPU、記憶體、空間、溫度與誰在用,只在你看著時才量;空間門檻與清理(先列給你看)': ['AIB hosts: CPU, memory, disk, temperature and who is using the other hosts, measured only while you are looking; disk thresholds and cleanup (listed for you first)', 'AIB ホスト:ほかのホストの CPU、メモリ、ディスク、温度とだれが使っているかを、見ている間だけ計測。ディスクのしきい値と整理(先に一覧を見せます)', 'AIB 호스트: 다른 호스트의 CPU, 메모리, 디스크, 온도와 사용 중인 사람을 보고 있을 때만 측정; 디스크 기준과 정리(먼저 목록을 보여 줌)'],
    '頭像右上角的小標:開不起來、撞到額度上限馬上亮;在做卻太久沒有輸出、等別席回覆太久,過了這個分鐘數才亮。': ['The small badge at the top right of an avatar lights up at once when a seat cannot start or hits its usage limit; when it is working but has had no output for too long, or has waited too long for another seat, it lights up after this many minutes.', 'アバター右上の小さなマーク:起動できない・利用上限に達したときはすぐ点灯。作業中なのに長く出力がない、ほかの席の返事を長く待っているときは、この分数を過ぎてから点灯します。', '아바타 오른쪽 위의 작은 표시: 시작하지 못하거나 사용 한도에 닿으면 바로 켜지고, 작업 중인데 너무 오래 출력이 없거나 다른 자리의 답을 너무 오래 기다리면 이 분이 지난 뒤 켜집니다.'],
    '幾分鐘沒有輸出、或等別席回覆多久,算卡住(分鐘)(5–240)': ['Minutes with no output, or waiting for another seat, before it counts as stuck (5–240)', '出力がない、またはほかの席を待つ時間が何分で止まっているとみなすか(分)(5–240)', '출력이 없거나 다른 자리를 기다린 지 몇 분이면 멈춘 것으로 볼지(분)(5–240)'],
    '幾分鐘沒有輸出、或等別席回覆多久,算卡住(分鐘)': ['Minutes with no output, or waiting for another seat, before it counts as stuck', '出力がない、またはほかの席を待つ時間が何分で止まっているとみなすか(分)', '출력이 없거나 다른 자리를 기다린 지 몇 분이면 멈춘 것으로 볼지(분)'],
    '改好了': ['Saved', '保存しました', '저장됨'],
    '回到預設': ['Reset to default', '既定に戻す', '기본값으로'],
    '+ 找更多外掛': ['+ Find more plugins', '+ プラグインを探す', '+ 플러그인 더 찾기'],
    '「畫面顏色」從設定頁搬過來,設定頁不再重複': ['"Screen colors" moved here from Settings and is no longer repeated there', '「画面の色」は設定ページからここへ移りました。設定ページにはもうありません', '"화면 색"은 설정 페이지에서 이곳으로 옮겼고 설정 페이지에는 더 이상 없습니다'],
    '畫面顏色': ['Screen colors', '画面の色', '화면 색'],
    '深色': ['Dark', 'ダーク', '어둡게'],
    '淺色': ['Light', 'ライト', '밝게'],
    '重點色': ['Accent color', 'アクセントカラー', '강조색'],
    '金(預設)': ['Gold (default)', 'ゴールド(既定)', '금색(기본)'],
    '字的大小': ['Text size', '文字の大きさ', '글자 크기'],
    '中(預設)': ['Medium (default)', '中(既定)', '중간(기본)'],
    '自訂字的大小(px)': ['Custom text size (px)', '文字の大きさを指定(px)', '글자 크기 직접 지정(px)'],
    '字的大小要是 11 到 22 的整數': ['Text size must be a whole number from 11 to 22', '文字の大きさは 11 から 22 までの整数にしてください', '글자 크기는 11에서 22 사이의 정수여야 합니다'],
    '字這麼大,可能會影響:': ['Text this large may affect:', 'この大きさだと、次に影響が出るかもしれません:', '글자가 이만큼 크면 다음에 영향이 있을 수 있습니다:'],
    '字這麼小,可能會:': ['Text this small may:', 'この小ささだと、次のようになるかもしれません:', '글자가 이만큼 작으면 다음과 같을 수 있습니다:'],
    '字比較小,有些地方可能不容易看清楚': ['be hard to read in some places', 'ところによって読みにくくなります', '어떤 곳에서는 읽기 어려울 수 있습니다'],
    '左欄要往下捲才看得到全部': ['The left column needs scrolling to show everything', '左の列は下へスクロールしないと全部見えません', '왼쪽 열을 아래로 스크롤해야 모두 보입니다'],
    '比較長的 AI 名字會被「…」截掉': ['Longer AI names are cut off with “…”', '長めの AI の名前は「…」で切れます', '긴 AI 이름은 “…”로 잘립니다'],
    '視窗比較小時,佈景面板也要往下捲': ['In a small window the theme panel needs scrolling too', 'ウィンドウが小さいと、テーマのパネルもスクロールが必要です', '창이 작으면 테마 패널도 스크롤해야 합니다'],
    '視窗比較小時,對話框上方的 AI 名字幾乎看不到': ['In a small window the AI name above the chat is barely visible', 'ウィンドウが小さいと、会話欄の上の AI の名前がほとんど見えません', '창이 작으면 대화창 위의 AI 이름이 거의 보이지 않습니다'],
    '「AI 在做什麼」下面的代號會擠在一起': ['The codes under “What the AIs are doing” crowd together', '「AI がしていること」の下のコードが詰まって並びます', '「AI가 하는 일」 아래의 코드가 서로 붙어 보입니다'],
    '回到預設大小': ['Back to default size', '既定の大きさに戻す', '기본 크기로 돌아가기'],
    '即將開放': ['Coming soon', '近日公開', '곧 제공'],
    '雙色與方向': ['Two colors and direction', '2 色と向き', '두 가지 색과 방향'],
    '律動': ['Motion', '動き', '움직임'],
    '開了的技能:你在 AIB 外自己開的 Claude 會照著做;AIB 開的 AI 下次開或重開時也會照做': ['Skills that are on: a Claude you open yourself outside AIB follows them; AIs opened by AIB follow them the next time they open or restart', 'オンのスキル:AIB の外で自分で開いた Claude はこれに従います。AIB が開いた AI は次に開くか再起動したときから従います', '켜진 스킬: AIB 밖에서 직접 연 Claude가 따릅니다; AIB가 연 AI는 다음에 열거나 다시 시작할 때부터 따릅니다'],
    '這台還沒有技能資料夾': ['This computer has no skills folder yet', 'このパソコンにはまだスキルのフォルダがありません', '이 컴퓨터에는 아직 스킬 폴더가 없습니다'],
    '+ 新增技能': ['+ Add a skill', '+ スキルを追加', '+ 스킬 추가'],
    '這台登記的倉;推分支、開 PR 用各倉自己的 GitHub 權杖(只存在這台的鑰匙圈)': ['Repositories registered on this computer; pushing branches and opening PRs uses the GitHub token of each repository (stored only in the keychain on this computer)', 'このパソコンに登録したリポジトリ。ブランチのプッシュと PR の作成には各リポジトリ専用の GitHub トークンを使います(このパソコンのキーチェーンにだけ保存)', '이 컴퓨터에 등록한 저장소; 브랜치 푸시와 PR 열기에는 저장소마다 따로 둔 GitHub 토큰을 씁니다(이 컴퓨터의 키체인에만 저장)'],
    '還沒有登記倉': ['No repositories registered yet', '登録したリポジトリはまだありません', '등록한 저장소가 아직 없습니다'],
    '帳號': ['Account', 'アカウント', '계정'],
    // r46 花錢上限確認窗的列名(aibd 的 shown;18992 加「家」)
    '家': ['Provider', '提供元', '제공사'],
    '上限': ['Cap', '上限', '한도'],
    '本月累計': ['This month so far', '今月の累計', '이번 달 누계'],
    '這台 gh 登入的帳號': ['The account gh is signed in with on this computer', 'このパソコンの gh でログインしているアカウント', '이 컴퓨터의 gh에 로그인한 계정'],
    '+ 連一個倉庫': ['+ Connect a repository', '+ リポジトリを接続', '+ 저장소 연결'],
    '新增語系': ['Add a language', '言語を追加', '언어 추가'],
    '選一個。下一步選用你的哪一個 AI 翻:在這台電腦上、用你自己的帳號和額度翻。翻好先給你看,你按「換上」才開始用。': ['Pick one. Next, choose which of your AIs translates it: on this computer, with your own account and quota. You see the result first, and it is used only after you press "Use it".', '1 つ選んでください。次に、どの AI で翻訳するかを選びます:このパソコンで、あなた自身のアカウントと利用枠で翻訳します。できあがりを先に見せ、「切り替える」を押してから使い始めます。', '하나를 고르세요. 다음에 어느 AI로 번역할지 고릅니다: 이 컴퓨터에서 당신의 계정과 한도로 번역합니다. 결과를 먼저 보여 주고, "적용"을 눌러야 쓰기 시작합니다.'],
    '用 AI 翻新語系': ['Translate a new language with AI', 'AI で新しい言語を翻訳', 'AI로 새 언어 번역'],
    '其他語系,自己打名字': ['Another language: type its name', 'ほかの言語(名前を入力)', '다른 언어, 이름 직접 입력'],
    '其他語系': ['Another language', 'ほかの言語', '다른 언어'],
    '一次設定好,一起開啟': ['Set up once, open together', '一度に設定して、まとめて開く', '한 번에 설정하고 함께 열기'],
    '已經帶入每位 AI 上次用的設定。點一下要改的格子就好。': ['The settings each AI used last time are already filled in. Click a cell to change it.', '各 AI が前回使った設定を入れてあります。変えたいマスをクリックするだけです。', '각 AI가 지난번에 쓴 설정을 이미 넣어 두었습니다. 바꿀 칸만 클릭하세요.'],
    '已解鎖,不用再按指紋': ['Unlocked; no fingerprint needed again', 'ロック解除済み。指紋はもう不要です', '잠금 해제됨, 지문을 다시 누를 필요 없음'],
    '再想一下': ['Let me think', 'もう少し考える', '좀 더 생각하기'],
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
    // 單席對話(b58db 12-17,Andy「這個翻譯再看一下那些要修」:5f2ea2701e 實走 en / ja 還是中文的):頂牌「數據與設定」、事件列、狀態字、輸入框提示
    '數據與設定': ['Stats & settings', 'データと設定', '통계와 설정'],
    '這一位的數據與設定': ['This AI\'s stats and settings', 'この AI のデータと設定', '이 AI의 통계와 설정'],
    '回共同對話': ['Back to group chat', 'みんなの会話に戻る', '공동 대화로 돌아가기'],
    '展開對話': ['Expand the chat', '会話を広げる', '대화 펼치기'],
    '展開下面的 AI': ['Show the AIs below', '下の AI を表示', '아래 AI 펼치기'],
    '最後一句': ['Last message', '最後のひとこと', '마지막 메시지'],
    '訊息': ['Messages', 'メッセージ', '메시지'],
    '在想…': ['Thinking…', '考え中…', '생각 중…'],
    '這一席還沒有輸出': ['No output from this seat yet', 'この席はまだ出力がありません', '이 자리는 아직 출력이 없습니다'],
    '沒在跑': ['Not running', '動いていません', '실행 안 함'],
    '在做': ['Working', '作業中', '작업 중'],
    '等回應': ['Waiting for a reply', '返信待ち', '응답 대기'],
    '用量': ['Usage', '使用量', '사용량'],
    '交接並清空': ['Hand off and clear', '引き継いでクリア', '인계 후 비우기'],
    '請這一席寫交接單;清空那一步要後端': ['Ask this seat to write a handoff; the clearing step needs the backend', 'この席に引き継ぎ書を書かせます。クリアの手順はバックエンドが必要です', '이 자리에 인계서를 쓰게 합니다. 비우기 단계는 백엔드가 필요합니다'],
    '■ 停止': ['■ Stop', '■ 停止', '■ 중지'],
    '再按一次停止': ['Press again to stop', 'もう一度押して停止', '한 번 더 눌러 중지'],
    '已再送一次;這一輪還沒結束的話,會排在它後面': ['Sent again; if this round hasn\'t finished, it waits behind it', 'もう一度送りました。この回がまだ終わっていなければ、その後ろに並びます', '다시 보냈습니다. 이번 차례가 아직 안 끝났으면 그 뒤에 줄을 섭니다'],
    '這一回合在跑 ·': ['This round is running ·', 'この回は実行中 ·', '이번 차례 실행 중 ·'],
    '從這一回合第一筆輸出算起': ['Counted from this round\'s first output', 'この回の最初の出力から数えています', '이번 차례 첫 출력부터 계산'],
    // 事件列的時間是另一個 <span class="tf">,文字節點只到「 · 」為止(12-17 測試機實走看到的形狀)
    '✓ 這一回合做完 ·': ['✓ Round done ·', '✓ この回は完了 ·', '✓ 이번 차례 완료 ·'],
    '✗ 這一回合出錯 ·': ['✗ This round hit an error ·', '✗ この回でエラー ·', '✗ 이번 차례 오류 ·'],
    '▶ 開始 ·': ['▶ Started ·', '▶ 開始 ·', '▶ 시작 ·'],
    // 主機面板與主機小窗(b58db 12-17,Andy r41 截圖 en / ja 還是中文):r40-host.js 有登記主機時的列、收回網站鑰匙;widgets/aib-host 滑過的卡與點開的面板。登記表單在 #over .sys,照規矩不換
    '連得上': ['Reachable', '接続できます', '연결됨'],
    '● 連得上': ['● Reachable', '● 接続できます', '● 연결됨'],
    '● 下一步:放鑰匙': ['● Next: put the key on it', '● 次:鍵を置く', '● 다음: 키 넣기'],
    '還沒檢查': ['Not checked yet', 'まだ確認していません', '아직 확인 안 함'],
    '✕ 連不上': ['✕ Can\'t connect', '✕ 接続できません', '✕ 연결 안 됨'],
    '連不上': ['Can\'t connect', '接続できません', '연결 안 됨'],
    '可用': ['Available', '使えます', '사용 가능'],
    '● 可用': ['● Available', '● 使えます', '● 사용 가능'],
    '✕ 過期了': ['✕ Expired', '✕ 期限切れ', '✕ 만료됨'],
    '收回網站鑰匙': ['Take back the site key', 'サイトの鍵を回収', '사이트 키 회수'],
    '收回': ['Take back', '回収', '회수'],
    '不收回': ['Don\'t take back', '回収しない', '회수 안 함'],
    '這台電腦': ['This computer', 'このコンピューター', '이 컴퓨터'],
    '伺服器(只檢查連線)': ['Server (connection check only)', 'サーバー(接続の確認のみ)', '서버(연결 확인만)'],
    '其他網站': ['Other sites', 'ほかのサイト', '다른 사이트'],
    '● 空': ['● Free', '● 空き', '● 비어 있음'],
    '● 有人在用': ['● In use', '● 使用中', '● 사용 중'],
    '✕ 離線': ['✕ Offline', '✕ オフライン', '✕ 오프라인'],
    '✕ 讀不到': ['✕ Can\'t read', '✕ 読めません', '✕ 읽을 수 없음'],
    '網站、用量、方案': ['Sites, usage, plan', 'サイト・使用量・プラン', '사이트, 사용량, 요금제'],
    '讀取中…': ['Loading…', '読み込み中…', '불러오는 중…'],
    '檢查中…': ['Checking…', '確認中…', '확인 중…'],
    '已複製': ['Copied', 'コピーしました', '복사됨'],
    '複製授權行(給 AI 夥伴)': ['Copy the authorization line (for an AI partner)', '許可行をコピー(AI パートナー用)', '권한 줄 복사(AI 파트너용)'],
    '請 AI 夥伴用開站簽核單把這台的授權行放上去(要你驗證),AI 不會自己連過去放。放好後按「檢查連線」': ['Ask an AI partner to put this host\'s authorization line on it with a site sign-off sheet (you verify); the AI won\'t connect and put it there by itself. Then press "Check connection"', 'AI パートナーにサイト承認シートでこのホストの許可行を置いてもらいます(あなたが確認)。AI が自分で接続して置くことはありません。置いたら「接続を確認」を押してください', 'AI 파트너에게 사이트 승인서로 이 호스트의 권한 줄을 넣게 하세요(본인 확인). AI가 스스로 접속해 넣지는 않습니다. 넣은 뒤 "연결 확인"을 누르세요'],
    '請 AI 夥伴用開站簽核單把這台的授權行放上去(要你驗證),AI 不會自己連過去放。放好後按「檢查連線」;沒填限定來源:這一行不限從哪裡連進來,但仍只准跑「檢查連線」那一個指令': ['Ask an AI partner to put this host\'s authorization line on it with a site sign-off sheet (you verify); the AI won\'t connect and put it there by itself. Then press "Check connection". No source limit was set: this line accepts connections from anywhere, but still only allows the one "Check connection" command', 'AI パートナーにサイト承認シートでこのホストの許可行を置いてもらいます(あなたが確認)。AI が自分で接続して置くことはありません。置いたら「接続を確認」を押してください。接続元を限定していないため、この行はどこからでも接続できますが、実行できるのは「接続を確認」の 1 つだけです', 'AI 파트너에게 사이트 승인서로 이 호스트의 권한 줄을 넣게 하세요(본인 확인). AI가 스스로 접속해 넣지는 않습니다. 넣은 뒤 "연결 확인"을 누르세요. 접속 출처를 제한하지 않아 어디서든 접속할 수 있지만, 실행할 수 있는 것은 "연결 확인" 하나뿐입니다'],
    '找不到這台(可能別的分頁拿掉了)': ['Can\'t find this host (another tab may have removed it)', 'このホストが見つかりません(ほかのタブで外した可能性があります)', '이 호스트를 찾을 수 없습니다(다른 탭에서 뺐을 수 있음)'],
    '那台的夥伴登入行拿不掉;這台先別再交給別人,重按一次「收回」': ['The partner login line on that host could not be removed; don\'t hand this host to anyone else yet, and press "Take back" again', 'そのホストのパートナー用ログイン行を外せませんでした。まだほかの人に渡さず、もう一度「回収」を押してください', '그 호스트의 파트너 로그인 줄을 뺄 수 없었습니다. 아직 다른 사람에게 넘기지 말고 "회수"를 다시 누르세요'],
    '這個網站找不到它的跳板主機,沒有動它': ['This site\'s jump host can\'t be found, so nothing was changed', 'このサイトの踏み台ホストが見つからないため、何も変えていません', '이 사이트의 점프 호스트를 찾을 수 없어 아무것도 바꾸지 않았습니다'],
    '等本人確認的這段時間這台的紀錄變了,沒有動它;重按一次「收回」': ['The host\'s record changed while waiting for your confirmation, so nothing was changed; press "Take back" again', '本人確認を待つ間にこのホストの記録が変わったため、何も変えていません。もう一度「回収」を押してください', '본인 확인을 기다리는 동안 이 호스트의 기록이 바뀌어 아무것도 바꾸지 않았습니다. "회수"를 다시 누르세요'],
    '這台或它的跳板沒有釘住主機金鑰,沒有動它': ['This host or its jump host has no pinned host key, so nothing was changed', 'このホストか踏み台のホスト鍵が固定されていないため、何も変えていません', '이 호스트나 점프 호스트의 호스트 키가 고정되지 않아 아무것도 바꾸지 않았습니다'],
    '這台正在跑指令,先等跑完或收席再收回': ['This host is running a command; wait for it to finish or close the seat, then take it back', 'このホストはコマンド実行中です。終わるか席を閉じてから回収してください', '이 호스트에서 명령이 실행 중입니다. 끝나거나 자리를 닫은 뒤 회수하세요'],
    'AIB 這裡沒有夥伴鑰匙,沒有東西可收回': ['AIB has no partner key here, so there is nothing to take back', 'AIB にはパートナー鍵がないため、回収するものはありません', 'AIB에 파트너 키가 없어 회수할 것이 없습니다'],
    '這版 ssh 的回應認不得,沒有動那台(用它的席已拿掉);要收乾淨請用開站工具刪站': ['This ssh version\'s reply wasn\'t recognized, so that host was not changed (the seats using it were removed); to clean up fully, delete the site with the site tool', 'この ssh の応答を認識できないため、そのホストは変えていません(使っていた席は外しました)。完全に片付けるにはサイトツールでサイトを削除してください', '이 ssh 응답을 알아볼 수 없어 그 호스트는 바꾸지 않았습니다(쓰던 자리는 뺐습니다). 깨끗이 정리하려면 사이트 도구로 사이트를 삭제하세요'],
    '連不進去,但沒能確認是不是收回生效,紀錄先留著;要收乾淨請用開站工具刪站(用它的席已拿掉)': ['Can\'t connect any more, but it couldn\'t be confirmed that the take-back worked, so the record stays; to clean up fully, delete the site with the site tool (the seats using it were removed)', '接続できなくなりましたが、回収が効いたかは確認できないため記録は残します。完全に片付けるにはサイトツールでサイトを削除してください(使っていた席は外しました)', '접속은 안 되지만 회수가 적용됐는지 확인하지 못해 기록은 남겨 둡니다. 깨끗이 정리하려면 사이트 도구로 사이트를 삭제하세요(쓰던 자리는 뺐습니다)'],
    '拿掉之後這把鑰匙還開得了門,紀錄先留著;請用開站工具刪站(用它的席已拿掉)': ['After removal this key still gets in, so the record stays; delete the site with the site tool (the seats using it were removed)', '外したあともこの鍵で入れるため、記録は残します。サイトツールでサイトを削除してください(使っていた席は外しました)', '뺀 뒤에도 이 키로 들어갈 수 있어 기록은 남겨 둡니다. 사이트 도구로 사이트를 삭제하세요(쓰던 자리는 뺐습니다)'],
    '送出的內容不對,重新讀過再收回': ['What was sent was not right; reload and take it back again', '送った内容が正しくありません。読み直してから回収してください', '보낸 내용이 올바르지 않습니다. 다시 읽은 뒤 회수하세요'],
    'AIB 讀不到已交出的主機清單': ['AIB can\'t read the list of handed-out hosts', 'AIB は渡したホストの一覧を読めません', 'AIB가 넘겨준 호스트 목록을 읽지 못합니다'],
    '測試機': ['Test machine', 'テスト機', '테스트 머신'],
    '登記的主機': ['Registered host', '登録したホスト', '등록한 호스트'],
    '連得到': ['Reachable', '接続できます', '연결됨'],
    '連得到 · 閒著': ['Reachable · idle', '接続できます · 空き', '연결됨 · 쉬는 중'],
    '連得到 · 在做事': ['Reachable · working', '接続できます · 作業中', '연결됨 · 작업 중'],
    '空間偏少': ['Low on disk space', 'ディスクの空きが少ない', '디스크 공간 부족'],
    '等第一筆讀數': ['Waiting for the first reading', '最初の値を待っています', '첫 측정값 대기'],
    '沒有讀這台': ['This host was not read', 'このホストは読んでいません', '이 호스트는 읽지 않았습니다'],
    '● 沒有讀這台': ['● This host was not read', '● このホストは読んでいません', '● 이 호스트는 읽지 않았습니다'],
    '這一版還不讀': ['Not read in this version yet', 'この版ではまだ読みません', '이 버전에서는 아직 읽지 않음'],
    '● 連得到': ['● Reachable', '● 接続できます', '● 연결됨'],
    '● 連不上': ['● Can\'t connect', '● 接続できません', '● 연결 안 됨'],
    '● 空間偏少': ['● Low on disk space', '● ディスクの空きが少ない', '● 디스크 공간 부족'],
    '● 等第一筆讀數': ['● Waiting for the first reading', '● 最初の値を待っています', '● 첫 측정값 대기'],
    '● 這一版還不讀': ['● Not read in this version yet', '● この版ではまだ読みません', '● 이 버전에서는 아직 읽지 않음'],
    '(連線慢)': ['(slow connection)', '(接続が遅い)', '(연결 느림)'],
    '閒著': ['Idle', '空き', '쉬는 중'],
    '沒降速': ['Not throttled', '減速なし', '감속 없음'],
    '溫度': ['Temp', '温度', '온도'],
    '狀態': ['Status', '状態', '상태'],
    '現在在做': ['Doing now', 'いまの作業', '지금 하는 일'],
    '佔最多空間的': ['Using the most space', '容量を多く使っているもの', '공간을 가장 많이 쓰는 것'],
    '空間低於門檻時': ['When free space is below the threshold', '空きがしきい値を下回ったとき', '여유 공간이 기준보다 적을 때'],
    '(所有主機共用一份)': ['(one setting for all hosts)', '(すべてのホストで共通)', '(모든 호스트 공통)'],
    'Ez2 主機只看狀態': ['Ez2 hosts show status only', 'Ez2 ホストは状態のみ', 'Ez2 호스트는 상태만 표시'],
    'Ez2 主機只看狀態 · 點一下看細節': ['Ez2 hosts show status only · click for details', 'Ez2 ホストは状態のみ · クリックで詳細', 'Ez2 호스트는 상태만 표시 · 클릭하면 자세히'],
    '點一下看細節與空間設定': ['Click for details and disk settings', 'クリックで詳細とディスク設定', '클릭하면 자세한 내용과 디스크 설정'],
    '剩不到': ['Below', '残りが', '남은 공간'],
    'G 時:': ['G free:', 'G 未満のとき:', 'G 미만일 때:'],
    '門檻(G)': ['Threshold (G)', 'しきい値(G)', '기준(G)'],
    '低於門檻時': ['When below the threshold', 'しきい値を下回ったとき', '기준보다 적을 때'],
    '提醒我': ['Remind me', '知らせる', '알려 주기'],
    '不開新的編譯 / 測試': ['Don\'t start new builds / tests', '新しいビルド / テストを始めない', '새 빌드 / 테스트 시작 안 함'],
    '自動清理安全可清的(要本人驗證)': ['Clean up what is safe to clean automatically (you verify)', '安全に消せるものを自動で片付ける(本人確認あり)', '안전하게 지울 수 있는 것을 자동 정리(본인 확인)'],
    '不管選哪一個，低於門檻時都會提醒你;「不開新的編譯 / 測試」和「自動清理」是再多做的事。': ['Whichever you pick, you are reminded below the threshold; "Don\'t start new builds / tests" and "Clean up automatically" do more on top.', 'どれを選んでも、しきい値を下回ると知らせます。「新しいビルド / テストを始めない」と「自動で片付ける」はそれに加えて行うことです。', '무엇을 고르든 기준보다 적으면 알려 줍니다. "새 빌드 / 테스트 시작 안 함"과 "자동 정리"는 그 위에 더 하는 일입니다.'],
    '立刻清理安全可清的…': ['Clean up what is safe now…', '安全に消せるものを今すぐ片付ける…', '안전하게 지울 수 있는 것 지금 정리…'],
    '存設定': ['Save settings', '設定を保存', '설정 저장'],
    '會刪這些(你的檔案、對話紀錄、帳號資料都不碰;正在用的跳過):': ['This would delete (your files, chat history and account data are never touched; anything in use is skipped):', '次を削除します(あなたのファイル・会話の記録・アカウント情報には触れません。使用中のものは飛ばします):', '다음을 지웁니다(내 파일, 대화 기록, 계정 정보는 건드리지 않고 사용 중인 것은 건너뜀):'],
    '沒有可清的': ['Nothing to clean', '片付けられるものはありません', '정리할 것이 없습니다'],
    '真的刪還沒接上(送審中),現在只列出': ['Real deletion is not wired up yet (in review); for now it only lists', '実際の削除はまだつながっていません(審査中)。今は一覧だけです', '실제 삭제는 아직 연결되지 않았습니다(검토 중). 지금은 목록만 보여 줍니다'],
    '這個功能還沒接上': ['This feature is not wired up yet', 'この機能はまだつながっていません', '이 기능은 아직 연결되지 않았습니다'],
    '你按了取消，所以什麼都沒改': ['You pressed Cancel, so nothing changed', 'キャンセルを押したので、何も変えていません', '취소를 눌러 아무것도 바꾸지 않았습니다'],
    '驗證窗按了拒絕，所以什麼都沒改': ['The verification window was declined, so nothing changed', '確認ウィンドウで拒否したので、何も変えていません', '확인 창에서 거부해 아무것도 바꾸지 않았습니다'],
    '時間到了，所以什麼都沒改': ['Time ran out, so nothing changed', '時間切れのため、何も変えていません', '시간이 다 되어 아무것도 바꾸지 않았습니다'],
    '跟原本一樣，沒有改': ['Same as before, nothing changed', '元と同じなので、変えていません', '원래와 같아 바꾸지 않았습니다'],
    '已經有一個在列了，等它列完再按': ['One list is already being made; wait for it, then press again', 'すでに一覧を作成中です。終わってから押してください', '이미 목록을 만드는 중입니다. 끝난 뒤 누르세요'],
    '存好了,所有主機都照這個': ['Saved; all hosts use this now', '保存しました。すべてのホストがこの設定になります', '저장했습니다. 모든 호스트가 이 설정을 따릅니다'],
    // 複製鈕與行事曆膠囊的說明(b58db 12-17,Andy r41 截圖 en / ja:「複製」照中文;日期的星期改在 r40-widgets.js 跟 <html lang>)
    '複製': ['Copy', 'コピー', '복사'],
    '複製原文': ['Copy the original text', '原文をコピー', '원문 복사'],
    '已選取,按 ⌘C': ['Selected, press ⌘C', '選択しました。⌘C を押してください', '선택됨, ⌘C 누르기'],
    '已選取,按 Ctrl+C': ['Selected, press Ctrl+C', '選択しました。Ctrl+C を押してください', '선택됨, Ctrl+C 누르기'],
    '點開看萬年行事曆與排程': ['Open the calendar and schedule', '開いてカレンダーと予定を見る', '열어서 달력과 일정 보기'],
    // 每輪用量滑過的說明(b58db 12-17,Andy「🎫 這一個沒有說明到是什麼」):ws.js tuHtml 逐行過 r40i18n.t(多行的 title 整句比不到,所以一行一行換)
    '🔮 = 用 AIB 算力': ['🔮 = paid with AIB compute', '🔮 = AIB の計算資源を使用', '🔮 = AIB 연산 자원 사용'],
    'AIB 算力': ['AIB compute', 'AIB の計算資源', 'AIB 연산 자원'],
    '原本的登入': ['original sign-in', '元のログイン', '원래 로그인'],
    '本機估算': ['estimated on this computer', 'このコンピューターでの見積もり', '이 컴퓨터에서 추정'],
    '✨ 這一輪新算的(輸入 + 輸出 + 快取寫)· ⚡ 從快取讀回來的(快取讀)': ['✨ newly computed this round (input + output + cache write) · ⚡ read back from cache (cache read)', '✨ この回で新しく計算した分(入力 + 出力 + キャッシュ書き込み)· ⚡ キャッシュから読んだ分(キャッシュ読み込み)', '✨ 이번 차례에 새로 계산한 양(입력 + 출력 + 캐시 쓰기) · ⚡ 캐시에서 읽은 양(캐시 읽기)'],
    '✨ 這一輪新算的(合計扣掉其中快取)· ⚡ 從快取讀回來的': ['✨ newly computed this round (total minus the cached part) · ⚡ read back from cache', '✨ この回で新しく計算した分(合計からキャッシュ分を引いたもの)· ⚡ キャッシュから読んだ分', '✨ 이번 차례에 새로 계산한 양(합계에서 캐시분 제외) · ⚡ 캐시에서 읽은 양'],
    // 左欄席在排隊(b58db 12-17,aeb5c 提:排隊時寫成閒置中;r40-split S35e)
    '排隊中': ['Queued', '順番待ち', '대기 중'],
    // Token 消耗曲線(b58db 12-17,Andy 要算力動畫曲線):沒資料時的說明
    '這版 AIB 還沒有每小時用量': ['This AIB version has no hourly usage yet', 'この版の AIB には 1 時間ごとの使用量がまだありません', '이 버전의 AIB에는 아직 시간별 사용량이 없습니다'],
    '— 這版 AIB 還沒有每小時用量': ['— This AIB version has no hourly usage yet', '— この版の AIB には 1 時間ごとの使用量がまだありません', '— 이 버전의 AIB에는 아직 시간별 사용량이 없습니다'],
    '讀不到用量': ['Couldn\'t read usage', '使用量を読めません', '사용량을 읽을 수 없음'],
    // 席位「數據與設定」Token 消耗(b58db 12-17 r42,測試機 en / ja 實走還是中文):開席以來、輸出 / 新輸入 / 重讀、每小時、紀錄表頭;數字本身由 shell.js big4 照頁面語言寫
    'Token 紀錄': ['Token log', 'Token 記録', 'Token 기록'],
    '時間': ['Time', '時刻', '시간'],
    '花掉': ['Used', '消費', '사용'],
    '輸出': ['Output', '出力', '출력'],
    '新輸入': ['New input', '新規入力', '새 입력'],
    '重讀': ['Re-read', '再読込', '다시 읽기'],
    '回覆': ['Replies', '返信', '답변'],
    '沒有用': ['None used', '使用なし', '사용 없음'],
    // 席位設定窗「更多」(b58db 12-17,Andy「按鈕太複雜了」)
    '更多': ['More', 'その他', '더 보기'],
    // 上方 AI 頁的狀態(b58db 12-17 r42,aeb5c N:排隊中另外寫;順手補「· 共 n 席」那幾句原本沒換)
    '目前沒有 AI 使用中': ['No AI in use now', '今は使用中の AI はありません', '지금 사용 중인 AI 없음'],
    // 設定窗「AI 品牌」選單(b58db 12-17,Andy 要的 AI 品牌那一格):還沒登入的那一家
    '這台還沒登入': ['Not signed in on this computer', 'このパソコンではまだログインしていません', '이 컴퓨터에서 아직 로그인하지 않음'],
    // 右上鎖定鈕:有在動時寫的那句(b58db 12-17 r43 N1,aeb5c VERIFY-r42-86911aa61f:en 還是中文)
    '使用中,不倒數': ['In use, no countdown', '使用中、カウントなし', '사용 중, 카운트다운 없음'],
    // r44 問答鈕與小卡(b58db 12-17,r40-qa-btn.js;問答原文、檔名、網址、別站標題不翻)
    '問答': ['Q&A', 'Q&A', 'Q&A'],
    '這版 AIB 還不能記問答': ['This AIB version cannot keep Q&A yet', 'この AIB ではまだ Q&A を記録できません', '이 AIB 버전은 아직 Q&A를 기록할 수 없습니다'],
    '真人問題和對應的回答，一問一答配成一對': ['Your questions and the answers to them, kept in pairs', 'あなたの質問とその回答を、1 問 1 答でまとめます', '내 질문과 그에 대한 답을 한 쌍씩 묶어 둡니다'],
    '點開看大圖': ['Open full size', '大きく表示', '크게 보기'],
    '不在可看的資料夾，只列路徑': ['Outside the folders AIB shows; path only', '表示できるフォルダの外なので、パスだけです', '볼 수 있는 폴더 밖이라 경로만 표시'],
    '抓預覽中…': ['Fetching preview…', 'プレビュー取得中…', '미리보기 가져오는 중…'],
    '網址太長，不抓預覽': ['Address too long; no preview', 'アドレスが長すぎるためプレビューしません', '주소가 너무 길어 미리보기 안 함'],
    '連結預覽沒開(設定裡可以開)': ['Link previews are off (turn on in Settings)', 'リンクのプレビューはオフです(設定でオンにできます)', '링크 미리보기가 꺼져 있습니다(설정에서 켤 수 있음)'],
    '不是公開網站': ['Not a public site', '公開サイトではありません', '공개 사이트가 아닙니다'],
    '對方太久沒回': ['The site took too long', '相手の応答が遅すぎます', '상대 사이트 응답이 너무 늦음'],
    '網頁太大': ['The page is too large', 'ページが大きすぎます', '페이지가 너무 큼'],
    '不是網頁': ['Not a web page', 'ウェブページではありません', '웹 페이지가 아님'],
    '這一對已經抓滿 3 個': ['This pair already has 3 previews', 'このペアはすでに 3 件取得済みです', '이 쌍은 이미 3개를 가져왔습니다'],
    '(圖片)': ['(picture)', '(画像)', '(이미지)'],
    '這一問看起來含密碼或權杖，沒有存': ['This question looked like it held a password or token, so it was not kept', 'この質問はパスワードやトークンを含むように見えたため、保存していません', '이 질문은 비밀번호나 토큰을 포함한 것 같아 저장하지 않았습니다'],
    // r44 AI 的成品小卡(b58db 12-17,Andy 20:0x;r40-arts.js;檔名、路徑、檔案內容不翻)
    '複製路徑': ['Copy path', 'パスをコピー', '경로 복사'],
    '這版 AIB 還不能預覽檔案': ['This AIB version cannot preview files yet', 'この AIB ではまだファイルをプレビューできません', '이 AIB 버전은 아직 파일을 미리 볼 수 없습니다'],
    // r46「讀檔」那一列的「看這張圖」與 aibd 不給看的原因(r40-arts.js WHY)
    '看這張圖': ['View this picture', 'この画像を見る', '이 그림 보기'],
    '看到的是這個檔現在的樣子,不一定和當時讀的一樣': ['Shows the file as it is now; it may differ from what was read then', '表示されるのは現在のファイルです。読んだ時と同じとは限りません', '지금 파일의 모습입니다. 읽었을 때와 다를 수 있습니다'],
    '這個檔不在共用資料夾，不能在這裡看': ['This file is not in the shared folder, so it cannot be viewed here', 'このファイルは共有フォルダーにないため、ここでは見られません', '이 파일은 공유 폴더에 없어 여기서 볼 수 없습니다'],
    '這種檔不能在這裡看': ['This kind of file cannot be viewed here', 'この種類のファイルはここでは見られません', '이 종류의 파일은 여기서 볼 수 없습니다'],
    '這個檔是捷徑或不是一般的檔，不能在這裡看': ['This is a link or not a regular file, so it cannot be viewed here', 'リンクまたは通常のファイルではないため、ここでは見られません', '링크이거나 일반 파일이 아니어서 여기서 볼 수 없습니다'],
    '這個檔的內容不是圖片': ['The content of this file is not a picture', 'このファイルの中身は画像ではありません', '이 파일의 내용은 그림이 아닙니다'],
    '這張圖的內容有問題，沒有顯示': ['Something is wrong with this picture, so it is not shown', 'この画像の内容に問題があるため、表示していません', '이 그림의 내용에 문제가 있어 표시하지 않았습니다'],
    '這個檔已經不在了': ['This file is gone', 'このファイルはもうありません', '이 파일은 이제 없습니다'],
    '檔案太大，不能在這裡預覽': ['The file is too large to preview here', 'ファイルが大きすぎてここではプレビューできません', '파일이 너무 커서 여기서 미리 볼 수 없습니다'],
    '這個檔不能在這裡預覽': ['This file cannot be previewed here', 'このファイルはここではプレビューできません', '이 파일은 여기서 미리 볼 수 없습니다'],
    '點了打開這一段、捲到成品': ['Opens this part and scrolls to the results', 'この区切りを開いて成果物まで移動します', '이 구간을 열고 결과물로 이동합니다'],
    // r44 成品預覽:網頁先顯示原始碼(b58db 12-17)
    '這裡先顯示網頁的原始碼': ['Showing the page source here for now', 'ここでは今はページのソースを表示します', '여기서는 지금 페이지 소스를 표시합니다'],
    // r44 成品預覽(b58db 12-17,對齊 18992 file_view)
    '這個檔看起來含密碼或權杖，沒有顯示': ['This file looked like it held a password or token, so it is not shown', 'このファイルはパスワードやトークンを含むように見えたため、表示しません', '이 파일은 비밀번호나 토큰을 포함한 것 같아 표시하지 않습니다'],
    '只顯示前 256 KB': ['Showing the first 256 KB only', '最初の 256 KB だけ表示しています', '처음 256 KB만 표시합니다'],
    '網頁還不能在這裡預覽': ['Web pages cannot be previewed here yet', 'ウェブページはまだここでプレビューできません', '웹 페이지는 아직 여기서 미리 볼 수 없습니다'],
    // r44 左欄收合、先不提醒、封存停著的席(b58db 12-17,Andy 18:1x;r40-stop.js、r40-split S36b)
    '停著': ['Stopped', '停止中', '멈춤'],
    '停著的 AI': ['Stopped AIs', '停止中の AI', '멈춘 AI'],
    '收合共同對話': ['Collapse group chat', 'グループ会話をたたむ', '그룹 대화 접기'],
    '展開共同對話': ['Expand group chat', 'グループ会話を開く', '그룹 대화 펼치기'],
    '收合停著的 AI': ['Collapse stopped AIs', '停止中の AI をたたむ', '멈춘 AI 접기'],
    '展開停著的 AI': ['Expand stopped AIs', '停止中の AI を開く', '멈춘 AI 펼치기'],
    '先不提醒:有新的一席停下來才再展開': ['Not now: opens again only when another seat stops', '今は通知しない:別の席が止まったときだけ再び開きます', '지금은 알리지 않음: 다른 자리가 멈출 때만 다시 펼칩니다'],
    '這版 AIB 還不能記住收合，重整後會展開': ['This AIB version cannot remember this; it opens again after a reload', 'この AIB ではまだ覚えられません。再読み込みすると開きます', '이 AIB 버전은 아직 기억하지 못합니다. 새로고침하면 다시 펼쳐집니다'],
    '封存': ['Archive', 'アーカイブ', '보관'],
    '確定封存?': ['Archive it?', 'アーカイブしますか?', '보관할까요?'],
    '封存中…': ['Archiving…', 'アーカイブ中…', '보관 중…'],
    '已封存': ['Archived', 'アーカイブ済み', '보관됨'],
    '收進封存:不刪資料，在 AI 頁找得回來;刪除只能在封存之後': ['Archive: nothing is deleted and it can be found on the AI page; deleting is only possible after archiving', 'アーカイブ:データは消さず、AI ページで戻せます。削除はアーカイブの後だけです', '보관: 데이터는 지우지 않고 AI 페이지에서 되찾을 수 있습니다. 삭제는 보관한 뒤에만 가능합니다'],
    // 對話框接上一段 session(b58db 12-17 r44,9ad07 急件 Andy「對話記錄全部消失」):往上捲的鈕、段與段之間的分隔線
    '讀上一段對話': ['Load the earlier conversation', '前の会話を読み込む', '이전 대화 불러오기'],
    '── 換版接回 ──': ['── Back after an update ──', '── 更新後に再開 ──', '── 업데이트 후 다시 연결 ──'],
    '── 開了新的一段 ──': ['── A new part began ──', '── 新しい区切りを開始 ──', '── 새 구간 시작 ──'],
    // r45 指令跟 CLI 一樣(b58db 12-17,r40-cmd.js;模型名、id、指令名不翻)
    '● 現在用的': ['● In use now', '● 使用中', '● 지금 사용 중'],
    '● 現在用的(預設)': ['● In use now (default)', '● 使用中(既定)', '● 지금 사용 중(기본)'], // 預覽 8 C6:沒指定模型的席,預設實際用的那一版
    '這個帳號不能用': ['Not available on this account', 'このアカウントでは使えません', '이 계정에서는 사용할 수 없음'],
    // r45 /model 選單標題與按鍵說明(b58db 12-17)
    '換模型': ['Switch model', 'モデルを切り替え', '모델 바꾸기'],
    '↑↓ 選 · Enter 確定 · Esc 關': ['↑↓ choose · Enter confirm · Esc close', '↑↓ 選択 · Enter 決定 · Esc 閉じる', '↑↓ 선택 · Enter 확인 · Esc 닫기'],
    // 截圖標註窗的工具(b58db 12-17 r45,DESIGN-shot-editor §1 / §3;原本沒翻)
    '▭ 框': ['▭ Box', '▭ 枠', '▭ 상자'],
    '◯ 圈': ['◯ Circle', '◯ 円', '◯ 원'],
    '➚ 箭頭': ['➚ Arrow', '➚ 矢印', '➚ 화살표'],
    '🔍 放大鏡': ['🔍 Magnifier', '🔍 拡大鏡', '🔍 돋보기'],
    '▦ 馬賽克': ['▦ Mosaic', '▦ モザイク', '▦ 모자이크'],
    'T 文字': ['T Text', 'T 文字', 'T 텍스트'],
    '✂ 裁切': ['✂ Crop', '✂ 切り抜き', '✂ 자르기'],
    // 截圖標註窗:號碼標記(b58db 12-17 r45,§4-1)
    '① 號碼': ['① Number', '① 番号', '① 번호'],
    // 截完跳的選單(b58db 12-17 r45,DESIGN-shot-editor §2)
    '📸 已放入對話': ['📸 Added to the chat', '📸 会話に追加しました', '📸 대화에 넣었습니다'],
    '✏️ 標註後送': ['✏️ Mark up, then send', '✏️ 注釈してから送る', '✏️ 주석 후 보내기'],
    '🎨 進入設計': ['🎨 Open in design', '🎨 デザインで開く', '🎨 디자인으로 열기'],
    '⧉ 複製圖': ['⧉ Copy image', '⧉ 画像をコピー', '⧉ 이미지 복사'],
    '已複製這張截圖(還在對話的附件裡)': ['Screenshot copied (it is still attached to the chat)', 'スクリーンショットをコピーしました(会話の添付にも残っています)', '스크린샷을 복사했습니다(대화 첨부에도 남아 있음)'],
    '複製沒成功;截圖還在對話的附件裡': ['Copy failed; the screenshot is still attached to the chat', 'コピーできませんでした。スクリーンショットは会話の添付に残っています', '복사하지 못했습니다. 스크린샷은 대화 첨부에 남아 있습니다'],
    // 截圖標註窗:選取工具(b58db 12-17 r45,§3 畫好的可以改)
    '↖ 選取': ['↖ Select', '↖ 選択', '↖ 선택'],
    // 截完 → 進入設計(b58db 12-17 r45;18992 design_put,afb95 L1)
    '🎨 存成設計稿?': ['🎨 Save as a design?', '🎨 デザインとして保存しますか?', '🎨 디자인으로 저장할까요?'],
    '存進設計夾後，所有 AI 都讀得到;要遮的先按「✏️ 標註後送」蓋好再存': ['Once saved to the design folder, every AI can read it. Cover anything private with "✏️ Mark up, then send" first', 'デザインフォルダに保存すると、すべての AI が読めます。隠したい部分は先に「✏️ 注釈してから送る」で隠してください', '디자인 폴더에 저장하면 모든 AI가 읽을 수 있습니다. 가릴 부분은 먼저 「✏️ 주석 후 보내기」로 가리세요'],
    '確定存': ['Save', '保存する', '저장'],
    // 截圖標註：選到時的編輯列(b58db 12-17 r45,§6)
    '細線': ['Thin', '細線', '가는 선'], '中線': ['Medium', '中線', '중간 선'], '字小一點': ['Smaller text', '文字を小さく', '글자 작게'], '字大一點': ['Larger text', '文字を大きく', '글자 크게'], '編輯這一筆': ['Edit this mark', 'この注釈を編集', '이 표시 편집'],
    '粗線': ['Thick', '太線', '굵은 선'],
    '改字': ['Edit text', '文字を変更', '글자 수정'],
    '⧉ 再一個': ['⧉ Duplicate', '⧉ 複製', '⧉ 하나 더'],
    '🗑 刪掉': ['🗑 Delete', '🗑 削除', '🗑 삭제'],
    // 截圖標註：馬賽克被搬走 / 刪掉的提醒(b58db 12-17 r45)
    '這塊不再遮住了(⌘Z 可以放回去)': ['This area is no longer covered (⌘Z puts it back)', 'この部分はもう隠れていません(⌘Z で戻せます)', '이 부분은 더 이상 가려지지 않습니다(⌘Z로 되돌릴 수 있음)'],
    // 撞上限自動換帳號的倒數卡與對話行(r40-relay.js,b58db 12-17 r45;9ad07 q_c7e4a4cd)
    '現在就換': ['Switch now', '今すぐ切り替え', '지금 전환'],
    '這次不換': ['Not this time', '今回は切り替えない', '이번엔 전환 안 함'],
    '逐位看': ['Show each', '一つずつ見る', '하나씩 보기'],
    '全部這次不換': ['None this time', '今回はすべて切り替えない', '이번엔 모두 전환 안 함'],
    '換帳號中…': ['Switching account…', 'アカウント切り替え中…', '계정 전환 중…'],
    '還沒換好': ['Not switched yet', 'まだ切り替わっていません', '아직 전환되지 않음'],
    '知道了': ['Got it', 'わかりました', '확인'],
    '改成現在換': ['Switch now instead', '今すぐ切り替えに変更', '지금 전환으로 변경'],
    '這位 AI': ['This AI', 'この AI', '이 AI'],
    '自動換帳號': ['Automatic account switch', 'アカウント自動切り替え', '계정 자동 전환'],
    '帳號額度用完了': ['account limit reached', 'アカウントの上限に達しました', '계정 한도 도달'],
    '這一輪撞到上限': ['this turn hit the limit', 'このターンで上限に達しました', '이번 턴에서 한도 도달'],
    '這版 AIB 還不能在這裡改，時間到會自動換': ['This AIB version can’t change it here; it switches automatically when time is up', 'この AIB ではここで変更できません。時間になると自動で切り替わります', '이 AIB 버전에서는 여기서 바꿀 수 없습니다. 시간이 되면 자동으로 전환됩니다'],
    '已改成現在換，換好了會在這裡寫一行': ['Changed to switch now; a line appears here once it’s done', '今すぐ切り替えに変更しました。切り替わったらここに 1 行出ます', '지금 전환으로 바꿨습니다. 전환되면 여기에 한 줄이 표시됩니다'],
    '這一席的倒數已經結束了': ['This seat’s countdown has already ended', 'この席のカウントダウンはもう終わっています', '이 자리의 카운트다운은 이미 끝났습니다'],
    '這版 AIB 還不能在這裡改': ['This AIB version can’t change it here', 'この AIB ではここで変更できません', '이 AIB 버전에서는 여기서 바꿀 수 없습니다'],
    '沒送到 AIB,時間到還是會自動換': ['Didn’t reach AIB; it still switches automatically when time is up', 'AIB に届きませんでした。時間になれば自動で切り替わります', 'AIB에 전달되지 않았습니다. 시간이 되면 그래도 자동 전환됩니다'],
    '已停，這位 AI 會等你。要換的話，在它的對話裡按「改成現在換」': ['Stopped; this AI will wait for you. To switch, press “Switch now instead” in its conversation', '止めました。この AI はあなたを待ちます。切り替えるときは、その会話で「今すぐ切り替えに変更」を押してください', '멈췄습니다. 이 AI는 당신을 기다립니다. 전환하려면 그 대화에서 “지금 전환으로 변경”을 누르세요'],
    // 換帳號倒數卡：換不成 / 不用換了 / 停著的席(r40-relay.js,b58db 12-17 r45;18992 fixture RELAY-CARD-FIXTURE-18992-1217)
    '沒換成帳號': ['Account not switched', 'アカウントを切り替えられませんでした', '계정을 전환하지 못했습니다'],
    '已停，這位 AI 會等你': ['Stopped; this AI will wait for you', '止めました。この AI はあなたを待ちます', '멈췄습니다. 이 AI는 당신을 기다립니다'],
    '所有帳號都滿了': ['all accounts are full', 'すべてのアカウントが上限です', '모든 계정이 한도에 도달했습니다'],
    '剛換過，10 分鐘內不再換': ['just switched; no switch again within 10 min', '切り替えたばかりなので 10 分間は切り替えません', '방금 전환해서 10분 안에는 다시 전환하지 않습니다'],
    '這台沒開 dgrs 輸入': ['dgrs input is off on this machine', 'このマシンは dgrs 入力がオフです', '이 기기는 dgrs 입력이 꺼져 있습니다'],
    '這一席還有信在排': ['this seat still has messages queued', 'この席にはまだ順番待ちのメッセージがあります', '이 자리에 아직 대기 중인 메시지가 있습니다'],
    '沒確認這一席停好了': ['couldn’t confirm this seat stopped', 'この席が止まったことを確認できませんでした', '이 자리가 멈춘 것을 확인하지 못했습니다'],
    '重開這一席被擋下': ['restarting this seat was refused', 'この席の再起動が拒否されました', '이 자리의 재시작이 거부되었습니다'],
    // 空間面板：幾秒前量的、現在重量、自動清理還沒開放(r40-space.js / aib-host.js,b58db 12-17 r45;9ad07 A)
    '自動清理安全可清的(還沒開放)': ['Clean up what is safe automatically (not open yet)', '安全に消せるものを自動で片付ける(まだ使えません)', '안전한 것 자동 정리(아직 열리지 않음)'],
    '現在重量': ['Measure now', '今すぐ測る', '지금 다시 측정'],
    '量測中…': ['Measuring…', '測定中…', '측정 중…'],
    '量好了': ['Measured', '測りました', '측정했습니다'],
    '上一次還在量，等它回來就會更新': ['The last measurement is still running; this updates when it returns', '前回の測定がまだ続いています。終わったら更新されます', '이전 측정이 아직 진행 중입니다. 끝나면 업데이트됩니다'],
    // 空間面板「自動清理」那兩句只講自動那條路(afb95 M1:同一面板的手動清理會搬進垃圾桶、7 天後真的刪;b58db 12-17 r45)
    '不管選哪一個,低於門檻時都會提醒你;「不開新的編譯 / 測試」是再多做的事。「自動清理」還沒開放：空間低於門檻時不會自動刪任何東西。': ['Whichever you pick, you are reminded below the threshold; "Don\'t start new builds / tests" does more on top. "Clean up automatically" is not open yet: nothing is deleted automatically when space runs low.', 'どれを選んでも、しきい値を下回ると知らせます。「新しいビルド / テストを始めない」はさらに行います。「自動で片付ける」はまだ使えません。空き容量がしきい値を下回っても、自動では何も削除しません。', '무엇을 고르든 기준 아래로 내려가면 알려 드립니다. “새 빌드 / 테스트 시작 안 함”은 거기에 더해 동작합니다. “자동 정리”는 아직 열리지 않았습니다. 공간이 기준 아래로 내려가도 자동으로 아무것도 지우지 않습니다.'],
    '不管選哪一個，低於門檻時都會提醒你;「不開新的編譯 / 測試」是再多做的事。「自動清理」還沒開放：空間低於門檻時不會自動刪任何東西。': ['Whichever you pick, you are reminded below the threshold; "Don\'t start new builds / tests" does more on top. "Clean up automatically" is not open yet: nothing is deleted automatically when space runs low.', 'どれを選んでも、しきい値を下回ると知らせます。「新しいビルド / テストを始めない」はさらに行います。「自動で片付ける」はまだ使えません。空き容量がしきい値を下回っても、自動では何も削除しません。', '무엇을 고르든 기준 아래로 내려가면 알려 드립니다. “새 빌드 / 테스트 시작 안 함”은 거기에 더해 동작합니다. “자동 정리”는 아직 열리지 않았습니다. 공간이 기준 아래로 내려가도 자동으로 아무것도 지우지 않습니다.'],
    '現在設成「自動清理」,但它還沒開放：空間低於門檻時不會自動刪任何東西，效果跟「不開新的編譯 / 測試」一樣。': ['It is set to "Clean up automatically", but that is not open yet: nothing is deleted automatically when space runs low, so it works the same as "Don\'t start new builds / tests".', '「自動で片付ける」に設定されていますが、まだ使えません。空き容量がしきい値を下回っても自動では何も削除せず、「新しいビルド / テストを始めない」と同じ動きです。', '“자동 정리”로 설정되어 있지만 아직 열리지 않았습니다. 공간이 기준 아래로 내려가도 자동으로 아무것도 지우지 않으며 “새 빌드 / 테스트 시작 안 함”과 똑같이 동작합니다.'],
    // 席窗工具列的狀態字、結果太大 / 沒存、跑中那張卡的小計(ws.js wkHtml / bigRowHtml / workSum / outFullHtml;b58db 12-17 r45 程式用字全翻第一批;9ad07 SPEC-tool-words)
    '執行中': ['Running', '実行中', '실행 중'],
    '沒有存': ['Not saved', '保存されていません', '저장 안 됨'],
    '結果很長,下面點開讀全文': ['Long result; open below to read it all', '結果が長いので、下で開いて全文を読めます', '결과가 깁니다. 아래에서 열어 전체를 읽으세요'],
    '結果太大': ['Result too large', '結果が大きすぎます', '결과가 너무 큽니다'],
    '回了失敗碼': ['Returned a failure code', '失敗コードを返しました', '실패 코드를 반환함'],
    '指令跑完了,但回了不是 0 的結束碼(例:搜尋沒對到)。不一定是壞事,點開看輸出': ['The command finished but returned a non-zero exit code (for example, a search found nothing). That is not always bad; open it to see the output', 'コマンドは終わりましたが、0 以外の終了コードを返しました(例:検索で見つからなかった)。悪いとは限りません。開いて出力を見てください', '명령은 끝났지만 0이 아닌 종료 코드를 반환했습니다(예: 검색 결과 없음). 꼭 나쁜 것은 아닙니다. 열어서 출력을 보세요'],
    '出錯': ['Error', 'エラー', '오류'],
    '還沒有結果': ['No result yet', 'まだ結果がありません', '아직 결과가 없습니다'],
    '這支工具的結果沒有存': ['This tool\'s result was not saved', 'このツールの結果は保存されていません', '이 도구의 결과는 저장되지 않았습니다'],
    '(沒有輸出)': ['(no output)', '(出力なし)', '(출력 없음)'],
    '測試 綠': ['Tests green', 'テスト 成功', '테스트 통과'],
    '測試 紅': ['Tests red', 'テスト 失敗', '테스트 실패'],
    '測試跑中': ['Tests running', 'テスト実行中', '테스트 실행 중'],
    '提交中': ['Committing', 'コミット中', '커밋 중'],
    '提交沒成功': ['Commit failed', 'コミットできませんでした', '커밋 실패'],
    '點開讀全文': ['Open to read it all', '開いて全文を読む', '열어서 전체 읽기'],
    '點開看前 2 KB': ['Open to see the first 2 KB', '開いて先頭 2 KB を見る', '열어서 앞 2 KB 보기'],
    '工具的細節後面沒有存，回覆照常': ['Tool details after this point were not saved; replies were', 'これ以降のツールの詳細は保存されていません。返信は保存されています', '이후 도구 세부 정보는 저장되지 않았습니다. 답장은 그대로 저장됩니다'],
    '存滿了，後面的回覆也沒有存；再啟動這一席就會繼續存': ['Storage is full and later replies were not saved either; restart this seat to keep saving', '保存がいっぱいで、以降の返信も保存されていません。この席を再起動すると保存を再開します', '저장 공간이 가득 차 이후 답장도 저장되지 않았습니다. 이 자리를 다시 시작하면 계속 저장됩니다'],
    '輸出太多,後面沒有存': ['Too much output; the rest was not saved', '出力が多すぎて、残りは保存されていません', '출력이 너무 많아 나머지는 저장되지 않았습니다'],
    // 左欄那一位剛按了關閉:停止中… / 已停止(shell sst S16n、r40-data R40_STOP;aeb5c N4;b58db 12-17 r45)
    '停止中…': ['Stopping…', '停止しています…', '중지하는 중…'],
    '已停止': ['Stopped', '停止しました', '중지됨'],
    // 左欄那一位結束了但還沒停乾淨(holds_slot):字與滑過的說明(shell sst S16n / S16n2;9ad07 12-17 N4;b58db r45)
    '還沒停乾淨': ['Not fully stopped', '完全には止まっていません', '완전히 멈추지 않음'],
    '有程序還在跑,可以到它的設定窗按「再停一次」': ['Some processes are still running. Open its settings window and press "Stop again"', '一部のプロセスがまだ動いています。設定ウィンドウで「もう一度停止」を押してください', '아직 실행 중인 프로세스가 있습니다. 설정 창에서 "다시 멈추기"를 누르세요'],
  };
  // 帶數字 / 名字的句子:{x} 照原樣(是表裡的字也換)。為什麼在表裡:同上,只是句子裡有會變的數字或名字
  const P = [
    // 預覽 8 斜線指令(b58db r40-cmd.js;9ad07 四語)
    ['── /model {x}:{y};沒有送出 ──', ['── /model {x}: {y}; not sent ──', '── /model {x}:{y}。送信していません ──', '── /model {x}: {y}. 보내지 않았습니다 ──']], // r46 灰的列(b58db 12-18)
    ['── 已把 /{x} 交給這一席;有沒有照做,看它的回覆 ──', ['── Handed /{x} to this seat; whether it acts on it shows in its reply ──', '── /{x} をこの席に渡しました。実行したかは返信で確認してください ──', '── /{x} 을(를) 이 자리에 넘겼습니다. 실행 여부는 답장을 보세요 ──']],
    ['── 這一席沒有 /{x} 這個指令;沒有送出 ──', ['── This seat has no /{x} command; nothing was sent ──', '── この席に /{x} コマンドはありません。送信していません ──', '── 이 자리에는 /{x} 명령이 없습니다. 보내지 않았습니다 ──']],
    ['── /{x} 這個指令在這裡不開放 ──', ['── /{x} is not available here ──', '── /{x} はここでは使えません ──', '── /{x} 은(는) 여기서 쓸 수 없습니다 ──']],
    ['語系:{x}', ['Language: {x}', '言語:{x}', '언어: {x}']],
    ['{n} 秒', ['{n} s', '{n} 秒', '{n}초']],
    ['收起{x}', ['Collapse {x}', '{x} をたたむ', '{x} 접기']],
    ['{x}(內建)', ['{x} (built-in)', '{x}(内蔵)', '{x} (기본 제공)']],
    ['{x}(整頁)', ['{x} (full page)', '{x}(全画面)', '{x} (전체 화면)']],
    ['預設 {n}', ['Default {n}', '既定 {n}', '기본 {n}']],
    ['一起開啟 {n} 位', ['Open {n} together', '{n} 人をまとめて開く', '{n}명 함께 열기']],
    ['{x}:這個功能還沒接上', ['{x}: not connected yet', '{x}:この機能はまだつながっていません', '{x}: 이 기능은 아직 연결되지 않았습니다']],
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
    ['格名(最多 {n} 個字)', ['Name (up to {n} characters)', '名前({n} 文字まで)', '이름(최대 {n}자)']],
    ['最多 {n} 個格子', ['At most {n} boxes', 'ボックスは最大 {n} 個', '칸은 최대 {n}개']],
    ['編輯格子「{x}」', ['Edit box "{x}"', 'ボックス「{x}」を編集', '칸 "{x}" 편집']],
    ['新增格子:{x}', ['Add box: {x}', 'ボックスを追加:{x}', '칸 추가: {x}']],
    ['{x}(你的格子,左右鍵可移位)', ['{x} (your box; move with the left and right keys)', '{x}(あなたのボックス。左右キーで移動)', '{x}(내 칸; 좌우 키로 이동)']],
    ['{x}(自動分的格子,左右鍵可移位)', ['{x} (automatic box; move with the left and right keys)', '{x}(自動のボックス。左右キーで移動)', '{x}(자동 칸; 좌우 키로 이동)']],
    ['把 {x} 移到…', ['Move {x} to…', '{x} を移動…', '{x} 옮기기…']],
    ['{x} 移到…', ['Move {x} to…', '{x} を移動…', '{x} 옮기기…']],
    ['「{x}」(現在的家)', ['"{x}" (current home)', '「{x}」(今のホーム)', '"{x}"(현재 집)']],
    ['{x} 的家(它出門做事中),點一下跳到它現在的位置', ['{x}\'s home (it is out working); click to jump to where it is now', '{x} のホーム(外出して作業中)。クリックで今の場所へ', '{x}의 집(외출해 일하는 중); 클릭하면 지금 위치로']],
    ['{x} 的家(它在等你決定),點一下跳到它現在的位置', ['{x}\'s home (it is waiting for your decision); click to jump to where it is now', '{x} のホーム(あなたの決定待ち)。クリックで今の場所へ', '{x}의 집(당신의 결정을 기다림); 클릭하면 지금 위치로']],
    ['底色:{x}', ['Background: {x}', '背景色:{x}', '배경색: {x}']],
    ['圖示讀不到({x})', ['Cannot read the icon ({x})', 'アイコンを読めません({x})', '아이콘을 읽을 수 없음({x})']],
    ['已上傳;清掉了:{x}', ['Uploaded; removed: {x}', 'アップロードしました。除去:{x}', '업로드했습니다; 지운 것: {x}']],
    ['AIB 不收這個 SVG:{x}', ['AIB refused this SVG: {x}', 'AIB はこの SVG を受け付けません:{x}', 'AIB가 이 SVG를 받지 않습니다: {x}']],
    ['這個顏色直接當底,字會看不清楚,已調成接近的 {x}。', ['Used as a background this colour would make text hard to read, so it was adjusted to the close {x}.', 'この色をそのまま背景にすると文字が読みにくいため、近い {x} に調整しました。', '이 색을 그대로 배경으로 쓰면 글자가 잘 안 보여 가까운 {x}(으)로 조정했습니다.']],
    ['用過 {n} 次', ['Used {n} times', '{n} 回使用', '{n}번 사용']], // r45 送出紀錄記次數(39ac5)
    ['送過 {n} 次', ['Sent {n} times', '{n} 回送信', '{n}번 보냄']],
    ['★ 已自動加入最愛:「{x}」用過 {n} 次', ['★ Added to favorites automatically: "{x}" used {n} times', '★ お気に入りに自動で追加しました:「{x}」{n} 回使用', '★ 즐겨찾기에 자동으로 추가함: "{x}" {n}번 사용']],
    ['★ 已自動加入最愛:「{x}」', ['★ Added to favorites automatically: "{x}"', '★ お気に入りに自動で追加しました:「{x}」', '★ 즐겨찾기에 자동으로 추가함: "{x}"']],
    ['現在有 {n} 位', ['{n} here now', 'いま {n} 人', '지금 {n}명']], // r44 自訂格滑過(39ac5)
    ['{n} 位', ['{n}', '{n} 人', '{n}개']],
    ['剩 {n}', ['{n} left', '残り {n}', '{n} 남음']],
    ['找 {n} 個專案', ['Find among {n} projects', '{n} 件のプロジェクトから探す', '프로젝트 {n}개에서 찾기']],
    ['找 {n} 位 AI', ['Find among {n} AIs', '{n} 人の AI から探す', 'AI {n}개에서 찾기']],
    ['{n} 個專案', ['{n} projects', 'プロジェクト {n} 件', '프로젝트 {n}개']],
    ['{n} 個人格', ['{n} personas', 'ペルソナ {n} 件', '페르소나 {n}개']],
    ['全部 {n} 位', ['All {n}', '全 {n} 人', '전체 {n}개']],
    ['有 {n} 個 AI 使用中', ['{n} AIs in use', '{n} 件の AI が使用中', 'AI {n}개 사용 중']],
    ['這個人格有 {n} 個 AI 使用中', ['This persona has {n} AIs in use', 'このペルソナで {n} 件の AI が使用中', '이 페르소나의 AI {n}개 사용 중']],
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
    ['目前版本 {x}', ['Current version {x}', '現在のバージョン {x}', '현재 버전 {x}']],
    ['安裝於 {x}', ['Installed {x}', 'インストール日 {x}', '설치일 {x}']],
    ['有新版本 {x}', ['New version {x}', '新しいバージョン {x}', '새 버전 {x}']],
    ['有預覽版 {x}', ['Preview {x} available', 'プレビュー版 {x} あり', '미리보기 {x} 있음']],
    ['AIB · 目前版本 {x}', ['AIB · current version {x}', 'AIB · 現在のバージョン {x}', 'AIB · 현재 버전 {x}']],
    ['預設 · {x}', ['Default · {x}', '既定 · {x}', '기본 · {x}']],
    ['閒置中 {x}', ['Idle {x}', '待機中 {x}', '대기 중 {x}']],
    ['等你決定 {x}', ['Waiting for you {x}', 'あなたの判断待ち {x}', '결정 대기 {x}']],
    ['寫程式 {x}', ['Coding {x}', 'コーディング {x}', '코딩 {x}']],
    ['執行測試 {x}', ['Running tests {x}', 'テスト実行中 {x}', '테스트 실행 {x}']],
    ['審核中 {x}', ['Reviewing {x}', 'レビュー中 {x}', '검토 중 {x}']],
    ['查資料 {x}', ['Researching {x}', '調べもの {x}', '자료 조사 {x}']],
    ['想與回覆 {x}', ['Thinking & replying {x}', '考えて返信 {x}', '생각하고 답하기 {x}']],
    ['等別席 {x}', ['Waiting for another seat {x}', 'ほかの席を待機 {x}', '다른 자리 대기 {x}']],
    ['目前:每位夥伴一小時最多傳 {n} 封。', ['Now: each partner sends at most {n} messages an hour.', '現在:各パートナーは 1 時間に最大 {n} 通まで。', '지금: 파트너마다 한 시간에 최대 {n}통.']],
    ['寫給大家;要誰接手就 @ 誰({x} 送出 · ↑ 叫回送出紀錄 · 貼上 / 拖入圖片也可)', ['Write to everyone; @ whoever should take it ({x} to send · ↑ recalls sent · paste / drop images too)', 'みんなへ。引き継いでほしい相手に @({x} で送信 · ↑ で送信履歴 · 画像の貼り付け / ドロップも可)', '모두에게; 맡길 사람은 @ ({x} 보내기 · ↑ 보낸 기록 · 이미지 붙여넣기 / 끌어놓기 가능)']],
    // 單席對話(b58db 12-17,Andy「這個翻譯再看一下那些要修」:5f2ea2701e 實走 en / ja 還是中文的):頂牌「數據與設定」、事件列、狀態字、輸入框提示
    ['▶ 開始 · {x}', ['▶ Started · {x}', '▶ 開始 · {x}', '▶ 시작 · {x}']],
    ['✓ 這一回合做完 · {x}', ['✓ Round done · {x}', '✓ この回は完了 · {x}', '✓ 이번 차례 완료 · {x}']],
    ['✗ 這一回合出錯 · {x}', ['✗ This round hit an error · {x}', '✗ この回でエラー · {x}', '✗ 이번 차례 오류 · {x}']],
    ['✗ {x} 帳號額度用完了(供應商回報);等重算或到官方頁處理 · {y}', ['✗ {x}: the account quota is used up (reported by the provider); wait for the reset or handle it on the official page · {y}', '✗ {x} アカウントの枠を使い切りました(提供元の報告)。リセットを待つか公式ページで対応してください · {y}', '✗ {x} 계정 한도를 다 썼습니다(제공사 보고). 초기화를 기다리거나 공식 페이지에서 처리하세요 · {y}']],
    ['✗ {x} 用了這一席不給用的工具,AIB 已停掉這一回合;換個說法再送一次 · {y}', ['✗ {x} used a tool this seat may not use, so AIB stopped this round; rephrase and send again · {y}', '✗ {x} がこの席で使えないツールを使ったため、AIB がこの回を止めました。言い方を変えてもう一度送ってください · {y}', '✗ {x}이(가) 이 자리에서 쓸 수 없는 도구를 써서 AIB가 이번 차례를 멈췄습니다. 다르게 말해 다시 보내세요 · {y}']],
    ['✗ {x} 這一回合超過 10 分鐘的時間上限,AIB 已停掉;把事情拆小再送一次 · {y}', ['✗ {x}: this round went past the 10-minute limit, so AIB stopped it; split the work smaller and send again · {y}', '✗ {x} この回が 10 分の上限を超えたため、AIB が止めました。小さく分けてもう一度送ってください · {y}', '✗ {x} 이번 차례가 10분 제한을 넘어 AIB가 멈췄습니다. 일을 잘게 나눠 다시 보내세요 · {y}']],
    ['✗ {x} 帳號額度用完了(供應商回報);等重算或到官方頁處理 ·', ['✗ {x}: the account quota is used up (reported by the provider); wait for the reset or handle it on the official page ·', '✗ {x} アカウントの枠を使い切りました(提供元の報告)。リセットを待つか公式ページで対応してください ·', '✗ {x} 계정 한도를 다 썼습니다(제공사 보고). 초기화를 기다리거나 공식 페이지에서 처리하세요 ·']],
    ['✗ {x} 用了這一席不給用的工具,AIB 已停掉這一回合;換個說法再送一次 ·', ['✗ {x} used a tool this seat may not use, so AIB stopped this round; rephrase and send again ·', '✗ {x} がこの席で使えないツールを使ったため、AIB がこの回を止めました。言い方を変えてもう一度送ってください ·', '✗ {x}이(가) 이 자리에서 쓸 수 없는 도구를 써서 AIB가 이번 차례를 멈췄습니다. 다르게 말해 다시 보내세요 ·']],
    ['✗ {x} 這一回合超過 10 分鐘的時間上限,AIB 已停掉;把事情拆小再送一次 ·', ['✗ {x}: this round went past the 10-minute limit, so AIB stopped it; split the work smaller and send again ·', '✗ {x} この回が 10 分の上限を超えたため、AIB が止めました。小さく分けてもう一度送ってください ·', '✗ {x} 이번 차례가 10분 제한을 넘어 AIB가 멈췄습니다. 일을 잘게 나눠 다시 보내세요 ·']],
    ['上一回合 {x} · {n} 步', ['Last round {x} · {n} steps', '前回 {x} · {n} ステップ', '지난 차례 {x} · {n}단계']],
    ['上一回合 {x}', ['Last round {x}', '前回 {x}', '지난 차례 {x}']],
    ['{n} 小時 {m} 分', ['{n} h {m} min', '{n} 時間 {m} 分', '{n}시간 {m}분']],
    ['{n} 分 {m} 秒', ['{n} min {m} s', '{n} 分 {m} 秒', '{n}분 {m}초']],
    ['程式印的原始訊息({n} 行)', ['Raw program output ({n} lines)', 'プログラムの生の出力({n} 行)', '프로그램 원본 출력({n}줄)']],
    ['看更早的 {n} 列(前面還有 {m} 列)', ['Show {n} earlier rows ({m} more before)', '前の {n} 行を見る(さらに前に {m} 行)', '이전 {n}줄 보기(앞에 {m}줄 더)']],
    ['只對 {x} 說…({y} 送出 · ↑ 叫回送出紀錄 · 貼上 / 拖入圖片也可)', ['Only to {x}… ({y} to send · ↑ recalls sent · paste / drop images too)', '{x} だけに…({y} で送信 · ↑ で送信履歴 · 画像の貼り付け / ドロップも可)', '{x}에게만… ({y} 보내기 · ↑ 보낸 기록 · 이미지 붙여넣기 / 끌어놓기 가능)']],
    // 主機面板與主機小窗(b58db 12-17,Andy r41 截圖 en / ja 還是中文):r40-host.js 有登記主機時的列、收回網站鑰匙;widgets/aib-host 滑過的卡與點開的面板。登記表單在 #over .sys,照規矩不換
    ['● 上次連得上 · {x}', ['● Last reachable · {x}', '● 前回接続できた · {x}', '● 마지막 연결 · {x}']],
    ['✕ 上次連不上 · {x}', ['✕ Last check couldn\'t connect · {x}', '✕ 前回は接続できず · {x}', '✕ 마지막 확인 연결 안 됨 · {x}']],
    ['正式站 {x}', ['Live site {x}', '本番サイト {x}', '운영 사이트 {x}']],
    ['收回「{x}」的鑰匙?立刻生效:用它的夥伴之後連不到,正在跑的會被停掉。按「收回」後要本人驗證。', ['Take back the key for "{x}"? It takes effect at once: partners using it can\'t connect any more, and anything running is stopped. After you press "Take back", you verify it is you.', '「{x}」の鍵を回収しますか?すぐに有効になります:使っているパートナーは接続できなくなり、実行中のものは止まります。「回収」を押したあと本人確認があります。', '"{x}"의 키를 회수할까요? 바로 적용됩니다: 쓰던 파트너는 더 이상 접속할 수 없고 실행 중인 것은 멈춥니다. "회수"를 누른 뒤 본인 확인이 있습니다.']],
    ['沒有拿掉:{x}', ['Not removed: {x}', '外していません:{x}', '빼지 않음: {x}']],
    ['已拿掉「{x}」;用它的夥伴已收回、正在跑的已停', ['Removed "{x}"; partners using it were taken back and anything running was stopped', '「{x}」を外しました。使っていたパートナーは回収し、実行中のものは止めました', '"{x}"을(를) 뺐습니다. 쓰던 파트너는 회수했고 실행 중인 것은 멈췄습니다']],
    ['已拿掉「{x}」;用它的夥伴已收回、正在跑的已停({n} 個)', ['Removed "{x}"; partners using it were taken back and {n} running were stopped', '「{x}」を外しました。使っていたパートナーは回収し、実行中の {n} 件を止めました', '"{x}"을(를) 뺐습니다. 쓰던 파트너는 회수했고 실행 중이던 {n}개를 멈췄습니다']],
    ['已拿掉「{x}」;用它的夥伴已收回,當下沒有在跑的', ['Removed "{x}"; partners using it were taken back; nothing was running', '「{x}」を外しました。使っていたパートナーは回収しました。実行中のものはありませんでした', '"{x}"을(를) 뺐습니다. 쓰던 파트너는 회수했고 실행 중인 것은 없었습니다']],
    ['{x}。已確認這把鑰匙連不進去;這台被 AI 用過,要乾淨請刪站重開,跳板上的通道會在刪站時一起拿掉', ['{x}. Confirmed this key no longer gets in; an AI has used this host, so for a clean slate delete and recreate the site; the tunnel on the jump host is removed with the site', '{x}。この鍵で入れないことを確認しました。このホストは AI が使ったので、きれいにするにはサイトを削除して作り直してください。踏み台の通路はサイト削除のときに一緒に外れます', '{x}. 이 키로 들어갈 수 없음을 확인했습니다. 이 호스트는 AI가 썼으니 깨끗이 하려면 사이트를 지우고 다시 만드세요. 점프 호스트의 통로는 사이트를 지울 때 함께 빠집니다']],
    ['{n} 個網站 · 伺服器(只檢查連線) · {x}', ['{n} site(s) · Server (connection check only) · {x}', 'サイト {n} 件 · サーバー(接続の確認のみ) · {x}', '사이트 {n}개 · 서버(연결 확인만) · {x}']],
    ['{n} 個網站 · 伺服器(只檢查連線)', ['{n} site(s) · Server (connection check only)', 'サイト {n} 件 · サーバー(接続の確認のみ)', '사이트 {n}개 · 서버(연결 확인만)']],
    ['伺服器(只檢查連線) · {x}', ['Server (connection check only) · {x}', 'サーバー(接続の確認のみ) · {x}', '서버(연결 확인만) · {x}']],
    ['{n} 個網站(找不到它所在的伺服器)', ['{n} site(s) (their server can\'t be found)', 'サイト {n} 件(置いてあるサーバーが見つかりません)', '사이트 {n}개(있는 서버를 찾을 수 없음)']],
    ['AIB 主機 · {n} 排隊', ['AIB host · {n} queued', 'AIB ホスト · {n} 件待ち', 'AIB 호스트 · {n}개 대기']],
    ['Ez2 主機 #{x}', ['Ez2 host #{x}', 'Ez2 ホスト #{x}', 'Ez2 호스트 #{x}']],
    ['{x} 到期', ['Expires {x}', '{x} 期限', '{x} 만료']],
    ['讀不到伺服器清單({x})', ['Can\'t read the server list ({x})', 'サーバー一覧を読めません({x})', '서버 목록을 읽을 수 없음({x})']],
    ['檢查連線沒做成:{x}', ['The connection check didn\'t run: {x}', '接続の確認ができませんでした:{x}', '연결 확인을 못 했습니다: {x}']],
    ['測試機 · {x}', ['Test machine · {x}', 'テスト機 · {x}', '테스트 머신 · {x}']],
    ['登記的主機 · {x}', ['Registered host · {x}', '登録したホスト · {x}', '등록한 호스트 · {x}']],
    ['Ez2 主機 · {x}', ['Ez2 host · {x}', 'Ez2 ホスト · {x}', 'Ez2 호스트 · {x}']],
    ['{x}(連線慢)', ['{x} (slow connection)', '{x}(接続が遅い)', '{x} (연결 느림)']],
    ['連不上:{x}', ['Can\'t connect: {x}', '接続できません:{x}', '연결 안 됨: {x}']],
    ['這一版還不讀:{x}', ['Not read in this version yet: {x}', 'この版ではまだ読みません:{x}', '이 버전에서는 아직 읽지 않음: {x}']],
    ['等第一筆讀數:{x}', ['Waiting for the first reading: {x}', '最初の値を待っています:{x}', '첫 측정값 대기: {x}']],
    ['CPU {x} · 記憶體 {y}', ['CPU {x} · Memory {y}', 'CPU {x} · メモリ {y}', 'CPU {x} · 메모리 {y}']],
    ['空間 剩 {x} / {y} · 溫度 {z}', ['Disk {x} left / {y} · Temp {z}', 'ディスク 残り {x} / {y} · 温度 {z}', '디스크 {x} 남음 / {y} · 온도 {z}']],
    ['空間 剩 {x} / {y}', ['Disk {x} left / {y}', 'ディスク 残り {x} / {y}', '디스크 {x} 남음 / {y}']],
    ['現在:{x}', ['Now: {x}', 'いま:{x}', '지금: {x}']],
    ['{x} 在用:{y}', ['{x} is using it: {y}', '{x} が使用中:{y}', '{x} 사용 중: {y}']],
    ['閒著 · 排隊 {n}', ['Idle · {n} queued', '空き · {n} 件待ち', '쉬는 중 · {n}개 대기']],
    ['{x} · 排隊 {n}', ['{x} · {n} queued', '{x} · {n} 件待ち', '{x} · {n}개 대기']],
    ['降速到 {n}', ['Throttled to {n}', '{n} に減速', '{n}(으)로 감속']],
    ['確認清理 {x}', ['Confirm cleanup {x}', '片付けを確定 {x}', '정리 확인 {x}']],
    ['☑ {x}', ['☑ {x}', '☑ {x}', '☑ {x}']],
    ['編譯暫存 · {x}', ['Build cache · {x}', 'ビルドの一時ファイル · {x}', '빌드 임시 파일 · {x}']],
    ['舊的交件包 · {x}', ['Old delivery bundle · {x}', '古い納品パッケージ · {x}', '오래된 납품 번들 · {x}']],
    ['☐ {x}(正在用或還不能清，跳過)', ['☐ {x} (in use or not cleanable yet, skipped)', '☐ {x}(使用中かまだ消せないため飛ばします)', '☐ {x} (사용 중이거나 아직 정리 불가, 건너뜀)']],
    ['門檻要是 {n} 到 {m} 的整數', ['The threshold must be a whole number from {n} to {m}', 'しきい値は {n}〜{m} の整数にしてください', '기준은 {n}~{m} 사이의 정수여야 합니다']],
    ['沒有成功:{x}', ['Didn\'t work: {x}', 'うまくいきませんでした:{x}', '실패: {x}']],
    // 每輪用量滑過的說明(b58db 12-17,Andy「🎫 這一個沒有說明到是什麼」):ws.js tuHtml 逐行過 r40i18n.t(多行的 title 整句比不到,所以一行一行換)
    ['輸入 {n} · 輸出 {m} · 快取讀 {x} · 快取寫 {y}', ['Input {n} · Output {m} · Cache read {x} · Cache write {y}', '入力 {n} · 出力 {m} · キャッシュ読み込み {x} · キャッシュ書き込み {y}', '입력 {n} · 출력 {m} · 캐시 읽기 {x} · 캐시 쓰기 {y}']],
    ['輸入 {n} · 輸出 {m} · 其中快取 {x} · 其中推理 {y}', ['Input {n} · Output {m} · of which cached {x} · of which reasoning {y}', '入力 {n} · 出力 {m} · うちキャッシュ {x} · うち推論 {y}', '입력 {n} · 출력 {m} · 그중 캐시 {x} · 그중 추론 {y}']],
    ['🎫 = 用帳號方案(訂閱)的額度:帳號「{x}」', ['🎫 = paid from the account plan (subscription) quota: account "{x}"', '🎫 = アカウントのプラン(サブスクリプション)の枠を使用:アカウント「{x}」', '🎫 = 계정 요금제(구독) 한도 사용: 계정 "{x}"']],
    ['🔑 = 用 API Key 付(照用量計費):API Key「{x}」 …{y}', ['🔑 = paid by API key (billed by usage): API key "{x}" …{y}', '🔑 = API キーで支払い(使用量で課金):API キー「{x}」 …{y}', '🔑 = API 키로 결제(사용량 과금): API 키 "{x}" …{y}']],
    ['🔑 = 用 API Key 付(照用量計費):API Key「{x}」', ['🔑 = paid by API key (billed by usage): API key "{x}"', '🔑 = API キーで支払い(使用量で課金):API キー「{x}」', '🔑 = API 키로 결제(사용량 과금): API 키 "{x}"']],
    ['帳號「{x}」', ['Account "{x}"', 'アカウント「{x}」', '계정 "{x}"']],
    ['約 ${n}({x})', ['About ${n} ({x})', '約 ${n}({x})', '약 ${n}({x})']],
    ['這一輪新算 {n} token、從快取讀 {m} token', ['{n} tokens newly computed this round, {m} tokens read from cache', 'この回で新しく計算 {n} トークン、キャッシュから読み込み {m} トークン', '이번 차례 새로 계산 {n}토큰, 캐시에서 읽음 {m}토큰']],
    ['這一輪新算 {n} token', ['{n} tokens newly computed this round', 'この回で新しく計算 {n} トークン', '이번 차례 새로 계산 {n}토큰']],
    // Token 消耗曲線(b58db 12-17,Andy 要算力動畫曲線):沒資料時的說明
    ['讀不到用量({x})', ['Couldn\'t read usage ({x})', '使用量を読めません({x})', '사용량을 읽을 수 없음({x})']],
    // 席位「數據與設定」Token 消耗(b58db 12-17 r42,測試機 en / ja 實走還是中文):開席以來、輸出 / 新輸入 / 重讀、每小時、紀錄表頭;數字本身由 shell.js big4 照頁面語言寫
    ['開席以來 · {x} 起', ['Since the seat opened · from {x}', '席を開いてから · {x} から', '자리를 연 뒤 · {x}부터']],
    ['輸出 {x} · 新輸入 {y} · 另外重讀 {z}', ['Output {x} · new input {y} · re-read separately {z}', '出力 {x} · 新規入力 {y} · 別に再読込 {z}', '출력 {x} · 새 입력 {y} · 별도 다시 읽기 {z}']],
    ['{x} / 小時', ['{x} / hour', '{x} / 時間', '{x} / 시간']],
    ['每小時一筆,共 {n} 筆', ['One row per hour, {n} rows', '1 時間ごとに 1 行、全 {n} 行', '시간마다 한 줄, 모두 {n}줄']],
    ['{n} 次', ['{n}×', '{n} 回', '{n}회']],
    // 上方 AI 頁的狀態(b58db 12-17 r42,aeb5c N:排隊中另外寫;順手補「· 共 n 席」那幾句原本沒換)
    ['{n} 在跑 · {m} 排隊中 / 共 {z} 席', ['{n} running · {m} queued / {z} seats', '{n} 実行中 · {m} 順番待ち / 全 {z} 席', '{n} 실행 중 · {m} 대기 / 총 {z}자리']],
    ['{n} 排隊中 / 共 {m} 席', ['{n} queued / {m} seats', '{n} 順番待ち / 全 {m} 席', '{n} 대기 / 총 {m}자리']],
    ['都停著 / 共 {n} 席', ['All stopped / {n} seats', 'すべて停止中 / 全 {n} 席', '모두 멈춤 / 총 {n}자리']],
    ['有 {n} 個 AI 使用中 · 共 {m} 席', ['{n} AIs in use · {m} seats', '{n} 件の AI が使用中 · 全 {m} 席', 'AI {n}개 사용 중 · 총 {m}자리']],
    ['這個人格有 {n} 個 AI 使用中 · 共 {m} 席', ['This persona has {n} AIs in use · {m} seats', 'このペルソナで {n} 件の AI が使用中 · 全 {m} 席', '이 페르소나의 AI {n}개 사용 중 · 총 {m}자리']],
    ['有 {n} 個 AI 使用中 · {m} 個排隊中', ['{n} AIs in use · {m} queued', '{n} 件の AI が使用中 · {m} 件順番待ち', 'AI {n}개 사용 중 · {m}개 대기']],
    ['有 {n} 個 AI 使用中 · {m} 個排隊中 · 共 {z} 席', ['{n} AIs in use · {m} queued · {z} seats', '{n} 件の AI が使用中 · {m} 件順番待ち · 全 {z} 席', 'AI {n}개 사용 중 · {m}개 대기 · 총 {z}자리']],
    ['這個人格有 {n} 個 AI 使用中 · {m} 個排隊中', ['This persona has {n} AIs in use · {m} queued', 'このペルソナで {n} 件の AI が使用中 · {m} 件順番待ち', '이 페르소나의 AI {n}개 사용 중 · {m}개 대기']],
    ['這個人格有 {n} 個 AI 使用中 · {m} 個排隊中 · 共 {z} 席', ['This persona has {n} AIs in use · {m} queued · {z} seats', 'このペルソナで {n} 件の AI が使用中 · {m} 件順番待ち · 全 {z} 席', '이 페르소나의 AI {n}개 사용 중 · {m}개 대기 · 총 {z}자리']],
    ['有 {n} 個 AI 排隊中', ['{n} AIs queued', '{n} 件の AI が順番待ち', 'AI {n}개 대기 중']],
    ['有 {n} 個 AI 排隊中 · 共 {m} 席', ['{n} AIs queued · {m} seats', '{n} 件の AI が順番待ち · 全 {m} 席', 'AI {n}개 대기 중 · 총 {m}자리']],
    ['這個人格有 {n} 個 AI 排隊中', ['This persona has {n} AIs queued', 'このペルソナで {n} 件の AI が順番待ち', '이 페르소나의 AI {n}개 대기 중']],
    ['這個人格有 {n} 個 AI 排隊中 · 共 {m} 席', ['This persona has {n} AIs queued · {m} seats', 'このペルソナで {n} 件の AI が順番待ち · 全 {m} 席', '이 페르소나의 AI {n}개 대기 중 · 총 {m}자리']],
    ['目前沒有 AI 使用中 · 共 {n} 席', ['No AI in use now · {n} seats', '今は使用中の AI はありません · 全 {n} 席', '지금 사용 중인 AI 없음 · 총 {n}자리']],
    ['還沒用過 · 共 {n} 席', ['Not used yet · {n} seats', 'まだ使っていない · 全 {n} 席', '아직 안 씀 · 총 {n}자리']],
    // 「AI 在做什麼」閒置格標題後另放的「· 排隊 n」(b58db 12-17 r42,aeb5c REVIEW-r42n3 M)
    ['· 排隊 {n}', ['· {n} queued', '· {n} 件待ち', '· {n}개 대기']],
    // r44 問答鈕與小卡(b58db 12-17,r40-qa-btn.js;問答原文、檔名、網址、別站標題不翻)
    ['{n} 個問題還沒答', ['{n} unanswered', '未回答 {n} 件', '답 안 된 질문 {n}개']],
    ['抓不到預覽:{x}', ['No preview: {x}', 'プレビューを取得できません:{x}', '미리보기를 가져올 수 없음: {x}']],
    // r44 AI 的成品小卡(b58db 12-17,Andy 20:0x;r40-arts.js;檔名、路徑、檔案內容不翻)
    ['📎 {n} 個成品', ['📎 {n} files', '📎 成果物 {n} 件', '📎 결과물 {n}개']],
    ['預覽 {x}', ['Preview {x}', 'プレビュー {x}', '미리보기 {x}']],
    ['找不到這個檔:{x}', ['File not found: {x}', 'ファイルが見つかりません:{x}', '파일을 찾을 수 없음: {x}']],
    ['讀不到成品:{x}', ['Could not read the results: {x}', '成果物を読み取れません:{x}', '결과물을 읽을 수 없음: {x}']],
    ['讀不到:{x}', ['Could not read: {x}', '読み取れません:{x}', '읽을 수 없음: {x}']],
    // r44 左欄收合、先不提醒、封存停著的席(b58db 12-17,Andy 18:1x;r40-stop.js、r40-split S36b)
    ['沒有封存:{x}', ['Not archived: {x}', 'アーカイブしていません:{x}', '보관하지 않음: {x}']],
    // 對話框接上一段 session(b58db 12-17 r44,9ad07 急件 Andy「對話記錄全部消失」):往上捲的鈕、段與段之間的分隔線
    ['── {n} 換版接回 ──', ['── {n} Back after an update ──', '── {n} 更新後に再開 ──', '── {n} 업데이트 후 다시 연결 ──']],
    ['── {n} 開了新的一段 ──', ['── {n} A new part began ──', '── {n} 新しい区切りを開始 ──', '── {n} 새 구간 시작 ──']],
    ['── {n} 換帳號到 {x} ──', ['── {n} Switched account to {x} ──', '── {n} アカウントを {x} に切り替え ──', '── {n} 계정을 {x}(으)로 전환 ──']],
    ['── 換帳號到 {x} ──', ['── Switched account to {x} ──', '── アカウントを {x} に切り替え ──', '── 계정을 {x}(으)로 전환 ──']],
    // r45 指令跟 CLI 一樣(b58db 12-17,r40-cmd.js;模型名、id、指令名不翻)
    ['── 已換成 {x} · 只有這次對話 ──', ['── Switched to {x} · this conversation only ──', '── {x} に切り替えました · この会話だけ ──', '── {x}(으)로 바꿨습니다 · 이번 대화만 ──']],
    ['── 已經是 {x} ──', ['── Already using {x} ──', '── すでに {x} です ──', '── 이미 {x} 사용 중 ──']],
    ['── {x} 已送出 ──', ['── {x} sent ──', '── {x} を送信しました ──', '── {x} 보냄 ──']],
    ['── {x} 這裡不能用;這版 AIB 還不能做 ──', ['── {x} cannot be used here; this AIB version cannot do it yet ──', '── {x} はここでは使えません。この AIB ではまだできません ──', '── {x}은(는) 여기서 쓸 수 없습니다. 이 AIB 버전은 아직 못 합니다 ──']],
    ['── {x} 這裡不能用;要換顏色請到「設定 → 外觀」 ──', ['── {x} cannot be used here; change colors in Settings → Appearance ──', '── {x} はここでは使えません。色は「設定 → 外観」で変えてください ──', '── {x}은(는) 여기서 쓸 수 없습니다. 색은 「설정 → 외관」에서 바꾸세요 ──']],
    // r46 slash_refused(18992):aibd 不讓頁面打給席的指令
    ['這個指令不能從 AIB 打給 AI;什麼都沒送出', ['This command cannot be sent to an AI from AIB; nothing was sent', 'このコマンドは AIB から AI に送れません。何も送っていません', '이 명령은 AIB에서 AI에게 보낼 수 없습니다. 아무것도 보내지 않았습니다']],
    ['── {x} 這裡不能用;要登入請按左下「AI 登入」 ──', ['── {x} cannot be used here; sign in with "AI sign-in" at the bottom left ──', '── {x} はここでは使えません。ログインは左下の「AI ログイン」から ──', '── {x}은(는) 여기서 쓸 수 없습니다. 로그인은 왼쪽 아래 「AI 로그인」에서 ──']],
    ['── {x} 這裡不能用;要登出請按左下「AI 登入」 ──', ['── {x} cannot be used here; sign out from "AI sign-in" at the bottom left ──', '── {x} はここでは使えません。ログアウトは左下の「AI ログイン」から ──', '── {x}은(는) 여기서 쓸 수 없습니다. 로그아웃은 왼쪽 아래 「AI 로그인」에서 ──']],
    ['對不到「{x}」;用 ↑↓ 選一個再按 Enter,或到席位設定換。這一席可選:', ['No match for "{x}". Pick one with ↑↓ and press Enter, or change it in seat settings. This seat can use:', '「{x}」に一致しません。↑↓ で選んで Enter を押すか、席の設定で変えてください。この席で選べるもの:', '「{x}」와(과) 맞는 것이 없습니다. ↑↓로 하나 골라 Enter를 누르거나 자리 설정에서 바꾸세요. 이 자리에서 고를 수 있는 것:']],
    ['「{x}」沒有完全對上;用 ↑↓ 選一個再按 Enter,或到席位設定換:', ['"{x}" is not an exact match. Pick one with ↑↓ and press Enter, or change it in seat settings:', '「{x}」は完全には一致しません。↑↓ で選んで Enter を押すか、席の設定で変えてください:', '「{x}」와(과) 정확히 맞지 않습니다. ↑↓로 하나 골라 Enter를 누르거나 자리 설정에서 바꾸세요:']],
    // 截完 → 進入設計(b58db 12-17 r45;18992 design_put,afb95 L1)
    ['已存成設計稿:{x}', ['Saved as a design: {x}', 'デザインとして保存しました:{x}', '디자인으로 저장했습니다: {x}']],
    ['沒存成設計稿:{x}', ['Not saved as a design: {x}', 'デザインとして保存していません:{x}', '디자인으로 저장하지 않았습니다: {x}']],
    // 截圖標註：選到時的編輯列(b58db 12-17 r45,§6)
    ['{n} 倍', ['{n}×', '{n} 倍', '{n}배']],
    // 撞上限自動換帳號的倒數卡與對話行(r40-relay.js,b58db 12-17 r45;9ad07 q_c7e4a4cd)
    ['{x} 額滿，{n} 秒後換到 {y} 接著做', ['{x} is full; switching to {y} in {n} s to carry on', '{x} が上限です。{n} 秒後に {y} に切り替えて続けます', '{x} 한도 도달, {n}초 후 {y}(으)로 전환해 계속합니다']],
    ['{x} 額滿，{n} 秒後換到下一個帳號接著做', ['{x} is full; switching to the next account in {n} s to carry on', '{x} が上限です。{n} 秒後に次のアカウントに切り替えて続けます', '{x} 한도 도달, {n}초 후 다음 계정으로 전환해 계속합니다']],
    ['{n} 位 AI 額滿，{m} 秒後自動換帳號', ['{n} AIs are full; switching accounts automatically in {m} s', '{n} 件の AI が上限です。{m} 秒後に自動でアカウントを切り替えます', 'AI {n}개 한도 도달, {m}초 후 계정 자동 전환']],
    ['{n} 位 AI 換帳號中…', ['{n} AIs switching account…', '{n} 件の AI がアカウント切り替え中…', 'AI {n}개 계정 전환 중…']],
    ['原因:{x}', ['Reason: {x}', '理由:{x}', '이유: {x}']],
    ['{x}:已停，這位 AI 會等你。要換的話，在它的對話裡按「改成現在換」', ['{x}: stopped; this AI will wait for you. To switch, press “Switch now instead” in its conversation', '{x}:止めました。この AI はあなたを待ちます。切り替えるときは、その会話で「今すぐ切り替えに変更」を押してください', '{x}: 멈췄습니다. 이 AI는 당신을 기다립니다. 전환하려면 그 대화에서 “지금 전환으로 변경”을 누르세요']],
    ['已停 {n} 位，它們會等你。要換的話，在各自的對話裡按「改成現在換」', ['Stopped {n}; they will wait for you. To switch, press “Switch now instead” in each conversation', '{n} 件を止めました。あなたを待ちます。切り替えるときは、それぞれの会話で「今すぐ切り替えに変更」を押してください', '{n}개를 멈췄습니다. 당신을 기다립니다. 전환하려면 각 대화에서 “지금 전환으로 변경”을 누르세요']],
    ['{n} {x} 額滿，{m} 秒後自動換到 {y} 接著做', ['{n} {x} is full; switches to {y} automatically in {m} s to carry on', '{n} {x} が上限です。{m} 秒後に自動で {y} に切り替えて続けます', '{n} {x} 한도 도달, {m}초 후 {y}(으)로 자동 전환해 계속합니다']],
    ['{n} {x} 額滿，{m} 秒後自動換到下一個帳號接著做', ['{n} {x} is full; switches to the next account automatically in {m} s', '{n} {x} が上限です。{m} 秒後に自動で次のアカウントに切り替えます', '{n} {x} 한도 도달, {m}초 후 다음 계정으로 자동 전환']],
    ['{n} 已停，這位 AI 會等你({x} 額滿，這次不換)', ['{n} Stopped; this AI will wait for you ({x} is full, not switching this time)', '{n} 止めました。この AI はあなたを待ちます({x} が上限、今回は切り替えない)', '{n} 멈췄습니다. 이 AI는 당신을 기다립니다({x} 한도 도달, 이번엔 전환 안 함)']],
    ['{n} 從 {x} 換到 {y} · {z}', ['{n} Switched from {x} to {y} · {z}', '{n} {x} から {y} に切り替え · {z}', '{n} {x}에서 {y}(으)로 전환 · {z}']],
    ['{n} 從 {x} 換到 {y}', ['{n} Switched from {x} to {y}', '{n} {x} から {y} に切り替え', '{n} {x}에서 {y}(으)로 전환']],
    ['{n} 已改成現在換，換好了會在這裡寫一行', ['{n} Changed to switch now; a line appears here once it’s done', '{n} 今すぐ切り替えに変更しました。切り替わったらここに 1 行出ます', '{n} 지금 전환으로 바꿨습니다. 전환되면 여기에 한 줄이 표시됩니다']],
    ['{n} 還沒換好:{x} 額滿，{m} 分鐘沒有換好的消息。請按左下「AI 登入」看這一席現在用哪個帳號', ['{n} Not switched yet: {x} is full and there has been no word for {m} min. Check "AI sign-in" at the bottom left for the account this seat uses now', '{n} まだ切り替わっていません:{x} が上限で、{m} 分間切り替え完了の知らせがありません。左下の「AI ログイン」でこの席が今使っているアカウントを見てください', '{n} 아직 전환되지 않음: {x} 한도 도달, {m}분 동안 전환 소식이 없습니다. 왼쪽 아래 “AI 로그인”에서 이 자리가 지금 쓰는 계정을 확인하세요']],
    ['{n} 分鐘沒有換好的消息。請按左下「AI 登入」看這一席現在用哪個帳號', ['No word of the switch for {n} min. Check "AI sign-in" at the bottom left for the account this seat uses now', '{n} 分間切り替え完了の知らせがありません。左下の「AI ログイン」でこの席が今使っているアカウントを見てください', '{n}분 동안 전환 소식이 없습니다. 왼쪽 아래 “AI 로그인”에서 이 자리가 지금 쓰는 계정을 확인하세요']],
    // 換帳號倒數卡：換不成 / 不用換了 / 停著的席(r40-relay.js,b58db 12-17 r45;18992 fixture RELAY-CARD-FIXTURE-18992-1217)
    ['{n} 位 AI 沒換成帳號', ['{n} AIs could not switch account', '{n} 件の AI がアカウントを切り替えられませんでした', 'AI {n}개가 계정을 전환하지 못했습니다']],
    ['{x}。10 分鐘內不會再自動換，要換請按左下「AI 登入」', ['{x}. It won’t switch automatically again for 10 min; to switch, use "AI sign-in" at the bottom left', '{x}。10 分間は自動で切り替えません。切り替えるときは左下の「AI ログイン」を押してください', '{x}. 10분 동안은 자동 전환하지 않습니다. 전환하려면 왼쪽 아래 “AI 로그인”을 누르세요']],
    ['沒換成帳號:{x}', ['Account not switched: {x}', 'アカウントを切り替えられませんでした:{x}', '계정 전환 실패: {x}']],
    ['{n} 沒換成帳號:{x}。10 分鐘內不會再自動換，要換請按左下「AI 登入」', ['{n} Account not switched: {x}. It won’t switch automatically again for 10 min; to switch, use "AI sign-in" at the bottom left', '{n} アカウントを切り替えられませんでした:{x}。10 分間は自動で切り替えません。切り替えるときは左下の「AI ログイン」を押してください', '{n} 계정 전환 실패: {x}. 10분 동안은 자동 전환하지 않습니다. 전환하려면 왼쪽 아래 “AI 로그인”을 누르세요']],
    ['{n} 不用換了(帳號空出來了，或這一席已經接著做 / 停了)', ['{n} No switch needed (the account freed up, or this seat went on / stopped)', '{n} 切り替え不要になりました(アカウントが空いた、またはこの席が続行 / 停止した)', '{n} 전환할 필요가 없어졌습니다(계정이 비었거나 이 자리가 계속 진행 / 멈춤)']],
    ['{n} 已停，這位 AI 會等你', ['{n} Stopped; this AI will wait for you', '{n} 止めました。この AI はあなたを待ちます', '{n} 멈췄습니다. 이 AI는 당신을 기다립니다']],
    // 空間面板：幾秒前量的、現在重量、自動清理還沒開放(r40-space.js / aib-host.js,b58db 12-17 r45;9ad07 A)
    ['剩 {n} · 剛剛量的', ['{n} left · measured just now', '残り {n} · たった今測定', '{n} 남음 · 방금 측정']],
    ['剩 {n} · {m} 秒前量的', ['{n} left · measured {m} s ago', '残り {n} · {m} 秒前に測定', '{n} 남음 · {m}초 전 측정']],
    ['剩 {n} · {m} 分鐘前量的', ['{n} left · measured {m} min ago', '残り {n} · {m} 分前に測定', '{n} 남음 · {m}분 전 측정']],
    // 席窗工具列的狀態字、結果太大 / 沒存、跑中那張卡的小計(ws.js wkHtml / bigRowHtml / workSum / outFullHtml;b58db 12-17 r45 程式用字全翻第一批;9ad07 SPEC-tool-words)
    ['讀 {n} 檔', ['Read {n} files', '{n} 件のファイルを読んだ', '파일 {n}개 읽음']],
    ['查 {n} 次', ['Searched {n} times', '{n} 回検索', '{n}번 검색']],
    ['改 {n} 檔', ['Edited {n} files', '{n} 件のファイルを直した', '파일 {n}개 고침']],
    ['指令 {n} 個', ['{n} commands', 'コマンド {n} 件', '명령 {n}개']],
    ['…還有 {n} 個', ['…and {n} more', '…ほかに {n} 件', '…그 외 {n}개']],
    ['再看 {n} 行', ['Show {n} more lines', 'あと {n} 行見る', '{n}줄 더 보기']],
    ['只顯示到 {n} 行(還有 {m} 行沒顯示)', ['Showing up to {n} lines ({m} more not shown)', '{n} 行まで表示({m} 行は表示していません)', '{n}줄까지만 표시({m}줄은 표시 안 함)']],
    ['結果太大(約 {n} KB),已截斷,不顯示', ['Result too large (about {n} KB); cut and not shown', '結果が大きすぎます(約 {n} KB)。切り捨てたため表示しません', '결과가 너무 큽니다(약 {n} KB). 잘려서 표시하지 않습니다']],
    ['結果太大(約 {n} KB 以上),已截斷,不顯示', ['Result too large (over about {n} KB); cut and not shown', '結果が大きすぎます(約 {n} KB 以上)。切り捨てたため表示しません', '결과가 너무 큽니다(약 {n} KB 이상). 잘려서 표시하지 않습니다']],
    ['一則工具結果太大(約 {n} KB),已截斷,不顯示', ['A tool result was too large (about {n} KB); cut and not shown', 'ツールの結果が大きすぎます(約 {n} KB)。切り捨てたため表示しません', '도구 결과가 너무 큽니다(약 {n} KB). 잘려서 표시하지 않습니다']],
    ['一則工具結果太大(約 {n} KB 以上),已截斷,不顯示', ['A tool result was too large (over about {n} KB); cut and not shown', 'ツールの結果が大きすぎます(約 {n} KB 以上)。切り捨てたため表示しません', '도구 결과가 너무 큽니다(약 {n} KB 이상). 잘려서 표시하지 않습니다']],
    ['這一則很長(約 {n} KB),先沒讀全文', ['This one is long (about {n} KB); not read in full yet', 'この 1 件は長いため(約 {n} KB)、まだ全文を読んでいません', '이 항목은 깁니다(약 {n} KB). 아직 전체를 읽지 않았습니다']],
    // 停著的 AI 窗：剛開起來 / 已封存那一行(r40-stop.js;aeb5c r44 L1;b58db 12-17 r45)
    ['剛開起來:{x}(在左欄)', ['Just started: {x} (in the left column)', '起動しました:{x}(左の列にあります)', '방금 시작함: {x}(왼쪽 열에 있음)']],
    ['已封存:{x}(在 AI 頁找得回來)', ['Archived: {x} (you can find it again on the AI page)', 'アーカイブしました:{x}(AI ページで見つけられます)', '보관함: {x}(AI 페이지에서 다시 찾을 수 있음)']],
  ];
  // 同一個字在不同地方意思不同的,只在那個地方換(其他地方照中文):「關閉」在設定窗的關窗鈕是 Close,在互傳上限是「關掉」;小中大只換對話框的圖示大小
  const CTX = [
    ['關閉', '[data-a="closeov"]', ['Close', '閉じる', '닫기']],
    ['小', '.rmz', ['S', '小', '소']],
    ['中', '.rmz', ['M', '中', '중']],
    ['大', '.rmz', ['L', '大', '대']],
    ['小', '[data-r40fzs]', ['Small', '小', '작게']], // 佈景「字的大小」(r46)
    ['大', '[data-r40fzs]', ['Large', '大', '크게']],
    ['關掉', '[data-lbfx2]', ['Close', '閉じる', '닫기']],
  ];
  const LGS = { en: 0, ja: 1, ko: 2 };
  const lg = () => { const l = String(document.documentElement.lang || '').toLowerCase().split('-')[0]; return l in LGS ? LGS[l] : -1; };
  const esc = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const NUM = '([0-9][0-9.,:]*[A-Za-z%]*)';
  const PR = P.map(([zh, to]) => { const names = []; const re = new RegExp('^' + zh.split(/(\{[a-z]\})/).map((p) => (/^\{[a-z]\}$/.test(p) ? (names.push(p), /\{[nm]\}/.test(p) ? NUM : '(.+?)') : esc(p))).join('') + '$'); return [re, names, to, zh.replace(/\{[a-z]\}/g, '').length]; })
    .sort((a, b) => b[3] - a[3]); // 字面多的先比(「全部 {n} 位」比「{n} 位」先)
  // 英文單複數(aeb5c r42pre N、9ad07 派:「1 AIs」):表裡的英文一律寫複數，數字剛好是 1 才改單數;ja / ko 沒有單複數，照它們的寫法
  const SG = /(^|[^\d.,])1 (AI|seat|project|host|row|item|turn|reply|file|message|site)s\b/g, SG1 = /^(\s*)(AI|seat|project|host|row|item|turn|reply|file|message|site)s\b/;
  const sing = (out, i) => (i === 0 && typeof out === 'string' ? out.replace(SG, '$11 $2') : out);
  /** 一句:表裡有就換,帶數字 / 名字的照 P;都沒有回 null */
  function one(s, i) {
    if (Object.prototype.hasOwnProperty.call(T, s)) return T[s][i];
    for (const [re, names, to] of PR) {
      const m = re.exec(s); if (!m) continue;
      let out = to[i]; names.forEach((k, j) => { const v = m[j + 1], w = v.length < s.length ? one(v, i) : null; out = out.split(k).join(w == null ? v : w); });
      return sing(out, i);
    }
    // 用「 · 」串起來的(名字 · 狀態 · 說明):整句不在表裡時逐段換,換得到的段才換。第一段一律照留:頁面上這種句子第一段都是名字
    // (頭像提示「席名 · 閒置中 · …」、「席名 · 模型 · 模式 · 代號」),席叫「本機」也不換(9ad07 12-17:用位置標,不靠「表裡沒有」)
    if (s.includes(' · ')) { let hit = false; const o = s.split(' · ').map((p, j) => { const w = j > 0 && /[㐀-鿿]/.test(p) ? one(p, i) : null; if (w != null) hit = true; return w == null ? p : w; }); if (hit) return o.join(' · '); }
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
    if (i === 0 && out !== zh && SG1.test(out)) { const pv = n.previousSibling; if (pv && String(pv.textContent || '').trim() === '1') out = out.replace(SG1, '$1$2'); } // 「<b>1</b> 位 AI」:數字在前一格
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
