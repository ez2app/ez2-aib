// r40 左下「功能」四頁(外掛、佈景、SKILL、GitHub)的畫面:每一頁先說是什麼、什麼時候用，每一項有圖示、白話說明和狀態，四頁互切的按鈕固定在內容下面。
// - 這支只畫畫面。資料、開關、存檔、本人驗證都在原本那四支(r40-plug / r40-look / r40-skill / r40-gh);它們的 body() 看到這支在，就用這裡畫的，沒載到就照原本的畫。
// - 字四種語言一起放在下面的表，照 <html lang> 挑;這些塊標 data-no-t(r40-i18n 不再換)。沿用原本畫法的幾塊(外掛設定格、佈景的編輯格與自訂字級)放在外面，照舊由 r40-i18n 換。
// - 不知道的就寫不知道:舊格式外掛的真正原因、有沒有存 GitHub 權杖，後端現在都沒有給。
// - 圖示只在打開那一頁、滑過去、鍵盤停到時動一次;沒有定時器一直跑。樣式在 r40-four.css。
(function (root) {
  'use strict';
  const doc = root.document;
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  /* ---------- 字:每一句四種語言一起放，[繁中, English, 日本語, 한국어] ---------- */
  const X = {
    plug: ['外掛', 'Plugins', 'プラグイン', '플러그인'],
    theme: ['佈景', 'Theme', 'テーマ', '테마'],
    skill: ['SKILL', 'SKILL', 'SKILL', 'SKILL'],
    gh: ['GitHub', 'GitHub', 'GitHub', 'GitHub'],
    got: ['知道了，收起來', 'Got it, hide this', 'わかった、たたむ', '알겠어요, 접기'],
    what: ['說明', 'About', '説明', '설명'],
    when: ['什麼時候用', 'When to use it', '使うとき', '언제 쓰나요'],
    touch: ['碰得到什麼', 'What it can touch', '触れるもの', '접근하는 것'],
    cost: ['會不會花錢', 'Does it cost anything', 'お金や枠を使うか', '비용이 드나요'],
    where: ['在哪裡用', 'Where to find it', '使う場所', '어디서 쓰나요'],
    off: ['關掉會怎樣', 'If you turn it off', 'オフにすると', '끄면'],
    by: ['版本和作者', 'Version and maker', 'バージョンと作者', '버전과 만든 이'],
    more: ['詳情', 'Details', '詳細', '자세히'],
    less: ['收起詳情', 'Hide details', '詳細をたたむ', '접기'],
    go: ['帶我去', 'Take me there', 'そこへ移動', '이동하기'],
    on: ['開著', 'On', 'オン', '켜짐'],
    offs: ['沒開', 'Off', 'オフ', '꺼짐'],
    builtin: ['AIB 內建', 'Built into AIB', 'AIB 内蔵', 'AIB 내장'],
    find: ['找外掛', 'Find a plugin', 'プラグインを探す', '플러그인 찾기'],
    all: ['全部', 'All', 'すべて', '전체'],
    need: ['要處理', 'Needs a fix', '要対応', '확인 필요'],
    gneed: ['要處理', 'Needs a fix', '要対応', '확인 필요'],
    gon: ['正在用', 'In use', '使用中', '사용 중'],
    goff: ['可以打開', 'Ready to turn on', 'オンにできます', '켤 수 있어요'],
    gold: ['舊版外掛', 'Older plugins', '旧版プラグイン', '이전 버전 플러그인'],
    none: ['沒有符合的外掛', 'No plugin matches', '一致するプラグインはありません', '맞는 플러그인이 없어요'],
    free: ['不會。它不叫 AI，也不花錢。', 'No. It calls no AI and costs nothing.', 'いいえ。AI を呼ばず、費用もかかりません。', '아니요. AI를 부르지 않고 비용도 없어요.'],
    untold: ['它的說明檔沒有寫', 'Its description file does not say', '説明ファイルに書かれていません', '설명 파일에 적혀 있지 않아요'],
    newer: ['看有沒有新版', 'Check for updates', '新しい版を確認', '새 버전 확인'],
    addp: ['+ 找更多外掛', '+ Find more plugins', '+ プラグインを探す', '+ 플러그인 더 찾기'],
    legHead: ['讀不到新版說明檔，多半是舊版外掛', 'No new-style description file; most likely older plugins', '新しい形式の説明ファイルがなく、多くは旧版プラグインです', '새 형식의 설명 파일이 없어요. 대부분 이전 버전 플러그인이에요'],
    legSay: ['1.x 的外掛用的是舊格式，這一版還不能用。AIB 沒有動過這些檔案，不用現在處理。', '1.x plugins use the older format, and this version cannot run them yet. AIB has not touched the files, and nothing needs doing now.', '1.x のプラグインは古い形式で、この版ではまだ使えません。AIB はファイルに触れていないので、今は何もしなくて大丈夫です。', '1.x 플러그인은 옛 형식이라 이 버전에서는 아직 못 써요. AIB는 파일을 건드리지 않았고 지금 할 일도 없어요.'],
    legShow: ['看是哪幾個', 'Show them', 'どれかを見る', '어떤 것인지 보기'],
    legHide: ['收起來', 'Hide', 'たたむ', '접기'],
    nosay: ['還沒有說明', 'No description yet', 'まだ説明がありません', '아직 설명이 없어요'],
    fix: ['重新安裝', 'Reinstall', '再インストール', '다시 설치'],
    fixing: ['安裝中…', 'Installing…', 'インストール中…', '설치 중…'],
    fixed: ['重新裝好了', 'Reinstalled', '再インストールしました', '다시 설치했어요'],
    stuck: ['開著，但沒有在跑', 'On, but not running', 'オンですが動いていません', '켜졌지만 실행되지 않아요'],
    first1: ['第一次用，可以先開這兩個', 'New here? Start with these two', 'はじめてなら、まずこの 2 つ', '처음이라면 이 두 개부터'],
    first2: ['都不花錢，隨時可以關。', 'Both are free and can be turned off any time.', 'どちらも無料で、いつでもオフにできます。', '둘 다 무료이고 언제든 끌 수 있어요.'],
    err: ['外掛清單讀不到', 'The plugin list cannot be read', 'プラグインの一覧を読めません', '플러그인 목록을 읽을 수 없어요'],
    errs: ['已經開著的外掛不受影響，只是這裡看不到。過一下再試一次。', 'Plugins that are on are not affected; only this list is missing. Try again in a moment.', 'オンのプラグインに影響はなく、一覧が見えないだけです。少し待ってもう一度お試しください。', '켜져 있는 플러그인에는 영향이 없고 목록만 안 보여요. 잠시 후 다시 해 보세요.'],
    again: ['再讀一次', 'Read again', 'もう一度読む', '다시 읽기'],
    ground: ['底色', 'Background', '背景色', '배경색'],
    accent: ['重點色', 'Accent color', '強調色', '강조색'],
    accs: ['按鈕、選到的東西、等你處理的提醒，都用這個顏色。', 'Used for buttons, what you picked, and things waiting for you.', 'ボタン、選んだもの、あなたを待つ通知に使う色です。', '버튼, 선택한 것, 기다리는 알림에 이 색을 써요.'],
    size: ['字的大小', 'Text size', '文字の大きさ', '글자 크기'],
    own: ['＋ 自訂', '＋ Custom', '＋ カスタム', '＋ 직접 만들기'],
    auto: ['跟著電腦自動換深淺', 'Follow the computer’s light or dark mode', 'パソコンの明暗に合わせる', '컴퓨터의 밝기 모드 따르기'],
    autos: ['電腦切成深色，這裡就跟著變深。', 'When the computer turns dark, this turns dark too.', 'パソコンがダークになると、ここも暗くなります。', '컴퓨터가 어두워지면 여기도 어두워져요.'],
    back: ['換回剛才的', 'Undo this change', 'さっきの見た目に戻す', '방금 전으로 되돌리기'],
    changed: ['已經換好了，不喜歡可以換回去。', 'Changed. You can go back if you don’t like it.', '変更しました。気に入らなければ戻せます。', '바꿨어요. 마음에 안 들면 되돌릴 수 있어요.'],
    look: ['現在看起來像這樣', 'This is how it looks now', '今の見た目', '지금은 이렇게 보여요'],
    sm1: ['官網首頁改好了，要不要看一下？', 'The home page is done. Want to take a look?', 'トップページができました。見ますか？', '첫 화면을 고쳤어요. 볼까요?'],
    sm2: ['好，先給我看手機版。', 'Yes, show me the phone version first.', 'はい、まずスマホ版を見せて。', '네, 휴대폰 화면부터 보여 줘요.'],
    wait: ['等你', 'Waiting for you', 'あなた待ち', '기다리는 중'],
    cancel: ['取消', 'Cancel', 'キャンセル', '취소'],
    reach: ['誰讀得到', 'Who can read them', '読める AI', '읽을 수 있는 AI'],
    reachs: ['現在只有 Claude 會照著做。Codex、Copilot、Grok、Antigravity 還讀不到。', 'For now only Claude follows them. Codex, Copilot, Grok and Antigravity cannot read them yet.', '今は Claude だけが従います。Codex、Copilot、Grok、Antigravity はまだ読めません。', '지금은 Claude만 따라 해요. Codex, Copilot, Grok, Antigravity는 아직 읽지 못해요.'],
    gwait: ['等你看過', 'Waiting for your review', 'あなたの確認待ち', '확인을 기다려요'],
    gmine: ['你的技能', 'Your skills', 'あなたのスキル', '내 스킬'],
    gaib: ['AIB 送的，每一席 Claude 都有', 'From AIB, in every Claude seat', 'AIB 付属。すべての Claude の席にあります', 'AIB 기본 제공, 모든 Claude 자리에 있어요'],
    always: ['一直開著', 'Always on', '常にオン', '항상 켜짐'],
    say: ['你可以這樣說', 'You can say', 'こう話しかけます', '이렇게 말해요'],
    newv: ['有新版，等你看過。AIB 開的席位還在用你上次看過的那一份；你在 AIB 外面自己開的 Claude 已經讀到新的。', 'A newer version is waiting for your review. Seats opened by AIB still use the one you last reviewed; a Claude you open outside AIB already reads the new one.', '新しい版があり、あなたの確認待ちです。AIB が開いた席は前回確認した版を使っています。AIB の外で自分で開いた Claude は、もう新しい版を読んでいます。', '새 버전이 확인을 기다려요. AIB가 연 자리는 마지막으로 확인한 버전을 쓰고, AIB 밖에서 직접 연 Claude는 이미 새 버전을 읽고 있어요.'],
    seen: ['看改了什麼', 'See what changed', '変更点を見る', '바뀐 점 보기'],
    read: ['看內容', 'Read it', '内容を見る', '내용 보기'],
    olds: ['以前的版本', 'Earlier versions', '以前の版', '이전 버전'],
    rm: ['拿掉', 'Remove', '取り除く', '빼기'],
    adds: ['+ 新增技能', '+ Add a skill', '+ スキルを追加', '+ 스킬 추가'],
    local: ['這一份不是 AIB 放的，這裡只能看，不能開關。', 'AIB did not put this one here, so it can be viewed but not switched.', 'AIB が置いたものではないため、見るだけで切り替えはできません。', 'AIB가 넣은 것이 아니라 볼 수만 있고 켜고 끌 수는 없어요.'],
    viewonly: ['只能看', 'View only', '表示のみ', '보기만'],
    nosk: ['你還沒有自己的技能', 'You have no skills of your own yet', '自分のスキルはまだありません', '아직 내 스킬이 없어요'],
    nosks: ['同一件事你對 AI 講過三次，就值得寫成一個技能。', 'If you have explained the same thing to an AI three times, it is worth a skill.', '同じことを AI に 3 回説明したら、スキルにする価値があります。', '같은 걸 AI에게 세 번 설명했다면 스킬로 만들 만해요.'],
    steps: ['三步就能用', 'Three steps to set it up', '3 ステップで使えます', '세 단계면 쓸 수 있어요'],
    st1: ['告訴 AIB 程式放在哪個資料夾', 'Tell AIB which folder your code is in', 'コードのあるフォルダを AIB に教える', '코드가 있는 폴더를 AIB에 알려 주기'],
    st2: ['給 AIB 一把這個倉庫專用的鑰匙（權杖）', 'Give AIB a key for that repository only (a token)', 'そのリポジトリ専用の鍵（トークン）を AIB に渡す', '그 저장소 전용 열쇠(토큰)를 AIB에 주기'],
    st3: ['開 AI 席位時，選這個倉庫', 'Pick this repository when you open an AI seat', 'AI の席を開くときに、このリポジトリを選ぶ', 'AI 자리를 열 때 이 저장소 고르기'],
    done: ['做好了', 'Done', '完了', '완료'],
    next: ['下一步', 'Next', '次はここ', '다음 단계'],
    safe: ['AIB 只會送到新的分支，不會直接改你的主線。每一次送出去，都要你本人確認。', 'AIB only sends to a new branch and never changes your main branch directly. Every send needs your own confirmation.', 'AIB は新しいブランチにだけ送り、メインを直接変えません。送るたびにあなた本人の確認が必要です。', 'AIB는 새 브랜치에만 보내고 메인을 직접 바꾸지 않아요. 보낼 때마다 본인 확인이 필요해요.'],
    repos: ['連上的倉庫', 'Connected repositories', 'つないだリポジトリ', '연결된 저장소'],
    getk: ['存權杖', 'Add a token', 'トークンを保存', '토큰 저장'],
    chk: ['換一把權杖', 'Replace the token', 'トークンを交換', '토큰 바꾸기'],
    addr: ['+ 連一個倉庫', '+ Connect a repository', '+ リポジトリをつなぐ', '+ 저장소 연결'],
    norepo: ['還沒有連任何倉庫', 'No repository connected yet', 'まだつないだリポジトリはありません', '아직 연결된 저장소가 없어요'],
    norepos: ['程式沒有放在 GitHub 的話，這一頁可以不用管。', 'If your code is not on GitHub, you can ignore this page.', 'コードを GitHub に置いていなければ、このページは使わなくて大丈夫です。', '코드를 GitHub에 두지 않는다면 이 화면은 신경 쓰지 않아도 돼요.'],
    key1: ['權杖存好了', 'Token saved', 'トークン保存済み', '토큰 저장됨'],
    keyq: ['這裡還讀不到有沒有存過權杖', 'This page cannot tell yet whether a token is saved', 'トークンを保存済みかは、まだここでは分かりません', '토큰이 저장됐는지는 아직 여기서 알 수 없어요'],
    nosum: ['AIB 沒辦法確認它的程式是不是裝進來時的那一份，所以先不執行。重新安裝會從官方目錄下載一份。', 'AIB cannot tell whether its program is the one that was installed, so it does not run it. Reinstalling downloads it from the official list.', 'インストール時と同じプログラムか確認できないため、実行を止めています。再インストールすると公式の一覧から入れ直します。', '설치할 때의 프로그램과 같은지 확인할 수 없어 실행하지 않아요. 다시 설치하면 공식 목록에서 받아요.'],
    nofix: ['官方目錄裡沒有它，這裡沒辦法重新安裝。', 'It is not on the official list, so it cannot be reinstalled here.', '公式の一覧にないため、ここでは再インストールできません。', '공식 목록에 없어서 여기서는 다시 설치할 수 없어요.'],
    same: ['和 AIB 內建的外掛同名，所以沒有用它。內建的照常能用。', 'It has the same name as one of AIB’s own plugins, so it is not used. The built-in one works as usual.', 'AIB 内蔵のプラグインと同じ名前なので使っていません。内蔵のものは普段どおり使えます。', 'AIB 내장 플러그인과 이름이 같아 쓰지 않아요. 내장된 것은 그대로 쓸 수 있어요.'],
    swbad: ['外掛的開關紀錄讀不懂，所以現在全部當成關，這裡也不能切換。', 'The record of plugin switches cannot be read, so every plugin counts as off and cannot be switched here.', 'スイッチの記録を読めないため、すべてオフとして扱い、ここでは切り替えられません。', '스위치 기록을 읽을 수 없어 모두 꺼진 것으로 보고, 여기서는 바꿀 수 없어요.'],
    nopl: ['還沒有裝任何外掛', 'No plugin installed yet', 'まだプラグインはありません', '아직 설치된 플러그인이 없어요'],
    busy: ['改動中…', 'Changing…', '変更中…', '바꾸는 중…'],
    mktL: ['正在讀官方外掛目錄…', 'Reading the official plugin list…', '公式の一覧を読んでいます…', '공식 목록을 읽는 중…'],
    mktT: ['官方外掛目錄', 'Official plugin list', '公式プラグイン一覧', '공식 플러그인 목록'],
    mktN: ['目前沒有可以安裝的外掛', 'Nothing to install right now', '今はインストールできるものがありません', '지금은 설치할 플러그인이 없어요'],
    mktOld: ['這一版 AIB 還不能從這裡找外掛', 'This version of AIB cannot look for plugins here yet', 'この版の AIB ではまだここから探せません', '이 버전의 AIB에서는 아직 여기서 찾을 수 없어요'],
    have: ['已裝，是最新的', 'Installed, up to date', 'インストール済み・最新', '설치됨, 최신'],
    upd: ['有新版', 'Update available', '新しい版があります', '새 버전 있음'],
    can: ['可以安裝', 'Ready to install', 'インストールできます', '설치할 수 있어요'],
    cannot: ['這個系統還不能用', 'Not available for this system yet', 'このシステムではまだ使えません', '이 시스템에서는 아직 못 써요'],
    paid: ['付費', 'Paid', '有料', '유료'],
    ins: ['安裝', 'Install', 'インストール', '설치'],
    up: ['更新', 'Update', '更新', '업데이트'],
    insing: ['安裝中…', 'Installing…', 'インストール中…', '설치 중…'],
    unk: ['說明檔寫了這裡不認得的權限：', 'Its file asks for something this page does not know: ', 'このページが知らない権限が書かれています：', '이 화면이 모르는 권한이 적혀 있어요: '],
    quota: ['會用到你的 AI 額度', 'It uses your AI quota', 'AI の利用枠を使います', 'AI 사용량을 써요'],
    money: ['會花錢', 'It costs money', '費用がかかります', '돈이 들어요'],
    edit: ['改現在選的這一個', 'Edit the one selected now', '今選んでいるものを編集', '지금 고른 것 편집'],
    newk: ['新技能，等你看過。AIB 開的席位還沒有用它；你在 AIB 外面自己開的 Claude 已經讀得到。', 'A new skill is waiting for your review. Seats opened by AIB do not use it yet; a Claude you open outside AIB can already read it.', '新しいスキルで、あなたの確認待ちです。AIB が開いた席はまだ使っていません。AIB の外で自分で開いた Claude は、もう読めます。', '새 스킬이 확인을 기다려요. AIB가 연 자리는 아직 쓰지 않지만, AIB 밖에서 직접 연 Claude는 이미 읽을 수 있어요.'],
    reachno: ['AIB 開的席位目前還讀不到，只有你在 AIB 外面自己開的 Claude 會照著做。', 'Seats opened by AIB cannot read them yet; only a Claude you open outside AIB follows them.', 'AIB が開いた席はまだ読めません。AIB の外で自分で開いた Claude だけが従います。', 'AIB가 연 자리는 아직 읽지 못해요. AIB 밖에서 직접 연 Claude만 따라 해요.'],
    refused: ['這份技能開頭有 AIB 不收的設定，所以不能打開。', 'This skill starts with a setting AIB does not accept, so it cannot be turned on.', 'AIB が受け付けない設定が先頭にあるため、オンにできません。', 'AIB가 받지 않는 설정이 맨 앞에 있어 켤 수 없어요.'],
    skerr: ['技能清單讀不到', 'The skill list cannot be read', 'スキルの一覧を読めません', '스킬 목록을 읽을 수 없어요'],
    skerrs: ['已經給 AI 用的技能不受影響，只是這裡看不到。', 'Skills already in use are not affected; only this list is missing.', '使用中のスキルに影響はなく、一覧が見えないだけです。', '쓰고 있는 스킬에는 영향이 없고 목록만 안 보여요.'],
    load: ['讀取中…', 'Loading…', '読み込み中…', '읽는 중…'],
    close: ['關掉', 'Close', '閉じる', '닫기'],
    textof: ['內容', 'Contents', '内容', '내용'],
    cannotread: ['讀不到內容', 'The contents cannot be read', '内容を読めません', '내용을 읽을 수 없어요'],
    vnow: ['現在用的', 'In use now', '使用中', '지금 쓰는 것'],
    vback: ['換回這一版', 'Go back to this one', 'この版に戻す', '이 버전으로 되돌리기'],
    vnone: ['還沒有以前的版本', 'No earlier version yet', '以前の版はまだありません', '아직 이전 버전이 없어요'],
    vsay: ['換回去要你本人確認。換好以後，開著的技能會先關掉，你看過再打開。', 'Going back needs your own confirmation. A skill that is on is turned off afterwards, until you look and turn it on again.', '戻すにはあなた本人の確認が必要です。戻したあと、オンのスキルはいったんオフになるので、確認してからオンにしてください。', '되돌리려면 본인 확인이 필요해요. 되돌린 뒤에는 켜져 있던 스킬이 꺼지니, 보고 다시 켜세요.'],
    vdrop: ['版本已經滿了，換回去時最舊的這一版會刪掉，救不回來：', 'The versions are full. Going back deletes the oldest one for good: ', '版がいっぱいです。戻すと一番古い版が完全に消えます：', '버전이 가득 찼어요. 되돌리면 가장 오래된 버전이 완전히 지워져요: '],
    vlines: ['多 {a} 行、少 {b} 行', '{a} lines added, {b} removed', '{a} 行増、{b} 行減', '{a}줄 늘고 {b}줄 줄었어요'],
    vdone: ['換好了。這個技能先關著，看過再打開。', 'Done. The skill is off for now; look at it and turn it on again.', '完了しました。スキルはいったんオフです。確認してからオンにしてください。', '됐어요. 스킬은 꺼 두었으니 보고 다시 켜세요.'],
    vdone2: ['換好了。', 'Done.', '完了しました。', '됐어요.'],
    rmq: ['要拿掉這個技能嗎？', 'Remove this skill?', 'このスキルを取り除きますか？', '이 스킬을 뺄까요?'],
    rms: ['它會搬到 AIB 的技能垃圾桶，不會馬上刪掉。AI 之後不再照著做。這一步要你本人確認。', 'It moves to AIB’s skill trash and is not deleted right away. AI stops following it. This needs your own confirmation.', 'AIB のスキル用ごみ箱に移り、すぐには消えません。AI は従わなくなります。あなた本人の確認が必要です。', 'AIB의 스킬 휴지통으로 옮기고 바로 지우지 않아요. AI는 더 이상 따라 하지 않아요. 본인 확인이 필요해요.'],
    rmd: ['拿掉了，在技能垃圾桶裡。', 'Removed; it is in the skill trash.', '取り除きました。スキル用ごみ箱にあります。', '뺐어요. 스킬 휴지통에 있어요.'],
    fail: ['沒有做成：', 'It did not work: ', 'できませんでした：', '되지 않았어요: '],
    pages: ['功能的四頁', 'The four tools pages', '機能の 4 ページ', '기능 네 화면'],
    gone: ['它的程式檔不見了，所以沒有在跑。重新安裝會從官方目錄下載一份。', 'Its program file is gone, so it is not running. Reinstalling downloads it from the official list.', 'プログラムのファイルが見つからないため、動いていません。再インストールすると公式の一覧から入れ直します。', '프로그램 파일이 없어져서 실행되지 않아요. 다시 설치하면 공식 목록에서 내려받아요.'],
    differs: ['它的程式和裝進來時登記的不一樣，可能被改過，所以 AIB 不執行。不是你改的話，重新安裝會換成官方那一份。', 'Its program is not the one recorded when it was installed and may have been changed, so AIB does not run it. If you did not change it, reinstalling puts the official one back.', 'プログラムがインストール時の記録と違い、変更された可能性があるため、AIB は実行しません。自分で変えていなければ、再インストールで公式のものに戻せます。', '프로그램이 설치할 때 기록한 것과 달라요. 누가 바꿨을 수 있어서 AIB는 실행하지 않아요. 직접 바꾼 게 아니라면 다시 설치해 공식 것으로 되돌리세요.'],
    notyet: ['裝好了，但它還是沒有在跑。原因寫在它的卡片上。', 'Installed, but it is still not running. The reason is on its card.', 'インストールしましたが、まだ動いていません。理由はカードに書いてあります。', '설치했지만 아직 실행되지 않아요. 이유는 카드에 적혀 있어요.'],
    maybe: ['做過就跳過', 'Skip if done', '済んでいれば飛ばす', '했다면 건너뛰기'],
    ext: ['這個檔案在 AIB 外面被改過，現在用的不是下面任何一版。換回去的話，那些修改會不見，救不回來。要留的話，先把內容複製出來。', 'This file was changed outside AIB, so what is in use now is none of the versions below. Going back loses that change for good. Copy the text first if you want to keep it.', 'このファイルは AIB の外で変更されていて、今使っている内容は下のどの版とも違います。戻すとその変更は完全に消えます。残したいときは、先に内容をコピーしてください。', '이 파일은 AIB 밖에서 바뀌어서 지금 쓰는 내용은 아래 어느 버전과도 달라요. 되돌리면 그 변경은 완전히 사라져요. 남기려면 먼저 내용을 복사해 두세요.'],
    vlast: ['AIB 記到的最後一版', 'Last one AIB recorded', 'AIB が記録した最後の版', 'AIB가 기록한 마지막 버전'],
    wchg: ['內容剛才又被改過，請關掉這個窗再看一次。', 'The text was just changed again. Close this and look at it once more.', '内容がまた変更されました。この画面を閉じて、もう一度確認してください。', '내용이 방금 또 바뀌었어요. 이 창을 닫고 다시 확인하세요.'],
    wfull: ['版本已經存滿了，這一版放不進去。', 'The version list is full, so this one cannot be added.', '版がいっぱいで、これ以上追加できません。', '버전이 가득 차서 더 넣을 수 없어요.'],
    wold: ['那一版的檔案讀不到或不對，沒有換。', 'That version cannot be read or does not match its record. Nothing changed.', 'その版を読めないか、記録と一致しません。何も変えていません。', '그 버전을 읽을 수 없거나 기록과 달라요. 바뀐 것은 없어요.'],
    wany: ['AIB 沒有收下這個動作，沒有改到東西。', 'AIB did not accept this, and nothing changed.', 'AIB が受け付けなかったため、何も変わっていません。', 'AIB가 받아들이지 않아 바뀐 것은 없어요.'],
    wunk: ['不確定有沒有做成。清單已經重新讀過，請關掉這個窗，看看現在是什麼樣子。', 'It is not clear whether this went through. The list has been read again; close this and check how it looks now.', '完了したか確認できません。一覧を読み直したので、この画面を閉じて今の状態を確認してください。', '되었는지 확실하지 않아요. 목록을 다시 읽었으니 이 창을 닫고 지금 상태를 확인하세요.'],
    ext1: ['這個檔案在 AIB 外面被改過，和 AIB 記到的那一版不一樣。AIB 沒有別的版本可以換回去。', 'This file was changed outside AIB and differs from the version AIB recorded. AIB has no other version to go back to.', 'このファイルは AIB の外で変更され、AIB が記録した版と違います。戻せるほかの版はありません。', '이 파일은 AIB 밖에서 바뀌어 AIB가 기록한 버전과 달라요. 되돌릴 다른 버전은 없어요.'],
  };
  // 每一頁開頭的介紹:i 圖示、t 標題、s 是什麼、w 什麼時候用
  const INTRO = {
    plug: { i: 'plug', t: ['外掛替 AIB 多加一項本事', 'A plugin gives AIB one more ability', 'プラグインは AIB にできることを増やします', '플러그인은 AIB에 기능을 하나 더해요'], s: ['像手機裝 App。打開就能用，關掉就收起來。', 'Like an app on a phone. Turn it on to use it, turn it off to put it away.', 'スマホのアプリと同じです。オンで使え、オフでしまえます。', '휴대폰 앱과 같아요. 켜면 쓰고, 끄면 치워 둘 수 있어요.'], w: ['想讓 AIB 多做一件事，例如清空間、看主機忙不忙。', 'When you want AIB to do one more thing, such as free up space or watch your hosts.', '空き容量を増やす、ホストの様子を見るなど、もう 1 つ任せたいとき。', '공간 정리나 호스트 확인처럼 한 가지를 더 맡기고 싶을 때.'] },
    theme: { i: 'theme', t: ['佈景只換顏色和字的大小', 'Theme changes only colors and text size', 'テーマで変わるのは色と文字の大きさだけ', '테마는 색과 글자 크기만 바꿔요'], s: ['按下去馬上看得到，不會動到你的席位、對話和檔案。', 'You see it at once. Your seats, chats and files are not touched.', '押すとすぐ反映されます。席、会話、ファイルはそのままです。', '누르면 바로 보여요. 자리, 대화, 파일은 그대로예요.'], w: ['覺得太亮、太暗，或字太小看不清楚。', 'When it is too bright, too dark, or the text is too small.', 'まぶしい、暗い、文字が小さいと感じるとき。', '너무 밝거나 어둡거나 글자가 작을 때.'] },
    skill: { i: 'skill', t: ['技能是一份寫好的做法', 'A skill is a written way of doing something', 'スキルは書いておいた手順です', '스킬은 미리 적어 둔 방법이에요'], s: ['AI 遇到對得上的事就照著做，你不用每次重講一遍。', 'When a task fits, the AI follows it, so you need not explain again.', '合う仕事が来ると AI がそのとおりに進めるので、毎回説明しなくて済みます。', '맞는 일이 오면 AI가 그대로 해서 매번 다시 설명하지 않아도 돼요.'], w: ['同一件事，你已經對 AI 講過三次。', 'When you have explained the same thing to an AI three times.', '同じことを AI に 3 回説明したとき。', '같은 일을 AI에게 세 번째 설명하고 있을 때.'] },
    gh: { i: 'gh', t: ['GitHub 是放程式的網站', 'GitHub is a website that keeps your code', 'GitHub はコードを置くサイトです', 'GitHub는 코드를 보관하는 사이트예요'], s: ['連上以後，AI 改好的程式可以送上去，開一張「請你看過再合併」的單子（PR）。', 'Once connected, code the AI changed can be sent there as a request for you to review before merging (a PR).', 'つなぐと、AI が直したコードを送り、「確認してから取り込む」依頼（PR）を作れます。', '연결하면 AI가 고친 코드를 보내고, 확인한 뒤 합치는 요청(PR)을 만들 수 있어요.'], w: ['你的程式已經放在 GitHub。沒有的話，這一頁可以不用管。', 'When your code is already on GitHub. If not, you can ignore this page.', 'コードがすでに GitHub にあるとき。なければこのページは不要です。', '코드가 이미 GitHub에 있을 때. 없다면 이 화면은 넘어가도 돼요.'] },
  };
  // 權限的白話(字表 = crates/aib-plugin/src/info.rs 的 PERMISSIONS;不在表上的照原字寫出來)
  const PERM = {
    'files.delete.listed': ['只清它自己清單上的暫存檔', 'Cleans only the cache files on its own list', '自分の一覧にある一時ファイルだけを片づける', '자기 목록에 있는 임시 파일만 정리'],
    'processes.priority': ['調整 AIB 自己開的程式快慢', 'Slows or speeds programs AIB started', 'AIB が起動したプログラムの優先度を調整', 'AIB가 켠 프로그램의 우선순위 조정'],
    'seats.close.idle': ['收起閒著的席位（你確認才做）', 'Closes idle seats (only after you confirm)', '使っていない席を閉じる（あなたの確認後だけ）', '쉬는 자리 닫기(확인한 뒤에만)'],
    'accounts.relay': ['換用下一個 AI 帳號', 'Switches to the next AI account', '次の AI アカウントに切り替える', '다음 AI 계정으로 바꾸기'],
    'seats.message': ['替你對 AI 說你寫好的話', 'Says the sentences you wrote to an AI', 'あなたが書いた言葉を AI に伝える', '미리 써 둔 말을 AI에게 전하기'],
    'hosts.read': ['讀其他主機的狀態', 'Reads the status of other hosts', 'ほかのホストの状態を読む', '다른 호스트 상태 읽기'],
    'limits.write': ['改主機的空間提醒門檻', 'Changes the hosts’ low-space limit', 'ホストの空き容量のしきい値を変える', '호스트 저장 공간 기준 변경'],
    'files.read.home': ['讀你的個人資料夾（只讀，不改）', 'Reads your home folder (read only)', 'ホームフォルダを読む（読み取りのみ）', '홈 폴더 읽기(읽기만)'],
    'library.set': ['換第二大腦的資料夾（要你本人確認）', 'Changes the second-brain folder (needs your confirmation)', '第二の脳のフォルダを変える（本人確認が必要）', '두 번째 두뇌 폴더 변경(본인 확인 필요)'],
    'seats.drive.flow': ['派工作給 AI 席位', 'Gives work to AI seats', 'AI の席に仕事を割り当てる', 'AI 자리에 일 맡기기'],
    'seats.message': ['替 BOT 席位送信、收信', 'Sends and receives messages for bot seats', 'BOT の席のメッセージを送受信する', '봇 자리의 메시지 보내고 받기'],
  };
  // 認得的外掛:意思照 plugins_page.rs 各自的說明檔改寫。n 名稱 s 做什麼 w 什麼時候用 at 在哪裡用 o 關掉會怎樣 c 花不花錢 x 另外碰得到的 p 權限 st 第一次用先推薦
  const PLUGS = [
    { id: 'aib-skipstop', n: ['省時外掛', 'Time saver', '時短プラグイン', '시간 절약 플러그인'], s: ['略過不必重跑的檢查，提早擋下一定會失敗的步驟，並記下省了多少時間。', 'Skips checks that need not run again, stops steps sure to fail, and keeps count of the time saved.', 'やり直す必要のない検査を省き、必ず失敗する手順を早めに止め、節約した時間を記録します。', '다시 안 해도 되는 검사를 건너뛰고, 실패할 단계를 미리 막고, 아낀 시간을 기록해요.'], w: ['AI 常常在跑程式測試的時候。', 'When your AIs often run code tests.', 'AI がよくテストを走らせるとき。', 'AI가 코드 테스트를 자주 돌릴 때.'], p: [] },
    { id: 'disk-clean', st: 1, n: ['清理空間', 'Disk cleanup', 'ディスクの整理', '디스크 정리'], s: ['找出 AI 工具留下的舊版本、下載暫存和紀錄檔。你勾選、確認後才搬進垃圾桶，7 天後才真的刪。', 'Finds old versions, download caches and logs left by AI tools. Only what you tick and confirm goes to the trash, and it is deleted after 7 days.', 'AI ツールが残した古い版、キャッシュ、ログを探します。選んで確認したものだけをごみ箱へ移し、7 日後に削除します。', 'AI 도구가 남긴 이전 버전, 캐시, 로그를 찾아요. 고르고 확인한 것만 휴지통으로 옮기고 7일 뒤에 지워요.'], w: ['電腦空間快滿的時候。', 'When the computer is running out of space.', '空き容量が少なくなったとき。', '저장 공간이 거의 찼을 때.'], at: ['對話框上面那一排的「空間」', '“Space” in the row above the chat', '会話の上の列にある「空き容量」', '대화 위쪽 줄의 “공간”'], p: ['files.delete.listed'] },
    { id: 'aib-host', n: ['AIB 主機', 'AIB Hosts', 'AIB ホスト', 'AIB 호스트'], s: ['看每台主機忙不忙、空間剩多少、誰在用。你看著的時候才去量。', 'Shows how busy each host is, its free space and who is using it. It measures only while you look.', '各ホストの忙しさ、空き容量、使用中の人を表示します。見ているあいだだけ測ります。', '호스트가 얼마나 바쁜지, 남은 공간, 누가 쓰는지 보여 줘요. 보고 있을 때만 측정해요.'], w: ['你有不只一台電腦讓 AI 做事。', 'When more than one computer works for your AIs.', 'AI に使わせるパソコンが 2 台以上あるとき。', 'AI가 쓰는 컴퓨터가 두 대 이상일 때.'], at: ['輸入框右上角的那排小電腦', 'The small computers at the top right of the input box', '入力欄の右上に並ぶ小さなパソコン', '입력창 오른쪽 위의 작은 컴퓨터들'], o: ['那排小電腦會一起收起來。', 'Those small computers go away with it.', '小さなパソコンの列も一緒に消えます。', '작은 컴퓨터 줄도 함께 사라져요.'], p: ['hosts.read', 'limits.write'] },
    { id: 'ai-dev-flow', n: ['AI 開發流程', 'AI Dev Flow', 'AI 開発フロー', 'AI 개발 플로우'], s: ['把一件大事拆成小項目，AI 一步一步做、互相檢查，最後由你驗收。', 'Splits a big job into small items. AIs work through them, check each other, and you do the final check.', '大きな仕事を小さく分け、AI が順に進めて互いに確認し、最後はあなたが確かめます。', '큰 일을 작게 나눠 AI가 차례로 하고 서로 검토한 뒤 마지막은 직접 확인해요.'], w: ['事情要做好幾天，想看得到做到哪。', 'When the job takes days and you want to see progress.', '数日かかる仕事で、進み具合を見たいとき。', '며칠 걸리는 일의 진행을 보고 싶을 때.'], at: ['左邊欄的「專案」', '“Projects” in the left column', '左の列の「プロジェクト」', '왼쪽 목록의 “프로젝트”'], o: ['正在做的流程會先停下來，左邊欄「專案」的開發流程也會收起來。', 'Flows in progress stop for now, and the flow under “Projects” in the left column goes away.', '進行中のフローはいったん止まり、左の列「プロジェクト」の開発フローも消えます。', '진행 중인 플로우가 일단 멈추고, 왼쪽 “프로젝트”의 개발 플로우도 사라져요.'], c: ['外掛本身不花錢，但 AI 做事會用到你的額度。', 'The plugin is free, but the AIs’ work uses your quota.', 'プラグインは無料ですが、AI の作業にはあなたの利用枠を使います。', '플러그인은 무료지만 AI 작업에는 사용량이 들어요.'], p: ['seats.drive.flow'] },
    { id: 'perf-thermal', st: 1, n: ['效能與溫度', 'Performance and heat', 'パフォーマンスと温度', '성능과 온도'], s: ['電腦太熱或記憶體不夠時，把 AIB 自己開的程式放慢一點，太熱就先不開新席位。', 'When the computer is hot or short of memory, slows the programs AIB started. Too hot, and no new seat opens.', '熱いときやメモリ不足のとき、AIB が起動したプログラムを控えめにし、熱すぎれば新しい席を開きません。', '컴퓨터가 뜨겁거나 메모리가 모자라면 AIB가 켠 프로그램을 늦추고, 너무 뜨거우면 새 자리를 열지 않아요.'], w: ['一次開很多 AI，風扇一直轉。', 'When many AIs run at once and the fan keeps spinning.', '一度に多くの AI を動かし、ファンが回り続けるとき。', 'AI를 많이 켜서 팬이 계속 돌 때.'], p: ['processes.priority', 'seats.close.idle'] },
    { id: 'account-relay', n: ['多帳號接力', 'Account relay', 'アカウントリレー', '계정 릴레이'], s: ['同一家 AI 先登入好幾個帳號，一個用到上限，新開的席位就改用下一個。', 'Sign in to several accounts of one AI. When one hits its limit, newly opened seats use the next.', '同じ AI の複数アカウントにログインしておくと、上限に達したら新しい席は次を使います。', '같은 AI의 계정을 여러 개 로그인해 두면, 한도에 닿았을 때 새 자리는 다음 계정을 써요.'], w: ['同一家 AI 你有兩個以上的帳號。', 'When you have two or more accounts with the same AI.', '同じ AI のアカウントが 2 つ以上あるとき。', '같은 AI 계정이 두 개 이상일 때.'], at: ['左下角「AI 登入」', '“AI login” at the bottom left', '左下の「AI ログイン」', '왼쪽 아래 “AI 로그인”'], c: ['外掛本身不花錢，但會接著用下一個帳號的額度。', 'The plugin is free, but it goes on to use the next account’s quota.', 'プラグインは無料ですが、次のアカウントの利用枠を使います。', '플러그인은 무료지만 다음 계정의 사용량을 써요.'], p: ['accounts.relay'] },
    { id: 'aib-schedule', n: ['AIB 排程', 'AIB Schedule', 'AIB スケジュール', 'AIB 예약'], s: ['時間到了，替你對一位 AI 說一句你寫好的話。', 'When the time comes, it says a sentence you wrote to one AI for you.', '時間になると、あなたが書いておいた一言を 1 人の AI に伝えます。', '시간이 되면 미리 써 둔 말을 AI 한 명에게 대신 전해요.'], w: ['每天早上要整理一次，或想讓 AI 每隔一陣子回報。', 'When something needs doing every morning, or an AI should report every so often.', '毎朝の整理や、AI に定期的に報告してほしいとき。', '매일 아침 정리하거나 AI에게 가끔씩 보고받고 싶을 때.'], at: ['打開後，左邊欄和上方會多一個「排程」。目前只有 Mac 能用。', '“Schedule” appears in the left column and at the top once it is on. Mac only for now.', 'オンにすると、左の列と上に「スケジュール」が出ます。今は Mac だけです。', '켜면 왼쪽 목록과 위쪽에 “예약”이 생겨요. 지금은 Mac에서만 써요.'], o: ['不會再送。設好的排程都留著，但關著時錯過的不會補。', 'Nothing more is sent. Your schedules stay, but what was missed while it was off is not made up.', 'もう送りません。設定は残りますが、オフの間に逃した分は送り直しません。', '더 보내지 않아요. 예약은 남지만 꺼진 동안 놓친 것은 다시 보내지 않아요.'], c: ['外掛本身不花錢，但 AI 照那句話做事會用到你的額度。', 'The plugin is free, but what the AI does with that sentence uses your quota.', 'プラグインは無料ですが、その一言で AI が作業すると利用枠を使います。', '플러그인은 무료지만 그 말대로 AI가 일하면 사용량을 써요.'], x: ['新增和修改排程，都要你按指紋', 'Adding or changing a schedule needs your fingerprint', '予定の追加と変更には、あなたの指紋が必要です', '예약을 추가하거나 바꾸려면 지문 확인이 필요해요'], p: ['seats.message'] },
    { id: 'aib-brain-lib', n: ['第二大腦庫', 'Second-brain library', '第二の脳ライブラリ', '두 번째 두뇌 라이브러리'], s: ['設定第二大腦放在哪個資料夾。找不到時可以幫你掃，或新開一個。', 'Sets which folder holds your second brain. If none is found, it can scan for one or make a new one.', '第二の脳を置くフォルダを決めます。見つからなければ探すか、新しく作ります。', '두 번째 두뇌를 둘 폴더를 정해요. 없으면 찾아 주거나 새로 만들어요.'], w: ['第一次用第二大腦，或想換資料夾。', 'The first time you use the second brain, or to move it.', 'はじめて使うとき、またはフォルダを変えたいとき。', '처음 쓰거나 폴더를 바꾸고 싶을 때.'], p: ['files.read.home', 'library.set'] },
    { id: 'duet-mailbox', n: ['BOT 串接', 'Bot connections', 'BOT 連携', '봇 연결'], s: ['讓外面的 BOT（例如 Claude Duet）也有一個席位，AIB 替它送信、收回覆。', 'Gives an outside bot, such as Claude Duet, a seat. AIB sends its messages and brings back replies.', 'Claude Duet など外部の BOT にも席を用意し、AIB が送信と返信の受け取りをします。', 'Claude Duet 같은 외부 봇에게도 자리를 주고, AIB가 메시지를 보내고 답장을 받아 와요.'], w: ['想讓 BOT 和其他席位一起做事。', 'When you want a bot to work with your other seats.', 'BOT とほかの席を一緒に働かせたいとき。', '봇과 다른 자리가 함께 일하게 하고 싶을 때.'], c: ['看你接哪一家。用付費金鑰的 BOT 會另外花錢。', 'It depends on the bot. Bots that use a paid key cost extra.', '接続先によります。有料キーを使う BOT は別に費用がかかります。', '연결하는 봇에 따라 달라요. 유료 키를 쓰는 봇은 비용이 더 들어요.'], x: ['寄給 Claude Duet 的信，內容會存在你指定的 GitHub 倉庫。', 'Messages to Claude Duet are kept in the GitHub repository you choose.', 'Claude Duet あての内容は、指定した GitHub リポジトリに残ります。', 'Claude Duet에 보낸 내용은 지정한 GitHub 저장소에 남아요.'], p: ['seats.message'] },
  ];
  // 查得到介紹的 1.x 外掛(舊版更新紀錄);其他的寫「還沒有說明」，不猜
  const LEG = {
    'captain-room': { n: ['艦長室', 'Captain room', '艦長室', '함장실'], s: ['1.x 的網頁主畫面，看各席、通訊錄和收件匣。', 'The 1.x web home: seats, contacts and inbox.', '1.x のウェブ画面。席、連絡先、受信箱を見ます。', '1.x의 웹 첫 화면. 자리, 연락처, 받은 편지함을 봐요.'] },
    'pending-review': { n: ['訊息待審區', 'Message review', 'メッセージ確認待ち', '메시지 검토함'], s: ['訊息先放在待審框，你看過再放行。', 'Holds messages until you have looked and let them through.', 'メッセージをいったん預かり、確認してから通します。', '메시지를 모아 두고 확인한 뒤 보내요.'] },
    'pixel-studio': { n: ['像素工坊', 'Pixel studio', 'ピクセル工房', '픽셀 공방'], s: ['畫像素圖。真的生圖時，每一次都要你本人確認。', 'Makes pixel art. Each real image needs your confirmation.', 'ドット絵を作ります。実際の生成は毎回あなたの確認が必要です。', '픽셀 그림을 만들어요. 실제로 만들 때마다 본인 확인이 필요해요.'] },
  };
  // AIB 送給每一席 Claude 的技能(seat-plugins/aib/skills);q = 可以直接說的一句
  const AIBSK = [
    { id: 'aib-summary', n: ['總結', 'Summary', 'まとめ', '요약'], s: ['把這段工作整理成你看得懂的總結：做了什麼、怎麼驗的、還沒做完的。', 'Sums up the work in plain words: what was done, how it was checked, what is left.', '作業をわかりやすくまとめます。したこと、確かめ方、残っていること。', '한 일을 쉬운 말로 정리해요. 한 일, 확인 방법, 남은 일.'], q: ['總結一下今天做了什麼', 'Give me a summary of today', '今日したことをまとめて', '오늘 한 일을 요약해 줘'] },
    { id: 'aib-handoff', n: ['交接', 'Handoff', '引き継ぎ', '인수인계'], s: ['對話快滿或要換人接手時，寫一份交接單給下一位 AI。', 'When the chat is nearly full or someone else takes over, writes a note for the next AI.', '会話がいっぱいになる前や交代のとき、次の AI あての引き継ぎを書きます。', '대화가 가득 차거나 교대할 때 다음 AI에게 인수인계를 써요.'], q: ['準備交接', 'Prepare a handoff', '引き継ぎの準備をして', '인수인계 준비해 줘'] },
    { id: 'aib-newproj', n: ['開新專案', 'New project', '新しいプロジェクト', '새 프로젝트'], s: ['先問清楚名稱、目標和完成的樣子，再請你按建立。', 'Asks for the name, goal and what done looks like, then asks you to press Create.', '名前、目的、完成の形を確かめてから、作成ボタンをお願いします。', '이름, 목표, 완성된 모습을 물어본 뒤 만들기를 눌러 달라고 해요.'], q: ['幫我開一個新專案', 'Start a new project for me', '新しいプロジェクトを始めて', '새 프로젝트를 만들어 줘'] },
    { id: 'aib-newrole', n: ['新角色', 'New role', '新しい役割', '새 역할'], s: ['幫你想好角色的職責和說話方式，再請你按新增。', 'Drafts a role’s duties and voice, then asks you to press Add.', '役割の担当と話し方を考え、追加ボタンをお願いします。', '역할의 책임과 말투를 정리한 뒤 추가를 눌러 달라고 해요.'], q: ['新增一個角色', 'Add a new role', '役割を追加して', '역할을 하나 추가해 줘'] },
  ];
  const GR = {
    dark: { n: ['深色', 'Dark', 'ダーク', '다크'], s: ['晚上或暗的房間', 'At night or in a dim room', '夜や暗い部屋に', '밤이나 어두운 방에서'] },
    light: { n: ['淺色', 'Light', 'ライト', '라이트'], s: ['白天、燈光亮的地方', 'By day or in a bright room', '昼間や明るい部屋に', '낮이나 밝은 곳에서'] },
    paper: { n: ['奶油', 'Cream', 'クリーム', '크림'], s: ['底色偏黃，沒有白色那麼亮', 'Warmer and softer than white', '白よりやわらかい黄みの色', '흰색보다 부드러운 노란 바탕'] },
  };
  const AC = {
    gold: ['金', 'Gold', 'ゴールド', '골드'],
    blue: ['藍', 'Blue', 'ブルー', '블루'],
    green: ['綠', 'Green', 'グリーン', '그린'],
    rose: ['粉玫瑰金', 'Rose gold', 'ローズゴールド', '로즈 골드'],
  };
  const FZ = [[13, ['小', 'Small', '小', '작게']], [15, ['中', 'Medium', '中', '보통']], [18, ['大', 'Large', '大', '크게']], [22, ['特大', 'Extra large', '特大', '아주 크게']]];

  /* ---------- 圖示:48×48，全部自己畫。主色跟重點色(--gold)走;<g class="r4m-…"> 是會動的部分，動作在 r40-four.css。沒動時就是完整的一張靜態圖 ---------- */
  const ICO = {
    plug: `<path class="r4i-s" d="M27 14h12a5 5 0 0 1 5 5v10a5 5 0 0 1-5 5H27z"/><path class="r4i-k" d="M31 20h6M31 28h6"/><g class="r4m-plug"><path class="r4i-l" d="M22 19h7v3h-7zM22 26h7v3h-7z"/><path class="r4i-g" d="M22 13v22h-6a8 8 0 0 1-8-8v-6a8 8 0 0 1 8-8z"/><path class="r4i-t" d="M13 19v10"/><path class="r4i-c" d="M8 24H2"/></g><g class="r4m-spark"><path class="r4i-z" d="M31 9l2-5M37 10l4-3M24 9l-2-4"/></g>`,
    theme: `<circle class="r4i-s" cx="24" cy="24" r="17"/><g class="r4m-half"><path class="r4i-d" d="M24 7a17 17 0 0 1 0 34z"/><path class="r4i-g" d="M24 15a9 9 0 0 0 0 18z"/><path class="r4i-h" d="M24 15a9 9 0 0 1 0 18z"/></g><g class="r4m-rays"><path class="r4i-z" d="M24 1.5v2.6M24 43.9v2.6M1.5 24h2.6M43.9 24h2.6"/></g>`,
    skill: `<path class="r4i-s" d="M12 6h22a4 4 0 0 1 4 4v28a4 4 0 0 1-4 4H12a4 4 0 0 1-4-4V10a4 4 0 0 1 4-4z"/><path class="r4i-l" d="M8 10a4 4 0 0 1 4-4h3v36h-3a4 4 0 0 1-4-4z"/><g class="r4m-w1"><path class="r4i-k" d="M20 34h12"/></g><g class="r4m-star"><path class="r4i-g" d="M27 10l2.8 6 6.4.8-4.7 4.4 1.2 6.4-5.7-3.1-5.7 3.1 1.2-6.4-4.7-4.4 6.4-.8z"/></g>`,
    gh: `<path class="r4i-c2" d="M14 12v24"/><g class="r4m-line"><path class="r4i-c2 r4i-dash" pathLength="1" d="M14 32c0-9 20-5 20-15"/></g><circle class="r4i-s" cx="14" cy="10" r="5.5"/><circle class="r4i-s" cx="14" cy="38" r="5.5"/><g class="r4m-node"><circle class="r4i-g" cx="34" cy="13" r="6.5"/><path class="r4i-k" d="M31 13l2.2 2.3 4-4.5"/></g>`,
    'aib-skipstop': `<path class="r4i-l" d="M17 3h10v5H17zM35 9l4 4-3 3-4-4z"/><circle class="r4i-g" cx="22" cy="27" r="17"/><circle class="r4i-w" cx="22" cy="27" r="11.5"/><path class="r4i-k" d="M22 18.5v1.8M22 33.7v1.8M13.5 27h1.8M28.7 27h1.8"/><g class="r4m-hand"><path class="r4i-kr" d="M22 27v-7"/></g><circle class="r4i-d" cx="22" cy="27" r="2"/><g class="r4m-skip"><path class="r4i-h" d="M30 31l8 6-8 6zM38 31l8 6-8 6z"/></g>`,
    'disk-clean': `<g class="r4m-drop"><path class="r4i-w" d="M17 5h10l5 5v13H17z"/><path class="r4i-k" d="M21 13h7M21 17h7"/></g><path class="r4i-s" d="M10 19h28l-2.6 23a3 3 0 0 1-3 2.7H15.6a3 3 0 0 1-3-2.7z"/><path class="r4i-k" d="M19 26l.8 12M24 26v12M29 26l-.8 12"/><g class="r4m-lid"><path class="r4i-g" d="M8 14h32a1.5 1.5 0 0 1 1.5 1.5V19a1 1 0 0 1-1 1h-33a1 1 0 0 1-1-1v-3.5A1.5 1.5 0 0 1 8 14z"/></g>`,
    'aib-host': `<path class="r4i-s" d="M6 7h26a3 3 0 0 1 3 3v17a3 3 0 0 1-3 3H6a3 3 0 0 1-3-3V10a3 3 0 0 1 3-3z"/><path class="r4i-d" d="M7 11h24v15H7z"/><g class="r4m-b1"><path class="r4i-gf" d="M10 18h4v6h-4z"/></g><g class="r4m-b2"><path class="r4i-gf" d="M17 14h4v10h-4z"/></g><g class="r4m-b3"><path class="r4i-gf" d="M24 20h4v4h-4z"/></g><path class="r4i-l" d="M14 30h10l1.5 5h-13z"/><path class="r4i-g" d="M29 24h13a3 3 0 0 1 3 3v14a3 3 0 0 1-3 3H29a3 3 0 0 1-3-3V27a3 3 0 0 1 3-3z"/><path class="r4i-k" d="M31 38.5h9M31 34h9"/><g class="r4m-lamp"><circle class="r4i-n" cx="32" cy="29" r="2"/></g>`,
    'ai-dev-flow': `<path class="r4i-s" d="M4 13h15v22H4z"/><path class="r4i-k" d="M8 19h7M8 24h7M8 29h5"/><path class="r4i-c2" d="M19 24h7M26 10v28M26 10h5M26 24h5M26 38h5"/><g class="r4m-f1"><path class="r4i-g" d="M31 4h13v11H31z"/></g><g class="r4m-f2"><path class="r4i-g" d="M31 18.5h13v11H31z"/></g><g class="r4m-f3"><path class="r4i-n" d="M31 33h13v11H31z"/><path class="r4i-kw" d="M34 38.5l2.5 2.5 4.5-5"/></g>`,
    'perf-thermal': `<path class="r4i-w" d="M10 9a5.5 5.5 0 0 1 11 0v18.5a9 9 0 1 1-11 0z"/><g class="r4m-merc"><path class="r4i-rf" d="M13.5 12h4v20h-4z"/></g><circle class="r4i-r" cx="15.5" cy="34.5" r="5"/><path class="r4i-k" d="M21 12h3M21 17h3M21 22h3"/><circle class="r4i-d" cx="35" cy="31" r="11.5"/><g class="r4m-fan"><path class="r4i-g" d="M35 31c-5-3-5-9-1-9.5 4-.3 4.5 5 1 9.5zM35 31c5.2-2.7 10.3.4 8.7 4-1.7 3.7-6.5 1.5-8.7-4zM35 31c-.2 5.8-5.5 8.7-7.7 5.5-2.3-3.4 2-6.4 7.7-5.5z"/></g><circle class="r4i-w" cx="35" cy="31" r="2"/>`,
    'account-relay': `<g class="r4m-back"><path class="r4i-s" d="M21 5h20a3 3 0 0 1 3 3v22a3 3 0 0 1-3 3H21a3 3 0 0 1-3-3V8a3 3 0 0 1 3-3z"/><circle class="r4i-g" cx="31" cy="14" r="4"/><path class="r4i-g" d="M23.5 26a7.5 6.5 0 0 1 15 0z"/></g><g class="r4m-front"><path class="r4i-d" d="M7 15h20a3 3 0 0 1 3 3v22a3 3 0 0 1-3 3H7a3 3 0 0 1-3-3V18a3 3 0 0 1 3-3z"/><circle class="r4i-s" cx="17" cy="23" r="4"/><path class="r4i-s" d="M9.5 35a7.5 6.5 0 0 1 15 0z"/><path class="r4i-rl" d="M9 39h16"/></g><g class="r4m-arrow"><path class="r4i-n" d="M33 37h6v-4l7 6.5-7 6.5v-4h-6z"/></g>`,
    'aib-schedule': `<path class="r4i-k" d="M11 40l-4 5M33 40l4 5"/><circle class="r4i-d" cx="22" cy="27" r="16"/><circle class="r4i-w" cx="22" cy="27" r="12"/><path class="r4i-k" d="M22 17.5v2M22 34.5v2M12.5 27h2M29.5 27h2"/><path class="r4i-kk" d="M22 27l5 3"/><g class="r4m-hand"><path class="r4i-kr" d="M22 27v-7"/></g><g class="r4m-talk"><path class="r4i-g" d="M29 3h13a3 3 0 0 1 3 3v8a3 3 0 0 1-3 3h-6l-5 5v-5h-2a3 3 0 0 1-3-3V6a3 3 0 0 1 3-3z"/><path class="r4i-k" d="M30 8h11M30 12h7"/></g>`,
    'aib-brain-lib': `<path class="r4i-l" d="M4 17a3 3 0 0 1 3-3h10l4 4h20a3 3 0 0 1 3 3v20H4z"/><g class="r4m-brain"><path class="r4i-r2" d="M24 7c-2-4-8-3.5-8.5.5-4 .2-5.5 5-2.5 7.5-2 3.5 1 7 4.5 6.5 1.5 3 5.5 3 6.5 0 1 3 5 3 6.5 0 3.5.5 6.5-3 4.5-6.5 3-2.5 1.5-7.3-2.5-7.5C32 3.5 26 3 24 7z"/><path class="r4i-k" d="M24 7.5V21M19 11.5c2 0 2.5 1.5 2 3M29 11.5c-2 0-2.5 1.5-2 3"/></g><path class="r4i-g" d="M3 25a2 2 0 0 1 2-2h38a2 2 0 0 1 2 2l-2 17a2.5 2.5 0 0 1-2.5 2h-33A2.5 2.5 0 0 1 5 42z"/><path class="r4i-t" d="M9 29h30"/>`,
    'duet-mailbox': `<g class="r4m-ant"><path class="r4i-c" d="M17 12V7"/><circle class="r4i-r" cx="17" cy="5" r="2.8"/></g><path class="r4i-g" d="M8 12h18a5 5 0 0 1 5 5v11a5 5 0 0 1-5 5H8a5 5 0 0 1-5-5V17a5 5 0 0 1 5-5z"/><path class="r4i-d" d="M7.5 17h19v8h-19z"/><g class="r4m-eye"><circle class="r4i-hf" cx="13" cy="21" r="2.2"/><circle class="r4i-hf" cx="21" cy="21" r="2.2"/></g><path class="r4i-k" d="M13 29h8"/><g class="r4m-mail"><path class="r4i-w" d="M22 28h21a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H22a2 2 0 0 1-2-2V30a2 2 0 0 1 2-2z"/><path class="r4i-k" d="M21 30l11.5 8L44 30"/></g>`,
    'captain-room': `<g class="r4m-helm"><path class="r4i-c3" d="M24 3v42M3 24h42M9.2 9.2l29.6 29.6M38.8 9.2L9.2 38.8"/><circle class="r4i-ring" cx="24" cy="24" r="12.5"/><circle class="r4i-g" cx="24" cy="24" r="5"/></g>`,
    'pending-review': `<g class="r4m-letter"><path class="r4i-w" d="M11 5h26v24H11z"/><path class="r4i-k" d="M16 11h16M16 16h16M16 21h9"/></g><path class="r4i-g" d="M4 25h11l3 5h12l3-5h11v15a3 3 0 0 1-3 3H7a3 3 0 0 1-3-3z"/><g class="r4m-pass"><circle class="r4i-n" cx="37" cy="33" r="8"/><path class="r4i-kw" d="M33 33l3 3 5-6"/></g>`,
    'pixel-studio': `<path class="r4i-d" d="M4 4h40v40H4z"/><g class="r4m-p1"><path class="r4i-rf" d="M12 11h9v6h-9zM27 11h9v6h-9z"/></g><g class="r4m-p2"><path class="r4i-rf" d="M9 17h30v7H9z"/><path class="r4i-w0" d="M13 17h5v5h-5z"/></g><g class="r4m-p3"><path class="r4i-rf" d="M14 24h20v6H14z"/></g><g class="r4m-p4"><path class="r4i-rf" d="M19 30h10v6H19z"/></g>`,
    crate: `<path class="r4i-l" d="M6 17h36v26H6z"/><path class="r4i-w" d="M11 22h26v16H11z"/><path class="r4i-kq" d="M15.5 27.5l2.5-1.7v8.7M22.5 34.3h.1M27 28.5l5.5 6M32.5 28.5l-5.5 6"/><g class="r4m-crate"><path class="r4i-s" d="M4 9h40v8H4z"/><path class="r4i-k" d="M20 9v8M28 9v8"/></g>`,
    'aib-summary': `<path class="r4i-w" d="M9 4h22l8 8v32H9z"/><path class="r4i-s" d="M31 4v8h8z"/><g class="r4m-l1"><path class="r4i-c4 r4i-dash" pathLength="1" d="M15 17h18"/></g><g class="r4m-l2"><path class="r4i-c4 r4i-dash" pathLength="1" d="M15 23h18"/></g><g class="r4m-l3"><path class="r4i-c4 r4i-dash" pathLength="1" d="M15 29h9"/></g><g class="r4m-tick"><circle class="r4i-n" cx="35" cy="36" r="8.5"/><path class="r4i-kw" d="M31 36l3 3 5-6"/></g>`,
    'aib-handoff': `<circle class="r4i-g" cx="10" cy="13" r="6.5"/><path class="r4i-g" d="M2.5 43V32a7.5 8.5 0 0 1 15 0v11z"/><circle class="r4i-s" cx="38" cy="13" r="6.5"/><path class="r4i-s" d="M30.5 43V32a7.5 8.5 0 0 1 15 0v11z"/><g class="r4m-note"><path class="r4i-w" d="M17.5 18h13v16h-13z"/><path class="r4i-k" d="M20.5 23h7M20.5 27h7"/></g>`,
    'aib-newproj': `<path class="r4i-l" d="M4 11a3 3 0 0 1 3-3h11l4 5h18a3 3 0 0 1 3 3v24H4z"/><path class="r4i-g" d="M3 20a2 2 0 0 1 2-2h38a2 2 0 0 1 2 2l-2 21a2.5 2.5 0 0 1-2.5 2h-33A2.5 2.5 0 0 1 5 41z"/><g class="r4m-plus"><circle class="r4i-w" cx="24" cy="30.5" r="8.5"/><path class="r4i-kk" d="M24 26v9M19.5 30.5h9"/></g>`,
    'aib-newrole': `<path class="r4i-g" d="M3 45v-3a14 13 0 0 1 28 0v3z"/><circle class="r4i-s" cx="17" cy="19" r="9.5"/><path class="r4i-kq" d="M13.5 19h.1M20.5 19h.1"/><path class="r4i-h" d="M17 32.5l1.7 3.3 3.7.5-2.7 2.6.7 3.7-3.4-1.8-3.4 1.8.7-3.7-2.7-2.6 3.7-.5z"/><g class="r4m-talk"><path class="r4i-w" d="M30 4h12a3.5 3.5 0 0 1 3.5 3.5v8A3.5 3.5 0 0 1 42 19h-6l-5 5v-5h-1a3.5 3.5 0 0 1-3.5-3.5v-8A3.5 3.5 0 0 1 30 4z"/></g><g class="r4m-dots"><path class="r4i-kk" d="M31.5 11.5h.1M36 11.5h.1M40.5 11.5h.1"/></g>`,
    'blog-voice': `<path class="r4i-w" d="M5 8h30v34H5z"/><g class="r4m-l1"><path class="r4i-c4 r4i-dash" pathLength="1" d="M10 17h16"/></g><g class="r4m-l2"><path class="r4i-c4 r4i-dash" pathLength="1" d="M10 24h13"/></g><path class="r4i-k" d="M10 31h7"/><g class="r4m-pen"><path class="r4i-g" d="M38 6l6 6-17 18-8 3 2.5-8.5z"/><path class="r4i-d" d="M21.5 24.5L19 33l8-3z"/></g>`,
    'cite-sources': `<path class="r4i-w" d="M4 6h27v36H4z"/><path class="r4i-k" d="M9 13h16M9 19h16M9 25h9"/><path class="r4i-gf" d="M9 32h6v5H9z"/><g class="r4m-lens"><path class="r4i-cH" d="M36.5 34.5l7.5 8"/><circle class="r4i-h" cx="30" cy="26" r="10"/><path class="r4i-kk" d="M27 22.5l3.5-2v11"/></g>`,
    'site-check': `<path class="r4i-s" d="M6 6h36a3 3 0 0 1 3 3v26a3 3 0 0 1-3 3H6a3 3 0 0 1-3-3V9a3 3 0 0 1 3-3z"/><path class="r4i-g" d="M3 14V9a3 3 0 0 1 3-3h36a3 3 0 0 1 3 3v5z"/><path class="r4i-d" d="M7 18h34v16H7z"/><g class="r4m-beat"><path class="r4i-pl r4i-dash" pathLength="1" d="M9 27h7l3-6 4.5 11 4-8 2.5 3h9"/></g><path class="r4i-kk" d="M9 10h.1M13.5 10h.1"/><path class="r4i-l" d="M17 38h14v5H17z"/>`,
    'old-notes': `<g class="r4m-n1"><path class="r4i-s" d="M5 10h23v23H5z"/></g><g class="r4m-n2"><path class="r4i-h" d="M12 14h23v23H12z"/></g><g class="r4m-n3"><path class="r4i-g" d="M19 18h23v23H19z"/><path class="r4i-k" d="M24 25h13M24 30h13M24 35h7"/></g>`,
  };
  /* ---------- 共用 ---------- */
  const li = () => { const l = String((doc.documentElement && doc.documentElement.lang) || '').toLowerCase(); return /^en/.test(l) ? 1 : /^ja/.test(l) ? 2 : /^ko/.test(l) ? 3 : 0; };
  const say = (a) => a[li()], t = (a) => esc(say(a)), x = (k) => t(X[k]);
  const tr = (s) => (root.r40i18n && typeof root.r40i18n.t === 'function' ? root.r40i18n.t(s) : s);
  const own = (o, k) => (Object.prototype.hasOwnProperty.call(o, k) ? o[k] : null);
  const PAGES = ['plug', 'theme', 'skill', 'gh'], MODS = { plug: 'r40plug', theme: 'r40look', skill: 'r40skill', gh: 'r40gh' };
  const S = { q: '', f: 'all', open: {}, leg: false, fix: '', msg: {}, bad: {} };
  // 介紹收起來了沒:記在這個瀏覽器
  const KEY = 'aib.r40.four';
  let MEM = null; // 瀏覽器不給存時，先記在這裡
  const shut = () => { if (MEM) return MEM; try { const o = JSON.parse(localStorage.getItem(KEY) || '{}'); return o && typeof o === 'object' && !Array.isArray(o) ? o : {}; } catch (e) { return {}; } };
  const flip = (k) => { const o = shut(), n = {}; for (const p of PAGES) if (p === k ? !o[p] : o[p]) n[p] = 1; try { localStorage.setItem(KEY, JSON.stringify(n)); } catch (e) { MEM = n; } };

  const ico = (k) => `<svg class="r4-ico" viewBox="0 0 48 48" aria-hidden="true">${own(ICO, k) || ICO.plug}</svg>`;
  const LENS = '<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="11" cy="11" r="6"/><path d="M16 16l4 4"/></svg>';
  const wrap = (h) => (h ? `<div class="r4" data-no-t>${h}</div>` : '');
  const head = (k, n, c) => `<h3 class="r4-gh4${c ? ' ' + c : ''}">${x(k)}${n ? `<i>${n}</i>` : ''}</h3>`;
  const box = (c, h) => `<section class="r4-box ${c}">${h}</section>`;
  const btn = (label, attrs, main) => `<button type="button" class="r4-bt${main ? ' g' : ''}" ${attrs}>${label}</button>`;
  const link = (label, attrs) => `<button type="button" class="r4-lk" ${attrs}>${label}</button>`;
  const tog = (on, label, attrs) => `<button type="button" class="r4-tg" role="switch" aria-checked="${on}" aria-label="${label}" ${attrs}></button>`;
  function intro(k) {
    const I = INTRO[k];
    if (shut()[k]) return `<button type="button" class="r4-mini r4-hv" data-r4intro="${k}" aria-expanded="false">${ico(I.i)}<span>${t(I.t)}</span><i>${x('what')}</i></button>`;
    return `<section class="r4-intro r4-hv"><div class="r4-hd"><span class="r4-ig">${ico(I.i)}</span><h3>${t(I.t)}</h3></div><p>${t(I.s)}</p><p><b>${x('when')}</b>${t(I.w)}</p>${link(x('got'), `data-r4intro="${k}"`)}</section>`;
  }
  const errBox = (h, s) => box('r', `<h3>${x(h)}</h3><p>${x(s)}</p><div class="r4-ac">${btn(x('again'), 'data-r4again', true)}</div>`);
  // 上一個動作的結果:原本那四支給的是中文，讓 r40-i18n 換
  const note = (msg, bad) => (msg ? `<div class="r4"><p class="r4-msg${bad ? ' bad' : ''}" role="${bad ? 'alert' : 'status'}">${esc(msg)}</p></div>` : '');

  const told = (k) => (S.msg[k] ? wrap(`<p class="r4-msg${S.bad[k] ? ' bad' : ''}" role="status">${esc(S.msg[k]())}</p>`) : ''); // 存成函式:換語言時跟著換

  /* ---------- 外掛 ---------- */
  const FIXABLE = ['no_sum', 'sum_differs', 'missing']; // 程式檔不對或不見:重裝一次就有新的登記
  const metaOf = (p) => (p.builtin === true || p.name === 'aib-skipstop' ? PLUGS.find((m) => m.id === p.name) || null : null);
  const runsOk = (p) => p.runs === 'ok' || p.runs === 'builtin';
  const stuck = (p) => p.on === true && !runsOk(p);
  function plugCard(P, p) {
    const ST = P._st, nm = String(p.name), m = metaOf(p), n = m ? t(m.n) : esc(P._pick(p, 'title') || nm), sum = m ? t(m.s) : esc(P._pick(p, 'summary'));
    const on = p.on === true, bad = stuck(p), op = !!S.open[nm], canSet = p.on !== null && ST.d.switches_readable !== false;
    const st = ST.busy === nm ? `<small>${x('busy')}</small>` : on ? (bad ? `<small class="no">${x('stuck')}</small>` : `<small class="ok">${x('on')}</small>`) : `<small>${x('offs')}</small>`;
    let d = '';
    if (op) {
      const W = (Array.isArray(p.permissions) ? p.permissions : []).map((w) => String((w && w.word) || '')).filter(Boolean);
      const known = W.filter((w) => own(PERM, w)).map((w) => t(PERM[w])), odd = W.filter((w) => !own(PERM, w));
      const L = known.concat(odd.map((w) => x('unk') + esc(w)), m && m.x ? [t(m.x)] : []);
      const cost = p.uses === 'money' ? x('money') : m && m.c ? t(m.c) : p.uses === 'quota' ? x('quota') : p.uses === 'none' || (m && p.builtin === true) ? x('free') : x('untold');
      const by = [p.version, p.builtin === true ? 'Ez2' : p.developer].filter(Boolean).map(esc).concat(p.builtin === true ? [x('builtin')] : []).join(' · ');
      const rows = [m && ['when', t(m.w)], m && m.at && ['where', t(m.at)], ['touch', L.length ? `<ul>${L.map((s) => `<li>${s}</li>`).join('')}</ul>` : x('untold')], ['cost', cost], m && m.o && ['off', t(m.o)], by && ['by', by]].filter(Boolean);
      d = `<dl class="r4-dl">${rows.map(([k, v]) => `<div><dt>${x(k)}</dt><dd>${v}</dd></div>`).join('')}</dl>`;
    }
    const fix = bad && FIXABLE.includes(p.runs) ? btn(x(S.fix === nm ? 'fixing' : 'fix'), `data-r4fix="${esc(nm)}" aria-label="${n}: ${x('fix')}"${S.fix || ST.mktBusy ? ' disabled' : ''}`, true) : '';
    return `<article class="r4-it r4-hv${on ? ' on' : ''}${bad ? ' bad' : ''}"><span class="r4-ic">${ico(nm)}</span><div class="r4-nm"><b>${n}</b>${st}</div>${canSet ? tog(on, n, `data-r40plg="${esc(nm)}" data-r40plgon="${on ? '0' : '1'}"${ST.busy ? ' disabled' : ''}`) : '<span></span>'}`
      + (sum ? `<p class="r4-sm">${sum}</p>` : '') + (bad ? `<p class="r4-sm d">${FIXABLE.includes(p.runs) ? x({ missing: 'gone', sum_differs: 'differs' }[p.runs] || 'nosum') : esc(tr(P._runs[p.runs] || '') || String(p.runs || ''))}</p>` : '') + d
      + `<div class="r4-ac">${fix}${link(x(op ? 'less' : 'more'), `data-r4open="${esc(nm)}" aria-expanded="${op}" aria-label="${n}: ${x(op ? 'less' : 'more')}"`)}${nm === 'account-relay' && on ? link(x('go'), 'data-lbk="ai"') : ''}</div></article>`
      + (nm === 'aib-schedule' && !on && root.r40sched && root.r40sched.kept && root.r40sched.kept() ? box('', root.r40sched.kept()) : '') // 關著時「還留著 n 個排程」(r40-sched.js 自己換語言)
      + (P._cardIn(nm) ? `<div data-r40cardslot="${esc(nm)}"></div>` : ''); // 外掛自己的一格(r40-plug 的 slot card)
  }
  function market(P) {
    const ST = P._st, M = ST.mkt; if (!ST.mktOpen || !M) return '';
    if (M.loading) return box('dash', `<p>${x('mktL')}</p>`);
    if (M.none) return box('dash', `<p>${x('mktOld')}</p>`);
    if (M.err) return box('r', `<h3>${x('mktT')}</h3><p>${esc(tr(M.err))}</p><div class="r4-ac">${btn(x('again'), 'data-r40mktopen')}</div>`);
    const have = new Map(ST.d.plugins.filter((p) => p && p.name).map((p) => [String(p.name), String(p.version || '')])), L = M.r.plugins.filter((p) => p && p.name);
    return head('mktT', L.length || '') + (L.length ? L.map((p) => {
      const nm = String(p.name), ver = String(p.version || ''), cur = have.get(nm), got = cur === ver, m = metaOf(p), can = p.supported && !got;
      const st = got ? 'have' : cur ? 'upd' : p.supported ? 'can' : 'cannot';
      return `<article class="r4-it r4-hv on"><span class="r4-ic">${ico(nm)}</span><div class="r4-nm"><b>${m ? t(m.n) : esc(P._pick(p, 'title') || nm)}</b><small class="${got ? 'ok' : cur ? 'wt' : ''}">${x(st)}${ver ? ' · ' + esc(ver) : ''}${p.paid ? ' · ' + x('paid') : ''}</small></div>${can ? btn(x(ST.mktBusy === nm ? 'insing' : cur ? 'up' : 'ins'), `data-r40mkt="${esc(nm)}" aria-label="${m ? t(m.n) : esc(P._pick(p, 'title') || nm)}: ${x(cur ? 'up' : 'ins')}"${ST.mktBusy ? ' disabled' : ''}`, true) : '<span></span>'}<p class="r4-sm">${m ? t(m.s) : esc(P._pick(p, 'summary'))}</p></article>`;
    }).join('') : box('dash', `<p>${x('mktN')}</p>`));
  }
  function plug() {
    const P = root.r40plug, ST = P._st, top = intro('plug');
    if (ST.err || !ST.d) return done('plug', wrap(top + errBox('err', 'errs')));
    const L = ST.d.plugins.filter(Boolean), old = L.filter((p) => p.problem && p.problem !== 'name_of_builtin'), same = L.filter((p) => p.problem === 'name_of_builtin'), all = L.filter((p) => !p.problem && p.name);
    const words = (p) => { const m = metaOf(p); return [p.name, m ? m.n.concat(m.s).join(' ') : P._pick(p, 'title') + ' ' + P._pick(p, 'summary')].join(' ').toLowerCase(); };
    const legw = (f) => { const l = own(LEG, f); return (f + ' ' + (l ? l.n.join(' ') : '')).toLowerCase(); };
    const many = L.length > 8, q = many ? S.q.trim().toLowerCase() : '', F = many ? S.f : 'all', see = (k) => F === 'all' || F === k, hit = all.filter((p) => !q || words(p).includes(q));
    const need = hit.filter(stuck), on = hit.filter((p) => p.on === true && !stuck(p)), off = hit.filter((p) => p.on !== true), cards = (a) => a.map((p) => plugCard(P, p)).join('');
    const nn = all.filter(stuck).length + same.length, first = !all.some((p) => p.on === true) && !q;
    let h = top, shown = 0;
    if (ST.d.switches_readable === false) h += box('r', `<p>${x('swbad')}</p>`);
    if (many) h += `<label class="r4-find">${LENS}<input type="text" data-r4q value="${esc(S.q)}" placeholder="${x('find')}" aria-label="${x('find')}" autocomplete="off"></label><div class="r4-chips" role="group" aria-label="${x('find')}">${[['all', 'all', 0], ['on', 'on', 0], ['off', 'offs', 0], ['need', 'need', nn]].map(([k, s, n]) => `<button type="button" data-r4f="${k}" aria-pressed="${F === k}">${x(s)}${n ? ' ' + n : ''}</button>`).join('')}</div>`;
    if ((need.length || same.length) && see('need')) { const sm = same.filter((p) => !q || String(p.folder).toLowerCase().includes(q)); shown += need.length + sm.length; h += need.length + sm.length ? head('gneed', need.length + sm.length, 'r') + cards(need) + sm.map((p) => `<article class="r4-it bad r4-hv"><span class="r4-ic">${ico('plug')}</span><div class="r4-nm"><b>${esc(p.folder)}</b><small class="no">${x('offs')}</small></div><span></span><p class="r4-sm">${x('same')}</p></article>`).join('') : ''; }
    if (first && all.length && see('off')) { // 一個都沒開:先推薦兩個
      const A = off.filter((p) => (metaOf(p) || {}).st), B = off.filter((p) => !A.includes(p)); shown += off.length;
      if (A.length) h += box('dash', `<h3>${x('first1')}</h3><p>${x('first2')}</p>`) + cards(A);
      if (B.length) h += head('goff', B.length) + cards(B);
    } else {
      if (on.length && see('on')) { shown += on.length; h += head('gon', on.length) + cards(on); }
      if (off.length && see('off')) { shown += off.length; h += head('goff', off.length) + cards(off); }
    }
    const lg = old.filter((p) => !q || legw(String(p.folder)).includes(q)), lo = S.leg || !!q;
    if (lg.length && F === 'all') { shown += lg.length; h += head('gold', old.length) + box('', `<h3>${x('legHead')}</h3><p>${x('legSay')}</p>${link(x(lo ? 'legHide' : 'legShow'), `data-r4leg aria-expanded="${lo}"`)}${lo ? lg.map((p) => { const f = String(p.folder || '—'), l = own(LEG, f); return `<div class="r4-lg r4-hv">${own(ICO, f) ? ico(f) : ico('crate')}<div><b>${l ? t(l.n) : esc(f)}</b>${l ? `<code>${esc(f)}</code>` : ''}<span>${l ? t(l.s) : x('nosay')}</span></div></div>`; }).join('') : ''}`); }
    if (!shown) h += box('dash', `<p>${x(L.length ? 'none' : 'nopl')}</p>`);
    const tail = ST.mktOpen ? market(P) : `<div class="r4-ac">${link(x('newer'), 'data-r40mktopen')}</div><button type="button" class="r4-add" data-r40mktopen>${x('addp')}</button>`;
    return done('plug', wrap(h) + P._psAll() + note(ST.msg, true) + told('plug') + wrap(tail));
  }
  // 重新安裝 = 目錄裡有它就走原本的安裝(下載、核對、寫進外掛資料夾);按了才連網路
  async function reinstall(nm) {
    const P = root.r40plug; if (!P || S.fix) return;
    S.fix = nm; S.msg.plug = ''; paint('plug');
    if (P._st.mkt && P._st.mkt.loading) for (let i = 0; i < 300 && P._st.mkt.loading; i++) await new Promise((r) => setTimeout(r, 100)); // 目錄正在讀:等它讀完
    else await P._mktLoad();
    const M = P._st.mkt || {}, it = M.r && M.r.plugins.find((p) => p && p.name === nm), no = (w) => { S.bad.plug = true; S.msg.plug = w; };
    if (!M.r) no(() => (M.err ? tr(M.err) : say(M.none ? X.mktOld : X.err)));
    else if (!it || !it.supported) no(() => say(it ? X.cannot : X.nofix));
    else {
      await P._install(nm);
      const row = P._st.d && P._st.d.plugins.find((p) => p && p.name === nm), fine = !!row && !stuck(row); S.bad.plug = !fine;
      S.msg.plug = P._st.msg ? '' : () => say(fine ? X.fixed : X.notyet); // 裝完還沒在跑就不說裝好了
    }
    S.fix = ''; paint('plug');
  }

  /* ---------- 佈景 ---------- */
  function theme() {
    const K = root.r40look, Th = K._theme, Z = K._fz, L = K._read(), E = K._eff(L), gk = E.ground || (doc.documentElement.dataset.theme === 'light' ? 'light' : 'dark'), ed = K._ed();
    const hexA = (Th.BA.concat(L.myA).find((b) => b[0] === L.accent) || Th.BA[0])[2];
    const g = Th.BG.map((b) => [b[0], b[2], L.names[b[0]] ? esc(L.names[b[0]]) : t(GR[b[0]].n), t(GR[b[0]].s)]).concat(L.myG.map((b) => [b[0], b[2], esc(b[1]), '']));
    const a = Th.BA.map((b) => [b[0], b[2], L.names[b[0]] ? esc(L.names[b[0]]) : t(AC[b[0]])]).concat(L.myA.map((b) => [b[0], b[2], esc(b[1])]));
    const thumb = (hex) => { const G = hex === '#0c0d10' ? Th.GROUND.dark : hex === '#f4f5f7' ? Th.GROUND.light : Th.ground(hex); return `<span class="r4-th" data-st="background:${G.bg}"><i data-st="left:0;top:0;bottom:0;width:30%;border-radius:0;background:${G.panel}"></i><i data-st="left:36%;top:10px;width:46%;height:8px;background:${G.line}"></i><i data-st="right:7%;bottom:9px;width:38%;height:9px;background:${hexA}"></i></span>`; };
    const pick = (on) => ` class="${on ? 'on' : ''}" aria-pressed="${on}"`;
    const more = (k, n) => (n < 12 ? `<button type="button" class="r4-cu" data-r40lknew="${k}">${x('own')}</button>` : '');
    const edit = (k) => (ed ? '' : `<div class="r4-ac">${link(x('edit'), `data-r4ed="${k}"`)}</div>`);
    const h1 = intro('theme') + `<section class="r4-pv" aria-hidden="true"><h3>${x('look')}</h3><p>${x('sm1')}</p><p class="me">${x('sm2')}</p><span>${x('wait')}</span></section>`
      + (K._prev() && !ed ? box('dash', `<p>${x('changed')}</p><div class="r4-ac">${btn(x('back'), 'data-r4back')}</div>`) : '')
      + head('ground') + `<div class="r4-gs">${g.map((b) => `<button type="button"${pick(b[0] === gk)} data-r40gnd="${esc(b[0])}">${thumb(b[1])}<b>${b[2]}</b>${b[3] ? `<small>${b[3]}</small>` : ''}</button>`).join('')}${more('g', L.myG.length)}</div>${L.auto ? '' : edit('g')}`;
    const h2 = `<section class="r4-box r4-sw"><h3>${x('auto')}</h3><small>${x('autos')}</small>${tog(!!L.auto, x('auto'), 'data-r4auto')}</section>`
      + head('accent') + `<p class="r4-sm d">${x('accs')}</p><div class="r4-as">${a.map((b) => `<button type="button"${pick(b[0] === L.accent)} data-r40acc="${esc(b[0])}"><i data-st="background:${b[1]}"></i><b>${b[2]}</b></button>`).join('')}${more('a', L.myA.length)}</div>${edit('a')}`;
    const h3 = head('size') + `<div class="r4-fs">${FZ.map((b) => `<button type="button"${pick(L.fz === b[0])} data-r40fzs="${b[0]}"><i data-st="font-size:${b[0]}px">${['字', 'Aa', '字', '가'][li()]}</i><small>${t(b[1])}</small></button>`).join('')}</div>`;
    return done('theme', wrap(h1) + (ed && ed.k === 'g' ? K._editor(L) : '') + wrap(h2) + (ed && ed.k === 'a' ? K._editor(L) : '') + wrap(h3) + Z.own(L) + K._soon);
  }

  /* ---------- SKILL ---------- */
  const can = (K, a) => { const v = K && K._st.ver && K._st.ver(), c = v && v.capabilities; return !!(c && Array.isArray(c.acts) && c.acts.includes(a)); };
  function skill() {
    const K = root.r40skill, ST = K._st, I = K._is, seats = I.seats(), addb = `<button type="button" class="r4-add" data-r40skadd${root.r40owner ? '' : ' disabled'}>${x('adds')}</button>`;
    const top = intro('skill') + box('dash', `<h3>${x('reach')}</h3><p>${x(seats ? 'reachs' : 'reachno')}</p>`);
    if (!ST.d) return done('skill', ST.err ? wrap(top + errBox('skerr', 'skerrs')) + wrap(addb) : wrap(top + box('dash', `<p>${x('load')}</p>`) + addb));
    const L = ST.rows = ST.d.list, wait = [], mine = [];
    L.forEach((s, i) => {
      const C = I.card(s), n = esc(I.pick(C.title) || s.name), sum = esc(I.one(I.pick(C.summary)) || I.one(s.description)), ours = I.canTog(s), on = I.isOn(s), refused = !on && !!(C.refused || s.refused), c = I.carryOf(s), nw = c === 'newer' || c === 'new', dis = ST.busy ? ' disabled' : '';
      const acts = [can(K, 'skill_read') && link(x('read'), `data-r4sk="read:${i}" aria-label="${n}: ${x('read')}"`), ours && root.r40owner && can(K, 'skill_versions') && link(x('olds'), `data-r4sk="olds:${i}" aria-label="${n}: ${x('olds')}"${dis}`), ours && root.r40owner && can(K, 'skill_delete') && link(x('rm'), `data-r4sk="rm:${i}" aria-label="${n}: ${x('rm')}"${dis}`)].filter(Boolean).join('');
      (nw ? wait : mine).push(`<article class="r4-it r4-hv${on ? ' on' : ''}${nw ? ' gd' : ''}"><span class="r4-ic">${ico('skill')}</span><div class="r4-nm"><b>${n}</b>${ours ? `<small class="${on ? 'ok' : ''}">${x(on ? 'on' : 'offs')}</small>` : `<small>${x('viewonly')}</small>`}</div>${ours ? tog(on, n, `data-r40sktg="${i}"${ST.busy || refused ? ' disabled' : ''}`) : '<span></span>'}`
        + (sum ? `<p class="r4-sm">${sum}</p>` : '') + (ours ? '' : `<p class="r4-sm d">${x('local')}</p>`) + (refused ? `<p class="r4-sm d">${x('refused')}</p>` : '')
        + (nw ? `<p class="r4-sm d">${x(c === 'new' ? 'newk' : 'newv')}</p><div class="r4-ac">${btn(x('seen'), `data-r40skok="${i}" aria-label="${n}: ${x('seen')}"${dis}`, true)}</div>` : '') + (acts ? `<div class="r4-ac">${acts}</div>` : '') + '</article>');
    });
    const aib = seats ? head('gaib', AIBSK.length) + AIBSK.map((p) => `<article class="r4-it on r4-hv"><span class="r4-ic">${ico(p.id)}</span><div class="r4-nm"><b>${t(p.n)}</b><small class="ok">${x('always')}</small></div><span></span><p class="r4-sm">${t(p.s)}</p><p class="r4-say"><i>${x('say')}</i><q>${t(p.q)}</q></p></article>`).join('') : '';
    return done('skill', wrap(top + (wait.length ? head('gwait', wait.length) + wait.join('') : '') + head('gmine', mine.length || '') + (mine.length ? mine.join('') : wait.length ? '' : box('dash', `<h3>${x('nosk')}</h3><p>${x('nosks')}</p>`))) + note(ST.msg, ST.bad) + told('skill') + wrap(addb + aib));
  }
  // 看內容、以前的版本、拿掉:外框用 #over 的窗，換版和拿掉都走本人驗證
  const D = { kind: '', s: null, r: null, err: '', busy: false, seq: 0, from: '' };
  // 看不見的字元(方向控制、零寬、標籤字元)換成看得到的記號
  const plain = (s) => esc(s).replace(/[\u00AD\u061C\u180E\u200B-\u200F\u2028-\u202E\u2060-\u2069\uFEFF]|\uDB40[\uDC00-\uDC7F]/g, (c) => `<mark>[U+${c.codePointAt(0).toString(16).toUpperCase()}]</mark>`);
  const when = (v) => { const d = new Date(Number(v) * 1000), p = (n) => String(n).padStart(2, '0'); return Number(v) > 0 && !isNaN(d) ? `${d.getFullYear()}/${p(d.getMonth() + 1)}/${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}` : ''; };
  const WHY = { changed: 'wchg', skill_changed: 'wchg', versions_full: 'wfull', version_changed: 'wold', no_version: 'wold', text: 'wold' };
  const code = (e) => String((e && ((e.body && e.body.reason) || e.code)) || '');
  // 本人確認過才斷掉的(ticketed):後端可能已經做了，不能說沒改到
  const why = (e) => (root.r40owner && root.r40owner.said(e)) || (e && e.ticketed && code(e) !== 'changed' ? say(X.wunk) : '') || say(X[own(WHY, code(e)) || 'wany']);
  function dlgDraw() {
    const o = doc.getElementById('over'); if (!o || !D.s) return;
    const n = esc(D.s.name), V = D.r && Array.isArray(D.r.versions) ? D.r.versions : [], drop = Number(D.r && D.r.drop_next) || 0;
    let h = `<p>${x('load')}</p>`, act = '';
    if (D.err) h = `<p class="r4-msg bad" role="alert">${esc(D.err)}</p>`;
    if (D.kind === 'rm') { h = `<p>${x('rms')}</p>` + (D.err ? h : ''); act = btn(x('rm'), `data-r4d="rm"${D.busy ? ' disabled' : ''}`, true); }
    else if (D.r && D.kind === 'read') h = `<pre class="r4-pre" tabindex="0">${plain(D.r.text)}</pre>`;
    else if (D.r) h = (D.r.external === true && V.length ? `<p class="r4-msg bad" role="note">${x(V.length > 1 ? 'ext' : 'ext1')}</p>` : '') + (V.length > 1 ? `<p>${x('vsay')}</p>${drop ? `<p>${x('vdrop')}v${drop}</p>` : ''}` : '') + (V.length ? `<ul class="r4-vs">${V.map((v) => `<li><div><b>v${Number(v.v)}</b> <small>${esc(when(v.at))}</small><small>${t(X.vlines).replace('{a}', Number(v.add) || 0).replace('{b}', Number(v.del) || 0)}</small></div>${v.current === true ? (D.r.external === true ? `<small>${x('vlast')}</small>` : `<small class="ok">${x('vnow')}</small>`) : can(root.r40skill, 'skill_version_revert') ? btn(x('vback'), `data-r4d="v:${Number(v.v)}"${D.busy ? ' disabled' : ''}`) : ''}</li>`).join('')}</ul>` : `<p>${x('vnone')}</p>`) + (D.err ? `<p class="r4-msg bad" role="alert">${esc(D.err)}</p>` : '');
    o.innerHTML = `<div class="ov"><div class="sys r4 r4-dlg" role="dialog" aria-modal="true" aria-labelledby="r4dt" data-no-t data-r4dlg><h2 id="r4dt">${D.kind === 'rm' ? x('rmq') : x(D.kind === 'read' ? 'textof' : 'olds')}</h2><p><b>${n}</b></p>${h}<div class="r4-ac">${btn(x(D.kind === 'rm' ? 'cancel' : 'close'), `data-r4d="x"${D.busy ? ' disabled' : ''}`)}${act}</div></div></div>`;
    const f = o.querySelector('[data-r4d="x"]'); if (f) f.focus();
  }
  function dlgShut() { const o = doc.getElementById('over'); if (o && o.querySelector('[data-r4dlg]')) o.innerHTML = ''; const f = D.from && doc.querySelector(`[data-r4sk="${D.from}"]`); if (f) f.focus(); D.from = ''; D.s = null; D.busy = false; D.seq++; }
  async function dlgOpen(kind, s) {
    const K = root.r40skill; if (!s || !K || !K._st.act) return;
    const q = ++D.seq; Object.assign(D, { kind, s, r: null, err: '', busy: false }); dlgDraw(); if (kind === 'rm') return;
    try { const r = await K._st.act({ type: kind === 'read' ? 'skill_read' : 'skill_versions', name: s.name }); if (q !== D.seq) return; if (!r || (kind === 'read' && typeof r.text !== 'string')) throw new Error('odd'); D.r = r; }
    catch (e) { if (q !== D.seq) return; D.err = say(X.cannotread); }
    dlgDraw();
  }
  async function dlgDo(v) {
    const s = D.s, kind = D.kind, r = D.r; if (!s || D.busy || !root.r40owner) return;
    D.busy = true; D.err = ''; dlgDraw(); S.msg.skill = '';
    try { // 驗證窗會蓋掉這個窗:做成就收掉，沒做成把窗開回來、寫原因
      if (kind === 'rm') { await root.r40owner.act('skill_delete', { name: s.name }, '刪除技能 ' + s.name, [['', say(X.rms)]]); S.msg.skill = () => s.name + ': ' + say(X.rmd); }
      else { const a = await root.r40owner.act('skill_version_revert', { name: s.name, v }, '技能 ' + s.name + ' 回退到 v' + v, [['', say(X.vsay) + (r && r.external === true ? say(X.ext) : '')]]); S.msg.skill = () => s.name + ': ' + say(a && a.on === false ? X.vdone : X.vdone2); }
      S.bad.skill = false; dlgShut();
    } catch (e) { Object.assign(D, { s, kind, r, busy: false, err: say(X.fail) + why(e) }); dlgDraw(); }
    root.r40skill.list(true).catch(() => {}); paint('skill');
  }

  /* ---------- GitHub ---------- */
  function gh() {
    const G = root.r40gh, ST = G._st, R = G._repos(), tok = G._has('repo_gh_token'), saved = (n) => ST.saved.includes(n);
    const at = !R.length ? 0 : R.every(saved) ? 2 : 1, step = (i, k) => `<li class="${i < at ? 'ok' : i === at && i !== 1 ? 'now' : ''}"><i>${i < at ? '✓' : i + 1}</i><span>${x(k)}${i < at ? `<small>${x('done')}</small>` : i === at ? `<small>${x(i === 1 ? 'maybe' : 'next')}</small>` : ''}</span></li>`;
    const rows = R.map((n, i) => `<article class="r4-it r4-hv on"><span class="r4-ic">${ico('gh')}</span><div class="r4-nm"><b>${esc(n)}</b><small class="${saved(n) ? 'ok' : ''}">${x(saved(n) ? 'key1' : 'keyq')}</small></div><span></span>${tok ? `<div class="r4-ac">${saved(n) ? link(x('chk'), `data-r40ghtok="${i}" aria-label="${esc(n)}: ${x('chk')}"`) : btn(x('getk'), `data-r40ghtok="${i}" aria-label="${esc(n)}: ${x('getk')}"`, true)}</div>` : ''}</article>`).join('');
    const add = G._has('repo_register') ? `<button type="button" class="r4-add" data-r40ghadd${root.r40owner ? '' : ' disabled'}>${x('addr')}</button>` : `<button type="button" class="r4-add" data-todo="lb.gh">${x('addr')}</button>`;
    return done('gh', wrap(intro('gh') + box('', `<h3>${x('steps')}</h3><ol class="r4-st">${step(0, 'st1')}${step(1, 'st2')}${step(2, 'st3')}</ol>`) + head('repos', R.length || '') + (rows || box('dash', `<h3>${x('norepo')}</h3><p>${x('norepos')}</p>`))) + note(ST.msg, ST.bad) + wrap(add + box('dash', `<p>${x('safe')}</p>`)));
  }

  /* ---------- 重畫:捲到哪、停在哪一顆、打到一半的字都留著 ---------- */
  const LAST = {}; // 每一頁最近一次畫的字:剛打開時對得上，就不再畫一次
  const mark = (el) => { for (const a of el.attributes || []) if (/^data-(r4|lb)/.test(a.name)) return [a.name, a.value]; return null; };
  let WANT = null; // 改動中那顆先不能按，焦點放不回去:等它能按再放
  const PSQ = '[data-r40psk]', psv = (n) => (n.type === 'checkbox' ? [n.checked, n.defaultChecked] : n.options ? [n.value, ([...n.options].find((o) => o.defaultSelected) || {}).value] : [n.value, n.defaultValue]);
  const SEEN = {}; // 外掛設定剛存好的那一次照新的值畫，其他時候把還沒存的字帶過去
  const sawPs = () => { if (root.r40plug) for (const [id, P] of Object.entries(root.r40plug._st.ps || {})) SEEN[id] = P && P.msg; };
  function swap(b, h) {
    if (!b || b.__h === h) { sawPs(); return; }
    const f = doc.activeElement, inb = f && f !== b && b.contains(f), m = inb ? mark(f) : !f || f === doc.body ? WANT : null, sel = inb && m && typeof f.selectionStart === 'number' ? f.selectionStart : null, y = b.scrollTop;
    const kept = [...b.querySelectorAll(PSQ)].map((n) => [n.dataset.r40psid, n.dataset.r40psk, ...psv(n)]).filter((a) => a[2] !== a[3]);
    b.innerHTML = h; b.__h = h;
    for (const [id, k, v, d0] of kept) {
      const P = (root.r40plug && root.r40plug._st.ps && root.r40plug._st.ps[id]) || {}; if (P.msg && !P.msg.bad && SEEN[id] !== P.msg) continue;
      const n = [...b.querySelectorAll(PSQ)].find((e) => e.dataset.r40psid === id && e.dataset.r40psk === k); if (n && psv(n)[1] === d0) { if (n.type === 'checkbox') n.checked = v; else n.value = v; }
    }
    sawPs();
    b.scrollTop = y; WANT = null;
    if (!m) return;
    const e = [...b.querySelectorAll(`[${m[0]}]`)].find((n) => n.getAttribute(m[0]) === m[1]);
    if (e && e.disabled) { WANT = m; return; }
    if (e) { e.focus({ preventScroll: true }); if (sel !== null) try { e.setSelectionRange(sel, sel); } catch (err) { /* 數字框不給設 */ } }
  }
  const paint = (k) => { const M = root[MODS[k]]; if (M && M._repaint) M._repaint(); };
  // shell.js 換一頁會把整個面板重寫:畫完再把四顆放到內容下面，並讓這一頁的圖示動一次
  function done(k, h) { LAST[k] = h; if (typeof queueMicrotask === 'function') queueMicrotask(() => dock(k)); return h; }
  function dock(k) {
    const p = doc.getElementById('lbp'); if (!p || typeof LBC === 'undefined' || LBC !== k || p.querySelector('.r4-dock')) return; // eslint-disable-line no-undef
    const b = p.querySelector('.pb'); if (!b) return;
    if (b.__h === undefined) b.__h = LAST[k];
    const n = doc.createElement('nav'); n.className = 'r4-dock'; n.setAttribute('aria-label', say(X.pages)); n.setAttribute('data-no-t', '');
    n.innerHTML = PAGES.map((q) => `<button type="button" class="r4-hv" ${q === k ? 'aria-current="page"' : `data-lbk="${q}"`}>${ico(q)}<span>${x(q)}</span></button>`).join('');
    p.append(n); b.classList.add('r4-run'); setTimeout(() => b.classList.remove('r4-run'), 3200);
  }

  /* ---------- 操作 ---------- */
  doc.addEventListener('click', (e) => {
    const c = e.target.closest ? (q) => e.target.closest(q) : () => null;
    if (c('[data-lbfx]') && doc.querySelector('#lbp.up .r4-dock')) { const z = doc.querySelector('#lbp [data-lbx]'); if (z) { e.preventDefault(); e.stopPropagation(); z.click(); return; } } // 四頁開著時四顆已經在下面，再按「功能」= 收起來
    if (c('[data-lbk],[data-lbx]')) { S.msg = {}; if (root.r40look && root.r40look._forget) root.r40look._forget(); return; }
    const b = c('[data-r4intro],[data-r4again],[data-r4open],[data-r4fix],[data-r4f],[data-r4leg],[data-r4back],[data-r4auto],[data-r4ed],[data-r4sk],[data-r4d]'); if (!b || b.disabled) return;
    e.preventDefault(); e.stopPropagation();
    const d = b.dataset, K = root.r40look;
    if ('r4intro' in d) { flip(d.r4intro); paint(d.r4intro); }
    else if ('r4again' in d) { if (c('.pb') && typeof LBC !== 'undefined' && LBC === 'skill') root.r40skill.list(true).catch(() => {}); else root.r40plug._load(); } // eslint-disable-line no-undef
    else if ('r4open' in d) { S.open[d.r4open] = !S.open[d.r4open]; paint('plug'); }
    else if ('r4fix' in d) reinstall(d.r4fix);
    else if ('r4f' in d) { S.f = d.r4f; paint('plug'); }
    else if ('r4leg' in d) { if (S.q) { S.q = ''; S.leg = false; } else S.leg = !S.leg; paint('plug'); }
    else if ('r4back' in d) K._back();
    else if ('r4auto' in d) { const L = K._read(); L.auto = !L.auto; K._set(L); }
    else if ('r4ed' in d) { const L = K._read(); K._open(d.r4ed, d.r4ed === 'g' ? L.ground || (doc.documentElement.dataset.theme === 'light' ? 'light' : 'dark') : L.accent); paint('theme'); const n = doc.querySelector('.pb [data-r40lkname]'); if (n) n.focus(); }
    else if ('r4sk' in d) { const [k, i] = d.r4sk.split(':'); D.from = d.r4sk; dlgOpen(k, (root.r40skill._st.rows || [])[+i]); }
    else if (d.r4d === 'x') { if (!D.busy) dlgShut(); }
    else dlgDo(Number(d.r4d.split(':')[1]) || 0);
  }, true);
  const typed = (e) => { if (e.target && e.target.hasAttribute && e.target.hasAttribute('data-r4q') && !e.isComposing) { S.q = String(e.target.value); paint('plug'); } }; // 注音、拼音選字中先不重畫
  doc.addEventListener('input', typed, true); doc.addEventListener('compositionend', typed, true);
  doc.addEventListener('keydown', (e) => { if (e.key === 'Escape' && D.s && !D.busy && doc.querySelector('[data-r4dlg]')) { e.preventDefault(); e.stopImmediatePropagation(); dlgShut(); } }, true);
  // 換語言:四頁照新的語言重畫
  if (typeof MutationObserver === 'function') new MutationObserver(() => { const n = doc.querySelector('.r4-dock'); if (n) n.remove(); PAGES.forEach(paint); }).observe(doc.documentElement, { attributes: true, attributeFilter: ['lang'] });

  root.r40four = { plug, theme, skill, gh, swap, _s: S, _d: D, _dlg: dlgOpen, _do: dlgDo, _fix: reinstall, _dock: dock, _words: { X, INTRO, PERM, PLUGS, LEG, AIBSK, GR, AC, FZ }, _ico: ICO };
  PAGES.forEach(paint); // 比那四支晚載到:已經開著的那一頁換成新的畫面
})(typeof window !== 'undefined' ? window : globalThis);
