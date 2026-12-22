// SPDX-License-Identifier: Apache-2.0
//! What a person reads, in the page's four languages (DEV-RULES R22). The lines' own names
//! (`aib = …`) stay the same in every language, so a report can be read by whoever gets it.

use crate::Part;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    ZhTw,
    Ja,
    Ko,
}

/// Where the line about plugin names stands in [`Words::never`].
pub const NEVER_NAMES: usize = 6;

pub struct Words {
    pub title: &'static str,
    pub not_sent: &'static str,
    versions: &'static str,
    plugins: &'static str,
    checks: &'static str,
    pub left_out: &'static str,
    pub unread: &'static str,
    pub none: &'static str,
    /// What the words in the versions mean.
    pub versions_legend: &'static str,
    /// What the words after a plugin's version mean.
    pub plugins_legend: &'static str,
    /// What the self-check's words mean.
    pub legend: &'static str,
    pub not_included: &'static str,
    pub never: [&'static str; 8],
    /// In place of [`NEVER_NAMES`] when the user asked for the names.
    pub names_in: &'static str,
    /// `{n}` plugin names asked for and not put in.
    pub names_held: &'static str,
    /// `{n}` values left out for their shape.
    pub hidden: &'static str,
    pub ask: &'static str,
    /// `{file}`.
    pub saved: &'static str,
    pub not_saved: &'static str,
    /// `{why}`.
    pub save_failed: &'static str,
    pub usage: &'static str,
}

impl Words {
    pub fn part(&self, p: Part) -> &'static str {
        match p {
            Part::Versions => self.versions,
            Part::Plugins => self.plugins,
            Part::Checks => self.checks,
        }
    }
}

impl Lang {
    pub const ALL: [Lang; 4] = [Lang::En, Lang::ZhTw, Lang::Ja, Lang::Ko];

    /// A page language (`zh-TW`) or a system's locale (`zh_TW.UTF-8`); any Chinese reads
    /// Traditional Chinese, as the page does. `None`: not one of the four.
    pub fn of(s: &str) -> Option<Lang> {
        let l = s.trim().to_ascii_lowercase();
        let base = l.split(['-', '_', '.', '@']).next().unwrap_or("");
        match base {
            "en" => Some(Lang::En),
            "zh" => Some(Lang::ZhTw),
            "ja" => Some(Lang::Ja),
            "ko" => Some(Lang::Ko),
            _ => None,
        }
    }

    pub fn words(self) -> &'static Words {
        match self {
            Lang::En => &EN,
            Lang::ZhTw => &ZH_TW,
            Lang::Ja => &JA,
            Lang::Ko => &KO,
        }
    }
}

static EN: Words = Words {
    title: "AIB problem report",
    not_sent: "This is everything in the report. AIB has not sent it; you decide whether to.",
    versions: "Versions",
    plugins: "Plugins",
    checks: "Self-check results",
    left_out: "You chose to leave this part out.",
    unread: "This part could not be read on this computer.",
    none: "None.",
    versions_legend: "unread = could not be read; no_version = this system gives no version number.",
    plugins_legend: "on, off = the plugin's switch: what you set, or its own default if you never set it. switch_unread = your switches could not be read.\n\
ok = can run; builtin = part of AIB; name_of_builtin = a folder with a built-in plugin's name, which AIB does not run.\n\
no_sum = the plugin lists no checksum, so AIB does not run it; sum_differs = the program file is not the one that was installed; missing = the file is gone; outside, not_a_file = the program is not a plain file inside the plugin's folder.\n\
paid_not_checked = a paid plugin, which this version cannot run; switches_unread = not run, because your switches could not be read.\n\
folders_not_read = folders that are no plugin AIB can read; plugin_folders, builtin_plugins = unread: that list could not be read.",
    legend: "ok = fine; failed = something is wrong; unverified = could not be proven here, not necessarily broken; unsupported, not_wired = this system or version does not have it; rows_not_known = how many results this report does not know.",
    not_included: "Not included",
    never: [
        "Conversations with any AI",
        "Your second brain, notes and personas",
        "Keys, tokens and passwords",
        "E-mail addresses, account names and this computer's name",
        "Folder and file paths, project and website names",
        "Log text",
        "The names of plugins AIB does not know, such as your own (shown as other-plugin-1)",
        "The self-check's explanations, which can name a folder",
    ],
    names_in: "You asked for plugin names: they are in, as their folders are called, and may hold any of the above. Please look through them.",
    names_held: "{n} plugin name(s) were not shown, because they may hold your account name or a key (they are other-plugin-1 and so on)",
    hidden: "{n} value(s) did not look the way they should, so they were left out (shown as ?)",
    ask: "Save this as a file on this computer? Nothing is sent. [y/N] ",
    saved: "Saved on this computer: {file}\nAIB has not sent it. If you want to send it, attach the file yourself.",
    not_saved: "Not saved. Nothing was written.",
    save_failed: "The report could not be saved: {why}",
    usage: "aib-support: show a problem report, and save it if you want. Nothing is ever sent.\n\
  --leave-out versions|plugins|checks   leave a part out (can be used more than once)\n\
  --plugin-names                        include the names of plugins AIB does not know\n\
  --save                                save without asking\n\
  --out <folder>                        where to save (your home folder if not given)\n\
  --lang en|zh-TW|ja|ko                 language\n\
  --aibd <file>                         the aibd program to ask (the one beside this if not given)",
};

static ZH_TW: Words = Words {
    title: "AIB 問題回報",
    not_sent: "回報的內容就是下面這些，沒有別的。AIB 沒有把它送出去，要不要寄由你決定。",
    versions: "版本",
    plugins: "外掛",
    checks: "體檢結果",
    left_out: "你選擇不放這一段。",
    unread: "這台電腦上讀不到這一段。",
    none: "沒有。",
    versions_legend: "unread = 讀不到；no_version = 這個系統沒有版本號碼。",
    plugins_legend: "on、off = 外掛的開關：你設的，沒設過就是外掛自己的預設。switch_unread = 讀不到你的開關設定。\n\
ok = 可以執行；builtin = AIB 內建；name_of_builtin = 資料夾用了內建外掛的名字，AIB 不執行它。\n\
no_sum = 外掛沒有附檢查碼，所以 AIB 不執行；sum_differs = 程式檔不是當初安裝的那一個；missing = 檔案不見了；outside、not_a_file = 程式不是外掛資料夾裡的一般檔案。\n\
paid_not_checked = 付費外掛，這個版本還不能執行；switches_unread = 讀不到你的開關設定，所以不執行。\n\
folders_not_read = AIB 讀不懂的資料夾有幾個；plugin_folders、builtin_plugins = unread：那份清單讀不到。",
    legend: "ok = 正常；failed = 有問題；unverified = 在這台電腦上無法確認，不代表壞了；unsupported、not_wired = 這個系統或版本沒有這項功能；rows_not_known = 這份回報不認得的結果有幾個。",
    not_included: "沒有放進來的",
    never: [
        "你和任何 AI 的對話",
        "第二大腦、筆記和人格",
        "金鑰、權杖和密碼",
        "電子郵件地址、帳號名稱和這台電腦的名稱",
        "資料夾和檔案的路徑、專案和網站的名稱",
        "紀錄檔的內容",
        "AIB 不認得的外掛名稱（例如你自己做的，寫成 other-plugin-1）",
        "體檢結果的說明文字，因為裡面可能有資料夾名稱",
    ],
    names_in: "你選了要放外掛名稱：照資料夾的名字寫，裡面可能有上面任何一種，請自己看一遍。",
    names_held: "有 {n} 個外掛的名字沒有放，因為裡面可能有你的帳號名稱或金鑰（寫成 other-plugin-1 這樣）",
    hidden: "有 {n} 個值的格式不對，所以沒有放（寫成 ?）",
    ask: "要存成這台電腦上的一個檔嗎？不會送出去。[y/N] ",
    saved: "已經存到這台電腦：{file}\nAIB 沒有把它送出去。想寄的話，請自己附上這個檔。",
    not_saved: "沒有存檔，也沒有寫出任何檔案。",
    save_failed: "回報存不起來：{why}",
    usage: "aib-support：先讓你看問題回報的內容，要的話再存成檔。不會送出任何東西。\n\
  --leave-out versions|plugins|checks   不放某一段（可以用很多次）\n\
  --plugin-names                        也放 AIB 不認得的外掛的名字\n\
  --save                                不問，直接存\n\
  --out <資料夾>                        存在哪裡（沒寫就存在你的家目錄）\n\
  --lang en|zh-TW|ja|ko                 語言\n\
  --aibd <檔案>                         要問哪一支 aibd（沒寫就用旁邊那一支）",
};

static JA: Words = Words {
    title: "AIB 問題レポート",
    not_sent: "レポートの内容は以下がすべてです。AIB は送信していません。送るかどうかはあなたが決めます。",
    versions: "バージョン",
    plugins: "プラグイン",
    checks: "セルフチェックの結果",
    left_out: "この部分は含めないことを選びました。",
    unread: "このコンピューターではこの部分を読み取れませんでした。",
    none: "ありません。",
    versions_legend: "unread = 読み取れない、no_version = このシステムにはバージョン番号がない。",
    plugins_legend: "on・off = プラグインのオン／オフ：あなたの設定、未設定ならプラグイン自身の初期値。switch_unread = オン／オフの設定を読み取れない。\n\
ok = 実行できる、builtin = AIB に内蔵、name_of_builtin = 内蔵プラグインと同じ名前のフォルダー（AIB は実行しません）。\n\
no_sum = プラグインにチェックサムがないため、AIB は実行しません、sum_differs = プログラムファイルがインストール時のものと違う、missing = ファイルがない、outside・not_a_file = プログラムがプラグインのフォルダー内の通常のファイルではない。\n\
paid_not_checked = 有料プラグイン（このバージョンでは実行できません）、switches_unread = オン／オフの設定を読み取れないため実行しません。\n\
folders_not_read = AIB が読み取れないフォルダーの数、plugin_folders・builtin_plugins = unread：その一覧を読み取れない。",
    legend: "ok = 正常、failed = 問題あり、unverified = ここでは確認できない（故障とは限りません）、unsupported・not_wired = このシステムまたはバージョンにはない機能、rows_not_known = このレポートが把握していない項目の数。",
    not_included: "含まれていないもの",
    never: [
        "AI との会話",
        "セカンドブレイン、ノート、ペルソナ",
        "キー、トークン、パスワード",
        "メールアドレス、アカウント名、このコンピューターの名前",
        "フォルダーやファイルのパス、プロジェクトやサイトの名前",
        "ログの内容",
        "AIB が把握していないプラグインの名前（自作のものなど。other-plugin-1 と表示）",
        "セルフチェックの説明文（フォルダー名を含むことがあるため）",
    ],
    names_in: "プラグイン名を含めることを選びました。フォルダー名のまま表示するため、上のどれかを含むことがあります。確認してください。",
    names_held: "{n} 個のプラグイン名は、アカウント名やキーを含む可能性があるため表示していません（other-plugin-1 のように表示）",
    hidden: "{n} 個の値は想定した形ではなかったため、含めていません（? と表示）",
    ask: "このコンピューターにファイルとして保存しますか？送信はされません。[y/N] ",
    saved: "このコンピューターに保存しました：{file}\nAIB は送信していません。送る場合は、このファイルをご自身で添付してください。",
    not_saved: "保存していません。ファイルは作成されていません。",
    save_failed: "レポートを保存できませんでした：{why}",
    usage: "aib-support：問題レポートの内容を表示し、必要なら保存します。何も送信しません。\n\
  --leave-out versions|plugins|checks   一部を含めない（複数回指定可）\n\
  --plugin-names                        AIB が把握していないプラグインの名前も含める\n\
  --save                                確認せずに保存する\n\
  --out <フォルダー>                    保存先（省略時はホームフォルダー）\n\
  --lang en|zh-TW|ja|ko                 言語\n\
  --aibd <ファイル>                     問い合わせる aibd（省略時は隣にあるもの）",
};

static KO: Words = Words {
    title: "AIB 문제 보고서",
    not_sent: "보고서의 내용은 아래가 전부입니다. AIB는 보내지 않았으며, 보낼지는 직접 결정합니다.",
    versions: "버전",
    plugins: "플러그인",
    checks: "자체 점검 결과",
    left_out: "이 부분은 넣지 않기로 선택했습니다.",
    unread: "이 컴퓨터에서 이 부분을 읽을 수 없습니다.",
    none: "없습니다.",
    versions_legend: "unread = 읽을 수 없음, no_version = 이 시스템에는 버전 번호가 없음.",
    plugins_legend: "on·off = 플러그인의 켜기/끄기: 직접 설정한 값, 설정한 적이 없으면 플러그인의 기본값. switch_unread = 켜기/끄기 설정을 읽을 수 없음.\n\
ok = 실행 가능, builtin = AIB 내장, name_of_builtin = 내장 플러그인과 이름이 같은 폴더(AIB가 실행하지 않음).\n\
no_sum = 플러그인에 체크섬이 없어 AIB가 실행하지 않음, sum_differs = 프로그램 파일이 설치 당시와 다름, missing = 파일이 없음, outside·not_a_file = 프로그램이 플러그인 폴더 안의 일반 파일이 아님.\n\
paid_not_checked = 유료 플러그인(이 버전에서는 실행할 수 없음), switches_unread = 켜기/끄기 설정을 읽을 수 없어 실행하지 않음.\n\
folders_not_read = AIB가 읽을 수 없는 폴더의 수, plugin_folders·builtin_plugins = unread: 그 목록을 읽을 수 없음.",
    legend: "ok = 정상, failed = 문제 있음, unverified = 여기서는 확인할 수 없음(고장이라는 뜻은 아님), unsupported·not_wired = 이 시스템이나 버전에 없는 기능, rows_not_known = 이 보고서가 이름을 모르는 항목의 수.",
    not_included: "포함하지 않은 것",
    never: [
        "AI와 나눈 대화",
        "세컨드 브레인, 노트, 페르소나",
        "키, 토큰, 비밀번호",
        "이메일 주소, 계정 이름, 이 컴퓨터의 이름",
        "폴더와 파일 경로, 프로젝트와 웹사이트 이름",
        "로그 내용",
        "AIB가 모르는 플러그인의 이름(직접 만든 것 등, other-plugin-1로 표시)",
        "자체 점검의 설명 문장(폴더 이름이 들어 있을 수 있음)",
    ],
    names_in: "플러그인 이름을 넣기로 선택했습니다. 폴더 이름 그대로이므로 위의 내용이 들어 있을 수 있습니다. 직접 확인하세요.",
    names_held: "플러그인 이름 {n}개는 계정 이름이나 키가 들어 있을 수 있어 표시하지 않았습니다(other-plugin-1처럼 표시)",
    hidden: "값 {n}개는 예상한 형태가 아니어서 넣지 않았습니다(?로 표시)",
    ask: "이 컴퓨터에 파일로 저장할까요? 전송되지 않습니다. [y/N] ",
    saved: "이 컴퓨터에 저장했습니다: {file}\nAIB는 보내지 않았습니다. 보내려면 이 파일을 직접 첨부하세요.",
    not_saved: "저장하지 않았습니다. 만든 파일이 없습니다.",
    save_failed: "보고서를 저장할 수 없습니다: {why}",
    usage: "aib-support: 문제 보고서의 내용을 보여 주고, 원하면 저장합니다. 아무것도 보내지 않습니다.\n\
  --leave-out versions|plugins|checks   한 부분을 뺍니다(여러 번 쓸 수 있음)\n\
  --plugin-names                        AIB가 모르는 플러그인의 이름도 넣습니다\n\
  --save                                묻지 않고 저장합니다\n\
  --out <폴더>                          저장할 곳(없으면 홈 폴더)\n\
  --lang en|zh-TW|ja|ko                 언어\n\
  --aibd <파일>                         물어볼 aibd(없으면 옆에 있는 것)",
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locale_or_a_page_language_is_read() {
        for (s, want) in [
            ("zh_TW.UTF-8", Some(Lang::ZhTw)),
            ("zh-TW", Some(Lang::ZhTw)),
            ("ja_JP", Some(Lang::Ja)),
            ("ko", Some(Lang::Ko)),
            ("en_US.UTF-8", Some(Lang::En)),
            ("C.UTF-8", None),
            ("", None),
        ] {
            assert_eq!(Lang::of(s), want, "reason: {s}");
        }
    }

    #[test]
    fn every_language_keeps_the_places_that_are_filled_in() {
        for l in Lang::ALL {
            let w = l.words();
            assert!(w.hidden.contains("{n}"), "reason: hidden_{l:?}");
            assert!(w.names_held.contains("{n}"), "reason: held_{l:?}");
            assert!(w.saved.contains("{file}"), "reason: saved_{l:?}");
            assert!(w.save_failed.contains("{why}"), "reason: failed_{l:?}");
            assert!(
                w.never[NEVER_NAMES].contains("other-plugin-1"),
                "reason: names_{l:?}"
            );
            for flag in [
                "--leave-out",
                "--plugin-names",
                "--save",
                "--out",
                "--lang",
                "--aibd",
            ] {
                assert!(w.usage.contains(flag), "reason: usage_{l:?}_{flag}");
            }
        }
    }

    #[test]
    fn each_language_has_its_own_words() {
        let titles = Lang::ALL.map(|l| l.words().title);
        assert_eq!(
            titles,
            [
                "AIB problem report",
                "AIB 問題回報",
                "AIB 問題レポート",
                "AIB 문제 보고서"
            ],
            "reason: titles"
        );
    }
}
