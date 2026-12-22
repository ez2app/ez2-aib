//! The plugin area on the built-in page (PLAN-skipstop-master H1b, the page's half):
//! `POST /api/v1/act` with
//!
//! - `{"type":"plugin_list"}`: every folder under `<AIB home>/plugins`, with its name, version,
//!   one line, whether it is switched on, and whether its command can be run now (`runs`: `ok`
//!   or the fixed word of [`aib_plugin::No`]). A folder whose file is not understood is listed
//!   with `problem`, never left out. Read only.
//! - `{"type":"plugin_set","name":…,"on":true|false}`: the user's switch for one installed
//!   plugin ([`aib_plugin::set_switch`]: under a lock, written beside and renamed). From the
//!   built-in page in this pairing only. The answer is the list after the change.
//!
//! A plugin is on by default when its file says so; the switch is the user's and wins. Nothing
//! here installs, removes or runs a plugin.

use std::path::{Path, PathBuf};

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

pub const LIST: &str = "plugin_list";
pub const SET: &str = "plugin_set";
pub const MARKETPLACE_LIST: &str = "marketplace_list";
pub const MARKETPLACE_INSTALL: &str = "marketplace_install";
pub const TIER_GET: &str = "skipstop_tier_get";
pub const TIER_SET: &str = "skipstop_tier_set";

/// The plugins built into aibd (DESIGN-plugins-perf-clean-ebab8-1127 §A–§C): their work is
/// aibd's own code, so they name no command; their switch is the user's, in the same switches
/// file. Built-in is where a plugin comes from (this table), never what its file says about its
/// developer (3e53b PRE-READ A: a third party may write "Ez2"). The names are fixed: other code
/// reads the switches by them (disk_clean, and c2f0b's perf-thermal).
pub const BUILTIN: &[(&str, &str)] = &[
    (
        crate::disk_clean::PLUGIN,
        r#"{"schema":"aib-plugin/v1","name":"disk-clean","version":"1.0.0",
        "summary":"清理空間:只列 AI 工具留下的舊版、下載快取與紀錄檔,你勾、你確認,才搬進 AIB 的垃圾桶(7 天後才真的刪)",
        "paid":false,"default":"off","developer":"Ez2","license":"Proprietary",
        "platforms":["macos","windows"],"permissions":["files.delete.listed"],"updated":"2026-11-27",
        "titles":{
        "zh-TW":"清理空間",
        "ko":"디스크 정리",
        "ja":"ディスクの整理",
        "en":"Disk cleanup"},
        "summaries":{
        "zh-TW":"清理空間:只列 AI 工具留下的舊版、下載快取與紀錄檔,你勾、你確認,才搬進 AIB 的垃圾桶(7 天後才真的刪)",
        "ko":"디스크 정리: AI 도구가 남긴 이전 버전, 다운로드 캐시, 로그 파일만 보여 줍니다. 직접 선택하고 확인한 것만 AIB 휴지통으로 옮깁니다(실제 삭제는 7일 후).",
        "ja":"ディスクの整理:AI ツールが残した古いバージョン、ダウンロードキャッシュ、ログファイルだけを一覧にします。あなたが選んで確認したものだけを AIB のごみ箱へ移します(本当に削除するのは 7 日後)。",
        "en":"Disk cleanup: lists only old versions, download caches and log files left by AI tools. Only what you tick and confirm moves to AIB's trash (deleted for good after 7 days)."},
        "icon":"broom"}"#,
    ),
    // ebab8 22:31: the file is here; its work (aib-sys priority, thermal switch) is c2f0b's, which
    // reads the switches for this very name
    (
        PERF_THERMAL,
        r#"{"schema":"aib-plugin/v1","name":"perf-thermal","version":"1.0.0",
        "summary":"效能與溫度:熱或記憶體吃緊時只降 AIB 自己開的程式的優先順序、太熱時暫不開新席;優化鈕列出要做的事,你確認才做",
        "paid":false,"default":"off","developer":"Ez2","license":"Proprietary",
        "platforms":["macos","windows"],"permissions":["processes.priority","seats.close.idle"],"updated":"2026-11-27",
        "titles":{
        "zh-TW":"效能與溫度",
        "ko":"성능과 온도",
        "ja":"パフォーマンスと温度",
        "en":"Performance and heat"},
        "summaries":{
        "zh-TW":"效能與溫度:熱或記憶體吃緊時只降 AIB 自己開的程式的優先順序、太熱時暫不開新席;優化鈕列出要做的事,你確認才做",
        "ko":"성능과 온도: 컴퓨터가 뜨겁거나 메모리가 부족하면 AIB가 직접 실행한 프로그램의 우선순위만 낮춥니다. 너무 뜨거우면 새 좌석을 잠시 열지 않습니다. 최적화 버튼은 할 일을 보여 주고, 확인한 뒤에만 실행합니다.",
        "ja":"パフォーマンスと温度:本体が熱いときやメモリが足りないときは、AIB が自分で起動したプログラムの優先度だけを下げます。熱すぎるときは新しい席をしばらく開きません。最適化ボタンはやることを一覧にし、あなたが確認してから実行します。",
        "en":"Performance and heat: when the computer runs hot or low on memory, only the programs AIB itself started get a lower priority; when it is too hot, no new seat opens for now. The optimize button lists what it would do and does it only after you confirm."},
        "icon":"thermo"}"#,
    ),
    // DESIGN-multi-account-plugin-ebab8-1127 r1 (6770f): accounts and relaying them
    (
        crate::account_relay::PLUGIN,
        r#"{"schema":"aib-plugin/v1","name":"account-relay","version":"1.0.0",
        "summary":"多帳號接力:同一家 AI 先登入好幾組帳號,一組用到上限,新開的席自動改用下一組;加、刪、排順序都要你確認",
        "paid":false,"default":"off","developer":"Ez2","license":"Proprietary",
        "platforms":["macos","windows"],"permissions":["accounts.relay"],"updated":"2026-11-27",
        "titles":{
        "zh-TW":"多帳號接力",
        "ko":"계정 릴레이",
        "ja":"アカウントリレー",
        "en":"Account relay"},
        "summaries":{
        "zh-TW":"多帳號接力:同一家 AI 先登入好幾組帳號,一組用到上限,新開的席自動改用下一組;加、刪、排順序都要你確認",
        "ko":"계정 릴레이: 같은 AI의 계정을 여러 개 미리 로그인해 두면, 하나가 한도에 도달했을 때 새로 여는 좌석이 자동으로 다음 계정을 씁니다. 추가, 삭제, 순서 변경은 모두 직접 확인해야 합니다.",
        "ja":"アカウントリレー:同じ AI のアカウントを複数ログインしておくと、1 つが上限に達したとき、新しく開く席は自動で次のアカウントを使います。追加・削除・並べ替えはすべてあなたの確認が必要です。",
        "en":"Account relay: sign in to several accounts of the same AI ahead of time; when one reaches its limit, newly opened seats switch to the next one automatically. Adding, removing and reordering all need your confirmation."},
        "icon":"key"}"#,
    ),
    // FLOW 1.1 (AI Dev Flow 做法 r2): its own database file and routes (crate::dev_flow)
    (
        crate::dev_flow::PLUGIN,
        r#"{"schema":"aib-plugin/v1","name":"ai-dev-flow","version":"1.0.0",
        "summary":"AI 開發流程:把一件事拆成小項目,AI 照規章一步一步做、交單、互審,你驗收",
        "paid":false,"default":"off","developer":"Ez2","license":"Proprietary",
        "platforms":["macos","windows"],"permissions":["seats.drive.flow"],"updated":"2026-12-11",
        "titles":{
        "zh-TW":"AI 開發流程",
        "ko":"AI 개발 플로우",
        "ja":"AI 開発フロー",
        "en":"AI Dev Flow"},
        "summaries":{
        "zh-TW":"AI 開發流程:把一件事拆成小項目,AI 照規章一步一步做、交單、互審,你驗收",
        "ko":"AI 개발 플로우: 하나의 일을 작은 항목으로 나누면 AI가 규칙에 따라 한 단계씩 작업하고, 결과를 제출하고, 서로 검토합니다. 마지막 확인은 직접 합니다.",
        "ja":"AI 開発フロー:ひとつの仕事を小さな項目に分け、AI がルールに沿って一歩ずつ作業し、提出し、互いにレビューします。最後の確認はあなたが行います。",
        "en":"AI Dev Flow: splits a job into small items; AI works through them step by step by the rulebook, hands in and reviews each other's work, and you do the final check."},
        "icon":"code"}"#,
    ),
    // SPEC-host-plugin-seat-source B (Andy 12-15; AIB plugin spec v1 r2 §8): "auto" = on when
    // this computer has a host other than itself, decided once (crate::host_plugin::settle_in)
    (
        crate::host_plugin::PLUGIN,
        r#"{"schema":"aib-plugin/v1","name":"aib-host","version":"1.0.0",
        "summary":"AIB 主機:其他主機的 CPU、記憶體、空間、溫度與誰在用,只在你看著時才量;空間門檻與清理(先列給你看)",
        "paid":false,"default":"auto","developer":"Ez2","license":"Proprietary",
        "platforms":["macos","windows"],"permissions":["hosts.read","limits.write"],"updated":"2026-12-15",
        "titles":{
        "zh-TW":"AIB 主機",
        "ko":"AIB 호스트",
        "ja":"AIB ホスト",
        "en":"AIB Hosts"},
        "summaries":{
        "zh-TW":"AIB 主機:其他主機的 CPU、記憶體、空間、溫度與誰在用,只在你看著時才量;空間門檻與清理(先列給你看)",
        "ko":"AIB 호스트: 다른 호스트의 CPU, 메모리, 공간, 온도와 누가 쓰고 있는지를 보고 있을 때만 측정합니다. 공간 기준과 정리(먼저 목록으로 보여 줍니다).",
        "ja":"AIB ホスト:ほかのホストの CPU・メモリ・空き容量・温度と使用中の人を、見ているあいだだけ測ります。空き容量のしきい値と整理(まず一覧で見せます)。",
        "en":"AIB Hosts: CPU, memory, space, temperature and who is using your other hosts, measured only while you look; a space threshold and cleanup (listed for you first)."},
        "icon":"cloud"}"#,
    ),
    // r41 #13 (Andy 12-16 23:5x; afb95 REVIEW-r41-13-brain-lib-plan): where the second-brain
    // library is (crate::brain_lib); off until the owner turns it on
    (
        crate::brain_lib::PLUGIN,
        r#"{"schema":"aib-plugin/v1","name":"aib-brain-lib","version":"1.0.0",
        "summary":"第二大腦庫:看預設的 ~/Ez2/Vault 在不在;不在就掃你的個人資料夾找現有的庫,或新開一個;換庫要你本人確認",
        "paid":false,"default":"off","developer":"Ez2","license":"Proprietary",
        "platforms":["macos","windows"],"permissions":["files.read.home","library.set"],"updated":"2026-12-17",
        "titles":{
        "zh-TW":"第二大腦庫",
        "ko":"두 번째 두뇌 라이브러리",
        "ja":"第二の脳ライブラリ",
        "en":"Second-brain library"},
        "summaries":{
        "zh-TW":"第二大腦庫:看預設的 ~/Ez2/Vault 在不在;不在就掃你的個人資料夾找現有的庫,或新開一個;換庫要你本人確認",
        "ko":"두 번째 두뇌 라이브러리: 기본 위치 ~/Ez2/Vault가 있는지 확인합니다. 없으면 개인 폴더에서 기존 라이브러리를 찾거나 새로 만듭니다. 라이브러리를 바꾸려면 본인 확인이 필요합니다.",
        "ja":"第二の脳ライブラリ:既定の ~/Ez2/Vault があるか確かめます。なければ個人フォルダから既存のライブラリを探すか、新しく作ります。ライブラリの変更にはあなた本人の確認が必要です。",
        "en":"Second-brain library: checks whether the default ~/Ez2/Vault is there; if not, finds an existing library in your home folder or makes a new one. Changing the library needs your own confirmation."},
        "icon":"book"}"#,
    ),
    // claudebot design §6.11/§6.13 and the shared bot core plan: 「BOT 串接」 (Andy 12-20), the bot
    // seats (crate::bot) and the Duet seat's mailbox on GitHub (crate::duet_mailbox). The switch keeps
    // its old name, so a machine that turned it on keeps it on.
    (
        crate::duet_mailbox::PLUGIN,
        r#"{"schema":"aib-plugin/v1","name":"duet-mailbox","version":"0.3.0",
        "summary":"BOT 串接:開 bot 席,讓 aibd 替它送信、收回覆;Claude Duet 的信貼到你指定的 GitHub PR,「[Duet]」開頭的回覆收回 aib;信的內容會存在那個 GitHub 儲存庫",
        "paid":false,"default":"off","developer":"Ez2","license":"Proprietary",
        "platforms":["macos","windows","linux"],"permissions":["seats.message"],"updated":"2026-12-20",
        "titles":{
        "zh-TW":"BOT 串接",
        "ko":"봇 연결",
        "ja":"BOT 連携",
        "en":"Bot connections"},
        "summaries":{
        "zh-TW":"BOT 串接:開 bot 席,讓 aibd 替它送信、收回覆;Claude Duet 的信貼到你指定的 GitHub PR,「[Duet]」開頭的回覆收回 aib;信的內容會存在那個 GitHub 儲存庫",
        "ko":"봇 연결: 봇 좌석을 열고 aibd가 대신 편지를 보내고 답장을 받아 옵니다. Claude Duet 편지는 지정한 GitHub PR에 댓글로 올라가고, \"[Duet]\"으로 시작하는 답장을 aib로 가져옵니다. 편지 내용은 그 GitHub 저장소에 남습니다.",
        "ja":"BOT 連携:bot 席を開き、aibd が代わりに手紙を送り返信を受け取ります。Claude Duet あての手紙は指定の GitHub PR にコメントとして投稿され、「[Duet]」で始まる返信を aib に取り込みます。手紙の内容はその GitHub リポジトリに残ります。",
        "en":"Bot connections: open bot seats, and aibd sends their letters and brings back their replies. Letters for Claude Duet go as comments on the GitHub pull request you name, and replies that start with \"[Duet]\" come back into aib. The letters' text is kept in that GitHub repository."},
        "icon":"mail"}"#,
    ),
    // 「AIB 排程」 (Andy 12-23 00:49: a plugin, at work only when it is on): the timed sentences
    // (crate::seat_tick). Only the systems whose owner key signs an entry are named
    (
        crate::seat_tick::PLUGIN,
        r#"{"schema":"aib-plugin/v1","name":"aib-schedule","version":"1.0.0",
        "summary":"AIB 排程:時間到了,替你對一位 AI 說一句你寫好的話;每隔幾分鐘或每天幾點,錯過只補一次,額度用完就等;新增和修改要你按指紋",
        "paid":false,"default":"off","developer":"Ez2","license":"Proprietary",
        "platforms":["macos"],"permissions":["seats.message"],"updated":"2026-12-23",
        "titles":{
        "zh-TW":"AIB 排程",
        "ko":"AIB 예약",
        "ja":"AIB スケジュール",
        "en":"AIB Schedule"},
        "summaries":{
        "zh-TW":"AIB 排程:時間到了,替你對一位 AI 說一句你寫好的話;每隔幾分鐘或每天幾點,錯過只補一次,額度用完就等;新增和修改要你按指紋",
        "ko":"AIB 예약: 정한 시간이 되면 미리 써 둔 말을 AI 한 명에게 대신 전합니다. 몇 분마다 또는 매일 정한 시각에 보내며, 놓치면 한 번만 보충하고 사용량이 다 차면 기다립니다. 추가와 수정에는 지문 확인이 필요합니다.",
        "ja":"AIB スケジュール:時間になると、あなたが書いておいた一言を 1 人の AI に代わりに伝えます。数分ごと、または毎日決まった時刻に。逃した分は 1 回だけ送り、使用量が上限なら待ちます。追加と変更には指紋の確認が必要です。",
        "en":"AIB Schedule: when the time comes, it says a sentence you wrote to one AI for you. Every so many minutes or at a set time each day; a missed one is made up once, and one that meets a usage limit waits. Adding and changing need your fingerprint."},
        "icon":"clock"}"#,
    ),
];

/// The built-in plugin for performance and temperature (DESIGN §B; c2f0b reads its switch).
pub const PERF_THERMAL: &str = "perf-thermal";

/// The built-in plugins, read with the plugin file's own reader (a table that does not read is
/// a test failure, [`tests::every_builtin_plugin_reads`]; at run time it is left out).
pub fn builtins() -> Vec<aib_plugin::Manifest> {
    BUILTIN
        .iter()
        .filter_map(|(name, text)| aib_plugin::parse_builtin(text, name).ok())
        .collect()
}

/// Is the built-in plugin `name` switched on now? A switches file that cannot be read is off
/// (as for every plugin); a name that is no built-in plugin is off.
pub fn builtin_on(home: &Path, name: &str) -> bool {
    let Some(m) = builtins().into_iter().find(|m| m.name == name) else {
        return false;
    };
    aib_plugin::read_switches(&aib_plugin::switches_file(home))
        .is_ok_and(|s| aib_plugin::switched_on(&m, &s))
}

/// What a plugin says about itself, as the page shows it: `null` / `[]` = not said.
fn info_of(m: &aib_plugin::Manifest) -> Value {
    let i = &m.info;
    json!({
        "developer": i.developer, "homepage": i.homepage, "license": i.license,
        "platforms": i.platforms,
        "permissions": i.permissions.iter()
            .map(|w| json!({"word": w, "known": aib_plugin::info::permission_known(w)}))
            .collect::<Vec<_>>(),
        "updated": i.updated,
    })
}

fn with_info(mut row: Value, m: &aib_plugin::Manifest, builtin: bool) -> Value {
    if let (Some(r), Value::Object(i)) = (row.as_object_mut(), info_of(m)) {
        r.extend(i);
        r.insert("builtin".into(), Value::from(builtin));
        // the same fact as a word (ebab8 22:31: `source=builtin`)
        r.insert(
            "source".into(),
            Value::from(if builtin { "builtin" } else { "folder" }),
        );
        // DECISION-itemcard §六 1: the one card the page draws for plugins, themes and skills
        // (the fields above stay for the page as it is)
        let measured = aib_plugin::card::Measured::of_file(if builtin {
            aib_plugin::card::Source::Builtin
        } else {
            aib_plugin::card::Source::Local
        });
        let card = aib_plugin::card::of_plugin(m);
        r.insert(
            "card".into(),
            card.to_json(aib_plugin::card::DEFAULT_LANG, &measured, None),
        );
    }
    row
}

/// The list the page is shown, from the plugin area under `home`.
pub fn list(home: &Path, windows: bool) -> Value {
    let dir = aib_plugin::plugins_dir(home);
    let found = match aib_plugin::find(&dir) {
        Ok(f) => f,
        Err(_) => return json!({ "state": "unreadable" }),
    };
    let switches = aib_plugin::read_switches(&aib_plugin::switches_file(home));
    let builtin = builtins();
    // the built-in plugins come after the installed ones (callers read the folders' rows first)
    let builtin_rows: Vec<Value> = builtin
        .iter()
        .map(|m| {
            let on = switches
                .as_ref()
                .ok()
                .map(|s| aib_plugin::switched_on(m, s));
            with_info(
                json!({
                    "name": m.name, "version": m.version, "summary": m.summary,
                    "paid": m.paid, "default_on": m.default_on, "on": on, "runs": "builtin",
                }),
                m,
                true,
            )
        })
        .collect();
    let mut rows: Vec<Value> = found
        .iter()
        .map(|f| match &f.manifest {
            Err(_) => json!({ "folder": f.folder, "problem": "not_understood" }),
            // a folder plugin under a built-in plugin's name is not that plugin and not run
            Ok(m) if builtin.iter().any(|b| b.name == m.name) => {
                json!({ "folder": f.folder, "problem": "name_of_builtin" })
            }
            Ok(m) => {
                let folder = dir.join(&f.folder);
                // can its first command be run now, and if not, the word why
                let runs = match m.commands.first() {
                    None => "no_command",
                    Some(c) => {
                        match aib_plugin::runnable(m, &folder, &switches, &c.name, windows) {
                            Ok(_) => "ok",
                            Err(no) => no.word(),
                        }
                    }
                };
                let row = json!({
                    "name": m.name, "version": m.version, "summary": m.summary,
                    "paid": m.paid, "default_on": m.default_on,
                    // null: the switches file cannot be read, so nothing is taken as on
                    "on": switches.as_ref().ok().map(|s| aib_plugin::switched_on(m, s)),
                    "runs": runs,
                });
                with_info(row, m, false)
            }
        })
        .collect();
    // Andy 09:3x: a folder plugin's own icon.svg only once the owner said yes (item_icons);
    // a row with a problem has no name and no card
    let store = crate::item_icons::store_of(home);
    for row in &mut rows {
        let Some(name) = row["name"].as_str().map(str::to_owned) else {
            continue;
        };
        let folder = dir.join(&name);
        let item = crate::item_icons::Item {
            kind: aib_plugin::card::Kind::Plugin,
            source: "local",
            id: name,
        };
        crate::item_icons::add_to_card(&mut row["card"], &store, &item, &folder);
    }
    rows.extend(builtin_rows);
    // IFACE-github-picks-data r1 §1: the owner's own rating and tags on every plugin's card
    let mine = crate::picks_page::mine_of(home);
    for row in &mut rows {
        if row["card"].is_object() {
            crate::picks_page::add_mine(&mut row["card"], &mine);
        }
    }
    // names in the user's switches that are no installed plugin (a typo turns nothing off);
    // a built-in plugin's name is one
    let stray: Vec<String> = switches
        .as_ref()
        .map(|s| aib_plugin::stray_switches(s, &found))
        .unwrap_or_default()
        .into_iter()
        .filter(|n| !builtin.iter().any(|b| &b.name == n))
        .collect();
    json!({
        "state": "ok",
        "plugins": rows,
        "switches_readable": switches.is_ok(),
        "stray": stray,
    })
}

/// What `plugin_set` asks: the plugin's name and the switch. Nothing else may be in the body.
pub fn asked(body: &Value) -> Option<(String, bool)> {
    let o = body.as_object()?;
    if o.keys()
        .any(|k| !matches!(k.as_str(), "type" | "name" | "on"))
    {
        return None;
    }
    let name = o.get("name")?.as_str()?;
    let on = o.get("on")?.as_bool()?;
    aib_plugin::name_ok(name).then(|| (name.to_string(), on))
}

/// Moves the switch of an installed plugin; the list after it, or the status and code.
pub fn set(home: &Path, body: &Value, windows: bool) -> Result<Value, (StatusCode, &'static str)> {
    let (name, on) = asked(body).ok_or((StatusCode::BAD_REQUEST, "bad_plugin_set"))?;
    let found = aib_plugin::find(&aib_plugin::plugins_dir(home))
        .map_err(|_| (StatusCode::CONFLICT, "plugins_unreadable"))?;
    // only a plugin that is installed and understood: a switch for a name that is nothing
    // would look as if it had turned something off
    let is_builtin = builtins().iter().any(|m| m.name == name);
    if !found
        .iter()
        .any(|f| f.manifest.as_ref().is_ok_and(|m| m.name == name))
        && !is_builtin
    {
        return Err((StatusCode::NOT_FOUND, "no_such_plugin"));
    }
    // entries left from before wait for their owner's look, and before the switch: none goes between
    if name == crate::seat_tick::PLUGIN && on && !builtin_on(home, &name) {
        crate::seat_tick::hold_for_a_look()
            .map_err(|_| (StatusCode::CONFLICT, "switch_not_written"))?;
    }
    aib_plugin::set_switch(&aib_plugin::switches_file(home), &name, on)
        .map_err(|_| (StatusCode::CONFLICT, "switch_not_written"))?;
    if name == crate::dev_flow::PLUGIN {
        // the tasks waiting for disk space first (甲段其餘 §C): off, their timer ends and they
        // stay waiting; on, each gets its wait for space back before the spans' own switch
        crate::dev_flow_resource::switched(on);
        // AI Dev Flow's time: switched off is an interruption, on again a wait (dev_flow_time)
        crate::dev_flow_time::switched(on);
        // 18992 31t r1 L3: switched on, what a start with it off did not make is made now
        if on {
            crate::dev_flow_steps::switched_on();
        } else if let Some(s) = crate::dev_flow_steps::steps() {
            // 2.4.5 B: on again, each seat is told anew what it is to do
            s.desk().plugin_off();
        }
    }
    if name == crate::seat_tick::PLUGIN {
        crate::seat_tick::switched(on);
    }
    if name == crate::duet_mailbox::PLUGIN {
        crate::seat_remind::switched(on);
    }
    Ok(list(home, windows))
}

pub(crate) fn home_now() -> Option<PathBuf> {
    aib_plugin::home(
        std::env::var("EZ2_AIB_HOME").ok().as_deref(),
        std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)
            .as_deref(),
    )
}

fn refuse(status: StatusCode, code: &str) -> Response {
    (
        status,
        Json(json!({ "code": code, "message": code, "request_id": crate::guard::request_id() })),
    )
        .into_response()
}

/// One look at the plugin area at a time (each one reads and sums every plugin's executable):
/// a page that asks again and again waits its turn, it does not start as many reads.
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn turn() -> std::sync::MutexGuard<'static, ()> {
    // a poisoned lock only means an earlier look panicked; the area is read anew each time
    ONE.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub async fn list_act() -> Response {
    let got = tokio::task::spawn_blocking(|| {
        let _turn = turn();
        home_now().map(|h| list(&h, cfg!(windows)))
    })
    .await;
    match got {
        Ok(Some(v)) => Json(v).into_response(),
        _ => refuse(StatusCode::INTERNAL_SERVER_ERROR, "no_home"),
    }
}

pub async fn set_act(body: Value) -> Response {
    let got = tokio::task::spawn_blocking(move || {
        let _turn = turn();
        home_now().map(|h| set(&h, &body, cfg!(windows)))
    })
    .await;
    match got {
        Ok(Some(Ok(v))) => {
            crate::time_saved::clear_cache();
            Json(v).into_response()
        }
        Ok(Some(Err((status, code)))) => refuse(status, code),
        _ => refuse(StatusCode::INTERNAL_SERVER_ERROR, "no_home"),
    }
}

/// Format marketplace entries for the current OS/arch target from catalog JSON.
pub fn marketplace_list_from(
    catalog_text: &str,
    os: &str,
    arch: &str,
) -> Result<Value, (StatusCode, &'static str)> {
    let entries = aib_plugin::marketplace::parse_catalog(catalog_text)
        .map_err(|_| (StatusCode::BAD_GATEWAY, "marketplace_bad_catalog"))?;
    let target = aib_plugin::marketplace::target_triple(os, arch);
    let rows: Vec<Value> = entries
        .into_iter()
        .map(|e| {
            let has_target = target.is_some_and(|t| e.targets.contains_key(t));
            json!({
                "name": e.name,
                "version": e.version,
                "summary": e.summary,
                "paid": e.paid,
                "default_on": e.default_on,
                "supported": has_target,
            })
        })
        .collect();
    Ok(json!({ "state": "ok", "target": target, "plugins": rows }))
}

/// What `marketplace_install` asks: only `type` and `name`.
pub fn asked_install(body: &Value) -> Option<String> {
    let o = body.as_object()?;
    if o.keys().any(|k| !matches!(k.as_str(), "type" | "name")) {
        return None;
    }
    let name = o.get("name")?.as_str()?;
    aib_plugin::name_ok(name).then(|| name.to_string())
}

pub fn marketplace_install_with<F>(
    home: &Path,
    body: &Value,
    os: &str,
    arch: &str,
    windows: bool,
    fetch: F,
) -> Result<Value, (StatusCode, &'static str)>
where
    F: FnMut(&str) -> Result<Vec<u8>, String>,
{
    let (entry, target, manifest_bytes, bin_bytes) =
        marketplace_download_with(body, os, arch, fetch)?;
    let _turn = turn();
    aib_plugin::marketplace::install_from_bytes(
        home,
        &entry,
        target,
        windows,
        &manifest_bytes,
        &bin_bytes,
    )
    .map_err(|_| (StatusCode::CONFLICT, "install_failed"))?;
    Ok(list(home, windows))
}

type DownloadedPlugin = (
    aib_plugin::marketplace::CatalogEntry,
    &'static str,
    Vec<u8>,
    Vec<u8>,
);

fn marketplace_download_with<F>(
    body: &Value,
    os: &str,
    arch: &str,
    mut fetch: F,
) -> Result<DownloadedPlugin, (StatusCode, &'static str)>
where
    F: FnMut(&str) -> Result<Vec<u8>, String>,
{
    let name = asked_install(body).ok_or((StatusCode::BAD_REQUEST, "bad_marketplace_install"))?;
    let target = aib_plugin::marketplace::target_triple(os, arch)
        .ok_or((StatusCode::BAD_REQUEST, "unsupported_target"))?;
    let cat_bytes = fetch(aib_plugin::marketplace::MARKETPLACE_URL)
        .map_err(|_| (StatusCode::BAD_GATEWAY, "marketplace_unreachable"))?;
    let cat_text = std::str::from_utf8(&cat_bytes)
        .map_err(|_| (StatusCode::BAD_GATEWAY, "marketplace_bad_catalog"))?;
    let entries = aib_plugin::marketplace::parse_catalog(cat_text)
        .map_err(|_| (StatusCode::BAD_GATEWAY, "marketplace_bad_catalog"))?;
    let entry = entries
        .into_iter()
        .find(|e| e.name == name)
        .ok_or((StatusCode::NOT_FOUND, "no_such_plugin"))?;
    let asset = entry
        .targets
        .get(target)
        .ok_or((StatusCode::BAD_REQUEST, "unsupported_target"))?;
    let manifest_bytes =
        fetch(&entry.manifest.url).map_err(|_| (StatusCode::BAD_GATEWAY, "download_failed"))?;
    let bin_bytes = fetch(&asset.url).map_err(|_| (StatusCode::BAD_GATEWAY, "download_failed"))?;
    Ok((entry, target, manifest_bytes, bin_bytes))
}

pub async fn marketplace_list_act() -> Response {
    let got = tokio::task::spawn_blocking(|| {
        let bytes = aib_plugin::marketplace::fetch_https(aib_plugin::marketplace::MARKETPLACE_URL)
            .map_err(|_| (StatusCode::BAD_GATEWAY, "marketplace_unreachable"))?;
        let text = std::str::from_utf8(&bytes)
            .map_err(|_| (StatusCode::BAD_GATEWAY, "marketplace_bad_catalog"))?;
        marketplace_list_from(text, std::env::consts::OS, std::env::consts::ARCH)
    })
    .await;
    match got {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err((status, code))) => refuse(status, code),
        _ => refuse(StatusCode::INTERNAL_SERVER_ERROR, "marketplace_failed"),
    }
}

pub async fn marketplace_install_act(body: Value) -> Response {
    let got = tokio::task::spawn_blocking(move || {
        // download outside turn() so network timeouts never block plugin_list / plugin_set
        let (entry, target, manifest_bytes, bin_bytes) = match marketplace_download_with(
            &body,
            std::env::consts::OS,
            std::env::consts::ARCH,
            aib_plugin::marketplace::fetch_https,
        ) {
            Ok(v) => v,
            Err(e) => return Some(Err(e)),
        };
        let _turn = turn();
        home_now().map(|h| {
            let windows = cfg!(windows);
            aib_plugin::marketplace::install_from_bytes(
                &h,
                &entry,
                target,
                windows,
                &manifest_bytes,
                &bin_bytes,
            )
            .map_err(|_| (StatusCode::CONFLICT, "install_failed"))?;
            Ok(list(&h, windows))
        })
    })
    .await;
    match got {
        Ok(Some(Ok(v))) => {
            crate::time_saved::clear_cache();
            Json(v).into_response()
        }
        Ok(Some(Err((status, code)))) => refuse(status, code),
        _ => refuse(StatusCode::INTERNAL_SERVER_ERROR, "no_home"),
    }
}

fn tiers_file(home: &Path) -> PathBuf {
    home.join("skipstop-tiers.json")
}

fn tier_defaults(tier: &str) -> Value {
    match tier {
        "strict" => json!({
            "reuse": "main_exact", "spot": 5, "knives": "changed_all", "retry_miss": "on",
            "platforms": "all", "overflow": "add_cell", "cell_max_min": 90, "cells_max": 5
        }),
        "fast" => json!({
            "reuse": "scope", "spot": 20, "knives": "affected", "retry_miss": "off",
            "platforms": "primary", "overflow": "defer", "cell_max_min": 60, "cells_max": 4
        }),
        _ => json!({
            "reuse": "scope", "spot": 10, "knives": "affected", "retry_miss": "off",
            "platforms": "primary", "overflow": "add_cell", "cell_max_min": 90, "cells_max": 5
        }),
    }
}

fn valid_tier_reuse(s: &str) -> bool {
    matches!(s, "main_exact" | "exact" | "scope")
}

fn valid_tier_knives(s: &str) -> bool {
    matches!(s, "changed_all" | "affected" | "touched_only")
}

fn valid_tier_retry_miss(s: &str) -> bool {
    matches!(s, "on" | "off")
}

fn valid_tier_platforms(s: &str) -> bool {
    matches!(s, "all" | "primary")
}

fn valid_tier_overflow(s: &str) -> bool {
    matches!(s, "add_cell" | "defer")
}

fn is_looser_than_base(requested: &str, policy: &Value, repo: &Value) -> bool {
    let Some(reuse) = policy
        .get("reuse")
        .and_then(Value::as_str)
        .filter(|s| valid_tier_reuse(s))
    else {
        return true;
    };
    let Some(spot) = policy
        .get("spot")
        .and_then(Value::as_u64)
        .filter(|n| (2..=100).contains(n))
    else {
        return true;
    };
    let Some(knives) = policy
        .get("knives")
        .and_then(Value::as_str)
        .filter(|s| valid_tier_knives(s))
    else {
        return true;
    };
    let Some(retry_miss) = policy
        .get("retry_miss")
        .and_then(Value::as_str)
        .filter(|s| valid_tier_retry_miss(s))
    else {
        return true;
    };
    let Some(platforms) = policy
        .get("platforms")
        .and_then(Value::as_str)
        .filter(|s| valid_tier_platforms(s))
    else {
        return true;
    };
    let Some(overflow) = policy
        .get("overflow")
        .and_then(Value::as_str)
        .filter(|s| valid_tier_overflow(s))
    else {
        return true;
    };
    let Some(cell) = policy
        .get("cell_max_min")
        .and_then(Value::as_u64)
        .filter(|n| (10..=140).contains(n))
    else {
        return true;
    };
    let Some(cells_max) = policy
        .get("cells_max")
        .and_then(Value::as_u64)
        .filter(|n| (1..=8).contains(n))
    else {
        return true;
    };

    let Some(linux_knives) = repo.get("linux_knives").and_then(Value::as_bool) else {
        return true;
    };
    let Some(knife_length_check) = repo.get("knife_length_check").and_then(Value::as_str) else {
        return true;
    };
    let Some(sk) = repo
        .get("script_max_knives")
        .and_then(Value::as_u64)
        .filter(|n| (20..=300).contains(n))
    else {
        return true;
    };
    let Some(sm) = repo
        .get("script_max_min")
        .and_then(Value::as_u64)
        .filter(|n| (5..=30).contains(n))
    else {
        return true;
    };
    let repo_looser = linux_knives || knife_length_check != "reject" || sk > 140 || sm > 15;
    if repo_looser {
        return true;
    }

    if requested == "strict" {
        return reuse != "main_exact"
            || spot > 5
            || knives != "changed_all"
            || retry_miss != "on"
            || platforms != "all"
            || overflow == "defer"
            || (overflow == "defer" && cell < 90)
            || cells_max > 5;
    }

    spot > 10
        || knives == "touched_only"
        || overflow == "defer"
        || (overflow == "defer" && cell < 90)
        || cells_max > 5
}

fn expand_tier_state(raw: &Value) -> Value {
    let requested = raw
        .get("tier")
        .and_then(Value::as_str)
        .filter(|s| matches!(*s, "strict" | "normal" | "fast"))
        .unwrap_or("normal");
    let mut policy = tier_defaults(requested);
    if let Some(ov) = raw.get("overrides").and_then(Value::as_object) {
        if let Some(p) = policy.as_object_mut() {
            for (k, v) in ov {
                if p.contains_key(k) {
                    p.insert(k.clone(), v.clone());
                }
            }
        }
    }
    let mut repo = json!({
        "linux_knives": false,
        "knife_length_check": "reject",
        "script_max_knives": 140,
        "script_max_min": 15,
        "merge_batch_tz": "Asia/Taipei",
        "merge_batch_hours": [10, 16, 22]
    });
    if let Some(rs) = raw.get("repo_settings").and_then(Value::as_object) {
        if let Some(r) = repo.as_object_mut() {
            for (k, v) in rs {
                if r.contains_key(k) {
                    r.insert(k.clone(), v.clone());
                }
            }
        }
    }
    // Phase 1: unsigned relaxations fall back to strict (main_exact)
    let fell_back = requested == "fast" || is_looser_than_base(requested, &policy, &repo);
    let effective_tier = if fell_back { "strict" } else { requested };
    if fell_back {
        policy = tier_defaults("strict");
        repo["linux_knives"] = json!(false);
        repo["knife_length_check"] = json!("reject");
        repo["script_max_knives"] = json!(140);
        repo["script_max_min"] = json!(15);
    }
    let presets = raw
        .get("presets")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    json!({
        "state": "ok",
        "requested_tier": requested,
        "effective_tier": effective_tier,
        "fell_back_to_strict": fell_back,
        "policy": policy,
        "repo_settings": repo,
        "presets": presets
    })
}

pub fn tier_get(home: &Path) -> Value {
    let raw = std::fs::read_to_string(tiers_file(home))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .unwrap_or_else(|| json!({ "tier": "normal" }));
    expand_tier_state(&raw)
}

pub fn tier_set(home: &Path, body: &Value) -> Result<Value, (StatusCode, &'static str)> {
    let o = body
        .as_object()
        .ok_or((StatusCode::BAD_REQUEST, "bad_tier_request"))?;
    if o.keys().any(|k| {
        !matches!(
            k.as_str(),
            "type" | "tier" | "overrides" | "repo_settings" | "save_preset"
        )
    }) {
        return Err((StatusCode::BAD_REQUEST, "bad_tier_request"));
    }
    let tier = o
        .get("tier")
        .and_then(Value::as_str)
        .filter(|s| matches!(*s, "strict" | "normal" | "fast"))
        .ok_or((StatusCode::BAD_REQUEST, "bad_tier_name"))?;
    if let Some(ov) = o.get("overrides") {
        let ov_obj = ov
            .as_object()
            .ok_or((StatusCode::BAD_REQUEST, "bad_tier_overrides"))?;
        for (k, v) in ov_obj {
            match k.as_str() {
                "cell_max_min" => {
                    let c = v
                        .as_u64()
                        .ok_or((StatusCode::BAD_REQUEST, "bad_tier_overrides"))?;
                    if !(10..=140).contains(&c) {
                        return Err((StatusCode::BAD_REQUEST, "out_of_range"));
                    }
                }
                "spot" => {
                    let s = v
                        .as_u64()
                        .ok_or((StatusCode::BAD_REQUEST, "bad_tier_overrides"))?;
                    if !(2..=100).contains(&s) {
                        return Err((StatusCode::BAD_REQUEST, "out_of_range"));
                    }
                }
                "cells_max" => {
                    let c = v
                        .as_u64()
                        .ok_or((StatusCode::BAD_REQUEST, "bad_tier_overrides"))?;
                    if !(1..=8).contains(&c) {
                        return Err((StatusCode::BAD_REQUEST, "out_of_range"));
                    }
                }
                "reuse" => {
                    if !v.as_str().is_some_and(valid_tier_reuse) {
                        return Err((StatusCode::BAD_REQUEST, "bad_tier_overrides"));
                    }
                }
                "knives" => {
                    if !v.as_str().is_some_and(valid_tier_knives) {
                        return Err((StatusCode::BAD_REQUEST, "bad_tier_overrides"));
                    }
                }
                "retry_miss" => {
                    if !v.as_str().is_some_and(valid_tier_retry_miss) {
                        return Err((StatusCode::BAD_REQUEST, "bad_tier_overrides"));
                    }
                }
                "platforms" => {
                    if !v.as_str().is_some_and(valid_tier_platforms) {
                        return Err((StatusCode::BAD_REQUEST, "bad_tier_overrides"));
                    }
                }
                "overflow" => {
                    if !v.as_str().is_some_and(valid_tier_overflow) {
                        return Err((StatusCode::BAD_REQUEST, "bad_tier_overrides"));
                    }
                }
                _ => return Err((StatusCode::BAD_REQUEST, "bad_tier_overrides")),
            }
        }
    }
    if let Some(rs) = o.get("repo_settings") {
        let rs_obj = rs
            .as_object()
            .ok_or((StatusCode::BAD_REQUEST, "bad_tier_repo_settings"))?;
        for (k, v) in rs_obj {
            match k.as_str() {
                "linux_knives" => {
                    if !v.is_boolean() {
                        return Err((StatusCode::BAD_REQUEST, "bad_tier_repo_settings"));
                    }
                }
                "knife_length_check" => {
                    if !v.as_str().is_some_and(|s| matches!(s, "reject" | "warn")) {
                        return Err((StatusCode::BAD_REQUEST, "bad_tier_repo_settings"));
                    }
                }
                "script_max_knives" => {
                    let k_val = v
                        .as_u64()
                        .ok_or((StatusCode::BAD_REQUEST, "bad_tier_repo_settings"))?;
                    if !(20..=300).contains(&k_val) {
                        return Err((StatusCode::BAD_REQUEST, "out_of_range"));
                    }
                }
                "script_max_min" => {
                    let m = v
                        .as_u64()
                        .ok_or((StatusCode::BAD_REQUEST, "bad_tier_repo_settings"))?;
                    if !(5..=30).contains(&m) {
                        return Err((StatusCode::BAD_REQUEST, "out_of_range"));
                    }
                }
                "merge_batch_tz" => {
                    if !v.as_str().is_some_and(|s| {
                        let t = s.trim();
                        !t.is_empty() && t.len() <= 64 && !t.chars().any(char::is_control)
                    }) {
                        return Err((StatusCode::BAD_REQUEST, "bad_tier_repo_settings"));
                    }
                }
                "merge_batch_hours" => {
                    let Some(arr) = v.as_array() else {
                        return Err((StatusCode::BAD_REQUEST, "bad_tier_repo_settings"));
                    };
                    if arr.is_empty()
                        || arr.len() > 24
                        || arr.iter().any(|h| !h.as_u64().is_some_and(|n| n <= 23))
                    {
                        return Err((StatusCode::BAD_REQUEST, "bad_tier_repo_settings"));
                    }
                }
                _ => return Err((StatusCode::BAD_REQUEST, "bad_tier_repo_settings")),
            }
        }
    }
    let _turn = turn();
    let path = tiers_file(home);
    let mut cur = match std::fs::read_to_string(&path) {
        Ok(t) => match serde_json::from_str::<Value>(&t) {
            Ok(v) if v.is_object() => v,
            _ => {
                let _ = std::fs::rename(&path, path.with_extension("json.bad"));
                json!({ "tier": "normal", "presets": [] })
            }
        },
        Err(_) => json!({ "tier": "normal", "presets": [] }),
    };
    cur["tier"] = json!(tier);
    if let Some(ov) = o.get("overrides") {
        cur["overrides"] = ov.clone();
    } else if let Some(obj) = cur.as_object_mut() {
        obj.remove("overrides");
    }
    if let Some(rs) = o.get("repo_settings") {
        cur["repo_settings"] = rs.clone();
    }
    let mut dropped = 0usize;
    if let Some(name) = o
        .get("save_preset")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 40)
    {
        let mut presets = cur
            .get("presets")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        presets.retain(|p| p.get("name").and_then(Value::as_str) != Some(name));
        presets.push(json!({
            "name": name,
            "tier": tier,
            "overrides": cur.get("overrides").cloned().unwrap_or_else(|| json!({}))
        }));
        if presets.len() > 20 {
            dropped = presets.len() - 20;
            presets.drain(0..dropped);
        }
        cur["presets"] = json!(presets);
    }
    let tmp = path.with_extension("json.tmp");
    let bytes = serde_json::to_vec_pretty(&cur)
        .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "tier_save_failed"))?;
    std::fs::write(&tmp, bytes)
        .and_then(|()| std::fs::rename(&tmp, &path))
        .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "tier_save_failed"))?;
    let mut out = expand_tier_state(&cur);
    if dropped > 0 {
        out["dropped"] = json!(dropped);
    }
    Ok(out)
}

pub async fn tier_get_act() -> Response {
    match tokio::task::spawn_blocking(|| home_now().map(|h| tier_get(&h))).await {
        Ok(Some(v)) => Json(v).into_response(),
        _ => refuse(StatusCode::INTERNAL_SERVER_ERROR, "no_home"),
    }
}

pub async fn tier_set_act(body: Value) -> Response {
    match tokio::task::spawn_blocking(move || home_now().map(|h| tier_set(&h, &body))).await {
        Ok(Some(Ok(v))) => Json(v).into_response(),
        Ok(Some(Err((status, code)))) => refuse(status, code),
        _ => refuse(StatusCode::INTERNAL_SERVER_ERROR, "no_home"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Home(PathBuf);
    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn home(tag: &str) -> Home {
        let h = std::env::temp_dir().join(format!("aibd-plugins-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&h);
        std::fs::create_dir_all(h.join("plugins")).expect("home");
        Home(h)
    }

    /// Installs a plugin whose executable is `bytes`; `default` is its file's own switch.
    fn install(h: &Home, name: &str, default: &str, bytes: &[u8]) {
        let folder = h.0.join("plugins").join(name);
        std::fs::create_dir_all(folder.join("bin")).expect("folders");
        let exe = aib_plugin::exe_path(&folder, &format!("bin/{name}"), cfg!(windows));
        std::fs::write(&exe, bytes).expect("exe");
        let file = json!({
            "schema": aib_plugin::SCHEMA, "name": name, "version": "1.2.3",
            "summary": "what it does", "paid": false, "default": default,
            "commands": [{"name": name, "bin": format!("bin/{name}")}],
            "sha256": {format!("bin/{name}"): aib_plugin::sha256_hex(bytes)},
        });
        std::fs::write(folder.join("aib-plugin.json"), file.to_string()).expect("file");
    }

    /// Writes the user's switches file as it stands (its folder may not be there yet).
    fn write_switches(h: &Home, text: &str) {
        let f = aib_plugin::switches_file(&h.0);
        std::fs::create_dir_all(f.parent().expect("a folder")).expect("folder");
        std::fs::write(f, text).expect("switches");
    }

    /// The row named `name`, else the folder of that name (a folder under a built-in plugin's
    /// name has no `name`, and is listed before the built-in rows).
    fn row<'a>(v: &'a Value, name: &str) -> &'a Value {
        let rows = v["plugins"].as_array().expect("plugins");
        rows.iter()
            .find(|p| p["name"] == name)
            .or_else(|| rows.iter().find(|p| p["folder"] == name))
            .unwrap_or_else(|| panic!("no row {name} in {v}"))
    }

    #[test]
    fn the_list_names_every_folder_with_its_switch_and_whether_it_runs() {
        let h = home("list");
        // none installed: an empty list, not an error
        let v = list(&h.0, cfg!(windows));
        assert_eq!(
            (v["state"].as_str(), v["plugins"].as_array().map(Vec::len)),
            (Some("ok"), Some(BUILTIN.len()))
        );

        install(&h, "alpha", "on", b"a");
        install(&h, "beta", "off", b"b");
        std::fs::create_dir_all(h.0.join("plugins").join("broken")).expect("folder");
        std::fs::write(
            h.0.join("plugins").join("broken").join("aib-plugin.json"),
            "{",
        )
        .expect("file");
        let v = list(&h.0, cfg!(windows));
        let a = row(&v, "alpha");
        assert_eq!(
            (a["on"].as_bool(), a["runs"].as_str(), a["version"].as_str()),
            (Some(true), Some("ok"), Some("1.2.3"))
        );
        // off by its own file: listed, off, and not run
        let b = row(&v, "beta");
        assert_eq!(
            (
                b["on"].as_bool(),
                b["runs"].as_str(),
                b["default_on"].as_bool()
            ),
            (Some(false), Some("off"), Some(false))
        );
        // a folder whose file is not understood is in the list, with the problem
        assert_eq!(row(&v, "broken")["problem"], "not_understood");
        assert_eq!(
            v["plugins"].as_array().map(Vec::len),
            Some(3 + BUILTIN.len())
        );

        // the executable is changed after it was installed: on, and said not to run
        let exe = aib_plugin::exe_path(
            &h.0.join("plugins").join("alpha"),
            "bin/alpha",
            cfg!(windows),
        );
        std::fs::write(exe, b"changed").expect("exe");
        let a = list(&h.0, cfg!(windows));
        assert_eq!(
            (
                row(&a, "alpha")["on"].as_bool(),
                row(&a, "alpha")["runs"].as_str()
            ),
            (Some(true), Some("sum_differs"))
        );

        // a switches file that cannot be read: nothing is taken as on, and it is said
        write_switches(&h, "{");
        let v = list(&h.0, cfg!(windows));
        assert_eq!(v["switches_readable"], false);
        assert_eq!(
            (
                row(&v, "beta")["on"].clone(),
                row(&v, "beta")["runs"].as_str()
            ),
            (Value::Null, Some("switches_unread"))
        );
    }

    #[test]
    fn every_builtin_plugin_reads() {
        for (name, text) in BUILTIN {
            let m = aib_plugin::parse_builtin(text, name).expect("reason: builtin_not_read");
            assert_eq!(m.info.developer.as_deref(), Some("Ez2"));
            assert!(m.commands.is_empty(), "reason: builtin_runs_a_program");
        }
        // DECISION-itemcard §十一: each built-in names its own icon
        let icon = |n: &str| {
            let (_, t) = BUILTIN.iter().find(|(b, _)| *b == n).unwrap();
            aib_plugin::parse_builtin(t, n).unwrap().info.icon
        };
        assert_eq!(icon(crate::disk_clean::PLUGIN).as_deref(), Some("broom"));
        assert_eq!(icon(PERF_THERMAL).as_deref(), Some("thermo"));
        assert_eq!(icon(crate::account_relay::PLUGIN).as_deref(), Some("key"));
        assert_eq!(icon(crate::dev_flow::PLUGIN).as_deref(), Some("code"));
        // FLOW 1.1: off until the user turns it on
        let n = crate::dev_flow::PLUGIN;
        let (_, t) = BUILTIN.iter().find(|(b, _)| *b == n).unwrap();
        assert!(!aib_plugin::parse_builtin(t, n).unwrap().default_on);
        assert_eq!(builtins().len(), BUILTIN.len());
        // AIB 主機 (spec v1 r2 §1.1, 9ad07 12-15): "auto", off until aibd decides it once
        let n = crate::host_plugin::PLUGIN;
        let (_, t) = BUILTIN.iter().find(|(b, _)| *b == n).unwrap();
        let m = aib_plugin::parse_builtin(t, n).unwrap();
        assert!(m.default_auto && !m.default_on, "reason: host_not_auto");
        // a plugin folder may not say "auto"
        let folder = |d: &str| {
            format!(
                r#"{{"schema":"aib-plugin/v1","name":"x","version":"1.0.0","summary":"s","paid":false,"default":"{d}","commands":[{{"name":"run","bin":"bin/run"}}]}}"#
            )
        };
        assert!(aib_plugin::parse(&folder("off"), "x").is_ok());
        assert!(
            aib_plugin::parse(&folder("auto"), "x").is_err(),
            "reason: folder_auto_read"
        );
        // a plugin folder may not leave out its commands; only aibd's own table may
        let t = BUILTIN[0].1;
        assert!(aib_plugin::parse(t, BUILTIN[0].0).is_err());
    }

    /// R22 (PLAN-builtin-plugin-i18n-39ac5-1211, 18992 said yes to the form): each built-in has
    /// its title and summary in the page's four languages, and the Chinese summary is `summary`
    /// itself, word for word. The card keeps its own words (they are not in `aib/i18n`), so this
    /// is the only test that sees them. The title is checked first, so a title line taken out is
    /// told as that and not as a missing language.
    #[test]
    fn every_builtin_plugin_speaks_four_languages() {
        const LANGS: [&str; 4] = ["zh-TW", "en", "ja", "ko"];
        let mut want = LANGS.to_vec();
        want.sort_unstable();
        let said = |b: &std::collections::BTreeMap<String, String>| -> Vec<String> {
            b.iter()
                .filter(|(_, v)| !v.trim().is_empty())
                .map(|(k, _)| k.clone())
                .collect()
        };
        assert_eq!(BUILTIN.len(), 8);
        for (name, text) in BUILTIN {
            let m = aib_plugin::parse_builtin(text, name).expect("reason: builtin_not_read");
            let card = aib_plugin::card::of_plugin(&m);
            for l in LANGS {
                let s = card.shown(l);
                assert!(
                    s.lang.as_deref() == Some(l) && s.title != m.name,
                    "reason: builtin_title_is_code {name} {l}: {:?} {:?}",
                    s.lang,
                    s.title
                );
            }
            assert_eq!(
                said(&m.info.titles),
                want,
                "reason: builtin_lang_missing {name} titles"
            );
            assert_eq!(
                said(&m.info.summaries),
                want,
                "reason: builtin_lang_missing {name} summaries"
            );
            assert_eq!(
                m.info.summaries.get("zh-TW"),
                Some(&m.summary),
                "reason: builtin_zh_not_summary {name}"
            );
        }
    }

    /// 3e53b PRE-READ A2: built-in is where the plugin comes from, never its `developer`.
    #[test]
    fn a_third_party_that_writes_ez2_is_not_builtin_and_says_what_it_says() {
        let h = home("info");
        install(&h, "alpha", "on", b"a");
        let folder = h.0.join("plugins").join("alpha");
        let mut file: Value = serde_json::from_str(
            &std::fs::read_to_string(folder.join("aib-plugin.json")).expect("read"),
        )
        .expect("json");
        file["developer"] = json!("Ez2");
        file["homepage"] = json!("https://example.com/alpha");
        file["platforms"] = json!(["macos"]);
        file["permissions"] = json!(["files.delete.listed", "everything.everywhere"]);
        file["updated"] = json!("2026-11-01");
        std::fs::write(folder.join("aib-plugin.json"), file.to_string()).expect("write");
        install(&h, "beta", "on", b"b");
        let v = list(&h.0, cfg!(windows));
        let a = row(&v, "alpha");
        assert_eq!(a["builtin"], false, "reason: developer_makes_builtin {a}");
        assert_eq!(a["source"], "folder");
        assert_eq!(a["developer"], "Ez2");
        assert_eq!(a["homepage"], "https://example.com/alpha");
        assert_eq!(a["platforms"], json!(["macos"]));
        assert_eq!(
            a["permissions"],
            json!([{"word": "files.delete.listed", "known": true},
                   {"word": "everything.everywhere", "known": false}])
        );
        assert_eq!(a["updated"], "2026-11-01");
        // an older file: nothing said, shown as "—"
        let b = row(&v, "beta");
        assert_eq!(
            (
                b["developer"].clone(),
                b["platforms"].clone(),
                b["builtin"].clone()
            ),
            (Value::Null, json!([]), json!(false))
        );
        // the built-in row: from aibd's table, off until the user turns it on
        let d = row(&v, crate::disk_clean::PLUGIN);
        assert_eq!(
            (d["builtin"].clone(), d["on"].clone(), d["runs"].clone()),
            (json!(true), json!(false), json!("builtin"))
        );
        assert!(!builtin_on(&h.0, crate::disk_clean::PLUGIN));
        assert_eq!(d["source"], "builtin");
        let p = row(&v, PERF_THERMAL);
        assert_eq!(
            (
                p["builtin"].clone(),
                p["on"].clone(),
                p["developer"].clone()
            ),
            (json!(true), json!(false), json!("Ez2"))
        );
        // a direction control in the developer: the file is not understood
        file["developer"] = json!("Ez2\u{202E}exe.txt");
        std::fs::write(folder.join("aib-plugin.json"), file.to_string()).expect("write");
        assert_eq!(
            row(&list(&h.0, cfg!(windows)), "alpha")["problem"],
            "not_understood"
        );
    }

    #[test]
    fn a_builtin_plugin_is_switched_like_any_and_its_name_is_not_a_folders() {
        let h = home("builtin");
        let w = cfg!(windows);
        let name = crate::disk_clean::PLUGIN;
        let v = set(&h.0, &json!({"type": SET, "name": name, "on": true}), w).expect("set");
        assert_eq!(row(&v, name)["on"], true);
        assert!(builtin_on(&h.0, name));
        // its name in the switches file is no stray
        assert!(v["stray"].as_array().is_some_and(Vec::is_empty), "{v}");
        // a folder that takes a built-in plugin's name is listed with the problem, never run
        install(&h, name, "on", b"x");
        let v = list(&h.0, w);
        let rows: Vec<&Value> = v["plugins"]
            .as_array()
            .expect("plugins")
            .iter()
            .filter(|p| p["folder"] == name)
            .collect();
        assert_eq!(rows.len(), 1, "{v}");
        assert_eq!(rows[0]["problem"], "name_of_builtin");
        let v = set(&h.0, &json!({"type": SET, "name": name, "on": false}), w).expect("set");
        assert_eq!(row(&v, name)["on"], false);
        assert!(!builtin_on(&h.0, name));
    }

    #[test]
    fn the_switch_is_moved_for_an_installed_plugin_only_and_the_user_s_word_wins() {
        let h = home("set");
        install(&h, "alpha", "on", b"a");
        install(&h, "beta", "off", b"b");
        let w = cfg!(windows);
        // off: the plugin on by default is off; on: the plugin off by default is on
        let v = set(&h.0, &json!({"type": SET, "name": "alpha", "on": false}), w).expect("set");
        assert_eq!(
            (
                row(&v, "alpha")["on"].as_bool(),
                row(&v, "alpha")["runs"].as_str()
            ),
            (Some(false), Some("off"))
        );
        let v = set(&h.0, &json!({"type": SET, "name": "beta", "on": true}), w).expect("set");
        assert_eq!(
            (
                row(&v, "beta")["on"].as_bool(),
                row(&v, "beta")["runs"].as_str()
            ),
            (Some(true), Some("ok"))
        );
        assert_eq!(row(&v, "alpha")["on"], false, "the other switch stays");
        // and back
        let v = set(&h.0, &json!({"type": SET, "name": "alpha", "on": true}), w).expect("set");
        assert_eq!(row(&v, "alpha")["on"], true);

        // a name that is no installed plugin; a body that is not a name and a yes or no
        let code = |body: Value| {
            set(&h.0, &body, w)
                .map(|_| ())
                .map_err(|(s, c)| (s.as_u16(), c))
        };
        assert_eq!(
            code(json!({"type": SET, "name": "gamma", "on": false})),
            Err((404, "no_such_plugin"))
        );
        for bad in [
            json!({"type": SET, "name": "alpha"}),
            json!({"type": SET, "name": "alpha", "on": "off"}),
            json!({"type": SET, "name": "alpha", "on": 0}),
            json!({"type": SET, "on": false}),
            json!({"type": SET, "name": "../alpha", "on": false}),
            json!({"type": SET, "name": "alpha", "on": false, "file": "/etc/x"}),
            json!([]),
        ] {
            assert_eq!(code(bad.clone()), Err((400, "bad_plugin_set")), "{bad}");
        }
        // none of those wrote anything
        let v = list(&h.0, w);
        assert_eq!(
            (
                row(&v, "alpha")["on"].as_bool(),
                row(&v, "beta")["on"].as_bool()
            ),
            (Some(true), Some(true))
        );
        assert!(v["stray"].as_array().is_some_and(Vec::is_empty), "{v}");

        // a switches file that cannot be read is not written over
        write_switches(&h, "{");
        assert_eq!(
            code(json!({"type": SET, "name": "alpha", "on": false})),
            Err((409, "switch_not_written"))
        );
        assert_eq!(
            std::fs::read_to_string(aib_plugin::switches_file(&h.0)).expect("read"),
            "{"
        );
    }

    #[test]
    fn marketplace_list_and_install_verify_sha_and_reject_bad_requests() {
        let h = home("mkt");
        let man = json!({
            "schema": aib_plugin::SCHEMA,
            "name": "gamma",
            "version": "0.1.0",
            "summary": "g",
            "paid": false,
            "default": "on",
            "commands": [{"name": "gamma", "bin": "bin/gamma"}]
        })
        .to_string()
        .into_bytes();
        let bin = b"#!/bin/sh\necho ok\n";
        let m_sha = aib_plugin::sha256_hex(&man);
        let b_sha = aib_plugin::sha256_hex(bin);
        let cat = json!({
            "schema": aib_plugin::marketplace::MARKETPLACE_SCHEMA,
            "plugins": [{
                "name": "gamma",
                "version": "0.1.0",
                "summary": "g",
                "paid": false,
                "default": "on",
                "manifest": {
                    "url": "https://github.com/ez2app/gamma/releases/download/v0.1.0/aib-plugin.json",
                    "sha256": m_sha
                },
                "targets": {
                    "aarch64-apple-darwin": {
                        "url": "https://github.com/ez2app/gamma/releases/download/v0.1.0/gamma",
                        "sha256": b_sha
                    }
                }
            }]
        })
        .to_string();

        let listed = marketplace_list_from(&cat, "macos", "aarch64").expect("list");
        assert_eq!(listed["plugins"][0]["supported"], true);
        let win_list = marketplace_list_from(&cat, "windows", "x86_64").expect("win list");
        assert_eq!(win_list["plugins"][0]["supported"], false);

        // bad body / unknown plugin / sha mismatch
        let mut fetcher = |url: &str| -> Result<Vec<u8>, String> {
            if url == aib_plugin::marketplace::MARKETPLACE_URL {
                Ok(cat.as_bytes().to_vec())
            } else if url.ends_with("aib-plugin.json") {
                Ok(man.clone())
            } else {
                Ok(bin.to_vec())
            }
        };
        assert_eq!(
            marketplace_install_with(
                &h.0,
                &json!({"type": MARKETPLACE_INSTALL, "name": "../gamma"}),
                "macos",
                "aarch64",
                false,
                &mut fetcher,
            )
            .map_err(|(s, c)| (s.as_u16(), c)),
            Err((400, "bad_marketplace_install"))
        );
        assert_eq!(
            marketplace_install_with(
                &h.0,
                &json!({"type": MARKETPLACE_INSTALL, "name": "gamma", "extra": 1}),
                "macos",
                "aarch64",
                false,
                &mut fetcher,
            )
            .map_err(|(s, c)| (s.as_u16(), c)),
            Err((400, "bad_marketplace_install"))
        );
        assert_eq!(
            marketplace_install_with(
                &h.0,
                &json!({"type": MARKETPLACE_INSTALL, "name": "gamma"}),
                "windows",
                "x86_64",
                true,
                &mut fetcher,
            )
            .map_err(|(s, c)| (s.as_u16(), c)),
            Err((400, "unsupported_target"))
        );
        assert_eq!(
            marketplace_install_with(
                &h.0,
                &json!({"type": MARKETPLACE_INSTALL, "name": "gamma"}),
                "macos",
                "aarch64",
                false,
                |_| Err("offline".into()),
            )
            .map_err(|(s, c)| (s.as_u16(), c)),
            Err((502, "marketplace_unreachable"))
        );
        assert_eq!(
            marketplace_install_with(
                &h.0,
                &json!({"type": MARKETPLACE_INSTALL, "name": "gamma"}),
                "macos",
                "aarch64",
                false,
                |url| {
                    if url == aib_plugin::marketplace::MARKETPLACE_URL {
                        Ok(cat.as_bytes().to_vec())
                    } else if url.ends_with("aib-plugin.json") {
                        Ok(man.clone())
                    } else {
                        Ok(b"tampered".to_vec())
                    }
                },
            )
            .map_err(|(s, c)| (s.as_u16(), c)),
            Err((409, "install_failed"))
        );
        assert_eq!(
            marketplace_install_with(
                &h.0,
                &json!({"type": MARKETPLACE_INSTALL, "name": "missing"}),
                "macos",
                "aarch64",
                false,
                &mut fetcher,
            )
            .map_err(|(s, c)| (s.as_u16(), c)),
            Err((404, "no_such_plugin"))
        );

        let installed = marketplace_install_with(
            &h.0,
            &json!({"type": MARKETPLACE_INSTALL, "name": "gamma"}),
            "macos",
            "aarch64",
            false,
            &mut fetcher,
        )
        .expect("install");
        assert_eq!(installed["plugins"][0]["name"], "gamma");
        assert_eq!(installed["plugins"][0]["runs"], "ok");
    }

    #[test]
    fn tier_get_and_set_enforce_phase1_and_save_presets() {
        let h = home("tiers");
        let init = tier_get(&h.0);
        assert_eq!(init["effective_tier"], "normal");
        assert_eq!(init["fell_back_to_strict"], false);

        // Phase 1: fast falls back to strict
        let fast = tier_set(&h.0, &json!({"type": TIER_SET, "tier": "fast"})).expect("fast");
        assert_eq!(fast["requested_tier"], "fast");
        assert_eq!(fast["effective_tier"], "strict");
        assert_eq!(fast["fell_back_to_strict"], true);

        // Out-of-range value rejected
        assert_eq!(
            tier_set(
                &h.0,
                &json!({"type": TIER_SET, "tier": "normal", "overrides": {"cell_max_min": 5}})
            )
            .unwrap_err()
            .1,
            "out_of_range"
        );

        // Valid normal + custom preset saved
        let saved = tier_set(
            &h.0,
            &json!({
                "type": TIER_SET,
                "tier": "normal",
                "overrides": {"cell_max_min": 60},
                "save_preset": "我的一般"
            }),
        )
        .expect("saved");
        assert_eq!(saved["effective_tier"], "normal");
        assert_eq!(saved["fell_back_to_strict"], false);
        assert_eq!(saved["policy"]["cell_max_min"], 60);
        assert_eq!(saved["presets"][0]["name"], "我的一般");

        // M1: strict + normal values must fall back to strict
        let strict_plus_normal = tier_set(
            &h.0,
            &json!({
                "type": TIER_SET,
                "tier": "strict",
                "overrides": {"spot": 10, "knives": "affected", "platforms": "primary", "cell_max_min": 90}
            }),
        )
        .expect("strict plus normal");
        assert_eq!(strict_plus_normal["fell_back_to_strict"], true);
        assert_eq!(strict_plus_normal["effective_tier"], "strict");
        assert_eq!(strict_plus_normal["policy"]["spot"], 5);

        // M2: unknown string, string number, float, spot out-of-range all rejected
        assert_eq!(
            tier_set(
                &h.0,
                &json!({"type": TIER_SET, "tier": "normal", "overrides": {"knives": "none"}})
            )
            .unwrap_err()
            .1,
            "bad_tier_overrides"
        );
        assert_eq!(
            tier_set(
                &h.0,
                &json!({"type": TIER_SET, "tier": "normal", "overrides": {"spot": "50"}})
            )
            .unwrap_err()
            .1,
            "bad_tier_overrides"
        );
        assert_eq!(
            tier_set(
                &h.0,
                &json!({"type": TIER_SET, "tier": "normal", "overrides": {"cell_max_min": 5.5}})
            )
            .unwrap_err()
            .1,
            "bad_tier_overrides"
        );
        assert_eq!(
            tier_set(
                &h.0,
                &json!({"type": TIER_SET, "tier": "normal", "overrides": {"spot": 0}})
            )
            .unwrap_err()
            .1,
            "out_of_range"
        );
        // M2 on disk: corrupt/unknown override falls back to strict
        std::fs::write(
            tiers_file(&h.0),
            r#"{"tier":"normal","overrides":{"knives":"none"}}"#,
        )
        .unwrap();
        let disk_bad = tier_get(&h.0);
        assert_eq!(disk_bad["fell_back_to_strict"], true);
        assert_eq!(disk_bad["effective_tier"], "strict");

        // M2 repo_settings: unknown string, string bool, bad merge_batch_hours rejected; unknown on disk falls back
        assert_eq!(
            tier_set(&h.0, &json!({"type": TIER_SET, "tier": "normal", "repo_settings": {"knife_length_check": "off"}}))
                .unwrap_err()
                .1,
            "bad_tier_repo_settings"
        );
        assert_eq!(
            tier_set(&h.0, &json!({"type": TIER_SET, "tier": "normal", "repo_settings": {"linux_knives": "true"}}))
                .unwrap_err()
                .1,
            "bad_tier_repo_settings"
        );
        assert_eq!(
            tier_set(&h.0, &json!({"type": TIER_SET, "tier": "normal", "repo_settings": {"merge_batch_hours": ["10"]}}))
                .unwrap_err()
                .1,
            "bad_tier_repo_settings"
        );
        std::fs::write(
            tiers_file(&h.0),
            r#"{"tier":"normal","repo_settings":{"knife_length_check":"off"}}"#,
        )
        .unwrap();
        let disk_bad_repo = tier_get(&h.0);
        assert_eq!(disk_bad_repo["fell_back_to_strict"], true);
        assert_eq!(disk_bad_repo["effective_tier"], "strict");
        assert_eq!(
            disk_bad_repo["repo_settings"]["knife_length_check"],
            "reject"
        );

        // N1: corrupt JSON is backed up to .bad before overwrite
        std::fs::write(tiers_file(&h.0), "{not json").unwrap();
        let _ = tier_set(&h.0, &json!({"type": TIER_SET, "tier": "normal"})).expect("overwrite");
        assert!(tiers_file(&h.0).with_extension("json.bad").exists());
    }
}
