//! W-10 (IFACE-w10-session-policy-c2f0b-1125 r5; 3e53b PRE-READ, f163c r4 / r5, fc7f9 #894):
//! the page sets up which AI programs this computer may open, without a terminal.
//!
//! - `GET /api/v1/session-policy`: the policy file's state (`loaded` / `missing` / `invalid`),
//!   the programs in force now, what a fresh look finds for `claude` / `codex` and of what
//!   kind, whether a policy could be written, and the file's path. Read again every time.
//! - act `session_policy_init`: write a policy with the native programs found, after a fresh
//!   owner check each time (the operation has no hold, a ticket is used once), then read it
//!   back and put it in force without a restart.
//!
//! The request names nothing (r1): the body is `type`, and `ticket` on the resend (r4); the
//! names are the fixed [`PROVIDERS`], the folders are aibd's own `PATH` plus the native
//! installers' `~/.local/bin`. What is written is what the owner approved: the file's text is
//! the ask's parameters, so a look that finds something else at the resend is not approved.
//!
//! A file already there, readable or not, is never replaced (r3: `policy_exists`); the page
//! says to remove it first. This is the same-user file `aibd ctl policy init` writes and
//! [`crate::allowlist`] documents as not a same-user boundary: the owner check stops the AI on
//! the page from pressing the button, not a local program from editing the file.

use crate::allowlist::{self, is_interpreter, kind_of, Kind, SessionPolicy};
use crate::api::AppState;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// The page act.
pub const KIND: &str = "session_policy_init";
/// The owner-check operation (one act, one check: no hold in [`crate::grants`]).
pub const OP: &str = "session_policy.init";
/// The only programs looked for; the request cannot name another. grok joined 11-28
/// (BUG-addai-picker B3: Grok showed 「這台沒設定」 because nothing ever looked for it); copilot
/// is an npm program and waits for its own design (node signer + pinned dist), agy for its pipe.
pub const PROVIDERS: [&str; 3] = ["claude", "codex", "grok"];

/// The providers that run through node as they install (Andy 11-28 17:07): copilot only,
/// looked for by [`look_node`], written with no signer.
pub const NODE_PROVIDERS: [&str; 1] = ["copilot"];

/// What the window and the page say for a node provider (3e53b REVIEW-addai 末段 1, 2).
pub const NODE_WORDS: &str = "Copilot 是用 node 跑的，沒有開發者簽章;AIB 只認它的安裝位置";

/// Every provider looked for: the native ones, then the node ones.
pub fn all_providers() -> impl Iterator<Item = &'static str> {
    PROVIDERS.into_iter().chain(NODE_PROVIDERS)
}

/// The name shown for a provider (the page's own table says the same).
pub fn brand(name: &str) -> Option<&'static str> {
    match name {
        "claude" => Some("Claude"),
        "codex" => Some("Codex"),
        "grok" => Some("Grok"),
        "copilot" => Some("Copilot"),
        _ => None,
    }
}

/// The window's top words for a policy text: the fixed names of its programs, in order (`None` when
/// one is not a fixed provider, so the window says only the operation's name).
pub fn brands_of(v: &Value) -> Option<String> {
    let names = v["programs"]
        .as_array()?
        .iter()
        .map(|p| p["name"].as_str().and_then(brand))
        .collect::<Option<Vec<_>>>()?;
    (!names.is_empty()).then(|| names.join("、"))
}

/// Whether the page may write a policy on this computer: Windows (W-10) and macOS (ebab8 11-26
/// 第四包: a Mac's first run needs no terminal), where every program found is first checked
/// against its maker's signature ([`signed`]) and the policy names that signer. Tests that set
/// [`test_search_dirs`] write on any platform.
pub fn writes_here() -> bool {
    cfg!(windows)
        || cfg!(target_os = "macos")
        || TEST_DIRS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some()
}

/// What a look found for one provider (IFACE r5 §1a `kind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LookKind {
    Native,
    /// An npm install: a `.cmd` / `.bat` / `.ps1` launcher, or a file that runs through node.
    Npm,
    Script,
    Interpreter,
    /// macOS: a native executable not signed by its maker's Team ID ([`signed`]).
    Unsigned,
    /// copilot's npm package in npm's global folder, with a node installed the official way
    /// ([`look_node`]): no signer to check (Andy 11-28 17:07; 3e53b REVIEW-addai 末段).
    Node,
    NotFound,
}

impl LookKind {
    pub fn word(self) -> &'static str {
        match self {
            LookKind::Native => "native",
            LookKind::Npm => "npm",
            LookKind::Script => "script",
            LookKind::Interpreter => "interpreter",
            LookKind::Unsigned => "unsigned",
            LookKind::Node => "node",
            LookKind::NotFound => "not_found",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Look {
    pub name: String,
    pub kind: LookKind,
    /// The file as found (not its real path: a version update that moves the target is
    /// followed, [`crate::allowlist::resolve`] resolves again on every spawn).
    pub path: Option<PathBuf>,
    /// Why it is not usable ("" when native).
    pub why: String,
    /// macOS: the Team ID its real file is signed with (checked, [`signed`]); written into the
    /// policy, so the owner approves it with the name and path (3e53b r1 i), and checked again
    /// at every seat open ([`crate::allowlist::resolve`], r2 乙).
    pub signer: Option<String>,
}

const SHIMS: [&str; 3] = ["cmd", "bat", "ps1"];

/// [`look_in`] with this platform's file names.
pub fn look(name: &str, dirs: &[PathBuf]) -> Look {
    if NODE_PROVIDERS.contains(&name) {
        // and where npm puts its links in the official places (aibd's PATH under launchd may
        // not name Homebrew's bin): `<root>/bin`, on Windows npm's global folder itself
        let places = allowlist::NodePlaces::here();
        let mut d = dirs.to_vec();
        // a test's own folders are all that is looked at (no machine's install)
        let tested = TEST_DIRS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some();
        if !tested && cfg!(windows) {
            d.extend(places.npm.iter().cloned());
            // WinGet's install and its links (f163c NARROW-copilot-install-ways)
            if let Some(l) = aib_sys::winshortcut::program_folder("LOCALAPPDATA") {
                d.push(l.join("GitHubCopilotCLI"));
                d.push(l.join("Microsoft").join("WinGet").join("Links"));
            }
        } else if !tested {
            d.extend(places.node.iter().map(|r| r.join("bin")));
        }
        return look_copilot(name, &d, cfg!(windows), &places);
    }
    look_in(name, dirs, cfg!(windows))
}

/// copilot by any of its maker's ways (f163c REVIEW-copilot-node L1: Homebrew cask, install
/// script, WinGet and the download are native; npm alone runs node): a native one as every
/// native provider ([`look_in`], its maker's signature checked); else the npm one
/// ([`look_node`]); else a native one whose signature AIB does not know, said so.
pub fn look_copilot(
    name: &str,
    dirs: &[PathBuf],
    windows: bool,
    places: &allowlist::NodePlaces,
) -> Look {
    let native = look_in(name, dirs, windows);
    if native.kind == LookKind::Native {
        return native;
    }
    // npm's install runs its platform package's native file (f163c NARROW-copilot-install-ways
    // andywin: npm-loader.js only spawns it): that file, its maker's signature checked as any
    // native's; found and refused, node never runs it instead
    let packaged = look_npm_native(name, dirs, windows, places, npm_platform());
    if packaged.kind != LookKind::NotFound {
        return packaged;
    }
    let node = look_node(name, dirs, windows, places);
    if node.kind == LookKind::Node || native.kind != LookKind::Unsigned {
        return node;
    }
    native
}

/// npm's names for this system and processor (`process.platform`, `process.arch`), which name
/// copilot's platform package `@github/copilot-<platform>-<arch>`.
pub fn npm_platform() -> (&'static str, &'static str) {
    let os = match std::env::consts::OS {
        "macos" => "darwin",
        "windows" => "win32",
        o => o,
    };
    let arch = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "x64",
        a => a,
    };
    (os, arch)
}

/// copilot's native file in the platform package beside npm's entry (`<os>`, `<arch>` as
/// [`npm_platform`]): the entry found as [`look_node`] finds it, in npm's global folder of
/// `places`; the file `copilot` (`copilot.exe` when `windows`) of
/// `@github/copilot-<os>-<arch>`, in the entry's own `node_modules` or beside it, its real file
/// still under the entry's `@github`; then taken as any native one is ([`check`]: on macOS
/// GitHub's Team ID). The path written is that file, never node or the entry. No entry, or no
/// package, is `NotFound`.
pub fn look_npm_native(
    name: &str,
    dirs: &[PathBuf],
    windows: bool,
    places: &allowlist::NodePlaces,
    (os, arch): (&str, &str),
) -> Look {
    let package = format!("{name}-{os}-{arch}");
    let file = if windows {
        format!("{name}.exe")
    } else {
        name.to_owned()
    };
    let mut first: Option<Look> = None;
    for d in dirs.iter().filter(|d| d.is_absolute()) {
        let listed = if windows {
            allowlist::COPILOT_ENTRY
                .iter()
                .fold(d.clone(), |p, part| p.join(part))
        } else {
            d.join(name)
        };
        let Ok(entry) = std::fs::canonicalize(&listed) else {
            continue;
        };
        if !allowlist::copilot_entry_in(&entry, places) {
            continue;
        }
        // …/node_modules/@github/copilot/npm-loader.js
        let (Some(own), Some(github)) = (entry.parent(), entry.parent().and_then(Path::parent))
        else {
            continue;
        };
        let spots = [
            own.join("node_modules").join("@github").join(&package),
            github.join(&package),
        ];
        for exe in spots.iter().map(|p| p.join(&file)).filter(|e| e.is_file()) {
            let inside = std::fs::canonicalize(&exe).is_ok_and(|r| r.starts_with(github));
            let looked = if inside {
                check(name, &exe)
            } else {
                Err((
                    LookKind::NotFound,
                    "copilot's platform package links out of npm's folder".to_string(),
                ))
            };
            match looked {
                Ok(signer) => {
                    return Look {
                        name: name.to_owned(),
                        kind: LookKind::Native,
                        path: Some(exe),
                        why: String::new(),
                        signer,
                    }
                }
                Err((kind, why)) if first.is_none() => {
                    first = Some(Look {
                        name: name.to_owned(),
                        kind: if kind == LookKind::NotFound {
                            LookKind::Unsigned
                        } else {
                            kind
                        },
                        why: format!("{}: {why}", exe.display()),
                        path: Some(exe),
                        signer: None,
                    });
                }
                Err(_) => {}
            }
        }
    }
    first.unwrap_or(Look {
        name: name.to_owned(),
        kind: LookKind::NotFound,
        path: None,
        why: "not found".into(),
        signer: None,
    })
}

/// copilot as npm installs it: in a folder of `dirs`, its link (`copilot`, to the package's
/// entry) or, when `windows`, its launcher (`copilot.cmd`, beside `node_modules`); taken when
/// the entry is in npm's global folder of `places` and a node of `places` is there to run it
/// (allowlist `copilot_entry_in`, `node_in`). The path written is the link, or on Windows the
/// entry file itself (the launcher is a script aibd never runs).
pub fn look_node(
    name: &str,
    dirs: &[PathBuf],
    windows: bool,
    places: &allowlist::NodePlaces,
) -> Look {
    let mut first: Option<Look> = None;
    for d in dirs.iter().filter(|d| d.is_absolute()) {
        let listed = if windows {
            let shim = d.join(format!("{name}.cmd"));
            if !shim.is_file() {
                continue;
            }
            allowlist::COPILOT_ENTRY
                .iter()
                .fold(d.clone(), |p, part| p.join(part))
        } else {
            d.join(name)
        };
        let Ok(real) = std::fs::canonicalize(&listed) else {
            continue;
        };
        let mut head = Vec::with_capacity(512);
        if std::fs::File::open(&real)
            .and_then(|f| f.take(512).read_to_end(&mut head))
            .is_err()
        {
            continue;
        }
        let kind = kind_of(&real, &head);
        if kind == Kind::Native && first.is_none() {
            // f163c REVIEW-copilot-node N3: a native copilot is not taken until its maker's Team
            // ID is in POLICY_TEAMS (as grok's); said so, not called an npm install
            first = Some(Look {
                name: name.to_owned(),
                kind: LookKind::Unsigned,
                why: format!(
                    "{}: a native copilot; AIB does not know its maker's signature yet",
                    listed.display()
                ),
                path: Some(listed),
                signer: None,
            });
            continue;
        }
        let why = if kind != Kind::Node {
            Some("not copilot's npm package")
        } else if !allowlist::copilot_entry_in(&real, places) {
            Some("not in npm's global folder of an official node install (Homebrew / nodejs.org)")
        } else if allowlist::node_in(places).is_none() {
            Some("no node installed the official way (Homebrew / nodejs.org)")
        } else {
            None
        };
        match why {
            None => {
                return Look {
                    name: name.to_owned(),
                    kind: LookKind::Node,
                    path: Some(listed),
                    why: String::new(),
                    signer: None,
                }
            }
            Some(why) if first.is_none() => {
                first = Some(Look {
                    name: name.to_owned(),
                    kind: LookKind::Npm,
                    why: format!("{}: {why}", listed.display()),
                    path: Some(listed),
                    signer: None,
                });
            }
            Some(_) => {}
        }
    }
    first.unwrap_or(Look {
        name: name.to_owned(),
        kind: LookKind::NotFound,
        path: None,
        why: "not found".into(),
        signer: None,
    })
}

/// The first `name` (`name.exe` when `windows`) in `dirs` that aibd's own gate would start:
/// an absolute folder, a native executable by its first bytes, not a shell / interpreter by
/// name. A launcher is never taken; it is only reported (an npm `claude.cmd` runs node, which
/// aibd refuses with `provider_install_unsupported`). Otherwise the first reason met.
pub fn look_in(name: &str, dirs: &[PathBuf], windows: bool) -> Look {
    let file = if windows {
        format!("{name}.exe")
    } else {
        name.to_owned()
    };
    let mut first: Option<Look> = None;
    for d in dirs.iter().filter(|d| d.is_absolute()) {
        let exe = d.join(&file);
        if exe.is_file() {
            match check(name, &exe) {
                Ok(signer) => {
                    return Look {
                        name: name.to_owned(),
                        kind: LookKind::Native,
                        path: Some(exe),
                        why: String::new(),
                        signer,
                    }
                }
                Err((kind, why)) => {
                    if first.is_none() {
                        first = Some(Look {
                            name: name.to_owned(),
                            kind,
                            why: format!("{}: {why}", exe.display()),
                            path: Some(exe),
                            signer: None,
                        });
                    }
                }
            }
        }
        for shim in SHIMS {
            let p = d.join(format!("{name}.{shim}"));
            if first.is_none() && p.is_file() {
                first = Some(Look {
                    name: name.to_owned(),
                    kind: LookKind::Npm,
                    why: format!(
                        "{}: a .{shim} launcher (npm installs run node, which aibd refuses); install the native {name}",
                        p.display()
                    ),
                    path: Some(p),
                    signer: None,
                });
            }
        }
    }
    first.unwrap_or(Look {
        name: name.to_owned(),
        kind: LookKind::NotFound,
        path: None,
        why: "not found".into(),
        signer: None,
    })
}

fn check(name: &str, exe: &Path) -> Result<Option<String>, (LookKind, String)> {
    let real = std::fs::canonicalize(exe)
        .map_err(|e| (LookKind::NotFound, format!("cannot resolve: {e}")))?;
    if is_interpreter(&real) || is_interpreter(exe) {
        return Err((LookKind::Interpreter, "a shell or interpreter".to_string()));
    }
    let mut head = Vec::with_capacity(512);
    std::fs::File::open(&real)
        .and_then(|f| f.take(512).read_to_end(&mut head))
        .map_err(|e| (LookKind::NotFound, format!("cannot read: {e}")))?;
    match kind_of(&real, &head) {
        Kind::Native => signed(name, &real).map_err(|why| (LookKind::Unsigned, why)),
        Kind::Script => Err((
            LookKind::Script,
            "a script, not a native executable".to_string(),
        )),
        Kind::Node => Err((
            LookKind::Npm,
            "runs through node; install the native build".to_string(),
        )),
    }
}

/// The signature a native program must carry before the page may write it (3e53b
/// PLAN-mac-firstrun r1 f g, r2 h3): on macOS its real file (`real`, links resolved) signed
/// through Apple's root by `name`'s Team ID ([`crate::provider_maker::policy_team`]), checked in
/// one codesign call with the requirement; a self-signed file or another team is refused, never
/// written with a warning. `Ok(Some(team))` on macOS; `Ok(None)` elsewhere (Windows policies
/// name no signer, as before).
pub fn signed(name: &str, real: &Path) -> Result<Option<String>, String> {
    if let Some(f) = *TEST_SIGNED.lock().unwrap_or_else(|e| e.into_inner()) {
        return f(name, real);
    }
    #[cfg(target_os = "macos")]
    {
        let team = crate::provider_maker::policy_team(name)
            .ok_or_else(|| "no maker known for this program".to_string())?;
        crate::provider_maker::mac_signed_by_team(real, team)
            .map(|()| Some(team.to_owned()))
            .map_err(|_| format!("not signed by its maker (Team ID {team})"))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (name, real);
        Ok(None)
    }
}

type SignedFn = fn(&str, &Path) -> Result<Option<String>, String>;
static TEST_SIGNED: Mutex<Option<SignedFn>> = Mutex::new(None);

/// Tests only: answer [`signed`] with `f` instead of codesign. Rust code sets it; no request,
/// file or env var can.
#[doc(hidden)]
pub fn test_signed(f: Option<SignedFn>) {
    *TEST_SIGNED.lock().unwrap_or_else(|e| e.into_inner()) = f;
}

static TEST_DIRS: Mutex<Option<Vec<PathBuf>>> = Mutex::new(None);

/// Tests only: look in these folders instead of `PATH` and `~/.local/bin`. Rust code sets it;
/// no request, file or env var can.
#[doc(hidden)]
pub fn test_search_dirs(dirs: Option<Vec<PathBuf>>) {
    *TEST_DIRS.lock().unwrap_or_else(|e| e.into_inner()) = dirs;
}

/// Where the providers are looked for: aibd's own `PATH`, then the native installers'
/// `~/.local/bin` (`%USERPROFILE%\.local\bin` on Windows), often not on `PATH`, then the
/// copies aibd itself placed under `data` ([`with_placed`]).
pub fn search_dirs(data: &Path) -> Vec<PathBuf> {
    if let Some(d) = TEST_DIRS.lock().unwrap_or_else(|e| e.into_inner()).clone() {
        return d;
    }
    with_placed(user_dirs(), data, aib_seatopen::measured::this_platform())
}

/// `dirs`, then aibd's own placed copies (L1 provider_fetch / L2, IFACE-provider-lifecycle
/// §3.4; ebab8 11-26 12:14 C): `<data>/providers/<name>/<version>/` for this platform's
/// measured rows only, never another folder under `providers/` (a version not in the table
/// is not run, Andy 11-26 02:3x). After the user's own folders: a native program the user
/// installed is the one they chose. The look still takes only a native executable there.
pub fn with_placed(mut dirs: Vec<PathBuf>, data: &Path, platform: Option<&str>) -> Vec<PathBuf> {
    let Some(platform) = platform else {
        return dirs;
    };
    if !data.is_absolute() {
        return dirs;
    }
    let placed = aib_seatopen::MEASURED
        .iter()
        .filter(|m| PROVIDERS.contains(&m.provider) && m.platform == platform)
        .filter_map(|m| {
            let d =
                crate::provider_fetch::placed_dir(data, &crate::provider_fetch::FetchRow::from(m));
            no_link_below(data, &d, m.provider).then_some(d)
        });
    dirs.extend(placed);
    dirs
}

/// 3e53b 11-26 12:16 / 12:2x: `data` itself, every folder from it down to `dir` (the four
/// levels L2's placed check reads: data, providers, provider, version) and the program in it
/// (either file name) are themselves and not links (a Windows junction counts as one); a part
/// that is missing is fine (nothing to find).
fn no_link_below(data: &Path, dir: &Path, provider: &str) -> bool {
    let Ok(rest) = dir.strip_prefix(data) else {
        return false;
    };
    let link = |p: &Path| std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink());
    if link(data) {
        return false;
    }
    let mut at = data.to_path_buf();
    for part in rest.components() {
        at.push(part);
        if link(&at) {
            return false;
        }
    }
    ![provider.to_owned(), format!("{provider}.exe")]
        .iter()
        .any(|f| link(&dir.join(f)))
}

/// c2f0b 11-26 12:27: at `session_policy_init`, before the owner is asked, a program found in
/// aibd's placed folder is exactly the measured one (L1 `verify_placed`: the whole file's
/// SHA-256 and size) or it counts as not found: the window asks the owner to approve that very
/// program. L2 checks it again at each open. `GET` (`full` false) checks only the size the
/// table names, so the page and the init agree on what is found without a full hash on every
/// read (3e53b REVIEW-polook r1 N1); only a same-size file with other bytes differs, and init
/// and L2 refuse that one.
pub fn placed_verified(
    looks: Vec<Look>,
    data: &Path,
    platform: Option<&str>,
    full: bool,
) -> Vec<Look> {
    looks
        .into_iter()
        .map(|l| {
            let Some(path) = l.path.clone().filter(|_| l.kind == LookKind::Native) else {
                return l;
            };
            let row = aib_seatopen::MEASURED
                .iter()
                .filter(|m| m.provider == l.name && Some(m.platform) == platform)
                .map(crate::provider_fetch::FetchRow::from)
                .find(|r| {
                    path.parent() == Some(crate::provider_fetch::placed_dir(data, r).as_path())
                });
            let Some(row) = row else {
                return l;
            };
            let ok = if full {
                crate::provider_fetch::verify_placed(&row, &path).is_ok()
            } else {
                std::fs::symlink_metadata(&path).is_ok_and(|m| m.len() == row.size)
            };
            if !ok {
                return Look {
                    name: l.name,
                    kind: LookKind::NotFound,
                    path: None,
                    signer: None,
                    why: format!(
                        "{}: not the measured {} {}",
                        path.display(),
                        row.provider,
                        row.version
                    ),
                };
            }
            l
        })
        .collect()
}

fn user_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    let home = if cfg!(windows) {
        std::env::var_os("USERPROFILE")
    } else {
        std::env::var_os("HOME")
    };
    if let Some(h) = home {
        dirs.push(PathBuf::from(h).join(".local").join("bin"));
    }
    dirs
}

/// The file aibd reads its policy from: `AIBD_SESSION_POLICY`, else the data folder's
/// [`allowlist::DEFAULT_POLICY_FILE`] (the same rule as [`crate::config`]).
pub fn policy_path(data: &Path) -> PathBuf {
    match std::env::var_os("AIBD_SESSION_POLICY") {
        Some(p) => PathBuf::from(p),
        None => data.join(allowlist::DEFAULT_POLICY_FILE),
    }
}

/// `missing` only when nothing is there (a link to nowhere is there); `invalid` when it
/// cannot be looked at or does not load.
pub fn file_state(p: &Path) -> &'static str {
    match std::fs::symlink_metadata(p) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => "missing",
        Err(_) => "invalid",
        Ok(_) => match allowlist::from_file(p) {
            Ok(_) => "loaded",
            Err(_) => "invalid",
        },
    }
}

/// Names that carry a key or a credential (Andy 11-26 02:0x via ebab8: a seat uses the login the
/// provider already has on this computer, and a policy the page writes passes no key). `aibd ctl
/// policy init` still lists them; a person who wants one adds it to the file by hand.
pub const KEY_ENV: [&str; 6] = [
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "AWS_ACCESS_KEY_ID",
    "AWS_SECRET_ACCESS_KEY",
    "AWS_SESSION_TOKEN",
    "GOOGLE_APPLICATION_CREDENTIALS",
];

fn is_key(name: &str) -> bool {
    KEY_ENV.iter().any(|k| k.eq_ignore_ascii_case(name))
}

/// The policy file's text for what `looks` found native (paths that are not UTF-8 are left
/// out), with the [`allowlist::PREFILL_ENV`] names that are set, but no [`KEY_ENV`]; `None` when no native one.
/// Checked with aibd's own parser: what is written is what aibd will load.
/// On macOS a written program without a signer writes nothing (r2 h3).
pub fn policy_text(looks: &[Look], is_set: impl Fn(&str) -> bool) -> Option<String> {
    let mut programs: Vec<Value> = Vec::new();
    for l in looks.iter().filter(|l| l.kind == LookKind::Native) {
        let Some(p) = l.path.as_ref().and_then(|p| p.to_str()) else {
            continue;
        };
        let mut o = json!({"name": l.name, "path": p});
        if let Some(t) = &l.signer {
            o["signer"] = json!(t);
        } else if cfg!(target_os = "macos") {
            // r2 h3: a Mac policy the page writes always names the signer; one without it
            // means the check did not run, so nothing is written at all
            return None;
        }
        programs.push(o);
    }
    // copilot as npm installs it: no signer on any system (allowlist: its places, not a signer)
    for l in looks
        .iter()
        .filter(|l| l.kind == LookKind::Node && NODE_PROVIDERS.contains(&l.name.as_str()))
    {
        let Some(p) = l.path.as_ref().and_then(|p| p.to_str()) else {
            continue;
        };
        programs.push(json!({"name": l.name, "path": p}));
    }
    if programs.is_empty() {
        return None;
    }
    let env = allowlist::prefill_env(|k| !is_key(k) && is_set(k));
    let text = json!({"programs": programs, "env": env}).to_string();
    allowlist::parse(&text).ok()?;
    Some(text)
}

/// Why nothing was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InitRefused {
    NoNative,
    Exists,
    WriteFailed,
}

impl InitRefused {
    pub fn code(self) -> &'static str {
        match self {
            InitRefused::NoNative => "policy_no_native",
            InitRefused::Exists => "policy_exists",
            InitRefused::WriteFailed => "policy_write_failed",
        }
    }
    fn status(self) -> StatusCode {
        match self {
            InitRefused::WriteFailed => StatusCode::INTERNAL_SERVER_ERROR,
            _ => StatusCode::CONFLICT,
        }
    }
    fn message(self) -> &'static str {
        match self {
            InitRefused::NoNative => "no native claude / codex executable found; nothing written",
            InitRefused::Exists => "a session policy file is already there; it is never replaced",
            InitRefused::WriteFailed => {
                "the policy could not be written and read back; nothing changed"
            }
        }
    }
}

static SEQ: AtomicU64 = AtomicU64::new(0);

/// Write `contents` to `path` only if nothing is there: a fresh temporary file beside it, then
/// a hard link (fails when `path` exists), then the temporary file removed. The folder is
/// created private when missing; on Windows the file takes that folder's owner-only ACL, on
/// POSIX it is 0600. `AlreadyExists` means something was there.
pub fn write_new(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    write_new_with(path, contents, |p| std::fs::remove_file(p))
}

/// [`write_new`] with the temporary file's removal handed in (tests make it fail). Once the
/// hard link is made the policy is written: a temporary file that cannot be removed (on
/// Windows an antivirus often holds a file just made) is logged and left, never a failure,
/// or the page would say nothing was written while the file is there and the next try
/// answers `policy_exists` (f163c REVIEW-w10-c2f0b-f163c-42d83daf L1).
pub(crate) fn write_new_with(
    path: &Path,
    contents: &[u8],
    remove: impl Fn(&Path) -> std::io::Result<()>,
) -> std::io::Result<()> {
    use std::fs::OpenOptions;
    use std::io::Write;
    #[cfg(unix)]
    use std::os::unix::fs::OpenOptionsExt;
    let bad = |m: &str| std::io::Error::new(std::io::ErrorKind::InvalidInput, m.to_owned());
    let parent = path.parent().ok_or_else(|| bad("policy has no parent"))?;
    if !parent.exists() {
        crate::platform::create_private_dir(parent)?;
    }
    let file_name = path
        .file_name()
        .ok_or_else(|| bad("policy has no file name"))?
        .to_string_lossy();
    let temporary = parent.join(format!(
        ".{file_name}.{}.{}.tmp",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(0o600);
    let mut file = options.open(&temporary)?;
    let written = file
        .write_all(contents)
        .and_then(|_| file.sync_all())
        .and_then(|_| std::fs::hard_link(&temporary, path));
    drop(file);
    let removed = remove(&temporary);
    written?;
    if let Err(e) = removed {
        tracing::warn!(error = %e, file = %temporary.display(), "policy written; its temporary file is left");
    }
    Ok(())
}

/// Write the policy and read it back the way aibd reads it at start. Never replaces a file
/// (r3); a file written but not loadable is removed again (3e53b condition 3).
pub fn write_and_load(path: &Path, text: &str) -> Result<SessionPolicy, InitRefused> {
    if !path.is_absolute() || allowlist::parse(text).is_err() {
        return Err(InitRefused::WriteFailed);
    }
    match std::fs::symlink_metadata(path) {
        Ok(_) => return Err(InitRefused::Exists),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err(InitRefused::WriteFailed),
    }
    match write_new(path, text.as_bytes()) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Err(InitRefused::Exists),
        Err(_) => return Err(InitRefused::WriteFailed),
    }
    loaded_as_written(path, text)
}

/// 3e53b L1 (REVIEW-w10 adbb97c6): what is put in force is the text the owner approved, never
/// the file read back (a same-user program could replace it between the link and the read).
/// The file is read back only to check it is that text and that aibd would load it at start
/// (owner, mode); otherwise it is removed and nothing changes.
pub fn loaded_as_written(path: &Path, text: &str) -> Result<SessionPolicy, InitRefused> {
    let same = std::fs::read(path).is_ok_and(|b| b == text.as_bytes());
    match (same, allowlist::from_file(path), allowlist::parse(text)) {
        (true, Ok(_), Ok(p)) => Ok(p),
        _ => {
            let _ = std::fs::remove_file(path);
            Err(InitRefused::WriteFailed)
        }
    }
}

/// `path` (links resolved) is npm's entry, which node runs: not a native file.
fn runs_by_node(path: &str) -> bool {
    let real = std::fs::canonicalize(path).unwrap_or_else(|_| PathBuf::from(path));
    real.file_name()
        .is_some_and(|f| f.eq_ignore_ascii_case(allowlist::COPILOT_ENTRY[3]))
}

/// The window's object line: the paths to be written, in order.
fn object_words(text: &str) -> String {
    let v: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    let programs = v["programs"].as_array().cloned().unwrap_or_default();
    let mut words = programs
        .iter()
        .filter_map(|p| p["path"].as_str())
        .collect::<Vec<_>>()
        .join("、");
    // 3e53b REVIEW-addai 末段 2: the owner reads in the system window that copilot has no signer;
    // only when it is node's (its entry written), not its native file
    if programs.iter().any(|p| {
        NODE_PROVIDERS.contains(&p["name"].as_str().unwrap_or_default())
            && p["path"].as_str().is_some_and(runs_by_node)
    }) {
        words.push_str(&format!("({NODE_WORDS})"));
    }
    words
}

fn refuse(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(json!({"code": code, "reason": code, "message": message,
                    "request_id": crate::guard::request_id()})),
    )
        .into_response()
}

fn refused(r: InitRefused) -> Response {
    refuse(r.status(), r.code(), r.message())
}

/// `GET /api/v1/session-policy` (r5 §1a + r3 `policy_path`): no window, read on every call.
pub async fn state(State(st): State<AppState>) -> Response {
    let data = crate::registry::data_of(&st);
    let path = policy_path(&data);
    let looked = tokio::task::spawn_blocking(move || {
        let dirs = search_dirs(&data);
        let found: Vec<Look> = all_providers().map(|n| look(n, &dirs)).collect();
        let found = placed_verified(found, &data, aib_seatopen::measured::this_platform(), false);
        (file_state(&path), found, path)
    })
    .await;
    let Ok((policy, found, path)) = looked else {
        return refuse(StatusCode::INTERNAL_SERVER_ERROR, "internal", "look failed");
    };
    let programs: Vec<String> = st
        .policy()
        .programs
        .iter()
        .map(|p| p.name.clone())
        .collect();
    let rows: Vec<Value> = found
        .iter()
        .map(|l| {
            json!({"name": l.name, "kind": l.kind.word(),
                   "path": l.path.as_ref().map(|p| p.to_string_lossy().into_owned()),
                   "signer": l.signer,
                   // why a provider found is not one aibd starts (fc7f9 / 3e53b REVIEW-cleanpage N6)
                   "why": l.why,
                   "words": (l.kind == LookKind::Node).then_some(NODE_WORDS)})
        })
        .collect();
    (
        StatusCode::OK,
        Json(json!({
            "policy": policy,
            "programs": programs,
            "found": rows,
            "can_write": writes_here()
                && found
                    .iter()
                    .any(|l| matches!(l.kind, LookKind::Native | LookKind::Node)),
            "policy_path": path.to_string_lossy(),
        })),
    )
        .into_response()
}

/// act `session_policy_init` (r2 / r4): the caller checked it is the built-in page.
pub async fn init(st: &AppState, body: Value, by: String) -> Response {
    // r4: `type`, and the ticket on the resend; anything else is not this act
    let Some(o) = body.as_object() else {
        return refuse(
            StatusCode::BAD_REQUEST,
            "policy_bad_request",
            "body must be an object",
        );
    };
    if o.keys().any(|k| k != "type" && k != "ticket") {
        return refuse(
            StatusCode::BAD_REQUEST,
            "policy_bad_request",
            "only type, and ticket on the resend",
        );
    }
    let ticket = match o.get("ticket") {
        None => None,
        Some(Value::String(t)) => Some(t.clone()),
        Some(_) => {
            return refuse(
                StatusCode::BAD_REQUEST,
                "policy_bad_request",
                "ticket is a string",
            )
        }
    };
    if !writes_here() {
        return refuse(
            StatusCode::CONFLICT,
            InitRefused::NoNative.code(),
            "this computer's policy is written by `aibd ctl policy init`",
        );
    }
    let data = crate::registry::data_of(st);
    let path = policy_path(&data);
    let p2 = path.clone();
    let looked = tokio::task::spawn_blocking(move || {
        let exists = !matches!(std::fs::symlink_metadata(&p2),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound);
        let dirs = search_dirs(&data);
        let found: Vec<Look> = all_providers().map(|n| look(n, &dirs)).collect();
        let found = placed_verified(found, &data, aib_seatopen::measured::this_platform(), true);
        (
            exists,
            policy_text(&found, |k| std::env::var_os(k).is_some()),
        )
    })
    .await;
    let Ok((exists, text)) = looked else {
        return refused(InitRefused::WriteFailed);
    };
    if exists {
        return refused(InitRefused::Exists);
    }
    let Some(text) = text else {
        return refused(InitRefused::NoNative);
    };
    // the owner approves this very text (its sha is the parameters'); a look at the resend
    // that finds something else is another ask
    let ask = crate::owner_ok::Ask {
        category: aib_approve::category::Category::Command,
        operation: OP,
        resource: object_words(&text),
        params: text.clone().into_bytes(),
        by,
    };
    match ticket {
        None => return crate::repos::asked(&ask),
        Some(t) => {
            if !crate::owner_ok::approved_for(&t, &ask) {
                return crate::repos::not_approved();
            }
        }
    }
    let written = tokio::task::spawn_blocking(move || write_and_load(&path, &text)).await;
    match written {
        Ok(Ok(policy)) => {
            let policy = Arc::new(policy);
            st.sessions.set_policy(policy.clone());
            crate::preview::replace_parent_policy(policy.clone());
            let programs: Vec<String> = policy.programs.iter().map(|p| p.name.clone()).collect();
            (
                StatusCode::OK,
                Json(json!({"done": true, "policy": "loaded", "programs": programs})),
            )
                .into_response()
        }
        Ok(Err(r)) => refused(r),
        Err(_) => refused(InitRefused::WriteFailed),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn file(d: &Path, name: &str, body: &[u8]) {
        std::fs::write(d.join(name), body).unwrap();
    }

    /// Stands in for codesign: a file with `UNSIGNED` in it is refused; otherwise signed by a
    /// made-up Team ID on macOS, no signer elsewhere (as [`signed`] answers there).
    fn fake_signed(_: &str, real: &Path) -> Result<Option<String>, String> {
        if std::fs::read(real)
            .unwrap_or_default()
            .windows(8)
            .any(|w| w == b"UNSIGNED")
        {
            return Err("not signed by its maker (Team ID TESTTEAM00)".into());
        }
        Ok(cfg!(target_os = "macos").then(|| "TESTTEAM00".to_owned()))
    }

    fn hook() {
        test_signed(Some(fake_signed));
    }

    /// WIN4-3 (moved from ctl.rs with the look): a launcher, a node script named `.exe`, a text
    /// file are never taken; a PE is.
    #[test]
    fn a_look_takes_only_a_native_executable() {
        hook();
        let d = tempfile::tempdir().unwrap();
        let dirs = vec![d.path().to_path_buf()];
        assert_eq!(look_in("claude", &dirs, true).kind, LookKind::NotFound);
        file(d.path(), "claude.cmd", b"@\"%~dp0\\node.exe\" cli.js %*");
        let l = look_in("claude", &dirs, true);
        assert_eq!(l.kind, LookKind::Npm, "{l:?}");
        assert!(l.why.contains("claude.cmd"), "{l:?}");
        file(d.path(), "claude.exe", b"#!/usr/bin/env node\n");
        let l = look_in("claude", &dirs, true);
        assert_eq!(l.kind, LookKind::Npm, "reason: node_script_taken {l:?}");
        assert!(l.why.contains("node"), "{l:?}");
        file(d.path(), "claude.exe", b"echo hi\r\n");
        assert_eq!(look_in("claude", &dirs, true).kind, LookKind::Script);
        file(d.path(), "claude.exe", b"MZ\x90\x00");
        let l = look_in("claude", &dirs, true);
        assert_eq!(l.kind, LookKind::Native, "{l:?}");
        assert_eq!(l.path, Some(d.path().join("claude.exe")));
    }

    /// ebab8 11-26 12:14 C: the copy L1 / L2 placed is found after the user's own folders,
    /// only in a measured version's folder of this platform.
    #[test]
    fn aibds_placed_copy_is_looked_for_after_the_users_folders_and_only_a_measured_one() {
        let d = tempfile::tempdir().unwrap();
        let data = d.path().join("data");
        let user = d.path().join("user");
        std::fs::create_dir_all(&user).unwrap();
        assert_eq!(
            with_placed(vec![user.clone()], &data, Some("win32-x64")),
            vec![
                user.clone(),
                data.join("providers").join("claude").join("2.1.326")
            ],
            "reason: placed_dirs"
        );
        assert_eq!(
            with_placed(vec![user.clone()], &data, None),
            vec![user.clone()],
            "reason: no_platform"
        );
        let placed = data.join("providers").join("claude").join("2.1.326");
        let other = data.join("providers").join("claude").join("9.9.9");
        std::fs::create_dir_all(&placed).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        file(&other, "claude.exe", b"MZ\x90\x00");
        let dirs = with_placed(vec![user.clone()], &data, Some("win32-x64"));
        assert_eq!(
            look_in("claude", &dirs, true).kind,
            LookKind::NotFound,
            "reason: unmeasured_version_taken"
        );
        file(&placed, "claude.exe", b"MZ\x90\x00");
        let l = look_in("claude", &dirs, true);
        assert_eq!(
            l.path,
            Some(placed.join("claude.exe")),
            "reason: placed_not_found {l:?}"
        );
        file(&user, "claude.exe", b"MZ\x90\x00");
        let l = look_in("claude", &dirs, true);
        assert_eq!(
            l.path,
            Some(user.join("claude.exe")),
            "reason: user_not_first {l:?}"
        );
    }

    /// 3e53b 11-26 12:16: a relative data folder adds nothing.
    #[test]
    fn a_relative_data_folder_adds_no_placed_folder() {
        let user = vec![PathBuf::from("/u")];
        assert_eq!(
            with_placed(user.clone(), Path::new("data"), Some("win32-x64")),
            user,
            "reason: relative_placed"
        );
    }

    /// 3e53b 11-26 12:16: a placed folder (any level below data) or its program that is a
    /// link is never looked in.
    #[cfg(unix)]
    #[test]
    fn a_placed_folder_or_program_that_is_a_link_is_not_looked_in() {
        use std::os::unix::fs::symlink;
        let d = tempfile::tempdir().unwrap();
        let elsewhere = d.path().join("elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        file(&elsewhere, "claude.exe", b"MZ\x90\x00");
        let only = |data: &Path| with_placed(Vec::new(), data, Some("win32-x64"));
        // the version folder is a link
        let a = d.path().join("a");
        std::fs::create_dir_all(a.join("providers").join("claude")).unwrap();
        symlink(
            &elsewhere,
            a.join("providers").join("claude").join("2.1.326"),
        )
        .unwrap();
        assert_eq!(only(&a), Vec::<PathBuf>::new(), "reason: link_folder");
        // a folder on the way (providers) is a link
        let b = d.path().join("b");
        let real = d.path().join("real-providers");
        std::fs::create_dir_all(real.join("claude").join("2.1.326")).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        symlink(&real, b.join("providers")).unwrap();
        assert_eq!(only(&b), Vec::<PathBuf>::new(), "reason: link_on_the_way");
        // the program is a link
        let c = d.path().join("c");
        let v = c.join("providers").join("claude").join("2.1.326");
        std::fs::create_dir_all(&v).unwrap();
        symlink(elsewhere.join("claude.exe"), v.join("claude.exe")).unwrap();
        assert_eq!(only(&c), Vec::<PathBuf>::new(), "reason: link_program");
        std::fs::remove_file(v.join("claude.exe")).unwrap();
        file(&v, "claude.exe", b"MZ\x90\x00");
        assert_eq!(only(&c), vec![v.clone()], "reason: plain_placed");
        // data itself is a link
        let e = d.path().join("e");
        symlink(&c, &e).unwrap();
        assert_eq!(only(&e), Vec::<PathBuf>::new(), "reason: link_data");
    }

    /// 3e53b 11-26 12:2x: what the policy names is the placed path as written,
    /// `<data>/providers/<provider>/<version>/<program>` (not a resolved or other name), so
    /// L2's placed check at the open compares the same text.
    #[test]
    fn the_policy_names_the_placed_program_by_its_placed_path() {
        let d = tempfile::tempdir().unwrap();
        let data = d.path().join("data");
        let m = aib_seatopen::measured_for("claude", "win32-x64").unwrap();
        let placed =
            crate::provider_fetch::placed_dir(&data, &crate::provider_fetch::FetchRow::from(m));
        std::fs::create_dir_all(&placed).unwrap();
        file(&placed, "claude.exe", b"MZ\x90\x00");
        let dirs = with_placed(Vec::new(), &data, Some("win32-x64"));
        let text = policy_text(&[look_in("claude", &dirs, true)], |_| false).unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            v["programs"][0]["path"].as_str(),
            placed.join("claude.exe").to_str(),
            "reason: placed_path_literal"
        );
    }

    /// c2f0b 11-26 12:27: at init a placed program that is not the measured file is not
    /// found (the owner is never asked about it); a program in the user's own folder is left
    /// as the look found it.
    #[test]
    fn at_init_a_placed_program_must_be_the_measured_file() {
        let d = tempfile::tempdir().unwrap();
        let data = d.path().join("data");
        let m = aib_seatopen::measured_for("claude", "win32-x64").unwrap();
        let placed =
            crate::provider_fetch::placed_dir(&data, &crate::provider_fetch::FetchRow::from(m));
        std::fs::create_dir_all(&placed).unwrap();
        file(&placed, "claude.exe", b"MZ\x90\x00");
        let dirs = with_placed(Vec::new(), &data, Some("win32-x64"));
        let found = vec![look_in("claude", &dirs, true)];
        assert_eq!(found[0].kind, LookKind::Native);
        let v = placed_verified(found.clone(), &data, Some("win32-x64"), false);
        assert_eq!(v[0].kind, LookKind::NotFound, "reason: placed_size {v:?}");
        let v = placed_verified(found, &data, Some("win32-x64"), true);
        assert_eq!(
            v[0].kind,
            LookKind::NotFound,
            "reason: placed_unverified {v:?}"
        );
        assert_eq!(v[0].path, None, "{v:?}");
        assert!(
            v[0].why.contains("not the measured claude 2.1.326"),
            "{v:?}"
        );
        assert_eq!(
            policy_text(&v, |_| false),
            None,
            "reason: placed_unverified"
        );
        let user = d.path().join("user");
        std::fs::create_dir_all(&user).unwrap();
        file(&user, "claude.exe", b"MZ\x90\x00");
        let found = vec![look_in("claude", std::slice::from_ref(&user), true)];
        let v = placed_verified(found, &data, Some("win32-x64"), true);
        assert_eq!(
            v[0].path,
            Some(user.join("claude.exe")),
            "reason: user_checked {v:?}"
        );
    }

    #[test]
    fn a_relative_folder_is_never_looked_in() {
        hook();
        let d = tempfile::tempdir().unwrap();
        file(d.path(), "claude", b"\x7fELF");
        let rel = vec![PathBuf::from("relative-dir")];
        assert_eq!(look_in("claude", &rel, false).kind, LookKind::NotFound);
        let abs = vec![d.path().to_path_buf()];
        assert_eq!(look_in("claude", &abs, false).kind, LookKind::Native);
    }

    #[test]
    fn only_native_programs_are_written_and_none_writes_nothing() {
        let native = Look {
            name: "claude".into(),
            kind: LookKind::Native,
            path: Some(PathBuf::from(if cfg!(windows) {
                "C:\\Users\\x\\.local\\bin\\claude.exe"
            } else {
                "/home/x/.local/bin/claude"
            })),
            why: String::new(),
            signer: cfg!(target_os = "macos").then(|| "TESTTEAM00".to_owned()),
        };
        let npm = Look {
            name: "codex".into(),
            kind: LookKind::Npm,
            path: Some(PathBuf::from(if cfg!(windows) {
                "C:\\npm\\codex.cmd"
            } else {
                "/npm/codex"
            })),
            why: "npm".into(),
            signer: None,
        };
        let t = policy_text(&[native.clone(), npm.clone()], |_| false).unwrap();
        let p = allowlist::parse(&t).unwrap();
        assert_eq!(p.programs.len(), 1, "reason: npm_written {t}");
        assert_eq!(p.programs[0].name, "claude");
        assert_eq!(
            policy_text(&[npm], |_| false),
            None,
            "reason: nothing_native_written"
        );
        assert_eq!(object_words(&t), native.path.unwrap().to_str().unwrap());
    }

    /// 3e53b PLAN-mac-firstrun r1 f g / r2 h3: a native file its maker did not sign is reported
    /// as unsigned and never written; a Mac policy names the signer the owner approves, and a
    /// Mac look without one writes nothing.
    #[test]
    fn an_unsigned_program_is_never_written_and_a_mac_policy_names_its_signer() {
        hook();
        let d = tempfile::tempdir().unwrap();
        let dirs = vec![d.path().to_path_buf()];
        file(d.path(), "claude", b"\x7fELF UNSIGNED");
        let l = look_in("claude", &dirs, false);
        assert_eq!(l.kind, LookKind::Unsigned, "reason: unsigned_taken {l:?}");
        assert_eq!(l.kind.word(), "unsigned");
        assert!(l.why.contains("TESTTEAM00"), "{l:?}");
        assert_eq!(l.signer, None);
        assert_eq!(
            policy_text(&[l], |_| false),
            None,
            "reason: unsigned_written"
        );

        file(d.path(), "claude", b"\x7fELF");
        let l = look_in("claude", &dirs, false);
        assert_eq!(l.kind, LookKind::Native, "{l:?}");
        let t = policy_text(std::slice::from_ref(&l), |_| false).unwrap();
        let p = allowlist::parse(&t).unwrap();
        if cfg!(target_os = "macos") {
            assert_eq!(p.programs[0].signer.as_deref(), Some("TESTTEAM00"), "{t}");
            let bare = Look { signer: None, ..l };
            assert_eq!(
                policy_text(&[bare], |_| false),
                None,
                "reason: mac_policy_without_signer"
            );
        } else {
            assert_eq!(p.programs[0].signer, None, "{t}");
        }
    }

    #[test]
    fn a_file_already_there_is_never_replaced_and_a_bad_one_is_removed() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("session-policy.json");
        let good = format!(
            r#"{{"programs":[{{"name":"claude","path":"{}"}}],"env":[]}}"#,
            d.path()
                .join("claude")
                .to_str()
                .unwrap()
                .replace('\\', "\\\\")
        );
        std::fs::write(&p, b"not json").unwrap();
        assert_eq!(write_and_load(&p, &good), Err(InitRefused::Exists));
        assert_eq!(
            std::fs::read(&p).unwrap(),
            b"not json",
            "reason: overwritten"
        );
        std::fs::remove_file(&p).unwrap();
        let loaded = write_and_load(&p, &good).unwrap();
        assert_eq!(loaded.programs[0].name, "claude");
        assert_eq!(file_state(&p), "loaded");
        assert_eq!(write_and_load(&p, &good), Err(InitRefused::Exists));
        let left: Vec<_> = std::fs::read_dir(d.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name())
            .collect();
        assert_eq!(left.len(), 1, "reason: temporary_left {left:?}");
        assert_eq!(
            write_and_load(&d.path().join("other.json"), "{}x"),
            Err(InitRefused::WriteFailed)
        );
        assert!(!d.path().join("other.json").exists());
    }

    /// Andy 11-26 02:0x: the page writes no key name, even when aibd has the variable set; the
    /// names that are not keys (a proxy) are kept.
    #[test]
    fn a_policy_the_page_writes_names_no_key() {
        let l = Look {
            name: "claude".into(),
            kind: LookKind::Native,
            path: Some(std::env::temp_dir().join("claude")),
            why: String::new(),
            signer: cfg!(target_os = "macos").then(|| "TESTTEAM00".to_owned()),
        };
        let t = policy_text(&[l], |_| true).unwrap();
        let p = allowlist::parse(&t).unwrap();
        for k in KEY_ENV {
            assert!(
                !p.env.iter().any(|e| e.eq_ignore_ascii_case(k)),
                "reason: key_name_written {k} {t}"
            );
        }
        assert!(
            p.env.iter().any(|e| e == "HTTPS_PROXY"),
            "reason: proxy_dropped {t}"
        );
    }

    /// 3e53b L1: a file swapped between the write and the read back is not put in force (nor
    /// kept); the approved text is what aibd uses.
    #[test]
    fn only_the_approved_text_is_put_in_force() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("session-policy.json");
        let one = |name: &str| {
            format!(
                r#"{{"programs":[{{"name":"{name}","path":"{}"}}],"env":[]}}"#,
                d.path().join(name).to_str().unwrap().replace('\\', "\\\\")
            )
        };
        std::fs::write(&p, one("codex")).unwrap();
        assert_eq!(
            loaded_as_written(&p, &one("claude")),
            Err(InitRefused::WriteFailed),
            "reason: swapped_file_in_force"
        );
        assert!(!p.exists(), "reason: swapped_file_kept");
        std::fs::write(&p, one("claude")).unwrap();
        let got = loaded_as_written(&p, &one("claude")).unwrap();
        assert_eq!(got.programs[0].name, "claude");
    }

    /// r3 at the lowest layer: even with the checks above it gone, the write itself never
    /// replaces a file, and leaves no temporary file behind.
    #[test]
    fn write_new_never_replaces_a_file() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("session-policy.json");
        std::fs::write(&p, b"theirs").unwrap();
        let e = write_new(&p, b"ours").unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists, "{e}");
        assert_eq!(std::fs::read(&p).unwrap(), b"theirs", "reason: replaced");
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 1);
        let q = d.path().join("sub").join("new.json");
        write_new(&q, b"ours").unwrap();
        assert_eq!(std::fs::read(&q).unwrap(), b"ours");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&q).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "reason: policy_readable_by_others");
        }
    }

    #[test]
    fn a_temporary_file_held_by_someone_else_is_no_failure() {
        // f163c L1: on Windows an antivirus often holds the file just made
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("session-policy.json");
        let held = |_: &Path| Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
        write_new_with(&p, b"ours", held).expect("reason: written_policy_reported_failed");
        assert_eq!(std::fs::read(&p).unwrap(), b"ours");
        // the link already there still refuses, whatever the removal does
        let e = write_new_with(&p, b"again", held).unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists, "{e}");
        assert_eq!(std::fs::read(&p).unwrap(), b"ours", "reason: replaced");
    }

    #[test]
    fn the_state_tells_missing_from_invalid() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("session-policy.json");
        assert_eq!(file_state(&p), "missing");
        std::fs::write(&p, b"{").unwrap();
        assert_eq!(file_state(&p), "invalid");
    }

    /// Andy 11-28 17:07 + 3e53b REVIEW-addai 末段 1–3: copilot as npm installs it is found as
    /// `node` (its link; on Windows its entry beside the launcher) when its package is in npm's
    /// folder of an official place and an official node is there; written with no signer on any
    /// system, the window saying it has none; out of the place it is `npm` and not written.
    #[cfg(unix)]
    #[test]
    fn copilot_as_npm_installs_it_is_found_and_written_with_no_signer() {
        let t = tempfile::tempdir().unwrap();
        let r = std::fs::canonicalize(t.path()).unwrap();
        let put = |p: &Path, body: &[u8]| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, body).unwrap();
        };
        let node = r.join("node").join("bin").join("node");
        put(&node, b"\xcf\xfa\xed\xfe\0\0\0\0");
        let lib = r.join("npm").join("lib");
        let entry = allowlist::COPILOT_ENTRY
            .iter()
            .fold(lib.clone(), |p, part| p.join(part));
        put(&entry, b"#!/usr/bin/env node\n");
        let bin = r.join("npm").join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::os::unix::fs::symlink(&entry, bin.join("copilot")).unwrap();
        let places = allowlist::NodePlaces {
            candidates: vec![node],
            node: vec![r.join("node")],
            npm: vec![lib.clone()],
        };
        let l = look_node("copilot", &[bin.clone()], false, &places);
        assert_eq!(l.kind, LookKind::Node, "reason: copilot_not_found {l:?}");
        assert_eq!(l.path.as_deref(), Some(bin.join("copilot").as_path()));
        assert_eq!(l.kind.word(), "node");
        let text = policy_text(std::slice::from_ref(&l), |_| false).expect("written");
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["programs"][0]["name"], "copilot");
        assert!(v["programs"][0].get("signer").is_none());
        assert!(
            object_words(&text).contains(NODE_WORDS),
            "reason: window_hides_no_signer"
        );
        // Windows: the launcher beside node_modules, the entry written
        let w = look_node(
            "copilot",
            &[lib.clone()],
            true,
            &allowlist::NodePlaces {
                npm: vec![lib.clone()],
                ..places.clone()
            },
        );
        assert_eq!(w.kind, LookKind::NotFound, "no launcher, nothing");
        put(&lib.join("copilot.cmd"), b"@node x");
        let w = look_node("copilot", &[lib.clone()], true, &places);
        assert_eq!(w.kind, LookKind::Node, "{w:?}");
        assert_eq!(w.path.as_deref(), Some(entry.as_path()));
        // out of the place: npm, and nothing written
        let away = allowlist::NodePlaces {
            npm: vec![r.join("elsewhere")],
            ..places
        };
        std::fs::create_dir_all(r.join("elsewhere")).unwrap();
        let o = look_node("copilot", &[bin], false, &away);
        assert_eq!(
            o.kind,
            LookKind::Npm,
            "reason: copilot_taken_outside_its_place"
        );
        assert!(policy_text(&[o], |_| false).is_none());
    }

    /// f163c REVIEW-copilot-node L1: copilot installed natively (Homebrew cask, script, WinGet)
    /// is found as a native program, before and instead of the npm one.
    #[cfg(unix)]
    #[test]
    fn a_native_copilot_is_found_before_the_npm_one() {
        hook();
        let t = tempfile::tempdir().unwrap();
        let d = std::fs::canonicalize(t.path()).unwrap();
        std::fs::write(d.join("copilot"), b"\x7fELF\x02\x01\x01\0").unwrap();
        let places = allowlist::NodePlaces {
            candidates: vec![],
            node: vec![],
            npm: vec![],
        };
        let l = look_copilot("copilot", &[d.clone()], false, &places);
        assert_eq!(
            l.kind,
            LookKind::Native,
            "reason: native_copilot_not_found {l:?}"
        );
        assert_eq!(l.path.as_deref(), Some(d.join("copilot").as_path()));
    }

    /// f163c NARROW-copilot-install-ways (andywin) + this Mac: npm's copilot is GitHub's signed
    /// native file in `@github/copilot-<os>-<arch>`, npm-loader.js only spawning it. That file is
    /// found and written (its maker's signature checked), never node or the entry, with no
    /// node-words; in the entry's own node_modules or beside it. Signed by another, it is
    /// refused and node does not run it instead; a package linking out of npm's folder is
    /// refused.
    #[cfg(unix)]
    #[test]
    fn npm_s_copilot_runs_its_own_signed_native_file_not_node() {
        hook();
        let t = tempfile::tempdir().unwrap();
        let r = std::fs::canonicalize(t.path()).unwrap();
        let put = |p: &Path, body: &[u8]| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, body).unwrap();
        };
        let node = r.join("node").join("bin").join("node");
        put(&node, b"\xcf\xfa\xed\xfe\0\0\0\0");
        let lib = r.join("npm").join("lib");
        let entry = allowlist::COPILOT_ENTRY
            .iter()
            .fold(lib.clone(), |p, part| p.join(part));
        put(&entry, b"#!/usr/bin/env node\n");
        let bin = r.join("npm").join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::os::unix::fs::symlink(&entry, bin.join("copilot")).unwrap();
        let places = allowlist::NodePlaces {
            candidates: vec![node],
            node: vec![r.join("node")],
            npm: vec![lib.clone()],
        };
        let at = npm_platform();
        let package = format!("copilot-{}-{}", at.0, at.1);
        let own = entry.parent().unwrap();
        let nested = own
            .join("node_modules")
            .join("@github")
            .join(&package)
            .join("copilot");
        put(&nested, b"\xcf\xfa\xed\xfe\0\0\0\0");
        let l = look_npm_native("copilot", &[bin.clone()], false, &places, at);
        assert_eq!(
            l.kind,
            LookKind::Native,
            "reason: npm_native_not_found {l:?}"
        );
        assert_eq!(l.path.as_deref(), Some(nested.as_path()));
        let text = policy_text(std::slice::from_ref(&l), |_| false).expect("written");
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["programs"][0]["path"], nested.to_str().unwrap());
        assert!(
            !object_words(&text).contains(NODE_WORDS),
            "reason: native_said_node"
        );
        // another system's package is not this one's
        let other = look_npm_native("copilot", &[bin.clone()], false, &places, ("plan9", "mips"));
        assert_eq!(other.kind, LookKind::NotFound, "{other:?}");
        // beside the entry (npm hoisting it)
        std::fs::remove_file(&nested).unwrap();
        let beside = own.parent().unwrap().join(&package).join("copilot");
        put(&beside, b"\xcf\xfa\xed\xfe\0\0\0\0");
        let b = look_npm_native("copilot", &[bin.clone()], false, &places, at);
        assert_eq!(b.kind, LookKind::Native, "{b:?}");
        assert_eq!(b.path.as_deref(), Some(beside.as_path()));
        // signed by another: refused, and node does not run it instead
        put(&beside, b"\xcf\xfa\xed\xfe\0\0\0\0UNSIGNED");
        let u = look_npm_native("copilot", &[bin.clone()], false, &places, at);
        assert_eq!(
            u.kind,
            LookKind::Unsigned,
            "reason: unsigned_npm_native_taken {u:?}"
        );
        let c = look_copilot("copilot", &[bin.clone()], false, &places);
        assert_ne!(
            c.kind,
            LookKind::Node,
            "reason: node_runs_refused_native {c:?}"
        );
        // the package a link out of npm's folder: refused
        std::fs::remove_file(&beside).unwrap();
        let away = r.join("away").join("copilot");
        put(&away, b"\xcf\xfa\xed\xfe\0\0\0\0");
        std::os::unix::fs::symlink(&away, &beside).unwrap();
        let o = look_npm_native("copilot", &[bin], false, &places, at);
        assert_ne!(
            o.kind,
            LookKind::Native,
            "reason: npm_native_linked_out_taken {o:?}"
        );
    }
}
