// SPDX-License-Identifier: Apache-2.0
//! What a seat-open command means, from its words alone (B4-1a, PLAN-b4-cockpit-rust-a9136-1113).
//!
//! Port of the argument rules of the frozen 1.x launcher `aib/src/cockpit/aib`
//! (`aib <provider> <dgrs|safe> <persona> [cabin|new] [<N>sits] [dm] [gameworld] [flags]`,
//! flag loop :1051–1104, trailing words :1110–1124, batch :1139–1150, fourth word
//! :1249–1266, checks :1289–1406, model shape :1473). [`parse_open`] gives an
//! [`OpenSpec`] or the first refusal 1.x gives for the same words, with its i18n key
//! and exit code. It touches no file, process or window, so it runs the same on
//! macOS, Linux and Windows.
//!
//! The checks only the caller can make — the cabin lookup (short code, socket), the kill
//! switch, the edition and bot checks of one AI, and which persona card the third word
//! names — are asked through [`Context`] at the
//! point 1.x makes them, so the first refusal is still 1.x's ([`parse_open`] skips them).
//! Left to the caller after a parse (B4-1b, `aibd ctl seat open`): the in-pane default
//! cabin, the model default, whether the AI's program is installed, and every side
//! effect. `aib seat re-register` (its own argv) is not parsed here.
//!
//! The environment is read through `env` (tests inject it): `AIB_DRY_RUN`,
//! `AIB_PROBE_LIVE`, `EZ2_AIB_INSTANCE`. Pass `|k| std::env::var(k).ok()`: on Windows that
//! lookup already ignores case.
//!
//! The third word is a persona, not a role (Andy 11-14 B4-1a2: 「我不再想綁定 root / pm / dev
//! 這些指令了，我想直接用人格取代」): a card's 6-character uid or its name, looked up among the
//! cards ([`Context::persona`], [`find_persona`]). The seat is opened bound to that card, so
//! there is no role, no captain role (`EZ2_AIB_CAPTAIN_ROLES`) and no custom-role escape
//! (`AIB_ALLOW_CUSTOM_ROLE`) any more; the frozen 1.x launcher keeps its roles until it retires.
//!
//! Known differences from 1.x, all stricter:
//! - a batch count too large for `u32` (`99999999999sits`) is a usage error, reported
//!   after every other check; 1.x passed it on to the batch script.
//! - `--thread` values are matched as ASCII; 1.x's bash glob ranges could follow the
//!   locale.
//! - an AI's name holding a space (`"claude codex"`) is refused; 1.x's glob over the
//!   space-separated list let it through.

use std::fmt;

pub mod measured;
pub use measured::{claude_version_ok, measured_for, Measured, MEASURED};
pub mod pipe;
pub use pipe::{
    add_persona_file, agy_safe_refusal, agy_version_ok, agy_work_refusal, claude_project_dir,
    codex_version_ok, codex_work_args, copilot_safe_refusal, copilot_version_ok,
    copilot_work_refusal, grok_safe_refusal, grok_version_ok, grok_work_refusal, is_agy_work_argv,
    is_copilot_work_argv, is_grok_work_argv, pipe_argv, pipe_modes, resume_argv, PipeRefused,
    AGY_MEASURED, COPILOT_PINNED, PIPE_PROVIDERS, RESUME_FLAG,
};

/// The AIs a seat can open with (1.x `PROVIDERS`, :147).
pub const PROVIDERS: &[&str] = &[
    "claude",
    "codex",
    "agy",
    "copilot",
    "grok",
    "deepseek",
    "nvidia",
    "openrouter",
    "typesafe",
    "openrouterjev",
    "grokbot",
    "codexbot",
    "claudebot",
    "musebot",
];

/// The brands AIB 2.0 opens a seat with (SPEC-workspace-multiseat §22, Andy 11-18 22:2x):
/// the ones aibd drives through a pipe. `agy` (Antigravity) joined 11-28 (BUG-addai-picker
/// B4, Andy 「應該支援五種」). [`PROVIDERS`] stays the 1.x list the old command line reads; it
/// is never shown on a page.
pub const AIB2_BRANDS: &[&str] = &["claude", "codex", "grok", "copilot", "agy"];

/// 1.x `MODES` (:148): `dgrs` = the AI changes files and runs commands without asking.
pub const MODES: &[&str] = &["dgrs", "safe"];

/// The modes a 2.0 seat opens in: 1.x's [`MODES`] and `work` (N-ws-live-in W1, 519d0 11-19
/// 10:44, DESIGN-seat-work-tier-a9136-1119): the seat's built-in tools are a fixed list,
/// confined to its own folder; anything off the list is refused by the provider, nobody is
/// asked. Not a defense against a same-user AI (GUIDE-same-user-ai-threat-model): `node --test`
/// on the list runs any test code the seat writes, and the folder's own `.git/config` is the
/// seat's to write (5d33a N1 on ecf54f91d): it keeps a careful seat from slips, no more.
///
/// `host` (B3 slice 3, DESIGN-hostmode-3e53b-1123 r5 §1, 3e53b PRE-READ-host-b2b4 r1): a
/// claude seat with no built-in tool at all and no settings file (`--tools ""`,
/// `--setting-sources ""`); its only reach is aibd's own tools, which run commands on the test
/// containers the owner assigned it (fingerprint at open). Locally it is a safe seat.
///
/// `site` (管理網站, DESIGN-jn-siteseat-08de5-1202 r2; ebab8 12-02 00:37 A): a claude seat
/// started as a `work` seat (its own folder, [`WORK_TOOLS`], refusals final) that aibd also
/// gives its site tools. On Windows there is no OS sandbox: only claude's `--restricted` keeps
/// the file tools in the folder (the page says so).
pub const SEAT_MODES: &[&str] = &["dgrs", "safe", "work", "host", "site"];

/// Whether `mode` is started as a work seat in its own folder (`work`, `site`).
pub fn in_folder(mode: &str) -> bool {
    mode == "work" || mode == "site"
}

/// Whether `mode`'s `--settings` holds claude's sandbox (`unix` = this build is unix): a work
/// seat always (on Windows claude then refuses to start: c2f0b 12-02 00:46, held tight); a site
/// seat only where the sandbox runs. On Windows a site seat has no command to sandbox (no Bash,
/// [`SITE_BUILTINS`]) and is given [`SITE_WIN_SETTINGS`] (3e53b / ebab8 12-02 00:4x).
pub fn sandboxed(mode: &str, unix: bool) -> bool {
    mode == "work" || (mode == "site" && unix)
}

/// A site seat's `--settings` on Windows: no sandbox (claude refuses to start without a working
/// one), reads outside its folder still refused; `--restricted` and [`SITE_BUILTINS`] unchanged.
pub const SITE_WIN_SETTINGS: &str =
    r#"{"permissions":{"blockReadsOutsideWorkingDirectories":true}}"#;

/// W1: the built-ins a `work` seat has (`--tools`).
pub const WORK_TOOLS: &str = "Read,Glob,Grep,Edit,Write,Bash";

/// A `site` seat's built-ins (3e53b on ebab8 12-02 00:37 A, condition 1): the file tools only;
/// no Bash, PowerShell or WebFetch is named, so none is there to allow.
pub const SITE_BUILTINS: &str = "Read,Glob,Grep,Edit,Write";

/// W1 condition 5 (5d33a CHECK-preview-work-seat, PREREAD-worktierpv2 M2): a work seat's
/// commands run in claude's own sandbox, never outside it (`failIfUnavailable`,
/// `allowUnsandboxedCommands: false`), and read nothing outside the seat's folder
/// (`blockReadsOutsideWorkingDirectories`; the system temp folder stays readable). Checked on
/// this Mac with claude 2.1.328 and `--restricted`: test code `node --test` ran read a file
/// under HOME as EPERM, the Read tool on it was refused, and `git add` / `commit` / `show` in
/// the folder worked. Where claude has no sandbox (Windows today) the seat's commands fail
/// instead of running unconfined.
///
/// `/var/folders` (the account's own temp folders: other sessions' drafts and outputs) is
/// read-denied too (5d33a DESIGNREVIEW-workseat-isolation M2; this Mac: the probe EPERM,
/// node --test / git exit 0, git prints one xcrun cache warning). So is claude's own temp
/// folder `/private/tmp/claude-<uid>` (5d33a PREREAD-workguard M: every session's tool
/// outputs are under it; this Mac: another session's output EPERM, node --test / git add /
/// commit with no error). The rest of `/private/tmp` is not: denying all of it breaks
/// claude's shell wrapper (every command exit 1) — 519d0 takes that to a council.
pub const WORK_SETTINGS: &str = r#"{"sandbox":{"enabled":true,"failIfUnavailable":true,"allowUnsandboxedCommands":false,"filesystem":{"denyRead":["/var/folders"]}},"permissions":{"blockReadsOutsideWorkingDirectories":true}}"#;

/// [`WORK_SETTINGS`] with claude's temp folder of the account `uid` read-denied as well
/// (`None`: the uid is not known, the folder is left out).
pub fn work_settings(uid: Option<u32>) -> String {
    match uid {
        Some(u) => WORK_SETTINGS.replacen(
            r#""denyRead":["/var/folders"]"#,
            &format!(r#""denyRead":["/var/folders","/private/tmp/claude-{u}"]"#),
            1,
        ),
        None => WORK_SETTINGS.to_owned(),
    }
}

/// The account's uid, read off its home folder's owner (no libc here); `None` off unix.
pub fn home_uid() -> Option<u32> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let home = std::env::var_os("HOME")?;
        std::fs::metadata(home).ok().map(|m| m.uid())
    }
    #[cfg(not(unix))]
    {
        None
    }
}

/// A work seat loads no settings file at all (5d33a DESIGNREVIEW M1: a hook it wrote in its
/// folder's `.claude/` would run outside the sandbox at the next open). This Mac, claude
/// 2.1.328: a `.claude/settings.local.json` hook ran with `project,local` and no
/// `--restricted`, not with `--restricted`, not with an empty list; the sandbox also refuses
/// the seat's write to that file. Both kept: the empty list does not lean on --restricted.
pub const WORK_SETTING_SOURCES: &str = "";

/// W1: what a `work` seat may use without asking (`--allowedTools`, claude 2.1.327 syntax
/// `Bash(<command> *)`); the file tools stay inside its folder (`--restricted`). Bash
/// (DECISION-council-webdev-8h, 5d33a M2 on ecf54f91d): fixed git commands with no free
/// arguments (a free `git diff *` takes `--no-index` / `--output=` and reads or writes any
/// path, `ls *` lists any folder), `git commit -m`, and `node --test`, which runs test code
/// (see [`SEAT_MODES`]). `aib test` is not on it: it needs the test machines' ssh, which a
/// non-safe seat never gets.
pub const WORK_ALLOWED: &[&str] = &[
    "Read",
    "Glob",
    "Grep",
    "Edit",
    "Write",
    "Bash(git status)",
    "Bash(git diff)",
    "Bash(git diff --stat)",
    "Bash(git diff --cached)",
    "Bash(git log --oneline -20)",
    "Bash(git show HEAD)",
    "Bash(git show --stat HEAD)",
    "Bash(git add -A)",
    "Bash(git add *)", // a file by name (519d0 11-21 M6)
    "Bash(git commit -m *)",
    "Bash(git commit -q -m *)",
    "Bash(ls)",
    "Bash(pwd)",
    "Bash(node --test)",
    "Bash(node --test *)",
    // G4a (DECISION-council-cutover-519d0-1121 §2, DESIGN-g4-7b81e-1121): reading git and
    // checking files, any arguments. Free arguments are safe here because the seat's commands
    // run in the sandbox: no read outside its folder, writes only inside it, git with no
    // transport and hooks at aibd's empty folder (`--no-index` / `--output=` reach nothing new).
    "Bash(git log *)", // G4a reads
    "Bash(git show *)",
    "Bash(git diff *)",
    "Bash(git merge-base *)",
    "Bash(git merge-tree *)",
    "Bash(git rev-parse *)",
    "Bash(git cat-file *)",
    "Bash(rustfmt --check *)",
    "Bash(node --check *)",
    "Bash(node apps/web/test/*)", // G4a page tests
    // G4b (5d33a PREREAD-g4 2): writes inside the seat's own copy only (hooks at aibd's empty
    // folder, no transport); one copy holds several branches, so no `git worktree`
    "Bash(git switch *)", // G4b writes
    "Bash(git cherry-pick *)",
    "Bash(git branch *)",
    "Bash(git stash *)",
];

/// The Bash rules of [`WORK_ALLOWED`] that take free arguments; every other Bash rule is a
/// whole fixed command (5d33a M2).
/// `git add *` (519d0 11-21, Andy's seat had `git add README.md` refused, 0eed7 VERIFY-pv8 r2
/// M6) takes paths and flags; what it could read outside the folder (`--pathspec-from-file`)
/// the sandbox's read rules refuse, and it writes only the folder's own index.
pub const WORK_FREE_ARGS: &[&str] = &[
    "Bash(git add *)",
    "Bash(git commit -m *)",
    "Bash(git commit -q -m *)",
    "Bash(node --test *)",
    "Bash(git log *)",
    "Bash(git show *)",
    "Bash(git diff *)",
    "Bash(git merge-base *)",
    "Bash(git merge-tree *)",
    "Bash(git rev-parse *)",
    "Bash(git cat-file *)",
    "Bash(rustfmt --check *)",
    "Bash(node --check *)",
    "Bash(node apps/web/test/*)",
    "Bash(git switch *)",
    "Bash(git cherry-pick *)",
    "Bash(git branch *)",
    "Bash(git stash *)",
];

/// A14 (DESIGN-a14-modeline-08de5-1123 r0; f163c REVIEW-a14 r0 L1): whether a seat of `mode`
/// can reach the network today, as aibd opens it, in one place: `(code, words)`. The page
/// (`GET /api/v1/version` `capabilities.providers[].net`) and the line a seat is told at open
/// ([`mode_note`]) both read this, so the two never say different things; when a mode's network
/// changes (sandboxnet), only this changes.
/// - safe: no built-in tools at all (`--tools ""`; codex: read-only, no web search).
/// - work: whether its network is blocked is aibd's to say (`work_blocked`, f163c REVIEW-a14code
///   L2: the line follows what this build really does, never a word fixed here). Today claude's
///   sandbox keeps commands off the network and codex's profile has `network.enabled=false`.
/// - dgrs: nothing is taken away.
pub fn net_now(mode: &str, work_blocked: bool) -> (&'static str, &'static str) {
    match mode {
        "safe" => ("none", "不能上網(沒有任何工具)"),
        "host" => ("host", "只能經 aibd 連指派給你的測試容器"),
        "work" | "site" if work_blocked => ("blocked", "不能上網(沙盒擋住)"),
        "work" | "site" => ("open", "可以上網"),
        "dgrs" => ("open", "可以上網"),
        _ => ("unknown", "這一版還沒有說明"),
    }
}

/// A14: the first line a seat is told at open and at restart: its mode, what it may do and
/// [`net_now`]'s words. Fixed words, no word from a page or a person.
///
/// Telling, not a fence (f163c REVIEW-a14 r0 L2): a seat reading 「只能…」 is not what stops it;
/// the sandbox and the tool list do. Never take a tool away thinking this line already says so.
pub fn mode_note(mode: &str, work_blocked: bool) -> String {
    let (_, net) = net_now(mode, work_blocked);
    match mode {
        "safe" => format!("你這一席是【安全】模式:只能聊天,不能改檔、不能跑指令;{net}。"),
        "host" => format!(
            "你這一席是【管理主機】模式:這台電腦上沒有任何工具,不能改檔、不能跑指令;只能用 host_list / host_exec 對指派給你的測試容器下指令;{net}。"
        ),
        "work" => format!(
            "你這一席是【工作】模式:只能在自己的資料夾改檔、只能跑下面列的指令;{net}。"
        ),
        "site" => format!(
            "你這一席是【管理網站】模式:只能在自己的資料夾讀寫檔案，不能跑指令;對網站只能用 site_* 工具(推程式要主人開推送窗);{net}。"
        ),
        "dgrs" => format!(
            "你這一席是【完全權限】模式:能改這台電腦上你這個帳號能改的檔、能跑任何指令;{net};完全權限模式由主人在這台打開。"
        ),
        other => format!("你這一席的模式:{other};{net}。"),
    }
}

/// The words at the top of a claude work seat's system prompt (519d0 11-21 M6: a seat that
/// does not know what it may run stops at the first refusal): its commands, read off
/// [`WORK_ALLOWED`], and that a refusal is final (nobody is asked).
pub fn work_note() -> String {
    let cmds: Vec<String> = WORK_ALLOWED
        .iter()
        .filter_map(|r| r.strip_prefix("Bash(")?.strip_suffix(')'))
        .map(|c| format!("- `{}`", c.replace(" *", " …")))
        .collect();
    format!(
        "這一席是做事席:檔案工具(讀、找、改、寫)只在這個資料夾裡用;終端機指令只准下面這些         (… 是你自己填的檔名或說明,`git commit` 可以接好幾個 -m),其他指令會直接被拒、         沒有人會來核准,不要等也不要重試:\n{}\n\n         一次只下一個指令:不要用 &&、;、| 串接(整串會被拒);要寫檔用寫檔工具,不要用 printf / echo / cat 寫。\n\n推上 GitHub、開 PR、送回倉都不是你做的:提交好就停,在回覆裡說做了什麼,         由主人在頁面上按。",
        cmds.join("\n")
    )
}

/// The longest persona word taken, in characters.
pub const PERSONA_MAX_CHARS: usize = 64;

/// A persona card as the caller's card list gives it (2.0: `GET /personas`, today
/// cards.json): its 6-character uid and its display name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Persona {
    pub uid: String,
    pub name: String,
}

/// Which card the third word names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PersonaMatch {
    Found(Persona),
    /// No card has that uid or name.
    Missing,
    /// Several cards share that name (and none has it as its uid): the cards, by uid.
    Ambiguous(Vec<Persona>),
}

/// The card the third word names: the card whose uid it is, else the one card with that
/// name, exactly (no case folding, no trimming: the word is shape-checked first). Two
/// cards with the same name are [`PersonaMatch::Ambiguous`], never chosen between
/// quietly; the uid then picks one. The ` · <seat>` suffix a screen adds to tell two
/// seats of one card apart is not part of the name.
pub fn find_persona(word: &str, cards: &[Persona]) -> PersonaMatch {
    if let Some(c) = cards.iter().find(|c| c.uid == word) {
        return PersonaMatch::Found(c.clone());
    }
    let mut same: Vec<Persona> = cards.iter().filter(|c| c.name == word).cloned().collect();
    // one card listed twice is one card: count the cards, not the rows
    same.sort_by(|a, b| a.uid.cmp(&b.uid));
    same.dedup_by(|a, b| a.uid == b.uid);
    match same.len() {
        0 => PersonaMatch::Missing,
        1 => PersonaMatch::Found(same.remove(0)),
        _ => PersonaMatch::Ambiguous(same),
    }
}

/// The primary cabin's name (1.x `AIB_CABIN_PRIMARY`).
pub const PRIMARY_CABIN: &str = "main";

/// Exit codes of the seat-open path (1.x `die`), so callers do not each write their own.
pub mod rc {
    /// Every refusal of [`super::parse_open`]; also the cabin lookup's refusals.
    pub const USAGE: i32 = 2;
    /// The kill switch is on (`aib.err.killswitch`).
    pub const KILLSWITCH: i32 = 3;
    /// The AI's program is not installed (`aib.err.cli_missing`).
    pub const CLI_MISSING: i32 = 6;
    /// tmux is missing for a new cabin (`aib.err.tmux_missing`), 1.x only.
    pub const TMUX_MISSING: i32 = 127;
    /// A new cabin could not be reserved or given its token.
    pub const RESERVE_FAILED: i32 = 1;
}

/// What the words ask for.
// One per command, returned and matched at once: boxing the spec buys nothing here.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// `-h` / `--help`: print the usage, exit 0.
    Help,
    /// `-V` / `--version`: print the version, exit 0.
    Version,
    /// Open a seat (or a batch of seats).
    Open(OpenSpec),
}

/// Which cabin the seat goes into, before any lookup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cabin {
    /// `new`, `--new`, `--instance new`, or a batch with `new`: a cabin of its own.
    New,
    /// A cabin named in the words (fourth word or `--instance`); a short code is still
    /// a name here. `main_explicit`: the name is the primary cabin, written by hand.
    Named { name: String, main_explicit: bool },
    /// Three words and nothing else: the cabin of the pane it is typed in, or a new one.
    Default,
    /// Three words with `--again` or `EZ2_AIB_INSTANCE` set: the caller's cabin.
    /// `instance` is `EZ2_AIB_INSTANCE` as it was (`Some("")` when set but empty), or
    /// as [`Context::resolve_cabin`] gave it back.
    FromEnvironment { instance: Option<String> },
}

/// The cabin lookup 1.x makes (short code → full name, the socket check; :1270–1288).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CabinQuery<'a> {
    /// The cabin the words name, unless it is the primary written by hand.
    pub named: Option<&'a str>,
    /// `EZ2_AIB_INSTANCE` when it names a cabin to look up (set, not empty, not `new`,
    /// not the primary) and the words name none and do not ask for a new one.
    pub from_env: Option<&'a str>,
    pub new: bool,
    /// A dry run only warns about a cabin that is not found.
    pub dry_run: bool,
    /// The cabin the words, else the environment, name, unfiltered: the primary and
    /// `new` included, empty `EZ2_AIB_INSTANCE` = none (1.x
    /// `${INSTANCE:-${EZ2_AIB_INSTANCE-}}`). Unless `new`, a socket pointing at another
    /// cabin than this one (after the lookup) is a conflict (aib:692–704, rc 2).
    pub explicit: Option<&'a str>,
}

/// What only the caller can look up, asked at the point 1.x asks it, so the first
/// refusal is the one 1.x gives (Codex 11-13 #1).
pub trait Context {
    /// Look up the cabin, then apply the socket (1.x `aib_apply_socket_instance`, :1286).
    /// `Ok(Some(full))` replaces the name looked up (`named`, else `from_env`); when
    /// neither was asked, it is the cabin the socket points at, and it is taken as the
    /// cabin unless the words ask for a new one or the environment names one. `Ok(None)`
    /// keeps what there is; `Err` refuses (use [`OpenError::Cabin`], rc 2) — a socket
    /// that points at another cabin than `explicit`, unless `new`, is refused here and
    /// never chosen between quietly (043dd r3 M1). Called once,
    /// after the fourth word and before the word count is checked; `named` and
    /// `from_env` have passed the cabin-name check (1.x `aib_cabin_check_name`) already.
    fn resolve_cabin(&self, q: &CabinQuery<'_>) -> Result<Option<String>, OpenError>;
    /// The kill switch: `Some(what the switch file says)` refuses with rc 3. Asked after
    /// the word count and the flag clashes, before the AI's name is checked.
    fn killswitch(&self) -> Option<String>;
    /// The edition and bot checks of one AI (1.x :1317–1395: typesafe_cli.py present,
    /// the bot's thread or agent free). `Err` refuses (use [`OpenError::Preflight`],
    /// rc 2). Asked after the AI's name is checked, before the mode. Words only: none.
    fn provider_preflight(&self, _provider: &str) -> Result<(), OpenError> {
        Ok(())
    }
    /// Which card the third word names (usually [`find_persona`] over the caller's
    /// cards). Asked after the mode and the persona word's shape, before `--reports-to`.
    fn persona(&self, word: &str) -> PersonaMatch;
}

/// The words and a card list: no cabin lookup, no kill switch.
#[derive(Debug, Clone, Copy)]
pub struct WordsOnly<'a>(pub &'a [Persona]);

impl Context for WordsOnly<'_> {
    fn resolve_cabin(&self, _: &CabinQuery<'_>) -> Result<Option<String>, OpenError> {
        Ok(None)
    }
    fn killswitch(&self) -> Option<String> {
        None
    }
    fn persona(&self, word: &str) -> PersonaMatch {
        find_persona(word, self.0)
    }
}

/// The review panel (1.x `OPEN_DM`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dm {
    /// Neither `dm` nor `--dm` / `--no-dm`: as remembered.
    Auto,
    On,
    Off,
}

/// A seat-open request, checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenSpec {
    pub provider: String,
    pub mode: String,
    /// The card the seat is opened bound to.
    pub persona: Persona,
    pub cabin: Cabin,
    /// `--again`: one more seat in the same hub.
    pub again: bool,
    pub dm: Dm,
    pub reports_to: Option<String>,
    /// `--model`, shape-checked; `None` = the caller picks the default.
    pub model: Option<String>,
    /// `--thread <uuid>`.
    pub thread: Option<String>,
    pub dry_run: bool,
    pub probe_live: bool,
    /// The trailing word `gameworld`.
    pub gameworld: bool,
    /// `<N>sits`: open N seats.
    pub batch: Option<u32>,
}

/// The first refusal, as 1.x gives it for the same words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenError {
    /// `aib.err.usage`: a bad or empty flag value, an unknown flag, or flags that
    /// contradict each other.
    Usage,
    /// `aib.err.usage` after printing the usage: not exactly three words.
    Arity,
    /// `aib.err.unknown_cmd`: the first word is not a command or an AI.
    UnknownCmd(String),
    /// `aib.err.provider`
    Provider(String),
    /// `aib.err.mode`
    Mode(String),
    /// The persona word is empty, too long, holds a control character, or starts or ends
    /// with white space (2.0, plain text until the 2.0 dictionary has keys).
    PersonaShape(String),
    /// No card has that uid or name (2.0, plain text).
    PersonaMissing(String),
    /// Several cards share that name: the word and the cards, by uid (2.0, plain text).
    PersonaAmbiguous(String, Vec<Persona>),
    /// `aib.err.reports_to`
    ReportsTo(String),
    /// `aib.err.instance`
    Instance(String),
    /// `--thread` is not a UUID (1.x plain text).
    Thread(String),
    /// `dm` / `gameworld` left over in the cabin place (1.x plain text).
    ReservedCabin(String),
    /// The cabin name is empty (1.x `aib_cabin_check_name`, plain text).
    CabinEmpty,
    /// The cabin name holds a character other than `a-z 0-9 -` (plain text).
    CabinChars(String),
    /// The `--model` value has the wrong shape (plain text).
    Model,
    /// The cabin lookup refused ([`Context::resolve_cabin`]); the caller's own words.
    Cabin(String),
    /// An edition or bot check refused ([`Context::provider_preflight`]); the caller's
    /// own words.
    Preflight(String),
    /// `aib.err.killswitch` (rc 3) with what the switch file says (`value`); the
    /// renderer adds `path`.
    Killswitch(String),
}

impl OpenError {
    /// The exit code 1.x gives: [`rc::KILLSWITCH`] for the kill switch, else [`rc::USAGE`].
    pub fn rc(&self) -> i32 {
        match self {
            OpenError::Killswitch(_) => rc::KILLSWITCH,
            _ => rc::USAGE,
        }
    }

    /// The 1.x i18n key, and its parameter, for the keyed refusals; `None` for the ones
    /// 1.x prints as plain text (see [`fmt::Display`]). The renderer adds what 1.x adds
    /// beside the words: `path` for `aib.err.killswitch`.
    pub fn key(&self) -> Option<(&'static str, Option<(&'static str, &str)>)> {
        Some(match self {
            OpenError::Usage | OpenError::Arity => ("aib.err.usage", None),
            OpenError::UnknownCmd(v) => ("aib.err.unknown_cmd", Some(("cmd", v))),
            OpenError::Provider(v) => ("aib.err.provider", Some(("provider", v))),
            OpenError::Mode(v) => ("aib.err.mode", Some(("mode", v))),
            OpenError::ReportsTo(v) => ("aib.err.reports_to", Some(("seat", v))),
            OpenError::Instance(v) => ("aib.err.instance", Some(("instance", v))),
            OpenError::Killswitch(v) => ("aib.err.killswitch", Some(("value", v))),
            OpenError::Thread(_)
            | OpenError::ReservedCabin(_)
            | OpenError::CabinEmpty
            | OpenError::CabinChars(_)
            | OpenError::Model
            | OpenError::Cabin(_)
            | OpenError::Preflight(_)
            | OpenError::PersonaShape(_)
            | OpenError::PersonaMissing(_)
            | OpenError::PersonaAmbiguous(..) => return None,
        })
    }

    /// 1.x prints the usage before this refusal.
    pub fn shows_usage(&self) -> bool {
        matches!(self, OpenError::Arity)
    }
}

impl fmt::Display for OpenError {
    /// The plain-text refusals word for word as 1.x prints them; a keyed one as
    /// `key` or `key name=value` (the caller renders it in the person's language).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OpenError::Thread(v) => write!(f, "aib: --thread 要 UUID(查法:aib bot list),不是:{v}"),
            OpenError::ReservedCabin(v) => write!(
                f,
                "aib: 「{v}」是開席尾端的保留字,不能當艙名(每個保留字最多寫一次)"
            ),
            OpenError::CabinEmpty => write!(
                f,
                "aib: 艙解析輸入為空:instance(空字串不是「沒給」——沒給請 unset。留著空字串會安靜地退回主艙)"
            ),
            OpenError::CabinChars(v) => write!(
                f,
                "aib: 艙解析輸入含非法字元:instance={v}(只准小寫 a-z、數字 0-9 與 -)"
            ),
            OpenError::Model => write!(f, "aib: requested model is missing or invalid"),
            OpenError::Cabin(m) | OpenError::Preflight(m) => write!(f, "{m}"),
            OpenError::PersonaShape(v) => write!(
                f,
                "aib: 第三個字要寫人格名稱或 6 碼 uid(不能空白、不能有控制字元或前後空白，最多 {PERSONA_MAX_CHARS} 字):「{v}」"
            ),
            OpenError::PersonaMissing(v) => write!(
                f,
                "aib: 找不到人格「{v}」(第三個字寫人格名稱或 6 碼 uid)"
            ),
            OpenError::PersonaAmbiguous(v, cards) => {
                let uids: Vec<&str> = cards.iter().map(|c| c.uid.as_str()).collect();
                write!(
                    f,
                    "aib: 有 {} 張人格卡都叫「{v}」,請改寫 uid:{}",
                    cards.len(),
                    uids.join(" ")
                )
            }
            _ => match self.key() {
                Some((k, Some((n, v)))) => write!(f, "{k} {n}={v}"),
                Some((k, None)) => write!(f, "{k}"),
                None => Ok(()),
            },
        }
    }
}

impl std::error::Error for OpenError {}

fn lower_word(s: &str) -> bool {
    s.bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// A persona word: not empty, at most [`PERSONA_MAX_CHARS`] characters, no control
/// character, no white space at either end.
fn persona_shape(s: &str) -> bool {
    !s.is_empty()
        && s.chars().count() <= PERSONA_MAX_CHARS
        && !s.chars().any(char::is_control)
        && s.trim() == s
}

/// 1.x `INSTANCE_RE` `^[a-z0-9][a-z0-9-]*$`.
fn instance_shape(s: &str) -> bool {
    s.bytes().next().is_some_and(|b| b != b'-') && lower_word(s)
}

/// 1.x `REPORTS_TO_RE` `^[0-9a-z]{4,8}$`.
fn reports_to_shape(s: &str) -> bool {
    (4..=8).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

/// 1.x model shape `^[~]?[0-9A-Za-z][0-9A-Za-z._:/-]*$` (:1473); aibd checks
/// `POST /seats/open` with it too.
pub fn model_shape(s: &str) -> bool {
    let s = s.strip_prefix('~').unwrap_or(s);
    let mut b = s.bytes();
    b.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && b.all(|c| c.is_ascii_alphanumeric() || b"._:/-".contains(&c))
}

/// 8-4-4-4-12 hex digits.
pub fn uuid_shape(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    parts.len() == 5
        && parts
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(p, n)| p.len() == n && p.bytes().all(|c| c.is_ascii_hexdigit()))
}

/// `<N>sits` with N = `[1-9][0-9]*`: `Some(Some(n))`, `Some(None)` when N does not fit,
/// or `None` when the word is not a batch count.
fn sits(s: &str) -> Option<Option<u32>> {
    let n = s.strip_suffix("sits")?;
    let ok = n.bytes().next().is_some_and(|b| (b'1'..=b'9').contains(&b))
        && n.bytes().all(|b| b.is_ascii_digit());
    ok.then(|| n.parse::<u32>().ok())
}

/// 1.x `aib_cabin_check_name` (cabin_resolve.sh:55): not empty, only `a-z 0-9 -`.
fn check_cabin_name(v: &str) -> Result<(), OpenError> {
    if v.is_empty() {
        return Err(OpenError::CabinEmpty);
    }
    if !lower_word(v) {
        return Err(OpenError::CabinChars(v.to_string()));
    }
    Ok(())
}

/// A flag's value: the next word, which must not be empty.
fn value<'a>(it: &mut impl Iterator<Item = &'a String>) -> Result<&'a str, OpenError> {
    match it.next() {
        Some(v) if !v.is_empty() => Ok(v),
        _ => Err(OpenError::Usage),
    }
}

/// [`parse_open_in`] with the words and `cards` only ([`WordsOnly`]): no cabin lookup, no
/// kill switch.
pub fn parse_open(
    args: &[String],
    env: impl Fn(&str) -> Option<String>,
    cards: &[Persona],
) -> Result<Outcome, OpenError> {
    parse_open_in(args, env, &WordsOnly(cards))
}

/// The words after `aib` (or after `aib seat open`): what they ask for, or the first
/// refusal 1.x gives for them, asking `ctx` what only the caller can look up at the
/// point 1.x looks it up.
pub fn parse_open_in(
    args: &[String],
    env: impl Fn(&str) -> Option<String>,
    ctx: &impl Context,
) -> Result<Outcome, OpenError> {
    let mut dry_run = env("AIB_DRY_RUN").as_deref() == Some("1");
    // 1.x passes --probe-live on when AIB_PROBE_LIVE is set and not empty (:2120)
    let mut probe_live = env("AIB_PROBE_LIVE").is_some_and(|v| !v.is_empty());
    let (mut new, mut again) = (false, false);
    let mut dm = Dm::Auto;
    let mut reports_to: Option<String> = None;
    let mut model: Option<String> = None;
    let mut thread: Option<String> = None;
    let mut instance: Option<String> = None;
    let mut main_explicit = false;
    let mut pos: Vec<&str> = Vec::new();

    // 1.x aib_take_instance_flag
    let mut take_instance =
        |v: &str, new: &mut bool, instance: &mut Option<String>| -> Result<(), OpenError> {
            if v.is_empty() {
                return Err(OpenError::Usage);
            }
            if v == "new" {
                *new = true;
                *instance = None;
            } else {
                *instance = Some(v.to_string());
                main_explicit |= v == PRIMARY_CABIN;
            }
            Ok(())
        };

    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-h" | "--help" => return Ok(Outcome::Help),
            "-V" | "--version" => return Ok(Outcome::Version),
            "--dry-run" => dry_run = true,
            "--new" => new = true,
            "--again" => again = true,
            "--dm" => dm = Dm::On,
            "--no-dm" => dm = Dm::Off,
            "--probe-live" => probe_live = true,
            "--reports-to" => reports_to = Some(value(&mut it)?.to_string()),
            "--model" => model = Some(value(&mut it)?.to_string()),
            "--thread" => {
                let v = value(&mut it)?;
                if !uuid_shape(v) {
                    return Err(OpenError::Thread(v.to_string()));
                }
                thread = Some(v.to_string());
            }
            "--instance" => take_instance(value(&mut it)?, &mut new, &mut instance)?,
            s => {
                if let Some(v) = s.strip_prefix("--reports-to=") {
                    if v.is_empty() {
                        return Err(OpenError::Usage);
                    }
                    reports_to = Some(v.to_string());
                } else if let Some(v) = s.strip_prefix("--model=") {
                    if v.is_empty() {
                        return Err(OpenError::Usage);
                    }
                    model = Some(v.to_string());
                } else if let Some(v) = s.strip_prefix("--thread=") {
                    // 1.x: an empty `--thread=` is a thread refusal, not a usage one
                    if !uuid_shape(v) {
                        return Err(OpenError::Thread(v.to_string()));
                    }
                    thread = Some(v.to_string());
                } else if let Some(v) = s.strip_prefix("--instance=") {
                    take_instance(v, &mut new, &mut instance)?;
                } else if s.starts_with('-') {
                    return Err(OpenError::Usage);
                } else {
                    pos.push(s);
                }
            }
        }
    }

    // trailing `dm` / `gameworld`, each at most once, only after an AI's name
    let mut gameworld = false;
    if pos.first().is_some_and(|p| PROVIDERS.contains(p)) {
        let mut seen_dm = false;
        while pos.len() >= 4 {
            match pos[pos.len() - 1] {
                "dm" if !seen_dm => {
                    seen_dm = true;
                    dm = Dm::On;
                }
                "gameworld" if !gameworld => gameworld = true,
                _ => break,
            }
            pos.pop();
        }
    }

    // `<N>sits [new]`; a count too large is refused last (043dd L1: the kill switch first)
    let mut batch = None;
    let mut too_many = false;
    if pos.len() == 5 && pos[4] == "new" {
        if let Some(n) = sits(pos[3]) {
            (batch, too_many) = (n, n.is_none());
            new = true;
            pos.truncate(3);
        }
    } else if pos.len() == 4 {
        if let Some(n) = sits(pos[3]) {
            (batch, too_many) = (n, n.is_none());
            pos.truncate(3);
        }
    }

    // the fourth word: `new` or a cabin
    if pos.len() == 4 {
        let w = pos[3];
        if w == "new" {
            new = true;
        } else {
            if instance.is_some() {
                return Err(OpenError::Usage);
            }
            if w == "dm" || w == "gameworld" {
                return Err(OpenError::ReservedCabin(w.to_string()));
            }
            check_cabin_name(w)?;
            main_explicit |= w == PRIMARY_CABIN;
            instance = Some(w.to_string());
        }
        pos.truncate(3);
    }

    // the cabin lookup: a named cabin (unless the primary by hand), else one the
    // environment names; each name checked first (1.x aib_cabin_pick_named, 043dd M2)
    let mut env_instance = env("EZ2_AIB_INSTANCE");
    let (full, asked_named, asked_env) = {
        let q = CabinQuery {
            named: instance.as_deref().filter(|_| !main_explicit),
            from_env: env_instance.as_deref().filter(|v| {
                instance.is_none() && !new && !v.is_empty() && *v != "new" && *v != PRIMARY_CABIN
            }),
            new,
            dry_run,
            explicit: instance
                .as_deref()
                .or(env_instance.as_deref().filter(|v| !v.is_empty())),
        };
        if let Some(v) = q.named.or(q.from_env) {
            check_cabin_name(v)?;
        }
        (
            ctx.resolve_cabin(&q)?,
            q.named.is_some(),
            q.from_env.is_some(),
        )
    };
    if let Some(full) = full {
        // nothing named, no new cabin asked: the cabin the socket points at (043dd M4)
        let socket = !new && instance.is_none() && env_instance.as_deref().unwrap_or("").is_empty();
        if asked_env {
            env_instance = Some(full);
        } else if asked_named || socket {
            instance = Some(full);
        }
    }
    let env_cabin = env_instance.as_deref().is_some_and(|v| !v.is_empty());
    let default_cabin = pos.len() == 3 && !new && !again && instance.is_none() && !env_cabin;

    if !pos.is_empty() && pos.len() != 3 && !PROVIDERS.contains(&pos[0]) {
        return Err(OpenError::UnknownCmd(pos[0].to_string()));
    }
    if pos.len() != 3 {
        return Err(OpenError::Arity);
    }
    if new && (instance.is_some() || again) {
        return Err(OpenError::Usage);
    }
    if let Some(v) = ctx.killswitch() {
        return Err(OpenError::Killswitch(v));
    }
    let (provider, mode, word) = (pos[0], pos[1], pos[2]);
    if !PROVIDERS.contains(&provider) {
        return Err(OpenError::Provider(provider.to_string()));
    }
    ctx.provider_preflight(provider)?;
    if !MODES.contains(&mode) {
        return Err(OpenError::Mode(mode.to_string()));
    }
    if !persona_shape(word) {
        return Err(OpenError::PersonaShape(word.to_string()));
    }
    let persona = match ctx.persona(word) {
        PersonaMatch::Found(p) => p,
        PersonaMatch::Missing => return Err(OpenError::PersonaMissing(word.to_string())),
        PersonaMatch::Ambiguous(c) => return Err(OpenError::PersonaAmbiguous(word.to_string(), c)),
    };
    if let Some(r) = &reports_to {
        if !reports_to_shape(r) {
            return Err(OpenError::ReportsTo(r.clone()));
        }
    }
    if let Some(i) = &instance {
        if !instance_shape(i) {
            return Err(OpenError::Instance(i.clone()));
        }
    }
    if model.as_deref().is_some_and(|m| !model_shape(m)) {
        return Err(OpenError::Model);
    }
    if too_many {
        return Err(OpenError::Usage);
    }

    let cabin = if new {
        Cabin::New
    } else if let Some(name) = instance {
        Cabin::Named {
            name,
            main_explicit,
        }
    } else if default_cabin {
        Cabin::Default
    } else {
        Cabin::FromEnvironment {
            instance: env_instance,
        }
    };
    Ok(Outcome::Open(OpenSpec {
        provider: provider.to_string(),
        mode: mode.to_string(),
        persona,
        cabin,
        again,
        dm,
        reports_to,
        model,
        thread,
        dry_run,
        probe_live,
        gameworld,
        batch,
    }))
}

#[cfg(test)]
mod tests;
