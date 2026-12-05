//! Ez2's own background programs (macOS LaunchAgents) are there after a restart, with one
//! consent (6770f PLAN-agents-reload-6770f-1204 r5; Andy 12-04 14:1x「要能一次同意就全部載回,
//! 不要一次又一次」).
//!
//! Why: macOS Background Task Management skips at login the agents whose program is `/bin/bash`
//! ([`crate::consent_agent`] has the read-only proof); once logged in, `launchctl bootstrap`
//! still loads them.
//!
//! - **The list ([`LIST`]) is in the code, not in a file**: it names what aibd may start for the
//!   owner after a restart; a user-writable file would let any program of the same account add
//!   itself. Each row pins the first program arguments; a plist whose arguments differ is left
//!   and named on the card. That only catches a plist that went astray by accident, it is not a
//!   guard: the plist (`BASH_ENV` in its environment) and the pinned files are writable by the
//!   same account (3e53b r3 L1, PLAN G6).
//! - **One switch**: [`crate::consent_agent::RELOAD_SWITCH`]` = 1` (the same as the approval
//!   agent's, ebab8 14:16 E2) lets aibd load them again.
//! - **Only right after a restart** (f163c r1 M1, r2 M, r3 N): an agent on the list is loaded
//!   again only within [`WINDOW_SECS`] of the first aibd start of this boot ([`boot_window`];
//!   the boot is told by `kern.bootsessionuuid`, else `kern.boottime`). Later it is only reported,
//!   so whoever stopped one with `launchctl bootout` is not undone. The approval agent is loaded
//!   again at any time (D1). An agent `launchctl print-disabled` lists as disabled is never
//!   touched, the approval agent included (f163c N4).
//! - **One card, kept on disk** ([`Note`], `state/agents-reload-note.json`): the agents loaded
//!   again after one boot are one slot-6 card, its id the boot's; an aibd restart reads it back
//!   (f163c r5 N3). The file holds labels and codes only and is read back through [`checked`],
//!   so its words are this file's (3e53b L1). Agents not running are one slot-1 card
//!   ([`off_card`]); an agent whose plist was taken away is retired, log only (ebab8 14:33).
//! - `launchctl print-disabled` that cannot be read: the approval agent is not looked at and no
//!   other is loaded that look (3e53b L2, f163c N1).
//! - Ez2 agents (label prefixes [`PREFIXES`]) not on the list are never loaded; the card names
//!   them.
//!
//! Not guarded (PLAN G6, same-account threat model): the pinned scripts' contents, a plist's
//! environment, the note and the boot mark files can all be changed by the same account.

use crate::install::{loaded, Launchd, Loaded, PValue};
use crate::slots::Card;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// One registered agent: its label, its name on the page, the first program arguments its plist
/// must have (`~/` is the home folder).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub label: &'static str,
    pub name: &'static str,
    pub args: &'static [&'static str],
}

/// The approval agent's name on the page (it is looked after by [`crate::consent_agent`]).
pub const CONSENT_NAME: &str = "本人核准服務";

/// Every Ez2 agent aibd may load again besides the approval agent (ebab8 14:16 E1: all ten
/// listed; page-release-drift until fc7f9 retires it). The first five are `/bin/bash` ones that
/// macOS skips at login; the other five start at login and are here for when they fell off.
pub const LIST: &[Entry] = &[
    Entry {
        label: "com.ez2.keytest-monthly",
        name: "每月私鑰試解",
        args: &[
            "/bin/bash",
            "~/.ez2-aib/pending/tools-f1fae/keytest-monthly-run.sh",
        ],
    },
    Entry {
        label: "com.ez2.page-release-drift",
        name: "ez2.page 發版漂移檢查",
        args: &[
            "/bin/bash",
            "~/.ez2/page-drift/tools/ez2-page-release-drift-run.sh",
        ],
    },
    Entry {
        label: "com.ez2.page-state-backup",
        name: "ez2.page 資料備份",
        args: &["/bin/bash", "~/.ez2/bin/ez2-page-state-backup.sh"],
    },
    Entry {
        label: "com.ez2.page-uptime-watch",
        name: "ez2.page 上線監看",
        args: &[
            "/bin/bash",
            "~/.ez2/page-uptime/tools/ez2-page-uptime-run.sh",
        ],
    },
    Entry {
        label: "app.ez2.healthprobe",
        name: "知識庫健康探測",
        args: &["~/ez2-ai/tools/kb-health-probe.sh"],
    },
    Entry {
        label: "app.ez2.hostguard.cache-cookie-scan",
        name: "主機防護:快取 Cookie 掃描",
        args: &["~/.ez2-aib/hostguard/bin/cache-cookie-scan.sh"],
    },
    Entry {
        label: "app.ez2.hostguard.daily-check",
        name: "主機防護:每日檢查",
        args: &["~/.ez2-aib/hostguard/bin/daily-check.sh"],
    },
    Entry {
        label: "app.ez2.hostguard.events",
        name: "主機防護:事件檢查",
        args: &["~/.ez2-aib/hostguard/bin/events-check.sh"],
    },
    Entry {
        label: "com.ez2.vault-backup",
        name: "金鑰櫃備份",
        args: &["~/bin/ez2-vault-backup.sh"],
    },
];

/// Label prefixes of Ez2's own agents (for naming the ones not on the list).
pub const PREFIXES: [&str; 3] = ["app.ez2.", "com.ez2.", "page.ez2."];
/// How long after the first aibd start of a boot agents on the list are loaded again.
pub const WINDOW_SECS: i64 = 600;
/// `<aibd data>/state/<this>`: which boot aibd last saw and when its window opened.
pub const BOOT_FILE: &str = "agents-reload-boot.json";
/// `<aibd data>/state/<this>`: the card of the agents loaded again.
pub const NOTE_FILE: &str = "agents-reload-note.json";
/// The reload card's id starts this way.
pub const RELOADED_ID: &str = "agents:reloaded:";
/// The not-running card's id starts this way.
pub const OFF_ID: &str = "agents:off:";

/// `~/x` under `home`; anything else as it is.
pub fn expand(a: &str, home: &Path) -> String {
    match a.strip_prefix("~/") {
        Some(r) => home.join(r).to_string_lossy().into_owned(),
        None => a.to_owned(),
    }
}

/// The labels `launchctl print-disabled` lists as disabled (`"x" => disabled`, older macOS
/// `"x" => true`).
pub fn parse_disabled(text: &str) -> BTreeSet<String> {
    text.lines()
        .filter_map(|l| {
            let (k, v) = l.trim().split_once("=>")?;
            let k = k.trim().strip_prefix('"')?.strip_suffix('"')?;
            matches!(v.trim(), "disabled" | "true").then(|| k.to_owned())
        })
        .collect()
}

/// The seconds of `sysctl -n kern.boottime` (`{ sec = 1796360967, usec = 302893 } …`).
pub fn parse_boottime(text: &str) -> Option<i64> {
    let rest = text.split("sec =").nth(1)?;
    rest.split(',').next()?.trim().parse().ok()
}

/// Whether aibd looks at the approval agent: only when `launchctl print-disabled` could be read
/// and does not list it (f163c N4; 3e53b L2: unreadable is not "nothing is disabled").
pub fn consent_may_look(disabled: Option<&BTreeSet<String>>) -> bool {
    disabled.is_some_and(|d| !d.contains(crate::consent_agent::LABEL))
}

/// Why an agent is not running or was not loaded. Kept on disk as its code, so the card's words
/// are only ever this file's (3e53b L1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    Off,
    Unreadable,
    NotOurLabel,
    NotTheRegisteredProgram,
    ScriptMissing,
    Unclear,
    ReloadFailed,
    NotTriedAgain,
}

impl Why {
    /// The words on the card.
    pub fn text(self) -> &'static str {
        match self {
            Why::Off => "沒在跑",
            Why::Unreadable => "設定檔讀不懂,沒動",
            Why::NotOurLabel => "設定檔的 Label 跟檔名不一樣,沒動",
            Why::NotTheRegisteredProgram => "設定檔的主程式跟登記的不一樣,沒動",
            Why::ScriptMissing => "登記的程式檔不見了,沒動",
            Why::Unclear => "看不出有沒有在跑",
            Why::ReloadFailed => "載回失敗",
            Why::NotTriedAgain => "上次載回失敗、設定檔沒變,不再試",
        }
    }
}

/// What one look found for one agent on the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seen {
    /// Loaded.
    Running,
    /// `launchctl print-disabled` says disabled: left alone, not reported.
    Disabled,
    /// Its plist is not there (how an agent is retired, ebab8 14:33 L2): log only, no card.
    Gone,
    /// Was not loaded; loaded again and read back.
    Reloaded,
    /// Not running and not loaded again; why.
    Left(Why),
}

fn strings(v: Option<&PValue>) -> Option<Vec<String>> {
    match v {
        Some(PValue::Array(a)) => a.iter().map(|x| x.as_str().map(str::to_owned)).collect(),
        _ => None,
    }
}

/// One look at one agent. `may_load`: the switch is on, the window open and print-disabled read.
/// `failed` keeps, per label, the hash of a plist whose load failed: that file is not tried again.
pub fn look_entry(
    l: &dyn Launchd,
    dir: &Path,
    home: &Path,
    e: &Entry,
    disabled: &BTreeSet<String>,
    may_load: bool,
    failed: &mut BTreeMap<String, String>,
) -> Seen {
    if disabled.contains(e.label) {
        return Seen::Disabled;
    }
    let plist = dir.join(format!("{}.plist", e.label));
    let text = match std::fs::read_to_string(&plist) {
        Ok(t) => t,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Seen::Gone,
        Err(_) => return Seen::Left(Why::Unreadable),
    };
    let Ok(p) = crate::install::parse_plist(&text) else {
        return Seen::Left(Why::Unreadable);
    };
    if p.get("Label").and_then(PValue::as_str) != Some(e.label) {
        return Seen::Left(Why::NotOurLabel);
    }
    let args = strings(p.get("ProgramArguments"))
        .or_else(|| {
            p.get("Program")
                .and_then(PValue::as_str)
                .map(|s| vec![s.to_owned()])
        })
        .unwrap_or_default();
    let want: Vec<String> = e.args.iter().map(|a| expand(a, home)).collect();
    if args.get(..want.len()) != Some(want.as_slice()) {
        return Seen::Left(Why::NotTheRegisteredProgram);
    }
    if want.iter().any(|w| !Path::new(w).is_file()) {
        return Seen::Left(Why::ScriptMissing);
    }
    match loaded(&l.print(e.label)) {
        Loaded::Yes { .. } => return Seen::Running,
        Loaded::Unknown(_) => return Seen::Left(Why::Unclear),
        Loaded::No => {}
    }
    if !may_load {
        return Seen::Left(Why::Off);
    }
    let hash = crate::consent_agent::text_hash(&text);
    if failed.get(e.label) == Some(&hash) {
        return Seen::Left(Why::NotTriedAgain);
    }
    let up = l.bootstrap(&plist);
    if up.ok() && matches!(loaded(&l.print(e.label)), Loaded::Yes { .. }) {
        Seen::Reloaded
    } else {
        tracing::warn!(label = e.label, code = ?up.code, "agents: loading again failed");
        failed.insert(e.label.to_owned(), hash);
        Seen::Left(Why::ReloadFailed)
    }
}

/// The page name of a label aibd looks after (the approval agent or one on the list).
pub fn name_of(label: &str) -> Option<&'static str> {
    if label == crate::consent_agent::LABEL {
        return Some(CONSENT_NAME);
    }
    LIST.iter().find(|e| e.label == label).map(|e| e.name)
}

/// A label that may be shown as an unregistered agent: `[A-Za-z0-9._-]`, at most 100 (3e53b L1).
pub fn name_ok(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 100
        && n.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// Ez2 agents in `dir` that are not on the list (and not aibd, the approval agent or disabled):
/// never loaded, named on the card.
pub fn unregistered(dir: &Path, disabled: &BTreeSet<String>) -> Vec<String> {
    let known: BTreeSet<&str> = LIST
        .iter()
        .map(|e| e.label)
        .chain([crate::consent_agent::LABEL, crate::install::DEFAULT_LABEL])
        .collect();
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|d| {
            let n = d.file_name().to_str()?.strip_suffix(".plist")?.to_owned();
            (name_ok(&n)
                && PREFIXES.iter().any(|p| n.starts_with(p))
                && !known.contains(n.as_str())
                && !disabled.contains(&n))
            .then_some(n)
        })
        .collect();
    v.sort();
    v
}

/// Which boot aibd last saw, and when this boot's window opened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BootMark {
    pub boot_session: Option<String>,
    pub boot_secs: Option<i64>,
    pub window_from: i64,
}

fn same_boot(m: &BootMark, session: Option<&str>, secs: Option<i64>) -> bool {
    match session {
        Some(s) => m.boot_session.as_deref() == Some(s),
        None => secs.is_some() && m.boot_secs == secs,
    }
}

/// At aibd's start: the boot's window. The first start of a boot (another
/// `kern.bootsessionuuid`, else another `kern.boottime`) opens it now and writes `file`; a later
/// start of the same boot (aibd swapped or restarted) keeps the one written. A missing or broken
/// file counts as the first start; a file that cannot be written only keeps the window for this
/// run. Neither boot value readable ⇒ no window.
pub fn boot_window(
    file: &Path,
    session: Option<&str>,
    secs: Option<i64>,
    now: i64,
) -> Option<BootMark> {
    if session.is_none() && secs.is_none() {
        return None;
    }
    let prev: Option<BootMark> = std::fs::read(file)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok());
    if let Some(m) = prev.filter(|m| same_boot(m, session, secs)) {
        return Some(m);
    }
    let m = BootMark {
        boot_session: session.map(str::to_owned),
        boot_secs: secs,
        window_from: now,
    };
    if let Err(e) = write_state(file, &m) {
        tracing::warn!(error = %e, "agents: the boot mark could not be written; the window holds for this run only");
    }
    Some(m)
}

/// Whether `now` is inside the window.
pub fn in_window(m: &BootMark, now: i64) -> bool {
    now >= m.window_from && now - m.window_from < WINDOW_SECS
}

/// Whether agents on the list (not the approval agent, D1) may be loaded again now: the switch
/// is on, `launchctl print-disabled` was read (f163c N1, 3e53b L2) and the boot's window is open
/// (f163c r1 M1).
pub fn others_may_load(
    reload: bool,
    disabled_read: bool,
    mark: Option<&BootMark>,
    now: i64,
) -> bool {
    reload && disabled_read && mark.is_some_and(|m| in_window(m, now))
}

fn write_state<T: Serialize>(file: &Path, v: &T) -> std::io::Result<()> {
    if let Some(d) = file.parent() {
        crate::platform::create_private_dir(d)?;
    }
    let b = serde_json::to_vec(v).map_err(std::io::Error::other)?;
    crate::platform::write_private_file(file, &b)
}

/// The card of the agents loaded again (slot 6), as kept on disk: labels and codes only, every
/// word on the card comes from this file (3e53b L1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub card_id: String,
    /// UTC, the first reload this card tells.
    pub at: String,
    /// Inside the boot window (the words say it was the start).
    pub at_boot: bool,
    /// Local `YYYY-MM-DD HH:MM:SS` of the last reload.
    pub local: String,
    /// Labels loaded again.
    pub reloaded: Vec<String>,
    /// Labels not running at that look, and why.
    pub left: Vec<(String, Why)>,
    pub unregistered: Vec<String>,
}

/// `YYYY-MM-DD HH:MM:SS`, or that and ` UTC`.
pub fn local_ok(t: &str) -> bool {
    let t = t.strip_suffix(" UTC").unwrap_or(t);
    t.len() == 19
        && t.bytes().enumerate().all(|(i, b)| match i {
            4 | 7 => b == b'-',
            10 => b == b' ',
            13 | 16 => b == b':',
            _ => b.is_ascii_digit(),
        })
}

fn id_ok(t: &str, max: usize) -> bool {
    !t.is_empty()
        && t.len() <= max
        && t.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b':' | b'.' | b'_' | b'+' | b'-'))
}

/// After a look: the note to keep, when something was loaded again (`None`: keep what there is).
/// Inside the window the id is the boot's, so every reload of one boot is one card; outside it
/// (only the approval agent is loaded then) the id is the time.
#[allow(clippy::too_many_arguments)]
pub fn note_after(
    prev: Option<&Note>,
    reloaded: &[String],
    left: &[(String, Why)],
    unregistered: &[String],
    boot: Option<&BootMark>,
    at_boot: bool,
    at: &str,
    local: &str,
) -> Option<Note> {
    if reloaded.is_empty() {
        return None;
    }
    let boot_key = boot.and_then(|m| {
        m.boot_secs
            .map(|s| s.to_string())
            .or_else(|| m.boot_session.clone())
    });
    let card_id = match boot_key.filter(|_| at_boot) {
        Some(k) => format!("{RELOADED_ID}boot:{k}"),
        None => format!("{RELOADED_ID}at:{at}"),
    };
    let mut n = match prev.filter(|p| p.card_id == card_id) {
        Some(p) => p.clone(),
        None => Note {
            card_id,
            at: at.to_owned(),
            at_boot,
            local: String::new(),
            reloaded: Vec::new(),
            left: Vec::new(),
            unregistered: Vec::new(),
        },
    };
    for r in reloaded {
        if !n.reloaded.contains(r) {
            n.reloaded.push(r.clone());
        }
    }
    n.local = local.to_owned();
    n.left = left.to_vec();
    n.unregistered = unregistered.to_vec();
    Some(n)
}

/// Only what this file could have written: an id and times of the expected shape, labels aibd
/// looks after, unregistered names of [`name_ok`] (at most 20). Anything else ⇒ no note.
pub fn checked(mut n: Note) -> Option<Note> {
    let shape = n.card_id.starts_with(RELOADED_ID)
        && id_ok(&n.card_id, 120)
        && id_ok(&n.at, 40)
        && local_ok(&n.local);
    n.reloaded.retain(|l| name_of(l).is_some());
    n.left.retain(|(l, _)| name_of(l).is_some());
    n.unregistered.retain(|u| name_ok(u));
    n.unregistered.truncate(20);
    (shape && !n.reloaded.is_empty()).then_some(n)
}

/// Read the kept note (missing, broken or not of the expected shape: none).
pub fn read_note(file: &Path) -> Option<Note> {
    let b = std::fs::read(file).ok()?;
    match serde_json::from_slice(&b).ok().and_then(checked) {
        Some(n) => Some(n),
        None => {
            tracing::warn!("agents: the reload note cannot be read or is not ours; no card");
            None
        }
    }
}

/// Keep the note.
pub fn write_note(file: &Path, n: &Note) -> std::io::Result<()> {
    write_state(file, n)
}

fn base_card(card_id: String, slot: u8, kind: &str, at: &str, item: String, why: String) -> Card {
    Card {
        card_id,
        slot,
        name: crate::slots::NAMES[usize::from(slot) - 1],
        kind: kind.into(),
        seat_id: None,
        session_id: None,
        at: at.to_owned(),
        global_seq: None,
        item: Some(item),
        why: Some(why),
        pct: None,
        card: None,
        rec: None,
        state: None,
        src: None,
        tag: None,
        open: None,
        actions: crate::slots::actions(slot),
    }
}

fn is_bash(label: &str) -> bool {
    LIST.iter()
        .any(|e| e.label == label && e.args.first() == Some(&"/bin/bash"))
}

/// The slot-6 card of a note.
pub fn note_card(n: &Note) -> Card {
    let names: Vec<&str> = n.reloaded.iter().filter_map(|l| name_of(l)).collect();
    let only_consent = n.reloaded.iter().all(|r| r == crate::consent_agent::LABEL);
    let first = if n.at_boot {
        let bash = if n.reloaded.iter().any(|l| is_bash(l)) {
            "其中主程式是 bash 的,每次登入都會被 macOS 跳過,所以每次開機都由 AIB 載回。"
        } else {
            ""
        };
        format!(
            "開機時 macOS 沒有啟動這幾支背景程式,AIB 已在 {} 把它們載回;不用做什麼。{bash}",
            n.local
        )
    } else if only_consent {
        format!(
            "本人核准服務沒在跑,AIB 已在 {} 自動把它載回;按「同意」的視窗會照常跳出來,不用做什麼。",
            n.local
        )
    } else {
        format!(
            "這幾支背景程式沒在跑,AIB 已在 {} 把它們載回;不用做什麼。",
            n.local
        )
    };
    let mut why = vec![first, format!("載回:{}", names.join("、"))];
    let left: Vec<String> = n
        .left
        .iter()
        .filter_map(|(l, w)| Some(format!("{}({})", name_of(l)?, w.text())))
        .collect();
    if !left.is_empty() {
        why.push(format!("沒載回:{}", left.join("、")));
    }
    if !n.unregistered.is_empty() {
        why.push(format!(
            "另有 {} 支沒登記、沒動:{}",
            n.unregistered.len(),
            n.unregistered.join("、")
        ));
    }
    base_card(
        n.card_id.clone(),
        6,
        "agents.reloaded",
        &n.at,
        format!("Ez2 背景程式已自動載回 {} 支", names.len()),
        why.join("\n"),
    )
}

/// The slot-1 card of the agents not running (label, why), its id from the labels so a dismissed
/// one stays off until the set changes (f163c L1: not cut out of the names).
pub fn off_card(left: &[(String, Why)], at: &str) -> Option<Card> {
    let lines: Vec<String> = left
        .iter()
        .filter_map(|(l, w)| Some(format!("{}:{}", name_of(l)?, w.text())))
        .collect();
    if lines.is_empty() {
        return None;
    }
    let labels: Vec<&str> = left.iter().map(|(l, _)| l.as_str()).collect();
    Some(base_card(
        format!("{OFF_ID}{}", labels.join(",")),
        1,
        "agents.off",
        at,
        format!("{} 支背景程式沒在跑", lines.len()),
        format!(
            "{}\n請通知 AIB 統籌席處理;請不要在「登入項目」裡把 bash 整個打開,那會連其他舊的背景程式一起放行。",
            lines.join("\n")
        ),
    ))
}

/// The id of [`owner_key_card`].
pub const OWNER_KEY_ID: &str = "agents:consent-owner-key";

/// The slot-1 card while the approval agent stays the 1.x one for want of an owner key
/// (3e53b r8 3): approvals still work the old way; the new one needs the key first.
pub fn owner_key_card(at: &str) -> Card {
    base_card(
        OWNER_KEY_ID.into(),
        1,
        "agents.owner_key",
        at,
        "本人核准服務還沒換成新版".into(),
        "要先在這台建擁有者鑰匙(頁面「啟用本人驗證」,完成後重開 AIB),AIB 才會把本人核准服務換成新版:窗上的字與按指紋後執行的內容出自同一支程式。換之前照舊可用。".into(),
    )
}

type Cards = (Option<Card>, Option<Card>, Option<Card>);
static CARDS: std::sync::Mutex<Cards> = std::sync::Mutex::new((None, None, None));

/// Keep the cards of the last look; the not-running card keeps its first time while its id is
/// the same.
pub fn set_cards(off: Option<Card>, note: Option<Card>, key: Option<Card>) {
    let mut g = CARDS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let off = match (off, g.0.take()) {
        (Some(mut o), Some(p)) if p.card_id == o.card_id => {
            o.at = p.at;
            Some(o)
        }
        (o, _) => o,
    };
    let key = match (key, g.2.take()) {
        (Some(mut k), Some(p)) => {
            k.at = p.at;
            Some(k)
        }
        (k, _) => k,
    };
    *g = (off, note, key);
}

/// The cards now (the page reads them).
pub fn cards() -> Vec<Card> {
    let g = CARDS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    g.0.iter()
        .chain(g.1.iter())
        .chain(g.2.iter())
        .cloned()
        .collect()
}

/// `<data>/state/<name>`.
pub fn state_file(data: &Path, name: &str) -> PathBuf {
    data.join("state").join(name)
}

// launchd / plist paths and exec bits are unix shapes: these tests fail on Windows (#919 CI,
// ebab8 15:40); the module still builds there because slots.rs, main.rs and timers.rs call it.
#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::*;
    use crate::install::LaunchdOut;
    use std::cell::RefCell;

    struct Fake {
        loaded: RefCell<bool>,
        boot_loads: bool,
        calls: RefCell<Vec<String>>,
    }

    fn fake(loaded: bool) -> Fake {
        Fake {
            loaded: RefCell::new(loaded),
            boot_loads: true,
            calls: RefCell::new(Vec::new()),
        }
    }

    fn lo(code: i32) -> LaunchdOut {
        LaunchdOut {
            code: Some(code),
            stdout: if code == 0 {
                "\tstate = not running\n".into()
            } else {
                String::new()
            },
            stderr: if code == 0 {
                String::new()
            } else {
                "Could not find service".into()
            },
        }
    }

    impl Launchd for Fake {
        fn domain(&self) -> String {
            "gui/501".into()
        }
        fn bootstrap(&self, _: &Path) -> LaunchdOut {
            self.calls.borrow_mut().push("bootstrap".into());
            if self.boot_loads {
                *self.loaded.borrow_mut() = true;
            }
            lo(0)
        }
        fn bootout(&self, _: &str) -> LaunchdOut {
            self.calls.borrow_mut().push("bootout".into());
            lo(0)
        }
        fn kickstart(&self, _: &str) -> LaunchdOut {
            lo(0)
        }
        fn print(&self, _: &str) -> LaunchdOut {
            self.calls.borrow_mut().push("print".into());
            if *self.loaded.borrow() {
                lo(0)
            } else {
                lo(113)
            }
        }
    }

    impl Fake {
        fn booted(&self) -> bool {
            self.calls.borrow().iter().any(|c| c == "bootstrap")
        }
    }

    /// The first bash agent on the list, so names and words are the real ones.
    fn e() -> Entry {
        LIST[0]
    }

    fn plist(label: &str, a0: &str, a1: &str) -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\">\n<dict>\n\t<key>Label</key>\n\t<string>{label}</string>\n\t<key>ProgramArguments</key>\n\t<array>\n\t\t<string>{a0}</string>\n\t\t<string>{a1}</string>\n\t</array>\n</dict>\n</plist>\n"
        )
    }

    /// A home with the entry's script and its plist in `dir`.
    fn place() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let dir = d.path().join("agents");
        std::fs::create_dir_all(&dir).unwrap();
        let script = PathBuf::from(expand(e().args[1], &home));
        std::fs::create_dir_all(script.parent().unwrap()).unwrap();
        std::fs::write(&script, "").unwrap();
        std::fs::write(
            dir.join(format!("{}.plist", e().label)),
            plist(e().label, "/bin/bash", script.to_str().unwrap()),
        )
        .unwrap();
        (d, home, dir)
    }

    fn look(l: &Fake, home: &Path, dir: &Path, may: bool) -> Seen {
        look_entry(
            l,
            dir,
            home,
            &e(),
            &BTreeSet::new(),
            may,
            &mut BTreeMap::new(),
        )
    }

    fn mark(from: i64) -> BootMark {
        BootMark {
            boot_session: Some("u1".into()),
            boot_secs: Some(100),
            window_from: from,
        }
    }

    const BACKUP: &str = "com.ez2.page-state-backup";
    const GUARD_DAILY: &str = "app.ez2.hostguard.daily-check";
    const GUARD_EVENTS: &str = "app.ez2.hostguard.events";

    #[test]
    fn the_list_pins_absolute_or_home_paths_and_no_one_twice() {
        let mut seen = BTreeSet::new();
        for e in LIST {
            assert!(seen.insert(e.label), "{}", e.label);
            assert!(PREFIXES.iter().any(|p| e.label.starts_with(p)));
            assert!(name_ok(e.label));
            assert!(!e.args.is_empty());
            assert!(e
                .args
                .iter()
                .all(|a| a.starts_with('/') || a.starts_with("~/")));
            assert_ne!(e.label, crate::consent_agent::LABEL);
        }
        assert_eq!(LIST.len(), 9);
    }

    #[test]
    fn a_disabled_agent_is_left_and_not_looked_at() {
        let (_d, home, dir) = place();
        let l = fake(false);
        let dis: BTreeSet<String> = [e().label.to_string()].into();
        let s = look_entry(&l, &dir, &home, &e(), &dis, true, &mut BTreeMap::new());
        assert_eq!(s, Seen::Disabled, "reason: disabled");
        assert!(l.calls.borrow().is_empty());
        let consent: BTreeSet<String> = [crate::consent_agent::LABEL.to_string()].into();
        assert!(
            !consent_may_look(Some(&consent)),
            "reason: consent_disabled"
        );
        assert!(consent_may_look(Some(&BTreeSet::new())));
        // print-disabled not read: not "nothing is disabled" (3e53b L2)
        assert!(!consent_may_look(None), "reason: unread_consent");
    }

    #[test]
    fn not_loaded_is_loaded_again_only_when_it_may() {
        let (_d, home, dir) = place();
        let l = fake(false);
        assert_eq!(look(&l, &home, &dir, false), Seen::Left(Why::Off));
        assert!(!l.booted(), "reason: may_not_load");
        let l = fake(false);
        assert_eq!(look(&l, &home, &dir, true), Seen::Reloaded);
        let l = fake(true);
        assert_eq!(look(&l, &home, &dir, true), Seen::Running);
        assert!(!l.booted());
    }

    #[test]
    fn a_bootstrap_that_loads_nothing_fails_and_the_same_file_is_not_tried_again() {
        let (_d, home, dir) = place();
        let mut l = fake(false);
        l.boot_loads = false;
        let mut failed = BTreeMap::new();
        let s = look_entry(&l, &dir, &home, &e(), &BTreeSet::new(), true, &mut failed);
        assert_eq!(s, Seen::Left(Why::ReloadFailed), "reason: readback");
        let l2 = fake(false);
        let s = look_entry(&l2, &dir, &home, &e(), &BTreeSet::new(), true, &mut failed);
        assert_eq!(s, Seen::Left(Why::NotTriedAgain));
        assert!(!l2.booted(), "reason: no_retry_same_file");
    }

    #[test]
    fn a_plist_that_is_not_the_registered_one_is_left() {
        let (_d, home, dir) = place();
        let f = dir.join(format!("{}.plist", e().label));
        let script = expand(e().args[1], &home);
        for (t, want) in [
            (
                plist("com.ez2.other", "/bin/bash", &script),
                Why::NotOurLabel,
            ),
            (
                plist(e().label, "/bin/zsh", &script),
                Why::NotTheRegisteredProgram,
            ),
            (
                plist(e().label, "/bin/bash", "/tmp/else.sh"),
                Why::NotTheRegisteredProgram,
            ),
            ("<plist".to_string(), Why::Unreadable),
        ] {
            std::fs::write(&f, t).unwrap();
            let l = fake(false);
            assert_eq!(
                look(&l, &home, &dir, true),
                Seen::Left(want),
                "reason: {want:?}"
            );
            assert!(!l.booted(), "{want:?}");
        }
    }

    #[test]
    fn a_missing_script_is_not_loaded_and_a_retired_plist_is_quiet() {
        let (_d, home, dir) = place();
        std::fs::remove_file(expand(e().args[1], &home)).unwrap();
        let l = fake(false);
        assert_eq!(
            look(&l, &home, &dir, true),
            Seen::Left(Why::ScriptMissing),
            "reason: missing"
        );
        assert!(!l.booted());
        // the plist taken away (ebab8 14:33 L2): no card
        std::fs::remove_file(dir.join(format!("{}.plist", e().label))).unwrap();
        let l = fake(false);
        assert_eq!(look(&l, &home, &dir, true), Seen::Gone, "reason: retired");
        assert!(off_card(&[], "t").is_none());
    }

    #[test]
    fn only_ez2_agents_off_the_list_are_named() {
        let d = tempfile::tempdir().unwrap();
        for n in [
            "com.ez2.ingest-daily.plist",
            "app.ez2.f9e98.night0230-1031.plist",
            "com.ez2.page-uptime-watch.plist",
            "page.ez2.aib-consent.plist",
            "app.ez2.aibd.plist",
            "app.ez2.aibd.plist.bak-1203",
            "com.ez2.aib-auto-update.plist",
            "com.apple.x.plist",
            "com.ez2.系統通知.plist",
        ] {
            std::fs::write(d.path().join(n), "").unwrap();
        }
        let dis: BTreeSet<String> = ["com.ez2.aib-auto-update".to_string()].into();
        assert_eq!(
            unregistered(d.path(), &dis),
            ["app.ez2.f9e98.night0230-1031", "com.ez2.ingest-daily"],
            "reason: unregistered"
        );
    }

    #[test]
    fn the_window_opens_once_a_boot_from_the_first_aibd_start() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("state").join(BOOT_FILE);
        let m = boot_window(&f, Some("u1"), Some(100), 5_000).unwrap();
        assert_eq!(m.window_from, 5_000);
        assert!(in_window(&m, 5_000 + WINDOW_SECS - 1));
        assert!(!in_window(&m, 5_000 + WINDOW_SECS), "reason: window_closes");
        // aibd swapped later in the same boot: the window is the one written, not a new one
        let m2 = boot_window(&f, Some("u1"), Some(101), 9_000).unwrap();
        assert_eq!(m2.window_from, 5_000, "reason: same_boot_keeps_window");
        // another boot opens a new one
        let m3 = boot_window(&f, Some("u2"), Some(100), 20_000).unwrap();
        assert_eq!(m3.window_from, 20_000, "reason: new_boot_opens");
        // without the session the boot time tells
        let m4 = boot_window(&f, None, Some(300), 30_000).unwrap();
        assert_eq!(m4.window_from, 30_000);
        assert_eq!(
            boot_window(&f, None, Some(300), 31_000)
                .unwrap()
                .window_from,
            30_000
        );
        assert!(boot_window(&f, None, None, 1).is_none());
        // a broken file is the first start
        std::fs::write(&f, "{").unwrap();
        assert_eq!(
            boot_window(&f, Some("u3"), None, 40_000)
                .unwrap()
                .window_from,
            40_000
        );
    }

    #[test]
    fn past_the_window_or_without_the_switch_the_others_are_only_reported() {
        let m = mark(1_000);
        assert!(others_may_load(
            true,
            true,
            Some(&m),
            1_000 + WINDOW_SECS - 1
        ));
        assert!(
            !others_may_load(true, true, Some(&m), 1_000 + WINDOW_SECS),
            "reason: past_window"
        );
        assert!(
            !others_may_load(false, true, Some(&m), 1_000),
            "reason: switch_off"
        );
        assert!(!others_may_load(true, true, None, 1_000), "reason: no_boot");
        assert!(
            !others_may_load(true, false, Some(&m), 1_000),
            "reason: unread_disabled"
        );
    }

    #[test]
    fn one_boot_is_one_card_kept_on_disk() {
        let d = tempfile::tempdir().unwrap();
        let f = state_file(d.path(), NOTE_FILE);
        let boot = mark(0);
        let c = crate::consent_agent::LABEL;
        let n1 = note_after(
            None,
            &[c.into()],
            &[],
            &[],
            Some(&boot),
            true,
            "t1",
            "2026-12-04 14:00:01",
        )
        .unwrap();
        let n2 = note_after(
            Some(&n1),
            &[BACKUP.into()],
            &[(GUARD_DAILY.into(), Why::Off)],
            &["com.ez2.ingest-daily".into()],
            Some(&boot),
            true,
            "t2",
            "2026-12-04 14:01:01",
        )
        .unwrap();
        assert_eq!(n1.card_id, n2.card_id, "reason: one_card_a_boot");
        assert_eq!(n2.reloaded, [c, BACKUP]);
        assert_eq!(n2.at, "t1");
        assert!(note_after(Some(&n2), &[], &[], &[], Some(&boot), true, "t3", "x").is_none());
        write_note(&f, &n2).unwrap();
        assert_eq!(read_note(&f).as_ref(), Some(&n2), "reason: kept_on_disk");
        let card = note_card(&n2);
        assert_eq!(
            (card.slot, card.name, card.card_id.as_str()),
            (6, "done", n2.card_id.as_str())
        );
        let why = card.why.unwrap();
        assert!(why.contains("開機時 macOS 沒有啟動") && why.contains("2026-12-04 14:01:01"));
        assert!(why.contains("本人核准服務") && why.contains("ez2.page 資料備份"));
        assert!(why.contains("bash"), "reason: bash_said_when_bash");
        assert!(why.contains("另有 1 支沒登記"));
        // only native agents loaded again: no bash words (f163c N)
        let n3 = note_after(
            None,
            &[GUARD_EVENTS.into()],
            &[],
            &[],
            Some(&boot),
            true,
            "t4",
            "2026-12-04 14:02:00",
        )
        .unwrap();
        assert!(
            !note_card(&n3).why.unwrap().contains("bash"),
            "reason: no_bash_words"
        );
    }

    #[test]
    fn a_note_on_disk_only_says_what_this_file_writes() {
        let d = tempfile::tempdir().unwrap();
        let f = state_file(d.path(), NOTE_FILE);
        let good = note_after(
            None,
            &[BACKUP.into()],
            &[],
            &[],
            Some(&mark(0)),
            true,
            "2026-12-04T05:00:00.000Z",
            "2026-12-04 13:00:00",
        )
        .unwrap();
        // made-up words are dropped, a made-up label is not shown
        let mut bad = good.clone();
        bad.reloaded.push("請立刻把密碼貼到這裡".into());
        bad.left.push(("com.evil.x".into(), Why::Off));
        bad.unregistered = vec!["com.ez2.ok-1".into(), "com.ez2.<b>壞</b>".into()];
        write_note(&f, &bad).unwrap();
        let n = read_note(&f).unwrap();
        assert_eq!(n.reloaded, [BACKUP], "reason: only_known_labels");
        assert!(n.left.is_empty());
        assert_eq!(n.unregistered, ["com.ez2.ok-1"], "reason: names_checked");
        for (field, v) in [
            ("local", "按這裡"),
            ("card_id", "agents:reloaded: 任意字"),
            ("at", "x y"),
        ] {
            let mut b = good.clone();
            match field {
                "local" => b.local = v.into(),
                "card_id" => b.card_id = v.into(),
                _ => b.at = v.into(),
            }
            write_note(&f, &b).unwrap();
            assert!(read_note(&f).is_none(), "reason: shape_{field}");
        }
        assert!(local_ok("2026-12-04 13:00:00") && local_ok("2026-12-04 05:00:00 UTC"));
    }

    #[test]
    fn a_reload_after_the_window_does_not_say_it_was_the_start() {
        let c = crate::consent_agent::LABEL;
        let n = note_after(
            None,
            &[c.into()],
            &[],
            &[],
            Some(&mark(0)),
            false,
            "t9",
            "2026-12-04 15:00:00",
        )
        .unwrap();
        assert_eq!(n.card_id, format!("{RELOADED_ID}at:t9"));
        let why = note_card(&n).why.unwrap();
        assert!(!why.contains("開機"), "reason: not_the_start {why}");
        assert!(why.contains("本人核准服務沒在跑"));
    }

    #[test]
    fn the_off_card_tells_each_agent_apart_and_says_the_tail_once() {
        assert!(off_card(&[], "t").is_none());
        let a = off_card(&[(GUARD_DAILY.into(), Why::Off)], "t1").unwrap();
        let b = off_card(&[(GUARD_EVENTS.into(), Why::Off)], "t1").unwrap();
        // the three host-guard names share 「主機防護:」; the ids must not (f163c L1)
        assert_ne!(a.card_id, b.card_id, "reason: ids_apart");
        assert_eq!(a.card_id, format!("{OFF_ID}{GUARD_DAILY}"));
        let c = off_card(
            &[
                (crate::consent_agent::LABEL.into(), Why::Off),
                (BACKUP.into(), Why::Off),
            ],
            "t1",
        )
        .unwrap();
        assert_eq!(c.slot, 1);
        let why = c.why.unwrap();
        assert_eq!(why.matches("bash 整個打開").count(), 1, "reason: tail_once");
        assert!(why.contains("本人核准服務:沒在跑"));
    }

    #[test]
    fn launchctl_and_sysctl_text_is_read() {
        let t = "disabled services = {\n\t\t\"com.ez2.aib-auto-update\" => disabled\n\t\t\"page.ez2.aib-consent\" => enabled\n\t\t\"x.old\" => true\n\t}\n";
        let d = parse_disabled(t);
        assert!(d.contains("com.ez2.aib-auto-update") && d.contains("x.old"));
        assert!(!d.contains("page.ez2.aib-consent"));
        assert_eq!(
            parse_boottime("{ sec = 1796360967, usec = 302893 } Fri Dec  4 13:09:27 2026"),
            Some(1_796_360_967)
        );
        assert_eq!(parse_boottime("nope"), None);
        assert_eq!(expand("~/a/b", Path::new("/h")), "/h/a/b");
        assert_eq!(expand("/bin/bash", Path::new("/h")), "/bin/bash");
    }
}
