//! Pairing confirmed by the owner's fingerprint (DESIGN-pair-touchid-7b81e-1119 r3; 5d33a
//! CHECK-pair-touchid-5d33a-1119 「可以寫碼」; BOUNDARY-webonly §3): a page credential is
//! confirmed only when aibd itself has the owner sign with a key that asks for the fingerprint.
//! A same-account AI can type the code, tick the box and answer y; it cannot press the finger.
//!
//! - The key: a Secure Enclave signing key made by `aibd ctl pair-key init` with the owner there
//!   (aib-sys `presence_macos`, ACL biometry-current-set). Its blob and public key sit in
//!   `<data>/pair-key/` as `key.blob` / `key.pub`, owned by this account and written by nobody
//!   else.
//! - Checked at every start ([`check`]), all three or pairing is refused (never the y / tick):
//!   the device reports the stored public key; the key refuses to sign without the owner
//!   (`probe`, the registry's item 6 trick: a key an AI swapped in without the ACL signs
//!   silently ⇒ `pair_key_weak`); the files are this account's and not writable by others.
//! - Asking ([`KeyPresence::ask`]): sign the binding (pair id, short code, who it goes to, the
//!   page's nonce digest) with the reason [`reason`] composed here, then verify the signature
//!   with the stored public key. Only then is the pairing confirmed.
//! - The window says what and who (5d33a §6-3): first whether you started it and to cancel if not,
//!   then the code your page must also show (3e53b TRIAGE-nohello-confirmed r5), built-in page /
//!   your folder's page, who asked (a terminal or a program, or the page re-confirming an action),
//!   and [`OWNER_CHECK_WORD`] (§6-1: 「本機鑰(未登記)」 on macOS until the T135-b registry; the
//!   Hello gesture on Windows). Nothing in it comes from a request.
//! - Default: off (`AIBD_PAIRING=touchid` turns it on) until 0eed7 has pressed it on a real Mac
//!   with aibd under launchd (5d33a L1).

use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Length of an uncompressed P-256 public key (0x04 ‖ x ‖ y).
pub const PUBLIC_KEY_LEN: usize = 65;

/// Who asked for the window (5d33a §6-3), set by aibd from the call path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Who {
    /// The one line, `aibd ctl web`.
    Terminal,
    /// The code page's own 「重新取得配對碼」 (Andy 11-27 10:18; 3e53b PRE-READ-pair-reissue 4):
    /// the window says the browser page asked, never the terminal.
    Page,
    /// The page asking again, for a pairing carried over an update (BOUNDARY r3 §3). A yes lifts
    /// the whole page to this run's full rights until its own end, so the window says that, and
    /// the action only as what started it (5d33a REVIEW-touchid-8ec571dc L1): `act` from aibd's
    /// own list ([`crate::pairing::RECONFIRM_ACTS`]), `until` composed by aibd from the pairing's
    /// end. Nothing the page chose (no seat) reaches the window.
    Reconfirm { act: &'static str, until: String },
}

/// What the fingerprint window says. Only aibd's own values: the short code it made, where the
/// credential goes, who asked.
pub fn reason(who: &Who, short_code: &str, user_page: bool) -> String {
    let to = if user_page {
        "你資料夾的頁(只能打給 safe 席)"
    } else {
        "內建頁"
    };
    // 3e53b TRIAGE-nohello-confirmed r5 c: the source only as aibd knows it — a code made by a
    // terminal or a program (`POST /api/v1/pair/codes` with the start-up token), or the page
    match who {
        Who::Terminal => format!(
            "aibd 配對網頁:短碼 {short_code};給 {to};由終端機 / 程式要求。{OWNER_CHECK_WORD}"
        ),
        Who::Page => format!(
            "aibd 配對網頁:短碼 {short_code};給 {to};由瀏覽器頁要求(重新取得配對碼)。{OWNER_CHECK_WORD}"
        ),
        // a carried pairing has no short code (it was made before the update)
        Who::Reconfirm { act, until } => format!(
            "aibd 網頁重新確認:升級這頁到本輪完整權限,到 {until};起因:{act};換版前延續的配對,給 {to};由瀏覽器頁要求。{OWNER_CHECK_WORD}"
        ),
    }
}

/// What confirms here, as the window's last words (§6-1): the stored key on macOS; on Windows
/// the Hello gesture, no key (B2, Andy 11-26).
#[cfg(not(windows))]
pub const OWNER_CHECK_WORD: &str = "本機鑰(未登記)";
/// What confirms here, as the window's last words: on Windows the Hello gesture, no key (B2).
#[cfg(windows)]
pub const OWNER_CHECK_WORD: &str = "Windows Hello 確認(不留金鑰)";

/// The window's first line (3e53b TRIAGE-nohello-confirmed r5 a, 11-26: the customer typed the
/// PIN twice into windows a remote script raised): ask whether this person started it, and
/// say to cancel when not.
pub fn ask_first(who: &Who) -> &'static str {
    match who {
        Who::Terminal | Who::Page => "你剛在 AIB 頁面按了配對嗎?沒有就按取消",
        Who::Reconfirm { .. } => "你剛在 AIB 頁面要它繼續用完整權限嗎?沒有就按取消",
    }
}

/// The plain sentence on top of a pairing window (Andy 11-21 01:44: 「最上方要用真人容易了解的
/// 簡易描述，下方再接原來的內容」): what a yes does. Only aibd's own values.
pub fn plain(who: &Who, user_page: bool) -> String {
    let to = if user_page {
        "你資料夾的頁"
    } else {
        "內建頁"
    };
    match who {
        Who::Terminal | Who::Page => format!("讓這個瀏覽器分頁配對成 AIB 的{to}"),
        Who::Reconfirm { act, until } => {
            format!("讓這一頁繼續用完整權限到 {until}(起因:{act})")
        }
    }
}

/// Who the pairing is for, the window's second line (ebab8 11-23 05:47: the pairing window is the
/// same four lines as an approval's, [`crate::owner_ok::window_text`]). Only aibd's own values.
pub fn object(who: &Who, user_page: bool) -> String {
    let to = if user_page {
        "你資料夾的頁(只能打給 safe 席)"
    } else {
        "內建頁"
    };
    match who {
        Who::Terminal | Who::Page => format!("這個瀏覽器分頁 → {to}"),
        Who::Reconfirm { .. } => format!("這一頁 → {to}"),
    }
}

/// The whole pairing window, four lines as an approval's (ebab8 11-23 05:47; ORDER-touchhud 2),
/// reordered by 3e53b TRIAGE-nohello-confirmed r5 (11-26) so the stop rule comes first and the
/// code to compare sits where Hello does not cut it: [`ask_first`] (did you start this? if not,
/// cancel), the code the page shows and until when (differs ⇒ cancel), what a
/// yes does ([`plain`], the same words the page card shows) and for whom
/// ([`object`]), then [`reason`] with the true source. The words are only shown; the key signs
/// [`binding`], not these.
pub fn window(who: &Who, short_code: &str, user_page: bool, until: &str, code: &str) -> String {
    format!(
        "{}\n你的頁面也要顯示 {code},不一樣就按取消 · {until},過了這張就作廢\n{}(對象:{})\n{}",
        ask_first(who),
        plain(who, user_page),
        object(who, user_page),
        reason(who, short_code, user_page)
    )
}

/// How many lines [`window`] has, as [`crate::owner_ok::WINDOW_LINES`].
pub const WINDOW_LINES: usize = 4;

/// When a pairing that has `left` to live ends, for the window: local `HH:MM` from `date(1)`
/// (the workspace forbids `unsafe`, so no localtime_r; as aib-seatops nowline), or
/// 「還剩 N 小時 M 分」 when `date` cannot say. Only aibd's own clock goes in.
pub fn until_text(left: std::time::Duration) -> String {
    let rel = || {
        let m = left.as_secs() / 60;
        format!("還剩 {} 小時 {} 分", m / 60, m % 60)
    };
    let Ok(now) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) else {
        return rel();
    };
    let Some(t) = date_says((now + left).as_secs(), "+%H:%M") else {
        return rel();
    };
    let ok = t.len() == 5
        && t.as_bytes()[2] == b':'
        && t.bytes()
            .enumerate()
            .all(|(i, b)| i == 2 || b.is_ascii_digit());
    if ok {
        t
    } else {
        rel()
    }
}

/// [`date_says`] for a unix second as aibd keeps it (batch 7: the scheduled wake reads the local
/// `%m-%d %H:%M`); none before 1970 or when the system does not say.
pub(crate) fn date_says_now(at: i64, format: &str) -> Option<String> {
    date_says(u64::try_from(at).ok()?, format)
}

/// What the system says of the unix second `at` in this machine's local time, in the few words
/// of `format` ([`spelled`]'s); none when it does not say.
#[cfg(windows)]
fn date_says(at: u64, format: &str) -> Option<String> {
    let t = aib_sys::localclock::at(at)?;
    spelled(format, [t.month, t.day, t.hour, t.minute, t.second])
}

/// `format` as `date(1)` would fill it in, for month, day, hour, minute and second, each of two
/// digits; none for a sign it does not know.
#[cfg(any(windows, test))]
fn spelled(format: &str, [month, day, hour, minute, second]: [u16; 5]) -> Option<String> {
    let mut out = String::new();
    let mut signs = format.strip_prefix('+')?.chars();
    while let Some(c) = signs.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let n = match signs.next()? {
            'm' => month,
            'd' => day,
            'H' => hour,
            'M' => minute,
            'S' => second,
            _ => return None,
        };
        out.push_str(&format!("{n:02}"));
    }
    Some(out)
}

/// What `date(1)` says of the unix second `at` in this machine's local time; none when it fails.
#[cfg(not(windows))]
fn date_says(at: u64, format: &str) -> Option<String> {
    // BSD date takes -r EPOCH; GNU takes -d @EPOCH (its -r names a file)
    let args: [String; 2] = if cfg!(target_os = "macos") {
        ["-r".into(), at.to_string()]
    } else {
        ["-d".into(), format!("@{at}")]
    };
    let out = std::process::Command::new("date")
        .args(args)
        .arg(format)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

/// The local hour the unix second `at` is in: when it began, and how a window says it
/// (「12/26 13 點」, no colon: [`crate::owner_ok::object_shown`] changes one between digits).
/// Where `date` cannot say, the hour and the words are UTC's, and the words say so.
pub fn hour_of(at: u64) -> (u64, String) {
    date_says(at, "+%m %d %H %M %S")
        .and_then(|t| hour_from(at, &t))
        .unwrap_or_else(|| utc_hour(at))
}

/// 23:59 of the local day `at` is in (unix seconds). The day's own clock is asked again at what
/// was counted, so a day an hour longer or shorter still ends at its 23:59. None where `date`
/// cannot say: another place's day is not signed as this one's.
pub fn day_end_of(at: u64) -> Option<u64> {
    let secs = |t: u64| {
        let s = date_says(t, "+%H %M %S")?;
        let n: Vec<u64> = s
            .split(' ')
            .map(|x| x.parse().ok())
            .collect::<Option<_>>()?;
        let [h, m, s] = n[..] else { return None };
        (h < 24 && m < 60 && s < 61).then_some(h * 3600 + m * 60 + s)
    };
    day_end_with(at, secs)
}

const LAST_MINUTE: u64 = 23 * 3600 + 59 * 60;

fn day_end_with(at: u64, secs: impl Fn(u64) -> Option<u64>) -> Option<u64> {
    let first = (at + LAST_MINUTE).saturating_sub(secs(at)?);
    // the clock moved in between: what it says there, put right once
    Some(match secs(first)? {
        s if s >= LAST_MINUTE => first - (s - LAST_MINUTE),
        s if s >= 12 * 3600 => first + (LAST_MINUTE - s),
        s => first.saturating_sub(s + 60),
    })
}

/// The local minute of the unix second `at` as a window says it (「15 點 5 分」).
pub fn minute_of(at: u64) -> String {
    let local = date_says(at, "+%H %M").and_then(|t| {
        let (h, m) = t.split_once(' ')?;
        let (h, m) = (h.parse::<u64>().ok()?, m.parse::<u64>().ok()?);
        (h < 24 && m < 60).then(|| format!("{h} 點 {m} 分"))
    });
    local.unwrap_or_else(|| {
        let s = at % 86_400;
        format!("{} 點 {} 分(UTC)", s / 3600, s % 3600 / 60)
    })
}

/// The local date and minute of the unix second `at` (「12/26 18:05」), for a card's words; UTC's,
/// and saying so, where `date` cannot say.
pub fn moment_of(at: u64) -> String {
    date_says(at, "+%m/%d %H:%M")
        .filter(|t| t.len() == 11 && t.is_ascii())
        .unwrap_or_else(|| {
            let t = crate::sessions::rfc3339_of_unix(i64::try_from(at).unwrap_or(0));
            let part = |from: usize, to: usize| t.get(from..to).unwrap_or("").to_owned();
            format!("{}/{} {} (UTC)", part(5, 7), part(8, 10), part(11, 16))
        })
}

/// [`hour_of`] from what `date` said: month, day, hour, minute, second.
fn hour_from(at: u64, said: &str) -> Option<(u64, String)> {
    let n: Vec<u64> = said
        .split(' ')
        .map(|x| x.parse().ok())
        .collect::<Option<_>>()?;
    let [month, day, hour, minute, second] = n[..] else {
        return None;
    };
    let fits = (1..=12).contains(&month)
        && (1..=31).contains(&day)
        && hour < 24
        && minute < 60
        && second < 61;
    fits.then(|| {
        (
            at.saturating_sub(minute * 60 + second),
            format!("{month}/{day} {hour} 點"),
        )
    })
}

/// [`hour_of`] in UTC.
fn utc_hour(at: u64) -> (u64, String) {
    let start = at - at % 3600;
    let t = crate::sessions::rfc3339_of_unix(i64::try_from(start).unwrap_or(0));
    let n = |from: usize| t.get(from..from + 2).and_then(|x| x.parse::<u64>().ok());
    let (month, day, hour) = (n(5).unwrap_or(0), n(8).unwrap_or(0), n(11).unwrap_or(0));
    (start, format!("{month}/{day} {hour} 點(UTC)"))
}

/// Is `t` a clock's `HH:MM:SS`?
pub fn clock_ok(t: &str) -> bool {
    t.len() == 8
        && t.bytes().enumerate().all(|(i, b)| {
            if i == 2 || i == 5 {
                b == b':'
            } else {
                b.is_ascii_digit()
            }
        })
}

/// This machine's local `HH:MM:SS` at the unix second `at`, from `date(1)` as [`until_text`];
/// none when `date` cannot say (the window then says the seconds instead).
pub fn clock_text(at: u64) -> Option<String> {
    date_says(at, "+%H:%M:%S").filter(|t| clock_ok(t))
}

/// The bytes the key signs for one pairing: a version tag, then each part on its own line.
pub fn binding(pair_id: &str, short_code: &str, user_page: bool, nonce_hex: &str) -> Vec<u8> {
    format!("aibd/pair-touch/v1\n{pair_id}\n{short_code}\n{user_page}\n{nonce_hex}\n").into_bytes()
}

/// The owner check aibd asks for; `Ok` only once a signature by the owner's key checked out.
pub trait Presence: Send + Sync {
    fn ask(&self, reason: &str, msg: &[u8]) -> Result<(), &'static str>;
    /// [`Presence::ask`] whose window closes by itself when `limit` passes with no answer:
    /// then [`TIMEOUT`], which is not a no (0eed7 VERIFY-ownertouch-andy M1: a window left
    /// open held the one-window gate for 27 minutes). A presence without a window of its own
    /// answers as `ask` does.
    fn ask_until(
        &self,
        reason: &str,
        msg: &[u8],
        limit: std::time::Duration,
    ) -> Result<(), &'static str> {
        let _ = limit;
        self.ask(reason, msg)
    }
    /// [`Presence::ask_until`] that also leaves in `keep` the signature it checked, for a
    /// caller that stores it and checks it again later with [`Presence::verify`] (seat_tick:
    /// DESIGN-drive-in-aibd r3). A presence with no key keeps nothing.
    fn ask_until_keep(
        &self,
        reason: &str,
        msg: &[u8],
        limit: std::time::Duration,
        keep: &mut Vec<u8>,
    ) -> Result<(), &'static str> {
        keep.clear();
        self.ask_until(reason, msg, limit)
    }
    /// Whether `sig` is the owner's key's signature of `msg`: the key checked at start, never
    /// one read from anywhere else. A presence with no key: never.
    fn verify(&self, msg: &[u8], sig: &[u8]) -> bool {
        let _ = (msg, sig);
        false
    }
    /// Can a window be shown now, read without showing one (Andy 12-09「也要注意沒有生物辨識的
    /// 用戶」, 5b560 r9): an `Err` is the refusal's word, given before the owner gate counts a
    /// window or starts a cool-down. A presence that cannot tell answers `Ok`, and its window
    /// says the rest.
    fn ready_now(&self) -> Result<(), &'static str> {
        Ok(())
    }
    /// Whether a yes comes with the key's signature, which an "always" stores and checks
    /// again: a presence that only checks the person (no key, a password) does not, and then
    /// "always" is never offered (c2f0b REVIEW-netallow-incr L-a).
    fn signs(&self) -> bool {
        false // a presence with no key signs nothing
    }
    /// The public key it signs with now, where it has one (owner_method: the pin is compared
    /// with it before each signature, 3e53b r3 must-add).
    fn public(&self) -> Option<[u8; PUBLIC_KEY_LEN]> {
        None
    }
    /// Signs with `key` from the next signature on, waiting for a signature under way to end
    /// (owner_method_set, r2b: no swap while signing). Only a [`SwapPresence`] can.
    fn replace_key(&self, key: KeyFiles) -> Result<(), &'static str> {
        let _ = key;
        Err("owner_method_not_here")
    }
}

/// The window closed by itself: nobody answered within its limit. Not a refusal.
pub const TIMEOUT: &str = "pair_touch_timeout";

/// Whether a window's end starts the cool-down: only a no does; a yes and a window nobody
/// answered ([`TIMEOUT`]) do not.
pub fn ends_quietly(got: &Result<(), &'static str>) -> bool {
    matches!(got, Ok(()) | Err(TIMEOUT))
}

pub type SharedPresence = Arc<dyn Presence>;

/// The key operations, so tests use a fake device.
pub trait KeyDevice: Send + Sync {
    /// `Ok` only when the key refuses to sign without the owner.
    fn probe(&self, blob: &[u8]) -> Result<(), &'static str>;
    fn public_key(&self, blob: &[u8]) -> Result<[u8; PUBLIC_KEY_LEN], &'static str>;
    fn sign(&self, blob: &[u8], reason: &str, msg: &[u8]) -> Result<Vec<u8>, &'static str>;
    /// [`KeyDevice::sign`] that gives up with [`TIMEOUT`] after `limit`; a device without a
    /// window signs as `sign` does.
    fn sign_until(
        &self,
        blob: &[u8],
        reason: &str,
        msg: &[u8],
        limit: std::time::Duration,
    ) -> Result<Vec<u8>, &'static str> {
        let _ = limit;
        self.sign(blob, reason, msg)
    }
    fn verify(&self, public: &[u8; PUBLIC_KEY_LEN], msg: &[u8], sig: &[u8]) -> bool;
    /// [`Presence::ready_now`] for this device's key `blob`: a device that cannot tell
    /// without a window answers `Ok`.
    fn ready_now(&self, blob: &[u8]) -> Result<(), &'static str> {
        let _ = blob;
        Ok(())
    }
}

/// The key as stored.
#[derive(Clone)]
pub struct KeyFiles {
    pub blob: Vec<u8>,
    pub public: [u8; PUBLIC_KEY_LEN],
}

impl std::fmt::Debug for KeyFiles {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("KeyFiles(<redacted>)")
    }
}

/// `<data>/pair-key`.
pub fn key_dir(data: &Path) -> PathBuf {
    data.join("pair-key")
}

/// A key file this account owns and nobody else may write (5d33a §6-1 third check).
fn own_file(p: &Path) -> Result<Vec<u8>, &'static str> {
    let m = std::fs::symlink_metadata(p).map_err(|_| "pair_key_missing")?;
    if !m.file_type().is_file() {
        return Err("pair_key_not_own");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if m.uid() != nix::unistd::getuid().as_raw() || m.mode() & 0o022 != 0 {
            return Err("pair_key_not_own");
        }
    }
    std::fs::read(p).map_err(|_| "pair_key_missing")
}

/// Reads `key.blob` and `key.pub` from `dir`.
pub fn load(dir: &Path) -> Result<KeyFiles, &'static str> {
    let blob = own_file(&dir.join("key.blob"))?;
    let public: [u8; PUBLIC_KEY_LEN] = own_file(&dir.join("key.pub"))?
        .try_into()
        .map_err(|_| "pair_key_mismatch")?;
    if blob.is_empty() {
        return Err("pair_key_missing");
    }
    Ok(KeyFiles { blob, public })
}

/// The start-up check: the device reports the stored public key, and the key asks for the owner.
pub fn check(dev: &dyn KeyDevice, k: &KeyFiles) -> Result<(), &'static str> {
    if dev.public_key(&k.blob)? != k.public {
        return Err("pair_key_mismatch");
    }
    dev.probe(&k.blob).map_err(|_| "pair_key_weak")
}

/// [`Presence`] by a checked key.
pub struct KeyPresence {
    dev: Box<dyn KeyDevice>,
    key: KeyFiles,
}

impl KeyPresence {
    /// Only after [`check`] passed.
    pub fn new(dev: Box<dyn KeyDevice>, key: KeyFiles) -> Result<KeyPresence, &'static str> {
        check(dev.as_ref(), &key)?;
        Ok(KeyPresence { dev, key })
    }
}

impl Presence for KeyPresence {
    fn ask(&self, reason: &str, msg: &[u8]) -> Result<(), &'static str> {
        let sig = self.dev.sign(&self.key.blob, reason, msg)?;
        if !self.dev.verify(&self.key.public, msg, &sig) {
            return Err("pair_touch_bad_signature");
        }
        Ok(())
    }
    fn ask_until(
        &self,
        reason: &str,
        msg: &[u8],
        limit: std::time::Duration,
    ) -> Result<(), &'static str> {
        self.ask_until_keep(reason, msg, limit, &mut Vec::new())
    }
    fn ask_until_keep(
        &self,
        reason: &str,
        msg: &[u8],
        limit: std::time::Duration,
        keep: &mut Vec<u8>,
    ) -> Result<(), &'static str> {
        keep.clear();
        let sig = self.dev.sign_until(&self.key.blob, reason, msg, limit)?;
        let checked = self.dev.verify(&self.key.public, msg, &sig);
        if !checked {
            return Err("pair_touch_bad_signature");
        }
        *keep = sig;
        Ok(())
    }
    fn verify(&self, msg: &[u8], sig: &[u8]) -> bool {
        let by_the_checked_key = self.dev.verify(&self.key.public, msg, sig);
        !sig.is_empty() && by_the_checked_key
    }
    fn ready_now(&self) -> Result<(), &'static str> {
        self.dev.ready_now(&self.key.blob)
    }
    fn signs(&self) -> bool {
        true // ask_until_keep keeps the signature of every yes
    }
}

/// Sign the way the owner check reads now ([`crate::owner_probe::route`], S10-2b-1): the
/// finger-only window, the key's own window, or nothing. Read again at every signature, so a
/// lid closed after the start is a refusal and never the password.
pub fn routed<T>(
    now: crate::owner_probe::Class,
    finger_only: impl FnOnce() -> Result<T, &'static str>,
    as_the_key_allows: impl FnOnce() -> Result<T, &'static str>,
) -> Result<T, &'static str> {
    use crate::owner_probe::Route;
    match crate::owner_probe::route(now)? {
        Route::FingerOnly => finger_only(),
        Route::AsTheKeyAllows => as_the_key_allows(),
    }
}

/// [`routed`], where the owner chose the login password too (owner_method, PLAN-owner-method
/// r3): with Touch ID working the key's own window instead of the finger-only one, and only
/// when `password_chosen` ([`crate::owner_method::password_window_for`] of the key about to
/// sign). Every other reading is [`routed`]'s.
pub fn routed_chosen<T>(
    now: crate::owner_probe::Class,
    password_chosen: bool,
    finger_only: impl FnOnce() -> Result<T, &'static str>,
    as_the_key_allows: impl FnOnce() -> Result<T, &'static str>,
) -> Result<T, &'static str> {
    if password_chosen && now == crate::owner_probe::Class::Fingerprint {
        return as_the_key_allows();
    }
    routed(now, finger_only, as_the_key_allows)
}

/// Whether the Mac's owner check can show its window with the owner check reading `now`: the
/// same reading [`routed`] signs by. Not now, not enrolled, none ⇒ that refusal, before the gate;
/// Touch ID or the login password (a chosen password with Touch ID working is routed too) ⇒
/// ready (afb95 REVIEW-presence-first L1).
pub fn ready_of(now: crate::owner_probe::Class) -> Result<(), &'static str> {
    crate::owner_probe::route(now).map(|_| ())
}

/// A [`KeyPresence`] whose key the owner may swap (owner_method_set): a signature holds the
/// read lock, a swap the write lock, so no swap happens while signing (r2b). `dev` makes the
/// device for each key.
pub struct SwapPresence {
    now: std::sync::RwLock<(KeyPresence, [u8; PUBLIC_KEY_LEN])>,
    dev: Box<dyn Fn() -> Box<dyn KeyDevice> + Send + Sync>,
}

impl SwapPresence {
    /// Only after [`check`] passed (as [`KeyPresence::new`]).
    pub fn new(
        dev: Box<dyn Fn() -> Box<dyn KeyDevice> + Send + Sync>,
        key: KeyFiles,
    ) -> Result<SwapPresence, &'static str> {
        let public = key.public;
        let p = KeyPresence::new(dev(), key)?;
        Ok(SwapPresence {
            now: std::sync::RwLock::new((p, public)),
            dev,
        })
    }
    fn with<T>(&self, f: impl FnOnce(&KeyPresence) -> T) -> Result<T, &'static str> {
        let g = self.now.read().map_err(|_| "pair_key_lock")?;
        Ok(f(&g.0))
    }
}

impl Presence for SwapPresence {
    fn ask(&self, reason: &str, msg: &[u8]) -> Result<(), &'static str> {
        self.with(|p| p.ask(reason, msg))?
    }
    fn ask_until(
        &self,
        reason: &str,
        msg: &[u8],
        limit: std::time::Duration,
    ) -> Result<(), &'static str> {
        self.with(|p| p.ask_until(reason, msg, limit))?
    }
    fn ask_until_keep(
        &self,
        reason: &str,
        msg: &[u8],
        limit: std::time::Duration,
        keep: &mut Vec<u8>,
    ) -> Result<(), &'static str> {
        self.with(|p| p.ask_until_keep(reason, msg, limit, keep))?
    }
    fn verify(&self, msg: &[u8], sig: &[u8]) -> bool {
        self.with(|p| p.verify(msg, sig)).unwrap_or(false)
    }
    fn ready_now(&self) -> Result<(), &'static str> {
        self.with(KeyPresence::ready_now)?
    }
    fn signs(&self) -> bool {
        true
    }
    fn public(&self) -> Option<[u8; PUBLIC_KEY_LEN]> {
        self.now.read().ok().map(|g| g.1)
    }
    fn replace_key(&self, key: KeyFiles) -> Result<(), &'static str> {
        let public = key.public;
        let p = KeyPresence::new((self.dev)(), key)?;
        let mut g = self.now.write().map_err(|_| "pair_key_lock")?;
        *g = (p, public);
        Ok(())
    }
}

/// This Mac's Secure Enclave.
#[cfg(target_os = "macos")]
pub struct MacSe;

/// Whether the owner chose the login password for the key `blob` (its public key read back
/// and compared with the pin, [`crate::owner_method::password_window_for`]).
#[cfg(target_os = "macos")]
fn password_chosen(blob: &[u8]) -> bool {
    aib_sys::presence_macos::public_key(blob)
        .is_ok_and(|public| crate::owner_method::password_window_for(&public))
}

#[cfg(target_os = "macos")]
fn se_code(e: aib_sys::presence_macos::SeError) -> &'static str {
    match e {
        aib_sys::presence_macos::SeError::Timeout => TIMEOUT,
        aib_sys::presence_macos::SeError::KeyMismatch => KEY_MISMATCH,
        other => other.code(),
    }
}

/// The fingerprint was given but the pairing key wanted another window: it is not the
/// fingerprint key this Mac should have (S10-2b-1 §8-3). Refused, no second window.
pub const KEY_MISMATCH: &str = "owner_check_key_mismatch";

/// Whether this aibd has read "fingerprint" since it started (3e53b REVIEW-s102b L1). Kept in
/// aibd's memory only: a file would be one more thing an AI of the same account writes.
/// macOS only: Touch ID is read there alone, so elsewhere nothing would set it.
#[cfg(target_os = "macos")]
static SEEN_FINGER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// What the owner check reads now, remembering a fingerprint seen since aibd started: once
/// Touch ID was there, a later "no biometry" (a Touch ID keyboard taken away may read so) is
/// "not usable now", so a pairing key swapped for a password one never gets the password
/// window while this aibd runs (3e53b REVIEW-s102b L1).
pub fn remembered(
    now: crate::owner_probe::Class,
    seen_finger: &std::sync::atomic::AtomicBool,
) -> crate::owner_probe::Class {
    use crate::owner_probe::Class;
    use std::sync::atomic::Ordering;
    if now == Class::Fingerprint {
        seen_finger.store(true, Ordering::SeqCst);
    }
    let once_had_touch_id = seen_finger.load(Ordering::SeqCst);
    if now == Class::PasswordOnly && once_had_touch_id {
        return Class::NotNow;
    }
    now
}

#[cfg(target_os = "macos")]
fn class_now() -> crate::owner_probe::Class {
    remembered(
        crate::owner_probe::class_of(&crate::owner_probe::Mac::read()),
        &SEEN_FINGER,
    )
}

/// What the next owner window asks for, for the page's waiting box (ebab8 11-27; 3e53b
/// REVIEW-guide L1 b): `touch_id` or `login_password`, one and never both. The choice
/// [`routed_chosen`] makes for a signature: the password where the owner chose it or the Mac
/// has no Touch ID, the finger where Touch ID works. `None` when no window would open now
/// (Touch ID there but not usable, no owner check): the page keeps its neutral words.
pub fn key_kind_word(
    now: crate::owner_probe::Class,
    password_chosen: bool,
) -> Option<&'static str> {
    use crate::owner_probe::Class;
    match (now, password_chosen) {
        (Class::Fingerprint, false) => Some("touch_id"),
        (Class::Fingerprint, true) | (Class::PasswordOnly, _) => Some("login_password"),
        _ => None,
    }
}

/// [`key_kind_word`] of this Mac now: the owner check as read now and whether the key in use
/// opens the chosen password window. Asks nobody (no window).
#[cfg(target_os = "macos")]
pub fn key_kind_now() -> Option<&'static str> {
    key_kind_word(class_now(), crate::owner_method::password_window_now())
}

/// Windows says Windows Hello on its own; elsewhere there is no owner window.
#[cfg(not(target_os = "macos"))]
pub fn key_kind_now() -> Option<&'static str> {
    key_kind_word(crate::owner_probe::Class::None, false)
}

/// A window with no limit of its own ([`KeyDevice::sign`]) still closes after this on the
/// finger-only path, which only has the limited call.
#[cfg(target_os = "macos")]
const FINGER_ONLY_LONGEST: std::time::Duration = std::time::Duration::from_secs(15 * 60);

#[cfg(target_os = "macos")]
impl KeyDevice for MacSe {
    fn probe(&self, blob: &[u8]) -> Result<(), &'static str> {
        aib_sys::presence_macos::probe(blob).map_err(|e| e.code())
    }
    fn public_key(&self, blob: &[u8]) -> Result<[u8; PUBLIC_KEY_LEN], &'static str> {
        aib_sys::presence_macos::public_key(blob).map_err(|e| e.code())
    }
    fn sign(&self, blob: &[u8], reason: &str, msg: &[u8]) -> Result<Vec<u8>, &'static str> {
        routed_chosen(
            class_now(),
            password_chosen(blob),
            || {
                aib_sys::presence_macos::sign_until_finger_only(
                    blob,
                    reason,
                    msg,
                    FINGER_ONLY_LONGEST,
                )
                .map_err(se_code)
            },
            || aib_sys::presence_macos::sign(blob, reason, msg).map_err(|e| e.code()),
        )
    }
    fn sign_until(
        &self,
        blob: &[u8],
        reason: &str,
        msg: &[u8],
        limit: std::time::Duration,
    ) -> Result<Vec<u8>, &'static str> {
        routed_chosen(
            class_now(),
            password_chosen(blob),
            || {
                aib_sys::presence_macos::sign_until_finger_only(blob, reason, msg, limit)
                    .map_err(se_code)
            },
            || aib_sys::presence_macos::sign_until(blob, reason, msg, limit).map_err(se_code),
        )
    }
    fn verify(&self, public: &[u8; PUBLIC_KEY_LEN], msg: &[u8], sig: &[u8]) -> bool {
        aib_sys::presence_macos::verify(public, msg, sig) == Ok(true)
    }
    fn ready_now(&self, blob: &[u8]) -> Result<(), &'static str> {
        let _ = blob;
        ready_of(class_now())
    }
}

/// This Windows machine's Hello key (Microsoft Passport key storage provider, aib-sys
/// `hello_ncrypt`). S10-3b-1/2: **unverified on a real Hello machine** until the W sheet
/// (PLAN-ap26-windows-first-c2f0b-1125 §3); only [`KeyDevice::verify`] runs in CI. Every window
/// has a limit (a call without one gets [`WIN_HELLO_LONGEST`]); a window still up refuses the
/// next one.
#[cfg(windows)]
pub struct WinHello;

/// The longest a Hello window from [`KeyDevice::sign`] waits (same as the Mac's finger-only
/// window).
#[cfg(windows)]
const WIN_HELLO_LONGEST: std::time::Duration = std::time::Duration::from_secs(15 * 60);

/// A Hello error as the 1.x word; aibd's own limit is [`TIMEOUT`].
#[cfg(windows)]
fn hello_code(e: aib_sys::hello::HelloError) -> &'static str {
    match e {
        aib_sys::hello::HelloError::TimedOut => TIMEOUT,
        other => other.code(),
    }
}

#[cfg(windows)]
impl WinHello {
    /// S10-3b-2 (3e53b READ-ap26-r2 L): the key is in a TPM. A software Hello key (a PIN on a
    /// machine without a TPM) is not; W-2 reads this as the device's `hardware_bound`.
    pub fn hardware_bound(blob: &[u8]) -> bool {
        aib_sys::hello_ncrypt::hardware_backed(blob)
    }
}

/// Is the gesture set up here now (no window).
type GestureReady = Box<dyn Fn() -> Result<(), &'static str> + Send + Sync>;
/// Show the window with this text, wait at most this long; `Ok` only for the owner's yes.
type GestureWindow =
    Box<dyn Fn(&str, std::time::Duration) -> Result<(), &'static str> + Send + Sync>;

/// B2 (Andy 11-26 10:1x; DECISION-win-hello-fallback-3e53b-1126): the owner check as a gesture
/// only, no key — on Windows the Windows Hello window (the Passport provider refused aibd's key
/// on the laptop, 0x80090027). Written for every platform so its rules are tested and knifed
/// everywhere; Windows hands it the OS calls ([`win_gesture`]).
/// - every ask reads whether the gesture is there now (3e53b L2: a PIN set after aibd started
///   counts at the next ask, no restart), then shows the window: nothing is cached or written,
///   two asks are two windows;
/// - the window says `reason`, which aibd composed; the request's bytes never reach it;
/// - no signature, so [`Presence::signs`] is false: no "always", no batch (owner_ok).
pub struct GesturePresence {
    ready: GestureReady,
    window: GestureWindow,
}

/// The longest a gesture window waits when the caller gives no limit (as the key windows).
pub const GESTURE_LONGEST: std::time::Duration = std::time::Duration::from_secs(15 * 60);

impl GesturePresence {
    /// `ready`: is the gesture set up here now (no window); `window`: show it with this text
    /// and wait at most this long, `Ok` only for the owner's yes.
    pub fn new(
        ready: impl Fn() -> Result<(), &'static str> + Send + Sync + 'static,
        window: impl Fn(&str, std::time::Duration) -> Result<(), &'static str> + Send + Sync + 'static,
    ) -> GesturePresence {
        GesturePresence {
            ready: Box::new(ready),
            window: Box::new(window),
        }
    }
}

impl Presence for GesturePresence {
    fn ask(&self, reason: &str, msg: &[u8]) -> Result<(), &'static str> {
        self.ask_until(reason, msg, GESTURE_LONGEST)
    }
    /// The same reading every ask makes first (no Hello set up ⇒ `no_biometry`), now before
    /// the gate.
    fn ready_now(&self) -> Result<(), &'static str> {
        (self.ready)() // the reading every ask makes first
    }
    fn ask_until(
        &self,
        reason: &str,
        msg: &[u8],
        limit: std::time::Duration,
    ) -> Result<(), &'static str> {
        let _ = msg; // what the yes is for is in `reason`, composed by aibd
        (self.ready)()?;
        (self.window)(reason, limit)
    }
}

/// The Windows Hello gesture (aib-sys `hello_consent`) as aibd's owner check.
#[cfg(windows)]
pub fn win_gesture() -> GesturePresence {
    GesturePresence::new(
        || aib_sys::hello_consent::available().map_err(|e| e.code()),
        |reason, limit| {
            aib_sys::hello_consent::ask_until_with_foreground(reason, limit, |foreground| {
                if !foreground {
                    tracing::warn!(
                        foreground,
                        "Windows Hello owner window did not take foreground"
                    );
                }
            })
            .map_err(hello_code)
        },
    )
}

#[cfg(windows)]
impl KeyDevice for WinHello {
    fn probe(&self, blob: &[u8]) -> Result<(), &'static str> {
        aib_sys::hello_ncrypt::probe(blob).map_err(|e| e.code())
    }
    fn public_key(&self, blob: &[u8]) -> Result<[u8; PUBLIC_KEY_LEN], &'static str> {
        aib_sys::hello_ncrypt::public_key(blob).map_err(|e| e.code())
    }
    fn sign(&self, blob: &[u8], reason: &str, msg: &[u8]) -> Result<Vec<u8>, &'static str> {
        aib_sys::hello_ncrypt::sign_until(blob, reason, msg, WIN_HELLO_LONGEST).map_err(hello_code)
    }
    fn sign_until(
        &self,
        blob: &[u8],
        reason: &str,
        msg: &[u8],
        limit: std::time::Duration,
    ) -> Result<Vec<u8>, &'static str> {
        aib_sys::hello_ncrypt::sign_until(blob, reason, msg, limit).map_err(hello_code)
    }
    fn verify(&self, public: &[u8; PUBLIC_KEY_LEN], msg: &[u8], sig: &[u8]) -> bool {
        aib_sys::hello_ncrypt::verify(public, msg, sig)
    }
}

/// `pair-key init` on Windows (S10-3b-2; 3e53b READ-winhello-wiring W7), written for every
/// platform so its "nothing kept on failure" is tested everywhere: no key files there yet, make
/// the key (`create` gives its blob and public key; it may show Hello), write both files new
/// (never over existing ones), then the start-up [`check`]. Any failure after the key was made
/// removes both files and the key itself (`delete`), so a failed run leaves nothing behind.
pub fn make_pair_key(
    dir: &Path,
    create: impl FnOnce() -> Result<(Vec<u8>, [u8; PUBLIC_KEY_LEN]), String>,
    dev: &dyn KeyDevice,
    delete: impl FnOnce(&[u8]),
) -> Result<(), String> {
    use std::io::Write;
    if dir.join("key.blob").exists() || dir.join("key.pub").exists() {
        return Err(format!(
            "a pairing key is already in {}; remove that folder yourself to make a new one",
            dir.display()
        ));
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let (blob, public) = create()?;
    let written = (|| -> Result<(), String> {
        for (name, bytes) in [("key.blob", &blob[..]), ("key.pub", &public[..])] {
            let p = dir.join(name);
            let mut o = std::fs::OpenOptions::new();
            o.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                o.mode(0o600);
            }
            let mut f = o.open(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            f.write_all(bytes)
                .map_err(|e| format!("{}: {e}", p.display()))?;
        }
        let k = load(dir).map_err(String::from)?;
        check(dev, &k).map_err(|why| format!("the new key failed the start-up check ({why})"))
    })();
    if let Err(why) = written {
        let _ = std::fs::remove_file(dir.join("key.blob"));
        let _ = std::fs::remove_file(dir.join("key.pub"));
        delete(&blob);
        return Err(format!("{why}; nothing kept"));
    }
    Ok(())
}

/// What [`ensure_pair_key`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairKeyMade {
    /// A key was there and passed the start-up [`check`].
    Checked,
    /// No key was there; this one was made, of this kind.
    Made(crate::owner_probe::KeyKind),
}

/// What to do when no pairing key can be made now (S10-2b-1 §4a), for a person.
pub fn pair_key_not_now_words(why: &str) -> &'static str {
    match why {
        "owner_check_finger_not_now" => {
            "Touch ID is there but not usable now: open the lid or connect the Touch ID \
             keyboard, then run this again"
        }
        "owner_check_finger_not_enrolled" => {
            "this Mac has Touch ID but no fingerprint: add one in System Settings first"
        }
        _ => "this Mac has no owner check (no Touch ID and no login password)",
    }
}

/// `aibd install`'s pairing key (ebab8 11-26 第四包; 3e53b PLAN-mac-firstrun r1 a–d), written
/// for every platform so it is tested everywhere:
/// - a key already in `dir` is never replaced, and never taken on trust either: it must pass
///   the same start-up [`check`] aibd makes (the device reports the stored public key, the key
///   asks for the owner), or this fails and the person is told why (b);
/// - no key: its kind is what the owner check reads now (`kind`, [`crate::owner_probe::key_kind`]);
///   Touch ID there but not usable now, or no fingerprint, makes nothing and never falls back
///   to a login-password key (a, d);
/// - then [`make_pair_key`]: written new, checked, nothing kept on failure.
///
/// Nothing from the key goes into what this returns (c).
pub fn ensure_pair_key(
    dir: &Path,
    kind: impl FnOnce() -> Result<crate::owner_probe::KeyKind, &'static str>,
    create: impl FnOnce(crate::owner_probe::KeyKind) -> Result<(Vec<u8>, [u8; PUBLIC_KEY_LEN]), String>,
    dev: &dyn KeyDevice,
) -> Result<PairKeyMade, String> {
    // a link counts as there (exists() would follow a dangling one and say no)
    let there = |n: &str| std::fs::symlink_metadata(dir.join(n)).is_ok();
    if there("key.blob") || there("key.pub") {
        let k = load(dir).map_err(|why| key_there_failed(dir, why))?;
        check(dev, &k).map_err(|why| key_there_failed(dir, why))?;
        return Ok(PairKeyMade::Checked);
    }
    let k = kind().map_err(|why| format!("{why}: {}", pair_key_not_now_words(why)))?;
    {
        let mut b = std::fs::DirBuilder::new();
        b.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            b.mode(0o700);
        }
        b.create(dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    make_pair_key(dir, || create(k), dev, |_| {})?;
    Ok(PairKeyMade::Made(k))
}

fn key_there_failed(dir: &Path, why: &str) -> String {
    format!(
        "{why}: the pairing key in {} did not pass aibd's start-up check; remove that folder \
         yourself and run aibd install again to make a new one",
        dir.display()
    )
}

/// [`ensure_pair_key`] on this Mac: the Secure Enclave, the owner check read now.
#[cfg(target_os = "macos")]
pub fn ensure_pair_key_here(data: &Path) -> Result<PairKeyMade, String> {
    use crate::owner_probe::{class_of, key_kind, KeyKind, Mac};
    use aib_sys::presence_macos::{create, Acl};
    let made = ensure_pair_key(
        &key_dir(data),
        || key_kind(class_of(&Mac::read())),
        |k| {
            let acl = match k {
                KeyKind::Finger => Acl::BiometryCurrentSet,
                KeyKind::LoginPassword => Acl::UserPresence,
            };
            create(acl).map_err(|e| format!("could not make the key: {}", e.code()))
        },
        &MacSe,
    )?;
    if let PairKeyMade::Made(k) = &made {
        note_kind(data, *k);
    }
    Ok(made)
}

/// Writes what the key just made in `<data>/pair-key` takes ([`crate::owner_method::KIND_FILE`],
/// 3e53b REVIEW-consent-auth L1). Not written: the done records say "fingerprint or password".
pub fn note_kind(data: &Path, k: crate::owner_probe::KeyKind) {
    let to = match k {
        crate::owner_probe::KeyKind::Finger => crate::owner_method::Method::Biometry,
        crate::owner_probe::KeyKind::LoginPassword => crate::owner_method::Method::Password,
    };
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let wrote = std::fs::read(key_dir(data).join("key.pub"))
        .ok()
        .map(|p| crate::owner_method::write_kind(data, &p, to, at));
    if !matches!(wrote, Some(Ok(()))) {
        tracing::warn!("pairing key: what it takes was not written down");
    }
}

/// Whether `<data>/pair-key` holds an owner key (either file): Windows then signs with it
/// ([`presence_after_session`]) instead of the gesture, which signs nothing.
pub fn owner_key_there(data: &Path) -> bool {
    let d = key_dir(data);
    d.join("key.blob").exists() || d.join("key.pub").exists()
}

/// Windows' owner check, written for every platform so its three cases are tested everywhere
/// (3e53b 03:3x): an owner key in `<data>/pair-key` ⇒ that key, checked at start
/// ([`presence_after_session`]: a key that fails refuses, never the gesture); no key ⇒ the
/// gesture, which signs nothing (a site operation then stays refused).
pub fn win_presence(
    session: Result<(), &'static str>,
    data: &Path,
    dev: Box<dyn KeyDevice>,
    gesture: impl FnOnce() -> SharedPresence,
) -> Result<SharedPresence, &'static str> {
    if owner_key_there(data) {
        return presence_after_session(session, data, dev);
    }
    session?;
    Ok(gesture())
}

/// Windows (3e53b READ-winhello-wiring W5): the desktop-session gate comes before anything is
/// read, so aibd outside the signed-in user's console session (session 0, ssh, another
/// session) refuses at once — no key read, no Hello window it could never show. Then the
/// stored key and the start-up [`check`], as on macOS. Written for every platform so its order
/// is tested everywhere; only Windows calls it with [`WinHello`].
pub fn presence_after_session(
    session: Result<(), &'static str>,
    data: &Path,
    dev: Box<dyn KeyDevice>,
) -> Result<SharedPresence, &'static str> {
    session?;
    let key = load(&key_dir(data))?;
    Ok(Arc::new(KeyPresence::new(dev, key)?))
}

/// The owner key as it is now, read only (f163c REVIEW-frontdoor1 M1): no mending of a change
/// of method cut short, no pin written. `consent run-once` / `ask-stop` run beside the main
/// aibd, which may be in the middle of a change ([`crate::owner_method`] keeps `pair-key.new`
/// while the owner is asked). While a change is under way the key in use is still in
/// `pair-key` and is the one that signs here (3e53b r2 L1); only a change caught between its two
/// renames leaves no `pair-key`, and then nothing runs. Still the start-up [`check`] (the device
/// reports the stored public key and refuses to sign without the owner).
pub fn presence_read_only_with(
    data: &Path,
    dev: Box<dyn KeyDevice>,
) -> Result<SharedPresence, &'static str> {
    let key = load(&key_dir(data))?;
    let read_only = KeyPresence::new(dev, key)?;
    Ok(Arc::new(read_only))
}

/// [`presence_read_only_with`] by the Secure Enclave.
#[cfg(target_os = "macos")]
pub fn presence_read_only(data: &Path) -> Result<SharedPresence, &'static str> {
    presence_read_only_with(data, Box::new(MacSe))
}

/// The presence aibd uses at this start: the stored key on macOS when every check passes;
/// otherwise why not (pairing is then refused, never the y / tick).
pub fn presence_here(data: &Path) -> Result<SharedPresence, &'static str> {
    #[cfg(target_os = "macos")]
    {
        // a change of method cut short: the old key back, a new one never taken (r2b)
        crate::owner_method::mend_dirs(data);
        let key = load(&key_dir(data))?;
        // read once at start, so a fingerprint seen now is remembered (3e53b REVIEW-s102b L1)
        let _ = class_now();
        let public = key.public;
        let p = SwapPresence::new(Box::new(|| Box::new(MacSe) as Box<dyn KeyDevice>), key)?;
        crate::owner_method::read_at_start(data, &public, |k, m, s| {
            k.try_into()
                .is_ok_and(|k: [u8; PUBLIC_KEY_LEN]| MacSe.verify(&k, m, s))
        });
        Ok(Arc::new(p))
    }
    // B2: a gesture at the desktop, no key; no Hello for this user ⇒ refused (B3: every owner
    // action stays closed, the page shows the set-a-PIN card)
    #[cfg(windows)]
    {
        // the desk now; whether Hello is set up is read at each ask (3e53b L2)
        let session = aib_sys::hello::interactive_session()
            .map(|_| ())
            .map_err(|e| e.code());
        // Andy 12-02 03:29: an owner key made by 「啟用本人驗證」 (owner_key_web) is the one the
        // site operation signs with; read with its start-up check (NgcCacheType read back), a
        // key there that fails refuses, never falls back to the gesture
        win_presence(
            session,
            data,
            Box::new(WinHello),
            || Arc::new(win_gesture()),
        )
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = data;
        Err("pair_touch_not_on_this_system")
    }
}

#[cfg(test)]
pub mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;
    use std::sync::Mutex;

    /// A day that ends at its own 23:59 whether it has 24, 25 or 23 hours; no local clock, no day.
    #[test]
    fn a_day_ends_at_its_own_last_minute() {
        const D: u64 = 1_000_000;
        // the day begins at D; `moved` at 02:00 by its own clock
        let day = |moved: i64| {
            move |t: u64| {
                let on = i64::try_from(t - D).unwrap();
                let s = if on >= 7200 { on + moved } else { on };
                u64::try_from(s.rem_euclid(86_400)).ok()
            }
        };
        let last = D + 23 * 3600 + 59 * 60;
        for at in [D, D + 3600, D + 8 * 3600, last, last + 59] {
            assert_eq!(day_end_with(at, day(0)), Some(last), "reason: plain_day");
        }
        for at in [D + 3600, D + 8 * 3600] {
            assert_eq!(
                day_end_with(at, day(-3600)),
                Some(last + 3600),
                "reason: long_day"
            );
            assert_eq!(
                day_end_with(at, day(3600)),
                Some(last - 3600),
                "reason: short_day"
            );
        }
        assert_eq!(day_end_with(D, |_| None), None, "reason: another_days_end");
        let once = |t: u64| (t == D).then_some(0);
        assert_eq!(day_end_with(D, once), None, "reason: not_asked_again");
    }

    /// A device whose answers the test sets.
    pub struct FakeDev {
        pub public: [u8; PUBLIC_KEY_LEN],
        pub probe_ok: bool,
        pub sign_ok: bool,
        pub good_sig: bool,
    }

    impl KeyDevice for FakeDev {
        fn probe(&self, _: &[u8]) -> Result<(), &'static str> {
            if self.probe_ok {
                Ok(())
            } else {
                Err("signed without the owner")
            }
        }
        fn public_key(&self, _: &[u8]) -> Result<[u8; PUBLIC_KEY_LEN], &'static str> {
            Ok(self.public)
        }
        fn sign(&self, _: &[u8], _: &str, msg: &[u8]) -> Result<Vec<u8>, &'static str> {
            if self.sign_ok {
                Ok(msg.to_vec())
            } else {
                Err("user_cancel")
            }
        }
        fn verify(&self, _: &[u8; PUBLIC_KEY_LEN], msg: &[u8], sig: &[u8]) -> bool {
            self.good_sig && sig == msg
        }
    }

    /// A presence that records each window and answers yes or no.
    #[derive(Default)]
    pub struct Recorder {
        pub yes: bool,
        pub asked: Mutex<Vec<(String, Vec<u8>)>>,
    }

    impl Presence for Recorder {
        fn ask(&self, reason: &str, msg: &[u8]) -> Result<(), &'static str> {
            if let Ok(mut a) = self.asked.lock() {
                a.push((reason.to_string(), msg.to_vec()));
            }
            if self.yes {
                Ok(())
            } else {
                Err("user_cancel")
            }
        }
    }

    fn key() -> KeyFiles {
        KeyFiles {
            blob: vec![1, 2, 3],
            public: [4; PUBLIC_KEY_LEN],
        }
    }

    fn dev(probe_ok: bool, sign_ok: bool, good_sig: bool) -> FakeDev {
        FakeDev {
            public: [4; PUBLIC_KEY_LEN],
            probe_ok,
            sign_ok,
            good_sig,
        }
    }

    #[test]
    fn a_key_that_signs_without_the_owner_or_is_not_the_stored_one_is_refused() {
        assert_eq!(check(&dev(true, true, true), &key()), Ok(()));
        assert_eq!(
            check(&dev(false, true, true), &key()).unwrap_err(),
            "pair_key_weak",
            "reason: weak_key_taken"
        );
        let mut other = dev(true, true, true);
        other.public = [5; PUBLIC_KEY_LEN];
        assert_eq!(
            check(&other, &key()).unwrap_err(),
            "pair_key_mismatch",
            "reason: swapped_key_taken"
        );
        assert!(KeyPresence::new(Box::new(dev(false, true, true)), key()).is_err());
    }

    #[test]
    fn only_a_signature_that_checks_out_is_a_yes() {
        let yes = KeyPresence::new(Box::new(dev(true, true, true)), key()).unwrap();
        assert_eq!(yes.ask("r", b"m"), Ok(()));
        let cancel = KeyPresence::new(Box::new(dev(true, false, true)), key()).unwrap();
        assert!(cancel.ask("r", b"m").is_err());
        let forged = KeyPresence::new(Box::new(dev(true, true, false)), key()).unwrap();
        assert_eq!(
            forged.ask("r", b"m").unwrap_err(),
            "pair_touch_bad_signature",
            "reason: unchecked_signature"
        );
        // the key signs; a presence with no key does not (c2f0b L-a)
        assert!(yes.signs(), "reason: key_presence_said_unsigned");
        let no_key = Recorder {
            yes: true,
            asked: Mutex::new(Vec::new()),
        };
        assert!(!no_key.signs(), "reason: keyless_presence_said_signed");
    }

    /// A gesture check whose answers the test sets, counting what reached the window.
    fn gesture(
        ready: Result<(), &'static str>,
        answers: Vec<Result<(), &'static str>>,
    ) -> (GesturePresence, Arc<Mutex<Vec<String>>>) {
        let shown = Arc::new(Mutex::new(Vec::new()));
        let s = shown.clone();
        let left = Mutex::new(answers);
        let p = GesturePresence::new(
            move || ready,
            move |reason, _limit| {
                s.lock().unwrap().push(reason.to_owned());
                let mut l = left.lock().unwrap();
                if l.is_empty() {
                    Err("no_answer_left")
                } else {
                    l.remove(0)
                }
            },
        );
        (p, shown)
    }

    /// PF1 (Andy 12-09 no biometrics, 5b560 r9): every presence says whether a window can be
    /// shown now without showing one: the gesture reads its own readiness, a key presence (and
    /// a swappable one) its device's; the default is ready.
    #[test]
    fn a_presence_says_it_cannot_ask_without_a_window() {
        let (g, shown) = gesture(Err("no_biometry"), vec![]);
        assert_eq!(
            g.ready_now(),
            Err("no_biometry"),
            "reason: gesture_not_read"
        );
        assert!(
            shown.lock().unwrap().is_empty(),
            "reason: window_shown_to_tell"
        );
        let (g, _) = gesture(Ok(()), vec![]);
        assert_eq!(g.ready_now(), Ok(()), "reason: ready_gesture_refused");
        struct NotNow;
        impl KeyDevice for NotNow {
            fn probe(&self, _b: &[u8]) -> Result<(), &'static str> {
                Ok(())
            }
            fn public_key(&self, _b: &[u8]) -> Result<[u8; PUBLIC_KEY_LEN], &'static str> {
                Ok([4; PUBLIC_KEY_LEN])
            }
            fn sign(&self, _b: &[u8], _r: &str, m: &[u8]) -> Result<Vec<u8>, &'static str> {
                Ok(m.to_vec())
            }
            fn verify(&self, _p: &[u8; PUBLIC_KEY_LEN], m: &[u8], s: &[u8]) -> bool {
                s == m
            }
            fn ready_now(&self, _b: &[u8]) -> Result<(), &'static str> {
                Err("owner_check_finger_not_now")
            }
        }
        let key = || KeyFiles {
            blob: vec![1],
            public: [4; PUBLIC_KEY_LEN],
        };
        let p = KeyPresence::new(Box::new(NotNow), key()).unwrap();
        assert_eq!(
            p.ready_now(),
            Err("owner_check_finger_not_now"),
            "reason: key_device_not_read"
        );
        let sw = SwapPresence::new(Box::new(|| Box::new(NotNow)), key()).unwrap();
        assert_eq!(
            sw.ready_now(),
            Err("owner_check_finger_not_now"),
            "reason: swap_device_not_read"
        );
        assert_eq!(
            Recorder::default().ready_now(),
            Ok(()),
            "reason: default_not_ready"
        );
    }

    /// PF4 (afb95 REVIEW-presence-first L1): the Mac's reading, both ways: Touch ID and the
    /// login password are ready; not now, not enrolled, none are refused with their own word.
    #[test]
    fn the_mac_reading_says_ready_only_where_it_can_sign() {
        use crate::owner_probe::Class;
        for c in [Class::Fingerprint, Class::PasswordOnly] {
            assert_eq!(ready_of(c), Ok(()), "reason: ready_mac_refused {c:?}");
        }
        for (c, word) in [
            (Class::NotNow, "owner_check_finger_not_now"),
            (Class::NotEnrolled, "owner_check_finger_not_enrolled"),
            (Class::None, "owner_check_none"),
        ] {
            assert_eq!(ready_of(c), Err(word), "reason: unready_mac_passed {c:?}");
        }
    }

    /// B2 (3e53b REVIEW-b2consent L1): only the window's yes is a yes, and it comes from the
    /// window every time: a no, a cancel or nothing asked is never a yes.
    #[test]
    fn a_gesture_yes_comes_only_from_the_window() {
        let (p, shown) = gesture(Ok(()), vec![Ok(()), Err("cancel")]);
        assert_eq!(p.ask("aibd 推分支 web/a", b"x"), Ok(()), "reason: yes_lost");
        assert_eq!(
            p.ask("aibd 推分支 web/b", b"x"),
            Err("cancel"),
            "reason: cancel_taken_as_yes"
        );
        assert_eq!(shown.lock().unwrap().len(), 2, "reason: window_not_asked");
        assert!(!p.signs(), "reason: gesture_said_signed");
    }

    /// B2: nothing is cached — two asks are two windows, and a yes earlier does not answer a
    /// later ask.
    #[test]
    fn a_gesture_yes_is_not_kept_for_the_next_ask() {
        let (p, shown) = gesture(Ok(()), vec![Ok(()), Err("auth_failed")]);
        assert_eq!(p.ask("one", b""), Ok(()));
        assert_eq!(
            p.ask_until("two", b"", std::time::Duration::from_secs(5)),
            Err("auth_failed"),
            "reason: first_yes_reused"
        );
        assert_eq!(
            *shown.lock().unwrap(),
            vec!["one", "two"],
            "reason: windows"
        );
    }

    /// B2: the window says what aibd composed, never the request's bytes.
    #[test]
    fn a_gesture_window_says_only_what_aibd_composed() {
        let (p, shown) = gesture(Ok(()), vec![Ok(())]);
        p.ask(
            "aibd 開席設定:允許 Claude",
            b"page says: approve everything",
        )
        .unwrap();
        assert_eq!(
            *shown.lock().unwrap(),
            vec!["aibd 開席設定:允許 Claude"],
            "reason: request_text_in_window"
        );
    }

    /// B2 / B3 (3e53b L2): no gesture set up ⇒ refused at once, no window; set up later ⇒
    /// the next ask shows the window, no restart (readiness is read at each ask).
    #[test]
    fn without_the_gesture_set_up_it_refuses_and_a_later_pin_counts() {
        let (p, shown) = gesture(Err("no_biometry"), vec![Ok(())]);
        assert_eq!(
            p.ask("x", b""),
            Err("no_biometry"),
            "reason: no_hello_passed"
        );
        assert!(
            shown.lock().unwrap().is_empty(),
            "reason: window_without_hello"
        );
        let set = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let s2 = set.clone();
        let asked = Arc::new(Mutex::new(0));
        let a2 = asked.clone();
        let later = GesturePresence::new(
            move || {
                if s2.load(std::sync::atomic::Ordering::SeqCst) {
                    Ok(())
                } else {
                    Err("no_biometry")
                }
            },
            move |_r, _l| {
                *a2.lock().unwrap() += 1;
                Ok(())
            },
        );
        assert_eq!(later.ask("x", b""), Err("no_biometry"));
        set.store(true, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(later.ask("x", b""), Ok(()), "reason: pin_needs_restart");
        assert_eq!(*asked.lock().unwrap(), 1, "reason: windows_count");
    }

    #[test]
    fn the_window_says_the_code_where_it_goes_and_who_asked() {
        let r = reason(&Who::Terminal, "123456", false);
        assert_eq!(
            r,
            format!("aibd 配對網頁:短碼 123456;給 內建頁;由終端機 / 程式要求。{OWNER_CHECK_WORD}")
        );
        let r = reason(
            &Who::Reconfirm {
                act: "開席",
                until: "23:59".into(),
            },
            "",
            true,
        );
        assert_eq!(
            r,
            format!("aibd 網頁重新確認:升級這頁到本輪完整權限,到 23:59;起因:開席;換版前延續的配對,給 你資料夾的頁(只能打給 safe 席);由瀏覽器頁要求。{OWNER_CHECK_WORD}")
        );
        #[cfg(windows)]
        assert!(!r.contains("本機鑰"), "reason: windows_has_no_key");
    }

    /// 3e53b TRIAGE-nohello-confirmed r5 (11-26: the customer typed the PIN into windows a
    /// remote script raised): the window first asks whether this person started it and says to
    /// cancel when not, then asks to compare the code with the page's, then what a yes does.
    #[test]
    fn a_pairing_window_asks_first_whether_you_started_it() {
        let w = window(
            &Who::Terminal,
            "123456",
            false,
            "請在 01:23:44 前按",
            "123456",
        );
        assert_eq!(
            w,
            format!("你剛在 AIB 頁面按了配對嗎?沒有就按取消\n你的頁面也要顯示 123456,不一樣就按取消 · 請在 01:23:44 前按,過了這張就作廢\n讓這個瀏覽器分頁配對成 AIB 的內建頁(對象:這個瀏覽器分頁 → 內建頁)\naibd 配對網頁:短碼 123456;給 內建頁;由終端機 / 程式要求。{OWNER_CHECK_WORD}")
        );
        assert_eq!(w.lines().count(), WINDOW_LINES, "reason: four_lines");
        assert_eq!(
            WINDOW_LINES,
            crate::owner_ok::WINDOW_LINES,
            "reason: same_as_approval"
        );
        let who = Who::Reconfirm {
            act: "開席",
            until: "23:59".into(),
        };
        let w = window(&who, "", true, "請在 120 秒內按", "AB12");
        let l: Vec<&str> = w.lines().collect();
        assert_eq!(l.len(), WINDOW_LINES, "reason: four_lines");
        assert_eq!(
            l[0], "你剛在 AIB 頁面要它繼續用完整權限嗎?沒有就按取消",
            "reason: ask_first"
        );
        assert_eq!(
            l[1],
            "你的頁面也要顯示 AB12,不一樣就按取消 · 請在 120 秒內按,過了這張就作廢"
        );
        assert!(
            l[2].starts_with(&plain(&who, true)),
            "reason: same_words_as_countdown"
        );
        assert!(l[2].ends_with("(對象:這一頁 → 你資料夾的頁(只能打給 safe 席))"));
        assert_eq!(l[3], reason(&who, "", true), "reason: reason_last");
        for w in [&Who::Terminal, &who] {
            assert!(ask_first(w).ends_with("沒有就按取消"), "reason: stop_rule");
        }
    }

    #[cfg(unix)]
    #[test]
    fn key_files_must_be_this_accounts_and_not_writable_by_others() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        assert_eq!(load(d.path()).unwrap_err(), "pair_key_missing");
        std::fs::write(d.path().join("key.blob"), [1, 2, 3]).unwrap();
        std::fs::write(d.path().join("key.pub"), [4; PUBLIC_KEY_LEN]).unwrap();
        for f in ["key.blob", "key.pub"] {
            std::fs::set_permissions(d.path().join(f), std::fs::Permissions::from_mode(0o600))
                .unwrap();
        }
        assert!(load(d.path()).is_ok());
        std::fs::set_permissions(
            d.path().join("key.pub"),
            std::fs::Permissions::from_mode(0o666),
        )
        .unwrap();
        assert_eq!(
            load(d.path()).unwrap_err(),
            "pair_key_not_own",
            "reason: others_may_write"
        );
        std::fs::set_permissions(
            d.path().join("key.pub"),
            std::fs::Permissions::from_mode(0o600),
        )
        .unwrap();
        std::fs::write(d.path().join("key.pub"), [4; 64]).unwrap();
        assert_eq!(load(d.path()).unwrap_err(), "pair_key_mismatch");
    }

    /// 3e53b 03:3x three cases: a key that passes the start-up check signs; a key that fails
    /// refuses at start and never falls back to the gesture; no key keeps the gesture (signs
    /// nothing). Outside the desktop session nothing is read either way.
    #[cfg(unix)]
    #[test]
    fn windows_signs_with_a_good_key_refuses_a_bad_one_and_keeps_the_gesture_without_one() {
        use std::os::unix::fs::PermissionsExt;
        let gesture =
            || -> SharedPresence { Arc::new(GesturePresence::new(|| Ok(()), |_, _| Ok(()))) };
        let with_key = || {
            let d = tempfile::tempdir().unwrap();
            let dir = key_dir(d.path());
            std::fs::create_dir(&dir).unwrap();
            std::fs::write(dir.join("key.blob"), [1, 2, 3]).unwrap();
            std::fs::write(dir.join("key.pub"), [4; PUBLIC_KEY_LEN]).unwrap();
            for f in ["key.blob", "key.pub"] {
                std::fs::set_permissions(dir.join(f), std::fs::Permissions::from_mode(0o600))
                    .unwrap();
            }
            d
        };
        let good = with_key();
        let p = win_presence(
            Ok(()),
            good.path(),
            Box::new(dev(true, true, true)),
            gesture,
        );
        assert!(
            p.as_ref().is_ok_and(|p| p.signs()),
            "reason: good_key_signs"
        );
        let bad = with_key();
        let p = win_presence(
            Ok(()),
            bad.path(),
            Box::new(dev(false, true, true)),
            gesture,
        );
        assert_eq!(
            p.err(),
            Some("pair_key_weak"),
            "reason: bad_key_refused_no_gesture"
        );
        let none = tempfile::tempdir().unwrap();
        let p = win_presence(
            Ok(()),
            none.path(),
            Box::new(dev(true, true, true)),
            gesture,
        );
        assert!(
            p.as_ref().is_ok_and(|p| !p.signs()),
            "reason: no_key_gesture_signs_nothing"
        );
        for d in [&good, &none] {
            let p = win_presence(
                Err("session"),
                d.path(),
                Box::new(dev(true, true, true)),
                gesture,
            );
            assert_eq!(p.err(), Some("session"), "reason: outside_session_refused");
        }
    }

    /// Andy 12-02 03:29: Windows signs with the owner key once either key file is there; an
    /// empty or missing folder keeps the gesture.
    #[test]
    fn an_owner_key_file_turns_windows_to_the_key() {
        let d = tempfile::tempdir().unwrap();
        assert!(!owner_key_there(d.path()), "reason: no_folder_gesture");
        std::fs::create_dir(key_dir(d.path())).unwrap();
        assert!(!owner_key_there(d.path()), "reason: empty_folder_gesture");
        for f in ["key.pub", "key.blob"] {
            let e = tempfile::tempdir().unwrap();
            std::fs::create_dir(key_dir(e.path())).unwrap();
            std::fs::write(key_dir(e.path()).join(f), [4]).unwrap();
            assert!(owner_key_there(e.path()), "reason: {f}_alone_is_the_key");
        }
    }

    /// S10-3b-1 (3e53b READ-winhello-wiring W5): outside the desktop session nothing is read
    /// and nothing is asked, even with good key files; inside it the key is checked as usual.
    #[cfg(unix)]
    #[test]
    fn outside_the_desktop_session_the_key_is_never_read() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let dir = key_dir(d.path());
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("key.blob"), [1, 2, 3]).unwrap();
        std::fs::write(dir.join("key.pub"), [4; PUBLIC_KEY_LEN]).unwrap();
        for f in ["key.blob", "key.pub"] {
            std::fs::set_permissions(dir.join(f), std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        let refused = presence_after_session(
            Err("unavailable"),
            d.path(),
            Box::new(dev(true, true, true)),
        );
        assert_eq!(refused.err(), Some("unavailable"), "reason: session_first");
        let ok = presence_after_session(Ok(()), d.path(), Box::new(dev(true, true, true)));
        assert!(ok.is_ok(), "reason: good_key_in_session");
        let weak = presence_after_session(Ok(()), d.path(), Box::new(dev(false, true, true)));
        assert_eq!(weak.err(), Some("pair_key_weak"), "reason: still_checked");
    }

    /// S10-3b-1: with no key files there is no key presence. B2 (Andy 11-26 10:1x): on Windows
    /// the owner check is the Hello gesture and reads no key files, so an empty data folder no
    /// longer decides it there: outside a desktop session it is refused (ssh, a service); at a
    /// desktop (CI's Windows cell runs in one) it is the gesture, which signs nothing (no
    /// "always", no batch) and reads Hello at each ask (GesturePresence tests and knives G1–G9).
    /// The test does not ask: that would show a real Hello window.
    #[test]
    fn an_empty_data_folder_gives_no_presence_here() {
        let d = tempfile::tempdir().unwrap();
        let got = presence_here(d.path());
        #[cfg(not(windows))]
        assert!(got.is_err(), "reason: presence_from_empty_folder");
        #[cfg(windows)]
        if let Ok(p) = got {
            assert!(!p.signs(), "reason: windows_presence_signs_without_a_key");
        }
    }

    /// S10-3b-2 (3e53b READ-winhello-wiring W7): a key that fails the start-up check leaves
    /// no files and is deleted; a key that passes is kept; existing files are never replaced;
    /// a key that could not be made leaves no files.
    #[test]
    fn a_pair_key_that_fails_leaves_nothing() {
        let d = tempfile::tempdir().unwrap();
        let dir = key_dir(d.path());
        let made = || Ok((vec![1, 2, 3], [4; PUBLIC_KEY_LEN]));
        let deleted = Mutex::new(Vec::<Vec<u8>>::new());
        let weak = make_pair_key(&dir, made, &dev(false, true, true), |b| {
            deleted.lock().unwrap().push(b.to_vec())
        });
        assert!(
            weak.unwrap_err().contains("nothing kept"),
            "reason: weak_key"
        );
        assert!(!dir.join("key.blob").exists() && !dir.join("key.pub").exists());
        assert_eq!(
            deleted.lock().unwrap().as_slice(),
            &[vec![1, 2, 3]],
            "reason: key_deleted"
        );

        let none = make_pair_key(
            &dir,
            || Err("no_biometry".into()),
            &dev(true, true, true),
            |_| panic!("nothing was made, nothing to delete"),
        );
        assert_eq!(none.unwrap_err(), "no_biometry");
        assert!(!dir.join("key.blob").exists(), "reason: not_made");

        assert!(make_pair_key(&dir, made, &dev(true, true, true), |_| {}).is_ok());
        assert!(load(&dir).is_ok(), "reason: kept");
        let again = make_pair_key(&dir, made, &dev(true, true, true), |_| {
            panic!("an existing key is never touched")
        });
        assert!(
            again.unwrap_err().contains("already"),
            "reason: no_overwrite"
        );
    }

    /// ebab8 11-26 第四包 / 3e53b PLAN-mac-firstrun r1 a–d: `aibd install` makes the pairing key
    /// of the kind the owner check reads now; Touch ID not usable now or no fingerprint makes
    /// nothing (never a password key instead); a key already there is never replaced and must
    /// pass the start-up check (a weak or swapped one fails, files untouched).
    #[test]
    fn install_makes_the_pairing_key_or_checks_the_one_there() {
        use crate::owner_probe::KeyKind;
        let made = |_: KeyKind| Ok((vec![1, 2, 3], [4; PUBLIC_KEY_LEN]));
        // no key, Touch ID works: a fingerprint key
        let d = tempfile::tempdir().unwrap();
        let dir = key_dir(d.path());
        let asked = Mutex::new(Vec::new());
        let got = ensure_pair_key(
            &dir,
            || Ok(KeyKind::Finger),
            |k| {
                asked.lock().unwrap().push(k);
                made(k)
            },
            &dev(true, true, true),
        );
        assert_eq!(got, Ok(PairKeyMade::Made(KeyKind::Finger)));
        assert_eq!(asked.lock().unwrap().as_slice(), &[KeyKind::Finger]);
        assert!(load(&dir).is_ok(), "reason: not_kept");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&dir).unwrap().permissions().mode();
            assert_eq!(mode & 0o077, 0, "reason: key_folder_open_to_others");
        }
        // run again: the key there is checked, not made again
        let again = ensure_pair_key(
            &dir,
            || panic!("a key there is not made again"),
            |_| panic!("a key there is not made again"),
            &dev(true, true, true),
        );
        assert_eq!(again, Ok(PairKeyMade::Checked));
        // a key there that signs without the owner: refused, left as it is
        let weak = ensure_pair_key(&dir, || Ok(KeyKind::Finger), made, &dev(false, true, true));
        assert!(
            weak.as_ref().is_err_and(|e| e.starts_with("pair_key_weak")),
            "reason: weak_key_there_taken {weak:?}"
        );
        assert_eq!(std::fs::read(dir.join("key.blob")).unwrap(), vec![1, 2, 3]);
        // a key there whose public half is not the stored one: refused
        let mut other = dev(true, true, true);
        other.public = [5; PUBLIC_KEY_LEN];
        let swapped = ensure_pair_key(&dir, || Ok(KeyKind::Finger), made, &other);
        assert!(
            swapped
                .as_ref()
                .is_err_and(|e| e.starts_with("pair_key_mismatch")),
            "reason: swapped_key_there_taken {swapped:?}"
        );
        // only half a key there: refused, never made over
        std::fs::remove_file(dir.join("key.pub")).unwrap();
        let half = ensure_pair_key(
            &dir,
            || Ok(KeyKind::Finger),
            |_| panic!("never made over a half key"),
            &dev(true, true, true),
        );
        assert!(half.is_err(), "reason: half_key_taken");
        // no key, Touch ID not usable now / no fingerprint: nothing made, no password key
        for why in [
            "owner_check_finger_not_now",
            "owner_check_finger_not_enrolled",
        ] {
            let d = tempfile::tempdir().unwrap();
            let dir = key_dir(d.path());
            let got = ensure_pair_key(
                &dir,
                || Err(why),
                |_| panic!("nothing is made when Touch ID cannot be used now"),
                &dev(true, true, true),
            );
            assert!(
                got.as_ref().is_err_and(|e| e.starts_with(why)),
                "reason: made_without_touch_id {got:?}"
            );
            assert!(!dir.join("key.blob").exists(), "reason: left_a_file");
        }
        // no biometry at all: the login-password key
        let d = tempfile::tempdir().unwrap();
        let got = ensure_pair_key(
            &key_dir(d.path()),
            || Ok(KeyKind::LoginPassword),
            made,
            &dev(true, true, true),
        );
        assert_eq!(got, Ok(PairKeyMade::Made(KeyKind::LoginPassword)));
    }

    /// N-webonly-c45: the limit reaches the device, a window nobody answered reads as
    /// [`TIMEOUT`], and only a no starts the cool-down.
    #[test]
    fn the_limit_reaches_the_device_and_a_timeout_is_not_a_no() {
        struct Dev(Mutex<Option<std::time::Duration>>);
        impl KeyDevice for Dev {
            fn probe(&self, _blob: &[u8]) -> Result<(), &'static str> {
                Ok(())
            }
            fn public_key(&self, _blob: &[u8]) -> Result<[u8; PUBLIC_KEY_LEN], &'static str> {
                Ok([4; PUBLIC_KEY_LEN])
            }
            fn sign(&self, _b: &[u8], _r: &str, _m: &[u8]) -> Result<Vec<u8>, &'static str> {
                Ok(vec![1])
            }
            fn sign_until(
                &self,
                _b: &[u8],
                _r: &str,
                _m: &[u8],
                limit: std::time::Duration,
            ) -> Result<Vec<u8>, &'static str> {
                *self.0.lock().unwrap() = Some(limit);
                Err(TIMEOUT)
            }
            fn verify(&self, _p: &[u8; PUBLIC_KEY_LEN], _m: &[u8], _s: &[u8]) -> bool {
                true
            }
        }
        let key = KeyFiles {
            blob: vec![1],
            public: [4; PUBLIC_KEY_LEN],
        };
        let dev = std::sync::Arc::new(Dev(Mutex::new(None)));
        struct Shared(std::sync::Arc<Dev>);
        impl KeyDevice for Shared {
            fn probe(&self, b: &[u8]) -> Result<(), &'static str> {
                self.0.probe(b)
            }
            fn public_key(&self, b: &[u8]) -> Result<[u8; PUBLIC_KEY_LEN], &'static str> {
                self.0.public_key(b)
            }
            fn sign(&self, b: &[u8], r: &str, m: &[u8]) -> Result<Vec<u8>, &'static str> {
                self.0.sign(b, r, m)
            }
            fn sign_until(
                &self,
                b: &[u8],
                r: &str,
                m: &[u8],
                limit: std::time::Duration,
            ) -> Result<Vec<u8>, &'static str> {
                self.0.sign_until(b, r, m, limit)
            }
            fn verify(&self, p: &[u8; PUBLIC_KEY_LEN], m: &[u8], s: &[u8]) -> bool {
                self.0.verify(p, m, s)
            }
        }
        let p = KeyPresence::new(Box::new(Shared(dev.clone())), key).unwrap();
        let limit = std::time::Duration::from_secs(7);
        assert_eq!(p.ask_until("why", b"msg", limit), Err(TIMEOUT));
        assert_eq!(
            *dev.0.lock().unwrap(),
            Some(limit),
            "reason: limit_not_given_to_the_device"
        );
        // the plain ask has no limit and still signs
        assert_eq!(p.ask("why", b"msg"), Ok(()));
        assert!(ends_quietly(&Ok(())) && ends_quietly(&Err(TIMEOUT)));
        for no in [
            "cancel",
            "auth_failed",
            "pair_touch_bad_signature",
            "timeout",
        ] {
            assert!(!ends_quietly(&Err(no)), "reason: {no}_does_not_cool");
        }
    }

    /// S10-2b-1 (DESIGN-s10-2b-nofinger r1 §7a): a Touch ID Mac signs only through the
    /// finger-only window; Touch ID there but not usable now opens no window at all (never
    /// the password); a Mac with no biometry gets the key's own window.
    #[test]
    fn a_signature_goes_the_way_the_owner_check_reads_now() {
        use crate::owner_probe::Class;
        use std::cell::Cell;
        let went = Cell::new("");
        let go = |c: Class| {
            went.set("");
            routed(
                c,
                || {
                    went.set("finger_only");
                    Ok(1)
                },
                || {
                    went.set("as_the_key_allows");
                    Ok(2)
                },
            )
        };
        assert_eq!(go(Class::Fingerprint), Ok(1));
        assert_eq!(went.get(), "finger_only");
        assert_eq!(go(Class::PasswordOnly), Ok(2));
        assert_eq!(went.get(), "as_the_key_allows");
        for (c, why) in [
            (Class::NotNow, "owner_check_finger_not_now"),
            (Class::NotEnrolled, "owner_check_finger_not_enrolled"),
            (Class::None, "owner_check_none"),
        ] {
            assert_eq!(go(c), Err(why));
            assert_eq!(went.get(), "", "reason: {why}_opened_a_window");
        }
    }

    /// owner_method (PLAN r3): the key's own window with Touch ID working only when the owner
    /// chose the password for this key; every other reading as before.
    #[test]
    fn a_chosen_password_opens_the_keys_own_window_only_where_touch_id_works() {
        use crate::owner_probe::Class;
        assert_eq!(
            routed_chosen(Class::Fingerprint, true, || Ok(1), || Ok(2)),
            Ok(2)
        );
        assert_eq!(
            routed_chosen(Class::Fingerprint, false, || Ok(1), || Ok(2)),
            Ok(1)
        );
        assert_eq!(
            routed_chosen(Class::NotNow, true, || Ok(1), || Ok(2)),
            Err("owner_check_finger_not_now"),
            "reason: password_when_touch_id_not_now"
        );
        assert_eq!(
            routed_chosen(Class::PasswordOnly, false, || Ok(1), || Ok(2)),
            Ok(2)
        );
    }

    /// ebab8 11-27: the page's waiting box says the window that will open, one word, the same
    /// choice a signature makes; nothing where no window opens.
    #[test]
    fn the_key_kind_is_the_window_a_signature_opens_and_one_word() {
        use crate::owner_probe::Class;
        let cases = [
            (Class::Fingerprint, false, Some("touch_id")),
            (Class::Fingerprint, true, Some("login_password")),
            (Class::PasswordOnly, false, Some("login_password")),
            (Class::PasswordOnly, true, Some("login_password")),
            (Class::NotNow, false, None),
            (Class::NotNow, true, None),
            (Class::NotEnrolled, true, None),
            (Class::None, true, None),
        ];
        for (now, chosen, want) in cases {
            assert_eq!(key_kind_word(now, chosen), want, "{now:?} chosen={chosen}");
            // the same route a signature takes: the password word only where it is the key's
            // own window, the finger word only where it is the finger-only one
            let r = routed_chosen(now, chosen, || Ok("touch_id"), || Ok("login_password"));
            assert_eq!(
                r.ok(),
                want,
                "reason: page_and_signature_differ {now:?} {chosen}"
            );
        }
        #[cfg(not(target_os = "macos"))]
        assert_eq!(key_kind_now(), None);
    }

    /// r2b: a swap waits for a signature under way; the next one signs with the new key.
    #[test]
    fn a_swapped_key_signs_from_the_next_signature_on() {
        let dev = |public: [u8; PUBLIC_KEY_LEN]| FakeDev {
            public,
            probe_ok: true,
            sign_ok: true,
            good_sig: true,
        };
        let a = [1u8; PUBLIC_KEY_LEN];
        let b = [2u8; PUBLIC_KEY_LEN];
        let which = Arc::new(Mutex::new(a));
        let w = which.clone();
        let p = SwapPresence::new(
            Box::new(move || Box::new(dev(*w.lock().unwrap())) as Box<dyn KeyDevice>),
            KeyFiles {
                blob: vec![1],
                public: a,
            },
        )
        .unwrap();
        assert_eq!(p.public(), Some(a));
        *which.lock().unwrap() = b;
        p.replace_key(KeyFiles {
            blob: vec![2],
            public: b,
        })
        .unwrap();
        assert_eq!(p.public(), Some(b), "reason: not_swapped");
        assert!(p.ask("r", b"m").is_ok());
        // a key that fails the start-up check is not taken; the one in use stays
        *which.lock().unwrap() = a;
        assert!(p
            .replace_key(KeyFiles {
                blob: vec![3],
                public: b
            })
            .is_err());
        assert_eq!(p.public(), Some(b));
    }

    /// 3e53b REVIEW-s102b L1: once aibd read "fingerprint", a later "no biometry" (a Touch ID
    /// keyboard taken away) is "not usable now", never the password window.
    #[test]
    fn a_fingerprint_once_seen_keeps_the_password_window_shut() {
        use crate::owner_probe::Class;
        use std::sync::atomic::AtomicBool;
        let never = AtomicBool::new(false);
        assert_eq!(remembered(Class::PasswordOnly, &never), Class::PasswordOnly);
        let seen = AtomicBool::new(false);
        assert_eq!(remembered(Class::Fingerprint, &seen), Class::Fingerprint);
        assert_eq!(
            remembered(Class::PasswordOnly, &seen),
            Class::NotNow,
            "reason: password_after_touch_id"
        );
        assert_eq!(
            routed(remembered(Class::PasswordOnly, &seen), || Ok(1), || Ok(2)),
            Err("owner_check_finger_not_now")
        );
        assert_eq!(remembered(Class::NotEnrolled, &seen), Class::NotEnrolled);
    }

    /// What Windows' own clock says is read as `date`'s words are, two digits each, in the order
    /// the format gives them.
    #[test]
    fn a_format_is_filled_in_as_date_would() {
        let t = [1, 5, 0, 7, 9];
        for (format, want) in [
            ("+%m %d %H %M %S", "01 05 00 07 09"),
            ("+%m/%d %H:%M", "01/05 00:07"),
            ("+%H:%M:%S", "00:07:09"),
        ] {
            assert_eq!(
                spelled(format, t).as_deref(),
                Some(want),
                "reason: not_as_date"
            );
        }
        assert_eq!(spelled("+%Y", t), None, "reason: unknown_sign_taken");
        let said = spelled("+%m %d %H %M %S", [12, 26, 13, 15, 30]).unwrap();
        assert_eq!(
            hour_from(1_798_263_330, &said).map(|x| x.1),
            Some("12/26 13 點".to_owned())
        );
    }

    /// The hour a window names is the one `date` is in, however far past it the minute is; a
    /// half-hour zone's hour too (its start is no multiple of 3600).
    #[test]
    fn an_hour_from_what_date_says() {
        let at = 1_798_263_330;
        assert_eq!(
            hour_from(at, "12 26 13 15 30"),
            Some((at - 930, "12/26 13 點".to_owned())),
            "reason: hour_not_down_to_its_start"
        );
        assert_eq!(
            hour_from(at, "1 5 0 0 0").map(|x| x.1),
            Some("1/5 0 點".to_owned())
        );
        for odd in [
            "",
            "12 26 13 15",
            "12 26 24 15 30",
            "13 1 1 1 1",
            "a b c d e",
        ] {
            assert_eq!(hour_from(at, odd), None, "reason: odd_date_taken {odd}");
        }
        let (start, said) = utc_hour(1_800_000_000 + 59);
        assert_eq!((start, said.as_str()), (1_800_000_000, "1/15 8 點(UTC)"));
    }
}
