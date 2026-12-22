//! What people read, in the four languages (DEV-RULES R22). The ledger and `--json` have the
//! fixed words; only these are shown to a person. They say "check", not "knife", unless it is one.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    ZhTw,
    Ja,
    Ko,
}

pub const LANGS: [Lang; 4] = [Lang::En, Lang::ZhTw, Lang::Ja, Lang::Ko];

impl Lang {
    /// `zh-TW`, `zh_TW.UTF-8`, `ja`, …; a language there is no text in is English.
    pub fn of(tag: &str) -> Lang {
        match tag.get(..2).unwrap_or("").to_ascii_lowercase().as_str() {
            "zh" => Lang::ZhTw,
            "ja" => Lang::Ja,
            "ko" => Lang::Ko,
            _ => Lang::En,
        }
    }
}

/// `(word, [English, 繁體中文, 日本語, 한국어])`.
type Line = (&'static str, [&'static str; 4]);

const LINES: &[Line] = &[
    // the states of a check
    ("wait", ["waiting", "等著跑", "待機中", "대기 중"]),
    ("reused", ["reused", "沿用上次", "前回の結果を使用", "이전 결과 사용"]),
    ("base", ["checking it is green first", "先確認沒改時是綠的", "変更前が緑か確認中", "변경 전 통과 확인 중"]),
    ("run", ["running", "正在跑", "実行中", "실행 중"]),
    ("bit", ["passed", "過了", "合格", "통과"]),
    ("miss", ["failed", "沒過", "不合格", "실패"]),
    ("wrong", ["failed, but not the test that should", "紅了，但不是該紅的那一支", "失敗したが、該当のテストではない", "실패했지만 그 테스트가 아님"]),
    ("norun", ["did not run", "沒跑成", "実行できず", "실행 못 함"]),
    ("unsure", ["not sure", "不確定", "不明", "확실하지 않음"]),
    // the same for a knife
    ("knife-bit", ["caught", "有抓到", "検出した", "잡아냄"]),
    ("knife-miss", ["not caught", "沒抓到", "検出できず", "못 잡음"]),
    // why it waits
    ("never-ran", ["never ran here", "這裡沒跑過", "まだ実行していない", "아직 실행한 적 없음"]),
    ("interrupted", ["broken off last time", "上次跑到這裡中斷", "前回ここで中断", "지난번 여기서 중단됨"]),
    ("last-not-green", ["did not pass last time", "上次沒過", "前回は不合格", "지난번 통과 못 함"]),
    ("last-unsure", ["was not sure last time", "上次不確定", "前回は不明", "지난번 확실하지 않음"]),
    ("cannot-tell", ["cannot tell what changed", "看不出有沒有變", "変更の有無が不明", "변경 여부를 알 수 없음"]),
    ("env-changed", ["tools or settings changed", "工具或設定換過", "ツールか設定が変わった", "도구나 설정이 바뀜"]),
    ("file-changed", ["files changed", "檔案有改", "ファイルが変わった", "파일이 바뀜"]),
    ("again-from-start", ["after a change this version runs everything again", "檔案改過以後，這一版會全部重跑", "変更後、この版ではすべて実行し直す", "변경 후 이 버전에서는 모두 다시 실행"]),
    ("same", ["nothing changed", "什麼都沒變", "変更なし", "변경 없음"]),
    ("this-round", ["ran in this round before it broke off", "這一輪中斷前已跑過", "中断前にこの回で実行済み", "중단 전 이번 회차에서 실행됨"]),
    // why it did not run
    ("not-started", ["the program could not be started", "程式叫不起來", "プログラムを起動できない", "프로그램을 시작할 수 없음"]),
    ("not-allowed", ["the file may not be run: chmod +x on it", "這個檔案沒有執行權限，要先 chmod +x", "実行権限がない。chmod +x が必要", "실행 권한이 없음. chmod +x 필요"]),
    ("timed-out", ["took too long", "跑太久，已停掉", "時間切れ", "시간 초과"]),
    ("nothing-ran", ["no test ran", "一支測試都沒跑到", "テストが一つも実行されていない", "실행된 테스트 없음"]),
    ("not-counted", ["it ended well, but does not say how many tests ran: look at its output", "它回報成功，但沒說跑了幾支測試；請打開完整輸出看一眼", "成功で終わったが、実行したテスト数が不明。出力を確認", "성공으로 끝났지만 실행한 테스트 수를 알려 주지 않음. 출력을 확인"]),
    ("end-hidden", ["whether all of this went well cannot be told from its end. After ← stands what could hide it: a mark, a script or file that was not found, a tool that is not known, or one that starts others. Look at its output to be sure", "從它最後的結果，看不出是不是每一步都成功，所以不能算過。← 後面是可能把失敗蓋掉的地方：一個符號、找不到的腳本或檔案、不認得的工具，或會再去叫別人做事的工具。請打開完整輸出確認", "最後の結果だけでは、すべて成功したか分からない。← の後ろが失敗を隠しうる箇所（記号、見つからないスクリプトやファイル、未知のツール、他を起動するツール）。出力を確認", "마지막 결과만으로는 모든 단계가 성공했는지 알 수 없음. ← 뒤는 실패를 가릴 수 있는 부분: 기호, 찾을 수 없는 스크립트나 파일, 모르는 도구, 다른 것을 실행하는 도구. 출력을 확인"]),
    ("says-errors", ["it ended well, but in what it said a tool speaks of an error: look at its output", "它回報成功，但過程中有工具說出了錯誤，所以不能算過；請打開完整輸出看一眼", "成功で終わったが、途中でツールがエラーを出している。出力を確認", "성공으로 끝났지만 도중에 도구가 오류를 알림. 출력을 확인"]),
    ("tool-not-installed", ["a tool it needs is not installed yet (npm install, pip install, …)", "它要用的工具還沒安裝，請先照專案說明安裝（例如 npm install、pip install）", "必要なツールが未インストール（npm install、pip install など）", "필요한 도구가 아직 설치되지 않음 (npm install, pip install 등)"]),
    ("package-missing", ["perhaps a package is not installed yet (npm install, pip install, composer install)", "可能是套件還沒安裝（npm install、pip install、composer install）", "パッケージが未インストールかもしれない（npm install、pip install、composer install）", "패키지가 아직 설치되지 않았을 수 있음 (npm install, pip install, composer install)"]),
    ("one-found-none", ["one of its tools found no test at all, another passed", "裡面有一個工具一支測試都沒找到，另一個過了", "一つのツールはテストを見つけられず、別のツールは合格", "한 도구는 테스트를 찾지 못했고 다른 도구는 통과"]),
    ("said-failed", ["the tool says a test failed, though its command ended well", "工具說有測試沒過，但這行指令最後還是回報成功", "テストの失敗が出ているのに、コマンドは成功で終わった", "도구는 테스트 실패라고 했지만 명령은 성공으로 끝남"]),
    ("commands-changed", ["the project's settings changed while this ran, so it was not started: run this again and look at them", "跑到一半專案的設定檔被改過，這項沒有執行。再跑一次，看過新的內容", "実行中に設定ファイルが変わったため、開始しなかった。もう一度実行して内容を確認", "실행 중 설정 파일이 바뀌어 시작하지 않음. 다시 실행해 내용을 확인"]),
    ("stopped", ["stopped", "被停下來", "停止された", "중지됨"]),
    ("engine-stopped", ["the run ended before it", "還沒輪到就結束了", "順番の前に終了した", "차례 전에 끝남"]),
    ("base-red", ["red before any change", "還沒改就是紅的", "変更前から失敗", "변경 전부터 실패"]),
    ("unsafe-path", ["its path leads out of the project", "路徑跑到專案外面", "パスがプロジェクトの外", "경로가 프로젝트 밖"]),
    ("anchor", ["the text to change is not there exactly once", "要改的那段字不是剛好一處", "変更する文がちょうど一か所にない", "바꿀 글이 정확히 한 곳에 없음"]),
    ("not-built", ["does not build with the change", "改了以後編不過", "変更後にビルドできない", "변경 후 빌드 안 됨"]),
    ("tree-changed", ["the files did not come back as they were", "檔案沒有還原成原樣", "ファイルが元に戻らなかった", "파일이 원래대로 돌아오지 않음"]),
    ("leftovers", ["left programs running", "有程式沒收掉", "プログラムが残った", "프로그램이 남아 있음"]),
    ("output-unread", ["its output could not be read", "輸出讀不了", "出力を読めない", "출력을 읽을 수 없음"]),
    ("ambiguous", ["two tests have that name", "有兩支同名的測試", "同じ名前のテストが二つある", "같은 이름의 테스트가 둘"]),
    ("not-here", ["this machine has no tool for it", "這台缺工具", "この機械に道具がない", "이 기기에 도구가 없음"]),
    ("knife-gone", ["the change was taken back while it ran", "跑到一半改的字被還原", "実行中に変更が戻された", "실행 중 변경이 되돌려짐"]),
    ("knife-unread", ["this line of the file cannot be read", "這一行讀不懂", "この行を読めない", "이 줄을 읽을 수 없음"]),
    ("no-knife", ["this line does something else than a knife", "這一行不是刀，是別的動作", "この行はナイフではない別の動作", "이 줄은 나이프가 아닌 다른 동작"]),
    ("a-control", ["this is a control: run the file with aib-knife", "這是對照組，要用 aib-knife 跑", "これは対照。aib-knife で実行する", "이것은 대조군. aib-knife로 실행"]),
    // the plugins
    ("timesave-grade", ["1 First what may fail", "① 可能錯的先檢查", "① 失敗しそうなものから", "① 실패할 것부터"]),
    ("timesave-precheck", ["2 Says first what is missing", "② 開始前先說缺什麼", "② 始める前に足りない物を言う", "② 시작 전에 없는 것 알림"]),
    ("timesave-shadow", ["3 What was not touched", "③ 沒動到的", "③ 変わっていないもの", "③ 바뀌지 않은 것"]),
    ("timesave-hosts", ["4 Shared over machines", "④ 多台電腦分著跑", "④ 複数の機械で分担", "④ 여러 기기로 나눔"]),
    ("not-installed", ["not installed", "沒裝", "未インストール", "설치 안 됨"]),
    ("off", ["off", "已關", "オフ", "꺼짐"]),
    ("none-installed", ["No time-saving plugin is installed: everything ran the ordinary way.", "四個省時外掛都沒裝，這次照平常的方式全跑。", "時短プラグインは一つも入っていない。通常どおりすべて実行した。", "시간 절약 플러그인이 하나도 없음. 평소처럼 모두 실행함."]),
    ("release", ["not used before a release", "發佈前不用", "公開前は使わない", "배포 전에는 안 씀"]),
    ("no-time", ["not asked: the time for plugins was used up", "沒問：外掛的時間用完了", "聞いていない：時間切れ", "묻지 않음: 시간 소진"]),
    ("taken", ["had something to say on: {}", "給了建議：{} 項", "提案した件数：{}", "의견을 준 항목: {}"]),
    ("taken-none", ["nothing to say", "沒有要提醒的", "特になし", "할 말 없음"]),
    ("dropped", ["ran, but its answer was not used", "有跑，但它的答案沒採用", "動いたが、答えは使わなかった", "실행했지만 답을 쓰지 않음"]),
    ("not-used", ["installed, but could not be used", "有裝，但沒辦法用", "インストール済みだが使えない", "설치됐지만 쓸 수 없음"]),
    // why a plugin could not be used, and why its answer was not
    ("p-switches_unread", ["the on/off settings do not read", "開關設定讀不懂", "オン・オフの設定を読めない", "켜기/끄기 설정을 읽을 수 없음"]),
    ("p-plugins-unread", ["the plugin folder does not read", "外掛資料夾讀不了", "プラグインのフォルダを読めない", "플러그인 폴더를 읽을 수 없음"]),
    ("p-needs_newer_aib", ["it wants another version of aib", "它要的 aib 版本不同", "別の版の aib が必要", "다른 버전의 aib가 필요함"]),
    ("p-paid_not_checked", ["its payment was not checked", "還沒確認付費", "支払いが未確認", "결제가 확인되지 않음"]),
    ("p-no_such_command", ["it has no program of that name", "裡面沒有這支程式", "その名のプログラムがない", "그 이름의 프로그램이 없음"]),
    ("p-no_sum", ["it does not say what its program should be", "沒寫程式的指紋", "プログラムの照合値がない", "프로그램의 확인 값이 없음"]),
    ("p-missing", ["its program is not there", "程式檔不見了", "プログラムがない", "프로그램이 없음"]),
    ("p-outside", ["its program lies outside its folder", "程式檔不在它自己的資料夾", "プログラムがフォルダの外にある", "프로그램이 폴더 밖에 있음"]),
    ("p-not_a_file", ["its program is no plain file", "程式檔不是一般檔案", "プログラムが通常のファイルではない", "프로그램이 일반 파일이 아님"]),
    ("p-sum_differs", ["its program is not the one it came with: install the plugin again", "程式檔和安裝時不一樣，請重裝這個外掛", "プログラムが元と違う。入れ直しが必要", "프로그램이 설치할 때와 다름. 다시 설치 필요"]),
    ("p-not-read", ["it does not read", "內容讀不懂", "内容を読めない", "내용을 읽을 수 없음"]),
    ("p-not-started", ["it could not be started", "叫不起來", "起動できない", "시작할 수 없음"]),
    ("p-ended-badly", ["it ended with an error", "它自己出錯", "エラーで終わった", "오류로 끝남"]),
    ("p-late", ["it took too long", "想太久，不等它", "時間切れ", "시간 초과"]),
    ("p-too-much", ["it said too much", "回的內容太長", "出力が多すぎる", "출력이 너무 많음"]),
    ("p-held-open", ["it left a program running", "它留了程式沒收掉", "プログラムを残した", "프로그램을 남겨 둠"]),
    ("p-stopped", ["it was stopped", "被停下來", "停止された", "중지됨"]),
    ("p-other-form", ["it answers in another form", "回答的格式不同", "答えの形式が違う", "답의 형식이 다름"]),
    ("p-not-listed", ["it spoke of a check that is not on the list", "提到清單上沒有的項目", "一覧にない項目を答えた", "목록에 없는 항목을 말함"]),
    ("p-twice", ["it spoke of one check twice", "同一項說了兩次", "同じ項目を二度答えた", "같은 항목을 두 번 말함"]),
    ("p-no-such-need", ["it named something no check needs", "說缺一樣沒人需要的東西", "必要とされていない物を答えた", "아무도 필요로 하지 않는 것을 말함"]),
    ("p-not-its-row", ["it pointed at a record that is not this check's", "指到別項的紀錄", "別の項目の記録を指した", "다른 항목의 기록을 가리킴"]),
    ("p-no-such-host", ["it named a computer that is not there", "說了一台不存在的電腦", "存在しない機械を答えた", "없는 컴퓨터를 말함"]),
    ("one-computer", ["there is only this computer: it saves no time yet", "只有一台電腦，這個先不會省時間", "この機械だけなので、まだ時短にならない", "컴퓨터가 한 대뿐이라 아직 시간을 줄이지 못함"]),
    // the round
    ("total", ["in all", "全部", "全部", "전체"]),
    ("would-same", ["need not run again; this version runs it all the same", "照理不用重跑；這一版還是全部照跑", "再実行は不要なはずだが、この版ではすべて実行", "다시 안 돌려도 되지만 이 버전에서는 모두 실행"]),
    ("would-not-run", ["missing", "缺", "足りない物", "없는 것"]),
    ("need-program", ["program {}", "程式 {}", "プログラム {}", "프로그램 {}"]),
    ("need-path", ["{} (is it installed?)", "{}（還沒安裝套件？）", "{}（未インストール？）", "{} (설치 안 됨?)"]),
    ("need-text-once", ["the text to change in {}", "{} 裡要改的那段字", "{} の変更箇所", "{} 안의 바꿀 글"]),
    ("guess-wrong", ["The plugins guessed wrong on", "外掛猜錯的", "プラグインの予想が外れたもの", "플러그인이 잘못 짐작한 것"]),
    ("all-ran", ["Everything listed above ran.", "上面列的都跑完了。", "上に挙げたものはすべて実行した。", "위에 적힌 것은 모두 실행함."]),
    ("go-on", ["To go on from here", "要接著跑", "続きから実行", "이어서 실행"]),
    ("go-on-knives", ["To go on from here, run the same line with --continue", "要接著跑，同一行指令後面加上 --continue 再執行一次", "続きから実行するには、同じ行に --continue を付ける", "이어서 하려면 같은 줄에 --continue를 붙여 실행"]),
    ("left-out", ["{} tests left out", "略過 {} 支測試", "スキップ {} 件", "건너뛴 테스트 {}개"]),
    ("some-failed", ["Failed: {}.", "有 {} 項沒過。", "不合格：{} 件。", "실패: {}개."]),
    ("all-passed", ["All passed.", "全部通過。", "すべて合格。", "모두 통과."]),
    ("confirmed", ["Sure: {} passed. Not sure: {}.", "已確認 {} 項通過，{} 項不確定。", "合格を確認：{} 件。不明：{} 件。", "통과 확인: {}개. 확실하지 않음: {}개."]),
    ("some-not-run", ["Could not run: {}.", "有 {} 項沒跑成。", "実行できなかったもの：{} 件。", "실행하지 못한 것: {}개."]),
    ("not-all-ran", ["Still waiting: {}. There may be more wrong.", "還有 {} 項沒跑，可能還有別的錯。", "未実行：{} 件。他にも誤りがあるかもしれない。", "아직 안 돌린 것: {}개. 다른 오류가 있을 수 있음."]),
    ("stopped-at", ["Stopped after {} of {}.", "停在第 {} 項，共 {} 項。", "{} 件目で停止（全 {} 件）。", "{}번째에서 멈춤 (전체 {}개)."]),
    ("engine-failed", ["The run broke", "跑到一半自己壞了", "実行が途中で壊れた", "실행이 도중에 깨짐"]),
    ("not-gone-on", ["Could not go on from last time, so it started over", "沒辦法接著上次跑，已從頭開始", "前回の続きから始められず、最初から実行した", "지난번에 이어서 할 수 없어 처음부터 시작함"]),
    ("no-round-yet", ["there is no earlier run to go on from", "沒有可以接著跑的上一次", "続きから始められる前回がない", "이어서 할 이전 실행이 없음"]),
    ("no-open-round", ["the last one ran to its end", "上次已經全部跑完", "前回は最後まで実行済み", "지난번은 끝까지 실행됨"]),
    ("other-checks", ["the list of checks is another one", "要檢查的項目不一樣了", "確認の一覧が違う", "확인 목록이 다름"]),
    ("too-old", ["it is more than 14 days ago", "超過 14 天了", "14日より前", "14일이 지남"]),
    ("record-damaged", ["its record is damaged", "紀錄有損壞", "記録が壊れている", "기록이 손상됨"]),
    ("moved", ["Files changed while it ran, so the results are of no one version: run it again to be sure. Files that tools write belong in .gitignore; then they are not counted", "跑的時候檔案有改，各項結果可能不是同一版，請再跑一次。如果是工具自己寫的檔，加進 .gitignore 就不會再算", "実行中にファイルが変わったため、結果は一つの版のものではない。もう一度実行を。ツールが書くファイルは .gitignore に入れれば数えない", "실행 중 파일이 바뀌어 결과가 한 버전의 것이 아님. 다시 실행 필요. 도구가 쓰는 파일은 .gitignore에 넣으면 세지 않음"]),
    ("unwatched", ["Could not look at all files, so it cannot be said whether some changed while it ran.", "沒辦法看完所有檔案，說不準跑的時候有沒有被改過。", "すべてのファイルを確認できず、実行中の変更の有無は不明。", "모든 파일을 볼 수 없어 실행 중 바뀌었는지 알 수 없음."]),
    ("not-run-here", ["The project's own checks that were not run here", "專案自己還有這些檢查，這裡沒跑", "プロジェクトにあるが、ここでは実行していない確認", "프로젝트에 있지만 여기서 돌리지 않은 확인"]),
    ("over", ["Folders not looked into (projects to test with, or a link that leads out)", "沒看的資料夾（測試用的材料，或連到專案外面）", "見ていないフォルダ（テスト用の素材、またはプロジェクトの外へのリンク）", "보지 않은 폴더 (테스트용 재료 또는 프로젝트 밖으로 가는 링크)"]),
    ("untested", ["No tests in", "沒有測試的部分", "テストがない部分", "테스트가 없는 부분"]),
    ("expected", ["the test that should fail", "應該要紅的測試", "失敗するはずのテスト", "실패해야 할 테스트"]),
    ("not-release", ["This is an everyday check, no proof for going live.", "這只是平常的檢查，不能當作上線前的證明。", "これは普段の確認で、公開してよい証明にはならない。", "평소 확인일 뿐, 배포해도 된다는 증명은 아님."]),
    ("bad-rows", ["Lines of the record that could not be read (something may be missing here)", "紀錄裡讀不懂的行數（這裡可能少列東西）", "読めない記録の行数（ここに抜けがあるかもしれない）", "읽을 수 없는 기록 줄 수 (여기에 빠진 것이 있을 수 있음)"]),
    ("outputs", ["Whole outputs", "完整輸出", "全出力", "전체 출력"]),
    ("no-round", ["No round has run here yet.", "這裡還沒跑過。", "ここではまだ実行していない。", "여기서는 아직 실행한 적 없음."]),
    ("what-is", ["what is {}? A folder goes after --root", "看不懂 {}；資料夾要寫在 --root 後面", "{} とは？ フォルダは --root の後に書く", "{} 을(를) 알 수 없음. 폴더는 --root 뒤에"]),
    ("not-a-folder", ["{} is not a folder", "{} 不是資料夾", "{} はフォルダではない", "{} 은(는) 폴더가 아님"]),
    ("running-now", ["A round is running now.", "現在正在跑。", "いま実行中。", "지금 실행 중."]),
    ("files-since", ["Files changed since: these results are not of what is here now.", "之後檔案有改，下面不是現在這一版的結果。", "その後ファイルが変わった。以下は今の版の結果ではない。", "그 뒤 파일이 바뀜. 아래는 지금 버전의 결과가 아님."]),
    ("earlier", ["earlier", "更早那次", "以前の回", "이전 회차"]),
    ("ago-now", ["just now", "剛剛", "たった今", "방금"]),
    ("ago-min", ["{} minutes ago", "{} 分鐘前", "{} 分前", "{}분 전"]),
    ("ago-hour", ["{} hours ago", "{} 小時前", "{} 時間前", "{}시간 전"]),
    ("ago-day", ["{} days ago", "{} 天前", "{} 日前", "{}일 전"]),
    // the project
    ("nothing-known", ["I do not know this kind of project; this version cannot check it.", "認不出這是什麼專案，這一版還不能檢查它。", "この種類のプロジェクトは分からず、この版では確認できない。", "어떤 프로젝트인지 알 수 없어 이 버전에서는 확인할 수 없음."]),
    ("types", ["types", "型別", "型", "타입"]),
    ("build", ["build", "打包", "ビルド", "빌드"]),
    ("test", ["tests", "測試", "テスト", "테스트"]),
    ("preview", ["to look at it", "預覽", "プレビュー", "미리보기"]),
    ("no-tests", ["has no tests", "沒有測試可跑", "テストがない", "테스트가 없음"]),
    ("kind-not-checked", ["this version cannot check this kind of project", "這一版還不能檢查這種專案", "この版ではこの種類を確認できない", "이 버전에서는 이 종류를 확인할 수 없음"]),
    ("tests-not-wired", ["there are test files, but the project does not say with which command to run them", "有測試檔，但專案沒寫要用哪行指令跑", "テストのファイルはあるが、実行するコマンドが書かれていない", "테스트 파일은 있지만 실행할 명령이 적혀 있지 않음"]),
    ("tests-above", ["it has tests and no command for them: the one of the folder above may run them, which cannot be told from here", "它有測試，自己沒寫指令；上層那行可能有跑到，從這裡看不出來", "テストはあるがコマンドがない。上のフォルダのものが実行したかもしれないが、ここからは不明", "테스트는 있지만 명령이 없음. 위 폴더의 명령이 돌렸을 수 있으나 여기서는 알 수 없음"]),
    ("tests-not-reached", ["its test command does not find these test files (Python: a folder may want an __init__.py, a name must begin with test)", "它的測試指令找不到這些測試檔（Python：資料夾要有 __init__.py，檔名要用 test 開頭）", "テストのコマンドが次のファイルを見つけられない（Python：フォルダに __init__.py、名前は test で始める）", "테스트 명령이 이 파일을 찾지 못함 (Python: 폴더에 __init__.py, 이름은 test로 시작)"]),
    ("tests-elsewhere", ["its tests have a command by another name, which is not run here (see below)", "它的測試要用別的指令跑，這裡不跑（名稱列在下面）", "テストは別の名前のコマンドで、ここでは実行しない（下に表示）", "테스트 명령 이름이 달라 여기서 돌리지 않음 (아래에 표시)"]),
    ("test-watches", ["its test command stays and watches, so it would never end: add one that runs once (\"test:run\")", "它的測試指令會一直開著不結束，請另外加一個跑一次就停的（test:run）", "テストの指定が監視のまま終わらない。一度で終わるもの（test:run）が必要", "테스트 명령이 감시 모드라 끝나지 않음. 한 번만 도는 명령(test:run)이 필요"]),
    ("types-in-parts", ["its type check goes over several parts, and no command does that: add \"typecheck\": \"tsc -b\" to scripts in package.json", "型別檢查分成好幾塊，專案沒有一次查完的指令：在 package.json 的 scripts 加一行 \"typecheck\": \"tsc -b\"", "型検査が複数に分かれ、まとめるコマンドがない。package.json の scripts に \"typecheck\": \"tsc -b\" を追加", "타입 검사가 여러 부분으로 나뉘고 한 번에 하는 명령이 없음. package.json의 scripts에 \"typecheck\": \"tsc -b\" 추가"]),
    ("not-all-seen", ["not all folders were looked at (too many, or one that does not open)", "有些資料夾沒看到（太多，或打不開）", "すべてのフォルダは見ていない（多すぎるか、開けない）", "모든 폴더를 보지는 못함 (너무 많거나 열 수 없음)"]),
    ("no-scheme", ["Xcode apps cannot be checked in this version", "這一版還不能檢查 Xcode 專案", "この版では Xcode を確認できない", "이 버전에서는 Xcode를 확인할 수 없음"]),
    ("marker-unread", ["its settings file does not read", "設定檔讀不懂", "設定ファイルを読めない", "설정 파일을 읽을 수 없음"]),
    ("tips", ["Could be quicker (your settings; nothing was changed)", "可以更快（要改你的設定，這裡沒有動）", "速くできる（設定は変えていない）", "더 빠르게 할 수 있음 (설정은 바꾸지 않음)"]),
    ("tsc-incremental", ["tsconfig.json \"incremental\": true. Type checks after the first are quicker; it writes one more file.", "tsconfig.json 加 \"incremental\": true。第二次起型別檢查比較快；會多一個快取檔。", "tsconfig.json に \"incremental\": true。二回目から型検査が速い。ファイルが一つ増える。", "tsconfig.json에 \"incremental\": true. 두 번째부터 타입 검사가 빠름. 파일이 하나 늘어남."]),
    ("tsc-skip-lib", ["tsconfig.json \"skipLibCheck\": true. Quicker; type errors inside packages are no longer said.", "tsconfig.json 加 \"skipLibCheck\": true。比較快；但套件自己的型別錯不會再報。", "tsconfig.json に \"skipLibCheck\": true。速いが、パッケージ内の型誤りは出なくなる。", "tsconfig.json에 \"skipLibCheck\": true. 빠르지만 패키지 안의 타입 오류는 안 나옴."]),
    ("eslint-cache", ["eslint --cache. Only changed files are looked at again; it writes one more file.", "eslint 加 --cache。只再看有改的檔；會多一個快取檔。", "eslint に --cache。変わったファイルだけ見直す。ファイルが一つ増える。", "eslint에 --cache. 바뀐 파일만 다시 봄. 파일이 하나 늘어남."]),
    ("confirm-first", ["These lines come from the project and run on this computer. Programs that they start in turn are not shown here. Read them, then run:", "這些指令是專案自己寫的，會在這台電腦上執行；它們再叫起來的程式不會列在這裡。看過沒問題，再執行這一行：", "これらはプロジェクトの指定で、この機械で実行される。そこから起動されるプログラムは表示されない。確認後、次を実行：", "이 명령은 프로젝트가 정한 것이며 이 컴퓨터에서 실행됨. 여기서 다시 시작되는 프로그램은 표시되지 않음. 확인 후 다음을 실행:"]),
];

/// The text of `word` with its `{}` filled in, one after another.
pub fn say_with(lang: Lang, word: &str, with: &[&str]) -> String {
    let mut out = say(lang, word).to_owned();
    for w in with {
        out = out.replacen("{}", w, 1);
    }
    out
}

/// The text of `word`; a word that is not here is shown as it is.
pub fn say(lang: Lang, word: &str) -> &str {
    let n = LANGS.iter().position(|l| *l == lang).unwrap_or(0);
    LINES
        .iter()
        .find(|(w, _)| *w == word)
        .map_or(word, |(_, t)| t[n])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::STATES;

    #[test]
    fn every_word_is_there_once_in_four_languages() {
        for (n, (w, t)) in LINES.iter().enumerate() {
            assert!(t.iter().all(|t| !t.trim().is_empty()), "reason: empty {w}");
            let holes = |t: &str| t.matches("{}").count();
            assert!(
                t.iter().all(|x| holes(x) == holes(t[0])),
                "reason: hole {w}"
            );
            assert!(
                LINES[n + 1..].iter().all(|(o, _)| o != w),
                "reason: twice {w}"
            );
        }
        for s in STATES {
            assert_ne!(say(Lang::Ko, s.word()), s.word());
        }
        for w in crate::ask::PLUGINS {
            assert_ne!(say(Lang::En, w), w);
        }
        assert_eq!(Lang::of("zh_TW.UTF-8"), Lang::ZhTw);
        assert_eq!(Lang::of("fr"), Lang::En);
        assert_eq!(Lang::of(""), Lang::En);
    }
}
