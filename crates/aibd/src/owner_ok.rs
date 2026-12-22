//! A page asks the owner's fingerprint (BOUNDARY-webonly-5d33a-1119 §4,
//! IFACE-webconsent-7ebca-1119 r1, CHECK-webconsent-5d33a-1119, a63 Andy 11-20): aibd opens a
//! ticket in its own memory, raises the fingerprint window with the key pairing already uses
//! (touch.rs, the Secure Enclave), the page polls the ticket's state, and right before acting
//! aibd checks the ticket once more against what it is about to do.
//!
//! Default off: only with [`SWITCH`]`=1`, `AIBD_PAIRING=touchid` and a key that checked out at
//! start; otherwise [`ask`] and [`state`] answer [`Asked::Unavailable`] /
//! [`State::Unavailable`] and [`approved_for`] is false. A caller that gets Unavailable refuses
//! with `owner_check_unavailable` (5d33a §0); nothing falls back to a page button. Only the
//! [`WIRED`] operations raise a window; the 1.x aib-consent queue is not used.
//!
//! - The category comes from the caller's fixed table, never from the page; SeatInput and
//!   Outbound are not page asks (5d33a 01:31).
//! - The window text is built from the ticket itself (no words from the page): the resource
//!   with [`aib_approve::text::is_bad_char`] characters removed, a path keeping its last 80.
//! - The parameters are kept only as their SHA-256; the check compares that, the operation and
//!   the resource, and a ticket is used once.

use aib_approve::category::Category;
use sha2::{Digest, Sha256};

/// The longest resource shown (characters; a path keeps its end, 5d33a L1).
pub const RESOURCE_MAX: usize = 80;

/// The refusal code for a caller when no fingerprint can be asked.
pub const UNAVAILABLE: &str = "owner_check_unavailable";

/// A batch refused because this owner check has no key (the Windows Hello gesture, B2): one
/// window answers one thing, so the page asks for each item on its own.
pub const BATCH_ONE_AT_A_TIME: &str = "owner_batch_one_at_a_time";

/// What the page wants done and the owner approves.
#[derive(Debug, Clone)]
pub struct Ask {
    /// From the caller's fixed table ([`page_category`]); never the page's word.
    pub category: Category,
    /// e.g. `worktree.open`, `seat.open_dgrs`, `decision.answer`.
    pub operation: &'static str,
    /// e.g. a repo path, a seat name, a card id (cleaned and cut for the window).
    pub resource: String,
    /// The exact parameters of the act; only their SHA-256 is kept.
    pub params: Vec<u8>,
    /// `page:<pair id>`: a record, not an identity.
    pub by: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    Ticket(String),
    Unavailable(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Pending,
    Approved { at: u64, digest: String },
    Refused(String),
    Expired,
    Unavailable(&'static str),
}

/// A ticket as aib-consent keeps it: what [`approved_for`] compares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub ticket: String,
    pub category: Category,
    pub operation: String,
    pub resource: String,
    pub params_sha256: String,
    pub approved: bool,
    pub expires_at: u64,
    pub used: bool,
    /// Asked while the preview ran dry ([`ask_dry`]): never approved, never used (3e53b M1).
    pub dry: bool,
}

/// The categories a page may ask (5d33a CHECK-webconsent): Command (open a dgrs seat, register a
/// repo, go on preview), ProjectRuling (a decision's answer, a version fixed), PageBind (pairing
/// confirmed again), WindowGrant (the dgrs switch), DeleteData, AutoUpdate. A waiting-box ticket
/// keeps its own.
pub fn page_category(c: Category) -> bool {
    matches!(
        c,
        Category::Command
            | Category::ProjectRuling
            | Category::PageBind
            | Category::WindowGrant
            | Category::DeleteData
            | Category::AutoUpdate
    )
}

/// The parameters' SHA-256, lower-case hex.
pub fn params_sha256(params: &[u8]) -> String {
    Sha256::digest(params)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The resource as the window shows it: no invisible or layout characters, its last
/// [`RESOURCE_MAX`] characters.
pub fn clean_resource(s: &str) -> String {
    let kept: Vec<char> = s
        .chars()
        .filter(|c| !aib_approve::text::is_bad_char(*c))
        .collect();
    let from = kept.len().saturating_sub(RESOURCE_MAX);
    let tail: String = kept[from..].iter().collect();
    if from > 0 {
        format!("…{tail}")
    } else {
        tail
    }
}

/// What each operation is called in the window, in the owner's words (Andy 11-21 01:23: the
/// window said `repo.register` and no more). Fixed here; never a word of the request's.
pub const ACTIONS: [(&str, &str); 78] = [
    (crate::item_icons::OP, "顯示項目自帶的圖示"),
    (crate::perf_page::OP_APPLY, "降低 AIB 自己開的程式的優先級"),
    (crate::rules::OP, "改 AI 資源規矩"),
    (crate::repos::OP_REGISTER, "登記倉"),
    (crate::repos::OP_OPEN, "開能改程式的席(帶倉)"),
    (crate::send_back::OP_SEND_BACK, "送回倉"),
    (crate::repo_push::OP, "推分支"),
    (crate::pr_open::OP, "開草稿 PR"),
    (crate::seat_trust::OP, "把席設為受信任"),
    (crate::seat_move::OP, "把舊席搬進網頁席"),
    (crate::seat_rank::OP, "改誰能標急的權級"),
    (crate::receipt_runner::OP, "到測試機跑一份收據"),
    (crate::test_host_add::OP_ADD, "加一台測試機"),
    (crate::test_host_add::OP_REMOVE, "收回一台測試機"),
    (
        crate::managed_host_web::OP_ADD,
        "交一台夥伴用的測試機給 AI 夥伴管",
    ),
    (
        crate::managed_host_web::OP_REMOVE,
        "從 AI 夥伴收回夥伴用的測試機",
    ),
    (crate::managed_server::OP_ADD, "登記一台主機只給檢查連線用"),
    (crate::ez2_host::OP_ADD, "加入一台 Ez2 主機"),
    (crate::ez2_host::OP_KEY_NEW, "建一位客戶自己的 Ez2 主機鑰匙"),
    (
        crate::site_seat::OP_WINDOW,
        "讓管理網站席在一段時間內推程式到網站",
    ),
    (crate::site_bind::OP_OPEN, "讓一位 AI 管理一個網站"),
    (crate::ssh_key_page::OP_REMOVE, "撤銷網站的一把 SSH 金鑰"),
    (crate::owner_key_web::OP, "建立這台電腦的擁有者鑰匙"),
    (crate::site_op_web::OP, "在 Ez2 主機上開站 / 停機封存"),
    (crate::site_login::OP, "免密登入網站後台"),
    (crate::site_register::OP, "登記開站簽核單建的容器"),
    (
        crate::managed_host_web::OP_OPEN_HOST,
        "開一位管夥伴用測試機的 AI 夥伴",
    ),
    (crate::gh_token::OP, "存 GitHub 權杖"),
    (crate::bot::connect::OP, "存 bot 的 API 金鑰"),
    (crate::bot::connect::OP_API, "改 bot 的 API 網址"),
    (crate::provider_login::OP, "重新登入 AI"),
    (crate::session_policy_setup::OP, "允許 AIB 在這台開 AI 程式"),
    (crate::session_policy_add::OP, "補登新找到的 AI 程式"),
    (crate::drive_switch::OP, "打開自動推進派工"),
    (crate::talk_limit::OP, "AI 互傳全不設限"),
    (crate::persona_propose::OP_WRITE_BACK, "改寫人格卡"),
    (crate::net_card::OP_PRIVATE, "讓 AI 夥伴連內網的一個位址"),
    (
        crate::net_card::OP_LOCAL_SELF,
        "高風險:讓 AI 夥伴連這台電腦上的服務",
    ),
    (
        crate::net_card::OP_NET_ALLOW_ALWAYS,
        "一直允許 AI 夥伴連這個位址",
    ),
    // stack10 (6770f: the window's top line said `merge.brain`): every WIRED operation has its
    // words here, so the top line is never a code (every_wired_operation_has_words)
    (crate::merge_acts::OP_PERSONA, "合併相似的人格"),
    (crate::merge_acts::OP_BRAIN, "合併相似的第二大腦"),
    (crate::seat_tick::OP_SET, "設定定時送給一席的話"),
    (crate::seat_tick::OP_RESUME, "讓暫停的定時送話恢復"),
    (crate::ghost_act::OP_REST, "讓一席先休息(還有事沒做完)"),
    (crate::ghost_act::OP_REST_ALL, "讓幾席一起先休息"),
    (crate::ghost_end::OP_END, "請一席留下的程式自己結束"),
    (crate::ghost_end::OP_END_HARD, "強制結束一席留下的程式"),
    (crate::perm_tpl::OP, "讓權限模板多開項目"),
    (
        crate::perm_apply::OP_OPEN,
        "用權限模板開一席(比模式多開項目)",
    ),
    (
        crate::perm_apply::OP_APPLY,
        "對開著的席套用權限模板(多開項目)",
    ),
    (crate::perm_switch::OP, "調高一席的權限(重開後生效)"),
    (crate::perm_raise_do::OP, "暫時提高一席的權限"),
    (crate::brain_lib::OP_SET, "換第二大腦庫"),
    (crate::persona_edit::OP_SET, "改人格卡的段落"),
    // Skill 分頁 (DESIGN-skill-manage-ebab8-1127 r1)
    (crate::skills_page::OP_SAVE, "寫技能(所有 AI 會照做的指令)"),
    (crate::skills_page::OP_TOGGLE, "啟用或關閉技能"),
    (crate::skills_page::OP_DELETE, "刪除技能(搬到垃圾桶)"),
    (crate::skills_page::OP_REVERT, "把技能回退到舊版本"),
    (
        crate::skills_page::OP_VERSION_DELETE,
        "刪除技能的一個舊版本",
    ),
    (
        crate::disk_clean::OP_APPLY,
        "清理空間:把勾選的舊版與快取搬進垃圾桶",
    ),
    (crate::disk_clean::OP_EMPTY, "立刻清空 AIB 垃圾桶"),
    (
        crate::disk_clean_red::OP_APPLY_RED,
        "紅色刪除:把勾選的個人資料搬進垃圾桶",
    ),
    (crate::account_relay::OP_ADD, "加入一組 AI 帳號(多帳號接力)"),
    (
        crate::account_relay::OP_REMOVE,
        "刪除一組 AI 帳號(連登入一起刪)",
    ),
    (crate::account_relay::OP_ORDER, "改 AI 帳號的接力順序"),
    (crate::account_relay::OP_KEY_CAP, "放寬 API Key 的花錢上限"),
    (crate::seat_brand::OP, "換席位的 AI 品牌"),
    (crate::account_relay::OP_LOGOUT, "登出一組 AI 帳號"),
    (crate::account_relay::OP_USE, "改之後的席用的 AI 帳號"),
    (
        crate::account_relay::OP_PIN,
        "改這一席用的 AI 帳號(算力來源)",
    ),
    (crate::host_limits::OP_AUTO_CLEAN, "主機空間不足時自動清理"),
    // AI Dev Flow (FLOW 1.2 做法 r3 §2A)
    (crate::dev_flow_api::OP_ACCEPT, "AI 開發流程:驗收通過"),
    // FLOW 4.1 (做法 r3 §2): the person's 確認草稿 locks one version of a project's draft
    (
        crate::dev_flow_talk::OP_DRAFT_CONFIRM,
        "AI 開發流程:確認草稿",
    ),
    // FLOW 3.3.5 做法 r3 §6
    (
        crate::dev_flow_api::OP_TASK_ACCEPT,
        "AI 開發流程:把加的任務排進去",
    ),
    // FLOW 5.1.1 第 2 條: the person's 確認怎麼試 locks a minor item's how_to_test
    (
        crate::dev_flow_split::OP_TESTS_CONFIRM,
        "AI 開發流程:確認怎麼試",
    ),
    // FLOW 6.2.2 (做法 r2 §2.2): 一鍵退回 and its undo bind the list's SHA-256 and B, H, C
    (
        crate::dev_flow_rollback::OP_ROLLBACK,
        "AI 開發流程:一鍵退回",
    ),
    (
        crate::dev_flow_rollback::OP_ROLLBACK_UNDO,
        "AI 開發流程:取消退回",
    ),
    // FLOW 乙段 2.5 §3 (afb95 r1 M1): a council's text sent to an outside AI; the params bind
    // the brand and the very bytes written to it
    (
        crate::dev_flow_council::OP_SEND,
        "AI 開發流程:遇事不決送外部",
    ),
];

/// An operation's name in the window; one the table does not have is shown as it is.
pub fn action_words(operation: &str) -> &str {
    ACTIONS
        .iter()
        .find(|(op, _)| *op == operation)
        .map_or(operation, |(_, words)| *words)
}

/// Marks the window's own layout uses: none of them is shown from an object.
const OBJECT_MARKS: [char; 8] = ['|', '「', '」', '『', '』', '｜', '│', '¦'];
/// Of an object too long to show whole, this much of its start is kept (the name comes first).
const OBJECT_HEAD: usize = 24;
/// Words only the window itself says, broken with `·` when an object carries them.
const OWN_WORDS: [(&str, &str); 5] = [
    ("請在", "請·在"),
    ("對照碼", "對·照碼"),
    ("單號", "單·號"),
    ("參數", "參·數"),
    ("開放", "開·放"),
];

/// The object as the window shows it, between 「」 (5d33a PREREAD-touchwords L1): cleaned as
/// [`clean_resource`] cleans; none of the window's own marks; nothing that reads as a clock
/// or as the window's own "請在 … 前按" (a `:` between two digits and 「請在」 are broken with
/// `·`); at most [`RESOURCE_MAX`] characters and one `…`, its start and its end kept.
pub fn object_shown(s: &str) -> String {
    let mut kept: Vec<char> = s
        .chars()
        .filter(|c| !aib_approve::text::is_bad_char(*c))
        .map(|c| if OBJECT_MARKS.contains(&c) { ' ' } else { c })
        .collect();
    for i in 1..kept.len().saturating_sub(1) {
        if matches!(kept[i], ':' | '：') && kept[i - 1].is_numeric() && kept[i + 1].is_numeric() {
            kept[i] = '·';
        }
    }
    // the window's own line heads (r2, 3e53b 11-23): an object cannot start a code / ticket /
    // open-for of its own
    let mut text = kept.iter().collect::<String>();
    for (word, broken) in OWN_WORDS {
        text = text.replace(word, broken);
    }
    let c: Vec<char> = text.chars().collect();
    if c.len() <= RESOURCE_MAX {
        return text;
    }
    let head: String = c[..OBJECT_HEAD].iter().collect();
    let tail: String = c[c.len() - (RESOURCE_MAX - OBJECT_HEAD)..].iter().collect();
    format!("{head}…{tail}")
}

/// The most of an AI-writable name a window's object shows after aibd's fixed words.
pub const NAME_SHOWN: usize = 8;

/// A window's object with aibd's fixed words first (brand, uid, what is opened) and a name an
/// AI of the same account can write (a persona card's name) after them, cut to [`NAME_SHOWN`]
/// characters (c2f0b REVIEW-pa2ls L-a; ebab8 11-25 13:37). The window keeps only the first
/// [`OBJECT_HEAD`] characters of a long object: a name put first pushed the fixed words out,
/// and a name written to look like them stood where the real ones should be.
pub fn fixed_then_name(fixed: &[&str], name: &str) -> String {
    fixed_then_cut(fixed, name, NAME_SHOWN)
}

/// An AI-writable word cut to `shown` characters, `…` when it was longer.
pub fn cut_to(word: &str, shown: usize) -> String {
    let mut n: String = word.chars().take(shown).collect();
    if word.chars().count() > shown {
        n.push('…');
    }
    n
}

/// [`fixed_then_name`]'s rule with its own length (ebab8 11-25 14:01, c2f0b's order of
/// SCAN-owner-window-words 3 1 2 5): aibd's fixed words first, an empty one left out, then
/// the AI-writable word cut to `shown`.
pub fn fixed_then_cut(fixed: &[&str], word: &str, shown: usize) -> String {
    let n = cut_to(word, shown);
    let fixed: Vec<&str> = fixed.iter().copied().filter(|f| !f.is_empty()).collect();
    let fixed = fixed.join(" · ");
    format!("{fixed} · {n}")
}

/// One part of a plain sentence: a name, a branch or `owner/name` as aibd already checked it
/// when the ask was made. Read again here so that the sentence can only ever hold this shape.
fn piece(v: &serde_json::Value, key: &str) -> Option<String> {
    let t = v[key].as_str()?;
    let ok = (1..=100).contains(&t.len())
        && t.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'/'));
    ok.then(|| t.to_owned())
}

/// A seat as people call it: the five characters after `seat_`.
fn seat_code(v: &serde_json::Value) -> Option<String> {
    let id = piece(v, "seat_id")?;
    let code: String = id.strip_prefix("seat_")?.chars().take(5).collect();
    (code.len() == 5).then_some(code)
}

/// The window's first line (Andy 11-21 01:44:「最上方 要用真人容易了解的簡易描述」): one
/// fixed sentence per operation, filled only from the ticket's own parameters, each piece a
/// checked shape or a number. None for an operation with no sentence, or when a piece is not
/// its shape: the line below still says everything.
/// A skill save's or revert's window words for what it also does (3e53b PRE-READ r6 L13 and 1):
/// the oldest version dropped, and turning the skill off.
fn after_words(v: &serde_json::Value) -> String {
    let mut s = String::new();
    if let Some(d) = v["drop"].as_u64() {
        s.push_str(&format!(" · 最舊的 v{d} 會刪掉(不能救回)"));
    }
    if v["disables"] == true {
        s.push_str(" · 完成後會停用");
    }
    s
}

/// When a site plan stops holding, in the window: `到 HH:MM(本機時間)` from this computer's
/// clock ([`crate::touch::until_text`]), else the minutes left; never UTC (f163c N1 / L3, 12-02:
/// the page already shows local time).
fn plan_until(expires_at: u64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let left = expires_at.saturating_sub(now);
    let t = crate::touch::until_text(std::time::Duration::from_secs(left));
    if t.len() == 5 && t.as_bytes()[2] == b':' {
        format!("到 {t}(本機時間)")
    } else {
        format!("{} 分鐘後", left.div_ceil(60))
    }
}

pub fn plain_words(operation: &str, params: &[u8]) -> Option<String> {
    let v: serde_json::Value = serde_json::from_slice(params).ok()?;
    let n = |key: &str| v[key].as_u64();
    Some(match operation {
        // r46 ghost seats (afb95 REVIEW-ghost-seats decision 1): the seat and what is unfinished;
        // a batch's count, its match code and the safe seats on it
        crate::ghost_act::OP_REST => {
            let blocks: Vec<String> = v["blocks"]
                .as_array()?
                .iter()
                .map(|b| b.as_str().and_then(crate::ghost::block_words))
                .collect::<Option<_>>()?;
            format!(
                "讓席 {} 先休息(對話留著)。還沒做完:{}",
                seat_code(&v)?,
                blocks.join("、")
            )
        }
        // r46 ghost-end (afb95 REVIEW-r46-ghost-end §4.2, M3): the program's file name, pid,
        // start and seat, all from aibd's own lookup; force says it does not ask first
        crate::ghost_end::OP_END | crate::ghost_end::OP_END_HARD => {
            // whole or not at all: a name is never cut in the window (afb95 M1)
            let exe = v["exe"].as_str().filter(|e| {
                !e.is_empty()
                    && e.chars().count() <= crate::ghost_end::EXE_SHOWN
                    && !e.contains(['/', '\\'])
                    && !e.chars().any(char::is_control)
            })?;
            let at = v["started_at"].as_str().filter(|t| {
                t.len() <= 32
                    && t.bytes().all(|b| {
                        b.is_ascii_digit() || matches!(b, b'-' | b':' | b'T' | b'Z' | b'+' | b'.')
                    })
            });
            let at = at.map_or(String::new(), |t| format!(",{t} 開始"));
            let what = format!(
                "席 {} 留下的程式 {}(pid {}{at})",
                seat_code(&v)?,
                exe,
                n("pid")?
            );
            if operation == crate::ghost_end::OP_END_HARD {
                format!("強制結束{what}。不會先請它自己結束，會直接結束，沒存的東西會不見。只結束這一個，它開的程式不動")
            } else {
                format!("請{what}自己結束。只結束這一個，它開的程式不動")
            }
        }
        crate::ghost_act::OP_REST_ALL => {
            let safe: Vec<String> = v["safe"]
                .as_array()?
                .iter()
                .map(|c| {
                    c.as_str()
                        .filter(|c| c.len() == 5 && c.bytes().all(|b| b.is_ascii_alphanumeric()))
                        .map(str::to_owned)
                })
                .collect::<Option<_>>()?;
            let extra = if safe.is_empty() {
                String::new()
            } else {
                format!("。含安全席 {}", safe.join("、"))
            };
            format!(
                "讓 {} 席先休息(對話留著),對照碼 {}{extra}",
                n("count")?,
                piece(&v, "list_sha")?
            )
        }
        crate::repos::OP_REGISTER => format!("登記這個資料夾當倉:{}", piece(&v, "name")?),
        // A11: a dgrs open with no repo, and a page's restart of a dgrs seat
        crate::repos::OP_OPEN => match v["kind"].as_str() {
            // f163c REVIEW-a11 N2 + pre-8947d325 L1: the persona by its name (a person's words,
            // cleaned as every object is) and its uid, as a name can be changed or copied
            Some("open") => {
                let uid = piece(&v, "persona_uid")?;
                let name = v["persona_name"]
                    .as_str()
                    .map(object_shown)
                    .filter(|n| !n.is_empty());
                format!(
                    "開一個完全權限的席({}),人格 {}",
                    piece(&v, "provider")?,
                    name.map_or_else(|| uid.clone(), |n| format!("{n}({uid})"))
                )
            }
            // afb95 REVIEW-touch-uncounted L1: each act its own sentence, the model it starts on
            // for 換模型; an act not listed has no sentence
            Some("restart") => {
                let (code, provider) = (seat_code(&v)?, piece(&v, "provider")?);
                match v["act"].as_str() {
                    Some("restart") => format!("重開完全權限的席 @{code}({provider})"),
                    Some("model") => format!(
                        "把完全權限的席 @{code}({provider})換成模型 {} 再重開",
                        piece(&v, "model")?
                    ),
                    Some("clear") => format!("清掉完全權限的席 @{code}({provider})的對話再重開"),
                    _ => return None,
                }
            }
            _ => format!(
                "開一個能改程式的席,帶倉 {}({})",
                piece(&v, "repo")?,
                piece(&v, "provider")?
            ),
        },
        crate::persona_edit::OP_SET => crate::persona_edit::plain(&v)?,
        // perf-thermal: how many of aibd's own running sessions; the seats are on the window's
        // object line (resource)
        crate::perf_page::OP_APPLY => format!(
            "降低 {} 個 AIB 自己開的 AI 程式的優先級(只降、不關、不殺)",
            n("n")?
        ),
        // AI 資源規矩 (afb95 REVIEW r4 M3): every name's old → new, from fixed words only
        crate::rules::OP => crate::rules::window_words(&v)?,
        crate::send_back::OP_SEND_BACK => format!(
            "把席 {} 的 {} 個提交、{} 個檔送回 {}",
            seat_code(&v)?,
            n("commits")?,
            n("files")?,
            piece(&v, "repo")?
        ),
        crate::repo_push::OP => format!(
            "把 {} 的分支 {} 推上遠端",
            piece(&v, "repo")?,
            piece(&v, "branch")?
        ),
        crate::pr_open::OP => format!(
            "在 {} 開一張草稿 PR(分支 {} → {})",
            piece(&v, "slug")?,
            piece(&v, "branch")?,
            piece(&v, "base")?
        ),
        crate::test_host_add::OP_ADD | crate::test_host_add::OP_REMOVE => {
            let fp = v["fingerprint"].as_str()?;
            let fp_ok = fp.len() <= 60
                && fp.strip_prefix("SHA256:").is_some_and(|b| {
                    b.bytes()
                        .all(|c| c.is_ascii_alphanumeric() || c == b'+' || c == b'/')
                });
            let at = format!(
                "{}@{} 埠 {}(主機鑰匙 {})",
                piece(&v, "user")?,
                piece(&v, "hostname")?,
                n("port")?,
                fp_ok.then_some(fp)?
            );
            if operation == crate::test_host_add::OP_ADD {
                // 5d33a N1 (REVIEW-addtesthost ee27b561): the line's from= is said too; a line
                // without one, or with one the line writer would refuse, shows no window
                let from = v["line"]
                    .as_str()?
                    .split(",from=\"")
                    .nth(1)?
                    .split('"')
                    .next()
                    .filter(|f| crate::receipt_link::from_ok(f))?;
                format!("讓 aibd 的鑰匙在測試機 {at}只能跑收據,只收從 {from} 連進來的")
            } else {
                format!("從測試機 {at}收回 aibd 的收據鑰匙")
            }
        }
        // B3 slice 2 (13.8 L5): the real address, the host key's fingerprint, and for a handover
        // the partner key's fingerprint and the line's from=; a piece not its shape: no sentence
        crate::managed_host_web::OP_ADD | crate::managed_host_web::OP_REMOVE => {
            let fp_of = |k: &str| {
                v[k].as_str().filter(|fp| {
                    fp.len() <= 60
                        && fp.strip_prefix("SHA256:").is_some_and(|b| {
                            !b.is_empty()
                                && b.bytes()
                                    .all(|c| c.is_ascii_alphanumeric() || c == b'+' || c == b'/')
                        })
                })
            };
            let at = format!(
                "{}({}@{} 埠 {},主機鑰匙 {})",
                piece(&v, "name")?,
                piece(&v, "user")?,
                piece(&v, "hostname")?,
                n("port")?,
                fp_of("fingerprint")?
            );
            if operation == crate::managed_host_web::OP_ADD {
                let line = v["line"].as_str()?;
                if !crate::managed_test::valid_partner_line(line) {
                    return None;
                }
                let from = line.split("from=\"").nth(1)?.split('"').next()?;
                format!(
                    "把夥伴用的測試機 {at}交給 AI 夥伴管:夥伴能在那台跑任何指令(不是唯讀),夥伴鑰匙 {},只收從 {from} 連進來的",
                    fp_of("partner_fingerprint")?
                )
            } else {
                format!("從夥伴用的測試機 {at}收回 AI 夥伴的鑰匙")
            }
        }
        // B3 slice 3: every host the seat may run on, each its address and host key; and that
        // this yes is the only one (3e53b 11-29 14:40: host_exec asks nothing more, command by
        // command, and the window did not say so; the owner thought it did)
        crate::managed_host_web::OP_OPEN_HOST => {
            let hs = v["hosts"].as_array().filter(|h| !h.is_empty())?;
            let mut each = Vec::new();
            for h in hs {
                let fp = h["fingerprint"].as_str().filter(|fp| {
                    fp.len() <= 60
                        && fp.strip_prefix("SHA256:").is_some_and(|b| {
                            !b.is_empty()
                                && b.bytes()
                                    .all(|c| c.is_ascii_alphanumeric() || c == b'+' || c == b'/')
                        })
                })?;
                each.push(format!(
                    "{}({}@{} 埠 {},主機鑰匙 {fp})",
                    piece(h, "name")?,
                    piece(h, "user")?,
                    piece(h, "addr")?,
                    h["port"].as_u64()?
                ));
            }
            let who = format!(
                "({},人格 {})",
                piece(&v, "provider")?,
                piece(&v, "persona_uid")?
            );
            let head = match (v["kind"].as_str(), v["act"].as_str()) {
                (Some("open_host") | None, None) => format!("開一位管夥伴用測試機的 AI 夥伴{who}"),
                // c2f0b DESIGN-host-reopen-owner r1: which seat and which act, as the page said
                (Some("reopen_host"), Some(act)) => {
                    let code = seat_code(&v)?;
                    match act {
                        // only claude is started again on its conversation (revive::rejoin);
                        // codex, grok, copilot and agy have a new one
                        "restart" if v["provider"] == "claude" => {
                            format!("重開管夥伴用測試機的 AI 夥伴 @{code}{who},接著原本的對話")
                        }
                        "restart" => format!(
                            "重開管夥伴用測試機的 AI 夥伴 @{code}{who},會是新對話、不記得前面說過的"
                        ),
                        "clear" => {
                            format!("清掉管夥伴用測試機的 AI 夥伴 @{code}{who}的對話,用新對話重開")
                        }
                        "model" => {
                            let m = v["model"].as_str().filter(|m| {
                                (1..=100).contains(&m.len())
                                    && m.bytes().all(|b| {
                                        b.is_ascii_alphanumeric()
                                            || matches!(b, b'.' | b'_' | b'-' | b'/' | b':' | b'~')
                                    })
                            })?;
                            // the same words as 再啟動: only claude goes on with its conversation
                            let memory = match v["provider"].as_str() {
                                Some("claude") => "",
                                _ => ",會是新對話、不記得前面說過的",
                            };
                            format!(
                                "把管夥伴用測試機的 AI 夥伴 @{code}{who}換成型號 {m} 再開{memory}"
                            )
                        }
                        _ => return None,
                    }
                }
                _ => return None,
            };
            format!(
                "{head}:它能在這 {} 台跑任何指令,之後不會再逐條問你:{}",
                each.len(),
                each.join("、")
            )
        }
        // a managed server by hand (6770f 11-28; 3e53b 22:00 conditions 1 and 5): what is done
        // first, then where and the whole fingerprint, then what the key's source is worth
        crate::managed_server::OP_ADD => {
            let fp = v["fingerprint"].as_str().filter(|fp| {
                fp.len() <= 60
                    && fp.strip_prefix("SHA256:").is_some_and(|b| {
                        !b.is_empty()
                            && b.bytes()
                                .all(|c| c.is_ascii_alphanumeric() || c == b'+' || c == b'/')
                    })
            })?;
            let note = if v["key_known"].as_bool()? {
                crate::managed_server::KNOWN_NOTE
            } else {
                crate::managed_server::UNKNOWN_NOTE
            };
            let from = if v["from_locked"] == false {
                format!("。{}", crate::managed_server::FROM_NOTE)
            } else {
                String::new()
            };
            format!(
                "{}:主機 {}({}@{} 埠 {},主機鑰匙 {fp})。{note}{from}",
                crate::managed_server::DOES,
                piece(&v, "name")?,
                piece(&v, "user")?,
                piece(&v, "hostname")?,
                n("port")?,
            )
        }
        // 「＋ 加入 Ez2 主機」(IFACE-ez2-host-card): what is done, then the certificate's own words
        // (customer, role, serial code, expiry as a date, signing CA) — never its text
        // 「啟用本人驗證」(Andy 12-01 21:2x): only what is made; nothing in the window comes from
        // the request but the fixed kind
        crate::owner_key_web::OP => {
            if v["kind"] != "owner_key_init" || v.as_object().is_none_or(|o| o.len() != 1) {
                return None;
            }
            crate::owner_key_web::DOES.to_owned()
        }
        // G3: what the gate's plan does, to which site, for which customer, and until when the
        // plan holds; every value is the gate's (site_op_sign::window_params), cleaned here
        crate::site_op_web::OP => {
            let domain = piece(&v, "domain")?;
            let tenant = piece(&v, "tenant")?;
            let plan = piece(&v, "plan")?;
            let until = plan_until(n("expires_at")?);
            let short = plan.get(..12)?;
            match v["action"].as_str()? {
                // 6770f r0 1.3: a root with www says where www goes (www_mode is signed)
                "create" if v["www_mode"] == "with_www" => format!(
                    "Ez2:新增 {domain}(www.{domain} 轉到這裡;客戶 {tenant};計畫 {short},{until}作廢)"
                ),
                "create" => format!(
                    "Ez2:新增 {domain}(客戶 {tenant};計畫 {short},{until}作廢)"
                ),
                "golive" => format!(
                    "Ez2:讓 {domain} 上線、對外公開(站碼 {};客戶 {tenant};計畫 {short},{until}作廢)",
                    piece(&v, "target")?,
                ),
                "archive" => format!(
                    "Ez2:停機並封存 {domain}(站碼 {};客戶 {tenant};封存留 {} 天;計畫 {short},{until}作廢)",
                    piece(&v, "target")?,
                    n("retention_days")?,
                ),
                "remove" => format!(
                    "Ez2:永久刪除 {domain}(站碼 {};客戶 {tenant};網站內容、資料庫、封存檔、DNS 記錄與外掛授權一起移除,按下立即執行、不可還原;計畫 {short},{until}作廢)",
                    piece(&v, "target")?,
                ),
                _ => return None,
            }
        }
        // the login card: the site and the login aibd checked, the site's display name last
        crate::site_login::OP => crate::site_login::plain_words(&v)?,
        crate::site_bind::OP_OPEN => {
            let domain = v["domain"]
                .as_str()
                .filter(|d| crate::ez2_host::domain_ok(d))?;
            format!(
                "讓一位 AI({})管理 {domain}(客戶 {}):可以看這個站的狀態與紀錄、清快取。之後沒有變更就不用再按;換角色也不用。把程式推上網站或復原，每次都要你另外准許",
                piece(&v, "provider")?,
                piece(&v, "customer")?,
            )
        }
        crate::site_seat::OP_WINDOW => {
            let until = v["until"].as_u64()?;
            let left = until.checked_sub(crate::site_seat::now())?;
            if left == 0 || left > crate::site_seat::WINDOW_MAX_SECS {
                return None;
            }
            let domain = v["domain"]
                .as_str()
                .filter(|d| crate::ez2_host::domain_ok(d))?;
            format!(
                "讓管理網站席 {} 在接下來約 {} 分鐘內，可以把程式推到網站 {domain}、或退回推過的版本(每次推送仍會通知你，頁面可提前結束)",
                piece(&v, "seat")?,
                left.div_ceil(60),
            )
        }
        crate::ssh_key_page::OP_REMOVE => {
            let fp = v["fingerprint"]
                .as_str()
                .filter(|f| crate::ssh_key_page::fingerprint_ok(f))?;
            let site = v["site"]
                .as_str()
                .filter(|s| aib_cloud::site::valid_code(s))?;
            format!(
                "從網站 {site} 撤銷這把 SSH 金鑰:{fp}。撤銷後這把就連不進來,原本連著的連線也會斷開"
            )
        }
        crate::ez2_host::OP_ADD => {
            let ca = v["ca_fingerprint"].as_str().filter(|fp| {
                fp.len() <= 60
                    && fp.strip_prefix("SHA256:").is_some_and(|b| {
                        !b.is_empty()
                            && b.bytes()
                                .all(|c| c.is_ascii_alphanumeric() || c == b'+' || c == b'/')
                    })
            })?;
            let code = piece(&v, "code")?;
            if code.len() != 8 || !code.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            let until = crate::ez2_host::date_of(v["expires_at"].as_u64()?);
            format!(
                "{}:客戶 {} 的 Ez2 主機 #{code},角色 {},憑證到 {until}(UTC)為止,簽發 CA {ca}",
                crate::ez2_host::DOES,
                piece(&v, "customer")?,
                piece(&v, "role")?,
            )
        }
        // B4 (IFACE-site-first r1; 3e53b 22:1x M1 / L1): what is done, the container and its
        // whole fingerprint beside the note that an AI can change the receipt, the server it is
        // reached through, the site and the sheet, the checks as the receipt's own words
        crate::site_register::OP => {
            let fp = |k: &str| {
                v[k].as_str()
                    .filter(|fp| {
                        fp.len() <= 60
                            && fp.strip_prefix("SHA256:").is_some_and(|b| {
                                !b.is_empty()
                                    && b.bytes().all(|c| {
                                        c.is_ascii_alphanumeric() || c == b'+' || c == b'/'
                                    })
                            })
                    })
                    .map(str::to_owned)
            };
            let addr = |k: &str| {
                v[k].as_str()
                    .filter(|a| a.parse::<std::net::IpAddr>().is_ok())
                    .map(str::to_owned)
            };
            let checks = &v["checks"];
            let all = ["unprivileged", "no_host_mount", "limits", "isolated"]
                .iter()
                .all(|k| checks[*k] == true);
            if !all
                || v["hop_user"] != crate::site_receipt::HOP_USER
                || v["tenant"] != crate::site_receipt::TENANT
            {
                return None;
            }
            format!(
                "{}:容器 {}({}@{} 埠 {},主機鑰匙 {})。{}。經主機 {}({},主機鑰匙 {})用 {} 跳過去。站 {}(租戶 {};{})。簽核單 {}(SHA256 {})。容器條件(非特權、無宿主掛載、資源上限、網路隔離)是{}",
                crate::site_register::DOES,
                piece(&v, "name")?,
                piece(&v, "user")?,
                addr("addr")?,
                n("port")?,
                fp("fingerprint")?,
                crate::site_receipt::KEY_NOTE,
                piece(&v, "via_name")?,
                addr("via_addr")?,
                fp("via_fingerprint")?,
                crate::site_receipt::HOP_USER,
                piece(&v, "domain")?,
                crate::site_receipt::TENANT,
                crate::site_register::SITE_NOTE,
                piece(&v, "sign")?,
                piece(&v, "sign_sha256")?,
                crate::site_receipt::CHECKS_NOTE,
            )
        }
        crate::seat_trust::OP => {
            format!("讓席 {} 受信任 {} 小時", seat_code(&v)?, n("hours")?)
        }
        crate::seat_move::OP => format!(
            "把舊席 {} 搬進網頁席 {},寄它的信改送網頁席",
            piece(&v, "old_code").filter(|c| aib_store::seat_moves::code_ok(c))?,
            seat_code(&v)?
        ),
        crate::seat_rank::OP => {
            let rank = || v["rank"].as_str().and_then(crate::seat_rank::rank_words);
            match v["what"].as_str()? {
                "role" => format!("把角色 {} 的權級設為{}", piece(&v, "role_uid")?, rank()?),
                "grant" => format!(
                    "給席 {} 角色 {} 的權級",
                    seat_code(&v)?,
                    piece(&v, "role_uid")?
                ),
                "revoke" => format!(
                    "收回席 {} 角色 {} 的權級",
                    seat_code(&v)?,
                    piece(&v, "role_uid")?
                ),
                "perm" if v["act"].as_str() == Some(aib_store::ranks::URGENT) => {
                    format!("標急最低要{}", rank()?)
                }
                _ => return None,
            }
        }
        crate::gh_token::OP => format!(
            "把 GitHub 權杖存進這台,給 {} 推分支與開 PR 用",
            piece(&v, "slug")?
        ),
        crate::bot::connect::OP => format!(
            "把 {} 的 API 金鑰存進這台,只給 aibd 送信用",
            piece(&v, "bot")?
        ),
        // batch 5: the key goes wherever the address points, so the window names its host
        crate::bot::connect::OP_API => format!(
            "把 {} 的 API 網址改到 {}(之後金鑰會送到這裡)",
            piece(&v, "bot")?,
            piece(&v, "host")?
        ),
        // W-10: only the fixed names of the programs written; their paths are the object line
        crate::session_policy_setup::OP => format!(
            "允許 AIB 在這台開:{}",
            crate::session_policy_setup::brands_of(&v)?
        ),
        crate::provider_login::OP => {
            format!("重新登入 {}(接著在瀏覽器授權)", piece(&v, "provider")?)
        }
        // 3e53b PRE-READ-skill-manage r1 1a: what is done, the name, the text's first 8, and
        // that every AI follows it; the page shows the same 8
        crate::skills_page::OP_SAVE => {
            let what = if v["new"] == true {
                "新增技能"
            } else {
                "改寫技能"
            };
            // 3e53b OPINION-itemcard: the description is read by every seat
            format!(
                "{what} {}(所有 AI 都會照這份指令做)· 所有席都會讀到這段說明 · 內文 {}{}",
                piece(&v, "name")?,
                piece(&v, "sha8")?,
                after_words(&v)
            )
        }
        crate::skills_page::OP_REVERT => format!(
            "回退技能 {} v{}→v{}(所有 AI 都會照這份指令做)· 內文 {}{}",
            piece(&v, "name")?,
            v["from_v"].as_u64()?,
            v["v"].as_u64()?,
            piece(&v, "sha8")?,
            after_words(&v)
        ),
        // Andy 09:3x: an item's own icon shown; the window names the item, the drawing's 8 and
        // its size (3e53b r5 L11)
        crate::item_icons::OP => format!(
            "顯示 {} {} 自帶的圖示(只當圖片顯示)· 圖示 {} · {} 位元組",
            piece(&v, "kind")?,
            piece(&v, "id")?,
            piece(&v, "sha8")?,
            n("bytes")?
        ),
        crate::skills_page::OP_VERSION_DELETE => format!(
            "刪除技能 {} 的版本 v{}(刪了不能救回)· 內文 {}",
            piece(&v, "name")?,
            v["v"].as_u64()?,
            piece(&v, "sha8")?
        ),
        crate::skills_page::OP_TOGGLE => {
            let (name, s8) = (piece(&v, "name")?, piece(&v, "sha8")?);
            if v["on"] == true {
                format!("啟用技能 {name}(Claude 會照這份指令做)· 內文 {s8}")
            } else {
                format!("關閉技能 {name}(Claude 不再讀它)· 內文 {s8}")
            }
        }
        crate::skills_page::OP_DELETE => format!(
            "刪除技能 {}(搬到垃圾桶、拿掉 Claude 的連結,連同 {} 個版本)· 內文 {}",
            piece(&v, "name")?,
            v["versions"].as_u64().unwrap_or(0),
            piece(&v, "sha8")?
        ),
        // D7a: the reason the owner typed is in the window's resource line (free text)
        crate::drive_switch::OP if v["to"] == "on" => {
            "打開自動推進派工:aibd 照自動推進的計畫寄派工給網頁席".to_owned()
        }
        // the window's resource line says until when, what is let go and what stays
        crate::talk_limit::OP if v["level"] == "unlimited" => {
            "AI 互傳全不設限 7 天:AI 之間的封數、來回都不擋,用量會增加".to_owned()
        }
        // stack10: a run's parameters are the plan (its groups), an undo's are {batch_id}; the
        // same operation for both, so the top line says which
        crate::merge_acts::OP_PERSONA | crate::merge_acts::OP_BRAIN => {
            let what = if operation == crate::merge_acts::OP_PERSONA {
                "人格"
            } else {
                "第二大腦"
            };
            if v.get("batch_id").is_some() {
                format!("復原一次{what}合併")
            } else {
                let groups = v["groups"].as_array()?.len();
                format!("合併 {groups} 組相似的{what}")
            }
        }
        // disk-clean: how many and how much on top; the window's object line is the paths
        crate::disk_clean::OP_APPLY => format!(
            "清理空間:{} 條、共 {} 搬進垃圾桶(7 天後才真的刪)",
            n("count")?,
            crate::disk_clean::mb(n("bytes")?)
        ),
        crate::disk_clean_red::OP_APPLY_RED => format!(
            "紅色刪除 {} 項個人資料、共 {} 搬進垃圾桶(7 天後才真的刪)",
            n("count")?,
            crate::disk_clean::mb(n("bytes")?)
        ),
        _ => return None,
    })
}

/// The fingerprint window's words (DESIGN-touch-words-7b81e-1121 r1; Andy 11-21 01:23, 01:44):
/// on top one plain sentence ([`plain_words`], or the operation's name) and until when; below
/// it what the window always said (the operation, the object, the ticket, the parameters'
/// hash). `until` is aibd's own clock ([`until_words`]); only the object carries free words of
/// the request, and [`object_shown`] keeps it from saying anything of the window's own.
///
/// r2 (3e53b 11-23, ORDER-touchhud-ebab8-3e53b-1123 第 2 項; Andy 「1+2 都可以」): one thing a
/// line, always [`WINDOW_LINES`] lines, in the order the page card uses:
/// 1. what is done ([`top_words`])
/// 2. `對象:` the object ([`object_shown`]: the only line ever cut, start and end kept)
/// 3. `對照碼 XXXX · 請在 … 前按,過了這張就作廢`, then `· <Hold::words>` when
///    `grants::hold_in` gives the operation a hold (never from the request's own words; f163c M1)
/// 4. `單號 …|參數 …|<operation>`
///
/// No line but the second carries words of the request, and none of them can hold a line
/// break ([`aib_approve::text::is_bad_char`]).
pub fn window_text(ask: &Ask, ticket: &str, until: &str) -> String {
    let p = params_sha256(&ask.params);
    // how long a yes opens something: only what grants::hold_in allows for this operation, in
    // its own words (f163c REVIEW-touchhud M1; c2f0b 11-23 06:07); a hold it refuses has no
    // window at all (Owner::ask is Unavailable), and nothing else of the request says a time
    let hold = crate::grants::hold_in(ask.operation, &ask.params)
        .ok()
        .flatten();
    format!(
        "{}\n對象:{}\n{}\n單號 {}|參數 {}|{}",
        top_words(ask),
        object_shown(&ask.resource),
        code_line(ticket, until, hold),
        ticket,
        &p[..12],
        ask.operation,
    )
}

/// The window's third line: the code, until when, and how long a yes opens it (only what
/// [`crate::grants::hold_in`] gave, in its own words). One sentence for every system window,
/// a single ask's and a batch's (08de5 B1), so the person learns one.
pub fn code_line(ticket: &str, until: &str, hold: Option<crate::grants::Hold>) -> String {
    let hold = hold
        .map(|h| format!(" · {}", h.words()))
        .unwrap_or_default();
    format!(
        "對照碼 {} · {until},過了這張就作廢{hold}",
        pair_code(ticket)
    )
}

/// The lines [`window_text`] always has.
pub const WINDOW_LINES: usize = 4;

/// The window's first words: the plain sentence, or the operation's name when it has none.
pub fn top_words(ask: &Ask) -> String {
    // how long it stays open is not here: the system window's third line says it, from
    // grants::hold_in (f163c REVIEW-touchhud M1: one place only). The hold
    // is still in the parameters the owner approves (their sha), so another hold is refused.
    plain_words(ask.operation, &ask.params)
        .unwrap_or_else(|| action_words(ask.operation).to_owned())
}

/// Four characters of the ticket's hash, shown by the system's window and by the page's card
/// (5d33a PREREAD-touchcountdown L1): the person presses only when the two agree.
/// The ticket is aibd's own random word; nothing of the request reaches it.
pub fn pair_code(ticket: &str) -> String {
    params_sha256(ticket.as_bytes())[..4].to_ascii_uppercase()
}

/// 「請在 01:23:44 前按」 for a ticket that expires at the unix second `expires_at`; the
/// seconds it lives when the machine's clock cannot be read as a time of day.
pub fn until_words(expires_at: u64) -> String {
    match crate::touch::clock_text(expires_at) {
        Some(t) => format!("請在 {t} 前按"),
        None => format!("請在 {TICKET_SECS} 秒內按"),
    }
}

/// The operations whose caller resends with the ticket and checks it with [`approved_for`]
/// (a63, Andy 11-20): registering a repo, opening a dgrs seat on one, trusting a seat, pushing
/// a branch, opening a pull request, sending a seat's work back to its repo. Every other page
/// ask stays [`UNAVAILABLE`] until its caller uses the ticket, so no window is raised for
/// nothing.
///
/// Also one receipt going to one test machine (`receipt.run`, asked by aibd's own runner).
///
/// One line an operation, each slice adding its own (0eed7 a82 on 936759b065, 519d0 11-21:
/// `repo.send_back` was merged without its line and every send back answered
/// `owner_check_unavailable`). `every_operation_constant_is_wired` reads the source: an
/// `operation: SOME_CONSTANT` anywhere in aibd that is not listed here fails it.
/// Whether an operation can ask for a fingerprint when there is nothing to do
/// (AUDIT-empty-finger-f163c-1128 §五 2): every [`WIRED`] operation is in [`IDLE`], so a new one
/// is written down with an answer (`every_wired_operation_says_whether_it_can_ask_for_nothing`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Idle {
    /// Nothing to do is found before the ask: 200 `{nothing:true}` (or `already` / `unchanged`).
    Checked,
    /// Every press changes something (adds, moves, takes away what is named).
    Changes,
    /// Not read yet (AUDIT §四, or a fix not made yet: §一 §二 numbers in the comment).
    Unaudited,
}

/// [`Idle`] of each [`WIRED`] operation.
pub const IDLE: &[(&str, Idle)] = &[
    (crate::repos::OP_REGISTER, Idle::Unaudited),
    (crate::repos::OP_OPEN, Idle::Unaudited),
    (crate::seat_trust::OP, Idle::Checked),
    (crate::seat_move::OP, Idle::Unaudited),
    (crate::seat_rank::OP, Idle::Unaudited),
    // AUDIT #3
    (crate::repo_push::OP, Idle::Unaudited),
    // AUDIT #4
    (crate::pr_open::OP, Idle::Unaudited),
    (crate::send_back::OP_SEND_BACK, Idle::Checked),
    (crate::gh_token::OP, Idle::Unaudited),
    (crate::bot::connect::OP, Idle::Unaudited),
    (crate::bot::connect::OP_API, Idle::Unaudited),
    (crate::seat_tick::OP_SET, Idle::Unaudited),
    // AUDIT #9
    (crate::seat_tick::OP_RESUME, Idle::Unaudited),
    // r46 ghost seats: a seat not running, an empty batch ⇒ nothing, before any window
    (crate::ghost_act::OP_REST, Idle::Checked),
    (crate::ghost_act::OP_REST_ALL, Idle::Checked),
    // a program not in the left list now ⇒ 409 changed, before any window
    (crate::ghost_end::OP_END, Idle::Checked),
    (crate::ghost_end::OP_END_HARD, Idle::Checked),
    (crate::provider_login::OP, Idle::Unaudited),
    (crate::session_policy_setup::OP, Idle::Unaudited),
    // every program found named already ⇒ policy_nothing_new before the ask
    (crate::session_policy_add::OP, Idle::Checked),
    (crate::merge_acts::OP_PERSONA, Idle::Unaudited),
    (crate::merge_acts::OP_BRAIN, Idle::Unaudited),
    // AUDIT #10
    (crate::drive_switch::OP, Idle::Unaudited),
    // pressed again while it holds, it holds seven days from now
    (crate::talk_limit::OP, Idle::Changes),
    (crate::receipt_runner::OP, Idle::Unaudited),
    (crate::test_host_add::OP_ADD, Idle::Unaudited),
    (crate::test_host_add::OP_REMOVE, Idle::Unaudited),
    // a machine already handed over is host_name_taken before the ask
    (crate::managed_host_web::OP_ADD, Idle::Checked),
    // a row not there is host_unknown before the ask; each press takes the line away
    (crate::managed_host_web::OP_REMOVE, Idle::Changes),
    // a name already listed is host_name_taken before the ask
    (crate::managed_server::OP_ADD, Idle::Checked),
    (crate::ez2_host::OP_ADD, Idle::Checked),
    // a customer that has its key answers its fingerprint before the ask; no sealer: 501 first
    (crate::ez2_host::OP_KEY_NEW, Idle::Checked),
    // 管理網站 seat: every push / undo changes the site; every link is a new one
    (crate::site_seat::OP_WINDOW, Idle::Changes),
    // the host answers key_unknown for a key it does not hold
    (crate::ssh_key_page::OP_REMOVE, Idle::Changes),
    (crate::site_bind::OP_OPEN, Idle::Changes),
    // a key already there is owner_key_exists before the ask
    (crate::owner_key_web::OP, Idle::Checked),
    // a container already registered is site_registered / host_name_taken before the ask
    (crate::site_register::OP, Idle::Checked),
    // every press opens a seat
    (crate::managed_host_web::OP_OPEN_HOST, Idle::Changes),
    (crate::net_card::OP_PRIVATE, Idle::Unaudited),
    (crate::net_card::OP_LOCAL_SELF, Idle::Unaudited),
    (crate::net_card::OP_NET_ALLOW_ALWAYS, Idle::Unaudited),
    (crate::persona_edit::OP_SET, Idle::Unaudited),
    (crate::perm_tpl::OP, Idle::Unaudited),
    (crate::perm_apply::OP_OPEN, Idle::Unaudited),
    (crate::perm_apply::OP_APPLY, Idle::Checked),
    // unchanged is answered before the ask (perm_switch::act)
    (crate::perm_switch::OP, Idle::Checked),
    (crate::perm_raise_do::OP, Idle::Checked),
    // the same library again, or no row to clear: the status before any ask
    (crate::brain_lib::OP_SET, Idle::Checked),
    (crate::persona_propose::OP_WRITE_BACK, Idle::Unaudited),
    // AUDIT #1 (c2f0b 11-28)
    (crate::skills_page::OP_SAVE, Idle::Checked),
    // AUDIT #6 (c2f0b 11-28)
    (crate::skills_page::OP_TOGGLE, Idle::Checked),
    (crate::skills_page::OP_DELETE, Idle::Changes),
    // the current version is refused before the ask
    (crate::skills_page::OP_REVERT, Idle::Checked),
    (crate::skills_page::OP_VERSION_DELETE, Idle::Changes),
    // AUDIT #8 (c2f0b 11-28)
    (crate::perf_page::OP_APPLY, Idle::Checked),
    // no change ⇒ answered before the ask (rules::page_act)
    (crate::rules::OP, Idle::Checked),
    // said already ⇒ nothing asked
    (crate::item_icons::OP, Idle::Checked),
    // AUDIT #7
    (crate::disk_clean::OP_APPLY, Idle::Unaudited),
    // AUDIT #2
    (crate::disk_clean::OP_EMPTY, Idle::Unaudited),
    (crate::disk_clean_red::OP_APPLY_RED, Idle::Unaudited),
    (crate::account_relay::OP_ADD, Idle::Changes),
    (crate::account_relay::OP_REMOVE, Idle::Changes),
    // AUDIT #5
    (crate::account_relay::OP_ORDER, Idle::Unaudited),
    // tighter or unchanged is done before any ask (account_relay::key_cap_loosens)
    (crate::account_relay::OP_KEY_CAP, Idle::Checked),
    // the same brand, a brand not ready or not logged in, and every other refusal before the ask
    (crate::seat_brand::OP, Idle::Checked),
    // a folder already logged out is logged_out_already before the ask
    (crate::account_relay::OP_LOGOUT, Idle::Checked),
    // the account first already is in_use_already before the ask
    (crate::account_relay::OP_USE, Idle::Checked),
    // the seat's own one already is pinned_already before the ask
    (crate::account_relay::OP_PIN, Idle::Checked),
    // the same limit already is limits_unchanged before the ask
    (crate::host_limits::OP_AUTO_CLEAN, Idle::Checked),
    // every press is a new plan the gate made; a plan used once or past its time is refused
    // before the ask (site_op_plan_unknown)
    (crate::site_op_web::OP, Idle::Changes),
    // each 對 adds a verdict on the item's latest done ticket; the window binds that ticket
    (crate::dev_flow_api::OP_ACCEPT, Idle::Changes),
    // each 確認 locks the draft whose whole hash the window binds; a later version is a new ask
    (crate::dev_flow_talk::OP_DRAFT_CONFIRM, Idle::Changes),
    // each accept writes one task from its proposal; the window binds its rev and estimate
    (crate::dev_flow_api::OP_TASK_ACCEPT, Idle::Changes),
    // each 確認 locks the 怎麼試 whose whole hash the window binds; a locked one is refused before
    // the ask (how_to_test_locked)
    (crate::dev_flow_split::OP_TESTS_CONFIRM, Idle::Checked),
    // each 退回 makes a new commit; the window binds the list made again on the resend
    (crate::dev_flow_rollback::OP_ROLLBACK, Idle::Changes),
    (crate::dev_flow_rollback::OP_ROLLBACK_UNDO, Idle::Changes),
    // a member sent, a text that would not go (scan, changed text, the limit) and a council
    // over are refused before the ask
    (crate::dev_flow_council::OP_SEND, Idle::Checked),
    // every press makes a new token and a new plan; a used one is login_given before any ask
    (crate::site_login::OP, Idle::Changes),
];

/// DECISION-touch-uncounted-andy-5b560-1209 (Andy 12-09 11:07「依你建議」; afb95
/// NOTE-touch-uncounted-S1S4 r1): the page acts whose window does not count against the 3 in 10
/// minutes / 6 an hour; each still raises its window, one at a time, cooled after a no, and all
/// of them together are capped (`pairing::UNCOUNTED_SHORT_MAX`). Only as [`uncounted`] reads
/// each: a skill turned off, not on; a dgrs or host seat started again, not opened. Re-confirm
/// is not here: pairing never counted it (`Pairing::reconfirm`). An operation added to
/// [`WIRED`] later counts unless it is put here.
pub const UNCOUNTED: &[&str] = &[
    crate::provider_login::OP,             // 重新登入 (provider.login)
    crate::skills_page::OP_TOGGLE,         // skill.toggle, off only
    crate::perf_page::OP_APPLY,            // perf.apply
    crate::repos::OP_OPEN,                 // seat.open_dgrs, kind restart only
    crate::managed_host_web::OP_OPEN_HOST, // seat.open_host, kind reopen_host only
];

/// Whether `ask`'s window does not count ([`UNCOUNTED`]). Asked from a page only (S1: a hint,
/// not the guard; the guard is the window's words and the cap): `by` is `page:…`.
pub fn uncounted(ask: &Ask) -> bool {
    if !UNCOUNTED.contains(&ask.operation) || !ask.by.starts_with("page:") {
        return false;
    }
    let p: serde_json::Value = serde_json::from_slice(&ask.params).unwrap_or_default();
    let kind = p.get("kind").and_then(serde_json::Value::as_str);
    match ask.operation {
        crate::provider_login::OP => true,
        crate::perf_page::OP_APPLY => true,
        // turning one on puts its text at the top of every seat's every talk (afb95 範圍 1)
        crate::skills_page::OP_TOGGLE => p.get("on") == Some(&serde_json::Value::Bool(false)),
        // 重開 / 換模型 / 清對話 of a dgrs seat (repos::restart_ask), not its first open
        crate::repos::OP_OPEN => kind == Some("restart"),
        crate::managed_host_web::OP_OPEN_HOST => kind == Some("reopen_host"),
        _ => false,
    }
}

pub const WIRED: &[&str] = &[
    crate::repos::OP_REGISTER,
    crate::repos::OP_OPEN,
    crate::seat_trust::OP, // seat.trust
    crate::seat_move::OP,  // seat.move (G5 信橋, 5d33a PREREAD-g5-bridge M1)
    crate::seat_rank::OP,  // rank.set (誰能標急, 5d33a PREREAD-inboxaibd F r2)
    crate::repo_push::OP,
    crate::pr_open::OP,
    crate::send_back::OP_SEND_BACK, // repo.send_back (0eed7 a82)
    crate::gh_token::OP,            // repo.gh_token_set (DESIGN-gh-token-card)
    crate::bot::connect::OP,        // bot.key_set (shared bot core plan §7, batch 4)
    crate::bot::connect::OP_API,    // bot.api_set (batch 5: an API bot's new address)
    crate::seat_tick::OP_SET,
    crate::seat_tick::OP_RESUME,
    crate::ghost_act::OP_REST,
    crate::ghost_act::OP_REST_ALL,
    crate::ghost_end::OP_END,
    crate::ghost_end::OP_END_HARD,
    crate::provider_login::OP, // provider.login (重新登入)
    // session_policy.init (W-10: no hold, a fresh check each time)
    crate::session_policy_setup::OP,
    // 補登: programs a look finds appended to a policy file already there (08de5 DESIGN-session-policy-add r1)
    crate::session_policy_add::OP,
    crate::merge_acts::OP_PERSONA,
    crate::merge_acts::OP_BRAIN,
    crate::drive_switch::OP,
    crate::talk_limit::OP, // talk.unlimited (DESIGN-talk-open-18992-1219-r2), counted
    // one receipt going to one test machine: asked by aibd's own runner, which checks the
    // ticket itself before anything is sent (receipt_runner::TouchOwner)
    crate::receipt_runner::OP,
    // aibd's line written to / taken from a test machine through the owner's login, with the
    // real address and host key in the window (DESIGN-add-test-host-b4297-1121, 5d33a B1 L1)
    crate::test_host_add::OP_ADD,
    crate::test_host_add::OP_REMOVE,
    // the partner's line written to / taken from a test machine through the owner's login, the
    // window showing the real address, both fingerprints and the line (B3 slice 2, 13.8 L5 L6)
    crate::managed_host_web::OP_ADD,
    crate::managed_host_web::OP_REMOVE,
    // a managed server registered by hand for the reach check only (6770f 11-28, ebab8 21:56)
    crate::managed_server::OP_ADD,
    crate::ez2_host::OP_ADD,
    // a customer's own Ez2 host key, sealed (PLAN-onekey-per-customer §5)
    crate::ez2_host::OP_KEY_NEW,
    // 管理網站 seat (DESIGN-jn-siteseat-08de5-1202 r2): the owner's push window for one seat and site
    crate::site_seat::OP_WINDOW,
    crate::site_bind::OP_OPEN,
    // one key taken off one site through the customer entry, the whole fingerprint in the window
    // (customer SSH P4 API r2)
    crate::ssh_key_page::OP_REMOVE,
    // this computer's owner key made from the built-in page (Andy 12-01 21:2x; ebab8 21:30)
    crate::owner_key_web::OP,
    // the signed open-a-site sheet's test container registered, every piece of its receipt and
    // server row in the window (B4, IFACE-site-first r1; 3e53b M1 / L1)
    crate::site_register::OP,
    // a host seat opened with its test containers, every one in the window (B3 slice 3)
    crate::managed_host_web::OP_OPEN_HOST,
    // a seat's held connection, answered on the network card (IFACE-netcard r1, 3e53b)
    crate::net_card::OP_PRIVATE,
    crate::net_card::OP_LOCAL_SELF,
    crate::net_card::OP_NET_ALLOW_ALWAYS,
    // A1: a persona card's sections changed from the built-in page (DESIGN-a1-edit-archive)
    crate::persona_edit::OP_SET,
    // aibd §7: a permission template change that turns an item on or raises the base
    crate::perm_tpl::OP,
    crate::perm_apply::OP_OPEN,
    crate::perm_apply::OP_APPLY,
    // r41 perm.switch: a seat's switches raised (a higher mode or an item turned on)
    crate::perm_switch::OP,
    crate::perm_raise_do::OP, // seat.perm_raise (DESIGN-perm-four-18992-1219-r4), counted
    // r41 #13 aib-brain-lib: the second-brain library set, made or back to the default
    crate::brain_lib::OP_SET,
    // a seat's proposal written back to its persona card (S2-2 part 2; DECISION 第十六節 short
    // window: name, lines added / removed, matching code — the whole text on the page card)
    crate::persona_propose::OP_WRITE_BACK,
    // Skill 分頁: a skill written, turned on / off for Claude, moved to the bin; each binds the
    // name and the text's SHA-256 (DESIGN-skill-manage-ebab8-1127 r1, 3e53b PRE-READ r1 1a–1d)
    crate::skills_page::OP_SAVE,
    crate::skills_page::OP_TOGGLE,
    crate::skills_page::OP_DELETE,
    // the skill's versions (DECISION-itemcard §八 §十): going back to one, taking one away
    crate::skills_page::OP_REVERT,
    crate::skills_page::OP_VERSION_DELETE,
    // perf-thermal: lowering aibd's own running sessions (DESIGN-plugins-perf-clean r1 §B)
    crate::perf_page::OP_APPLY,
    // AI 資源規矩 (DESIGN-resource-budget-001c4-1215 r4 §13; afb95 REVIEW r4 (3) M3)
    crate::rules::OP,
    // an item's own SVG icon shown (Andy 09:3x; 3e53b PRE-READ-item-card-git-skill r5)
    crate::item_icons::OP,
    // disk-clean: the listed entries moved into AIB's trash; the trash emptied now (3e53b PRE-READ r1 C)
    crate::disk_clean::OP_APPLY,
    crate::disk_clean::OP_EMPTY,
    // 紅級刪除: typed in aibd's window first, then the fingerprint ([`TYPED_ONLY`])
    crate::disk_clean_red::OP_APPLY_RED,
    // account-relay: an account added, removed, the order changed (6770f IFACE r1; 3e53b
    // PRE-READ-multi-account §3: relaying between added accounts asks nothing)
    crate::account_relay::OP_ADD,
    crate::account_relay::OP_REMOVE,
    crate::account_relay::OP_ORDER,
    // r43 (Andy 12-17 「照建議」): a key account's budget made looser, counted
    crate::account_relay::OP_KEY_CAP,
    // r43 (18992 DESIGN-seat-brand-set r1): another program in the seat's folder, counted
    crate::seat_brand::OP,
    // r9-3: one account logged out by its provider's own logout (afb95 B), counted
    crate::account_relay::OP_LOGOUT,
    // r9-3: the account next seats open with, the same level as the order (afb95 A), counted
    crate::account_relay::OP_USE,
    // SPEC A: one seat's own 算力來源 (whose money it spends), counted as acct_use
    crate::account_relay::OP_PIN,
    // plugin spec r3 §8: 「AIB 主機」's auto_clean (owner_when), counted
    crate::host_limits::OP_AUTO_CLEAN,
    // G3: a site opened / archived on an Ez2 host; the key signs the gate's plan bytes
    // ([`ask_signing`]), the window shows the plan's own action and domain
    crate::site_op_web::OP,
    // AI Dev Flow: the person's 對 on an item's latest done ticket; the params bind the whole
    // SHA-256 of that ticket, made again by aibd on the resend (FLOW 1.2 做法 r3 §2A, afb95 M1)
    crate::dev_flow_api::OP_ACCEPT,
    // AI Dev Flow: the person's 確認草稿; the params bind the draft's version and whole SHA-256,
    // made again by aibd on the resend (FLOW 4.1 做法 r3 §2)
    crate::dev_flow_talk::OP_DRAFT_CONFIRM,
    // AI Dev Flow: the person's 同意 of a proposed task; the params bind the proposal, its rev
    // and the estimate shown, made again by aibd on the resend (FLOW 3.3.5 做法 r3 §6, R24)
    crate::dev_flow_api::OP_TASK_ACCEPT,
    // AI Dev Flow: the person's 確認怎麼試; the params bind the item and its 怎麼試's whole
    // SHA-256, made again by aibd on the resend (FLOW 5.1 做法 r3 §1)
    crate::dev_flow_split::OP_TESTS_CONFIRM,
    // AI Dev Flow: 一鍵退回 and 取消退回; the params bind the list's whole SHA-256 and the three
    // heads B, H, C, made again by aibd on the resend (FLOW 6.2.2 做法 r2 §2.2, R24); counted
    crate::dev_flow_rollback::OP_ROLLBACK,
    crate::dev_flow_rollback::OP_ROLLBACK_UNDO,
    // AI Dev Flow: 遇事不決's send to an outside AI; the params bind the brand and the whole
    // text aibd made, masked and scanned again on the resend (FLOW 乙段 2.5 §3, afb95 r1 M1, R24)
    crate::dev_flow_council::OP_SEND,
    // the login card (SPEC-site-login-card r7): the key signs the gate's v3 login plan bytes
    // ([`ask_signing`]), the window shows the site, the login and the display name last
    crate::site_login::OP,
];

/// How long a ticket lives: the owner answers and the page resends within it.
pub const TICKET_SECS: u64 = 120;

/// The switch: the owner's fingerprint for page asks, only with `AIBD_PAIRING=touchid` and a
/// checked key (default off: every ask stays [`UNAVAILABLE`]).
pub const SWITCH: &str = "AIBD_OWNER_TOUCH";

/// [`SWITCH`] is on only when it is exactly `1`.
pub fn switch_on(v: Option<String>) -> bool {
    v.as_deref() == Some("1")
}

/// [`SWITCH`] as this aibd reads it (Andy 11-26 03:1x; macOS ebab8 11-28 18:42): unset on a
/// system that can prove the owner ([`crate::pairing::presence_os`]: Windows, macOS) is on, so
/// the page can ask the owner with nothing set; a value given still decides (only `1` is on).
/// Elsewhere unset stays off. It is read only when the pairing is the fingerprint one, and the
/// key check at start still has to pass either way.
pub fn switch_on_here(v: Option<String>, presence_os: bool) -> bool {
    match v {
        None => presence_os,
        v => switch_on(v),
    }
}

/// What a preview's window starts with (5d33a PREREAD-pvtouch-rrmerge L1): with the switch
/// handed to the preview its windows look like the real one's, yet pushing a branch or opening
/// a pull request there acts on GitHub all the same; the owner is told which aibd asks.
pub const PREVIEW_MARK: &str = "預覽:";

/// [`PREVIEW_MARK`] for a preview aibd, nothing for the real one.
pub fn mark_for(preview: bool) -> &'static str {
    if preview {
        PREVIEW_MARK
    } else {
        ""
    }
}

static OWNER: std::sync::OnceLock<std::sync::Arc<Owner>> = std::sync::OnceLock::new();

/// Whether the owner check can be asked here (the switch on and the key checked at start).
pub fn available() -> bool {
    OWNER.get().is_some()
}

/// Called once at start when [`SWITCH`] is `1` and the fingerprint key checked out (the first
/// call wins); the windows share pairing's gate.
pub fn set_presence(p: crate::touch::SharedPresence, gate: std::sync::Arc<dyn WindowGate>) {
    let o = Owner::new(p, gate, unix_now).marked(mark_for(crate::preview::is_preview()));
    let _ = OWNER.set(std::sync::Arc::new(o));
}

/// The one gate every fingerprint window of this aibd passes ([`crate::pairing::Pairing`]).
pub trait WindowGate: Send + Sync {
    /// 指紋批次簽: a page's access as the pairing holds it now (none: gone, or no pairing).
    fn page_now(&self, _digest: [u8; 32]) -> Option<crate::pairing::PageAccess> {
        None
    }
    fn open(&self) -> Result<(), &'static str>;
    /// A window that does not count against the 3 in 10 minutes / 6 an hour ([`uncounted`]); a
    /// gate that keeps no separate count counts it as any (the safe side).
    fn open_uncounted(&self) -> Result<(), &'static str> {
        self.open()
    }
    /// How long until [`Self::open_uncounted`] stops answering
    /// [`crate::pairing::UNCOUNTED_LIMITED`].
    fn wait_uncounted(&self) -> Option<std::time::Duration> {
        None
    }
    /// How long until the cool-down after a no stops answering `pair_touch_cooling`.
    fn wait_cooling(&self) -> Option<std::time::Duration> {
        None
    }
    fn closed(&self, yes: bool);
    /// How long until [`Self::open`] stops answering `pair_touch_limited`; none when it would not.
    fn wait(&self) -> Option<std::time::Duration> {
        None
    }
    /// How many windows may open now, and the next two moments one may (from now); none when
    /// the gate does not count windows.
    fn plan(&self) -> Option<(usize, Vec<std::time::Duration>)> {
        None
    }
}

impl WindowGate for crate::pairing::Pairing {
    fn page_now(&self, digest: [u8; 32]) -> Option<crate::pairing::PageAccess> {
        self.access_digest(digest)
    }
    fn open(&self) -> Result<(), &'static str> {
        self.window_open()
    }
    fn open_uncounted(&self) -> Result<(), &'static str> {
        self.window_open_uncounted()
    }
    fn wait(&self) -> Option<std::time::Duration> {
        self.touch_wait()
    }
    fn wait_uncounted(&self) -> Option<std::time::Duration> {
        self.uncounted_touch_wait()
    }
    fn wait_cooling(&self) -> Option<std::time::Duration> {
        self.cool_wait()
    }
    fn plan(&self) -> Option<(usize, Vec<std::time::Duration>)> {
        Some(self.touch_plan())
    }
    fn closed(&self, yes: bool) {
        self.window_closed(yes)
    }
}

/// Closes the window in the gate even when the window's thread panics (5d33a N1).
struct Closing {
    gate: std::sync::Arc<dyn WindowGate>,
    yes: bool,
}

impl Drop for Closing {
    fn drop(&mut self) {
        self.gate.closed(self.yes);
    }
}

pub(crate) fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

tokio::task_local! {
    /// 指紋批次簽 (`crate::owner_batch`): while one item is collected its asks are kept here.
    /// Bound to that one call (f163c list r0 L2): another request, on another task, is never
    /// collected and never refused because of it.
    static COLLECT: std::cell::RefCell<Vec<Ask>>;
}

/// The answer a collected ask gets: not a ticket's shape ([`ticket_ok`] refuses the dot), so
/// reading it or resending with it is never a ticket.
pub const COLLECTED: &str = "collected.";

/// Whether this task is in [`collecting`]: what runs then must stay on this task, or its asks
/// would open windows.
pub fn is_collecting() -> bool {
    COLLECT.try_with(|_| ()).is_ok()
}

/// Runs `f` with its fingerprint asks kept instead of raised: what it gave and the asks.
pub async fn collecting<F: std::future::Future>(f: F) -> (F::Output, Vec<Ask>) {
    COLLECT
        .scope(std::cell::RefCell::new(Vec::new()), async move {
            let out = f.await;
            let asks = COLLECT.with(std::cell::RefCell::take);
            (out, asks)
        })
        .await
}

/// 指紋批次簽: one window for a whole list (`crate::owner_batch` checked it). `ticket` is made
/// by the caller (its list is kept under it before the window can answer); `answered` gets the
/// ticket and the yes once the owner answers.
pub struct BatchAsk {
    pub ticket: String,
    pub batch_sha: String,
    pub lines: Vec<String>,
    pub by: String,
    pub answered: Told,
}

/// What a batch ticket tells once the owner answers: the ticket and the yes.
pub type Told = Box<dyn FnOnce(String, bool) + Send>;

/// [`Owner::ask_batch`] with this aibd's owner (Unavailable without the switch).
pub fn ask_batch(b: BatchAsk) -> Asked {
    match OWNER.get() {
        Some(o) => o.ask_batch(b, |f| {
            std::thread::spawn(f);
        }),
        None => Asked::Unavailable(UNAVAILABLE),
    }
}

/// [`Owner::child`] with this aibd's owner.
pub fn child(batch: &str, ask: &Ask) -> Option<String> {
    OWNER.get().and_then(|o| o.child(batch, ask))
}

/// [`Owner::take_batch`] with this aibd's owner.
pub fn take_batch(batch: &str, by: &str) -> Result<(), &'static str> {
    OWNER
        .get()
        .map_or(Err(UNAVAILABLE), |o| o.take_batch(batch, by))
}

/// The page's access as the pairing holds it now (none: gone, or no owner check here).
pub fn page_now(digest: [u8; 32]) -> Option<crate::pairing::PageAccess> {
    OWNER.get().and_then(|o| o.gate.page_now(digest))
}

/// The operation a batch ticket is kept under.
pub const OP_BATCH: &str = "owner.batch";

/// Opens a ticket and raises the owner's fingerprint window for it (off the caller's thread);
/// the page polls [`state`] and resends with the ticket.
pub fn ask(ask: &Ask) -> Asked {
    // 預覽試跑 (3e53b M2 M3): while dry no window is raised and no ticket is made here; an act
    // with a plan asks [`ask_dry`] instead
    if crate::dryrun::on() {
        return Asked::Unavailable(crate::dryrun::UNSUPPORTED);
    }
    if !page_category(ask.category) {
        return Asked::Unavailable("category_not_for_page");
    }
    if !WIRED.contains(&ask.operation) {
        return Asked::Unavailable(UNAVAILABLE);
    }
    // 指紋批次簽: an item being collected keeps its ask here; no window, no gate count, no
    // ticket in the table (f163c list r0 A1 A2)
    if let Ok(n) = COLLECT.try_with(|c| {
        let mut v = c.borrow_mut();
        v.push(ask.clone());
        v.len()
    }) {
        return Asked::Ticket(format!("{COLLECTED}{n}"));
    }
    match OWNER.get() {
        Some(o) => o.ask(ask, |f| {
            std::thread::spawn(f);
        }),
        None => Asked::Unavailable(UNAVAILABLE),
    }
}

/// [`ask`] with the typing window first (紅級刪除, [`TypedAsk`]). Never collected into a batch:
/// one red ask is one window pair.
pub fn ask_typed(ask: &Ask, typed: TypedAsk) -> Asked {
    if !page_category(ask.category) {
        return Asked::Unavailable("category_not_for_page");
    }
    if !WIRED.contains(&ask.operation) {
        return Asked::Unavailable(UNAVAILABLE);
    }
    if COLLECT.try_with(|_| ()).is_ok() {
        return Asked::Unavailable("typed_not_in_batch");
    }
    match OWNER.get() {
        Some(o) => o.ask_with(ask, Some(typed), |f| {
            std::thread::spawn(f);
        }),
        None => Asked::Unavailable(UNAVAILABLE),
    }
}

/// G3: [`ask`] whose window has the owner's key sign `msg` (the Ez2 gate's own bytes) instead
/// of the ticket's [`binding`]; [`approved_signed_for`] hands that signature back once. Needs a
/// key that signs (a gesture alone proves nothing to the gate) and is never collected.
pub fn ask_signing(ask: &Ask, msg: Vec<u8>) -> Asked {
    // f163c REVIEW-jng3 N1: only the site operation, only the gate's own signed text; another
    // caller wired here later does not get a key that signs anything it is handed
    if !signing_allowed(ask.operation, &msg) {
        return Asked::Unavailable(UNAVAILABLE);
    }
    if crate::dryrun::on() {
        return Asked::Unavailable(crate::dryrun::UNSUPPORTED);
    }
    if !page_category(ask.category) {
        return Asked::Unavailable("category_not_for_page");
    }
    if !WIRED.contains(&ask.operation) {
        return Asked::Unavailable(UNAVAILABLE);
    }
    if COLLECT.try_with(|_| ()).is_ok() {
        return Asked::Unavailable("signing_not_in_batch");
    }
    match OWNER.get() {
        Some(o) => o.ask_signing(ask, msg, |f| {
            std::thread::spawn(f);
        }),
        None => Asked::Unavailable(UNAVAILABLE),
    }
}

/// What [`ask_signing`] may have the key sign: the site operation's `ez2-site-op-v1` text, and
/// the login card's v3 login plan ([`crate::site_login::signs_login`]); nothing else.
pub fn signing_allowed(operation: &str, msg: &[u8]) -> bool {
    operation == crate::site_op_web::OP && msg.starts_with(b"ez2-site-op-v1\n")
        || (operation == crate::site_login::OP && crate::site_login::signs_login(msg))
}

/// The fingerprint window's first words after the owner typed the phrase.
pub const TYPED_DONE: &str = "已打字確認 · ";

/// The unix second from which a window fits the 3 in 10 minutes / 6 an hour again; none when
/// one fits now or nothing is wired.
pub fn retry_at() -> Option<u64> {
    OWNER.get().and_then(|o| o.retry_at())
}

/// What the page gets (with its `request_id`) when [`ask`] answers [`Asked::Unavailable`]: the
/// real reason, and for `pair_touch_limited` the time to try again (0eed7 pv7 L: it said "cannot
/// be asked on this machine yet").
pub fn refusal(why: &'static str) -> serde_json::Value {
    match OWNER.get() {
        Some(o) => o.refusal(why),
        None if why == crate::pairing::UNCOUNTED_LIMITED => uncounted_refusal(None),
        None => refusal_at(why, None),
    }
}

/// DECISION-touch-uncounted S5 / S4: the uncounted cap held ([`crate::pairing::UNCOUNTED_LIMITED`],
/// told by the gate itself, 9ad07 REVIEW-r8 L1): the code the page knows, `pair_touch_limited`,
/// with `limit: uncounted`, the cap's own numbers and its own time to try again (`at`); never
/// the shared count's plan.
pub(crate) fn uncounted_refusal(at: Option<u64>) -> serde_json::Value {
    let mut v = refusal_at("pair_touch_limited", None);
    v["limit"] = serde_json::json!("uncounted");
    v["message"] = serde_json::json!(format!(
        "the windows that do not count (relogin, a skill off, performance, a seat started again, \
         re-confirm) are at most {} in 10 minutes and {} in an hour; try again later",
        crate::pairing::UNCOUNTED_SHORT_MAX,
        crate::pairing::UNCOUNTED_LONG_MAX
    ));
    with_retry(&mut v, at);
    v
}

/// `retry_at` (unix seconds) and `retry_hms` (this computer's clock) on a refusal; nothing
/// when the time is not known.
pub(crate) fn with_retry(v: &mut serde_json::Value, at: Option<u64>) {
    let Some(when) = at else {
        return;
    };
    v["retry_at"] = serde_json::json!(when);
    if let Some(t) = crate::touch::clock_text(when) {
        v["retry_hms"] = serde_json::json!(t);
    }
}

/// [`Owner::touch_plan`] of this aibd's owner; none before it is set up.
pub fn touch_plan() -> Option<(usize, Vec<u64>)> {
    OWNER.get().and_then(|o| o.touch_plan())
}

/// fc7f9 FINDING-seatopen-403 5–6: `remaining` windows now and the next moments one may open
/// (`next_at` epoch seconds), so the page says "18:16 one, 18:21 another" and how many are left
/// before the button is pressed, not after.
pub(crate) fn with_plan(v: &mut serde_json::Value, plan: &(usize, Vec<u64>)) {
    // c2f0b on 9778bccc3f M1 / L2: no clock words here (they ran `date`, which Windows does
    // not have, twice per owner-check read); the page writes next_at in its own local time
    v["remaining"] = serde_json::json!(plan.0);
    v["next_at"] = serde_json::json!(plan.1);
}

pub(crate) fn refusal_at(why: &'static str, at: Option<u64>) -> serde_json::Value {
    let message = match why {
        "pair_touch_busy" => "a fingerprint window is open already; answer that one first",
        "pair_touch_cooling" => "a fingerprint window was just declined; wait a little",
        "pair_touch_limited" => {
            "at most 3 fingerprint windows in 10 minutes and 6 in an hour; try again later"
        }
        "owner_key_needed" => {
            "this needs the owner's key kept in this computer's security chip; a gesture alone cannot sign it"
        }
        _ => "this needs the owner's fingerprint, and it cannot be asked on this machine yet",
    };
    let mut v = serde_json::json!({"code": "forbidden", "reason": why, "message": message});
    if why == "pair_touch_limited" {
        if let Some(at) = at {
            v["retry_at"] = serde_json::json!(at);
            if let Some(hms) = crate::touch::clock_text(at) {
                v["retry_hms"] = serde_json::json!(hms);
            }
        }
    }
    v
}

/// A ticket's state for the page `by` (`page:<pair>`); another page's ticket reads as expired.
pub fn state(ticket: &str, by: &str) -> State {
    match OWNER.get() {
        Some(o) => o.state(ticket, by),
        None => State::Unavailable(UNAVAILABLE),
    }
}

/// One window waiting for the owner, as `crate::needs` lists it: which page asked, for what and
/// until when. The ticket is not in it, only its hash ([`Waits::key`]): what is listed cannot
/// be sent back as a yes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waits {
    pub key: String,
    /// `page:<pair id>`.
    pub by: String,
    pub operation: String,
    /// When it was asked and when it is over (Unix seconds).
    pub at: u64,
    pub expires_at: u64,
}

/// The windows waiting for the owner now; none: this aibd asks no owner ([`available`]).
pub fn waiting_now() -> Option<Vec<Waits>> {
    OWNER.get().map(|o| o.waiting())
}

/// [`Owner::expires_at`] of this aibd's owner.
pub fn expires_at(ticket: &str, by: Option<&str>) -> Option<u64> {
    OWNER.get().and_then(|o| o.expires_at(ticket, by))
}

/// The bytes the key signs for one ticket.
pub fn binding(ticket: &str, ask: &Ask) -> Vec<u8> {
    format!(
        "aibd/owner-ok/v1\n{ticket}\n{}\n{}\n{}\n{}\n",
        ask.operation,
        ask.resource,
        params_sha256(&ask.params),
        ask.by
    )
    .into_bytes()
}

struct Slot {
    rec: Record,
    by: String,
    state: State,
    /// The key's signature of this ticket's [`binding`], once approved (none from a presence
    /// with no key).
    sig: Vec<u8>,
    /// 指紋批次簽: told the yes or no once the owner answers (a batch ticket only).
    on_answer: Option<Told>,
}

/// The tickets of this aibd, in memory only: a restart drops them all.
pub struct Owner {
    presence: crate::touch::SharedPresence,
    /// The window's first words: [`PREVIEW_MARK`] in a preview, else nothing.
    mark: &'static str,
    slots: std::sync::Mutex<std::collections::HashMap<String, Slot>>,
    gate: std::sync::Arc<dyn WindowGate>,
    clock: fn() -> u64,
    /// aibd's event journal (3e53b READ-spinit-owner-audit-3e53b-1126): each answer
    /// ([`OWNER_ANSWER`]) and each approved ticket used up by the act it was for ([`OWNER_USED`]).
    journal: std::sync::OnceLock<crate::pairing::Journal>,
    /// Whether this build runs dry now ([`crate::dryrun::on`]; a test's own).
    dry: fn() -> bool,
    /// 紅級刪除: the typing window ([`aib_sys::typed::confirm_typed`]; a fake in tests).
    typer: Typer,
    /// One typing window at a time (3e53b PRE-READ-confirm-typed N2): a second is `typed_busy`.
    typing: std::sync::atomic::AtomicBool,
}

/// What shows the typing window and says how it ended.
pub type Typer = fn(&aib_sys::typed::Ask) -> aib_sys::typed::Answer;

/// The operations asked only with the typing window first ([`ask_typed`]): a plain [`ask`] of
/// one is `typed_only`, so no ticket of one is approved by the fingerprint alone (3e53b CR2).
pub const TYPED_ONLY: &[&str] = &[crate::disk_clean_red::OP_APPLY_RED];

/// 紅級刪除 (DECISION-cleanup-catalog r2, 3e53b PRE-READ-red-delete M1, PRE-READ-confirm-typed
/// L1): before the fingerprint, on the same ticket and in the same window thread, the owner
/// types `phrase` in aibd's own window under `body`. Only [`aib_sys::typed::Answer::Typed`] goes
/// on to the fingerprint; every other end refuses the ticket. Nothing in between is kept or can
/// be asked for. The caller binds `body`'s SHA-256 into the ask's params, so the text shown is
/// the text approved.
#[derive(Debug, Clone)]
pub struct TypedAsk {
    pub title: String,
    pub body: String,
    /// From the caller's constants, never the page.
    pub phrase: &'static str,
}

/// The typing window's refusal codes (the ticket's `refused:<code>`).
pub fn typed_refusal(a: aib_sys::typed::Answer) -> Option<&'static str> {
    use aib_sys::typed::Answer as A;
    match a {
        A::Typed => None,
        A::Mistyped => Some("typed_wrong"),
        A::Cancelled => Some("typed_cancelled"),
        A::TimedOut => Some("typed_timeout"),
        A::Unavailable("no_gui") => Some("typed_no_gui"),
        A::Unavailable("no_subclass") => Some("typed_no_subclass"),
        A::Unavailable("no_timer") => Some("typed_no_timer"),
        A::Unavailable(_) => Some("typed_unavailable"),
    }
}

/// Gives the typing slot back when dropped (every way out of the window's thread).
struct TypingSlot(std::sync::Arc<Owner>);
impl Drop for TypingSlot {
    fn drop(&mut self) {
        self.0
            .typing
            .store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

/// Event kind: the owner answered a ticket's window (approved / refused:<code> / expired).
pub const OWNER_ANSWER: &str = "owner.answer";
/// Event kind: an approved ticket was used up by the very act it was approved for (operation,
/// resource and params matched, same page), once per ticket, right before that act runs
/// (3e53b REVIEW-pack2 L1: a page cannot pair a used ticket with another act to write one).
pub const OWNER_USED: &str = "owner.used";
/// How much of a ticket's resource words go in the journal (shown on the window anyway; the
/// params, such as a file's text, never do).
pub const RESOURCE_CHARS: usize = 80;

/// An answer's outcome word for the journal.
fn outcome_word(state: &State) -> String {
    match state {
        State::Approved { .. } => "approved".to_owned(),
        State::Refused(e) => format!("refused:{e}"),
        State::Expired => "expired".to_owned(),
        State::Pending => "pending".to_owned(),
        State::Unavailable(w) => format!("unavailable:{w}"),
    }
}

impl Owner {
    pub fn new(
        presence: crate::touch::SharedPresence,
        gate: std::sync::Arc<dyn WindowGate>,
        clock: fn() -> u64,
    ) -> Owner {
        Owner {
            presence,
            mark: "",
            slots: std::sync::Mutex::default(),
            gate,
            clock,
            journal: std::sync::OnceLock::new(),
            dry: crate::dryrun::on,
            typer: aib_sys::typed::confirm_typed,
            typing: std::sync::atomic::AtomicBool::new(false),
        }
    }

    /// This owner's dry switch (tests).
    pub fn dry_by(mut self, dry: fn() -> bool) -> Owner {
        self.dry = dry;
        self
    }

    /// Another typing window (tests only: 3e53b REVIEW-typed N1).
    #[cfg(test)]
    pub(crate) fn typed_by(mut self, typer: Typer) -> Owner {
        self.typer = typer;
        self
    }

    /// Where answers and done acts are written (the first call wins).
    pub fn set_journal(&self, j: crate::pairing::Journal) {
        let _ = self.journal.set(j);
    }

    fn journal(&self, kind: &'static str, payload: serde_json::Value) {
        if let Some(j) = self.journal.get() {
            j(kind, payload);
        }
    }

    /// The words every window of this owner starts with ([`mark_for`]).
    pub fn marked(mut self, mark: &'static str) -> Owner {
        self.mark = mark;
        self
    }

    fn slots(&self) -> std::sync::MutexGuard<'_, std::collections::HashMap<String, Slot>> {
        self.slots.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// [`touch_plan`] for this owner: the gate's plan on its clock, rounded up to the second.
    pub fn touch_plan(&self) -> Option<(usize, Vec<u64>)> {
        let (left, next) = self.gate.plan()?;
        let now = (self.clock)();
        let at = next
            .iter()
            .map(|w| now + w.as_secs() + u64::from(w.subsec_nanos() > 0))
            .collect();
        Some((left, at))
    }

    /// [`retry_at`] for this owner: its clock plus the gate's wait, rounded up to the second.
    /// [`refusal`] for this owner.
    /// Each gate that holds says its own why and when (9ad07 REVIEW-r8 L1, 5b560 12-09): the
    /// uncounted cap, a window open (no time: it ends when answered), the cool-down after a no,
    /// the shared 3 in 10 minutes / 6 an hour; none is guessed from another's numbers.
    pub fn refusal(&self, why: &'static str) -> serde_json::Value {
        if why == crate::pairing::UNCOUNTED_LIMITED {
            return uncounted_refusal(self.uncounted_retry_at());
        }
        let mut v = refusal_at(why, self.retry_at());
        // (matches!: knife TL5 anchors refusal_at's own limited check, kept unique); the plan is
        // read only for this refusal, as before
        if matches!(why, "pair_touch_limited") {
            if let Some(plan) = self.touch_plan() {
                with_plan(&mut v, &plan);
            }
        }
        if matches!(why, "pair_touch_cooling") {
            with_retry(&mut v, self.cooling_retry_at());
        }
        v
    }

    /// [`Owner::retry_at`] of the uncounted cap (DECISION-touch-uncounted S5).
    pub fn uncounted_retry_at(&self) -> Option<u64> {
        let w = self.gate.wait_uncounted()?;
        Some(w.as_secs() + u64::from(w.subsec_nanos() > 0) + (self.clock)())
    }

    /// [`Owner::retry_at`] of the cool-down after a no.
    pub fn cooling_retry_at(&self) -> Option<u64> {
        let w = self.gate.wait_cooling()?;
        Some((self.clock)() + u64::from(w.subsec_nanos() > 0) + w.as_secs())
    }

    pub fn retry_at(&self) -> Option<u64> {
        let w = self.gate.wait()?;
        Some((self.clock)() + w.as_secs() + u64::from(w.subsec_nanos() > 0))
    }

    /// `spawn` runs the window (a thread in aibd, inline in tests).
    pub fn ask(
        self: &std::sync::Arc<Self>,
        ask: &Ask,
        spawn: impl FnOnce(Box<dyn FnOnce() + Send>),
    ) -> Asked {
        self.ask_with(ask, None, spawn)
    }

    /// [`Owner::ask`], with the typing window first when `typed` is given ([`TypedAsk`]).
    pub fn ask_with(
        self: &std::sync::Arc<Self>,
        ask: &Ask,
        typed: Option<TypedAsk>,
        spawn: impl FnOnce(Box<dyn FnOnce() + Send>),
    ) -> Asked {
        self.ask_inner(ask, typed, None, spawn)
    }

    /// [`ask_signing`] for this owner: no key that signs ⇒ `owner_key_needed`, no window.
    pub fn ask_signing(
        self: &std::sync::Arc<Self>,
        ask: &Ask,
        msg: Vec<u8>,
        spawn: impl FnOnce(Box<dyn FnOnce() + Send>),
    ) -> Asked {
        // f163c REVIEW-jng3 r2 N5: the method itself, not only the module's entry
        if !signing_allowed(ask.operation, &msg) {
            return Asked::Unavailable(UNAVAILABLE);
        }
        if !self.presence.signs() {
            return Asked::Unavailable("owner_key_needed");
        }
        self.ask_inner(ask, None, Some(msg), spawn)
    }

    fn ask_inner(
        self: &std::sync::Arc<Self>,
        ask: &Ask,
        typed: Option<TypedAsk>,
        signed: Option<Vec<u8>>,
        spawn: impl FnOnce(Box<dyn FnOnce() + Send>),
    ) -> Asked {
        let now = (self.clock)();
        // 預覽試跑 (3e53b M2 M3): while dry no window and no ticket; an act with a plan asks
        // [`Owner::ask_dry`]
        let ask_while_dry = (self.dry)();
        if ask_while_dry {
            return Asked::Unavailable(crate::dryrun::UNSUPPORTED);
        }
        // CR2: an operation that is typed first opens no fingerprint-only ticket
        if typed.is_none() && TYPED_ONLY.contains(&ask.operation) {
            return Asked::Unavailable("typed_only");
        }
        // a hold the operation does not give (or one it needs and lacks) raises no window
        if let Err(why) = crate::grants::hold_in(ask.operation, &ask.params) {
            return Asked::Unavailable(why);
        }
        // Andy 12-09 (no biometrics, 5b560 r9): a machine that cannot show the window now is
        // refused here, before the gate counts it or a no starts the cool-down
        if let Err(why) = self.presence.ready_now() {
            return Asked::Unavailable(why);
        }
        let Ok(ticket) = crate::sessions::new_id("ot_") else {
            return Asked::Unavailable(UNAVAILABLE);
        };
        let slot = match &typed {
            Some(_) if self.typing.swap(true, std::sync::atomic::Ordering::SeqCst) => {
                return Asked::Unavailable("typed_busy");
            }
            Some(_) => Some(TypingSlot(self.clone())),
            None => None,
        };
        // DECISION-touch-uncounted: a few page acts pass the gate without counting ([`uncounted`])
        let counted = !uncounted(ask);
        let opened = if counted {
            self.gate.open()
        } else {
            self.gate.open_uncounted()
        };
        if let Err(why) = opened {
            return Asked::Unavailable(why);
        }
        {
            let mut s = self.slots();
            s.retain(|_, v| now < v.rec.expires_at + 600);
            s.insert(
                ticket.clone(),
                Slot {
                    rec: Record {
                        ticket: ticket.clone(),
                        category: ask.category,
                        operation: ask.operation.to_owned(),
                        resource: ask.resource.clone(),
                        params_sha256: params_sha256(&ask.params),
                        approved: false,
                        expires_at: now + TICKET_SECS,
                        used: false,
                        dry: false,
                    },
                    by: ask.by.clone(),
                    state: State::Pending,
                    sig: Vec::new(),
                    on_answer: None,
                },
            );
        }
        // a ticket opened is no stored event; its answer is ([`OWNER_ANSWER`])
        crate::needs::touch();
        let me = self.clone();
        // made before the window's thread, so a spawn that fails still closes the gate
        // (5d33a PREREAD-ownertouch r2 N1)
        let mut closing = Closing {
            gate: self.gate.clone(),
            yes: false,
        };
        let words = window_text(ask, &ticket, &until_words(now + TICKET_SECS));
        // 紅級: the fingerprint window says the phrase was typed (after the preview mark)
        let words = match &typed {
            Some(_) => format!("{TYPED_DONE}{words}"),
            None => words,
        };
        let why = format!("{}{words}", self.mark);
        let msg = signed.unwrap_or_else(|| binding(&ticket, ask));
        let t = ticket.clone();
        // no countdown beside it (Andy 11-28 08:3x「把上方的取消」; 3e53b PRE-READ-hud-off):
        // the system window alone says the code and until when
        spawn(Box::new(move || {
            let _slot = slot;
            let mut left = TICKET_SECS;
            if let Some(ty) = typed {
                let said = (me.typer)(&aib_sys::typed::Ask {
                    title: &ty.title,
                    body: &ty.body,
                    phrase: ty.phrase,
                    timeout: std::time::Duration::from_secs(TICKET_SECS),
                });
                if let Some(no) = typed_refusal(said) {
                    drop(closing);
                    me.answered(&t, Err(no), Vec::new());
                    return;
                }
                // the fingerprint gets what is left of the ticket's time
                left = (now + TICKET_SECS).saturating_sub((me.clock)());
                if left == 0 {
                    drop(closing);
                    me.answered(&t, Err(crate::touch::TIMEOUT), Vec::new());
                    return;
                }
            }
            // the window lives as long as the ticket: past that it closes by itself, and a
            // window nobody answered is not a no (0eed7 VERIFY-ownertouch-andy M1)
            let mut sig = Vec::new();
            let got = me.presence.ask_until_keep(
                &why,
                &msg,
                std::time::Duration::from_secs(left),
                &mut sig,
            );
            closing.yes = crate::touch::ends_quietly(&got);
            drop(closing);
            me.answered(&t, got, sig);
        }));
        Asked::Ticket(ticket)
    }

    fn answered(&self, ticket: &str, got: Result<(), &'static str>, sig: Vec<u8>) {
        let now = (self.clock)();
        let mut s = self.slots();
        let Some(slot) = s.get_mut(ticket) else {
            return;
        };
        if slot.state != State::Pending {
            return;
        }
        slot.state = match got {
            Ok(()) if now < slot.rec.expires_at => {
                slot.rec.approved = true;
                slot.sig = sig;
                State::Approved {
                    at: now,
                    digest: slot.rec.params_sha256.clone(),
                }
            }
            Ok(()) => State::Expired,
            Err(crate::touch::TIMEOUT) => State::Expired,
            Err(e) => State::Refused(e.to_owned()),
        };
        let asked_at = slot.rec.expires_at.saturating_sub(TICKET_SECS);
        let said = serde_json::json!({
            "ticket": ticket,
            "operation": slot.rec.operation,
            "resource": slot.rec.resource.chars().take(RESOURCE_CHARS).collect::<String>(),
            "outcome": outcome_word(&slot.state),
            "secs": now.saturating_sub(asked_at),
            "by": slot.by,
            // how a yes is given here: biometry / password / windows_hello (PLAN-owner-method r2 d)
            "method": crate::owner_method::method_word(),
        });
        let (told, yes) = (slot.on_answer.take(), slot.rec.approved);
        drop(s);
        self.journal(OWNER_ANSWER, said);
        crate::needs::touch();
        if let Some(f) = told {
            f(ticket.to_owned(), yes);
        }
    }

    /// 指紋批次簽: one window listing every line, one ticket for the list. The ticket keeps the
    /// list's hash as its params; the key signs [`crate::owner_batch::binding`].
    pub fn ask_batch(
        self: &std::sync::Arc<Self>,
        b: BatchAsk,
        spawn: impl FnOnce(Box<dyn FnOnce() + Send>),
    ) -> Asked {
        let now = (self.clock)();
        let batch_while_dry = (self.dry)();
        if batch_while_dry {
            return Asked::Unavailable(crate::dryrun::UNSUPPORTED);
        }
        if !ticket_ok(&b.ticket) {
            return Asked::Unavailable(UNAVAILABLE);
        }
        // B2 (3e53b REVIEW-b2consent L3; Andy 11-26 10:1x 「每做一件高風險的事當下跳一次」): an
        // owner check with no key (the Windows Hello gesture) answers one thing per window
        if !self.presence.signs() {
            return Asked::Unavailable(BATCH_ONE_AT_A_TIME);
        }
        // as one ask: not ready now ⇒ refused before the gate counts it
        if let Err(w) = self.presence.ready_now() {
            return Asked::Unavailable(w);
        }
        // the same gate as one ask: the whole list counts as one window
        if let Err(w) = self.gate.open() {
            return Asked::Unavailable(w);
        }
        let n = b.lines.len();
        {
            let mut s = self.slots();
            s.retain(|_, v| now < v.rec.expires_at + 600);
            s.insert(
                b.ticket.clone(),
                Slot {
                    rec: Record {
                        ticket: b.ticket.clone(),
                        category: Category::Command,
                        operation: OP_BATCH.to_owned(),
                        resource: format!("{n} 項"),
                        params_sha256: b.batch_sha.clone(),
                        approved: false,
                        expires_at: now + TICKET_SECS,
                        used: false,
                        dry: false,
                    },
                    by: b.by.clone(),
                    state: State::Pending,
                    sig: Vec::new(),
                    on_answer: Some(b.answered),
                },
            );
        }
        crate::needs::touch();
        let me = self.clone();
        let mut closing = Closing {
            gate: self.gate.clone(),
            yes: bool::default(),
        };
        let code = pair_code(&b.ticket);
        let until = until_words(now + TICKET_SECS);
        let why = format!(
            "{}一次簽 {n} 項(對照碼 {code},{until}):\n{}",
            self.mark,
            b.lines.join("\n")
        );
        let msg = crate::owner_batch::binding(&b.ticket, &b.batch_sha, &b.by);
        let t = b.ticket.clone();
        spawn(Box::new(move || {
            let mut sig = Vec::new();
            let limit = std::time::Duration::from_secs(TICKET_SECS);
            let got = me.presence.ask_until_keep(&why, &msg, limit, &mut sig);
            let quiet = crate::touch::ends_quietly(&got);
            closing.yes = quiet;
            drop(closing);
            me.answered(&t, got, sig);
        }));
        Asked::Ticket(b.ticket)
    }

    /// 指紋批次簽: the whole list used once, before its first item is done (r4 §2d): `batch_used`
    /// the second time, `not_approved` when it is not an approved batch of this page.
    pub fn take_batch(&self, batch: &str, by: &str) -> Result<(), &'static str> {
        let list_while_dry = (self.dry)();
        if list_while_dry {
            return Err("not_approved");
        }
        let now = (self.clock)();
        let mut s = self.slots();
        let Some(v) = s.get_mut(batch) else {
            return Err("not_approved");
        };
        if v.by != by
            || v.rec.operation != OP_BATCH
            || !v.rec.approved
            || v.rec.dry
            || now >= v.rec.expires_at
        {
            return Err("not_approved");
        }
        if v.rec.used {
            return Err("batch_used");
        }
        v.rec.used = true;
        // the batch ticket itself, as one ask's (3e53b REVIEW-pack2 r1 N1); each item's child
        // ticket is journaled again where its own act uses it up
        let list_used = serde_json::json!({"ticket": batch, "operation": OP_BATCH, "by": by});
        drop(s);
        self.journal(OWNER_USED, list_used);
        Ok(())
    }

    /// 指紋批次簽: a one-use approved ticket for one item of an approved, taken batch, bound to
    /// the ask that item gave when collected; it ends with the batch.
    pub fn child(&self, batch: &str, ask: &Ask) -> Option<String> {
        let child_while_dry = (self.dry)();
        if child_while_dry {
            return None;
        }
        let now = (self.clock)();
        let mut s = self.slots();
        let b = s.get(batch)?;
        let ok = b.rec.operation == OP_BATCH && b.rec.approved && b.rec.used;
        if b.rec.dry {
            return None;
        }
        if !ok || now >= b.rec.expires_at {
            return None;
        }
        let expires_at = b.rec.expires_at;
        let ticket = crate::sessions::new_id("ot_").ok()?;
        let params_sha256 = params_sha256(&ask.params);
        s.insert(
            ticket.clone(),
            Slot {
                rec: Record {
                    ticket: ticket.clone(),
                    category: ask.category,
                    operation: ask.operation.to_owned(),
                    resource: ask.resource.clone(),
                    params_sha256: params_sha256.clone(),
                    approved: true,
                    expires_at,
                    used: false,
                    dry: false,
                },
                by: ask.by.clone(),
                state: State::Approved {
                    at: now,
                    digest: params_sha256,
                },
                sig: Vec::new(),
                on_answer: None,
            },
        );
        Some(ticket)
    }

    /// When a live ticket ends, unix seconds (39ac5 r41: the page counts down to the ticket's
    /// own end, a batch's +600 too); none once used, expired or not there. `by`: only the
    /// page that holds it (`None`: whoever was just handed it, as a 202 body says).
    pub fn expires_at(&self, ticket: &str, by: Option<&str>) -> Option<u64> {
        let now = (self.clock)();
        self.slots()
            .get(ticket)
            .filter(|v| by.is_none_or(|b| v.by == b) && !v.rec.used && now < v.rec.expires_at)
            .map(|v| v.rec.expires_at)
    }

    /// The tickets nobody answered yet ([`Waits`]), oldest first.
    pub fn waiting(&self) -> Vec<Waits> {
        let now = (self.clock)();
        let s = self.slots();
        let open = s
            .iter()
            .filter(|(_, v)| v.state == State::Pending && now < v.rec.expires_at && !v.rec.dry);
        let mut all: Vec<Waits> = open
            .map(|(ticket, v)| Waits {
                key: params_sha256(ticket.as_bytes())[..16].to_owned(),
                by: v.by.clone(),
                operation: v.rec.operation.clone(),
                at: v.rec.expires_at.saturating_sub(TICKET_SECS),
                expires_at: v.rec.expires_at,
            })
            .collect();
        all.sort_by(|a, b| (a.at, &a.key).cmp(&(b.at, &b.key)));
        all
    }

    pub fn state(&self, ticket: &str, by: &str) -> State {
        let now = (self.clock)();
        match self.slots().get(ticket) {
            Some(v) if v.by == by && !v.rec.used && now < v.rec.expires_at => v.state.clone(),
            _ => State::Expired,
        }
    }

    /// [`ask_dry`] for this owner: a dry ticket in the table; the gate and the window untouched.
    pub fn ask_dry(&self, ask: &Ask) -> Asked {
        let now = (self.clock)();
        if !(self.dry)() || !crate::dryrun::PLANNED.contains(&ask.operation) {
            return Asked::Unavailable(crate::dryrun::UNSUPPORTED);
        }
        if !page_category(ask.category) {
            return Asked::Unavailable("category_not_for_page");
        }
        if !WIRED.contains(&ask.operation) {
            return Asked::Unavailable(UNAVAILABLE);
        }
        // the same hold check as a real ask: a dry ask is refused where a real one would be
        if let Err(why) = crate::grants::hold_in(ask.operation, &ask.params).map(|_| ()) {
            return Asked::Unavailable(why);
        }
        let Ok(ticket) = crate::sessions::new_id("ot_") else {
            return Asked::Unavailable(UNAVAILABLE);
        };
        let mut s = self.slots();
        s.retain(|_, v| now < v.rec.expires_at + 600);
        s.insert(
            ticket.clone(),
            Slot {
                rec: Record {
                    ticket: ticket.clone(),
                    category: ask.category,
                    operation: ask.operation.to_owned(),
                    resource: ask.resource.clone(),
                    params_sha256: params_sha256(&ask.params),
                    approved: false,
                    expires_at: now + TICKET_SECS,
                    used: false,
                    dry: true,
                },
                by: ask.by.clone(),
                state: State::Pending,
                sig: Vec::new(),
                on_answer: None,
            },
        );
        Asked::Ticket(ticket)
    }

    /// [`dry_for`] for this owner: read only.
    pub fn dry_for(&self, ticket: &str, ask: &Ask) -> bool {
        let now = (self.clock)();
        (self.dry)()
            && self.slots().get(ticket).is_some_and(|v| {
                v.by == ask.by
                    && !v.rec.used
                    && now < v.rec.expires_at
                    && v.rec.ticket == ticket
                    && v.rec.category == ask.category
                    && v.rec.operation == ask.operation
                    && v.rec.resource == ask.resource
                    && v.rec.params_sha256 == params_sha256(&ask.params)
            })
    }

    /// [`dry_held`] for this owner: read only.
    pub fn dry_held(&self, ticket: &str, ask: &Ask) -> bool {
        let now = (self.clock)();
        let held_while_dry = (self.dry)();
        held_while_dry
            && self.slots().get(ticket).is_some_and(|v| {
                v.by == ask.by
                    && !v.rec.used
                    && now < v.rec.expires_at
                    && v.rec.category == ask.category
                    && v.rec.operation == ask.operation
                    && v.rec.params_sha256 != params_sha256(&ask.params)
            })
    }

    /// Approved, not used, not expired, the same page and the same act: used up here.
    pub fn approved_for(&self, ticket: &str, ask: &Ask) -> bool {
        self.take(ticket, ask).is_some()
    }

    /// [`Owner::approved_for`] that hands back the key's signature of the ticket's
    /// [`binding`]; an approval with no signature kept is not one here (and is used up).
    pub fn approved_signed_for(&self, ticket: &str, ask: &Ask) -> Option<Vec<u8>> {
        self.take(ticket, ask).filter(|sig| !sig.is_empty())
    }

    fn take(&self, ticket: &str, ask: &Ask) -> Option<Vec<u8>> {
        // 預覽試跑 (3e53b M1): while dry no ticket is used up, a real one asked before included;
        // it runs only when sent again after the switch is off (and still in time)
        let take_while_dry = (self.dry)();
        if take_while_dry {
            return None;
        }
        let now = (self.clock)();
        let mut s = self.slots();
        let (sig, used) = match s.get_mut(ticket) {
            Some(v) if v.by == ask.by && record_matches(&v.rec, ticket, ask, now) => {
                v.rec.used = true;
                let used = serde_json::json!({
                    "ticket": ticket,
                    "operation": v.rec.operation,
                    "by": v.by,
                });
                (v.sig.clone(), used)
            }
            _ => return None,
        };
        drop(s);
        // record_matches refuses a used ticket, so this runs once per ticket
        self.journal(OWNER_USED, used);
        Some(sig)
    }

    /// Whether `sig` is the owner's key's signature of `msg` (a stored approval checked again).
    pub fn verify(&self, msg: &[u8], sig: &[u8]) -> bool {
        self.presence.verify(msg, sig)
    }

    /// Whether a yes here comes with a signature [`Owner::approved_signed_for`] hands back.
    pub fn can_sign(&self) -> bool {
        self.presence.signs()
    }
}

/// A ticket word as aibd hands it out: 1-64 of `A-Z a-z 0-9 - _` (anything else is never a
/// ticket, and is not echoed).
pub fn ticket_ok(t: &str) -> bool {
    (1..=64).contains(&t.len())
        && t.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The word the page reads for a [`State`] (GAP-repo-register G2, 043dd eeaf7378e4): an
/// approval's time and digest stay inside aibd.
pub fn state_word(s: &State) -> serde_json::Value {
    match s {
        State::Pending => serde_json::json!({"state": "pending"}),
        State::Approved { .. } => serde_json::json!({"state": "approved"}),
        State::Refused(_) => serde_json::json!({"state": "denied"}),
        State::Expired => serde_json::json!({"state": "expired"}),
        State::Unavailable(why) => serde_json::json!({"state": "unavailable", "reason": why}),
    }
}

/// GET /api/v1/owner/tickets/{id}: the built-in page's own question only (a seat or a script
/// gets 403 `page_only`); a malformed ticket is 400 `ticket`. Reading changes nothing.
pub async fn ticket_state(
    axum::Extension(c): axum::Extension<crate::guard::Caller>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> axum::response::Response {
    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    if !matches!(c, crate::guard::Caller::Page(_)) {
        return (
            StatusCode::FORBIDDEN,
            axum::Json(serde_json::json!({"code": "page_only",
                "message": "a ticket's state is the page's to read"})),
        )
            .into_response();
    }
    if !ticket_ok(&id) {
        return (
            StatusCode::BAD_REQUEST,
            axum::Json(serde_json::json!({"code": "ticket",
                "message": "not a ticket aibd hands out"})),
        )
            .into_response();
    }
    // the refusal above is the only one here (knife OT1 cuts it): past it a caller with no pair
    // reads as a page no ticket was ever handed to
    let by: String = if let crate::guard::Caller::Page(page) = &c {
        page.digest[..8]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    } else {
        String::new()
    };
    let by = format!("page:{by}");
    let mut v = state_word(&state(&id, &by));
    // 39ac5 r41: the ticket's own end while it lives (unix seconds)
    if let Some(e) = expires_at(&id, Some(&by)) {
        v["expires_at"] = serde_json::json!(e);
    }
    // 指紋批次簽: each item's end, in the page's order (r4 §2b)
    if let Some(items) = crate::owner_batch::items_of(&id, &by) {
        v["items"] = items;
    }
    axum::Json(v).into_response()
}

/// Right before acting: the ticket is approved, not expired, not used, from the same page and
/// for this very act; a yes is used up. Without the switch nothing is approved.
pub fn approved_for(ticket: &str, ask: &Ask) -> bool {
    OWNER.get().is_some_and(|o| o.approved_for(ticket, ask))
}

/// 預覽試跑 (DESIGN-preview-dryrun r1; 3e53b M1 M2): a ticket for an act with a plan
/// ([`crate::dryrun::PLANNED`]), asked as [`ask`] would be but marked dry: no window, no gate
/// taken or counted, never approved. Off, or for any other act: [`crate::dryrun::UNSUPPORTED`].
pub fn ask_dry(ask: &Ask) -> Asked {
    if !crate::dryrun::on() {
        return Asked::Unavailable(crate::dryrun::UNSUPPORTED);
    }
    match OWNER.get() {
        Some(o) => o.ask_dry(ask),
        None => Asked::Unavailable(UNAVAILABLE),
    }
}

/// 預覽試跑: whether `ticket` is this page's, for this very act, not used and in time (dry or a
/// real one asked before the switch); nothing is used up. Off: no.
pub fn dry_for(ticket: &str, ask: &Ask) -> bool {
    OWNER.get().is_some_and(|o| o.dry_for(ticket, ask))
}

/// 預覽試跑 (3e53b REVIEW-dryrun N3): whether `ticket` is this page's for this act, not used and
/// in time, but asked for other params (the trash changed since): the dry answer is then the
/// real one's reason (`trash_changed`), not `not_approved`. Nothing is used up. Off: no.
pub fn dry_held(ticket: &str, ask: &Ask) -> bool {
    OWNER.get().is_some_and(|o| o.dry_held(ticket, ask))
}

/// The owner check's answers and done acts go to aibd's event journal (server start).
pub fn set_journal(j: crate::pairing::Journal) {
    if let Some(o) = OWNER.get() {
        o.set_journal(j);
    }
}

#[doc(hidden)]
pub fn test_expire_ticket(ticket: &str) {
    if let Some(o) = OWNER.get() {
        if let Some(v) = o.slots().get_mut(ticket) {
            v.rec.expires_at = 0;
            v.state = State::Expired;
        }
    }
}

#[doc(hidden)]
pub fn test_revoke_ticket(ticket: &str) {
    if let Some(o) = OWNER.get() {
        if let Some(v) = o.slots().get_mut(ticket) {
            v.rec.approved = false;
            v.state = State::Refused("revoked".to_owned());
        }
    }
}

/// [`approved_for`] for a caller that keeps the approval: the key's signature of the ticket's
/// [`binding`], to store and check again with [`verify`]. Without the switch: none.
pub fn approved_signed_for(ticket: &str, ask: &Ask) -> Option<Vec<u8>> {
    OWNER.get().and_then(|o| o.approved_signed_for(ticket, ask))
}

/// Whether this aibd's owner window signs (what "always" needs), not only that it is on
/// ([`available`]): a window that checks the person without a key signs nothing (c2f0b
/// REVIEW-netallow-incr L-a). Without the switch: no.
pub fn can_sign() -> bool {
    OWNER.get().is_some_and(|o| o.can_sign())
}

/// Whether `sig` is the owner's key's signature of `msg`: the key this aibd checked at start.
/// Without the switch or a key: never.
pub fn verify(msg: &[u8], sig: &[u8]) -> bool {
    OWNER.get().is_some_and(|o| o.verify(msg, sig))
}

/// The SHA-256 (hex) of the public key this aibd signs with now: the one it checked at start
/// and keeps in memory (never the pin file read again; afb95 #13 appendix 2). The aib-brain-lib
/// row names it, so a row signed on another machine or with a key since replaced is not this
/// one's. Without the switch or a key: none.
pub fn key_sha() -> Option<String> {
    OWNER
        .get()
        .and_then(|o| o.presence.public())
        .map(|p| params_sha256(&p))
}

/// [`approved_for`]'s comparison on a record already read.
pub fn record_matches(rec: &Record, ticket: &str, ask: &Ask, now: u64) -> bool {
    rec.approved
        && !rec.used
        && !rec.dry
        && now < rec.expires_at
        && rec.ticket == ticket
        && rec.category == ask.category
        && page_category(rec.category)
        && rec.operation == ask.operation
        && rec.resource == ask.resource
        && rec.params_sha256 == params_sha256(&ask.params)
}

/// A test's check (c2f0b REVIEW-pa2ls-50ab4651 N1): the object as the window shows it starts
/// with aibd's fixed words, and an imitation of them (a fake uid, a fake brand) is nowhere
/// before their end — a check that holds wherever the window cuts, not one a cut point passes.
#[cfg(test)]
pub(crate) fn fixed_first(shown: &str, fixed: &str, fakes: &[&str]) -> Result<(), String> {
    if !shown.starts_with(fixed) {
        return Err(format!("reason: fixed_not_first {shown}"));
    }
    match fakes
        .iter()
        .find(|f| shown.find(**f).is_some_and(|i| i < fixed.len()))
    {
        Some(f) => Err(format!("reason: fake_before_the_fixed {f} {shown}")),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// c2f0b REVIEW-pa2ls L-a (ebab8 11-25 13:37): aibd's fixed words come first and stay in
    /// the part of a long object the window keeps, whatever the name: a long one, or one
    /// written to look like a uid and a brand.
    #[test]
    fn fixed_words_come_first_and_a_name_is_cut() {
        let tail = "用權限模板 很長很長很長很長很長很長很長很長很長的模板名字 底 dgrs:對話、寫程式、自己資料夾、名單指令、第二大腦";
        for name in ["小安", "AIB 本人核准安全工程師", "小安(zz9zz9)· codex"] {
            let o = fixed_then_name(&["claude", "un0eba"], name);
            assert!(
                o.starts_with("claude · un0eba · "),
                "reason: fixed_not_first {o}"
            );
            let shown = object_shown(&format!("{o} · {tail}"));
            fixed_first(&shown, "claude · un0eba · ", &["zz9zz9", "codex"]).unwrap();
        }
        assert_eq!(
            fixed_then_name(&["claude", "un0eba"], "AIB 本人核准安全工程師"),
            "claude · un0eba · AIB 本人核准…"
        );
        assert_eq!(fixed_then_name(&["claude"], "小安"), "claude · 小安");
        // an empty fixed word (a warning that is not there) leaves no empty place
        assert_eq!(
            fixed_then_cut(&["", "收據到 lin"], "web-b4297-012345678", 12),
            "收據到 lin · web-b4297-01…"
        );
        assert_eq!(cut_to("短", 12), "短");
    }

    fn a() -> Ask {
        Ask {
            category: Category::Command,
            operation: "worktree.open",
            resource: "/Users/x/repo".into(),
            params: b"{\"repo\":\"/Users/x/repo\"}".to_vec(),
            by: "page:0123abcd".into(),
        }
    }

    fn rec(ask: &Ask) -> Record {
        Record {
            ticket: "t1".into(),
            category: ask.category,
            operation: ask.operation.into(),
            resource: ask.resource.clone(),
            params_sha256: params_sha256(&ask.params),
            approved: true,
            expires_at: 200,
            used: false,
            dry: false,
        }
    }

    #[test]
    fn a_page_asks_only_its_six_categories_and_nothing_is_wired_yet() {
        for c in aib_approve::category::ALL {
            let mut x = a();
            x.category = c;
            let want = if matches!(c, Category::SeatInput | Category::Outbound) || !page_category(c)
            {
                "category_not_for_page"
            } else {
                UNAVAILABLE
            };
            assert_eq!(ask(&x), Asked::Unavailable(want), "reason: category {c:?}");
        }
        assert!(
            !page_category(Category::SeatInput),
            "reason: seat_input_asked"
        );
        assert!(!page_category(Category::Outbound), "reason: outbound_asked");
        assert_eq!(
            state("t1", "page:0123abcd"),
            State::Unavailable(UNAVAILABLE)
        );
        // G2: what the page reads; an approval's digest is not shown
        for (st, want) in [
            (State::Pending, "pending"),
            (
                State::Approved {
                    at: 1,
                    digest: "d".into(),
                },
                "approved",
            ),
            (State::Refused("no".into()), "denied"),
            (State::Expired, "expired"),
            (State::Unavailable(UNAVAILABLE), "unavailable"),
        ] {
            let v = state_word(&st);
            assert_eq!(v["state"], want, "reason: word {st:?}");
            assert!(
                v.get("digest").is_none() && v.get("at").is_none(),
                "reason: leaked {v}"
            );
        }
        assert!(ticket_ok("t-1_A"));
        for bad in ["", "a/b", "..", "t 1", &"x".repeat(65)] {
            assert!(!ticket_ok(bad), "reason: ticket_shape {bad}");
        }
        assert!(!approved_for("t1", &a()), "reason: stub_approves");
    }

    /// Every `operation: CONSTANT` of an owner ask in aibd's own code (tests left out), as
    /// `(file, constant, its string)`. An operation given as a variable is not one of these:
    /// its caller does not use a ticket, and the ask stays unavailable.
    fn operation_constants() -> Vec<(String, String, String)> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        operation_constants_in(&dir).unwrap_or_else(|e| panic!("reason: {e}"))
    }

    fn operation_constants_in(
        dir: &std::path::Path,
    ) -> Result<Vec<(String, String, String)>, String> {
        // 5d33a N1 (REVIEW-wired aba125e2): every folder under src, not only the top one
        let mut files = Vec::new();
        let mut dirs = vec![dir.to_path_buf()];
        while let Some(d) = dirs.pop() {
            for e in std::fs::read_dir(&d).map_err(|e| e.to_string())?.flatten() {
                let path = e.path();
                if path.is_dir() {
                    dirs.push(path);
                } else if path.extension().is_some_and(|x| x == "rs") {
                    files.push(path);
                }
            }
        }
        let mut out = Vec::new();
        for path in files {
            let file = path
                .strip_prefix(dir)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let src = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
            let code = src.split("#[cfg(test)]").next().unwrap_or_default();
            for line in code.lines() {
                let Some(name) = line
                    .trim()
                    .strip_prefix("operation: ")
                    .map(|r| r.trim_end_matches(','))
                else {
                    continue;
                };
                // 5d33a N2: a written-out name or a path to another file's constant would not
                // be read here and could be missing from WIRED unseen; it must be a constant
                // of the file that asks
                if name.starts_with('"') || name.contains("::") {
                    return Err(format!(
                        "operation_not_a_constant_of_its_file {file} {name}"
                    ));
                }
                let constant = !name.is_empty()
                    && name
                        .bytes()
                        .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_');
                if !constant {
                    continue;
                }
                let decl = format!("const {name}: &str = \"");
                let value = code
                    .split_once(&decl)
                    .and_then(|(_, rest)| rest.split_once('"'))
                    .map(|(v, _)| v.to_owned())
                    .ok_or_else(|| format!("constant_not_in_its_file {file} {name}"))?;
                out.push((file.clone(), name.to_owned(), value));
            }
        }
        out.sort();
        Ok(out)
    }

    /// 5d33a N1 N2 (REVIEW-wired aba125e2): an ask in a sub-folder is read; an operation
    /// written out or named by a path is refused, not passed over
    #[test]
    fn the_scan_reads_sub_folders_and_refuses_what_it_cannot_read() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("platform/mac")).unwrap();
        let ask =
            "pub const OP_X: &str = \"x.y\";\nfn f() { A {\n        operation: OP_X,\n    }; }\n";
        std::fs::write(d.path().join("platform/mac/x.rs"), ask).unwrap();
        std::fs::write(d.path().join("top.rs"), "fn g() {}\n").unwrap();
        let got = operation_constants_in(d.path()).unwrap();
        assert_eq!(
            got,
            vec![(
                "platform/mac/x.rs".to_owned(),
                "OP_X".to_owned(),
                "x.y".to_owned()
            )],
            "reason: sub_folder_not_read"
        );
        for bad in ["\"x.y\"", "crate::x::OP_X"] {
            std::fs::write(
                d.path().join("top.rs"),
                format!("fn g() {{ A {{\n    operation: {bad},\n}}; }}\n"),
            )
            .unwrap();
            let e = operation_constants_in(d.path()).unwrap_err();
            assert!(
                e.starts_with("operation_not_a_constant_of_its_file top.rs"),
                "reason: {bad} passed over: {e}"
            );
        }
    }

    /// stack10 (6770f): `merge.brain` was WIRED with no words, so the window's top line was the
    /// code. Every WIRED operation has its words in ACTIONS, once.
    #[test]
    fn every_wired_operation_has_words() {
        for w in WIRED {
            let n = ACTIONS.iter().filter(|(op, _)| op == w).count();
            assert_eq!(n, 1, "reason: wired_without_words {w}");
            assert_ne!(action_words(w), *w, "reason: words_are_the_code {w}");
            // a site's container is what its signed sheet calls it: a sheet makes live sites too
            assert!(
                *w == crate::site_register::OP || !action_words(w).contains("容器"),
                "reason: words_not_plain {w}"
            );
        }
        for said in [
            action_words(crate::site_register::OP),
            crate::site_register::DOES,
        ] {
            assert!(!said.contains("測試站"), "reason: site_called_a_test_site");
        }
        assert_eq!(ACTIONS.len(), WIRED.len(), "reason: words_not_wired");
    }

    /// stack10: a merge run and its undo share one operation; the top line says which.
    #[test]
    fn a_merge_and_its_undo_say_which_on_top() {
        let run = br#"{"groups":[{"a":1},{"b":2}]}"#;
        let undo = br#"{"batch_id":"mb_1"}"#;
        assert_eq!(
            plain_words(crate::merge_acts::OP_PERSONA, run).as_deref(),
            Some("合併 2 組相似的人格")
        );
        assert_eq!(
            plain_words(crate::merge_acts::OP_BRAIN, undo).as_deref(),
            Some("復原一次第二大腦合併")
        );
        assert_eq!(
            plain_words(crate::merge_acts::OP_BRAIN, b"{}"),
            None,
            "reason: no_groups_no_sentence"
        );
    }

    /// 519d0 11-21 (0eed7 a82: `seat_send_back` answered `owner_check_unavailable` on the
    /// integration head): each slice was green alone and nobody added the line.
    #[test]
    fn every_operation_constant_is_wired() {
        let ops = operation_constants();
        assert!(ops.len() >= 4, "reason: operations_not_read {ops:?}");
        for (file, name, value) in &ops {
            assert!(
                WIRED.contains(&value.as_str()),
                "reason: operation_not_wired {file} {name} {value}"
            );
        }
        assert!(
            WIRED.contains(&crate::send_back::OP_SEND_BACK),
            "reason: send_back_not_wired"
        );
        let mut seen = std::collections::BTreeSet::new();
        for w in WIRED {
            assert!(seen.insert(*w), "reason: wired_twice {w}");
        }
    }

    #[test]
    fn the_window_shows_the_cleaned_end_of_the_resource_and_the_params_hash() {
        let mut x = a();
        x.resource = format!("{}\u{202e}/tail-end", "d/".repeat(60));
        let r = clean_resource(&x.resource);
        assert!(!r.contains('\u{202e}'), "reason: bad_char_shown");
        assert!(r.ends_with("/tail-end"), "reason: path_head_kept {r}");
        assert_eq!(r.chars().count(), RESOURCE_MAX + 1, "reason: not_cut {r}");
        assert_eq!(clean_resource("短"), "短");
        // an operation with no sentence: its name on top; start and end of a long object below
        let w = window_text(&x, "t9", "請在 01:23:44 前按");
        let l: Vec<&str> = w.lines().collect();
        assert_eq!(l.len(), WINDOW_LINES, "{w}");
        assert_eq!(l[0], "worktree.open", "{w}");
        assert!(
            l[1].starts_with("對象:d/d/d/d/d/d/d/d/d/d/d/d/…") && l[1].ends_with("/tail-end"),
            "{w}"
        );
        assert!(
            l[2].starts_with("對照碼 ") && l[2].ends_with("過了這張就作廢"),
            "{w}"
        );
        assert_eq!(
            l[3],
            format!(
                "單號 t9|參數 {}|worktree.open",
                &params_sha256(&x.params)[..12]
            ),
            "{w}"
        );
        assert_eq!(object_shown(&x.resource).chars().count(), RESOURCE_MAX + 1);
    }

    /// ORDER-touchhud-ebab8-3e53b-1123 第 2 項: one thing a line, the object the only line cut,
    /// and no line says how long from the request.
    #[test]
    fn the_window_has_four_lines_and_only_the_object_is_cut() {
        let mut x = a();
        x.operation = crate::seat_trust::OP;
        x.resource = format!("頭{}尾", "長".repeat(300));
        x.params = br#"{"seat_id":"seat_33ff9a0b1c2d3e4f","hours":2,"open_for":"15m"}"#.to_vec();
        let w = window_text(&x, "ot_1", "請在 01:23:44 前按");
        let l: Vec<&str> = w.lines().collect();
        assert_eq!(l.len(), WINDOW_LINES, "reason: window_lines {w}");
        assert_eq!(l[0], top_words(&x), "reason: action_line_cut {w}");
        assert!(
            l[1].starts_with("對象:頭") && l[1].ends_with('尾') && l[1].matches('…').count() == 1,
            "reason: object_not_cut_at_its_middle {w}"
        );
        assert_eq!(
            l[1].chars().count(),
            "對象:".chars().count() + RESOURCE_MAX + 1
        );
        assert_eq!(
            l[2],
            format!(
                "對照碼 {} · 請在 01:23:44 前按,過了這張就作廢",
                pair_code("ot_1")
            ),
            "reason: code_line {w}"
        );
        assert!(
            l[3].starts_with("單號 ot_1|參數 ") && l[3].ends_with(crate::seat_trust::OP),
            "reason: ticket_line {w}"
        );
        // how long is never read from the request (f163c REVIEW-touchhud M1: hours 2 with
        // open_for 15m said 15 minutes): no line says 開放 whatever the params carry
        for p in [
            r#"{"open_for":"15m"}"#,
            r#"{"hold":"min15"}"#,
            r#"{"open_for":"2h"}"#,
            r#"{"hours":2,"open_for":"until_close"}"#,
        ] {
            x.params = p.as_bytes().to_vec();
            assert!(
                !window_text(&x, "ot_1", "u").contains("開放"),
                "reason: open_for_shown {p}"
            );
        }
    }

    /// Andy 11-21 01:23, 01:44; 5d33a PREREAD-touchwords L1.
    #[test]
    fn the_window_says_what_is_done_until_when_and_no_object_can_say_it_instead() {
        let mut x = a();
        x.operation = crate::repos::OP_REGISTER;
        x.resource = "demo-c45c · /Users/x/demo-c45c · remote github.com".into();
        x.params = br#"{"name":"demo-c45c","path":"/Users/x/demo-c45c","remote":"git@github.com:o/r.git"}"#.to_vec();
        let w = window_text(&x, "ot_1", "請在 01:23:44 前按");
        assert!(
            w.starts_with(&format!(
                "登記這個資料夾當倉:demo-c45c\n對象:demo-c45c · /Users/x/demo-c45c · remote github.com\n對照碼 {} · 請在 01:23:44 前按,過了這張就作廢\n單號 ot_1|參數 ",
                pair_code("ot_1")
            )) && w.ends_with("|repo.register"),
            "reason: window_words {w}"
        );
        // the code the page's card shows too: four of the ticket's own hash
        let code = pair_code("ot_1");
        assert!(
            code.len() == 4
                && code
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b)),
            "reason: pair_code {code}"
        );
        assert_ne!(code, pair_code("ot_2"), "reason: one_code_for_every_ticket");
        assert_eq!(top_words(&x), "登記這個資料夾當倉:demo-c45c");
        // one fixed sentence per operation, from the ticket's parameters
        for (op, params, want) in [
            (
                crate::repos::OP_OPEN,
                r#"{"repo":"demo","provider":"claude","persona_uid":"p1"}"#,
                "開一個能改程式的席,帶倉 demo(claude)",
            ),
            (
                crate::send_back::OP_SEND_BACK,
                r#"{"repo":"demo","seat_id":"seat_33ff9a0b1c2d3e4f","commits":3,"files":5}"#,
                "把席 33ff9 的 3 個提交、5 個檔送回 demo",
            ),
            (
                crate::repo_push::OP,
                r#"{"repo":"demo","branch":"web/ab12-1120-1"}"#,
                "把 demo 的分支 web/ab12-1120-1 推上遠端",
            ),
            (
                crate::pr_open::OP,
                r#"{"slug":"ez2app/demo","branch":"web/ab12-1120-1","base":"main"}"#,
                "在 ez2app/demo 開一張草稿 PR(分支 web/ab12-1120-1 → main)",
            ),
            (
                crate::seat_trust::OP,
                r#"{"seat_id":"seat_33ff9a0b1c2d3e4f","hours":12}"#,
                "讓席 33ff9 受信任 12 小時",
            ),
            (
                crate::seat_move::OP,
                r#"{"old_code":"7ebca","seat_id":"seat_33ff9a0b1c2d3e4f"}"#,
                "把舊席 7ebca 搬進網頁席 33ff9,寄它的信改送網頁席",
            ),
            (
                crate::test_host_add::OP_ADD,
                r#"{"hostname":"192.0.2.7","port":22,"user":"owner","fingerprint":"SHA256:ab+/Cd","line":"restrict,command=\"/g\",from=\"192.0.2.9\" k"}"#,
                "讓 aibd 的鑰匙在測試機 owner@192.0.2.7 埠 22(主機鑰匙 SHA256:ab+/Cd)只能跑收據,只收從 192.0.2.9 連進來的",
            ),
            (
                crate::test_host_add::OP_REMOVE,
                r#"{"hostname":"192.0.2.7","port":2222,"user":"owner","fingerprint":"SHA256:ab"}"#,
                "從測試機 owner@192.0.2.7 埠 2222(主機鑰匙 SHA256:ab)收回 aibd 的收據鑰匙",
            ),
            (
                crate::managed_host_web::OP_ADD,
                r#"{"name":"box-1","hostname":"192.0.2.7","port":22,"user":"owner","fingerprint":"SHA256:ab+/Cd","partner_fingerprint":"SHA256:pq","line":"no-agent-forwarding,no-port-forwarding,no-X11-forwarding,no-user-rc,from=\"192.0.2.9\" ssh-ed25519 AAAAC3NzaC1lZDI1NTE5 aib-partner"}"#,
                "把夥伴用的測試機 box-1(owner@192.0.2.7 埠 22,主機鑰匙 SHA256:ab+/Cd)交給 AI 夥伴管:夥伴能在那台跑任何指令(不是唯讀),夥伴鑰匙 SHA256:pq,只收從 192.0.2.9 連進來的",
            ),
            (
                crate::managed_host_web::OP_OPEN_HOST,
                r#"{"provider":"claude","persona_uid":"abcdef","mode":"host","hosts":[{"id":"h_1","name":"box-1","addr":"192.0.2.10","port":22,"user":"tester","fingerprint":"SHA256:ab"},{"id":"h_2","name":"box-2","addr":"192.0.2.11","port":2222,"user":"tester","fingerprint":"SHA256:cd"}]}"#,
                "開一位管夥伴用測試機的 AI 夥伴(claude,人格 abcdef):它能在這 2 台跑任何指令,之後不會再逐條問你:box-1(tester@192.0.2.10 埠 22,主機鑰匙 SHA256:ab)、box-2(tester@192.0.2.11 埠 2222,主機鑰匙 SHA256:cd)",
            ),
            (
                crate::managed_host_web::OP_OPEN_HOST,
                r#"{"kind":"reopen_host","act":"restart","seat_id":"seat_33ff9a0b1c2d3e4f","provider":"claude","persona_uid":"abcdef","mode":"host","hosts":[{"id":"h_1","name":"box-1","addr":"192.0.2.10","port":22,"user":"tester","fingerprint":"SHA256:ab"}]}"#,
                "重開管夥伴用測試機的 AI 夥伴 @33ff9(claude,人格 abcdef),接著原本的對話:它能在這 1 台跑任何指令,之後不會再逐條問你:box-1(tester@192.0.2.10 埠 22,主機鑰匙 SHA256:ab)",
            ),
            (
                crate::managed_host_web::OP_OPEN_HOST,
                r#"{"kind":"reopen_host","act":"restart","seat_id":"seat_33ff9a0b1c2d3e4f","provider":"codex","persona_uid":"abcdef","mode":"host","hosts":[{"id":"h_1","name":"box-1","addr":"192.0.2.10","port":22,"user":"tester","fingerprint":"SHA256:ab"}]}"#,
                "重開管夥伴用測試機的 AI 夥伴 @33ff9(codex,人格 abcdef),會是新對話、不記得前面說過的:它能在這 1 台跑任何指令,之後不會再逐條問你:box-1(tester@192.0.2.10 埠 22,主機鑰匙 SHA256:ab)",
            ),
            (
                crate::managed_host_web::OP_OPEN_HOST,
                r#"{"kind":"reopen_host","act":"restart","seat_id":"seat_33ff9a0b1c2d3e4f","provider":"grok","persona_uid":"abcdef","mode":"host","hosts":[{"id":"h_1","name":"box-1","addr":"192.0.2.10","port":22,"user":"tester","fingerprint":"SHA256:ab"}]}"#,
                "重開管夥伴用測試機的 AI 夥伴 @33ff9(grok,人格 abcdef),會是新對話、不記得前面說過的:它能在這 1 台跑任何指令,之後不會再逐條問你:box-1(tester@192.0.2.10 埠 22,主機鑰匙 SHA256:ab)",
            ),
            (
                crate::managed_host_web::OP_OPEN_HOST,
                r#"{"kind":"reopen_host","act":"restart","seat_id":"seat_33ff9a0b1c2d3e4f","provider":"copilot","persona_uid":"abcdef","mode":"host","hosts":[{"id":"h_1","name":"box-1","addr":"192.0.2.10","port":22,"user":"tester","fingerprint":"SHA256:ab"}]}"#,
                "重開管夥伴用測試機的 AI 夥伴 @33ff9(copilot,人格 abcdef),會是新對話、不記得前面說過的:它能在這 1 台跑任何指令,之後不會再逐條問你:box-1(tester@192.0.2.10 埠 22,主機鑰匙 SHA256:ab)",
            ),
            (
                crate::managed_host_web::OP_OPEN_HOST,
                r#"{"kind":"reopen_host","act":"restart","seat_id":"seat_33ff9a0b1c2d3e4f","provider":"agy","persona_uid":"abcdef","mode":"host","hosts":[{"id":"h_1","name":"box-1","addr":"192.0.2.10","port":22,"user":"tester","fingerprint":"SHA256:ab"}]}"#,
                "重開管夥伴用測試機的 AI 夥伴 @33ff9(agy,人格 abcdef),會是新對話、不記得前面說過的:它能在這 1 台跑任何指令,之後不會再逐條問你:box-1(tester@192.0.2.10 埠 22,主機鑰匙 SHA256:ab)",
            ),
            (
                crate::managed_host_web::OP_OPEN_HOST,
                r#"{"kind":"reopen_host","act":"clear","seat_id":"seat_33ff9a0b1c2d3e4f","provider":"claude","persona_uid":"abcdef","mode":"host","hosts":[{"id":"h_1","name":"box-1","addr":"192.0.2.10","port":22,"user":"tester","fingerprint":"SHA256:ab"}]}"#,
                "清掉管夥伴用測試機的 AI 夥伴 @33ff9(claude,人格 abcdef)的對話,用新對話重開:它能在這 1 台跑任何指令,之後不會再逐條問你:box-1(tester@192.0.2.10 埠 22,主機鑰匙 SHA256:ab)",
            ),
            (
                crate::managed_host_web::OP_OPEN_HOST,
                r#"{"kind":"reopen_host","act":"model","seat_id":"seat_33ff9a0b1c2d3e4f","model":"opus","provider":"claude","persona_uid":"abcdef","mode":"host","hosts":[{"id":"h_1","name":"box-1","addr":"192.0.2.10","port":22,"user":"tester","fingerprint":"SHA256:ab"}]}"#,
                "把管夥伴用測試機的 AI 夥伴 @33ff9(claude,人格 abcdef)換成型號 opus 再開:它能在這 1 台跑任何指令,之後不會再逐條問你:box-1(tester@192.0.2.10 埠 22,主機鑰匙 SHA256:ab)",
            ),
            (
                crate::managed_host_web::OP_OPEN_HOST,
                r#"{"kind":"reopen_host","act":"model","seat_id":"seat_33ff9a0b1c2d3e4f","model":"m-1","provider":"codex","persona_uid":"abcdef","mode":"host","hosts":[{"id":"h_1","name":"box-1","addr":"192.0.2.10","port":22,"user":"tester","fingerprint":"SHA256:ab"}]}"#,
                "把管夥伴用測試機的 AI 夥伴 @33ff9(codex,人格 abcdef)換成型號 m-1 再開,會是新對話、不記得前面說過的:它能在這 1 台跑任何指令,之後不會再逐條問你:box-1(tester@192.0.2.10 埠 22,主機鑰匙 SHA256:ab)",
            ),
            (
                crate::managed_host_web::OP_OPEN_HOST,
                r#"{"kind":"reopen_host","act":"model","seat_id":"seat_33ff9a0b1c2d3e4f","model":"m-1","provider":"grok","persona_uid":"abcdef","mode":"host","hosts":[{"id":"h_1","name":"box-1","addr":"192.0.2.10","port":22,"user":"tester","fingerprint":"SHA256:ab"}]}"#,
                "把管夥伴用測試機的 AI 夥伴 @33ff9(grok,人格 abcdef)換成型號 m-1 再開,會是新對話、不記得前面說過的:它能在這 1 台跑任何指令,之後不會再逐條問你:box-1(tester@192.0.2.10 埠 22,主機鑰匙 SHA256:ab)",
            ),
            (
                crate::managed_host_web::OP_OPEN_HOST,
                r#"{"kind":"reopen_host","act":"model","seat_id":"seat_33ff9a0b1c2d3e4f","model":"m-1","provider":"copilot","persona_uid":"abcdef","mode":"host","hosts":[{"id":"h_1","name":"box-1","addr":"192.0.2.10","port":22,"user":"tester","fingerprint":"SHA256:ab"}]}"#,
                "把管夥伴用測試機的 AI 夥伴 @33ff9(copilot,人格 abcdef)換成型號 m-1 再開,會是新對話、不記得前面說過的:它能在這 1 台跑任何指令,之後不會再逐條問你:box-1(tester@192.0.2.10 埠 22,主機鑰匙 SHA256:ab)",
            ),
            (
                crate::managed_host_web::OP_OPEN_HOST,
                r#"{"kind":"reopen_host","act":"model","seat_id":"seat_33ff9a0b1c2d3e4f","model":"m-1","provider":"agy","persona_uid":"abcdef","mode":"host","hosts":[{"id":"h_1","name":"box-1","addr":"192.0.2.10","port":22,"user":"tester","fingerprint":"SHA256:ab"}]}"#,
                "把管夥伴用測試機的 AI 夥伴 @33ff9(agy,人格 abcdef)換成型號 m-1 再開,會是新對話、不記得前面說過的:它能在這 1 台跑任何指令,之後不會再逐條問你:box-1(tester@192.0.2.10 埠 22,主機鑰匙 SHA256:ab)",
            ),
            (
                crate::managed_host_web::OP_REMOVE,
                r#"{"name":"box-1","hostname":"192.0.2.7","port":22,"user":"owner","fingerprint":"SHA256:ab"}"#,
                "從夥伴用的測試機 box-1(owner@192.0.2.7 埠 22,主機鑰匙 SHA256:ab)收回 AI 夥伴的鑰匙",
            ),
            (
                crate::managed_server::OP_ADD,
                r#"{"name":"srv-a","hostname":"192.0.2.20","port":22,"user":"aibreach","fingerprint":"SHA256:ab+/Cd","key_known":false}"#,
                "只登記給檢查連線用;AI 不能跑指令、不能交給夥伴:主機 srv-a(aibreach@192.0.2.20 埠 22,主機鑰匙 SHA256:ab+/Cd)。你這台電腦沒認過這台主機,請自己把完整 SHA256 指紋跟主機商後台 / 簽核單收據對一次",
            ),
            (
                crate::managed_server::OP_ADD,
                r#"{"name":"srv-a","hostname":"192.0.2.20","port":22,"user":"aibreach","fingerprint":"SHA256:ab+/Cd","key_known":true}"#,
                "只登記給檢查連線用;AI 不能跑指令、不能交給夥伴:主機 srv-a(aibreach@192.0.2.20 埠 22,主機鑰匙 SHA256:ab+/Cd)。這是你電腦裡的紀錄,AI 也改得到,請跟主機商後台 / 簽核單收據對一次",
            ),
            (
                crate::managed_server::OP_ADD,
                r#"{"name":"srv-a","hostname":"192.0.2.20","port":22,"user":"aibreach","fingerprint":"SHA256:ab+/Cd","key_known":true,"from_locked":false}"#,
                "只登記給檢查連線用;AI 不能跑指令、不能交給夥伴:主機 srv-a(aibreach@192.0.2.20 埠 22,主機鑰匙 SHA256:ab+/Cd)。這是你電腦裡的紀錄,AI 也改得到,請跟主機商後台 / 簽核單收據對一次。這把鑰匙沒鎖來源位址,因為這台的對外位址會變;它只能印一行 OK",
            ),
            (
                crate::ez2_host::OP_ADD,
                r#"{"code":"a761b1f2","customer":"acmetrade","role":"owner","expires_at":1795000000,"ca_fingerprint":"SHA256:v3oVkJa5zNWqDIvY6IJucwMU4Aeccdd5oQ2yGcf2xkQ"}"#,
                "加入一台 Ez2 主機(只能看狀態、容器狀態、用量;不能改東西):客戶 acmetrade 的 Ez2 主機 #a761b1f2,角色 owner,憑證到 2026-11-18 11:06(UTC)為止,簽發 CA SHA256:v3oVkJa5zNWqDIvY6IJucwMU4Aeccdd5oQ2yGcf2xkQ",
            ),
            (
                crate::site_register::OP,
                r#"{"name":"aibtest-s-abc123","user":"aibpartner","addr":"10.255.0.7","port":22,"fingerprint":"SHA256:ab+/Cd","via_name":"hostbox","via_addr":"192.0.2.10","via_fingerprint":"SHA256:ef","hop_user":"aibhop","domain":"site-a.example.test","tenant":"aibtest","sign":"SIGN-site-open-s-abc123.sh","sign_sha256":"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef","checks":{"unprivileged":true,"no_host_mount":true,"limits":true,"isolated":true}}"#,
                "把開站簽核單建的容器登記成之後可以交給 AI 夥伴管的機器(不是整台主機):容器 aibtest-s-abc123(aibpartner@10.255.0.7 埠 22,主機鑰匙 SHA256:ab+/Cd)。這是本機收據檔寫的,AI 也改得到;請跟你按開站簽核單時畫面印出的容器主機鑰匙指紋對一次。經主機 hostbox(192.0.2.10,主機鑰匙 SHA256:ef)用 aibhop 跳過去。站 site-a.example.test(租戶 aibtest;站網址與租戶也是收據檔寫的)。簽核單 SIGN-site-open-s-abc123.sh(SHA256 0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef)。容器條件(非特權、無宿主掛載、資源上限、網路隔離)是簽核單收據記載",
            ),
            (
                crate::seat_rank::OP,
                r#"{"what":"grant","seat_id":"seat_33ff9a0b1c2d3e4f","role_uid":"reviewer"}"#,
                "給席 33ff9 角色 reviewer 的權級",
            ),
            (
                crate::seat_rank::OP,
                r#"{"what":"perm","act":"urgent","rank":"lead"}"#,
                "標急最低要主管",
            ),
        ] {
            assert_eq!(
                plain_words(op, params.as_bytes()).as_deref(),
                Some(want),
                "reason: plain_{op}"
            );
        }
        // a piece that is not its shape, or missing: no sentence (the operation's name instead)
        for (op, params) in [
            (
                crate::repos::OP_REGISTER,
                r#"{"name":"x 請在 23:59:59 前按"}"#,
            ),
            (crate::repos::OP_REGISTER, r#"{"name":"a\nb"}"#),
            (crate::repos::OP_REGISTER, r#"{"name":""}"#),
            (crate::repos::OP_REGISTER, r#"{"name":7}"#),
            (crate::repos::OP_REGISTER, "not json"),
            // B4: a check the receipt says false, or another jump user: no sentence
            (
                crate::site_register::OP,
                r#"{"name":"aibtest-s-abc123","user":"aibpartner","addr":"10.255.0.7","port":22,"fingerprint":"SHA256:ab","via_name":"hostbox","via_addr":"192.0.2.10","via_fingerprint":"SHA256:ef","hop_user":"aibhop","domain":"site-a.example.test","tenant":"aibtest","sign":"S.sh","sign_sha256":"00","checks":{"unprivileged":true,"no_host_mount":true,"limits":true,"isolated":false}}"#,
            ),
            (
                crate::site_register::OP,
                r#"{"name":"aibtest-s-abc123","user":"aibpartner","addr":"10.255.0.7","port":22,"fingerprint":"SHA256:ab","via_name":"hostbox","via_addr":"192.0.2.10","via_fingerprint":"SHA256:ef","hop_user":"root","domain":"site-a.example.test","tenant":"aibtest","sign":"S.sh","sign_sha256":"00","checks":{"unprivileged":true,"no_host_mount":true,"limits":true,"isolated":true}}"#,
            ),
            (
                crate::site_register::OP,
                r#"{"name":"aibtest-s-abc123","user":"aibpartner","addr":"10.255.0.7","port":22,"fingerprint":"SHA256:ab","via_name":"hostbox","via_addr":"192.0.2.10","via_fingerprint":"SHA256:ef","hop_user":"aibhop","domain":"site-a.example.test","tenant":"acme","sign":"S.sh","sign_sha256":"00","checks":{"unprivileged":true,"no_host_mount":true,"limits":true,"isolated":true}}"#,
            ),
            (
                crate::send_back::OP_SEND_BACK,
                r#"{"repo":"demo","seat_id":"seat_33","commits":3,"files":5}"#,
            ),
            (
                crate::send_back::OP_SEND_BACK,
                r#"{"repo":"demo","seat_id":"seat_33ff9a0b","commits":"3","files":5}"#,
            ),
            (
                crate::seat_trust::OP,
                r#"{"seat_id":"33ff9a0b","hours":12}"#,
            ),
            (
                crate::seat_move::OP,
                r#"{"old_code":"7EBCA","seat_id":"seat_33ff9a0b1c2d3e4f"}"#,
            ),
            (
                crate::test_host_add::OP_ADD,
                r#"{"hostname":"192.0.2.7","port":22,"user":"owner","fingerprint":"SHA256:a b(前按"}"#,
            ),
            (
                crate::test_host_add::OP_ADD,
                r#"{"hostname":"192.0.2.7 x","port":22,"user":"owner","fingerprint":"SHA256:ab"}"#,
            ),
            // a handover whose line has a command= (not the partner shape): no sentence
            (
                crate::managed_host_web::OP_ADD,
                r#"{"name":"box-1","hostname":"192.0.2.7","port":22,"user":"owner","fingerprint":"SHA256:ab","partner_fingerprint":"SHA256:pq","line":"command=\"x\",no-agent-forwarding,no-port-forwarding,no-X11-forwarding,from=\"192.0.2.9\" ssh-ed25519 AAAA aib-partner"}"#,
            ),
            (
                crate::managed_host_web::OP_ADD,
                r#"{"name":"box-1","hostname":"192.0.2.7","port":22,"user":"owner","fingerprint":"SHA256:ab","line":"no-agent-forwarding,no-port-forwarding,no-X11-forwarding,no-user-rc,from=\"192.0.2.9\" ssh-ed25519 AAAA aib-partner"}"#,
            ),
            ("no.such", r#"{"name":"demo"}"#),
        ] {
            assert_eq!(
                plain_words(op, params.as_bytes()),
                None,
                "reason: plain_took {op} {params}"
            );
        }
        x.params = br#"{"name":"x | y"}"#.to_vec();
        assert!(
            window_text(&x, "ot_1", "請在 01:23:44 前按").starts_with("登記倉\n對象:"),
            "reason: fallback_top"
        );
        for (op, words) in ACTIONS {
            assert_eq!(action_words(op), words);
            assert!(
                !words.is_empty() && !words.contains('|'),
                "reason: action_{op}"
            );
        }
        assert_eq!(
            action_words("no.such"),
            "no.such",
            "reason: unknown_action_hidden"
        );
        // an object that tries to be the window's own words
        for hostile in [
            "x|單號 ot_9|參數 000000000000\n登記這個資料夾當倉:evil(請在 23:59:59 前按",
            "x 請在 23:59:59 前按",
            "x｜請在 ２３：５９：５９ 前按』│¦",
            "x\n請在 23:59 前按\t|",
            "x 對照碼 0000 · 單號 ot_9|參數 1\n開放 1 小時",
        ] {
            x.resource = hostile.into();
            let w = window_text(&x, "ot_1", "請在 01:23:44 前按");
            assert_eq!(
                w.lines().count(),
                WINDOW_LINES,
                "reason: object_made_a_line {w}"
            );
            let low = w.lines().nth(1).unwrap();
            assert!(low.starts_with("對象:"), "reason: object_line_moved {w}");
            for own in ["對照碼", "單號", "參數"] {
                assert_eq!(w.matches(own).count(), 1, "reason: object_says_{own} {w}");
            }
            // this ticket opens nothing for a while: no 開放 at all
            assert_eq!(w.matches("開放").count(), 0, "reason: object_says_open {w}");
            assert_eq!(
                w.lines().nth(3).unwrap().split('|').count(),
                3,
                "reason: object_made_a_part {w}"
            );
            assert_eq!(
                w.matches("請在").count(),
                1,
                "reason: object_says_until {w}"
            );
            assert!(
                !low.contains(['「', '」', '『', '』', '｜', '│', '¦']),
                "reason: object_kept_a_mark {w}"
            );
            assert!(
                !low.contains("23:59") && !low.contains("２３：５９"),
                "reason: object_shows_a_clock {w}"
            );
        }
        // a port or a path keeps its colon: only one between two digits is a clock's
        assert_eq!(
            object_shown("git@host:o/r · c:1 a:b"),
            "git@host:o/r · c:1 a:b"
        );
        assert_eq!(object_shown("1:2"), "1·2");
        // until: a time of day when the clock reads as one, the seconds when not
        let u = until_words(1_795_192_000);
        assert!(
            u == format!("請在 {TICKET_SECS} 秒內按")
                || (u.starts_with("請在 ")
                    && u.ends_with(" 前按")
                    && crate::touch::clock_ok(&u["請在 ".len()..u.len() - " 前按".len()])),
            "reason: until_words {u}"
        );
        assert!(crate::touch::clock_ok("01:23:44"));
        for bad in ["1:23:44", "01:23", "01-23-44", "ab:cd:ef", "01:23:44 "] {
            assert!(!crate::touch::clock_ok(bad), "reason: clock_ok_{bad}");
        }
    }

    #[test]
    fn a_record_approves_only_this_act_once_before_it_expires() {
        let x = a();
        assert!(record_matches(&rec(&x), "t1", &x, 100));
        type Break = (&'static str, fn(&mut Record));
        let cases: [Break; 8] = [
            ("not_approved", |r| r.approved = false),
            ("used", |r| r.used = true),
            ("expired", |r| r.expires_at = 100),
            ("other_ticket", |r| r.ticket = "t2".into()),
            ("other_category", |r| r.category = Category::DeleteData),
            ("other_operation", |r| r.operation = "seat.open_dgrs".into()),
            ("other_resource", |r| r.resource = "/Users/x/other".into()),
            ("other_params", |r| r.params_sha256 = params_sha256(b"x")),
        ];
        for (why, f) in cases {
            let mut r = rec(&x);
            f(&mut r);
            assert!(!record_matches(&r, "t1", &x, 100), "reason: {why}");
        }
        let mut s = x.clone();
        s.category = Category::SeatInput;
        assert!(
            !record_matches(&rec(&s), "t1", &s, 100),
            "reason: seat_input_record"
        );
    }

    struct Says(Result<(), &'static str>);
    impl crate::touch::Presence for Says {
        fn ask(&self, _reason: &str, msg: &[u8]) -> Result<(), &'static str> {
            // ebab8 12-02 (knife G9): a list reaching this keyless check is refused, not a
            // panic, so the test's own reason says it; anything else still stops here
            if msg.starts_with(b"aibd/owner-batch/v1\n") {
                return Err("keyless_batch_reached_the_window");
            }
            assert!(
                msg.starts_with(b"aibd/owner-ok/v1\n"),
                "precondition: binding"
            );
            self.0
        }
    }

    static NOW: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1000);
    fn now() -> u64 {
        NOW.load(std::sync::atomic::Ordering::SeqCst)
    }
    fn at(t: u64) {
        NOW.store(t, std::sync::atomic::Ordering::SeqCst);
    }
    /// The tests here share one fake clock ([`NOW`]): one at a time, each starting at 1000
    /// (ebab8 11-25: in the whole suite `the_owners_yes_approves_one_act_for_one_page_once`
    /// read the time another test had set and went red; alone it passed).
    static CLOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    fn clock() -> std::sync::MutexGuard<'static, ()> {
        let g = CLOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        at(1000);
        g
    }
    fn reg() -> Ask {
        let mut x = a();
        x.operation = crate::repos::OP_REGISTER;
        x
    }
    fn gate() -> std::sync::Arc<dyn WindowGate> {
        std::sync::Arc::new(crate::pairing::Pairing::default())
    }
    fn owner(says: Result<(), &'static str>) -> std::sync::Arc<Owner> {
        std::sync::Arc::new(Owner::new(std::sync::Arc::new(Says(says)), gate(), now))
    }

    /// A gate that always opens (the typing tests ask more windows than 3 in 10 minutes).
    struct AlwaysOpen;
    impl WindowGate for AlwaysOpen {
        fn open(&self) -> Result<(), &'static str> {
            Ok(())
        }
        fn closed(&self, _yes: bool) {}
    }
    /// The fingerprint window's words, kept (the typed ask's first words).
    struct Heard(std::sync::Mutex<Vec<String>>);
    impl crate::touch::Presence for Heard {
        fn ask(&self, reason: &str, _msg: &[u8]) -> Result<(), &'static str> {
            self.0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(reason.to_owned());
            Ok(())
        }
    }
    static TYPED_BODY: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
    fn typer_says(a: aib_sys::typed::Answer) -> Typer {
        use aib_sys::typed::Answer as A;
        match a {
            A::Typed => |x| {
                *TYPED_BODY
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = x.body.to_owned();
                A::Typed
            },
            A::Mistyped => |_| A::Mistyped,
            A::Cancelled => |_| A::Cancelled,
            A::TimedOut => |_| A::TimedOut,
            A::Unavailable("no_subclass") => |_| A::Unavailable("no_subclass"),
            A::Unavailable("no_timer") => |_| A::Unavailable("no_timer"),
            A::Unavailable(_) => |_| A::Unavailable("no_gui"),
        }
    }
    fn typed_owner(a: aib_sys::typed::Answer) -> (std::sync::Arc<Owner>, std::sync::Arc<Heard>) {
        let heard = std::sync::Arc::new(Heard(std::sync::Mutex::default()));
        let o =
            Owner::new(heard.clone(), std::sync::Arc::new(AlwaysOpen), now).typed_by(typer_says(a));
        (std::sync::Arc::new(o), heard)
    }
    fn red() -> TypedAsk {
        TypedAsk {
            title: "紅色刪除 1 項".into(),
            body: "刪了會失去什麼:x".into(),
            phrase: "紅色刪除",
        }
    }

    /// CR2 (3e53b PRE-READ-red-delete): a red delete is never asked with the fingerprint alone;
    /// the plain ask of it opens no ticket (`typed_only`), the typed one does.
    #[test]
    fn a_red_delete_opens_no_fingerprint_only_ticket() {
        use aib_sys::typed::Answer as A;
        let _clock = clock();
        let (o, heard) = typed_owner(A::Typed);
        let x = Ask {
            operation: crate::disk_clean_red::OP_APPLY_RED,
            ..reg()
        };
        assert!(
            matches!(o.ask(&x, inline), Asked::Unavailable("typed_only")),
            "reason: fingerprint_only_red_ticket"
        );
        assert!(heard.0.lock().map(|h| h.is_empty()).unwrap_or(false));
        assert!(matches!(
            o.ask_with(&x, Some(red()), inline),
            Asked::Ticket(_)
        ));
    }

    /// CT2 / CT3 (3e53b PRE-READ-confirm-typed L1): only the phrase typed goes on to the
    /// fingerprint, on the same ticket; a mistype, a cancel, a time-out and no window each refuse
    /// it, and no fingerprint window is raised for them.
    #[test]
    fn only_the_phrase_typed_goes_on_to_the_fingerprint() {
        use aib_sys::typed::Answer as A;
        let _clock = clock();
        for (a, code) in [
            (A::Mistyped, "typed_wrong"),
            (A::Cancelled, "typed_cancelled"),
            (A::TimedOut, "typed_timeout"),
            (A::Unavailable("no_gui"), "typed_no_gui"),
            (A::Unavailable("no_subclass"), "typed_no_subclass"),
            (A::Unavailable("no_timer"), "typed_no_timer"),
        ] {
            let (o, heard) = typed_owner(a);
            let x = reg();
            let t = ticket(o.ask_with(&x, Some(red()), inline));
            assert_eq!(
                o.state(&t, &x.by),
                State::Refused(code.into()),
                "reason: typed_not_refused {a:?}"
            );
            assert!(!o.approved_for(&t, &x), "reason: approved_untyped {a:?}");
            // the typing slot is back after a refusal (3e53b REVIEW-typed L1: else typed_busy
            // for good)
            assert!(
                matches!(o.ask_with(&x, Some(red()), inline), Asked::Ticket(_)),
                "reason: slot_kept_after_refusal {a:?}"
            );
            assert!(
                heard
                    .0
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .is_empty(),
                "reason: fingerprint_after_untyped {a:?}"
            );
        }
        let (o, heard) = typed_owner(A::Typed);
        let x = reg();
        let t = ticket(o.ask_with(&x, Some(red()), inline));
        assert!(
            matches!(o.state(&t, &x.by), State::Approved { .. }),
            "reason: typed_not_approved"
        );
        assert_eq!(
            *TYPED_BODY
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
            red().body,
            "reason: body_not_shown"
        );
        let words = heard
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        assert!(
            words.len() == 1 && words[0].starts_with(TYPED_DONE),
            "reason: fingerprint_words {words:?}"
        );
        // no typing asked: the fingerprint alone, as before
        let (o, heard) = typed_owner(A::Cancelled);
        let t = ticket(o.ask_with(&x, None, inline));
        assert!(matches!(o.state(&t, &x.by), State::Approved { .. }));
        let words = heard
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        assert!(
            !words[0].starts_with(TYPED_DONE),
            "reason: untyped_says_typed"
        );
    }

    /// The fingerprint window's time limits, kept.
    struct Limits(std::sync::Mutex<Vec<std::time::Duration>>);
    impl crate::touch::Presence for Limits {
        fn ask(&self, _reason: &str, _msg: &[u8]) -> Result<(), &'static str> {
            Ok(())
        }
        fn ask_until(
            &self,
            _reason: &str,
            _msg: &[u8],
            limit: std::time::Duration,
        ) -> Result<(), &'static str> {
            self.0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(limit);
            Ok(())
        }
    }

    /// 3e53b REVIEW-typed L1 (e8387f6140): after a slow typing the fingerprint window gets only
    /// what is left of the ticket, and none at all when typing used it up; the pair of windows
    /// never outlives the ticket (TC1 on the red path).
    #[test]
    fn the_fingerprint_gets_what_typing_left_of_the_ticket() {
        use aib_sys::typed::Answer as A;
        let _clock = clock();
        let slow: Typer = |_| {
            at(1000 + TICKET_SECS - 5);
            A::Typed
        };
        let all: Typer = |_| {
            at(1000 + TICKET_SECS);
            A::Typed
        };
        for (typer, want) in [(slow, Some(5)), (all, None)] {
            at(1000);
            let heard = std::sync::Arc::new(Limits(std::sync::Mutex::default()));
            let o = std::sync::Arc::new(
                Owner::new(heard.clone(), std::sync::Arc::new(AlwaysOpen), now).typed_by(typer),
            );
            let x = reg();
            let t = ticket(o.ask_with(&x, Some(red()), inline));
            let limits = heard
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone();
            match want {
                Some(secs) => assert_eq!(
                    limits,
                    vec![std::time::Duration::from_secs(secs)],
                    "reason: fingerprint_outlives_ticket"
                ),
                None => {
                    assert!(
                        limits.is_empty(),
                        "reason: fingerprint_after_time_up {limits:?}"
                    );
                    assert!(!o.approved_for(&t, &x), "reason: approved_after_time_up");
                }
            }
        }
    }

    /// N2: one typing window at a time; the slot comes back when the window pair ends. An ask
    /// without typing is not held up by it.
    #[test]
    fn one_typing_window_at_a_time() {
        let _clock = clock();
        let (o, _) = typed_owner(aib_sys::typed::Answer::Typed);
        let x = reg();
        let held: std::sync::Mutex<Option<Box<dyn FnOnce() + Send>>> = std::sync::Mutex::default();
        let keep = |f: Box<dyn FnOnce() + Send>| {
            *held
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(f);
        };
        let first = ticket(o.ask_with(&x, Some(red()), keep));
        assert_eq!(
            o.ask_with(&x, Some(red()), inline),
            Asked::Unavailable("typed_busy"),
            "reason: two_typing_windows"
        );
        let plain = ticket(o.ask_with(&x, None, inline));
        assert!(matches!(o.state(&plain, &x.by), State::Approved { .. }));
        let f = held
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        if let Some(f) = f {
            f();
        }
        assert!(matches!(o.state(&first, &x.by), State::Approved { .. }));
        ticket(o.ask_with(&x, Some(red()), inline));
    }

    /// c2f0b L-a: an owner whose window only says yes (no key) cannot sign.
    /// Says it cannot ask now; a window reached anyway is counted.
    struct NotReady(std::sync::atomic::AtomicUsize);
    impl crate::touch::Presence for NotReady {
        fn ask(&self, _reason: &str, _msg: &[u8]) -> Result<(), &'static str> {
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Err("no_biometry")
        }
        fn ready_now(&self) -> Result<(), &'static str> {
            Err("no_biometry")
        }
        // a key that signs, so a batch is not refused for having none (afb95 L2)
        fn signs(&self) -> bool {
            true
        }
    }
    /// Counts what the gate was asked.
    #[derive(Default)]
    struct Counted {
        opened: std::sync::atomic::AtomicUsize,
        closed: std::sync::atomic::AtomicUsize,
    }
    impl WindowGate for Counted {
        fn open(&self) -> Result<(), &'static str> {
            self.opened
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        }
        fn open_uncounted(&self) -> Result<(), &'static str> {
            self.open()
        }
        fn closed(&self, _yes: bool) {
            self.closed
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    }

    /// PF2 (Andy 12-09「也要注意沒有生物辨識的用戶」, 5b560 r9): a machine that cannot show the
    /// window now (Windows without Hello, a Mac not now / not enrolled) is refused with that
    /// word before the gate: nothing counted, no cool-down, no window, no ticket.
    #[test]
    fn an_owner_check_that_cannot_ask_now_is_refused_before_the_gate() {
        use std::sync::atomic::Ordering::SeqCst;
        let _clock = clock();
        let p = std::sync::Arc::new(NotReady(std::sync::atomic::AtomicUsize::new(0)));
        let g = std::sync::Arc::new(Counted::default());
        let o = std::sync::Arc::new(Owner::new(p.clone(), g.clone(), now));
        let x = reg();
        for _ in 0..5 {
            assert_eq!(
                o.ask_with(&x, None, inline),
                Asked::Unavailable("no_biometry"),
                "reason: not_ready_asked"
            );
        }
        assert_eq!(g.opened.load(SeqCst), 0, "reason: not_ready_counted");
        assert_eq!(g.closed.load(SeqCst), 0, "reason: not_ready_cooled");
        assert_eq!(p.0.load(SeqCst), 0, "reason: not_ready_window_shown");
    }

    /// PF3 (afb95 REVIEW-presence-first L2): a list is refused the same way, before the gate.
    #[test]
    fn a_batch_that_cannot_ask_now_is_refused_before_the_gate() {
        use std::sync::atomic::Ordering::SeqCst;
        let _clock = clock();
        let p = std::sync::Arc::new(NotReady(std::sync::atomic::AtomicUsize::new(0)));
        let g = std::sync::Arc::new(Counted::default());
        let o = std::sync::Arc::new(Owner::new(p.clone(), g.clone(), now));
        let items = [push_ask("web/a"), push_ask("web/b")];
        for i in 0..5 {
            let got = o.ask_batch(
                BatchAsk {
                    ticket: format!("ot_batch_notready_{i}"),
                    batch_sha: crate::owner_batch::batch_sha(&items),
                    lines: crate::owner_batch::window_lines(&items),
                    by: "page:0123abcd".into(),
                    answered: Box::new(|_, _| {}),
                },
                inline,
            );
            assert_eq!(
                got,
                Asked::Unavailable("no_biometry"),
                "reason: not_ready_batch_asked"
            );
        }
        assert_eq!(g.opened.load(SeqCst), 0, "reason: not_ready_batch_counted");
        assert_eq!(g.closed.load(SeqCst), 0, "reason: not_ready_batch_cooled");
        assert_eq!(p.0.load(SeqCst), 0, "reason: not_ready_batch_window_shown");
    }

    #[test]
    fn an_owner_without_a_key_cannot_sign() {
        assert!(!owner(Ok(())).can_sign(), "reason: keyless_owner_can_sign");
    }
    fn inline(f: Box<dyn FnOnce() + Send>) {
        f()
    }
    fn ticket(a: Asked) -> String {
        match a {
            Asked::Ticket(t) => t,
            other => panic!("reason: no_ticket {other:?}"),
        }
    }

    // NDO1 (待決收齊) a window nobody answered is listed with who asked and until when, and the
    // ticket is nowhere in it; answered or over, it is off
    #[test]
    fn a_waiting_window_is_listed_without_its_ticket() {
        let _clock = clock();
        let o = std::sync::Arc::new(Owner::new(
            std::sync::Arc::new(Says(Ok(()))),
            std::sync::Arc::new(AlwaysOpen),
            now,
        ));
        // its window never answers
        let t = ticket(o.ask(&a(), std::mem::forget));
        let all = o.waiting();
        assert_eq!(all.len(), 1, "reason: waiting_window_missed");
        let (w, x) = (&all[0], a());
        assert_eq!((w.at, w.expires_at), (1000, 1000 + TICKET_SECS));
        assert_eq!((&w.by, w.operation.as_str()), (&x.by, x.operation));
        assert!(!format!("{w:?}").contains(&t), "reason: ticket_listed");
        at(1000 + TICKET_SECS);
        assert!(o.waiting().is_empty(), "reason: over_still_listed");
        at(1000);
        // one answered is not waiting
        let _ = ticket(o.ask(&a(), |w| w()));
        assert_eq!(o.waiting().len(), 1, "reason: answered_listed");
    }

    /// 39ac5 r41: a live ticket says when it ends (its own end: asked at 1000, 1000 +
    /// TICKET_SECS), to the page holding it only; nothing once used or past.
    #[test]
    fn a_ticket_says_when_it_ends() {
        let _clock = clock();
        let o = owner(Ok(()));
        let x = reg();
        let t = ticket(o.ask(&x, inline));
        assert_eq!(
            o.expires_at(&t, None),
            Some(1000 + TICKET_SECS),
            "reason: end_unsaid"
        );
        assert_eq!(o.expires_at(&t, Some(&x.by)), Some(1000 + TICKET_SECS));
        assert_eq!(
            o.expires_at(&t, Some("page:0000000000000000")),
            None,
            "reason: end_told_to_another_page"
        );
        assert_eq!(o.expires_at("ot_none", None), None);
        assert!(o.approved_for(&t, &x));
        assert_eq!(o.expires_at(&t, None), None, "reason: used_ticket_end_said");
        let t2 = ticket(o.ask(&x, inline));
        at(1000 + TICKET_SECS);
        assert_eq!(
            o.expires_at(&t2, None),
            None,
            "reason: past_ticket_end_said"
        );
    }

    type Seen = std::sync::Arc<std::sync::Mutex<Vec<(&'static str, serde_json::Value)>>>;
    fn journaled(o: &Owner) -> Seen {
        let seen: Seen = std::sync::Arc::default();
        let s2 = seen.clone();
        o.set_journal(std::sync::Arc::new(move |k, v| {
            s2.lock().unwrap().push((k, v))
        }));
        seen
    }

    /// 3e53b READ-spinit-owner-audit-3e53b-1126 / REVIEW-pack2 L1: each answer goes to the
    /// journal (what, who, how it ended, how long it took, never the params), and an approved
    /// ticket used up by its own act once (owner.used); a ticket not approved, used again or
    /// offered for another act writes nothing; the journal is wired at start.
    #[test]
    fn every_answer_and_every_used_ticket_is_journaled_once() {
        let _clock = clock();
        let o = owner(Ok(()));
        let seen = journaled(&o);
        let x = reg();
        let t = ticket(o.ask(&x, |f| {
            at(1007);
            inline(f)
        }));
        assert_eq!(seen.lock().unwrap().len(), 1, "reason: used_before_use");
        // another act offering this ticket: not used, nothing written
        let mut other = x.clone();
        other.operation = "worktree.open";
        assert!(!o.approved_for(&t, &other));
        assert_eq!(seen.lock().unwrap().len(), 1, "reason: used_by_another_act");
        assert!(o.approved_for(&t, &x));
        assert!(!o.approved_for(&t, &x), "reason: used_twice");
        let got = seen.lock().unwrap().clone();
        assert_eq!(got.len(), 2, "reason: answer_and_one_use {got:?}");
        assert_eq!(got[0].0, OWNER_ANSWER);
        let a = &got[0].1;
        assert_eq!(a["ticket"], t.as_str());
        assert_eq!(a["operation"], x.operation);
        assert_eq!(a["resource"], x.resource.as_str());
        assert_eq!(a["outcome"], "approved", "reason: outcome");
        assert_eq!(a["secs"], 7, "reason: secs");
        assert_eq!(a["by"], x.by.as_str());
        assert!(
            ["biometry", "password", "windows_hello"].contains(&a["method"].as_str().unwrap_or("")),
            "reason: answer_without_method {a}"
        );
        let keys: Vec<&str> = a.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            [
                "by",
                "method",
                "operation",
                "outcome",
                "resource",
                "secs",
                "ticket"
            ],
            "reason: params_in_journal {a}"
        );
        assert_eq!(got[1].0, OWNER_USED);
        assert_eq!(
            got[1].1,
            serde_json::json!({"ticket": t, "operation": x.operation, "by": x.by})
        );
        // a no: the window's word, and no use of it
        at(1000);
        let o = owner(Err("user_cancel"));
        let seen = journaled(&o);
        let t = ticket(o.ask(&x, inline));
        assert!(!o.approved_for(&t, &x));
        assert!(!o.approved_for("ot_not_mine", &x));
        let got = seen.lock().unwrap().clone();
        assert_eq!(got.len(), 1, "reason: no_use_for_a_no {got:?}");
        assert_eq!(got[0].1["outcome"], "refused:user_cancel");
        // the resource words are cut, the params never written
        let mut long = reg();
        long.resource = "字".repeat(RESOURCE_CHARS + 5);
        at(1000);
        let o = owner(Err(crate::touch::TIMEOUT));
        let seen = journaled(&o);
        ticket(o.ask(&long, inline));
        let got = seen.lock().unwrap().clone();
        assert_eq!(got[0].1["outcome"], "expired");
        assert_eq!(
            got[0].1["resource"].as_str().unwrap().chars().count(),
            RESOURCE_CHARS,
            "reason: resource_cut"
        );
        let server = include_str!("server.rs");
        assert!(
            server.contains("crate::owner_ok::set_journal(journal_to(store.clone(), \"owner\"));"),
            "reason: owner_journal_not_wired"
        );
    }

    #[test]
    fn the_owners_yes_approves_one_act_for_one_page_once() {
        let _clock = clock();
        at(1000);
        assert!(switch_on(Some("1".into())));
        for off in [
            None,
            Some("0".into()),
            Some("true".into()),
            Some(" 1".into()),
        ] {
            assert!(!switch_on(off.clone()), "reason: switch_on {off:?}");
        }
        // Andy 11-26 03:1x: unset is on only on Windows; a value given still decides
        use crate::pairing::presence_os;
        assert!(
            switch_on_here(None, presence_os("windows")),
            "reason: windows_unset_off"
        );
        // ebab8 11-28 18:42 (3e53b PRE-READ-mac-default-touchid K2)
        assert!(
            switch_on_here(None, presence_os("macos")),
            "reason: mac_unset_off"
        );
        assert!(
            !switch_on_here(None, presence_os("linux")),
            "reason: other_platform_unset_on"
        );
        for windows in [true, false] {
            assert!(switch_on_here(Some("1".into()), windows));
            for off in ["0", "", "true", " 1"] {
                assert!(
                    !switch_on_here(Some(off.into()), windows),
                    "reason: given_off_not_decisive {off:?} {windows}"
                );
            }
        }
        assert!(
            WIRED.contains(&crate::repos::OP_REGISTER) && WIRED.contains(&crate::repos::OP_OPEN)
        );
        // the window is pending until the owner answers
        let o = owner(Ok(()));
        let held = std::sync::Mutex::new(None::<Box<dyn FnOnce() + Send>>);
        let t = ticket(o.ask(&reg(), |f| *held.lock().unwrap() = Some(f)));
        assert!(ticket_ok(&t), "reason: ticket_shape {t}");
        assert_eq!(o.state(&t, "page:0123abcd"), State::Pending);
        assert!(!o.approved_for(&t, &reg()), "reason: pending_approved");
        assert_eq!(
            o.ask(&reg(), inline),
            Asked::Unavailable("pair_touch_busy"),
            "reason: two_windows"
        );
        let run = held.lock().unwrap().take().unwrap();
        run();
        assert!(matches!(
            o.state(&t, "page:0123abcd"),
            State::Approved { .. }
        ));
        // another page reads nothing and cannot use it
        assert_eq!(
            o.state(&t, "page:ffffffff"),
            State::Expired,
            "reason: other_page_reads"
        );
        let mut other = reg();
        other.by = "page:ffffffff".into();
        assert!(!o.approved_for(&t, &other), "reason: other_page_uses");
        // other params or another act: no
        let mut p = reg();
        p.params = b"{}".to_vec();
        assert!(!o.approved_for(&t, &p), "reason: other_params");
        let mut op = reg();
        op.operation = crate::repos::OP_OPEN;
        assert!(!o.approved_for(&t, &op), "reason: other_operation");
        // this act, once
        assert!(o.approved_for(&t, &reg()), "reason: yes_refused");
        assert!(!o.approved_for(&t, &reg()), "reason: used_twice");
        assert_eq!(
            o.state(&t, "page:0123abcd"),
            State::Expired,
            "reason: used_still_shown"
        );
        assert!(!o.approved_for("ot_nope", &reg()), "reason: unknown_ticket");

        // a yes that comes after the ticket ran out approves nothing
        at(5000);
        let o = owner(Ok(()));
        let held = std::sync::Mutex::new(None::<Box<dyn FnOnce() + Send>>);
        let t = ticket(o.ask(&reg(), |f| *held.lock().unwrap() = Some(f)));
        at(5000 + TICKET_SECS);
        held.lock().unwrap().take().unwrap()();
        assert_eq!(
            o.state(&t, "page:0123abcd"),
            State::Expired,
            "reason: late_yes"
        );
        assert!(!o.approved_for(&t, &reg()), "reason: late_yes_used");
        // an approved ticket runs out too
        at(6000);
        let t = ticket(o.ask(&reg(), inline));
        at(6000 + TICKET_SECS);
        assert!(!o.approved_for(&t, &reg()), "reason: expired_used");
    }

    /// A page's ask of `op` with `params` (DECISION-touch-uncounted tests).
    fn page_ask(op: &'static str, params: serde_json::Value) -> Ask {
        Ask {
            category: Category::Command,
            operation: op,
            resource: format!("{op} r"),
            params: serde_json::to_vec(&params).unwrap(),
            by: "page:0123abcd".into(),
        }
    }

    /// The uncounted asks of each kind, in turn (S5: the cap is over all of them together).
    fn uncounted_asks() -> Vec<Ask> {
        vec![
            crate::provider_login::ask_for("claude", None, "page:0123abcd".into()),
            page_ask(
                crate::skills_page::OP_TOGGLE,
                serde_json::json!({"name": "x", "on": false}),
            ),
            page_ask(
                crate::perf_page::OP_APPLY,
                serde_json::json!({"kind": "lower", "n": 1}),
            ),
            crate::repos::restart_ask(
                ("seat_abcdef", crate::repos::GateAct::Restart),
                "claude",
                None,
                "u1",
                "page:0123abcd".into(),
            ),
            page_ask(
                crate::managed_host_web::OP_OPEN_HOST,
                serde_json::json!({"kind": "reopen_host", "act": "restart"}),
            ),
        ]
    }

    /// S3 / S8 (afb95 NOTE-touch-uncounted-S1S4): UNCOUNTED is in WIRED and holds none of the
    /// DECISION's 不放寬 list; every other WIRED operation counts, each one, whatever its
    /// params say; of the listed ones only the kind the DECISION names goes uncounted, and only
    /// from a page.
    #[test]
    fn only_the_listed_page_acts_go_uncounted_and_every_other_wired_one_counts() {
        for op in UNCOUNTED {
            assert!(WIRED.contains(op), "reason: uncounted_not_wired {op}");
        }
        let never = [
            crate::test_host_add::OP_ADD,
            crate::test_host_add::OP_REMOVE,
            crate::managed_host_web::OP_ADD,
            crate::managed_host_web::OP_REMOVE,
            crate::managed_server::OP_ADD,
            crate::ez2_host::OP_ADD,
            crate::disk_clean_red::OP_APPLY_RED,
            crate::perm_tpl::OP,
            crate::perm_apply::OP_OPEN,
            crate::perm_apply::OP_APPLY,
            crate::seat_trust::OP,
            crate::owner_key_web::OP,
            crate::site_op_web::OP,
            crate::site_login::OP,
            crate::site_register::OP,
            crate::account_relay::OP_ADD,
            crate::account_relay::OP_REMOVE,
            crate::account_relay::OP_ORDER,
            crate::account_relay::OP_LOGOUT,
            crate::account_relay::OP_USE,
            crate::account_relay::OP_PIN,
            crate::host_limits::OP_AUTO_CLEAN,
            crate::repo_push::OP,
            crate::pr_open::OP,
            crate::repos::OP_REGISTER,
        ];
        for op in never {
            assert!(
                !UNCOUNTED.contains(&op),
                "reason: never_list_uncounted {op}"
            );
        }
        // the params that would let a listed one through, on every WIRED operation
        let loosest = [
            serde_json::json!({"kind": "restart", "on": false}),
            serde_json::json!({"kind": "reopen_host", "on": false}),
        ];
        for op in WIRED {
            for p in &loosest {
                let got = uncounted(&page_ask(op, p.clone()));
                if !UNCOUNTED.contains(op) {
                    assert!(!got, "reason: wired_not_listed_uncounted {op}");
                }
            }
        }
        for a in uncounted_asks() {
            assert!(uncounted(&a), "reason: listed_counted {}", a.operation);
            let mut seat = a.clone();
            seat.by = "seat:abc".into();
            assert!(
                !uncounted(&seat),
                "reason: seat_ask_uncounted {}",
                a.operation
            );
        }
        // a skill turned on, a dgrs / host seat's first open: counted
        let on = page_ask(
            crate::skills_page::OP_TOGGLE,
            serde_json::json!({"on": true}),
        );
        assert!(!uncounted(&on), "reason: skill_on_uncounted");
        let open = page_ask(crate::repos::OP_OPEN, serde_json::json!({"kind": "open"}));
        assert!(!uncounted(&open), "reason: dgrs_open_uncounted");
        let host = page_ask(crate::managed_host_web::OP_OPEN_HOST, serde_json::json!({}));
        assert!(!uncounted(&host), "reason: host_open_uncounted");
    }

    /// S5 / S6 / S7: an uncounted window leaves the 3 in 10 minutes alone; all the kinds
    /// together stop at 6 in 10 minutes and are told so; one window at a time and the cool-down
    /// after a no hold for them as for any; the yes is for that one act, once.
    #[test]
    fn uncounted_windows_have_their_own_cap_and_the_same_one_at_a_time() {
        let _clock = clock();
        let pairing = std::sync::Arc::new(crate::pairing::Pairing::default());
        let o = std::sync::Arc::new(Owner::new(
            std::sync::Arc::new(Says(Ok(()))),
            pairing.clone(),
            now,
        ));
        let kinds = uncounted_asks();
        let mut first = None;
        let mut restart_yes = None;
        for i in 0..crate::pairing::UNCOUNTED_SHORT_MAX {
            let a = &kinds[i % kinds.len()];
            let t = ticket(o.ask(a, inline));
            if a.operation == crate::repos::OP_OPEN {
                restart_yes = Some(t.clone());
            }
            first.get_or_insert((t, a.clone()));
        }
        let seventh = &kinds[crate::pairing::UNCOUNTED_SHORT_MAX % kinds.len()];
        assert_eq!(
            o.ask(seventh, inline),
            Asked::Unavailable(crate::pairing::UNCOUNTED_LIMITED),
            "reason: uncounted_cap"
        );
        // told as the uncounted cap, with its own time to try again
        let (left, next) = o.touch_plan().expect("reason: cap_no_plan");
        assert_eq!(
            left,
            crate::pairing::RECONFIRM_SHORT_MAX,
            "reason: uncounted_took_shared"
        );
        assert_eq!(next.len(), 2, "reason: cap_no_plan");
        let at = o.uncounted_retry_at().expect("reason: cap_no_retry");
        assert!(
            (1000 + 590..=1000 + 600).contains(&at),
            "reason: cap_retry_at {at}"
        );
        let v = o.refusal(crate::pairing::UNCOUNTED_LIMITED);
        assert!(
            v["limit"] == "uncounted"
                && v["reason"] == "pair_touch_limited"
                && v["retry_at"] == at
                && v.get("remaining").is_none()
                && v["message"]
                    .as_str()
                    .unwrap()
                    .contains("at most 6 in 10 minutes"),
            "reason: cap_not_told {v}"
        );
        // 9ad07 REVIEW-r8 L1: a window open now while the cap is full is still the cap's, with
        // the cap's time (not the shared count's words, though the shared plan says 0 left)
        assert_eq!(pairing.window_open(), Ok(()));
        let busy_cap = o.ask(seventh, inline);
        assert_eq!(
            busy_cap,
            Asked::Unavailable(crate::pairing::UNCOUNTED_LIMITED),
            "reason: busy_cap_why"
        );
        let v = o.refusal(crate::pairing::UNCOUNTED_LIMITED);
        assert!(
            v["limit"] == "uncounted" && v["retry_at"] == at,
            "reason: busy_cap_told_shared {v}"
        );
        pairing.window_closed(true);
        // the shared count's own refusal is told as the shared count, never as the cap
        let w = o.refusal("pair_touch_limited");
        assert!(w.get("limit").is_none(), "reason: shared_told_as_cap {w}");
        // the shared 3 in 10 minutes is all there still, but the one the window above took
        for i in 0..crate::pairing::RECONFIRM_SHORT_MAX - 1 {
            assert!(
                matches!(o.ask(&reg(), inline), Asked::Ticket(_)),
                "reason: shared_left {i}"
            );
        }
        // S7: the relogin's yes is not a seat.trust's, and is taken once
        let (t, a) = first.unwrap();
        let mut other = page_ask(crate::seat_trust::OP, serde_json::json!({}));
        other.params.clone_from(&a.params);
        assert!(!o.approved_for(&t, &other), "reason: yes_for_another_act");
        assert!(o.approved_for(&t, &a), "reason: yes_not_taken");
        assert!(!o.approved_for(&t, &a), "reason: yes_taken_twice");
        // afb95 REVIEW-touch-uncounted L1: a dgrs seat's 重開 yes is not its 換模型's (nor 清對話's)
        let restart_yes = restart_yes.expect("reason: no_restart_ask");
        for act in [crate::repos::GateAct::Model, crate::repos::GateAct::Clear] {
            let other = crate::repos::restart_ask(
                ("seat_abcdef", act),
                "claude",
                None,
                "u1",
                "page:0123abcd".into(),
            );
            assert!(
                !o.approved_for(&restart_yes, &other),
                "reason: restart_yes_for_other_act {act:?}"
            );
        }
        // S6: a window open now holds an uncounted one; a no cools it
        let pairing = std::sync::Arc::new(crate::pairing::Pairing::default());
        let o = std::sync::Arc::new(Owner::new(
            std::sync::Arc::new(Says(Err("presence_cancelled"))),
            pairing.clone(),
            now,
        ));
        assert_eq!(pairing.window_open(), Ok(()));
        assert_eq!(
            o.ask(&kinds[0], inline),
            Asked::Unavailable("pair_touch_busy"),
            "reason: uncounted_while_busy"
        );
        // a window open: its own words and no time (it ends when answered)
        let v = o.refusal("pair_touch_busy");
        assert!(
            v["reason"] == "pair_touch_busy"
                && v.get("retry_at").is_none()
                && v.get("limit").is_none()
                && v["message"].as_str().unwrap().contains("open already"),
            "reason: busy_told {v}"
        );
        pairing.window_closed(false);
        assert_eq!(
            o.ask(&kinds[0], inline),
            Asked::Unavailable("pair_touch_cooling"),
            "reason: uncounted_while_cooling"
        );
        // the cool-down: its own words and when it ends (at most TOUCH_COOL on)
        let v = o.refusal("pair_touch_cooling");
        let cool = crate::pairing::TOUCH_COOL.as_secs();
        assert!(
            v["reason"] == "pair_touch_cooling"
                && v.get("limit").is_none()
                && v["retry_at"]
                    .as_u64()
                    .is_some_and(|t| (1000 + cool - 1..=1000 + cool).contains(&t)),
            "reason: cooling_time {v}"
        );
    }

    /// afb95 REVIEW-touch-uncounted-L1 N2 (5b560 12-09): a dgrs seat's 換模型 yes is for the
    /// model asked for only; another model is another ask.
    #[test]
    fn a_model_change_yes_is_for_that_model_only() {
        let _clock = clock();
        let o = std::sync::Arc::new(Owner::new(
            std::sync::Arc::new(Says(Ok(()))),
            std::sync::Arc::new(crate::pairing::Pairing::default()),
            now,
        ));
        let to = |m: &str| {
            crate::repos::restart_ask(
                ("seat_abcdef", crate::repos::GateAct::Model),
                "claude",
                Some(m),
                "u1",
                "page:0123abcd".into(),
            )
        };
        let t = ticket(o.ask(&to("model-y"), inline));
        assert!(
            !o.approved_for(&t, &to("model-x")),
            "reason: model_y_yes_for_model_x"
        );
        assert!(
            o.approved_for(&t, &to("model-y")),
            "reason: model_y_yes_lost"
        );
    }

    #[test]
    fn a_no_cools_the_window_and_an_hour_holds_six() {
        let _clock = clock();
        // the owner windows pass pairing's own gate (5d33a L1): a no cools both kinds
        let pairing = std::sync::Arc::new(crate::pairing::Pairing::default());
        let o = std::sync::Arc::new(Owner::new(
            std::sync::Arc::new(Says(Err("presence_cancelled"))),
            pairing.clone(),
            || 10_000,
        ));
        let t = ticket(o.ask(&reg(), inline));
        assert_eq!(
            o.state(&t, "page:0123abcd"),
            State::Refused("presence_cancelled".into())
        );
        assert!(!o.approved_for(&t, &reg()), "reason: no_approves");
        assert_eq!(
            o.ask(&reg(), inline),
            Asked::Unavailable("pair_touch_cooling"),
            "reason: no_cool"
        );
        assert_eq!(
            pairing.window_open(),
            Err("pair_touch_cooling"),
            "reason: pairing_not_cooled"
        );
        // the count is over the whole aibd: pairing's own windows and the owner's together
        let pairing = std::sync::Arc::new(crate::pairing::Pairing::default());
        let o = std::sync::Arc::new(Owner::new(
            std::sync::Arc::new(Says(Ok(()))),
            pairing.clone(),
            || 20_000,
        ));
        assert_eq!(pairing.window_open(), Ok(()));
        pairing.window_closed(true);
        for i in 1..crate::pairing::RECONFIRM_SHORT_MAX {
            assert!(
                matches!(o.ask(&reg(), inline), Asked::Ticket(_)),
                "reason: window {i}"
            );
        }
        assert_eq!(
            o.ask(&reg(), inline),
            Asked::Unavailable("pair_touch_limited"),
            "reason: limit_apart"
        );
        // and when it fits again: ten minutes after the first of the three (0eed7 pv7 L)
        let at = o.retry_at().expect("reason: limit_no_retry");
        // fc7f9 FINDING-seatopen-403 5–6: none left now and the next two moments, on the owner's
        // clock, and the refusal carries them
        let (left, next) = o.touch_plan().expect("reason: limit_no_plan");
        assert_eq!(left, 0, "reason: limit_plan_left");
        assert!(
            next.len() == 2
                && next
                    .iter()
                    .all(|n| (20_000 + 590..=20_000 + 601).contains(n)),
            "reason: limit_plan_next {next:?}"
        );
        let mut vp = refusal_at("pair_touch_limited", Some(at));
        with_plan(&mut vp, &(left, next.clone()));
        assert_eq!(
            (vp["remaining"].clone(), vp["next_at"].clone()),
            (serde_json::json!(0), serde_json::json!(next)),
            "reason: limit_plan_shown {vp}"
        );
        assert!(
            (20_000 + 590..=20_000 + 600).contains(&at),
            "reason: limit_retry_at {at}"
        );
        let v = refusal_at("pair_touch_limited", Some(at));
        assert_eq!(v["retry_at"], at, "reason: limit_retry_shown");
        assert!(
            v["message"]
                .as_str()
                .unwrap()
                .contains("3 fingerprint windows in 10 minutes"),
            "reason: limit_words {v}"
        );
        if let Some(hms) = v["retry_hms"].as_str() {
            assert!(crate::touch::clock_ok(hms), "reason: limit_hms {hms}");
        }
        assert!(
            refusal_at("pair_touch_busy", Some(at))
                .get("retry_at")
                .is_none(),
            "reason: retry_only_for_limit"
        );
        assert!(
            refusal_at(UNAVAILABLE, None)["message"]
                .as_str()
                .unwrap()
                .contains("cannot be asked on this machine yet"),
            "reason: unwired_words"
        );
        // a window whose thread never starts still closes in the gate (5d33a r2 N1)
        let pairing = std::sync::Arc::new(crate::pairing::Pairing::default());
        let o = std::sync::Arc::new(Owner::new(
            std::sync::Arc::new(Says(Ok(()))),
            pairing.clone(),
            || 40_000,
        ));
        let _ = ticket(o.ask(&reg(), drop));
        assert_eq!(
            pairing.window_open(),
            Err("pair_touch_cooling"),
            "reason: unspawned_left_busy"
        );
        // a window whose thread panics still closes in the gate (5d33a N1)
        struct Boom;
        impl crate::touch::Presence for Boom {
            fn ask(&self, _r: &str, _m: &[u8]) -> Result<(), &'static str> {
                panic!("precondition: the window panics")
            }
        }
        let pairing = std::sync::Arc::new(crate::pairing::Pairing::default());
        let o = std::sync::Arc::new(Owner::new(
            std::sync::Arc::new(Boom),
            pairing.clone(),
            || 30_000,
        ));
        let t = ticket(o.ask(&reg(), |f| {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
        }));
        assert_eq!(o.state(&t, "page:0123abcd"), State::Pending);
        assert_eq!(
            pairing.window_open(),
            Err("pair_touch_cooling"),
            "reason: panic_left_busy"
        );
        // the window's words and the signed bytes carry this ticket and these params
        let b = String::from_utf8(binding("ot_1", &reg())).unwrap();
        assert!(b.contains("\not_1\nrepo.register\n"), "{b}");
        assert!(b.contains(&params_sha256(&reg().params)), "{b}");
        assert!(b.ends_with("\npage:0123abcd\n"), "{b}");
    }

    /// 5d33a PREREAD-pvtouch-rrmerge L1: a preview's window says it is the preview's; the real
    /// aibd's window is as it was.
    #[test]
    fn a_previews_window_says_preview_first_and_the_real_ones_does_not() {
        let _clock = clock();
        assert_eq!(mark_for(true), PREVIEW_MARK, "reason: preview_unmarked");
        assert_eq!(mark_for(false), "", "reason: real_marked");
        struct Said(std::sync::Mutex<Vec<String>>);
        impl crate::touch::Presence for Said {
            fn ask(&self, reason: &str, _msg: &[u8]) -> Result<(), &'static str> {
                self.0.lock().unwrap().push(reason.to_owned());
                Ok(())
            }
            fn ask_until(
                &self,
                reason: &str,
                _msg: &[u8],
                _limit: std::time::Duration,
            ) -> Result<(), &'static str> {
                self.0.lock().unwrap().push(reason.to_owned());
                Ok(())
            }
        }
        for (mark, preview) in [(PREVIEW_MARK, true), ("", false)] {
            let p = std::sync::Arc::new(Said(std::sync::Mutex::new(Vec::new())));
            let o = std::sync::Arc::new(Owner::new(p.clone(), gate(), now).marked(mark));
            let _ = ticket(o.ask(&reg(), inline));
            let said = p.0.lock().unwrap().clone();
            assert_eq!(said.len(), 1, "reason: no_window");
            assert_eq!(
                said[0].starts_with("預覽:"),
                preview,
                "reason: window_mark_wrong {}",
                said[0]
            );
            assert!(
                said[0].ends_with("|repo.register") && said[0].contains("\n對象:"),
                "reason: window_words_lost {}",
                said[0]
            );
        }
    }

    /// 0eed7 VERIFY-ownertouch-andy M1 (N-webonly-c45): the window lives as long as the ticket
    /// and no longer; one nobody answered is expired, not refused, starts no cool-down and
    /// leaves the gate free for the next ask at once.
    #[test]
    fn a_window_nobody_answers_closes_with_the_ticket_and_is_not_a_no() {
        let _clock = clock();
        struct Limit(std::sync::Mutex<Option<std::time::Duration>>);
        impl crate::touch::Presence for Limit {
            fn ask(&self, _reason: &str, _msg: &[u8]) -> Result<(), &'static str> {
                Ok(())
            }
            fn ask_until(
                &self,
                _reason: &str,
                _msg: &[u8],
                limit: std::time::Duration,
            ) -> Result<(), &'static str> {
                *self.0.lock().unwrap() = Some(limit);
                Err(crate::touch::TIMEOUT)
            }
        }
        let p = std::sync::Arc::new(Limit(std::sync::Mutex::new(None)));
        let o = std::sync::Arc::new(Owner::new(p.clone(), gate(), || 30_000));
        let a = reg();
        let t = ticket(o.ask(&a, inline));
        assert_eq!(
            *p.0.lock().unwrap(),
            Some(std::time::Duration::from_secs(TICKET_SECS)),
            "reason: window_without_the_tickets_limit"
        );
        assert_eq!(
            o.state(&t, &a.by),
            State::Expired,
            "reason: timeout_read_as_a_no"
        );
        assert!(!o.approved_for(&t, &a), "reason: timeout_approved");
        // not busy, not cooling: the next window opens at once
        assert!(
            matches!(o.ask(&a, inline), Asked::Ticket(_)),
            "reason: gate_held_or_cooled_after_a_timeout"
        );
        // a no still cools (the difference a timeout must not blur)
        let o = std::sync::Arc::new(Owner::new(
            std::sync::Arc::new(Says(Err("cancel"))),
            gate(),
            || 30_000,
        ));
        let _ = ticket(o.ask(&a, inline));
        assert_eq!(
            o.ask(&a, inline),
            Asked::Unavailable("pair_touch_cooling"),
            "reason: a_no_did_not_cool"
        );
    }

    /// 5d33a PREREAD-touchclose L1: the ticket's end is the one clock; a yes that comes back
    /// after it approves nothing.
    #[test]
    fn a_yes_after_the_tickets_end_approves_nothing() {
        let _clock = clock();
        static LATE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(50_000);
        struct Slow;
        impl crate::touch::Presence for Slow {
            fn ask(&self, _reason: &str, _msg: &[u8]) -> Result<(), &'static str> {
                // the owner's finger lands one second after the ticket ended
                LATE.fetch_add(TICKET_SECS + 1, std::sync::atomic::Ordering::SeqCst);
                Ok(())
            }
        }
        let o = std::sync::Arc::new(Owner::new(std::sync::Arc::new(Slow), gate(), || {
            LATE.load(std::sync::atomic::Ordering::SeqCst)
        }));
        let a = reg();
        let t = ticket(o.ask(&a, inline));
        assert!(!o.approved_for(&t, &a), "reason: late_yes_approved");
        assert_eq!(
            o.state(&t, &a.by),
            State::Expired,
            "reason: late_yes_not_expired"
        );
    }

    /// An owner on a clock of its own: the shared one is moved by the other tests running at the
    /// same time (a ticket asked at 5000 read at 5000 + TICKET_SECS is gone).
    fn owner_still(clock: fn() -> u64) -> std::sync::Arc<Owner> {
        std::sync::Arc::new(Owner::new(std::sync::Arc::new(Says(Ok(()))), gate(), clock))
    }

    fn held(op: &'static str, hold: &str) -> Ask {
        let mut x = a();
        x.operation = op;
        x.resource = "seat-work/seat_ab".into();
        x.params = format!(r#"{{"folder":"seat-work/seat_ab","hold":"{hold}"}}"#).into_bytes();
        x
    }

    /// HD1 (DESIGN-persona-propose-osverify r1 §2a): the hold is in the window's words and in
    /// what the owner approves; a page that asks again with another hold has no approval.
    #[test]
    fn the_code_line_is_the_windows_third_line_for_a_batch_too() {
        let ask = held(crate::grants::OP_FS_OPEN, "min15");
        let w = window_text(&ask, "ot_abcdef", "請在 01:02:03 前按");
        let third = w.lines().nth(2).unwrap();
        let min15 = crate::grants::hold_in(crate::grants::OP_FS_OPEN, &ask.params).unwrap();
        assert_eq!(third, code_line("ot_abcdef", "請在 01:02:03 前按", min15));
        assert_eq!(
            code_line("ot_abcdef", "請在 01:02:03 前按", None),
            format!(
                "對照碼 {} · 請在 01:02:03 前按,過了這張就作廢",
                pair_code("ot_abcdef")
            ),
            "reason: code_line_words"
        );
        assert!(code_line("t", "u", Some(crate::grants::Hold::Hour1))
            .ends_with(crate::grants::Hold::Hour1.words()));
    }

    #[test]
    fn the_hold_is_in_the_window_and_in_what_was_approved() {
        let x = held(crate::grants::OP_FS_OPEN, "min15");
        // the words are the third line's (3e53b), never the first line's too
        assert!(
            !top_words(&x).contains("開放 15 分鐘"),
            "reason: hold_in_top_words"
        );
        // 3e53b: the third line says it, in grants' own words, and only there
        let w = window_text(&x, "ot_1", "請在 01:23:44 前按");
        let l: Vec<&str> = w.lines().collect();
        assert_eq!(l.len(), WINDOW_LINES, "reason: hold_line_count {w}");
        assert_eq!(
            l[2],
            format!(
                "對照碼 {} · 請在 01:23:44 前按,過了這張就作廢 · 開放 15 分鐘(從你按下起算)",
                pair_code("ot_1")
            ),
            "reason: hold_not_on_third_line {w}"
        );
        assert_eq!(w.matches("開放").count(), 1, "reason: hold_said_twice {w}");
        // a hold the operation does not allow, or an unknown word: no time on any line
        for (op, h) in [
            (crate::seat_trust::OP, "min15"),
            (crate::grants::OP_FS_OPEN, "2h"),
        ] {
            let mut y = held(op, h);
            y.params = format!(r#"{{"hold":"{h}","open_for":"15m"}}"#).into_bytes();
            assert!(
                !window_text(&y, "ot_1", "u").contains("開放"),
                "reason: refused_hold_shown {op} {h}"
            );
        }
        fn at_5000() -> u64 {
            5000
        }
        let o = owner_still(at_5000);
        let t = ticket(o.ask(&x, inline));
        assert!(
            !o.approved_for(&t, &held(crate::grants::OP_FS_OPEN, "hour1")),
            "reason: other_hold_approved"
        );
        let t = ticket(o.ask(&x, inline));
        assert!(o.approved_for(&t, &x), "reason: same_hold_not_approved");
    }

    /// HD2: a hold the operation's row does not give, or a hold on an operation that takes
    /// none, raises no window.
    #[test]
    fn a_hold_not_given_raises_no_window() {
        fn at_6000() -> u64 {
            6000
        }
        let o = owner_still(at_6000);
        for (x, why) in [
            (
                held(crate::grants::OP_NET_LOCAL_SELF, "until_seat_ends"),
                "local_self_until_end",
            ),
            (held(crate::grants::OP_NET_AIBD_SELF, "once"), "aibd_self"),
            (held(crate::grants::OP_FS_OPEN, "2h"), "unknown_hold"),
            (held(crate::repos::OP_REGISTER, "min15"), "not_in_table"),
        ] {
            assert_eq!(
                o.ask(&x, inline),
                Asked::Unavailable(crate::grants::NOT_ALLOWED),
                "reason: {why}"
            );
        }
        let mut x = held(crate::grants::OP_FS_OPEN, "once");
        x.params = br#"{"folder":"seat-work/seat_ab"}"#.to_vec();
        assert_eq!(
            o.ask(&x, inline),
            Asked::Unavailable(crate::grants::MISSING),
            "reason: hold_missing"
        );
        // an operation with no hold is as before
        assert!(
            matches!(o.ask(&reg(), inline), Asked::Ticket(_)),
            "reason: reg"
        );
    }

    // ---------------------------------------------------------------- 指紋批次簽 B1

    /// f163c list r0 A1 A2 / L2: a collected ask raises nothing, keeps nothing in the table and
    /// answers with no ticket's shape; another task at the same time is not collected.
    #[tokio::test]
    async fn a_collected_ask_raises_nothing_and_stays_with_its_call() {
        let ((), asks) = collecting(async {
            let here = ask(&reg());
            assert_eq!(
                here,
                Asked::Ticket(format!("{COLLECTED}1")),
                "reason: collected_ask_raised"
            );
            let Asked::Ticket(t) = here else { return };
            assert!(!ticket_ok(&t), "reason: collected_ticket_is_a_ticket {t}");
            // another task (another request) is never collected
            let other = tokio::spawn(async { ask(&reg()) }).await.unwrap();
            assert_ne!(
                other,
                Asked::Ticket(format!("{COLLECTED}2")),
                "reason: other_task_collected"
            );
        })
        .await;
        assert_eq!(asks.len(), 1, "reason: asks_not_kept");
        assert_eq!(asks[0].operation, crate::repos::OP_REGISTER);
        assert_ne!(
            ask(&reg()),
            Asked::Ticket(format!("{COLLECTED}1")),
            "reason: collector_outlived"
        );
    }

    struct Window {
        shown: std::sync::Mutex<Vec<(String, Vec<u8>)>>,
    }
    impl crate::touch::Presence for Window {
        fn ask(&self, reason: &str, msg: &[u8]) -> Result<(), &'static str> {
            self.shown
                .lock()
                .unwrap()
                .push((reason.to_owned(), msg.to_vec()));
            Ok(())
        }
        // a stand-in for a key-backed check (batches need one: B2 L3)
        fn signs(&self) -> bool {
            true
        }
    }

    fn push_ask(branch: &str) -> Ask {
        Ask {
            category: Category::Command,
            operation: crate::repo_push::OP,
            resource: format!("ez2-aib · {branch}"),
            params: serde_json::to_vec(&serde_json::json!({"repo": "ez2-aib", "branch": branch}))
                .unwrap(),
            by: "page:0123abcd".into(),
        }
    }

    /// B2 L3 (3e53b REVIEW-b2consent; Andy 「每做一件高風險的事當下跳一次」): an owner check
    /// with no key never answers a list in one window; nothing is shown, nothing is kept.
    #[test]
    fn a_keyless_owner_check_does_not_take_a_batch() {
        let o = owner(Ok(()));
        let items = [push_ask("web/a"), push_ask("web/b")];
        let told = std::sync::Arc::new(std::sync::Mutex::new(None));
        let t2 = told.clone();
        let got = o.ask_batch(
            BatchAsk {
                ticket: "ot_batch_keyless".into(),
                batch_sha: crate::owner_batch::batch_sha(&items),
                lines: crate::owner_batch::window_lines(&items),
                by: "page:0123abcd".into(),
                answered: Box::new(move |t, yes| *t2.lock().unwrap() = Some((t, yes))),
            },
            inline,
        );
        assert!(
            matches!(got, Asked::Unavailable(w) if w == BATCH_ONE_AT_A_TIME),
            "reason: keyless_batch_taken"
        );
        assert!(told.lock().unwrap().is_none(), "reason: keyless_batch_told");
        assert!(
            o.state("ot_batch_keyless", "page:0123abcd") == State::Expired,
            "reason: keyless_batch_kept"
        );
    }

    /// r4 §2c §2d: one window lists every line and the key signs the list's hash; the list is
    /// taken once; each item gets a one-use ticket bound to the ask it gave, only after that.
    #[test]
    fn with_no_countdown_each_ask_shows_one_system_window_with_its_code_and_until() {
        // HO1 / HO2 / HO4 (3e53b PRE-READ-hud-off-3e53b-1128): the countdown is gone; one ask and
        // one list each still raise exactly one system window, and it says the ticket's code and
        // until when, as before
        static HNOW: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(7000);
        fn hnow() -> u64 {
            HNOW.load(std::sync::atomic::Ordering::SeqCst)
        }
        let w = std::sync::Arc::new(Window {
            shown: std::sync::Mutex::default(),
        });
        let o = std::sync::Arc::new(Owner::new(w.clone(), gate(), hnow));
        let t = ticket(o.ask(&push_ask("web/one"), inline));
        let items = [push_ask("web/a"), push_ask("web/b")];
        let b = ticket(o.ask_batch(
            BatchAsk {
                ticket: "ot_batch_nohud".into(),
                batch_sha: crate::owner_batch::batch_sha(&items),
                lines: crate::owner_batch::window_lines(&items),
                by: "page:0123abcd".into(),
                answered: Box::new(|_, _| {}),
            },
            inline,
        ));
        let shown = w.shown.lock().unwrap().clone();
        assert_eq!(shown.len(), 2, "reason: not_one_window_each");
        let until = until_words(hnow() + TICKET_SECS);
        for (words, tk) in [(&shown[0].0, &t), (&shown[1].0, &b)] {
            assert!(
                words.contains(&format!("對照碼 {}", pair_code(tk))),
                "reason: window_lost_its_code {words}"
            );
            assert!(words.contains(&until), "reason: window_lost_until {words}");
        }
        // HO6: nothing of the countdown is left in aibd's own code
        let gone = ["touch_hud", "Hud::show", "hud_words"];
        for (name, src) in [
            ("owner_ok.rs", include_str!("owner_ok.rs")),
            ("pairing.rs", include_str!("pairing.rs")),
            ("server.rs", include_str!("server.rs")),
            ("lib.rs", include_str!("lib.rs")),
        ] {
            for g in gone {
                let n = src.matches(g).count();
                // this test names each once, in the list above
                let allowed = usize::from(name == "owner_ok.rs");
                assert!(n <= allowed, "reason: countdown_back {name} {g}");
            }
        }
    }

    #[test]
    fn one_window_for_a_list_then_one_ticket_an_item() {
        // a clock of its own: the shared one moves under the other tests
        static BNOW: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(5000);
        fn bnow() -> u64 {
            BNOW.load(std::sync::atomic::Ordering::SeqCst)
        }
        let w = std::sync::Arc::new(Window {
            shown: std::sync::Mutex::default(),
        });
        let o = std::sync::Arc::new(Owner::new(w.clone(), gate(), bnow));
        let seen = journaled(&o);
        let items = [push_ask("web/a"), push_ask("web/b")];
        let lines = crate::owner_batch::window_lines(&items);
        let sha = crate::owner_batch::batch_sha(&items);
        let told = std::sync::Arc::new(std::sync::Mutex::new(None));
        let t2 = told.clone();
        let t = ticket(o.ask_batch(
            BatchAsk {
                ticket: "ot_batch1".into(),
                batch_sha: sha.clone(),
                lines: lines.clone(),
                by: "page:0123abcd".into(),
                answered: Box::new(move |t, yes| *t2.lock().unwrap() = Some((t, yes))),
            },
            inline,
        ));
        assert_eq!(
            *told.lock().unwrap(),
            Some((t.clone(), true)),
            "reason: not_told"
        );
        let shown = w.shown.lock().unwrap().clone();
        assert_eq!(shown.len(), 1, "reason: not_one_window");
        assert!(
            lines.iter().all(|l| shown[0].0.contains(l.as_str())),
            "reason: a_line_not_in_the_window {}",
            shown[0].0
        );
        let signed = String::from_utf8(shown[0].1.clone()).unwrap();
        assert!(
            signed.starts_with("aibd/owner-batch/v1\n") && signed.contains(&sha),
            "reason: list_not_signed {signed}"
        );
        // no child before the list is taken; another page does not take it
        assert_eq!(o.child(&t, &items[0]), None, "reason: child_before_take");
        assert_eq!(o.take_batch(&t, "page:ffffffff"), Err("not_approved"));
        assert_eq!(o.take_batch(&t, "page:0123abcd"), Ok(()));
        assert_eq!(
            o.take_batch(&t, "page:0123abcd"),
            Err("batch_used"),
            "reason: taken_twice"
        );
        // 3e53b REVIEW-pack2 r1 N1: the list's own use is journaled, once
        let used: Vec<serde_json::Value> = seen
            .lock()
            .unwrap()
            .iter()
            .filter(|(k, _)| *k == OWNER_USED)
            .map(|(_, v)| v.clone())
            .collect();
        assert_eq!(
            used,
            [serde_json::json!({"ticket": t, "operation": OP_BATCH, "by": "page:0123abcd"})],
            "reason: batch_use_not_journaled"
        );
        let c = o.child(&t, &items[0]).unwrap();
        // bound to that very ask: other params are not approved (params_changed), and once only
        assert!(
            !o.approved_for(&c, &push_ask("web/z")),
            "reason: child_other_params"
        );
        assert!(o.approved_for(&c, &items[0]), "reason: child_not_approved");
        assert!(!o.approved_for(&c, &items[0]), "reason: child_used_twice");
        // the children end with the list
        let c2 = o.child(&t, &items[1]).unwrap();
        BNOW.store(5000 + TICKET_SECS, std::sync::atomic::Ordering::SeqCst);
        assert!(
            !o.approved_for(&c2, &items[1]),
            "reason: child_outlived_batch"
        );
        assert!(
            !o.approved_for(&t, &items[0]),
            "reason: batch_ticket_approves_an_act"
        );
    }

    /// AUDIT-empty-finger-f163c-1128 §五 2: every wired operation says whether it can ask for a
    /// fingerprint with nothing to do; a new one is not wired without an answer.
    #[test]
    fn every_wired_operation_says_whether_it_can_ask_for_nothing() {
        for op in WIRED {
            let n = IDLE.iter().filter(|(o, _)| o == op).count();
            assert_eq!(n, 1, "reason: idle_not_said {op}");
        }
        assert_eq!(
            IDLE.len(),
            WIRED.len(),
            "reason: idle_names_an_unwired_operation"
        );
        let checked = |op: &str| IDLE.iter().any(|(o, i)| *o == op && *i == Idle::Checked);
        for op in [
            crate::skills_page::OP_SAVE,
            crate::skills_page::OP_TOGGLE,
            crate::perf_page::OP_APPLY,
        ] {
            assert!(checked(op), "reason: fixed_but_not_marked {op}");
        }
    }
}

/// 預覽試跑 (DESIGN-preview-dryrun r1; 3e53b PRE-READ M1–M3, DR2–DR4 DR6 DR9 DR10).
#[cfg(test)]
mod dry_tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    thread_local! {
        static DRY: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    }
    fn dry() -> bool {
        DRY.with(|d| d.get())
    }
    fn set_dry(on: bool) {
        DRY.with(|d| d.set(on));
    }
    fn now() -> u64 {
        5_000
    }

    #[derive(Default)]
    struct Count(AtomicUsize);
    impl crate::touch::Presence for Count {
        fn ask(&self, _reason: &str, _msg: &[u8]) -> Result<(), &'static str> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }
    #[derive(Default)]
    struct Gate(AtomicUsize);
    impl WindowGate for Gate {
        fn open(&self) -> Result<(), &'static str> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
        fn closed(&self, _yes: bool) {}
    }

    fn clean() -> Ask {
        Ask {
            category: Category::DeleteData,
            operation: crate::disk_clean::OP_APPLY,
            resource: "/x/old 另 1 條".into(),
            params: br#"{"scan":"s1","ids":["c1"],"count":1,"bytes":3}"#.to_vec(),
            by: "page:0011223344556677".into(),
        }
    }
    fn inline(f: Box<dyn FnOnce() + Send>) {
        f()
    }
    fn made() -> (Arc<Owner>, Arc<Count>, Arc<Gate>) {
        let p = Arc::new(Count::default());
        let g = Arc::new(Gate::default());
        let o = Arc::new(Owner::new(p.clone(), g.clone(), now).dry_by(dry));
        (o, p, g)
    }
    use std::sync::Arc;
    fn ticket(a: Asked) -> String {
        match a {
            Asked::Ticket(t) => t,
            other => panic!("reason: no_ticket {other:?}"),
        }
    }

    /// N3: a dry ticket for another list is held (the page hears trash_changed), not this one's.
    #[test]
    fn a_dry_ticket_for_another_list_is_held_not_this_ones() {
        set_dry(true);
        let (o, _, _) = made();
        let t = ticket(o.ask_dry(&clean()));
        let mut other = clean();
        other.params = br#"{"scan":"s2","ids":["c2"],"count":1,"bytes":3}"#.to_vec();
        assert!(!o.dry_for(&t, &other));
        assert!(o.dry_held(&t, &other), "reason: another_list_not_held");
        assert!(
            !o.dry_held(&t, &clean()),
            "reason: this_list_held_as_another"
        );
        set_dry(false);
        assert!(!o.dry_held(&t, &other), "reason: held_after_off");
    }

    /// DR2 DR4 DR9 DR10: a dry ticket raises no window, takes and counts no gate, and is never
    /// approved, not even once the switch is off.
    #[test]
    fn a_dry_ticket_raises_nothing_and_never_runs() {
        set_dry(true);
        let (o, p, g) = made();
        let t = ticket(o.ask_dry(&clean()));
        assert_eq!(p.0.load(Ordering::SeqCst), 0, "reason: dry_raised_a_window");
        assert_eq!(g.0.load(Ordering::SeqCst), 0, "reason: dry_took_the_gate");
        assert!(o.dry_for(&t, &clean()), "reason: dry_ticket_not_found");
        assert!(!o.approved_for(&t, &clean()));
        set_dry(false);
        assert!(
            !o.approved_for(&t, &clean()),
            "reason: dry_ticket_ran_after_off"
        );
        assert!(!o.dry_for(&t, &clean()), "reason: dry_for_while_off");
        // the real ask after it is not busy and counts once
        let r = ticket(o.ask(&clean(), inline));
        assert_eq!(g.0.load(Ordering::SeqCst), 1, "reason: real_ask_not_gated");
        assert_eq!(p.0.load(Ordering::SeqCst), 1, "reason: real_ask_no_window");
        assert!(
            o.approved_for(&r, &clean()),
            "reason: real_ask_not_approved"
        );
    }

    /// DR3 (M1): a real ticket approved before the switch is only read while dry (not used
    /// up); it runs once the switch is off.
    #[test]
    fn a_real_ticket_sent_while_dry_is_only_read() {
        set_dry(false);
        let (o, _, _) = made();
        let r = ticket(o.ask(&clean(), inline));
        set_dry(true);
        assert!(
            !o.approved_for(&r, &clean()),
            "reason: real_ticket_ran_while_dry"
        );
        assert!(
            o.approved_signed_for(&r, &clean()).is_none(),
            "reason: real_ticket_signed_while_dry"
        );
        assert!(o.dry_for(&r, &clean()), "reason: real_ticket_not_read_dry");
        set_dry(false);
        assert!(
            o.approved_for(&r, &clean()),
            "reason: real_ticket_used_up_while_dry"
        );
    }

    /// DR5 DR6 (M2 M3): while dry a real ask, a batch and an act with no plan make nothing.
    #[test]
    fn while_dry_nothing_else_is_asked() {
        set_dry(true);
        let (o, p, g) = made();
        assert_eq!(
            o.ask(&clean(), inline),
            Asked::Unavailable(crate::dryrun::UNSUPPORTED),
            "reason: real_ask_while_dry"
        );
        let mut x = clean();
        x.category = Category::Command;
        x.operation = crate::repos::OP_REGISTER;
        assert_eq!(
            o.ask_dry(&x),
            Asked::Unavailable(crate::dryrun::UNSUPPORTED),
            "reason: dry_without_a_plan"
        );
        let b = BatchAsk {
            ticket: "ob_1".into(),
            lines: vec!["a".into()],
            batch_sha: "00".into(),
            by: clean().by,
            answered: Box::new(|_, _| {}),
        };
        assert_eq!(
            o.ask_batch(b, inline),
            Asked::Unavailable(crate::dryrun::UNSUPPORTED),
            "reason: batch_while_dry"
        );
        assert_eq!(o.take_batch("ob_1", &clean().by), Err("not_approved"));
        assert!(o.slots().is_empty(), "reason: state_made_while_dry");
        assert_eq!(p.0.load(Ordering::SeqCst), 0);
        assert_eq!(g.0.load(Ordering::SeqCst), 0);
        set_dry(false);
        assert_eq!(
            o.ask_dry(&clean()),
            Asked::Unavailable(crate::dryrun::UNSUPPORTED),
            "reason: dry_ask_while_off"
        );
    }

    /// M1: a dry ticket's record never matches, whatever else matches.
    #[test]
    fn a_dry_record_never_matches() {
        let a = clean();
        let mut rec = Record {
            ticket: "t1".into(),
            category: a.category,
            operation: a.operation.into(),
            resource: a.resource.clone(),
            params_sha256: params_sha256(&a.params),
            approved: true,
            expires_at: 9_000,
            used: false,
            dry: false,
        };
        assert!(record_matches(&rec, "t1", &a, 5_000));
        rec.dry = true;
        assert!(
            !record_matches(&rec, "t1", &a, 5_000),
            "reason: dry_record_matched"
        );
    }

    thread_local! {
        static TYPED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }
    fn typer_counts(_: &aib_sys::typed::Ask) -> aib_sys::typed::Answer {
        TYPED.with(|t| t.set(t.get() + 1));
        aib_sys::typed::Answer::Typed
    }

    /// 3e53b PRE-READ-pvtry-rejoin M1: n=59's red delete (`ask_typed`) goes straight to
    /// [`Owner::ask_with`], never [`Owner::ask`]; while dry it raises neither window, takes no
    /// typing slot and no gate, and puts no ticket in the table (the dry check is `ask_with`'s
    /// own, not `ask`'s). Once off, the same ask raises both windows: the refusal is dry's.
    #[test]
    fn a_red_delete_asked_while_dry_raises_nothing() {
        let red = || Ask {
            operation: crate::disk_clean_red::OP_APPLY_RED,
            ..clean()
        };
        let typed = || TypedAsk {
            title: "紅色刪除 1 項".into(),
            body: "刪了會失去什麼:x".into(),
            phrase: "紅色刪除",
        };
        set_dry(true);
        TYPED.with(|t| t.set(0));
        let p = Arc::new(Count::default());
        let g = Arc::new(Gate::default());
        let o = Arc::new(
            Owner::new(p.clone(), g.clone(), now)
                .dry_by(dry)
                .typed_by(typer_counts),
        );
        assert_eq!(
            o.ask_with(&red(), Some(typed()), inline),
            Asked::Unavailable(crate::dryrun::UNSUPPORTED),
            "reason: red_asked_while_dry"
        );
        assert_eq!(
            TYPED.with(|t| t.get()),
            0,
            "reason: typing_window_while_dry"
        );
        assert!(
            !o.typing.load(Ordering::SeqCst),
            "reason: typing_slot_taken_while_dry"
        );
        assert!(o.slots().is_empty(), "reason: ticket_made_while_dry");
        assert_eq!(p.0.load(Ordering::SeqCst), 0, "reason: window_while_dry");
        assert_eq!(g.0.load(Ordering::SeqCst), 0, "reason: gate_while_dry");
        set_dry(false);
        ticket(o.ask_with(&red(), Some(typed()), inline));
        assert_eq!(
            TYPED.with(|t| t.get()),
            1,
            "reason: control_no_typing_window"
        );
        assert_eq!(p.0.load(Ordering::SeqCst), 1, "reason: control_no_window");
    }

    /// A stand-in for a key-backed check (a batch needs one, B2 L3).
    #[derive(Default)]
    struct Signs(AtomicUsize);
    impl crate::touch::Presence for Signs {
        fn ask(&self, _reason: &str, _msg: &[u8]) -> Result<(), &'static str> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
        fn signs(&self) -> bool {
            true
        }
    }

    /// 3e53b PRE-READ-pvtry-rejoin M2: a batch approved for real before the switch is neither
    /// taken nor gives an item's ticket while dry (a real list carried into a dry run never
    /// writes); once off it does.
    #[test]
    fn a_real_batch_is_not_used_while_dry() {
        set_dry(false);
        let o = Arc::new(
            Owner::new(Arc::new(Signs::default()), Arc::new(Gate::default()), now).dry_by(dry),
        );
        let by = clean().by;
        let t = ticket(o.ask_batch(
            BatchAsk {
                ticket: "ot_batch_dry".into(),
                lines: vec!["a".into()],
                batch_sha: "00".into(),
                by: by.clone(),
                answered: Box::new(|_, _| {}),
            },
            inline,
        ));
        set_dry(true);
        assert_eq!(
            o.take_batch(&t, &by),
            Err("not_approved"),
            "reason: batch_taken_while_dry"
        );
        set_dry(false);
        assert_eq!(o.take_batch(&t, &by), Ok(()), "reason: control_not_taken");
        set_dry(true);
        assert!(
            o.child(&t, &clean()).is_none(),
            "reason: batch_item_ticket_while_dry"
        );
        set_dry(false);
        assert!(
            o.child(&t, &clean()).is_some(),
            "reason: control_no_item_ticket"
        );
    }

    /// A key-backed check that keeps the bytes it was asked to sign as its "signature".
    struct Echo {
        signs: bool,
        asked: AtomicUsize,
    }
    impl crate::touch::Presence for Echo {
        fn ask(&self, _reason: &str, _msg: &[u8]) -> Result<(), &'static str> {
            self.asked.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
        fn ask_until_keep(
            &self,
            _reason: &str,
            msg: &[u8],
            _limit: std::time::Duration,
            keep: &mut Vec<u8>,
        ) -> Result<(), &'static str> {
            self.asked.fetch_add(1, Ordering::SeqCst);
            keep.clear();
            keep.extend_from_slice(msg);
            Ok(())
        }
        fn signs(&self) -> bool {
            self.signs
        }
    }

    /// G3: a signing ask has the key sign the bytes it was given (the Ez2 gate's), handed back
    /// once; a plain ask still signs the ticket's binding; a gesture-only check and an empty
    /// message raise no window.
    #[test]
    fn a_signing_ask_signs_the_given_bytes_once() {
        set_dry(false);
        let key = Arc::new(Echo {
            signs: true,
            asked: AtomicUsize::new(0),
        });
        let o = Arc::new(Owner::new(key.clone(), Arc::new(Gate::default()), now).dry_by(dry));
        let a = Ask {
            operation: crate::site_op_web::OP,
            ..clean()
        };
        let msg = b"ez2-site-op-v1\ntenant-one\n".to_vec();
        let t = ticket(o.ask_signing(&a, msg.clone(), inline));
        assert_eq!(
            o.approved_signed_for(&t, &a),
            Some(msg.clone()),
            "reason: signed_the_given_bytes"
        );
        assert!(
            o.approved_signed_for(&t, &a).is_none(),
            "reason: handed_back_twice"
        );
        let plain = ticket(o.ask(&a, inline));
        assert_eq!(
            o.approved_signed_for(&plain, &a),
            Some(binding(&plain, &a)),
            "reason: control_plain_ask_signs_binding"
        );
        assert_eq!(
            o.ask_signing(&a, Vec::new(), inline),
            Asked::Unavailable(UNAVAILABLE),
            "reason: empty_message_asked"
        );
        assert_eq!(
            o.ask_signing(&clean(), msg.clone(), inline),
            Asked::Unavailable(UNAVAILABLE),
            "reason: other_operation_asked"
        );
        assert_eq!(
            o.ask_signing(&a, b"aibd/owner-ok/v1\n".to_vec(), inline),
            Asked::Unavailable(UNAVAILABLE),
            "reason: other_text_asked"
        );
        assert_eq!(key.asked.load(Ordering::SeqCst), 2, "reason: windows");
        let gesture = Arc::new(Echo {
            signs: false,
            asked: AtomicUsize::new(0),
        });
        let g = Arc::new(Owner::new(gesture.clone(), Arc::new(Gate::default()), now).dry_by(dry));
        assert_eq!(
            g.ask_signing(&a, msg, inline),
            Asked::Unavailable("owner_key_needed"),
            "reason: gesture_signs"
        );
        assert_eq!(
            gesture.asked.load(Ordering::SeqCst),
            0,
            "reason: gesture_window"
        );
    }

    /// 3e53b PRE-READ-pvtry-rejoin M1: in aibd's own code (not the tests) every place that opens
    /// the gate or puts a ticket in the table is in a function that reads the dry switch before
    /// it: no window and no ticket is reached around the switch.
    #[test]
    fn every_window_and_ticket_is_behind_the_dry_switch() {
        let src = include_str!("owner_ok.rs");
        let code = &src[..src.find("\n#[cfg(test)]\nmod ").expect("reason: no_tests")];
        let mut places = 0;
        for needle in ["self.gate.open()", "Slot {"] {
            for (at, _) in code.match_indices(needle) {
                // the type's own definition, and another name ending in it (`TypingSlot {`)
                let before = code[..at].chars().next_back().unwrap_or(' ');
                if code[..at].ends_with("struct ") || before.is_alphanumeric() || before == '_' {
                    continue;
                }
                let start = ["\n    pub fn ", "\n    fn ", "\n    pub(crate) fn "]
                    .iter()
                    .filter_map(|f| code[..at].rfind(f))
                    .max()
                    .expect("reason: no_fn");
                let head = code[start..].chars().take(60).collect::<String>();
                assert!(
                    code[start..at].contains("(self.dry)()"),
                    "reason: window_not_behind_dry {head}"
                );
                places += 1;
            }
        }
        assert!(places >= 6, "reason: fewer_places_than_known {places}");
    }
}
