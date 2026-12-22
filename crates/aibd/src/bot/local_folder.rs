//! 「本機資料夾」 (batch 9; Andy 12-20: 「Muse 能直接讀取桌面 aib 為什麼還需要郵件？為什麼不預設先從
//! 桌面電腦指定資料夾的讀寫授權開始？」「預設讀取第二大腦外掛指定的資料夾」): the default way a bot
//! seat's letters travel. aibd and the bot share a folder on this computer; nothing leaves it,
//! and there is no URL, model or key. The GitHub mailbox and Email stay as 「備用」 for bots in
//! the cloud that cannot reach this computer ([`FALLBACKS`]).
//!
//! - **Where:** by default the second-brain library the 「第二大腦」 plugin set
//!   ([`crate::brain_lib`], [`crate::registry::brain_root`]); the plugin page can name another
//!   folder ([`PATH_FIELD`]), held to the same places a library may be
//!   ([`crate::brain_lib::in_range`], no link on the way). With no second-brain folder set, the
//!   option is greyed and says to set the second brain up first ([`root_from`]).
//! - **What aibd touches:** only `<folder>/`[`BOTS_DIR`]`/<seat id>/`[`INBOX`] (letters to the
//!   bot) and [`OUTBOX`] (the bot's replies), which it makes owner-only (0700 on macOS and Linux,
//!   one entry for this user on Windows). Every other second-brain file is never read, listed
//!   or written. No piece of the way may be a link.
//! - **Letters in** ([`deliver`]): written whole into a private temporary file beside the name,
//!   flushed, then linked to the name, never over a letter already there.
//! - **Replies out** ([`take_replies`]): each reply file is claimed by moving it into the
//!   outbox's private [`READ_DIR`] before it is read, and its name kept in the [`Ledger`], so the
//!   same reply is never handled twice, even after a restart.
//! - **Muse** is the first bot on it (replacing the separate bridge-inbox idea): the seat code
//!   field ([`SEAT_FIELD`]), the per-hour cap ([`PER_HOUR_FIELD`], default
//!   [`PER_HOUR_DEFAULT`]). What Muse's spec `MUSEBOT-duet-聯通規格-1220.md` settles is not
//!   guessed ([`PENDING_SPEC`]): [`letter_body`] refuses with [`InboxError::SpecPending`] and
//!   replies are handed on as bytes only, so no letter of an invented shape reaches Muse.
//!
//! What a bot writes back is data, like every bot's reply (plan §2): it becomes a line in the
//! seat's conversation and nothing more.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// The word the capability table and the page use for this way of sending.
pub const VIA_WORD: &str = "local_folder";
/// What the page calls it.
pub const VIA_TITLE: &str = "本機資料夾";
/// The fallbacks, in the page's order, for bots that cannot reach this computer.
pub const FALLBACKS: &[(&str, &str)] = &[("github_mailbox", "GitHub 信箱"), ("email", "Email")];

/// The shared setting naming another folder than the second brain's (empty: the second brain's).
pub const PATH_FIELD: &str = "local_folder";
/// The folder aibd makes in the shared folder, one subfolder per bot seat under it.
pub const BOTS_DIR: &str = "aib-bots";
/// A seat folder's letters to the bot.
pub const INBOX: &str = "inbox";
/// A seat folder's replies from the bot.
pub const OUTBOX: &str = "outbox";
/// Where aibd moves a reply it has taken (inside the outbox, private).
pub const READ_DIR: &str = ".aib-read";

/// The Muse row's bot word (a placeholder until the capability table, batch 6, and the Muse
/// spec name it).
pub const MUSE_BOT: &str = "musebot";
/// The capability table's ceiling for Muse's letters an hour (placeholder until the table has a
/// per-hour column): the page's setting can lower it, never raise it ([`super::long_run`]).
pub const TABLE_PER_HOUR: i64 = 60;

/// The shared setting that holds the Muse seat's code.
pub const SEAT_FIELD: &str = "muse_seat";
/// The shared setting that holds how many letters may go to Muse in an hour.
pub const PER_HOUR_FIELD: &str = "muse_per_hour";
/// Andy 12-20: 30 an hour.
pub const PER_HOUR_DEFAULT: i64 = 30;
/// The field's highest value (two a minute on average; the shared per-minute cap still holds).
pub const PER_HOUR_MAX: i64 = 120;
/// A seat code's longest length, in bytes.
pub const SEAT_MAX: usize = 64;
/// One letter file at most, in bytes (a letter is at most 8000 characters; room for the rest).
pub const LETTER_MAX: usize = 64 * 1024;
/// How many delivered keys the ledger remembers.
pub const KEYS_KEPT: usize = 500;
/// The ledger's file in aibd's data folder.
pub const LEDGER_FILE: &str = "bot-file-mailbox.json";

/// What the Muse spec will settle, in the page's words; shown in the Muse tab and listed in
/// the report so nobody fills them in by guessing.
pub const PENDING_SPEC: &[&str] = &[
    "收件、寄件資料夾裡的分區",
    "信件檔名與欄位",
    "核准配對",
    "防重複（冪等）鍵",
    "認領與回覆的方式",
];

/// Whether `s` reads as an aib seat id (`seat_` and letters, digits, `-` or `_`): the seat
/// folder's name, so nothing else may be one.
pub fn seat_id_ok(s: &str) -> bool {
    s.strip_prefix("seat_").is_some_and(|r| {
        !r.is_empty()
            && r.len() <= 64
            && r.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    })
}

/// The page's folder from the shared settings' values, trimmed (empty: the second brain's).
pub fn path_of(values: &Value) -> String {
    values[PATH_FIELD].as_str().unwrap_or("").trim().to_owned()
}

/// The shared folder: the second brain's library, or the page's folder when one is named.
/// `Err` says why it cannot be used: `no_brain` (the second brain has no folder: the option is
/// greyed) or a place word from [`crate::brain_lib::in_range`] / [`crate::brain_lib::walked`].
/// `home` is resolved once by the caller.
pub fn root_from(
    brain: &crate::registry::BrainRoot,
    custom: &str,
    home: Option<&Path>,
    data: &Path,
) -> Result<(PathBuf, &'static str), &'static str> {
    let crate::registry::BrainRoot::At(_, lib) = brain else {
        return Err("no_brain");
    };
    let custom = custom.trim();
    if custom.is_empty() {
        return Ok((lib.clone(), "brain"));
    }
    let home = home.ok_or("no_home")?;
    let p = PathBuf::from(custom);
    crate::brain_lib::in_range(home, data, &p, &[])?;
    crate::brain_lib::walked(home, &p, crate::brain_lib::Last::Folder)?;
    Ok((p, "custom"))
}

/// A folder of aibd's in the shared folder: made private if missing; if there, a real folder
/// (not a link) only this user can open, else refused.
fn own_dir(p: &Path) -> Result<(), InboxError> {
    match std::fs::symlink_metadata(p) {
        Ok(_) if inbox_private(p) => Ok(()),
        Ok(_) => Err(InboxError::NotPrivate),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            std::fs::create_dir(p).map_err(|e| InboxError::Io(e.kind().to_string()))?;
            restrict(p)
        }
        Err(e) => Err(InboxError::Io(e.kind().to_string())),
    }
}

fn restrict(p: &Path) -> Result<(), InboxError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o700))
            .map_err(|e| InboxError::Io(e.kind().to_string()))?;
    }
    #[cfg(windows)]
    crate::platform::windows::restrict_dir(p).map_err(|e| InboxError::Io(e.kind().to_string()))?;
    if inbox_private(p) {
        Ok(())
    } else {
        Err(InboxError::NotPrivate)
    }
}

/// A seat's folder in the shared folder `root`, with its inbox and outbox: each made (private)
/// when missing, each checked when there. Only these folders are ever made; `root` itself must
/// already be a real folder.
pub fn seat_dir(root: &Path, seat: &str) -> Result<PathBuf, InboxError> {
    if !seat_id_ok(seat) {
        return Err(InboxError::BadName);
    }
    match std::fs::symlink_metadata(root) {
        Ok(m) if m.is_dir() => {}
        Ok(_) => return Err(InboxError::NotPrivate),
        Err(_) => return Err(InboxError::NoInbox),
    }
    let bots = root.join(BOTS_DIR);
    own_dir(&bots)?;
    let dir = bots.join(seat);
    own_dir(&dir)?;
    own_dir(&dir.join(INBOX))?;
    own_dir(&dir.join(OUTBOX))?;
    Ok(dir)
}

/// Whether `s` reads as a seat code: 1 to [`SEAT_MAX`] ASCII letters, digits and `- _ . :`,
/// starting with a letter or digit. The code is only matched, never run or put in a path.
pub fn seat_code_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= SEAT_MAX
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':'))
}

/// The seat code from the shared settings' values, trimmed (empty when not set).
pub fn seat_of(values: &Value) -> String {
    values[SEAT_FIELD].as_str().unwrap_or("").trim().to_owned()
}

/// The per-hour cap from the shared settings' values (its default when not set).
pub fn per_hour_of(values: &Value) -> i64 {
    values[PER_HOUR_FIELD]
        .as_i64()
        .filter(|n| (1..=PER_HOUR_MAX).contains(n))
        .unwrap_or(PER_HOUR_DEFAULT)
}

/// How many of `sent` (unix seconds) fall in the hour up to `now`.
pub fn in_last_hour(sent: &[i64], now: i64) -> usize {
    sent.iter().filter(|&&t| t > now - 3600 && t <= now).count()
}

/// Muse's letters an hour now: the native cap ([`super::long_run::native_cap`] of
/// [`TABLE_PER_HOUR`] and the page's setting), or none while 「長時間不限制」 is on for Muse.
pub fn cap_now(values: &Value) -> Option<i64> {
    super::long_run::hourly_cap(values, MUSE_BOT, TABLE_PER_HOUR, per_hour_of(values))
}

/// Whether one more letter may go now under a cap of `per_hour`.
pub fn may_deliver(sent: &[i64], now: i64, per_hour: i64) -> bool {
    i64::try_from(in_last_hour(sent, now)).unwrap_or(i64::MAX) < per_hour
}

/// Whether `name` may be a letter's file name in the inbox: 1 to 128 ASCII letters, digits and
/// `- _ .`, not starting with a dot (aibd's own temporary files do), no path in it.
pub fn name_ok(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// Why a letter did not go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InboxError {
    /// The Muse spec has not been read yet: no letter shape exists to write.
    SpecPending,
    /// No seat code, or one that does not read.
    NoSeat,
    /// The per-hour cap is reached.
    CapReached,
    /// The loop guard paused the seat ([`super::loop_guard`]); the person resumes it.
    Paused,
    /// The name is not one [`name_ok`] takes.
    BadName,
    /// The letter is larger than [`LETTER_MAX`].
    TooBig,
    /// The shared folder or the seat's inbox is not there.
    NoInbox,
    /// A folder on the way is a link, not a folder, or others can open it.
    NotPrivate,
    /// The disk said no.
    Io(String),
}

impl InboxError {
    /// The word the queue and the page read.
    pub fn code(&self) -> &'static str {
        match self {
            InboxError::SpecPending => "muse_spec_pending",
            InboxError::NoSeat => "muse_seat_missing",
            InboxError::CapReached => "muse_per_hour_reached",
            InboxError::Paused => "bot_seat_paused",
            InboxError::BadName => "local_folder_name",
            InboxError::TooBig => "local_folder_too_big",
            InboxError::NoInbox => "local_folder_missing",
            InboxError::NotPrivate => "local_folder_not_private",
            InboxError::Io(_) => "local_folder_write",
        }
    }

    /// Whether trying again later may work (a full disk may clear; a wrong setting will not).
    pub fn retry(&self) -> bool {
        matches!(self, InboxError::Io(_) | InboxError::CapReached)
    }
}

/// A letter's bytes for a Muse seat's inbox. Its file format comes from the Muse spec
/// (`MUSEBOT-duet-聯通規格-1220.md`), which has not arrived: until it does this refuses, so the
/// delivery below never writes a letter whose fields were guessed.
pub fn letter_body(_seat: &str, _letter: &super::transport::Letter) -> Result<Vec<u8>, InboxError> {
    Err(InboxError::SpecPending)
}

/// What [`deliver`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Delivered {
    /// The letter is in the inbox now.
    New(PathBuf),
    /// A letter of that name was already there; nothing was written (the same letter sent twice
    /// stays one letter).
    AlreadyThere(PathBuf),
}

/// Whether `dir` is a real folder (not a link) that only this user can open (also used for
/// the shared folder's aibd subfolders).
pub fn inbox_private(dir: &Path) -> bool {
    let Ok(m) = std::fs::symlink_metadata(dir) else {
        return false;
    };
    if !m.is_dir() {
        return false;
    }
    folder_private(&m, dir)
}

#[cfg(unix)]
fn folder_private(m: &std::fs::Metadata, _dir: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    m.mode() & 0o077 == 0
}

#[cfg(windows)]
fn folder_private(_m: &std::fs::Metadata, dir: &Path) -> bool {
    crate::platform::windows::verify_owner_only(dir).is_ok()
}

#[cfg(not(any(unix, windows)))]
fn folder_private(_m: &std::fs::Metadata, _dir: &Path) -> bool {
    false
}

/// A new empty file only this user can read, never over one that is there (`create_new`, so a
/// link planted at that name is refused, not followed). Locked down before any byte goes in.
fn new_private(p: &Path) -> std::io::Result<std::fs::File> {
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let f = o.open(p)?;
    #[cfg(windows)]
    if let Err(e) = crate::platform::windows::restrict_file(p) {
        drop(f);
        let _ = std::fs::remove_file(p);
        return Err(e);
    }
    Ok(f)
}

fn write_new(tmp: &Path, body: &[u8]) -> std::io::Result<()> {
    let mut f = new_private(tmp)?;
    f.write_all(body)?;
    f.sync_all()
}

fn tmp_name(name: &str) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    format!(".aib-{name}.{}.{nanos}.tmp", std::process::id())
}

/// Put one letter into `inbox` as `name`: written whole into a private temporary file beside it
/// (a dot name, so a reader that skips dot files never sees half a letter), flushed, then linked
/// to its name, which fails if the name is taken, so a letter already there is never replaced
/// and a reader sees either no letter or all of it. Where the disk cannot link (some network or
/// FAT drives) it is renamed in place after checking the name is free. The temporary file is
/// removed either way.
pub fn deliver(inbox: &Path, name: &str, body: &[u8]) -> Result<Delivered, InboxError> {
    if !name_ok(name) {
        return Err(InboxError::BadName);
    }
    if body.len() > LETTER_MAX {
        return Err(InboxError::TooBig);
    }
    match std::fs::symlink_metadata(inbox) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(InboxError::NoInbox),
        Err(e) => return Err(InboxError::Io(e.kind().to_string())),
        Ok(_) if !inbox_private(inbox) => return Err(InboxError::NotPrivate),
        Ok(_) => {}
    }
    let dst = inbox.join(name);
    let tmp = inbox.join(tmp_name(name));
    let io = |e: std::io::Error| InboxError::Io(e.kind().to_string());
    if let Err(e) = write_new(&tmp, body) {
        let _ = std::fs::remove_file(&tmp);
        return Err(io(e));
    }
    let placed = match std::fs::hard_link(&tmp, &dst) {
        Ok(()) => Ok(Delivered::New(dst.clone())),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            Ok(Delivered::AlreadyThere(dst.clone()))
        }
        Err(_) if std::fs::symlink_metadata(&dst).is_ok() => {
            Ok(Delivered::AlreadyThere(dst.clone()))
        }
        Err(_) => crate::platform::rename_file(&tmp, &dst)
            .map(|()| Delivered::New(dst.clone()))
            .map_err(io),
    };
    let _ = std::fs::remove_file(&tmp);
    placed
}

/// What aibd remembers of its letters to Muse: when each of the last hour's went (the per-hour
/// cap) and the keys already delivered (a letter sent twice goes once). Private file in aibd's
/// data folder; no letter text is kept.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ledger {
    #[serde(default)]
    pub sent: Vec<i64>,
    #[serde(default)]
    pub keys: Vec<String>,
    /// Replies already taken, as `<seat>/<name>`.
    #[serde(default)]
    pub replies: Vec<String>,
}

impl Ledger {
    /// The ledger in `data`: an empty one when there is none; `Err` when it is there and does
    /// not read (R25: the cap and the once-only keys fail closed, so nothing is sent until it
    /// reads or the person removes it).
    pub fn load(data: &Path) -> Result<Self, InboxError> {
        match std::fs::read(data.join(LEDGER_FILE)) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(InboxError::Io(e.kind().to_string())),
            Ok(b) if b.len() > LETTER_MAX => Err(InboxError::Io("ledger_too_big".into())),
            Ok(b) => {
                serde_json::from_slice(&b).map_err(|_| InboxError::Io("ledger_unreadable".into()))
            }
        }
    }

    /// Keep it, private, replacing the old one whole.
    pub fn save(&self, data: &Path) -> std::io::Result<()> {
        let bytes = serde_json::to_vec(self).map_err(std::io::Error::other)?;
        crate::platform::write_private_file(&data.join(LEDGER_FILE), &bytes)
    }

    /// Whether `key` was delivered already.
    pub fn delivered(&self, key: &str) -> bool {
        self.keys.iter().any(|k| k == key)
    }

    /// Whether the reply `<seat>/<name>` was taken already.
    pub fn taken(&self, seat: &str, name: &str) -> bool {
        let k = format!("{seat}/{name}");
        self.replies.contains(&k)
    }

    /// Note a reply taken; the oldest past [`KEYS_KEPT`] go.
    pub fn note_reply(&mut self, seat: &str, name: &str) {
        if !self.taken(seat, name) {
            self.replies.push(format!("{seat}/{name}"));
        }
        let extra = self.replies.len().saturating_sub(KEYS_KEPT);
        self.replies.drain(..extra);
    }

    /// Note one delivery at `now`; times older than an hour and keys past [`KEYS_KEPT`] go.
    pub fn note(&mut self, key: &str, now: i64) {
        self.sent.retain(|&t| t > now - 3600 && t <= now);
        self.sent.push(now);
        if !self.delivered(key) {
            self.keys.push(key.to_owned());
        }
        let extra = self.keys.len().saturating_sub(KEYS_KEPT);
        self.keys.drain(..extra);
    }
}

/// One letter to Muse, start to end: the seat code is set, the seat is not paused by the loop
/// guard, its key was not delivered yet (this holds with 「長時間不限制」 on too), the per-hour
/// cap allows it unless the switch is on, then [`deliver`] into the seat's inbox under the
/// shared folder `root` ([`seat_dir`]) and the ledger noted. `seat` is the aib bot seat; `key` and `name` come from the spec's idempotency rule
/// (pending); `body` from [`letter_body`].
#[allow(clippy::too_many_arguments)]
pub fn send_one(
    data: &Path,
    root: &Path,
    values: &Value,
    seat: &str,
    key: &str,
    name: &str,
    body: &[u8],
    now: i64,
) -> Result<Delivered, InboxError> {
    if !seat_code_ok(&seat_of(values)) {
        return Err(InboxError::NoSeat);
    }
    if super::loop_guard::Paused::load(data).is_paused(seat) {
        return Err(InboxError::Paused);
    }
    let inbox = seat_dir(root, seat)?.join(INBOX);
    let mut ledger = Ledger::load(data)?;
    if ledger.delivered(key) {
        return Ok(Delivered::AlreadyThere(inbox.join(name)));
    }
    if let Some(cap) = cap_now(values) {
        if !may_deliver(&ledger.sent, now, cap) {
            return Err(InboxError::CapReached);
        }
    }
    let d = deliver(&inbox, name, body)?;
    ledger.note(key, now);
    ledger
        .save(data)
        .map_err(|e| InboxError::Io(e.kind().to_string()))?;
    Ok(d)
}

/// The replies waiting in a seat's outbox, each handled once: a plain file (no link, no dot
/// name, at most [`LETTER_MAX`]) is first moved into the outbox's private [`READ_DIR`] (so
/// neither a second pass nor the bot sees it there again), then read and noted in the ledger.
/// A name already noted is moved aside and not handed on again. Oldest name first. What the
/// bytes mean is the bot's spec's to say.
pub fn take_replies(
    data: &Path,
    root: &Path,
    seat: &str,
) -> Result<Vec<(String, Vec<u8>)>, InboxError> {
    let io = |e: std::io::Error| InboxError::Io(e.kind().to_string());
    let out = seat_dir(root, seat)?.join(OUTBOX);
    let read = out.join(READ_DIR);
    own_dir(&read)?;
    let mut names: Vec<String> = std::fs::read_dir(&out)
        .map_err(io)?
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| name_ok(n))
        .collect();
    names.sort();
    let mut ledger = Ledger::load(data)?;
    let mut got = Vec::new();
    for n in names {
        let claimed = read.join(&n);
        if std::fs::symlink_metadata(&claimed).is_ok() {
            // a reply of that name was taken before: this one is not handled again
            continue;
        }
        if crate::platform::rename_file(&out.join(&n), &claimed).is_err() {
            continue;
        }
        if ledger.taken(seat, &n) {
            continue;
        }
        ledger.note_reply(seat, &n);
        let bytes = std::fs::File::open(&claimed).and_then(|f| {
            use std::io::Read;
            let mut b = Vec::new();
            f.take(LETTER_MAX as u64 + 1).read_to_end(&mut b)?;
            Ok(b)
        });
        match bytes {
            Ok(b) if b.len() <= LETTER_MAX => got.push((n, b)),
            _ => {}
        }
    }
    ledger.save(data).map_err(io)?;
    Ok(got)
}

/// The Muse tab's part of `bot_connect_status`: the seat code, the cap and this hour's count,
/// and what still waits for the spec. No path, file or letter is in it.
pub fn tab_value(values: &Value, ledger: &Ledger, now: i64) -> Value {
    let seat = seat_of(values);
    json!({
        "via": VIA_WORD,
        "via_title": VIA_TITLE,
        "seat": seat,
        "seat_ok": seat_code_ok(&seat),
        "per_hour": per_hour_of(values),
        "table_per_hour": TABLE_PER_HOUR,
        "cap_now": cap_now(values),
        "unlimited": super::long_run::is_on(values, MUSE_BOT),
        "sent_last_hour": in_last_hour(&ledger.sent, now),
        "wired": false,
        "spec_pending": PENDING_SPEC,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn private_dir() -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        crate::platform::create_private_dir(t.path()).unwrap();
        t
    }

    #[test]
    fn seat_codes_are_plain_words() {
        for good in ["musebot-safe", "cabin3:seat12", "A.b_c-1"] {
            assert!(seat_code_ok(good), "{good}");
        }
        for bad in ["", "-x", ".x", "a b", "a/b", "a\\b", "座位", "a;rm"] {
            assert!(!seat_code_ok(bad), "{bad:?}");
        }
        assert!(seat_code_ok(&"a".repeat(SEAT_MAX)));
        assert!(!seat_code_ok(&"a".repeat(SEAT_MAX + 1)));
    }

    #[test]
    fn the_cap_defaults_to_thirty_and_counts_one_hour() {
        assert_eq!(per_hour_of(&json!({})), 30);
        assert_eq!(per_hour_of(&json!({"muse_per_hour": 5})), 5);
        assert_eq!(per_hour_of(&json!({"muse_per_hour": 0})), 30);
        assert_eq!(per_hour_of(&json!({"muse_per_hour": PER_HOUR_MAX + 1})), 30);
        let now = 10_000;
        let sent: Vec<i64> = (0..30).map(|i| now - 3599 + i).collect();
        assert!(!may_deliver(&sent, now, 30), "the 31st in an hour waits");
        assert!(may_deliver(&sent, now, 31));
        // an hour later the oldest no longer counts
        assert!(may_deliver(&sent, now + 1, 30));
        assert_eq!(in_last_hour(&[now - 3600, now - 3599, now + 5], now), 1);
    }

    #[test]
    fn names_carry_no_path() {
        assert!(name_ok("letter-1.json"));
        for bad in ["", ".hidden", "../x", "a/b", "a\\b", "a b", "信"] {
            assert!(!name_ok(bad), "{bad:?}");
        }
    }

    #[test]
    fn the_letter_shape_waits_for_the_spec() {
        let l = super::super::transport::Letter::default();
        assert_eq!(
            letter_body("musebot-safe", &l),
            Err(InboxError::SpecPending)
        );
        assert_eq!(InboxError::SpecPending.code(), "muse_spec_pending");
        assert!(!InboxError::SpecPending.retry());
    }

    #[test]
    fn a_letter_lands_whole_private_and_once() {
        let t = private_dir();
        let d = deliver(t.path(), "one.json", b"hello").unwrap();
        let p = t.path().join("one.json");
        assert_eq!(d, Delivered::New(p.clone()));
        assert_eq!(std::fs::read(&p).unwrap(), b"hello");
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            assert_eq!(
                std::fs::metadata(&p).unwrap().mode() & 0o077,
                0,
                "reason: letter_not_owner_only"
            );
        }
        #[cfg(windows)]
        assert!(crate::platform::windows::verify_owner_only(&p).is_ok());
        // the same name again is not written over
        let again = deliver(t.path(), "one.json", b"other").unwrap();
        assert_eq!(again, Delivered::AlreadyThere(p.clone()));
        assert_eq!(std::fs::read(&p).unwrap(), b"hello");
        // no temporary file is left behind
        let names: Vec<_> = std::fs::read_dir(t.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, [std::ffi::OsString::from("one.json")]);
    }

    #[test]
    fn a_missing_or_open_inbox_gets_nothing() {
        let t = private_dir();
        let gone = t.path().join("nope");
        assert_eq!(deliver(&gone, "a.json", b"x"), Err(InboxError::NoInbox));
        assert!(
            !gone.exists(),
            "deliver never makes an inbox; seat_dir does"
        );
        assert_eq!(
            deliver(t.path(), "../a.json", b"x"),
            Err(InboxError::BadName)
        );
        let big = vec![b'x'; LETTER_MAX + 1];
        assert_eq!(deliver(t.path(), "a.json", &big), Err(InboxError::TooBig));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let open = t.path().join("open");
            std::fs::create_dir(&open).unwrap();
            std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o755)).unwrap();
            assert_eq!(
                deliver(&open, "a.json", b"x"),
                Err(InboxError::NotPrivate),
                "reason: inbox_open_to_others"
            );
            let link = t.path().join("link");
            std::os::unix::fs::symlink(t.path(), &link).unwrap();
            assert_eq!(deliver(&link, "a.json", b"x"), Err(InboxError::NotPrivate));
            assert!(std::fs::read_dir(&open).unwrap().next().is_none());
        }
    }

    #[test]
    fn send_one_needs_a_seat_keeps_the_cap_and_sends_a_key_once() {
        let data = private_dir();
        let inbox = private_dir();
        let now = 50_000;
        assert_eq!(
            send_one(
                data.path(),
                inbox.path(),
                &json!({}),
                "seat_m",
                "k1",
                "k1.json",
                b"x",
                now
            ),
            Err(InboxError::NoSeat)
        );
        let v = json!({"muse_seat": "musebot-safe", "muse_per_hour": 2});
        assert!(matches!(
            send_one(
                data.path(),
                inbox.path(),
                &v,
                "seat_m",
                "k1",
                "k1.json",
                b"x",
                now
            ),
            Ok(Delivered::New(_))
        ));
        // the same key again: nothing new, even after Muse claimed (moved) the file
        std::fs::remove_file(
            inbox
                .path()
                .join(BOTS_DIR)
                .join("seat_m")
                .join(INBOX)
                .join("k1.json"),
        )
        .unwrap();
        assert!(matches!(
            send_one(
                data.path(),
                inbox.path(),
                &v,
                "seat_m",
                "k1",
                "k1.json",
                b"x",
                now
            ),
            Ok(Delivered::AlreadyThere(_))
        ));
        assert!(!inbox
            .path()
            .join(BOTS_DIR)
            .join("seat_m")
            .join(INBOX)
            .join("k1.json")
            .exists());
        assert!(send_one(
            data.path(),
            inbox.path(),
            &v,
            "seat_m",
            "k2",
            "k2.json",
            b"x",
            now
        )
        .is_ok());
        assert_eq!(
            send_one(
                data.path(),
                inbox.path(),
                &v,
                "seat_m",
                "k3",
                "k3.json",
                b"x",
                now
            ),
            Err(InboxError::CapReached),
            "reason: per_hour_cap_not_kept"
        );
        assert!(send_one(
            data.path(),
            inbox.path(),
            &v,
            "seat_m",
            "k3",
            "k3.json",
            b"x",
            now + 3600
        )
        .is_ok());
    }

    #[test]
    fn the_long_run_switch_lifts_only_the_hourly_cap() {
        let data = private_dir();
        let inbox = private_dir();
        let now = 70_000;
        let v =
            json!({"muse_seat": "musebot-safe", "muse_per_hour": 1, "unlimited_bots": "musebot"});
        assert_eq!(cap_now(&v), None);
        for k in ["a", "b", "c"] {
            assert!(
                matches!(
                    send_one(
                        data.path(),
                        inbox.path(),
                        &v,
                        "seat_m",
                        k,
                        &format!("{k}.json"),
                        b"x",
                        now
                    ),
                    Ok(Delivered::New(_))
                ),
                "reason: unlimited_still_capped"
            );
        }
        // the same letter still goes once
        std::fs::remove_file(
            inbox
                .path()
                .join(BOTS_DIR)
                .join("seat_m")
                .join(INBOX)
                .join("a.json"),
        )
        .unwrap();
        assert!(matches!(
            send_one(
                data.path(),
                inbox.path(),
                &v,
                "seat_m",
                "a",
                "a.json",
                b"x",
                now
            ),
            Ok(Delivered::AlreadyThere(_))
        ));
        // and the loop guard still holds
        let fast: Vec<super::super::loop_guard::Turn> = (0..5)
            .map(|i| super::super::loop_guard::Turn {
                from_bot: true,
                at: i,
            })
            .collect();
        super::super::loop_guard::check(data.path(), "seat_m", MUSE_BOT, "Muse", &fast, now)
            .unwrap();
        assert_eq!(
            send_one(
                data.path(),
                inbox.path(),
                &v,
                "seat_m",
                "d",
                "d.json",
                b"x",
                now
            ),
            Err(InboxError::Paused),
            "reason: paused_seat_still_sends"
        );
        // off again: the native cap is back (the smaller of the table and the page)
        let off = json!({"muse_seat": "musebot-safe", "muse_per_hour": 90});
        assert_eq!(cap_now(&off), Some(TABLE_PER_HOUR));
    }

    #[test]
    fn a_seat_folder_holds_only_its_inbox_and_outbox_and_is_private() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("note.md"), "mine").unwrap();
        let dir = seat_dir(root.path(), "seat_m1").unwrap();
        assert_eq!(dir, root.path().join(BOTS_DIR).join("seat_m1"));
        for p in [
            root.path().join(BOTS_DIR),
            dir.clone(),
            dir.join(INBOX),
            dir.join(OUTBOX),
        ] {
            assert!(
                inbox_private(&p),
                "reason: seat_folder_not_owner_only {}",
                p.display()
            );
        }
        // again: the same folders, nothing else made or touched
        assert_eq!(seat_dir(root.path(), "seat_m1").unwrap(), dir);
        let mut top: Vec<_> = std::fs::read_dir(root.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        top.sort();
        assert_eq!(top, ["aib-bots", "note.md"]);
        assert_eq!(
            std::fs::read_to_string(root.path().join("note.md")).unwrap(),
            "mine"
        );
        assert_eq!(seat_dir(root.path(), "../x"), Err(InboxError::BadName));
        assert_eq!(
            seat_dir(&root.path().join("gone"), "seat_m1"),
            Err(InboxError::NoInbox)
        );
        #[cfg(unix)]
        {
            // a link planted where a seat folder goes is refused, not followed
            let elsewhere = tempfile::tempdir().unwrap();
            std::os::unix::fs::symlink(
                elsewhere.path(),
                root.path().join(BOTS_DIR).join("seat_m2"),
            )
            .unwrap();
            assert_eq!(
                seat_dir(root.path(), "seat_m2"),
                Err(InboxError::NotPrivate),
                "reason: seat_folder_link_followed"
            );
            assert!(std::fs::read_dir(elsewhere.path())
                .unwrap()
                .next()
                .is_none());
        }
    }

    #[test]
    fn a_reply_is_handed_on_once() {
        let data = private_dir();
        let root = tempfile::tempdir().unwrap();
        let out = seat_dir(root.path(), "seat_m").unwrap().join(OUTBOX);
        std::fs::write(out.join("r2.json"), b"two").unwrap();
        std::fs::write(out.join("r1.json"), b"one").unwrap();
        std::fs::write(out.join(".hidden"), b"no").unwrap();
        let got = take_replies(data.path(), root.path(), "seat_m").unwrap();
        assert_eq!(
            got,
            [
                ("r1.json".to_owned(), b"one".to_vec()),
                ("r2.json".to_owned(), b"two".to_vec())
            ]
        );
        assert!(take_replies(data.path(), root.path(), "seat_m")
            .unwrap()
            .is_empty());
        // the bot writes the same name again: still not handled twice
        std::fs::write(out.join("r1.json"), b"one again").unwrap();
        assert!(
            take_replies(data.path(), root.path(), "seat_m")
                .unwrap()
                .is_empty(),
            "reason: reply_handled_twice"
        );
        assert!(Ledger::load(data.path())
            .unwrap()
            .taken("seat_m", "r1.json"));
        assert!(inbox_private(&out.join(READ_DIR)));
    }

    #[test]
    fn the_folder_is_the_second_brains_unless_greyed_or_named() {
        use crate::registry::BrainRoot;
        let home = tempfile::tempdir().unwrap();
        let home = std::fs::canonicalize(home.path()).unwrap();
        let data = home.join(".ez2-aib");
        let lib = home.join("Ez2").join("Vault");
        std::fs::create_dir_all(&lib).unwrap();
        assert_eq!(
            root_from(&BrainRoot::Unset, "", Some(&home), &data),
            Err("no_brain")
        );
        assert_eq!(
            root_from(
                &BrainRoot::Unusable("default_missing"),
                "",
                Some(&home),
                &data
            ),
            Err("no_brain"),
            "reason: no_second_brain_not_greyed"
        );
        let at = BrainRoot::At("default", lib.clone());
        assert_eq!(
            root_from(&at, "", Some(&home), &data),
            Ok((lib.clone(), "brain"))
        );
        let mine = home.join("bots");
        std::fs::create_dir(&mine).unwrap();
        assert_eq!(
            root_from(&at, &mine.to_string_lossy(), Some(&home), &data),
            Ok((mine.clone(), "custom"))
        );
        assert!(root_from(
            &at,
            &home.join(".ssh").to_string_lossy(),
            Some(&home),
            &data
        )
        .is_err());
        assert!(root_from(&at, "relative/x", Some(&home), &data).is_err());
        assert!(root_from(&at, &home.to_string_lossy(), Some(&home), &data).is_err());
    }

    #[test]
    fn a_broken_ledger_sends_nothing() {
        let data = private_dir();
        let root = tempfile::tempdir().unwrap();
        std::fs::write(data.path().join(LEDGER_FILE), b"{not json").unwrap();
        let v = json!({"muse_seat": "musebot-safe"});
        assert!(
            matches!(
                send_one(
                    data.path(),
                    root.path(),
                    &v,
                    "seat_m",
                    "k",
                    "k.json",
                    b"x",
                    1
                ),
                Err(InboxError::Io(_))
            ),
            "reason: broken_ledger_fails_open"
        );
        assert!(take_replies(data.path(), root.path(), "seat_m").is_err());
    }

    #[test]
    fn the_ledger_keeps_an_hour_and_a_bounded_list_of_keys() {
        let mut l = Ledger::default();
        for i in 0..(KEYS_KEPT + 10) {
            l.note(&format!("k{i}"), 1000 + i64::try_from(i).unwrap());
        }
        assert_eq!(l.keys.len(), KEYS_KEPT);
        assert!(!l.delivered("k0") && l.delivered(&format!("k{}", KEYS_KEPT + 9)));
        l.note("late", 100_000);
        assert_eq!(l.sent, [100_000]);
    }

    #[test]
    fn the_tab_shows_no_path_and_names_what_waits() {
        let v = json!({"muse_seat": "musebot-safe"});
        let t = tab_value(&v, &Ledger::default(), 0);
        assert_eq!(t["via"], "local_folder");
        assert_eq!(t["via_title"], "本機資料夾");
        assert_eq!(t["seat_ok"], true);
        assert_eq!(t["per_hour"], 30);
        assert_eq!(t["wired"], false);
        assert_eq!(
            t["spec_pending"].as_array().unwrap().len(),
            PENDING_SPEC.len()
        );
        let text = t.to_string();
        assert!(!text.contains('/') && !text.contains('\\'), "{text}");
    }
}
