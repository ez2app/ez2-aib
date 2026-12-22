//! What a permission template may take away from 沙盒開發 (`work`) besides 第二大腦: 名單指令
//! (`cmd`) and, with it, 寫程式 (`code`). Everything here only takes away; nothing gives.
//!
//! - **Which brand, where** ([`MEASURED_OFF`]): only a brand and system the provider's own
//!   program was run on and said its tool list without what was taken away. Any other is 「這一版
//!   還沒有」: a template that turns the item off is kept, and opens no seat there.
//! - **`code` goes only with `cmd`**: the commands of a work seat write files (`git stash`,
//!   `git switch`, a test it wrote), so `code` off with `cmd` on would be off in name only. It is
//!   refused ([`NEEDS_CMD_OFF`]).
//! - **Taken away three times**: out of the program's tools and of what it may use unasked
//!   ([`Less::cut`], checked again after), at aibd's own acts ([`item_off`]: a receipt is a
//!   command run elsewhere, `pending_write` and `artifact_post` write files), and read back from
//!   the list the program says at each turn's start ([`Watch`]): more than was given, or not
//!   read, stops the seat.
//! - **Every start** (an open; and 重開, 清對話, 換模型, 換帳號 and aibd's own start, all through
//!   [`crate::seats::start_session`]) reads the seat's own row, never the template as it is now
//!   ([`before_start`]). A row not read, or an item this brand cannot be kept from here: not started.
//! - **Said as it is** ([`partly`]): with `cmd` off nothing commits; with `code` off 自己資料夾 is
//!   read only.
//!
//! The row is a record, not a guard (R24): another program of this user can write it. The guards
//! are the owner's fingerprint and the sandbox, and neither is changed here.

use crate::api::AppState;
use crate::perm_tpl::{gives_now, Items, DROPPABLE_NOW};
use serde_json::{json, Map, Value};

pub const CMD: &str = "cmd";
pub const CODE: &str = "code";
/// The one base these are taken from.
pub const BASE: &str = "work";

/// One brand and system whose program was seen without the tools taken away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Measured {
    pub provider: &'static str,
    /// As [`std::env::consts::OS`] says it.
    pub os: &'static str,
    /// Which items: one of them is closed again by taking it out here.
    pub items: &'static [&'static str],
    /// What was run (`tests/perm_less_measure.rs`; no login, no model call).
    pub seen: &'static str,
}

/// A row is added only after `tests/perm_less_measure.rs` passed on that system.
pub const MEASURED_OFF: &[Measured] = &[Measured {
    provider: "claude",
    os: "linux",
    items: &[CMD, CODE],
    seen: "Claude Code 2.1.355, sandbox on, 2026-12-22",
}];

pub fn measured(provider: &str, os: &str, key: &str) -> bool {
    MEASURED_OFF
        .iter()
        .any(|m| m.provider == provider && m.os == os && m.items.contains(&key))
}

/// Why an item cannot be turned off, as the page reads it.
pub const NOT_MEASURED: &str = "not_measured";
pub const NEEDS_CMD_OFF: &str = "needs_cmd_off";
pub const ALWAYS_GIVEN: &str = "always_given";
/// Why a seat is not started: its row was not read; it has something off that this brand cannot
/// be kept from here.
pub const UNREAD: &str = "perm_unread";
pub const NOT_HELD: &str = "perm_not_held";
/// Its row is there and is not one aibd wrote (trying again does not help); its row had more
/// turned off while it was being started.
pub const ROW_BAD: &str = "perm_row_bad";
pub const MOVED: &str = "perm_moved";
/// A lower asked for during a turn: what the person is told about the turn it waits for.
pub const AFTER_TURN: &str = "perm_after_turn";
/// The program said it has a tool the seat was not given (or did not say): the seat is stopped.
pub const TOOLS_OVER: &str = "perm_tools_over";

/// The words of each code and of [`partly`], in the page's four languages (R22):
/// `(code, zh-TW, en, ja, ko)`.
pub const WORDS: [(&str, [&str; 4]); 11] = [
    (
        NOT_MEASURED,
        [
            "這一家在這台電腦上還關不掉這一項,這一版還沒有",
            "This AI cannot have this item turned off on this computer yet. Not in this version yet",
            "このパソコンでは、この AI のこの項目をまだオフにできません。このバージョンにはまだありません",
            "이 컴퓨터에서는 이 AI의 이 항목을 아직 끌 수 없습니다. 이 버전에는 아직 없습니다",
        ],
    ),
    (
        NEEDS_CMD_OFF,
        [
            "要關「寫程式」,要連「跑常用指令」一起關:指令也能改檔",
            "To turn off \"Write code\", also turn off \"Run common commands\": commands can change files too",
            "「コードを書く」をオフにするには「よく使うコマンドを実行」もオフにしてください。コマンドでもファイルを変更できるためです",
            "\"코드 작성\"을 끄려면 \"자주 쓰는 명령 실행\"도 함께 꺼야 합니다. 명령으로도 파일을 바꿀 수 있기 때문입니다",
        ],
    ),
    (
        ALWAYS_GIVEN,
        [
            "這一種權限一定會給這一項,關不掉",
            "This permission always includes this item. It cannot be turned off",
            "この権限には必ずこの項目が含まれます。オフにできません",
            "이 권한에는 이 항목이 항상 포함됩니다. 끌 수 없습니다",
        ],
    ),
    (
        UNREAD,
        [
            "讀不到這一位的權限紀錄,所以沒有開;等一下再試一次",
            "This AI's permission record could not be read, so it was not started. Try again in a moment",
            "この AI の権限の記録を読めなかったため、起動していません。少し待ってからもう一度試してください",
            "이 AI의 권한 기록을 읽지 못해 시작하지 않았습니다. 잠시 뒤 다시 시도하세요",
        ],
    ),
    (
        NOT_HELD,
        [
            "這一位關掉了幾項權限,但這台電腦現在關不掉,所以沒有開;請改它的權限再開",
            "Some permissions are turned off for this AI, but this computer cannot keep them off now, so it was not started. Change its permissions, then start it",
            "この AI でオフにした権限を、このパソコンでは今オフのままにできないため、起動していません。権限を変更してから起動してください",
            "이 AI에서 끈 권한을 이 컴퓨터에서 지금 끈 상태로 유지할 수 없어 시작하지 않았습니다. 권한을 바꾼 뒤 시작하세요",
        ],
    ),
    (
        ROW_BAD,
        [
            "這一位的權限紀錄壞了,所以不開;請封存它,再開一位新的",
            "This AI's permission record is damaged, so it was not started. Archive it, then open a new one",
            "この AI の権限の記録が壊れているため、起動しません。アーカイブしてから新しく開いてください",
            "이 AI의 권한 기록이 손상되어 시작하지 않습니다. 보관한 뒤 새로 여세요",
        ],
    ),
    (
        MOVED,
        [
            "開到一半時它的權限剛好被改小,所以沒有開;再開一次就好",
            "Its permissions were lowered while it was starting, so it was not started. Start it again",
            "起動の途中で権限が下げられたため、起動していません。もう一度起動してください",
            "시작하는 도중 권한이 낮아져 시작하지 않았습니다. 다시 시작하세요",
        ],
    ),
    (
        AFTER_TURN,
        [
            "它做完這一輪就會重開,換成比較小的權限;重開前你又打給它的字,可能要再送一次",
            "It restarts with fewer permissions when this turn ends. Anything you send it before then may need to be sent again",
            "この回が終わると、権限を減らして再起動します。それまでに送った内容は、もう一度送る必要があるかもしれません",
            "이번 차례가 끝나면 권한을 줄여 다시 시작합니다. 그 전에 보낸 내용은 다시 보내야 할 수 있습니다",
        ],
    ),
    (
        TOOLS_OVER,
        [
            "這個 AI 程式多了你已經關掉的工具,AIB 已經把它停下來",
            "This AI's program had a tool you turned off, so AIB stopped it",
            "この AI のプログラムに、オフにしたツールが含まれていたため、AIB が停止しました",
            "이 AI 프로그램에 꺼 둔 도구가 있어 AIB가 중지했습니다",
        ],
    ),
    (
        "code_no_commit",
        [
            "可以改檔,但不能提交:提交要跑指令",
            "It can change files but cannot commit: committing needs a command",
            "ファイルは変更できますが、コミットはできません。コミットにはコマンドが必要です",
            "파일은 바꿀 수 있지만 커밋은 할 수 없습니다. 커밋에는 명령이 필요합니다",
        ],
    ),
    (
        "own_read_only",
        [
            "自己的資料夾只能讀,不能寫",
            "It can read its own folder but not write to it",
            "自分のフォルダは読めますが、書き込めません",
            "자기 폴더를 읽을 수는 있지만 쓸 수는 없습니다",
        ],
    ),
];

/// A code's words as the page reads them.
pub fn words(code: &str) -> Value {
    WORDS.iter().find(|(c, _)| *c == code).map_or(
        Value::Null,
        |(_, [zh, en, ja, ko])| json!({"zh-TW": zh, "en": en, "ja": ja, "ko": ko}),
    )
}

/// Why a seat of `provider` on `os`, opened on `base` with these items, could not be kept from
/// `key`, which they have off; `None` when it can be.
pub fn why_not(
    provider: &str,
    os: &str,
    base: &str,
    items: &Items,
    key: &str,
) -> Option<&'static str> {
    if DROPPABLE_NOW.contains(&key) {
        return None;
    }
    if base != BASE || !matches!(key, CMD | CODE) {
        return Some(ALWAYS_GIVEN);
    }
    if key == CODE && items.on(CMD) {
        return Some(NEEDS_CMD_OFF);
    }
    if !measured(provider, os, key) {
        return Some(NOT_MEASURED);
    }
    None
}

/// Whether a seat of `provider` can be kept from `key` on this computer.
pub fn can_drop(provider: &str, base: &str, items: &Items, key: &str) -> bool {
    why_not(provider, std::env::consts::OS, base, items, key).is_none()
}

/// Whether any brand here can be kept from `key` (a template is kept for no brand).
pub fn drops_somewhere(base: &str, items: &Items, key: &str) -> bool {
    aib_seatopen::AIB2_BRANDS
        .iter()
        .any(|p| can_drop(p, base, items, key))
}

/// Each item `items` has off that `base` gives and `provider` cannot be kept from, with why.
pub fn not_droppable(
    provider: &str,
    base: &str,
    items: &Items,
) -> Vec<(&'static str, &'static str)> {
    gives_now(base)
        .iter()
        .copied()
        .filter(|k| !items.on(k))
        .filter_map(|k| why_not(provider, std::env::consts::OS, base, items, k).map(|why| (k, why)))
        .collect()
}

/// [`not_droppable`] as the page reads it.
pub fn not_droppable_json(provider: &str, base: &str, items: &Items) -> Value {
    Value::Array(
        not_droppable(provider, base, items)
            .into_iter()
            .map(|(item, why)| json!({"item": item, "why": why, "words": words(why)}))
            .collect(),
    )
}

/// What each brand that opens in `base` makes of a template (the page greys the brand that
/// cannot): `{provider: {ok, items: [{item, why, words}]}}`.
pub fn by_brand(base: &str, items: &Items) -> Value {
    let mut m = Map::new();
    for p in aib_seatopen::AIB2_BRANDS {
        if aib_seatopen::pipe_modes(p).contains(&base) {
            let not = not_droppable_json(p, base, items);
            let ok = not.as_array().is_some_and(Vec::is_empty);
            m.insert((*p).to_owned(), json!({"ok": ok, "items": not}));
        }
    }
    Value::Object(m)
}

/// What can be turned off, for the page's switches before a template is kept: per brand that opens
/// 沙盒開發 here, each item and what must be off with it.
pub fn turn_off() -> Value {
    let mut m = Map::new();
    let neither = Items::from_keys(&[]);
    for p in aib_seatopen::AIB2_BRANDS {
        if !aib_seatopen::pipe_modes(p).contains(&BASE) {
            continue;
        }
        let items: Vec<Value> = gives_now(BASE)
            .iter()
            .map(|k| {
                let why = why_not(p, std::env::consts::OS, BASE, &neither, k);
                let with: &[&str] = if *k == CODE { &[CMD] } else { &[] };
                json!({"item": k, "can": why.is_none(), "off_with": with, "why": why,
                       "words": why.map(words)})
            })
            .collect();
        m.insert((*p).to_owned(), Value::Array(items));
    }
    json!({ BASE: m })
}

/// The items on that a seat holds only in part because of what is off (said, never hidden).
pub fn partly(base: &str, items: &Items) -> Value {
    let less = Less::of(base, items);
    let mut out = Vec::new();
    if less.cmd && items.on(CODE) {
        out.push(json!({"item": CODE, "why": "code_no_commit", "words": words("code_no_commit")}));
    }
    if less.code && items.on("own") {
        out.push(json!({"item": "own", "why": "own_read_only", "words": words("own_read_only")}));
    }
    Value::Array(out)
}

/// The program's tools that change files, and the one that runs commands.
const WRITES: [&str; 2] = ["Edit", "Write"];
const RUNS: &str = "Bash";

/// What is taken away from a work seat.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Less {
    pub cmd: bool,
    pub code: bool,
}

impl Less {
    /// What a seat of `mode` holding `items` has taken away (only a work seat has).
    pub fn of(mode: &str, items: &Items) -> Less {
        if mode != BASE {
            return Less::default();
        }
        Less {
            cmd: !items.on(CMD),
            code: !items.on(CODE),
        }
    }

    pub fn any(self) -> bool {
        self.cmd || self.code
    }

    /// Whether `tool` (a name, or a rule such as `Bash(git add *)`) goes.
    fn takes(self, tool: &str) -> bool {
        let name = tool.split_once('(').map_or(tool, |(n, _)| n).trim();
        (self.cmd && (name == RUNS || name == crate::seats::RECEIPT_TOOL))
            || (self.code
                && (WRITES.contains(&name)
                    || name == "mcp__aibd__pending_write"
                    || name == crate::seats::ARTIFACT_TOOL))
    }

    /// Take the tools out of a claude work seat's argv: out of `--tools` (what the program has)
    /// and of `--allowedTools` (what it may use unasked). `false`, and the seat is not started:
    /// the argv is not a work seat's as aibd builds it, something taken away is still there, or
    /// `code` goes without `cmd`.
    #[must_use]
    pub fn cut(self, argv: &mut [String]) -> bool {
        if !self.any() {
            return true;
        }
        if self.code && !self.cmd {
            return false;
        }
        let (Some(tools), Some(allowed)) =
            (value_at(argv, "--tools"), value_at(argv, "--allowedTools"))
        else {
            return false;
        };
        if argv[tools] != aib_seatopen::WORK_TOOLS {
            return false;
        }
        for i in [tools, allowed] {
            let kept: Vec<&str> = argv[i].split(',').filter(|t| !self.takes(t)).collect();
            argv[i] = kept.join(",");
        }
        // read again as it will be started: nothing taken away is named in either
        !argv[tools].is_empty() && self.gone(argv)
    }

    /// Whether nothing taken away is named in either list of `argv` (each there, once).
    fn gone(self, argv: &[String]) -> bool {
        ["--tools", "--allowedTools"].iter().all(|flag| {
            value_at(argv, flag).is_some_and(|i| !argv[i].split(',').any(|t| self.takes(t)))
        })
    }

    /// The first lines of a seat with something taken away, in place of the work seat's
    /// ([`crate::seats::seat_prompt_head`]): a seat not told tries what is refused.
    pub fn head(self, net: &str) -> Option<String> {
        if !self.any() {
            return None;
        }
        let (may, off) = if self.code {
            (
                "只能讀、找自己資料夾裡的檔,不能改檔、不能跑任何指令",
                "「寫程式」和「跑常用指令」",
            )
        } else {
            (
                "只能在自己的資料夾讀、找、改、寫檔,不能跑任何指令,所以也不能提交",
                "「跑常用指令」",
            )
        };
        Some(format!(
            "你這一席是【工作】模式,主人關掉了{off}:{may};{net}。其他做法會直接被拒,沒有人會來核准,不要等也不要重試;需要的話在回覆裡說,由主人決定。"
        ))
    }

    /// Put [`Less::head`] in place of the work seat's own first lines in the prompt file the argv
    /// names (a new file in `dir`, aibd's private folder, named by its text as the others are).
    fn tell(self, argv: &mut [String], dir: &std::path::Path) -> bool {
        let Some(i) = value_at(argv, "--append-system-prompt-file") else {
            return false;
        };
        let Ok(text) = std::fs::read_to_string(&argv[i]) else {
            return false;
        };
        let (_, net) = aib_seatopen::net_now(BASE, crate::workspace::work_net_blocked());
        let (Some(rest), Some(head)) = (
            text.strip_prefix(&crate::seats::seat_prompt_head(BASE)),
            self.head(net),
        ) else {
            return false;
        };
        let text = format!("{head}{rest}");
        let sha = crate::preview::sha256_hex(text.as_bytes());
        let path = dir.join(format!("work-prompt-{}.md", &sha[..16]));
        if crate::platform::write_private_file(&path, text.as_bytes()).is_err() {
            return false;
        }
        let Some(p) = path.to_str() else {
            return false;
        };
        argv[i] = p.to_owned();
        true
    }
}

/// Where the one value of `flag` is; `None` when it is not there once.
fn value_at(argv: &[String], flag: &str) -> Option<usize> {
    let mut at = (0..argv.len()).filter(|i| argv[*i] == flag);
    let i = at.next()?;
    (at.next().is_none() && i + 1 < argv.len()).then_some(i + 1)
}

/// The brand of `seat_id` as its record says it; empty when not read (then nothing can be
/// turned off for it).
pub async fn provider_of(st: &AppState, seat_id: &str) -> String {
    let (store, id) = (st.store.clone(), seat_id.to_owned());
    tokio::task::spawn_blocking(move || store.seat_meta(&id))
        .await
        .ok()
        .and_then(Result::ok)
        .flatten()
        .map(|m| m.provider)
        .unwrap_or_default()
}

/// What a seat about to start has taken away, by its own row (`now`, less a change still
/// waiting). `Err`, and it is not started: the row was not read ([`UNREAD`]) or is not one aibd
/// wrote ([`ROW_BAD`]), or it has something off that this brand cannot be kept from here
/// ([`NOT_HELD`]).
pub fn held_at_start(
    provider: &str,
    mode: &str,
    row: Result<Option<(String, Option<String>)>, ()>,
) -> Result<Less, &'static str> {
    if mode != BASE {
        return Ok(Less::default());
    }
    let read = |j: &str| {
        serde_json::from_str::<Value>(j)
            .ok()
            .and_then(|v| Items::parse(&v))
            .ok_or(ROW_BAD)
    };
    let Some((now, waiting)) = row.map_err(|()| UNREAD)? else {
        return Ok(Less::default());
    };
    let mut items = read(&now)?;
    if let Some(w) = waiting {
        items = items.both(&read(&w)?);
    }
    if !not_droppable(provider, mode, &items).is_empty() {
        return Err(NOT_HELD);
    }
    Ok(Less::of(mode, &items))
}

/// [`held_at_start`] on the seat's row as it is now.
async fn at_start(
    st: &AppState,
    seat_id: &str,
    provider: &str,
    mode: &str,
) -> Result<Less, &'static str> {
    let (db, id) = (st.messages.clone(), seat_id.to_owned());
    // read up to three times: one read that failed keeps no seat from starting
    let read = move || (0..3).find_map(|_| db.seat_perm(&id).ok());
    let row = match tokio::task::spawn_blocking(read).await {
        Ok(Some(p)) => Ok(p.map(|p| (p.now.items_json, p.pending.map(|w| w.items_json)))),
        _ => Err(()),
    };
    held_at_start(provider, mode, row)
}

/// A start's refusal, its code last in the message ([`crate::revive::START_REASONS`]).
fn refused(code: &str) -> Value {
    let said = words(code);
    let zh = said["zh-TW"].as_str().unwrap_or_default().to_owned();
    json!({"code": code, "reason": code, "message": format!("{zh} ({code})"), "words": said})
}

/// The one step of every start ([`crate::seats::start_session`]): what the seat's row has off is
/// taken out of its argv and its first lines say so. `Err` is the start's refusal.
pub(crate) async fn before_start(
    st: &AppState,
    seat_id: &str,
    provider: &str,
    mode: &str,
    argv: &mut Vec<String>,
) -> Result<(), Value> {
    let less = at_start(st, seat_id, provider, mode)
        .await
        .map_err(refused)?;
    if !less.any() {
        return Ok(());
    }
    let mut a = std::mem::take(argv);
    let dir = st.sessions.private_dir().to_path_buf();
    let done = tokio::task::spawn_blocking(move || {
        (less.cut(&mut a) && less.tell(&mut a, &dir)).then_some(a)
    })
    .await;
    let Ok(Some(a)) = done else {
        return Err(refused(NOT_HELD));
    };
    *argv = a;
    Ok(())
}

/// Asked again right before the program starts: a start takes a while (an account, the owner's
/// keychain window), and what was turned off meanwhile is not in the argv made before.
pub(crate) async fn still(
    st: &AppState,
    seat_id: &str,
    provider: &str,
    mode: &str,
    argv: &[String],
) -> Result<(), Value> {
    let less = at_start(st, seat_id, provider, mode)
        .await
        .map_err(refused)?;
    if less.any() && !less.gone(argv) {
        return Err(refused(MOVED));
    }
    Ok(())
}

/// A switch of one item ([`crate::perm_switch`]) on a work seat that stays one never turns back
/// on what is off now and was not asked for.
pub fn still_off(
    provider: &str,
    from: &str,
    now: &Items,
    asked: &Items,
    to: &str,
    new: Items,
) -> Items {
    if from != BASE || to != BASE {
        return new;
    }
    let keys: Vec<&str> = new
        .keys_on()
        .into_iter()
        .filter(|k| {
            !matches!(*k, CMD | CODE)
                || now.on(k)
                || asked.on(k)
                || !can_drop(provider, to, asked, k)
        })
        .collect();
    Items::from_keys(&keys)
}

/// Whether `seat_id` is a work seat whose row has something taken away, or was not read.
pub async fn starts_its_own_way(st: &AppState, seat_id: &str) -> bool {
    let (store, id) = (st.store.clone(), seat_id.to_owned());
    let mode = tokio::task::spawn_blocking(move || store.seat_meta(&id)).await;
    let Ok(Ok(meta)) = mode else {
        return true;
    };
    let mode = meta.and_then(|m| m.mode).unwrap_or_default();
    // any brand's answer to "what is off" is the same; one that cannot be kept from it is `Err`
    !matches!(at_start(st, seat_id, "claude", &mode).await, Ok(l) if !l.any())
}

/// Whether aibd refuses an act of the seat itself because its row has `item` off (unread: off).
pub async fn item_off(st: &AppState, seat_id: &str, mode: Option<&str>, item: &str) -> bool {
    !crate::perm_apply::holds(st, seat_id, mode.unwrap_or_default(), item).await
}

/// The code and words an act refused by [`item_off`] answers.
pub const ITEM_OFF: &str = "item_off";
pub const ITEM_OFF_SAID: &str = "這一位的權限沒有開這一項";

/// What a session told by its [`Watch`] does: the seat is stopped (never on the reader's own
/// thread) and the conversation gets a line saying why. Again at each turn that begins so: a stop
/// that failed is tried again.
pub(crate) fn watching(
    watch: Watch,
    stop: impl Fn(Vec<String>) + Send + Sync + 'static,
) -> crate::session_output::More {
    use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
    let (begun, told) = (AtomicBool::new(false), AtomicBool::new(false));
    Box::new(move |line: &[u8], cut: bool| {
        let over = match watch.said(line, cut) {
            Said::Right => {
                begun.store(true, SeqCst);
                return Vec::new();
            }
            Said::Over(o) => o,
            // it works and never said its tools: not read is not right
            Said::Works if !begun.load(SeqCst) && !told.swap(true, SeqCst) => vec!["?".to_owned()],
            Said::Ends => {
                told.store(false, SeqCst);
                return Vec::new();
            }
            Said::Works | Said::Other => return Vec::new(),
        };
        stop(over);
        vec![crate::turn_wire::stopped_line(
            words(TOOLS_OVER)["zh-TW"].as_str().unwrap_or_default(),
            crate::turn_wire::WHY_TOOL,
            1,
        )]
    })
}

/// What one line of the program is to a [`Watch`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    /// A turn's beginning, with nothing beyond what it was given.
    Right,
    /// A turn's beginning with these tools beyond it; `?` when it does not say them, or the line
    /// was cut or not read.
    Over(Vec<String>),
    /// The model put something out.
    Works,
    /// The turn is over.
    Ends,
    Other,
}

/// Reads back, at each turn's start, the tools a claude seat's program says it has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Watch(Vec<String>);

impl Watch {
    /// For a work seat started with something taken away; `None` for any other.
    pub fn of(argv: &[String]) -> Option<Watch> {
        let tools = &argv[value_at(argv, "--tools")?];
        let allowed = &argv[value_at(argv, "--allowedTools")?];
        let site = allowed
            .split(',')
            .any(|t| crate::seats::SITE_TOOLS.contains(&t));
        let cut =
            argv.iter().any(|w| w == "--restricted") && !site && tools != aib_seatopen::WORK_TOOLS;
        cut.then(|| Watch(tools.split(',').map(str::to_owned).collect()))
    }

    /// What `line` says (`cut`: only its start was kept).
    pub fn said(&self, line: &[u8], cut: bool) -> Said {
        // a quote inside a text is escaped, so these are the line's own words
        let has = |w: &[u8]| line.windows(w.len()).any(|x| x == w);
        let unread = || Said::Over(vec!["?".to_owned()]);
        if has(b"\"subtype\":\"init\"") && has(b"\"type\":\"system\"") {
            if cut {
                return unread();
            }
            let Ok(v) = serde_json::from_slice::<Value>(line) else {
                return unread();
            };
            if v["type"] == "system" && v["subtype"] == "init" {
                let Some(tools) = v["tools"].as_array() else {
                    return unread();
                };
                let over: Vec<String> = tools
                    .iter()
                    .map(|t| t.as_str().unwrap_or("?").to_owned())
                    // aibd's own tools come through its server, where the item is asked again
                    .filter(|t| !t.starts_with("mcp__aibd__") && !self.0.contains(t))
                    .collect();
                return if over.is_empty() {
                    Said::Right
                } else {
                    Said::Over(over)
                };
            }
        }
        if has(b"\"type\":\"assistant\"") {
            return Said::Works;
        }
        if has(b"\"type\":\"result\"") {
            return Said::Ends;
        }
        Said::Other
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0f1e2d3c-4b5a-4968-8776-655443322110";

    fn items(on: &[&str]) -> Items {
        Items::from_keys(on)
    }

    /// A claude work seat's argv as an open builds it.
    fn argv() -> Vec<String> {
        let mut a = aib_seatopen::pipe_argv("claude", BASE, None, ID).unwrap();
        a.extend(crate::seats::talk_args_with("c.json", BASE, false));
        a
    }

    fn after<'a>(a: &'a [String], flag: &str) -> &'a str {
        &a[a.iter().position(|w| w == flag).unwrap() + 1]
    }

    /// PL1: an item goes only from a work seat, `code` only with `cmd`, and only on a brand and
    /// system that was measured; anything else says why.
    #[test]
    fn an_item_goes_only_where_it_was_measured() {
        let no_cmd = items(&["chat", "code", "own", "brain"]);
        let neither = items(&["chat", "own", "brain"]);
        let no_code = items(&["chat", "own", "cmd", "brain"]);
        let why = |p: &str, os: &str, b: &str, i: &Items, k: &str| why_not(p, os, b, i, k);
        assert_eq!(why("claude", "linux", "work", &no_cmd, CMD), None);
        assert_eq!(why("claude", "linux", "work", &neither, CODE), None);
        assert_eq!(
            why("claude", "linux", "work", &no_code, CODE),
            Some(NEEDS_CMD_OFF),
            "reason: code_off_with_commands_on"
        );
        for p in ["codex", "grok", "copilot", "agy", ""] {
            assert_eq!(
                why(p, "linux", "work", &no_cmd, CMD),
                Some(NOT_MEASURED),
                "reason: unmeasured_brand_taken {p}"
            );
        }
        for os in ["windows", "freebsd"] {
            assert_eq!(
                why("claude", os, "work", &no_cmd, CMD),
                Some(NOT_MEASURED),
                "reason: unmeasured_system_taken {os}"
            );
        }
        for base in ["safe", "dgrs", "host", "site"] {
            assert_eq!(
                why("claude", "linux", base, &neither, CMD),
                Some(ALWAYS_GIVEN),
                "reason: taken_from_another_base {base}"
            );
        }
        assert_eq!(
            why("claude", "linux", "work", &neither, "own"),
            Some(ALWAYS_GIVEN)
        );
        // 第二大腦 as before, on every brand
        assert_eq!(why("codex", "windows", "work", &neither, "brain"), None);
        for m in MEASURED_OFF {
            assert!(aib_seatopen::AIB2_BRANDS.contains(&m.provider) && !m.seen.is_empty());
        }
    }

    /// PL2: what is off is in neither list the program is started with; the rest stays, and the
    /// sandbox, the refusals and the settings are as they were.
    #[test]
    fn what_is_off_is_out_of_both_lists() {
        let was = argv();
        let mut a = argv();
        assert!(Less {
            cmd: true,
            code: false
        }
        .cut(&mut a));
        assert_eq!(
            after(&a, "--tools"),
            "Read,Glob,Grep,Edit,Write",
            "reason: command_tool_left"
        );
        let allowed: Vec<&str> = after(&a, "--allowedTools").split(',').collect();
        assert!(
            !allowed.iter().any(|t| t.starts_with("Bash")),
            "reason: command_rule_left"
        );
        assert!(
            !allowed.contains(&crate::seats::RECEIPT_TOOL),
            "reason: receipt_left"
        );
        for t in [
            "Read",
            "Edit",
            "Write",
            "mcp__aibd__seat_send",
            "mcp__aibd__pending_write",
        ] {
            assert!(allowed.contains(&t), "reason: too_much_taken {t}");
        }
        let mut b = argv();
        assert!(Less {
            cmd: true,
            code: true
        }
        .cut(&mut b));
        assert_eq!(
            after(&b, "--tools"),
            "Read,Glob,Grep",
            "reason: writing_tool_left"
        );
        let allowed: Vec<&str> = after(&b, "--allowedTools").split(',').collect();
        for t in [
            "Edit",
            "Write",
            "mcp__aibd__pending_write",
            crate::seats::ARTIFACT_TOOL,
        ] {
            assert!(!allowed.contains(&t), "reason: writing_rule_left {t}");
        }
        assert!(allowed.contains(&"mcp__aibd__pending_read") && allowed.contains(&"Grep"));
        // only those two values changed
        for c in [&a, &b] {
            let changed: Vec<usize> = (0..was.len()).filter(|i| was[*i] != c[*i]).collect();
            assert_eq!(was.len(), c.len());
            assert_eq!(changed.len(), 2, "reason: something_else_changed");
        }
        let mut same = argv();
        assert!(Less::default().cut(&mut same));
        assert_eq!(same, was, "reason: whole_seat_changed");
    }

    /// PL3: an argv that is not a work seat's as aibd builds it is not started.
    #[test]
    fn an_argv_not_known_is_not_cut() {
        let less = Less {
            cmd: true,
            code: false,
        };
        let mut code_only = argv();
        assert!(
            !Less {
                cmd: false,
                code: true
            }
            .cut(&mut code_only),
            "reason: code_off_alone_started"
        );
        for flag in ["--tools", "--allowedTools"] {
            let mut none = argv();
            let i = none.iter().position(|w| w == flag).unwrap();
            none[i] = "--x".into();
            assert!(!less.cut(&mut none), "reason: started_without {flag}");
            let mut two = argv();
            two.extend([flag.to_owned(), "Bash".to_owned()]);
            assert!(!less.cut(&mut two), "reason: second_list_left {flag}");
        }
        let mut other = argv();
        let i = other.iter().position(|w| w == "--tools").unwrap() + 1;
        other[i] = "default".into();
        assert!(!less.cut(&mut other), "reason: unknown_tools_started");
        let mut codex = aib_seatopen::pipe_argv("codex", "safe", None, ID).unwrap();
        assert!(!less.cut(&mut codex), "reason: other_brand_started");
        // asked again right before the start: an argv made before the item went off
        let whole = argv();
        let mut done = argv();
        assert!(less.cut(&mut done) && less.gone(&done));
        assert!(!less.gone(&whole), "reason: lowered_meanwhile_started");
    }

    /// PL4: a start goes by the seat's own row: not read, not parsed, or an item this brand cannot
    /// be kept from ⇒ not started; a lowering still waiting counts now, a raise not yet.
    #[test]
    fn a_start_goes_by_the_seats_own_row() {
        let full = items(gives_now("work")).json();
        let no_cmd = items(&["chat", "code", "own", "brain"]).json();
        let no_brain = items(&["chat", "code", "own", "cmd"]).json();
        let none = Less::default();
        assert_eq!(
            held_at_start("codex", "work", Err(())),
            Err(UNREAD),
            "reason: unread_started"
        );
        assert_eq!(
            held_at_start("claude", "work", Ok(Some(("{}".into(), None)))),
            Err(ROW_BAD),
            "reason: unparsed_started"
        );
        assert_eq!(
            held_at_start(
                "claude",
                "work",
                Ok(Some((full.clone(), Some("[]".into()))))
            ),
            Err(ROW_BAD),
            "reason: unparsed_change_started"
        );
        assert_eq!(held_at_start("codex", "work", Ok(None)), Ok(none));
        assert_eq!(
            held_at_start("codex", "work", Ok(Some((full.clone(), None)))),
            Ok(none)
        );
        assert_eq!(
            held_at_start("grok", "work", Ok(Some((no_brain, None)))),
            Ok(none)
        );
        assert_eq!(
            held_at_start("codex", "work", Ok(Some((no_cmd.clone(), None)))),
            Err(NOT_HELD),
            "reason: started_with_more_than_its_row"
        );
        // another mode has nothing of this taken away
        assert_eq!(held_at_start("claude", "dgrs", Err(())), Ok(none));
        let here = measured("claude", std::env::consts::OS, CMD);
        let want = if here {
            Ok(Less {
                cmd: true,
                code: false,
            })
        } else {
            Err(NOT_HELD)
        };
        assert_eq!(
            held_at_start("claude", "work", Ok(Some((no_cmd.clone(), None)))),
            want
        );
        assert_eq!(
            held_at_start(
                "claude",
                "work",
                Ok(Some((full.clone(), Some(no_cmd.clone()))))
            ),
            want,
            "reason: waiting_lowering_forgotten"
        );
        assert_eq!(
            held_at_start("claude", "work", Ok(Some((no_cmd, Some(full))))),
            want,
            "reason: waiting_raise_given"
        );
    }

    /// PL5: the list the program says at a turn's start: more than it was given, none, or a cut
    /// line stops the seat; a whole seat and a site seat are not watched.
    #[test]
    fn the_programs_own_list_is_read_back() {
        let mut a = argv();
        assert_eq!(Watch::of(&a), None, "reason: whole_seat_watched");
        assert!(Less {
            cmd: true,
            code: false
        }
        .cut(&mut a));
        let w = Watch::of(&a).expect("reason: cut_seat_not_watched");
        let init =
            |t: &str| format!(r#"{{"type":"system","subtype":"init","tools":{t},"cwd":"/x"}}"#);
        let said = |l: &str| w.said(l.as_bytes(), false);
        let over = |t: &str| Said::Over(vec![t.to_owned()]);
        assert_eq!(
            said(&init(
                r#"["Edit","Glob","Grep","Read","Write","mcp__aibd__seat_list"]"#
            )),
            Said::Right
        );
        for (tools, more, reason) in [
            (r#"["Bash","Edit","Read"]"#, "Bash", "command_tool_not_seen"),
            (
                r#"["Read","PowerShell"]"#,
                "PowerShell",
                "new_tool_not_seen",
            ),
            (
                r#"["Read","mcp__x__run"]"#,
                "mcp__x__run",
                "other_server_not_seen",
            ),
            ("null", "?", "no_list_taken"),
            ("[", "?", "unread_list_taken"),
        ] {
            assert_eq!(said(&init(tools)), over(more), "reason: {reason}");
        }
        let cut = init(r#"["Read""#);
        assert_eq!(
            w.said(cut.as_bytes(), true),
            over("?"),
            "reason: cut_list_taken"
        );
        // another line, and a seat's own words that look like one
        let works = r#"{"type":"assistant","message":{"content":[{"type":"text","text":"{\"type\":\"system\",\"subtype\":\"init\"}"}]}}"#;
        assert_eq!(said(works), Said::Works);
        assert_eq!(
            w.said(br#"{"type":"user","message":{"x":1"#, true),
            Said::Other
        );
        // what is done with it: told at each turn that begins so (a stop that failed is tried
        // again), and once to a program that works and never said its tools
        let stops = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let told = |lines: &[&str]| {
            let n = stops.clone();
            stops.store(0, std::sync::atomic::Ordering::SeqCst);
            let more = watching(w.clone(), move |_| {
                n.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            });
            let said: usize = lines.iter().map(|l| more(l.as_bytes(), false).len()).sum();
            assert_eq!(said, stops.load(std::sync::atomic::Ordering::SeqCst));
            said
        };
        let (right, wrong) = (init(r#"["Read"]"#), init(r#"["Bash"]"#));
        assert_eq!(
            told(&[&right, works, works, &right, works]),
            0,
            "reason: right_seat_stopped"
        );
        assert_eq!(
            told(&[&wrong, works, &wrong]),
            3,
            "reason: stop_not_tried_again"
        );
        assert_eq!(told(&[works, works]), 1, "reason: never_said_and_went_on");
        let ends = r#"{"type":"result","subtype":"success"}"#;
        assert_eq!(
            told(&[works, ends, works, works]),
            2,
            "reason: stop_not_tried_again"
        );
        let mut site = aib_seatopen::pipe_argv("claude", "site", None, ID).unwrap();
        site.extend(crate::seats::talk_args_with("c.json", "site", false));
        assert_eq!(Watch::of(&site), None, "reason: site_seat_watched");
        let safe = aib_seatopen::pipe_argv("claude", "safe", None, ID).unwrap();
        assert_eq!(Watch::of(&safe), None);
    }

    /// PL6: a switch of another item leaves off what is off; asked for, it comes on; a seat that
    /// changes mode gets the mode's own, as before.
    #[test]
    fn a_switch_leaves_off_what_is_off() {
        if !measured("claude", std::env::consts::OS, CMD) {
            return;
        }
        let now = items(&["chat", "code", "own", "brain"]);
        let brain_off = items(&["chat", "code", "own"]);
        let new = items(&["chat", "code", "own", "cmd"]);
        assert_eq!(
            still_off("claude", "work", &now, &brain_off, "work", new),
            brain_off,
            "reason: switch_turned_commands_on"
        );
        let cmd_on = items(&["chat", "code", "own", "cmd", "brain"]);
        assert_eq!(
            still_off("claude", "work", &now, &cmd_on, "work", cmd_on),
            cmd_on
        );
        assert_eq!(
            still_off("claude", "safe", &items(&["chat"]), &brain_off, "work", new),
            new
        );
        assert_eq!(
            still_off("codex", "work", &now, &brain_off, "work", new),
            new
        );
        // `code` cannot stay off once commands come on
        let neither = items(&["chat", "own", "brain"]);
        let ask_cmd = items(&["chat", "own", "cmd", "brain"]);
        assert_eq!(
            still_off("claude", "work", &neither, &ask_cmd, "work", cmd_on),
            cmd_on
        );
    }

    /// PL8: another brand that cannot be kept from what the seat has off is not switched to, and a
    /// template is refused there, both with why.
    #[test]
    fn another_brand_never_gets_back_what_is_off() {
        let i = items(&["chat", "code", "own", "brain"]);
        let off = |p: &str| crate::seat_brand::off_not_held_back(p, "work", Some(&i.json()));
        for p in ["codex", "grok", "copilot", "agy"] {
            assert_eq!(off(p), [CMD], "reason: switched_to_more {p}");
        }
        let here = measured("claude", std::env::consts::OS, CMD);
        assert_eq!(off("claude").is_empty(), here);
        let b = by_brand("work", &i);
        assert_eq!(b["claude"]["ok"], here);
        for (p, v) in b.as_object().unwrap() {
            assert!(
                p == "claude" || v["items"][0]["why"] == NOT_MEASURED,
                "reason: brand_unsaid {p}"
            );
        }
    }

    /// PL9: the one way every start takes asks twice: when the argv is made, and as the last thing
    /// before the program starts.
    #[test]
    fn every_start_asks_the_row_twice() {
        let me = include_str!("seats.rs");
        let at = me.find("pub(crate) async fn start_session(").unwrap();
        let body = &me[at..];
        let first = body
            .find("crate::perm_less::before_start(st, seat_id, &relay_family, mode, &mut argv).await?;")
            .expect("reason: row_not_asked");
        let last = body
            .find("crate::perm_less::still(st, seat_id, &relay_family, mode, &req.argv).await?;")
            .expect("reason: row_not_asked_again");
        // after everything that takes a while for a work seat, its pass file the last of them
        let pass = body.find("crate::seat_token::ENV.to_owned()").unwrap();
        let start = body.find("s.start_gated(Some(seat), req, asked)").unwrap();
        assert!(
            first < pass && pass < last && last < start,
            "reason: asked_too_early"
        );
    }

    /// PL7 (R22): every code has its words in the four languages, and what is held in part is
    /// said.
    #[test]
    fn every_word_is_there_in_four_languages() {
        for (code, w) in WORDS {
            for t in w {
                assert!(!t.trim().is_empty(), "reason: word_missing {code}");
            }
            assert!(w[1].is_ascii(), "reason: english_not_english {code}");
        }
        for code in [
            NOT_MEASURED,
            NEEDS_CMD_OFF,
            ALWAYS_GIVEN,
            UNREAD,
            ROW_BAD,
            NOT_HELD,
            MOVED,
            AFTER_TURN,
            TOOLS_OVER,
        ] {
            assert!(words(code)["ko"].is_string(), "reason: word_missing {code}");
        }
        let p = partly("work", &items(&["chat", "code", "own", "brain"]));
        assert_eq!(p[0]["item"], CODE, "reason: no_commit_unsaid");
        assert_eq!(p.as_array().unwrap().len(), 1);
        let p = partly("work", &items(&["chat", "own"]));
        assert_eq!(p[0]["item"], "own", "reason: read_only_unsaid");
        assert_eq!(partly("work", &items(gives_now("work"))), json!([]));
        assert_eq!(partly("safe", &items(&["chat"])), json!([]));
        assert!(Less::default().head("x").is_none());
        for (less, not) in [
            (
                Less {
                    cmd: true,
                    code: false,
                },
                "不能改檔",
            ),
            (
                Less {
                    cmd: true,
                    code: true,
                },
                "改、寫檔",
            ),
        ] {
            let h = less.head("不能上網(沙盒擋住)").unwrap();
            assert!(h.contains("不能跑任何指令") && h.contains("不能上網"));
            assert!(!h.contains(not), "reason: told_wrong {h}");
        }
    }
}
