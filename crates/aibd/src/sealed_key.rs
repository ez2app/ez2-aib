//! A customer's own Ez2 host key, encrypted from birth (PLAN-onekey-per-customer-afb95-1212 §1–§3,
//! 5b560 12-12: a new customer's key asks the owner first, no deleting in this version, the old
//! key's in-place encryption is the next version, Windows answers 501 until DPAPI ran for real).
//!
//! - `<data>/trusted/ez2host-<customer>_ed25519`: the OpenSSH private key, **encrypted**
//!   (ssh-keygen's own bcrypt-pbkdf + aes256-ctr); its `.pub` beside it.
//! - `<data>/trusted/ez2host-<customer>.seal`: the passphrase, 32 random bytes as base64url,
//!   sealed by this machine ([`Sealer`]: the Secure Enclave on a Mac, DPAPI on Windows). The
//!   passphrase itself is never on disk, on a command line, in an environment variable or in a log.
//! - ssh and ssh-keygen get the passphrase from `aib-askpass` ([`askpass_answer`]): it reads the
//!   one `.seal` the key path names, unseals it, prints it.
//!
//! What this does and does not stop (§8): a stolen disk or backup gets an encrypted key and a seal
//! only this machine opens. Another program of the same account can ask the sealer too: that is
//! held by the host side (serials, the owner's window), never claimed here.
//!
//! The customer is the one the test code names (its principal), never a word of the page's.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

/// The seal file's version (`v`): 1 is a P-256 ECIES Secure Enclave seal or a DPAPI blob.
pub const SEAL_V: u32 = 1;
/// The comment of a customer's key (the same as the old shared key's).
pub const COMMENT: &str = "aib-ez2host";
/// The passphrase's random bytes before base64url.
pub const PASS_BYTES: usize = 32;
/// The variable naming the seal to use when ssh-keygen's prompt names no key (making a key).
pub const SEAL_ENV: &str = "AIB_ASKPASS_SEAL";
const PREFIX: &str = "ez2host-";
const KEY_SUFFIX: &str = "_ed25519";
const SEAL_SUFFIX: &str = ".seal";
/// The largest seal file read (a P-256 blob and a DPAPI blob are well under 4 KiB).
const SEAL_MAX: u64 = 16 * 1024;
/// ssh asks `Enter passphrase for key '%.100s': ` (OpenSSH 9.9p2, afb95 REVIEW-onekey-full L1): a
/// key path of 100 bytes or more may reach aib-askpass cut. Such a key is never made, never
/// connected with, and a prompt path this long is never answered (never a cut path).
pub const PROMPT_PATH_MAX: usize = 100;

/// Whether ssh shows `key`'s path whole in its prompt (shorter than [`PROMPT_PATH_MAX`] bytes;
/// a path that is not UTF-8 is not shown whole either).
pub fn key_path_fits(key: &Path) -> bool {
    key.to_str().is_some_and(|s| s.len() < PROMPT_PATH_MAX)
}

/// One key made at a time in this aibd (afb95 N1): two approvals of one customer at once would
/// delete each other's seal and files.
static MAKING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A customer as a test code's principal has it: lowercase letters, digits and `-`, 1–32.
pub fn customer_ok(c: &str) -> bool {
    (1..=32).contains(&c.len())
        && c.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// `ez2host-<customer>_ed25519`, the customer's key file name (none for a customer of another
/// shape: never a name made of what was not checked).
pub fn key_name(customer: &str) -> Option<String> {
    customer_ok(customer).then(|| format!("{PREFIX}{customer}{KEY_SUFFIX}"))
}

/// `ez2host-<customer>.seal`.
pub fn seal_name(customer: &str) -> Option<String> {
    customer_ok(customer).then(|| format!("{PREFIX}{customer}{SEAL_SUFFIX}"))
}

/// The customer of a key file name `ez2host-<customer>_ed25519` (none for any other name).
pub fn customer_of_key(name: &str) -> Option<&str> {
    let c = name.strip_prefix(PREFIX)?.strip_suffix(KEY_SUFFIX)?;
    customer_ok(c).then_some(c)
}

fn customer_of_seal(name: &str) -> Option<&str> {
    let c = name.strip_prefix(PREFIX)?.strip_suffix(SEAL_SUFFIX)?;
    customer_ok(c).then_some(c)
}

/// The seal file (`.seal`): JSON, every field a sealer reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SealFile {
    pub v: u32,
    /// `se-p256-ecies-aesgcm` or `dpapi-user`.
    pub alg: String,
    /// The Secure Enclave key's own blob (its reference, not a key that leaves the chip).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub se_blob: Option<String>,
    /// The Secure Enclave key's public half.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub se_pub: Option<String>,
    /// The sealed passphrase, base64.
    pub sealed: String,
}

/// What seals and unseals a passphrase on this machine, without asking the owner (the key is
/// used unattended). Mac: a Secure Enclave key; Windows: DPAPI of this user; tests: a stand-in.
pub trait Sealer {
    /// Seal `secret`: a whole seal file, or the reason.
    fn seal(&self, secret: &[u8]) -> Result<SealFile, &'static str>;
    /// Open a seal file of this sealer's: the secret, or the reason.
    fn unseal(&self, f: &SealFile) -> Result<Zeroizing<Vec<u8>>, &'static str>;
}

/// The ssh-keygen runs a sealed key needs. Each passphrase is asked of aib-askpass, which
/// reads `seal`; nothing of it goes through this trait.
pub trait KeyTool {
    /// Make an encrypted ed25519 pair at `key` (its `.pub` beside it), comment [`COMMENT`].
    fn make(&self, key: &Path, seal: &Path) -> bool;
    /// Whether `key` opens with an empty passphrase (`ssh-keygen -y -P "" -f key`). A key
    /// made encrypted must not: ssh-keygen writes a plain key and answers 0 when askpass
    /// fails (RCPT-site-keys-trials-afb95-1210 B).
    fn opens_plain(&self, key: &Path) -> bool;
    /// The public line `key` gives with its passphrase (`ssh-keygen -y -f key`).
    fn public_of(&self, key: &Path, seal: &Path) -> Option<String>;
}

/// A fresh passphrase: [`PASS_BYTES`] random bytes as base64url, no padding.
pub fn passphrase() -> Result<Zeroizing<String>, &'static str> {
    use base64::Engine;
    let mut raw = Zeroizing::new([0u8; PASS_BYTES]);
    getrandom::fill(raw.as_mut()).map_err(|_| "no_random")?;
    Ok(Zeroizing::new(
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(raw.as_ref()),
    ))
}

/// The paths of a customer's key, its `.pub` and its seal under `trusted`.
pub struct Files {
    pub key: PathBuf,
    pub public: PathBuf,
    pub seal: PathBuf,
}

/// [`Files`] of `customer` (none for a customer of another shape).
pub fn files(trusted: &Path, customer: &str) -> Option<Files> {
    let key = trusted.join(key_name(customer)?);
    let public = trusted.join(format!("{}.pub", key_name(customer)?));
    let seal = trusted.join(seal_name(customer)?);
    Some(Files { key, public, seal })
}

fn there(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok()
}

fn remove_all(f: &Files) {
    for p in [&f.key, &f.public, &f.seal] {
        let _ = std::fs::remove_file(p);
    }
}

/// The type and base64 of a public line (its comment left out).
fn public_words(line: &str) -> Option<(String, String)> {
    let mut w = line.split_whitespace();
    let kind = w.next()?;
    let blob = w.next()?;
    (kind == "ssh-ed25519").then(|| (kind.to_owned(), blob.to_owned()))
}

#[cfg(unix)]
fn private_ok(p: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(p).is_ok_and(|m| m.is_file() && m.mode() & 0o077 == 0)
}

#[cfg(windows)]
fn private_ok(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.is_file())
        && crate::platform::windows::verify_owner_only(p).is_ok()
}

#[cfg(not(any(unix, windows)))]
fn private_ok(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.is_file())
}

/// Write the seal file new (never over one), private, synced.
fn write_seal(p: &Path, f: &SealFile) -> Result<(), &'static str> {
    let text = serde_json::to_vec(f).map_err(|_| "seal_failed")?;
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let mut file = o.open(p).map_err(|_| "seal_failed")?;
    file.write_all(&text).map_err(|_| "seal_failed")?;
    file.sync_all().map_err(|_| "seal_failed")?;
    #[cfg(windows)]
    crate::platform::windows::restrict_file(p).map_err(|_| "seal_failed")?;
    Ok(())
}

#[cfg(unix)]
pub(crate) fn opened_private(m: &std::fs::Metadata, _p: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    m.is_file() && m.mode() & 0o077 == 0
}

#[cfg(windows)]
pub(crate) fn opened_private(m: &std::fs::Metadata, p: &Path) -> bool {
    m.is_file() && crate::platform::windows::verify_owner_only(p).is_ok()
}

/// Read a seal file: a private plain file (no link), at most [`SEAL_MAX`], of this shape. Opened
/// without following a link and the opened file itself checked (afb95 N3): nothing is swapped in
/// between the check and the read.
pub fn read_seal(p: &Path) -> Result<SealFile, &'static str> {
    use std::io::Read;
    let file = crate::send_back::open_nofollow(p).map_err(|_| "seal_unsafe")?;
    let m = file.metadata().map_err(|_| "seal_unsafe")?;
    if !opened_private(&m, p) {
        return Err("seal_unsafe");
    }
    if m.len() > SEAL_MAX {
        return Err("seal_unreadable");
    }
    let mut text = Vec::new();
    file.take(SEAL_MAX + 1)
        .read_to_end(&mut text)
        .map_err(|_| "seal_unreadable")?;
    if text.len() as u64 > SEAL_MAX {
        return Err("seal_unreadable");
    }
    let f: SealFile = serde_json::from_slice(&text).map_err(|_| "seal_unreadable")?;
    if f.v != SEAL_V {
        return Err("seal_unreadable");
    }
    Ok(f)
}

/// The customer's public line, making the key first when there is none (§2). Errors:
/// `bad_customer`; `key_unsafe` (a key that opens without its passphrase, a key with no seal,
/// a key file others may read or a link); `seal_failed` (the sealer could not seal, or what it
/// sealed does not open again); `keygen_failed`; `bad_public_key`. Nothing falls back to a
/// plain key or to the shared key.
pub fn ensure_customer_key(
    trusted: &Path,
    customer: &str,
    sealer: &dyn Sealer,
    tool: &dyn KeyTool,
) -> Result<String, &'static str> {
    let f = files(trusted, customer).ok_or("bad_customer")?;
    if !key_path_fits(&f.key) {
        return Err("ez2_key_path_long");
    }
    let _making = MAKING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if there(&f.key) {
        return existing(&f, tool);
    }
    // cut short before: a seal (or a public line) with no key is made again
    let _ = std::fs::remove_file(&f.seal);
    let _ = std::fs::remove_file(&f.public);
    std::fs::create_dir_all(trusted).map_err(|_| "keygen_failed")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(trusted, std::fs::Permissions::from_mode(0o700));
    }
    let pass = passphrase()?;
    let sealed = sealer.seal(pass.as_bytes())?;
    let back = sealer.unseal(&sealed).map_err(|_| "seal_failed")?;
    if back.as_slice() != pass.as_bytes() {
        return Err("seal_failed");
    }
    write_seal(&f.seal, &sealed)?;
    let line = made(&f, tool);
    if line.is_err() {
        remove_all(&f);
    }
    line
}

/// The key just asked of ssh-keygen, checked: there, encrypted, private, its `.pub` the one it
/// gives with the passphrase.
fn made(f: &Files, tool: &dyn KeyTool) -> Result<String, &'static str> {
    if !tool.make(&f.key, &f.seal) || !there(&f.key) {
        return Err("keygen_failed");
    }
    #[cfg(windows)]
    crate::platform::windows::restrict_file(&f.key).map_err(|_| "key_unsafe")?;
    if tool.opens_plain(&f.key) {
        return Err("key_unsafe");
    }
    if !private_ok(&f.key) {
        return Err("key_unsafe");
    }
    own_public(f, tool)
}

/// The `.pub` beside the key, the line the key itself gives with its passphrase.
fn own_public(f: &Files, tool: &dyn KeyTool) -> Result<String, &'static str> {
    let line = std::fs::read_to_string(&f.public).map_err(|_| "bad_public_key")?;
    let given = tool.public_of(&f.key, &f.seal).ok_or("bad_public_key")?;
    match (public_words(&line), public_words(&given)) {
        (Some(a), Some(b)) if a == b => Ok(line.trim_end().to_owned()),
        _ => Err("bad_public_key"),
    }
}

/// A key that is there: its seal there too, encrypted, private; its `.pub` the line it gives
/// (afb95 N2, as a key just made). Never made again (a key with no seal is the owner's to look
/// at, §2 step 7).
fn existing(f: &Files, tool: &dyn KeyTool) -> Result<String, &'static str> {
    let plain = tool.opens_plain(&f.key);
    // private_ok is false for a file that is not there: a key with no seal is refused here.
    if !private_ok(&f.key) || !private_ok(&f.seal) || plain {
        return Err("key_unsafe");
    }
    own_public(f, tool) // the .pub checked against the key (afb95 N2)
}

/// The seal aib-askpass may open for `prompt` (ssh's or ssh-keygen's) under `trusted`: a key
/// path in the prompt must be `trusted/ez2host-<customer>_ed25519` exactly, and its seal is that
/// customer's; a prompt with no key path (ssh-keygen making or reading a key) takes `env_seal`,
/// which must be `trusted/ez2host-<customer>.seal` exactly. A key path of [`PROMPT_PATH_MAX`]
/// bytes or more may be ssh's cut of a longer one: none. Anything else: none.
pub fn seal_for(trusted: &Path, prompt: &str, env_seal: Option<&str>) -> Option<PathBuf> {
    if let Some(path) = quoted_path(prompt) {
        if path.len() >= PROMPT_PATH_MAX {
            return None;
        }
        let p = Path::new(path);
        let name = p.file_name()?.to_str()?;
        let customer = customer_of_key(name)?;
        if p.parent() != Some(trusted) {
            return None;
        }
        return Some(trusted.join(seal_name(customer)?));
    }
    let p = Path::new(env_seal?);
    let name = p.file_name()?.to_str()?;
    let customer = customer_of_seal(name)?;
    if p.parent()? != trusted {
        return None;
    }
    Some(trusted.join(seal_name(customer)?))
}

/// The path ssh puts in `Enter passphrase for key '<path>': ` (between the first and the last
/// single quote), if the prompt has one.
fn quoted_path(prompt: &str) -> Option<&str> {
    let a = prompt.find('\'')?;
    let b = prompt.rfind('\'')?;
    (b > a + 1).then(|| &prompt[a + 1..b])
}

/// What aib-askpass prints for `prompt`: the passphrase of the one seal [`seal_for`] names,
/// unsealed, or nothing (none: the caller prints nothing and exits 1).
pub fn askpass_answer(
    trusted: &Path,
    prompt: &str,
    env_seal: Option<&str>,
    sealer: &dyn Sealer,
) -> Option<Zeroizing<Vec<u8>>> {
    let seal = seal_for(trusted, prompt, env_seal)?;
    let f = read_seal(&seal).ok()?;
    sealer.unseal(&f).ok()
}

/// The system's ssh-keygen, its passphrases from aib-askpass (`askpass`, beside aibd). Every
/// run has the system's environment only ([`crate::host_ssh::system_env`]), stdin null, and
/// prints nothing to aibd's log.
pub struct SshKeygen {
    pub keygen: PathBuf,
    pub askpass: PathBuf,
    /// aibd's data folder: aib-askpass reads the seal under its `trusted` folder.
    pub data: PathBuf,
}

impl SshKeygen {
    fn asking(&self, seal: &Path) -> std::process::Command {
        let mut c = std::process::Command::new(&self.keygen);
        crate::host_ssh::system_env(&mut c);
        c.env("SSH_ASKPASS", &self.askpass)
            .env("SSH_ASKPASS_REQUIRE", "force")
            .env(SEAL_ENV, seal)
            .env("AIBD_DATA_DIR", &self.data)
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        c
    }
}

impl KeyTool for SshKeygen {
    fn make(&self, key: &Path, seal: &Path) -> bool {
        // no -N: the passphrase is asked twice, of aib-askpass, never on the command line
        self.asking(seal)
            .args(["-q", "-t", "ed25519", "-C", COMMENT, "-f"])
            .arg(key)
            .stdout(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    fn opens_plain(&self, key: &Path) -> bool {
        let mut c = std::process::Command::new(&self.keygen);
        crate::host_ssh::system_env(&mut c);
        c.env("SSH_ASKPASS_REQUIRE", "never")
            .args(["-y", "-P", "", "-f"])
            .arg(key)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    fn public_of(&self, key: &Path, seal: &Path) -> Option<String> {
        let out = self
            .asking(seal)
            .args(["-y", "-f"])
            .arg(key)
            .stdout(std::process::Stdio::piped())
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        String::from_utf8(out.stdout).ok()
    }
}

/// Whether this machine can seal a new key now ([`this_sealer`]): asked before the owner is, so
/// no fingerprint is asked for a key that cannot be made.
pub fn sealer_ready() -> bool {
    // the Mac sealer is in (aib-sys P6 / P7); on once its Secure Enclave run (T10) and the
    // locked-screen run (PLAN §160) have passed on a real Mac
    false
}

/// This machine's sealer: the Secure Enclave on a Mac ([`MacSealer`]); none elsewhere until
/// DPAPI has run for real (a new key is refused, `sealer_unavailable`, the page's 501, never
/// made plain).
pub fn this_sealer() -> Box<dyn Sealer + Send + Sync> {
    #[cfg(target_os = "macos")]
    {
        Box::new(MacSealer)
    }
    #[cfg(not(target_os = "macos"))]
    {
        Box::new(NoSealer)
    }
}

/// The seal file's `alg` for a Secure Enclave seal.
pub const ALG_SE: &str = "se-p256-ecies-aesgcm";

/// The Secure Enclave sealer: one sealer key per seal (no window, opens on a locked screen
/// after the first unlock; aib-sys P6 / P7), its blob and public half in the seal file.
#[cfg(target_os = "macos")]
pub struct MacSealer;

#[cfg(target_os = "macos")]
impl Sealer for MacSealer {
    fn seal(&self, secret: &[u8]) -> Result<SealFile, &'static str> {
        use aib_sys::presence_macos as se;
        use base64::Engine;
        let b64 = base64::engine::general_purpose::STANDARD;
        let (blob, public) = se::create_sealer().map_err(|_| "seal_failed")?;
        let sealed = se::seal(&public, secret).map_err(|_| "seal_failed")?;
        Ok(SealFile {
            v: SEAL_V,
            alg: ALG_SE.into(),
            se_blob: Some(b64.encode(blob)),
            se_pub: Some(b64.encode(public)),
            sealed: b64.encode(sealed),
        })
    }

    fn unseal(&self, f: &SealFile) -> Result<Zeroizing<Vec<u8>>, &'static str> {
        use aib_sys::presence_macos as se;
        use base64::Engine;
        let b64 = base64::engine::general_purpose::STANDARD;
        if f.alg != ALG_SE {
            return Err("unseal_failed");
        }
        let blob = b64
            .decode(f.se_blob.as_deref().ok_or("unseal_failed")?)
            .map_err(|_| "unseal_failed")?;
        let sealed = b64.decode(&f.sealed).map_err(|_| "unseal_failed")?;
        se::unseal(&blob, &sealed)
            .map(Zeroizing::new)
            .map_err(|_| "unseal_failed")
    }
}

/// The sealer of a machine that has none yet: seals nothing, opens nothing.
pub struct NoSealer;

impl Sealer for NoSealer {
    fn seal(&self, _: &[u8]) -> Result<SealFile, &'static str> {
        Err("sealer_unavailable")
    }

    fn unseal(&self, _: &SealFile) -> Result<Zeroizing<Vec<u8>>, &'static str> {
        Err("sealer_unavailable")
    }
}

/// aib-askpass's whole work (its `main` passes its first argument, [`SEAL_ENV`] and the data
/// folder aibd uses, `AIBD_DATA_DIR` or the platform's): the passphrase and a newline, or none
/// (it then prints nothing and exits 1).
pub fn askpass_main(
    data: Option<PathBuf>,
    prompt: Option<String>,
    env_seal: Option<String>,
    sealer: &dyn Sealer,
) -> Option<Zeroizing<Vec<u8>>> {
    let trusted = data?.join(crate::trusted_hosts::DIR);
    let mut out = askpass_answer(&trusted, prompt.as_deref()?, env_seal.as_deref(), sealer)?;
    out.push(b'\n');
    Some(out)
}

#[cfg(test)]
pub(crate) mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;
    use std::cell::{Cell, RefCell};

    /// A stand-in sealer: "seals" by xor with a fixed byte (never the real thing), and can be
    /// told to fail either way.
    #[derive(Default)]
    pub(crate) struct FakeSealer {
        pub(crate) seal_fails: Cell<bool>,
        pub(crate) unseal_fails: Cell<bool>,
        /// "seal" into the file as it is (a sealer that writes the secret in the clear)
        pub(crate) plain: Cell<bool>,
    }

    impl Sealer for FakeSealer {
        fn seal(&self, secret: &[u8]) -> Result<SealFile, &'static str> {
            use base64::Engine;
            if self.seal_fails.get() {
                return Err("seal_failed");
            }
            let x: Vec<u8> = if self.plain.get() {
                secret.to_vec()
            } else {
                secret.iter().map(|b| b ^ 0x5a).collect()
            };
            Ok(SealFile {
                v: SEAL_V,
                alg: "test-xor".into(),
                se_blob: None,
                se_pub: None,
                sealed: base64::engine::general_purpose::STANDARD.encode(x),
            })
        }

        fn unseal(&self, f: &SealFile) -> Result<Zeroizing<Vec<u8>>, &'static str> {
            use base64::Engine;
            if self.unseal_fails.get() || f.alg != "test-xor" {
                return Err("unseal_failed");
            }
            let raw = base64::engine::general_purpose::STANDARD
                .decode(&f.sealed)
                .map_err(|_| "unseal_failed")?;
            Ok(Zeroizing::new(if self.plain.get() {
                raw
            } else {
                raw.iter().map(|b| b ^ 0x5a).collect()
            }))
        }
    }

    const PUB: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";
    const OTHER_PUB: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIBXKlmFQp3QWNm0R8lBnFGr0pQWl9Hb9i3D7a0vK6c1Q";

    /// A stand-in ssh-keygen. `askpass_fails`: as RCPT B, the key is written plain and make
    /// still answers true. It records how often it made a key.
    #[derive(Default)]
    pub(crate) struct FakeKeygen {
        pub(crate) askpass_fails: Cell<bool>,
        pub(crate) gives_other_public: Cell<bool>,
        pub(crate) made: Cell<u32>,
        pub(crate) seals_seen: RefCell<Vec<PathBuf>>,
        /// whether the last make ran with the one-at-a-time lock held (afb95 N1)
        pub(crate) made_locked: Cell<bool>,
    }

    const ENCRYPTED: &str = "-----BEGIN OPENSSH PRIVATE KEY-----\nencrypted aes256-ctr bcrypt\n";
    const PLAIN: &str = "-----BEGIN OPENSSH PRIVATE KEY-----\nnone none\n";

    impl KeyTool for FakeKeygen {
        fn make(&self, key: &Path, seal: &Path) -> bool {
            self.made.set(self.made.get() + 1);
            self.seals_seen.borrow_mut().push(seal.to_path_buf());
            // held by this very call: a try from the same thread finds it taken
            self.made_locked.set(MAKING.try_lock().is_err());
            let body = if self.askpass_fails.get() || !there(seal) {
                PLAIN
            } else {
                ENCRYPTED
            };
            let mut o = std::fs::OpenOptions::new();
            o.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                o.mode(0o600);
            }
            let Ok(mut k) = o.open(key) else {
                return false;
            };
            let _ = k.write_all(body.as_bytes());
            let public = PathBuf::from(format!("{}.pub", key.display()));
            std::fs::write(public, format!("{PUB} {COMMENT}\n")).is_ok()
        }

        fn opens_plain(&self, key: &Path) -> bool {
            std::fs::read_to_string(key).is_ok_and(|t| t == PLAIN)
        }

        fn public_of(&self, key: &Path, seal: &Path) -> Option<String> {
            if !there(key) || !there(seal) {
                return None;
            }
            Some(if self.gives_other_public.get() {
                OTHER_PUB.to_owned()
            } else {
                PUB.to_owned()
            })
        }
    }

    fn every_file_bytes(dir: &Path) -> Vec<u8> {
        let mut all = Vec::new();
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            all.extend(std::fs::read(e.path()).unwrap_or_default());
        }
        all
    }

    /// T1: a new customer's key is made encrypted, sealed, its `.pub` its own; no file under
    /// trusted holds the passphrase; asked again, the same line and no second key.
    #[test]
    fn a_new_customer_key_is_encrypted_and_its_passphrase_only_sealed() {
        let d = tempfile::tempdir().unwrap();
        let t = d.path().join("trusted");
        let (s, k) = (FakeSealer::default(), FakeKeygen::default());
        let line = ensure_customer_key(&t, "aibtest", &s, &k).unwrap();
        assert!(line.starts_with(PUB), "reason: public_line");
        let f = files(&t, "aibtest").unwrap();
        assert!(there(&f.seal), "reason: no_seal");
        assert!(!k.opens_plain(&f.key), "reason: key_plain");
        let seen = k.seals_seen.borrow();
        assert_eq!(
            seen.as_slice(),
            std::slice::from_ref(&f.seal),
            "reason: seal_path"
        );
        drop(seen);
        // the passphrase: unsealed from the file, it is in no file under trusted
        let pass = s.unseal(&read_seal(&f.seal).unwrap()).unwrap();
        assert_eq!(pass.len(), 43, "reason: passphrase_shape");
        let all = every_file_bytes(&t);
        assert!(
            !all.windows(pass.len()).any(|w| w == pass.as_slice()),
            "reason: passphrase_on_disk"
        );
        // asked again: the same line, checked, nothing made
        assert_eq!(ensure_customer_key(&t, "aibtest", &s, &k).unwrap(), line);
        assert_eq!(k.made.get(), 1, "reason: made_twice");
        assert!(k.made_locked.get(), "reason: made_unlocked");
    }

    /// T1 again (K14): a key that is there and opens without a passphrase is refused, never
    /// used, never made again; a key with no seal is refused too.
    #[test]
    fn a_key_that_is_there_is_checked_not_trusted() {
        let d = tempfile::tempdir().unwrap();
        let t = d.path().join("trusted");
        let (s, k) = (FakeSealer::default(), FakeKeygen::default());
        ensure_customer_key(&t, "aibtest", &s, &k).unwrap();
        let f = files(&t, "aibtest").unwrap();
        std::fs::write(&f.key, PLAIN).unwrap();
        assert_eq!(
            ensure_customer_key(&t, "aibtest", &s, &k),
            Err("key_unsafe"),
            "reason: plain_key_used"
        );
        std::fs::write(&f.key, ENCRYPTED).unwrap();
        assert!(ensure_customer_key(&t, "aibtest", &s, &k).is_ok());
        // a .pub that is not the key's own line (afb95 N2): refused, the key itself kept
        std::fs::write(&f.public, format!("{OTHER_PUB} {COMMENT}\n")).unwrap();
        assert_eq!(
            ensure_customer_key(&t, "aibtest", &s, &k),
            Err("bad_public_key"),
            "reason: other_public_used"
        );
        assert!(there(&f.key), "reason: existing_key_removed");
        std::fs::write(&f.public, format!("{PUB} {COMMENT}\n")).unwrap();
        assert!(ensure_customer_key(&t, "aibtest", &s, &k).is_ok());
        std::fs::remove_file(&f.seal).unwrap();
        assert_eq!(
            ensure_customer_key(&t, "aibtest", &s, &k),
            Err("key_unsafe"),
            "reason: unsealed_key_used"
        );
        assert_eq!(k.made.get(), 1, "reason: made_again");
    }

    /// T2 (RCPT B): ssh-keygen answers 0 with askpass failed and writes a plain key: refused,
    /// and the key, its `.pub` and the seal are all gone.
    #[test]
    fn a_key_made_plain_behind_a_failed_askpass_is_thrown_away() {
        let d = tempfile::tempdir().unwrap();
        let t = d.path().join("trusted");
        let s = FakeSealer::default();
        let k = FakeKeygen::default();
        k.askpass_fails.set(true);
        assert_eq!(
            ensure_customer_key(&t, "aibtest", &s, &k),
            Err("key_unsafe"),
            "reason: plain_key_kept"
        );
        let f = files(&t, "aibtest").unwrap();
        for p in [&f.key, &f.public, &f.seal] {
            assert!(!there(p), "reason: left_behind {}", p.display());
        }
        // the same tool working: made encrypted
        k.askpass_fails.set(false);
        assert!(ensure_customer_key(&t, "aibtest", &s, &k).is_ok());
    }

    /// A sealer that cannot seal, or whose seal does not open again: nothing made; a public
    /// line that is not the key's: all three gone.
    #[test]
    fn a_seal_that_does_not_open_again_makes_no_key() {
        let d = tempfile::tempdir().unwrap();
        let t = d.path().join("trusted");
        let (s, k) = (FakeSealer::default(), FakeKeygen::default());
        s.seal_fails.set(true);
        assert_eq!(
            ensure_customer_key(&t, "aibtest", &s, &k),
            Err("seal_failed")
        );
        s.seal_fails.set(false);
        s.unseal_fails.set(true);
        assert_eq!(
            ensure_customer_key(&t, "aibtest", &s, &k),
            Err("seal_failed"),
            "reason: unchecked_seal"
        );
        assert_eq!(k.made.get(), 0, "reason: made_without_seal");
        s.unseal_fails.set(false);
        k.gives_other_public.set(true);
        assert_eq!(
            ensure_customer_key(&t, "aibtest", &s, &k),
            Err("bad_public_key")
        );
        let f = files(&t, "aibtest").unwrap();
        assert!(!there(&f.key) && !there(&f.seal), "reason: left_behind");
    }

    /// §2 step 7: a seal left with no key (cut short) is made again; a customer of another
    /// shape makes nothing.
    #[test]
    fn a_seal_left_without_its_key_is_made_again() {
        let d = tempfile::tempdir().unwrap();
        let t = d.path().join("trusted");
        std::fs::create_dir_all(&t).unwrap();
        let (s, k) = (FakeSealer::default(), FakeKeygen::default());
        let f = files(&t, "aibtest").unwrap();
        std::fs::write(&f.seal, b"{\"left\":1}").unwrap();
        assert!(ensure_customer_key(&t, "aibtest", &s, &k).is_ok());
        assert!(read_seal(&f.seal).is_ok(), "reason: old_seal_kept");
        for bad in ["", "AIBTEST", "a/b", "../x", "a_b", &"a".repeat(33)] {
            assert_eq!(
                ensure_customer_key(&t, bad, &s, &k),
                Err("bad_customer"),
                "reason: bad_customer_made {bad}"
            );
        }
    }

    /// T5: aib-askpass opens only the seal of a key under trusted of the right shape; any other
    /// prompt or seal gives nothing.
    #[test]
    fn askpass_opens_only_the_seal_its_key_names() {
        let d = tempfile::tempdir().unwrap();
        let t = d.path().join("trusted");
        let (s, k) = (FakeSealer::default(), FakeKeygen::default());
        ensure_customer_key(&t, "aibtest", &s, &k).unwrap();
        let f = files(&t, "aibtest").unwrap();
        let pass = s.unseal(&read_seal(&f.seal).unwrap()).unwrap();
        let ask = |prompt: String, env: Option<String>| {
            askpass_answer(&t, &prompt, env.as_deref(), &s).map(|p| p.to_vec())
        };
        let key = f.key.display().to_string();
        let seal = f.seal.display().to_string();
        assert_eq!(
            ask(format!("Enter passphrase for key '{key}': "), None),
            Some(pass.to_vec()),
            "reason: own_key_refused"
        );
        assert_eq!(
            ask("Enter same passphrase again: ".into(), Some(seal.clone())),
            Some(pass.to_vec()),
            "reason: making_refused"
        );
        let outside = d
            .path()
            .join("ez2host-aibtest_ed25519")
            .display()
            .to_string();
        let shared = t.join("ez2host_ed25519").display().to_string();
        let dotdot = format!("{}/../trusted/ez2host-aibtest_ed25519", t.display());
        for p in [outside, shared, dotdot] {
            assert_eq!(
                ask(
                    format!("Enter passphrase for key '{p}': "),
                    Some(seal.clone())
                ),
                None,
                "reason: path_not_checked {p}"
            );
        }
        assert_eq!(
            ask("Enter passphrase: ".into(), None),
            None,
            "reason: no_seal_named"
        );
        let away = d.path().join("ez2host-aibtest.seal").display().to_string();
        assert_eq!(
            ask("Enter same passphrase again: ".into(), Some(away)),
            None,
            "reason: seal_path_not_checked"
        );
        let other = t.join("ez2host-other.seal").display().to_string();
        assert_eq!(
            ask("x".into(), Some(other)),
            None,
            "reason: missing_seal_opened"
        );
        s.unseal_fails.set(true);
        assert_eq!(
            ask(format!("Enter passphrase for key '{key}': "), None),
            None,
            "reason: unseal_failure_answered"
        );
    }

    /// `trusted` under `d` such that a customer's key path is exactly `n` bytes long.
    pub(crate) fn trusted_of_len(d: &Path, customer: &str, n: usize) -> PathBuf {
        let tail = 1 + key_name(customer).unwrap().len(); // "/<key name>"
        let base = d.display().to_string().len() + 1; // "<d>/"
        let t = d.join("t".repeat(n - tail - base));
        assert_eq!(
            t.join(key_name(customer).unwrap())
                .display()
                .to_string()
                .len(),
            n
        );
        t
    }

    /// afb95 REVIEW-onekey-full L1: ssh cuts the key path in its prompt at 100 bytes. A key
    /// whose path is 100 bytes or more is never made; aib-askpass answers a prompt path of 99,
    /// never one of 100 (what ssh shows of any longer path).
    #[test]
    fn a_key_path_ssh_would_cut_is_never_made_or_answered() {
        let d = tempfile::tempdir().unwrap();
        let (s, k) = (FakeSealer::default(), FakeKeygen::default());
        let short = trusted_of_len(d.path(), "aibtest", PROMPT_PATH_MAX - 1);
        let long = trusted_of_len(d.path(), "aibtest", PROMPT_PATH_MAX);
        assert!(ensure_customer_key(&short, "aibtest", &s, &k).is_ok());
        assert_eq!(
            ensure_customer_key(&long, "aibtest", &s, &k),
            Err("ez2_key_path_long"),
            "reason: long_path_made"
        );
        assert_eq!(k.made.get(), 1, "reason: long_path_made");
        let prompt = |t: &Path| {
            let key = files(t, "aibtest").unwrap().key.display().to_string();
            format!("Enter passphrase for key '{key}': ")
        };
        assert_eq!(
            seal_for(&short, &prompt(&short), None),
            Some(files(&short, "aibtest").unwrap().seal),
            "reason: whole_path_refused"
        );
        assert_eq!(
            seal_for(&long, &prompt(&long), None),
            None,
            "reason: cut_path_answered"
        );
    }

    /// afb95 N3: a seal that is a link is not read, even to a private seal of the right shape.
    #[cfg(unix)]
    #[test]
    fn a_seal_that_is_a_link_is_not_read() {
        let d = tempfile::tempdir().unwrap();
        let t = d.path().join("trusted");
        let (s, k) = (FakeSealer::default(), FakeKeygen::default());
        ensure_customer_key(&t, "aibtest", &s, &k).unwrap();
        let f = files(&t, "aibtest").unwrap();
        assert!(read_seal(&f.seal).is_ok(), "reason: own_seal_refused");
        let away = d.path().join("away.seal");
        std::fs::rename(&f.seal, &away).unwrap();
        std::os::unix::fs::symlink(&away, &f.seal).unwrap();
        assert_eq!(read_seal(&f.seal), Err("seal_unsafe"), "reason: link_read");
    }
}
