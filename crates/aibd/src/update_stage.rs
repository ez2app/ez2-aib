//! U2 of the in-page upgrade (DESIGN-update-notice-08de5-1130 r3 §update_apply 1–2, r4 下載):
//! fetch one newer aibd and check it into a staging folder. Nothing here swaps, stops or starts
//! anything, and no act reaches it yet (U3 puts it behind `update_apply` and the owner's
//! approval).
//!
//! - Which file: the newer version must be the newest one the last `update_check` kept
//!   ([`wanted`]); the file name is built here from that version and this platform
//!   ([`asset_name`]); its size is the one GitHub listed for exactly that name under exactly
//!   that tag ([`asset_size`]), at most [`FILE_MAX`].
//! - From where: [`download_url`] is put together here (github.com, the tag, the name). GitHub
//!   answers 302 to its asset host (measured 11-30: `release-assets.githubusercontent.com`), so
//!   each download is two legs, neither following a redirect: the first only reads the
//!   `Location`, which must be https to a host in [`ASSET_HOSTS`] ([`redirect_ok`]); the second
//!   fetches that address, again with no redirect and no more than the listed size.
//! - What is checked: `SHA256SUMS` from the same release (at most [`SUMS_MAX`]) must have exactly
//!   one line for the file's exact name ([`sum_for`]); the file's size, its SHA-256 and its
//!   version mark (read, never run: [`crate::install::update::version_in`]) must all match.
//! - Where it goes: `<data>/update/staging/` ([`STAGING`]), a folder only this user can enter.
//!   It is emptied before each try, and on any failed check it is removed, so a file is there
//!   only once every check passed ([`stage`]).
//! - macOS (2.0.0, afb95 CHECKLIST-aibcapture-release-wf §4): the same release's aib-capture
//!   ([`capture_name`]) is fetched and checked the same way, against the same `SHA256SUMS`, into
//!   the same folder, and a stage without it fails: the two are built for each other and are
//!   swapped together (U3), never a new aibd beside the old aib-capture.
//! - Not yet: the signed release manifest (U5, D1); until then the upgrade card says the file
//!   matches GitHub's release and has no program signature (DESIGN r4, 3e53b).
//! - TODO U3 (無終端機第 4 段, ebab8 21:42): on Windows the staged file is only aibd.exe, and the
//!   no-window starter (aib-start.exe) rides inside it. Applying it must also put that starter in
//!   place, as the setup does (winsetup `place_starter`), or the older starter stays beside the
//!   new aibd (selfcheck `starter_installed` would say so). The test
//!   `an_apply_handler_also_places_the_starter` turns red when an apply handler appears without it.

use crate::update_check::{self, TAG_PREFIX};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;

/// The hosts GitHub's release downloads redirect to; any other `Location` is refused.
pub const ASSET_HOSTS: &[&str] = &[
    "release-assets.githubusercontent.com",
    "objects.githubusercontent.com",
];
/// The largest aibd file taken (preview.11: 32 MB on macOS, 34 MB on Windows).
pub const FILE_MAX: u64 = 64 * 1024 * 1024;
/// The largest aib-capture file taken (2.0.0: about 1 MB).
pub const CAPTURE_MAX: u64 = 16 * 1024 * 1024;
/// The largest `SHA256SUMS` taken (preview.11: 692 bytes).
pub const SUMS_MAX: u64 = 64 * 1024;
/// The checksum list every release carries.
pub const SUMS: &str = "SHA256SUMS";
/// The staging folder, under aibd's data folder.
pub const STAGING: &str = "update/staging";
/// A `Location` longer than this is refused (GitHub's signed asset links are ~600 bytes).
pub const LOCATION_MAX: usize = 4096;
/// Seconds for the first leg (no body) and for one file.
pub const LOCATE_S: u64 = 20;
pub const FILE_S: u64 = 600;
const PART: &str = ".part";
const LOCATE_OUT: &str = "locate.out";

/// What [`stage`] leaves: the checked file and what the owner's approval will name (U3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Staged {
    pub version: String,
    pub tag: String,
    pub name: String,
    pub path: PathBuf,
    pub sha256: String,
    pub size: u64,
    /// macOS: aib-capture of the same release, checked beside it (path, SHA-256); none elsewhere.
    pub capture: Option<(PathBuf, String)>,
}

/// The release target of this platform's aibd build; none where no aibd build is released.
pub fn target_of(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("macos", "aarch64") => Some("aarch64-apple-darwin"),
        ("windows", "x86_64") => Some("x86_64-pc-windows-msvc"),
        _ => None,
    }
}

/// The release file name of aibd `version` for `os` / `arch` (`aibd-<version>-<target>`, `.exe`
/// on Windows); none for a version that does not parse or a platform with no build.
pub fn asset_name(version: &str, os: &str, arch: &str) -> Option<String> {
    update_check::parse(version)?;
    let target = target_of(os, arch)?;
    let exe = if os == "windows" { ".exe" } else { "" };
    Some(format!("aibd-{version}-{target}{exe}"))
}

/// The release file name of aib-capture `version` for `os` / `arch` (`aib-capture-<version>-
/// <target>`): macOS only, as only aibd on macOS starts it.
pub fn capture_name(version: &str, os: &str, arch: &str) -> Option<String> {
    if os != "macos" {
        return None;
    }
    update_check::parse(version)?;
    let target = target_of(os, arch)?;
    Some(format!("aib-capture-{version}-{target}"))
}

/// The one download address of `name` in release `tag`.
pub fn download_url(tag: &str, name: &str) -> String {
    format!(
        "https://github.com/{}/releases/download/{tag}/{name}",
        update_check::REPO
    )
}

/// A redirect target aibd follows: `https://<host in ASSET_HOSTS>/…`, no user part, no port, no
/// space or control character, at most [`LOCATION_MAX`] bytes.
pub fn redirect_ok(loc: &str) -> bool {
    if loc.len() > LOCATION_MAX || loc.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let Some(rest) = loc.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    ASSET_HOSTS.contains(&host) && rest.len() > host.len() && rest[host.len()..].starts_with('/')
}

/// The SHA-256 (lowercase hex) of `name` in a `SHA256SUMS` text: the one line `<64 hex>  <name>`
/// (or `<64 hex> *<name>`) whose name is exactly `name`; none when there is no such line or more
/// than one.
pub fn sum_for(sums: &str, name: &str) -> Option<String> {
    let mut found: Option<String> = None;
    for line in sums.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let Some((h, rest)) = line.split_once(' ') else {
            continue;
        };
        let file = rest
            .strip_prefix(' ')
            .or_else(|| rest.strip_prefix('*'))
            .unwrap_or_default();
        if file != name {
            continue;
        }
        let ok = h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit());
        if !ok || found.is_some() {
            return None;
        }
        found = Some(h.to_ascii_lowercase());
    }
    found
}

/// The size GitHub listed for `name` in release `tag` of the kept list: the release must not be
/// a draft, the name must match exactly once, the size must be between 1 and `max`.
pub fn asset_size(list: &Value, tag: &str, name: &str, max: u64) -> Option<u64> {
    let rel = list
        .as_array()?
        .iter()
        .find(|r| r.get("tag_name").and_then(Value::as_str) == Some(tag))?;
    if rel.get("draft").and_then(Value::as_bool) != Some(false) {
        return None;
    }
    let mut sizes = rel
        .get("assets")?
        .as_array()?
        .iter()
        .filter(|a| a.get("name").and_then(Value::as_str) == Some(name))
        .map(|a| a.get("size").and_then(Value::as_u64));
    let size = sizes.next()??;
    if sizes.next().is_some() || size == 0 || size > max {
        return None;
    }
    Some(size)
}

/// The version to stage: the one the light names for `current` on channel `set`
/// ([`update_check::target`]: a newer release, else a newer preview on the preview channel), so
/// the upgrade never goes to a version the mark did not show (DECISION-update-lights A).
pub fn wanted(current: &str, list: &Value, set: update_check::Channel) -> Result<String, String> {
    update_check::parse(current).ok_or("current_version_unreadable")?;
    let (_, tag, _, _) = update_check::target(current, list, set).ok_or("nothing_newer")?;
    tag.strip_prefix(TAG_PREFIX)
        .map(str::to_owned)
        .ok_or_else(|| "no_release_found".into())
}

/// The two download legs; [`Curl`] in aibd, a stand-in in tests.
pub trait Get {
    /// First leg: the `Location` of a 302 answer to `url` (no body kept, no redirect followed).
    fn locate(&self, url: &str, scratch: &Path) -> Result<String, String>;
    /// Second leg: the body of `url` into `out`, at most `max` bytes, no redirect followed.
    fn fetch_to(&self, url: &str, max: u64, secs: u64, out: &Path) -> Result<(), String>;
}

/// The system curl (by absolute path, empty environment: [`crate::provider_fetch`]).
pub struct Curl;

fn base_args(secs: u64) -> Vec<String> {
    let mut a: Vec<String> = [
        "-q",
        "--silent",
        "--show-error",
        "--proto",
        "=https",
        "--tlsv1.2",
        "--connect-timeout",
        "10",
        "--max-time",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    a.push(secs.to_string());
    // no redirect on either leg: one line, so a knife can name it
    a.extend(["--max-redirs", "0"].map(str::to_owned));
    a.push("--user-agent".into());
    a.push(format!("aibd/{}", update_check::CURRENT));
    a
}

/// The first leg's arguments: the answer's body to `out`, its status and `Location` on stdout.
pub fn locate_args(url: &str, out: &Path) -> Vec<std::ffi::OsString> {
    let mut a: Vec<std::ffi::OsString> = base_args(LOCATE_S).into_iter().map(Into::into).collect();
    a.push("--max-filesize".into());
    a.push(SUMS_MAX.to_string().into());
    a.push("--output".into());
    a.push(out.into());
    a.push("--write-out".into());
    a.push("%{http_code} %{redirect_url}".into());
    a.push("--url".into());
    a.push(url.into());
    a
}

/// The second leg's arguments: an HTTP error is a failure, at most `max` bytes to `out`.
pub fn fetch_args(url: &str, max: u64, secs: u64, out: &Path) -> Vec<std::ffi::OsString> {
    let mut a: Vec<std::ffi::OsString> = base_args(secs).into_iter().map(Into::into).collect();
    a.push("--fail".into());
    a.push("--max-filesize".into());
    a.push(max.to_string().into());
    a.push("--output".into());
    a.push(out.into());
    a.push("--url".into());
    a.push(url.into());
    a
}

/// `302 <location>` from the first leg's stdout; anything else is refused.
pub fn location_of(stdout: &str) -> Result<String, String> {
    match stdout.trim_end_matches(['\r', '\n']).split_once(' ') {
        Some(("302", loc)) if !loc.is_empty() => Ok(loc.to_owned()),
        Some((code, _)) => Err(format!("no_redirect:{code}")),
        None => Err("no_redirect".into()),
    }
}

impl Get for Curl {
    fn locate(&self, url: &str, scratch: &Path) -> Result<String, String> {
        let curl = crate::provider_fetch::curl_path().ok_or("no_curl")?;
        let out = crate::provider_fetch::curl_command(&curl)
            .args(locate_args(url, &scratch.join(LOCATE_OUT)))
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
            .map_err(|_| "curl_not_started".to_owned())?;
        let _ = std::fs::remove_file(scratch.join(LOCATE_OUT));
        if !out.status.success() {
            return Err(fail_word(out.status.code()));
        }
        location_of(&String::from_utf8_lossy(&out.stdout))
    }

    fn fetch_to(&self, url: &str, max: u64, secs: u64, out: &Path) -> Result<(), String> {
        let curl = crate::provider_fetch::curl_path().ok_or("no_curl")?;
        let st = crate::provider_fetch::curl_command(&curl)
            .args(fetch_args(url, max, secs, out))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|_| "curl_not_started".to_owned())?;
        if st.success() {
            Ok(())
        } else {
            Err(fail_word(st.code()))
        }
    }
}

/// curl's exit code only, never its words (as `update_check`).
fn fail_word(code: Option<i32>) -> String {
    match code {
        Some(63) => "too_big".into(),
        Some(c) => format!("fetch_failed:{c}"),
        None => "fetch_failed".into(),
    }
}

/// At most `max` bytes of `path` (more is refused).
fn read_capped(path: &Path, max: u64) -> Result<Vec<u8>, String> {
    let f = std::fs::File::open(path).map_err(|_| "staged_file_unreadable".to_owned())?;
    let mut b = Vec::new();
    f.take(max + 1)
        .read_to_end(&mut b)
        .map_err(|_| "staged_file_unreadable".to_owned())?;
    if b.len() as u64 > max {
        return Err("too_big".into());
    }
    Ok(b)
}

fn hex(d: &[u8]) -> String {
    d.iter().map(|b| format!("{b:02x}")).collect()
}

/// One leg pair: the `Location` of `url`, checked, then its body into `out`.
fn two_legs(
    get: &dyn Get,
    url: &str,
    dir: &Path,
    max: u64,
    secs: u64,
    out: &Path,
) -> Result<(), String> {
    let loc = get.locate(url, dir)?;
    if !redirect_ok(&loc) {
        return Err("redirect_not_allowed".into());
    }
    get.fetch_to(&loc, max, secs, out)
}

fn checked(
    get: &dyn Get,
    dir: &Path,
    list: &Value,
    version: &str,
    os: &str,
    arch: &str,
) -> Result<Staged, String> {
    let name = asset_name(version, os, arch).ok_or("no_build_for_this_platform")?;
    let tag = format!("{TAG_PREFIX}{version}");
    let size = asset_size(list, &tag, &name, FILE_MAX).ok_or("asset_not_listed")?;
    let cap = match capture_name(version, os, arch) {
        Some(c) => {
            let s = asset_size(list, &tag, &c, CAPTURE_MAX).ok_or("capture_not_listed")?;
            Some((c, s))
        }
        None => None,
    };
    asset_size(list, &tag, SUMS, SUMS_MAX).ok_or("sums_not_listed")?;

    let sums_path = dir.join(SUMS);
    two_legs(
        get,
        &download_url(&tag, SUMS),
        dir,
        SUMS_MAX,
        LOCATE_S,
        &sums_path,
    )?;
    let sums = read_capped(&sums_path, SUMS_MAX)?;
    let sums = String::from_utf8(sums).map_err(|_| "sums_not_text".to_owned())?;
    let want = sum_for(&sums, &name).ok_or("sum_missing")?;
    let cap_want = match &cap {
        Some((c, _)) => Some(sum_for(&sums, c).ok_or("capture_sum_missing")?),
        None => None,
    };

    let part = dir.join(format!("{name}{PART}"));
    two_legs(get, &download_url(&tag, &name), dir, size, FILE_S, &part)?;
    let bytes = read_capped(&part, size)?;
    if bytes.len() as u64 != size {
        return Err("size_mismatch".into());
    }
    let sha = hex(&Sha256::digest(&bytes));
    if sha != want {
        return Err("sha256_mismatch".into());
    }
    match crate::install::update::version_in(&bytes) {
        Ok(v) if v == version => {}
        _ => return Err("version_mismatch".into()),
    }
    let capture = match (&cap, cap_want) {
        (Some((c, csize)), Some(cwant)) => {
            let cpart = dir.join(format!("{c}{PART}"));
            two_legs(get, &download_url(&tag, c), dir, *csize, FILE_S, &cpart)?;
            let cbytes = read_capped(&cpart, *csize)?;
            if cbytes.len() as u64 != *csize {
                return Err("capture_size_mismatch".into());
            }
            let csha = hex(&Sha256::digest(&cbytes));
            if csha != cwant {
                return Err("capture_sha256_mismatch".into());
            }
            let cpath = dir.join(c);
            std::fs::rename(&cpart, &cpath).map_err(|_| "staging_failed".to_owned())?;
            Some((cpath, csha))
        }
        _ => None,
    };
    let path = dir.join(&name);
    std::fs::rename(&part, &path).map_err(|_| "staging_failed".to_owned())?;
    Ok(Staged {
        capture,
        version: version.to_owned(),
        tag,
        name,
        path,
        sha256: sha,
        size,
    })
}

/// Fetch and check aibd `version` for `os` / `arch` into `<data>/update/staging/`. The folder is
/// emptied first; on any failed check it is removed, so nothing unchecked stays.
pub fn stage(
    get: &dyn Get,
    data: &Path,
    list: &Value,
    version: &str,
    os: &str,
    arch: &str,
) -> Result<Staged, String> {
    let dir = data.join(STAGING);
    match std::fs::remove_dir_all(&dir) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err("staging_failed".into()),
    }
    crate::platform::create_private_dir(&dir).map_err(|_| "staging_failed".to_owned())?;
    let got = checked(get, &dir, list, version, os, arch);
    if got.is_err() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    got
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::update::{MARK_END, MARK_HEAD, MARK_TAIL};
    use serde_json::json;
    use std::cell::RefCell;

    const V: &str = "0.2.0-preview.14";
    const LOC: &str =
        "https://release-assets.githubusercontent.com/github-production-release-asset/1/x?sp=r";

    fn build(version: &str) -> Vec<u8> {
        let mut b = b"\x7fELF-ish header ".to_vec();
        b.extend_from_slice(MARK_HEAD);
        b.extend_from_slice(MARK_TAIL);
        b.extend_from_slice(version.as_bytes());
        b.push(MARK_END);
        b.extend_from_slice(b" tail");
        b
    }

    /// The aib-capture of the fake release.
    const CAP: &[u8] = b"aib-capture built for that aibd";

    /// Written out, not [`capture_name`]: the release file name is pinned, and a broken
    /// `capture_name` fails the asserts below with their reasons.
    fn cap_name() -> String {
        format!("aib-capture-{V}-aarch64-apple-darwin")
    }

    fn list_of(name: &str, size: u64, sums: u64) -> Value {
        json!([{
            "tag_name": format!("{TAG_PREFIX}{V}"), "draft": false, "prerelease": true,
            "published_at": "2026-12-01T00:00:00Z",
            "assets": [
                {"name": name, "size": size},
                {"name": cap_name(), "size": CAP.len()},
                {"name": SUMS, "size": sums},
            ],
        }])
    }

    /// A stand-in: what each leg answers, and the addresses asked.
    struct Fake {
        loc: String,
        file: Vec<u8>,
        capture: Vec<u8>,
        sums: String,
        asked: RefCell<Vec<String>>,
    }

    impl Get for Fake {
        fn locate(&self, url: &str, _: &Path) -> Result<String, String> {
            self.asked.borrow_mut().push(url.to_owned());
            Ok(format!(
                "{}#{}",
                self.loc,
                url.rsplit('/').next().unwrap_or_default()
            ))
        }
        fn fetch_to(&self, url: &str, max: u64, _: u64, out: &Path) -> Result<(), String> {
            self.asked.borrow_mut().push(url.to_owned());
            let body = if url.ends_with(&format!("#{SUMS}")) {
                self.sums.as_bytes()
            } else if url.ends_with(&format!("#{}", cap_name())) {
                &self.capture
            } else {
                &self.file
            };
            if body.len() as u64 > max {
                return Err("too_big".into());
            }
            std::fs::write(out, body).map_err(|e| e.to_string())
        }
    }

    fn fake(file: Vec<u8>, sum_of: &[u8]) -> (Fake, String) {
        let name = asset_name(V, "macos", "aarch64").unwrap();
        let sums = format!(
            "{}  {name}\n{}  aib-drive-{V}-aarch64-apple-darwin\n{}  {}\n",
            hex(&Sha256::digest(sum_of)),
            "0".repeat(64),
            hex(&Sha256::digest(CAP)),
            cap_name()
        );
        let f = Fake {
            loc: LOC.to_owned(),
            file,
            capture: CAP.to_vec(),
            sums,
            asked: RefCell::new(Vec::new()),
        };
        (f, name)
    }

    /// 3e53b / ebab8 21:49: the U3 TODO above is not only words. Once any aibd source handles the
    /// page's apply act, some source other than the setup must also call the starter placement.
    /// (The names are split so this test does not match itself.)
    #[test]
    fn an_apply_handler_also_places_the_starter() {
        let act = ["\"update", "_apply\""].concat();
        let handlers = [
            format!("{act} =>"),
            format!("{act}) =>"),
            ["fn update", "_apply("].concat(),
        ];
        let places = ["place", "_starter("].concat();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        let mut stack = vec![dir];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    files.push((p.clone(), std::fs::read_to_string(&p).unwrap()));
                }
            }
        }
        assert!(files.len() > 50, "reason: sources_found {}", files.len());
        let handled: Vec<_> = files
            .iter()
            .filter(|(_, t)| handlers.iter().any(|h| t.contains(h.as_str())))
            .map(|(p, _)| p.display().to_string())
            .collect();
        if handled.is_empty() {
            return;
        }
        let placed = files
            .iter()
            .any(|(p, t)| !p.ends_with("winsetup.rs") && t.contains(places.as_str()));
        assert!(
            placed,
            "reason: apply_without_starter {handled:?} handle the page's apply act, but nothing outside the setup places aib-start.exe (TODO U3 in update_stage.rs)"
        );
    }

    #[test]
    fn names_follow_the_release_files() {
        assert_eq!(
            asset_name("0.2.0-preview.11", "macos", "aarch64").as_deref(),
            Some("aibd-0.2.0-preview.11-aarch64-apple-darwin")
        );
        assert_eq!(
            asset_name("0.2.0-preview.11", "windows", "x86_64").as_deref(),
            Some("aibd-0.2.0-preview.11-x86_64-pc-windows-msvc.exe")
        );
        assert_eq!(asset_name("0.2.0-preview.11", "linux", "x86_64"), None);
        assert_eq!(asset_name("../x", "macos", "aarch64"), None);
        assert_eq!(
            capture_name("2.0.0", "macos", "aarch64").as_deref(),
            Some("aib-capture-2.0.0-aarch64-apple-darwin"),
            "reason: capture_name"
        );
        assert_eq!(
            capture_name("2.0.0", "windows", "x86_64"),
            None,
            "reason: capture_name"
        );
        assert_eq!(
            capture_name("2.0.0", "linux", "x86_64"),
            None,
            "reason: capture_name"
        );
        assert_eq!(
            download_url("aibd-v0.2.0-preview.11", SUMS),
            "https://github.com/ez2app/ez2-aib/releases/download/aibd-v0.2.0-preview.11/SHA256SUMS"
        );
    }

    #[test]
    fn only_https_to_the_asset_hosts() {
        assert!(redirect_ok(LOC));
        assert!(redirect_ok("https://objects.githubusercontent.com/a"));
        for bad in [
            "http://release-assets.githubusercontent.com/a",
            "https://release-assets.githubusercontent.com",
            "https://release-assets.githubusercontent.com:443/a",
            "https://user@release-assets.githubusercontent.com/a",
            "https://release-assets.githubusercontent.com.evil.example/a",
            "https://evil.example/release-assets.githubusercontent.com/a",
            "https://release-assets.githubusercontent.com/a b",
            "https://release-assets.githubusercontent.com/a\n",
            "",
        ] {
            assert!(!redirect_ok(bad), "{bad:?}");
        }
        let long = format!("{LOC}{}", "a".repeat(LOCATION_MAX));
        assert!(!redirect_ok(&long));
    }

    #[test]
    fn the_first_leg_wants_a_302() {
        assert_eq!(
            location_of("302 https://x/y\n").as_deref(),
            Ok("https://x/y")
        );
        assert_eq!(location_of("200 ").unwrap_err(), "no_redirect:200");
        assert_eq!(location_of("302 ").unwrap_err(), "no_redirect:302");
        assert_eq!(location_of("").unwrap_err(), "no_redirect");
    }

    #[test]
    fn one_exact_line_per_name() {
        let a = "a".repeat(64);
        let b = "B".repeat(64);
        let s = format!("{a}  aibd-1\n{b} *aibd-2\r\n{a}  aibd-1.exe\n");
        assert_eq!(sum_for(&s, "aibd-1"), Some(a.clone()));
        assert_eq!(sum_for(&s, "aibd-2"), Some("b".repeat(64)));
        assert_eq!(sum_for(&s, "aibd"), None);
        let twice = format!("{a}  aibd-1\n{a}  aibd-1\n");
        assert_eq!(sum_for(&twice, "aibd-1"), None, "reason: twice_taken");
        assert_eq!(sum_for("abc  aibd-1\n", "aibd-1"), None);
    }

    #[test]
    fn the_listed_size_of_exactly_that_name() {
        let l = list_of("aibd-x", 10, 5);
        let tag = format!("{TAG_PREFIX}{V}");
        assert_eq!(asset_size(&l, &tag, "aibd-x", 64), Some(10));
        assert_eq!(asset_size(&l, &tag, "aibd-x", 9), None);
        assert_eq!(asset_size(&l, &tag, "aibd", 64), None);
        assert_eq!(asset_size(&l, "aibd-v9", "aibd-x", 64), None);
        let mut d = l.clone();
        d[0]["draft"] = json!(true);
        assert_eq!(asset_size(&d, &tag, "aibd-x", 64), None);
        let mut two = l.clone();
        two[0]["assets"] = json!([{"name": "aibd-x", "size": 10}, {"name": "aibd-x", "size": 11}]);
        assert_eq!(asset_size(&two, &tag, "aibd-x", 64), None);
    }

    #[test]
    fn only_a_newer_one_is_wanted() {
        use update_check::Channel::{Auto, Preview, Stable};
        let l = list_of("aibd-x", 10, 5);
        assert_eq!(wanted("0.2.0-preview.12", &l, Auto).as_deref(), Ok(V));
        assert_eq!(wanted(V, &l, Auto).unwrap_err(), "nothing_newer");
        assert_eq!(wanted("0.3.0", &l, Auto).unwrap_err(), "nothing_newer");
        assert_eq!(
            wanted("x", &l, Auto).unwrap_err(),
            "current_version_unreadable"
        );
        // UL7 (DECISION-update-lights A): the upgrade goes where the light points, never to a
        // preview off the preview channel
        assert_eq!(
            wanted("0.2.0-preview.12", &l, Stable).unwrap_err(),
            "nothing_newer"
        );
        assert_eq!(wanted("0.1.9", &l, Auto).unwrap_err(), "nothing_newer");
        assert_eq!(wanted("0.1.9", &l, Preview).as_deref(), Ok(V));
        let mut both = l.clone();
        let mut rel = l[0].clone();
        rel["tag_name"] = json!(format!("{TAG_PREFIX}0.1.10"));
        rel["prerelease"] = json!(false);
        both.as_array_mut().unwrap().push(rel);
        assert_eq!(wanted("0.1.9", &both, Preview).as_deref(), Ok("0.1.10"));
    }

    #[test]
    fn a_checked_file_is_staged() {
        let tmp = tempfile::tempdir().unwrap();
        let file = build(V);
        let (f, name) = fake(file.clone(), &file);
        let l = list_of(&name, file.len() as u64, f.sums.len() as u64);
        let s = stage(&f, tmp.path(), &l, V, "macos", "aarch64").unwrap();
        // 2.0.0: aib-capture of the same release, beside it, checked against the same sums
        let (cpath, csha) = s.capture.clone().expect("reason: capture_not_staged");
        assert_eq!(cpath, tmp.path().join(STAGING).join(cap_name()));
        assert_eq!(
            std::fs::read(&cpath).unwrap(),
            CAP,
            "reason: capture_not_staged"
        );
        assert_eq!(csha, hex(&Sha256::digest(CAP)));
        assert_eq!(s.path, tmp.path().join(STAGING).join(&name));
        assert_eq!(std::fs::read(&s.path).unwrap(), file);
        assert_eq!(s.sha256, hex(&Sha256::digest(&file)));
        assert_eq!(s.tag, format!("{TAG_PREFIX}{V}"));
        assert!(!tmp
            .path()
            .join(STAGING)
            .join(format!("{name}{PART}"))
            .exists());
        // the addresses are aibd's own: github.com first, then only the checked Location
        let asked = f.asked.borrow();
        assert_eq!(asked[0], download_url(&s.tag, SUMS));
        assert!(asked[1].starts_with(LOC));
        assert_eq!(asked[2], download_url(&s.tag, &name));
        assert!(asked[3].starts_with(LOC));
        assert_eq!(asked[4], download_url(&s.tag, &cap_name()));
        assert!(asked[5].starts_with(LOC));
    }

    /// afb95 CHECKLIST-aibcapture-release-wf §4: a new aibd is never staged without the aib-capture
    /// built for it; each way the capture fails leaves nothing.
    #[test]
    fn without_its_aib_capture_nothing_is_staged() {
        let file = build(V);
        let (mut f, name) = fake(file.clone(), &file);
        f.capture = b"another capture".to_vec();
        f.capture.resize(CAP.len(), b'.');
        refused(
            &f,
            &list_of(&name, file.len() as u64, 300),
            "capture_sha256_mismatch",
        );
        let (mut f, name) = fake(file.clone(), &file);
        f.sums = f.sums.replace(&cap_name(), "aib-capture-other");
        refused(
            &f,
            &list_of(&name, file.len() as u64, 300),
            "capture_sum_missing",
        );
        let (f, name) = fake(file.clone(), &file);
        let mut l = list_of(&name, file.len() as u64, 300);
        l[0]["assets"].as_array_mut().unwrap().remove(1);
        refused(&f, &l, "capture_not_listed");
        assert!(f.asked.borrow().is_empty(), "reason: fetched_before_listed");
        let (mut f, name) = fake(file.clone(), &file);
        f.capture.push(b'+');
        refused(&f, &list_of(&name, file.len() as u64, 300), "too_big");
        let (mut f, name) = fake(file.clone(), &file);
        f.capture.pop();
        refused(
            &f,
            &list_of(&name, file.len() as u64, 300),
            "capture_size_mismatch",
        );
    }

    #[test]
    fn windows_stages_no_aib_capture() {
        let tmp = tempfile::tempdir().unwrap();
        let file = build(V);
        let name = asset_name(V, "windows", "x86_64").unwrap();
        let (mut f, _) = fake(file.clone(), &file);
        f.sums = format!("{}  {name}\n", hex(&Sha256::digest(&file)));
        let mut l = list_of(&name, file.len() as u64, f.sums.len() as u64);
        l[0]["assets"].as_array_mut().unwrap().remove(1);
        let s = stage(&f, tmp.path(), &l, V, "windows", "x86_64")
            .expect("reason: capture_fetched_on_windows");
        assert_eq!(s.capture, None, "reason: capture_fetched_on_windows");
        assert_eq!(
            f.asked.borrow().len(),
            4,
            "reason: capture_fetched_on_windows"
        );
    }

    fn refused(f: &Fake, l: &Value, why: &str) {
        let tmp = tempfile::tempdir().unwrap();
        let old = tmp.path().join(STAGING).join("left-from-before");
        std::fs::create_dir_all(old.parent().unwrap()).unwrap();
        std::fs::write(&old, b"x").unwrap();
        let got = stage(f, tmp.path(), l, V, "macos", "aarch64");
        assert_eq!(
            got.as_ref().err().map(String::as_str),
            Some(why),
            "reason: not_refused {got:?}"
        );
        assert!(
            !tmp.path().join(STAGING).exists(),
            "{why}: staging left behind"
        );
    }

    #[test]
    fn a_wrong_sha256_leaves_nothing() {
        let file = build(V);
        let (f, name) = fake(file.clone(), b"another file");
        refused(
            &f,
            &list_of(&name, file.len() as u64, 200),
            "sha256_mismatch",
        );
    }

    #[test]
    fn a_wrong_version_mark_leaves_nothing() {
        let file = build("0.2.0-preview.13");
        let (f, name) = fake(file.clone(), &file);
        refused(
            &f,
            &list_of(&name, file.len() as u64, 200),
            "version_mismatch",
        );
    }

    #[test]
    fn a_wrong_size_leaves_nothing() {
        let file = build(V);
        let (f, name) = fake(file.clone(), &file);
        refused(
            &f,
            &list_of(&name, file.len() as u64 + 1, 200),
            "size_mismatch",
        );
    }

    #[test]
    fn a_redirect_elsewhere_leaves_nothing() {
        let file = build(V);
        let (mut f, name) = fake(file.clone(), &file);
        f.loc = "https://evil.example/x".into();
        refused(
            &f,
            &list_of(&name, file.len() as u64, 200),
            "redirect_not_allowed",
        );
        assert_eq!(
            f.asked.borrow().len(),
            1,
            "nothing fetched from a refused Location"
        );
    }

    #[test]
    fn a_name_missing_from_the_sums_leaves_nothing() {
        let file = build(V);
        let (mut f, name) = fake(file.clone(), &file);
        f.sums = format!("{}  aibd-other\n", "a".repeat(64));
        refused(&f, &list_of(&name, file.len() as u64, 200), "sum_missing");
    }

    #[test]
    fn an_unlisted_file_is_not_fetched() {
        let file = build(V);
        let (f, _) = fake(file.clone(), &file);
        refused(&f, &list_of("aibd-other", 10, 200), "asset_not_listed");
        assert!(f.asked.borrow().is_empty());
        let (f, name) = fake(file.clone(), &file);
        refused(&f, &list_of(&name, FILE_MAX + 1, 200), "asset_not_listed");
    }

    #[test]
    fn no_build_for_this_platform_fetches_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let file = build(V);
        let (f, name) = fake(file.clone(), &file);
        let l = list_of(&name, file.len() as u64, 200);
        let e = stage(&f, tmp.path(), &l, V, "linux", "x86_64").unwrap_err();
        assert_eq!(e, "no_build_for_this_platform");
        assert!(f.asked.borrow().is_empty());
    }

    #[test]
    fn the_legs_never_follow_a_redirect() {
        let out = Path::new("o");
        for a in [
            locate_args("https://x/", out),
            fetch_args("https://x/", 9, 9, out),
        ] {
            let a: Vec<String> = a.iter().map(|s| s.to_string_lossy().into_owned()).collect();
            let i = a.iter().position(|s| s == "--max-redirs").unwrap();
            assert_eq!(a[i + 1], "0", "reason: follows_redirect");
            assert!(!a.iter().any(|s| s == "-L" || s == "--location"));
            assert!(a.windows(2).any(|w| w[0] == "--proto" && w[1] == "=https"));
        }
    }

    /// Live (run by hand, `--ignored`): preview.11's own asset list from GitHub has no
    /// aib-capture, so on macOS it is refused before any download (2.0.0: never a new aibd
    /// without the aib-capture built for it); listed but not in its SHA256SUMS, also refused.
    #[test]
    #[ignore = "network: reads SHA256SUMS from GitHub"]
    fn live_preview_11_without_aib_capture_is_refused() {
        let v = "0.2.0-preview.11";
        let name = asset_name(v, "macos", "aarch64").unwrap();
        let mut l = json!([{
            "tag_name": format!("{TAG_PREFIX}{v}"), "draft": false,
            "assets": [{"name": name, "size": 31926464}, {"name": SUMS, "size": 692}],
        }]);
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(
            stage(&Curl, tmp.path(), &l, v, "macos", "aarch64").unwrap_err(),
            "capture_not_listed"
        );
        l[0]["assets"]
            .as_array_mut()
            .unwrap()
            .push(json!({"name": capture_name(v, "macos", "aarch64").unwrap(), "size": 1}));
        assert_eq!(
            stage(&Curl, tmp.path(), &l, v, "macos", "aarch64").unwrap_err(),
            "capture_sum_missing"
        );
    }
}
