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
/// is looked for by the page only ([`COPILOT`]); agy (Antigravity, Google LLC EQHXZ8M8AV,
/// codesign checked on 1.5.19 08de5 11-28) joined with its pipe (B4).
pub const PROVIDERS: [&str; 4] = ["claude", "codex", "grok", "agy"];

/// copilot, looked for as a native program too but also inside npm's install
/// ([`look_copilot`]): npm's `npm-loader.js` only spawns its platform package's native file,
/// GitHub-signed (f163c NARROW-copilot-install-ways; 3e53b REVIEW-copilotnode r4 N1: node never
/// runs it). Not in [`PROVIDERS`]: `aibd ctl policy init` does not look for it.
pub const COPILOT: &str = "copilot";

/// Whether a program found opens a seat on this system (`windows` as `cfg!(windows)`): not
/// copilot on Windows, whose seat home is refused there until measured
/// (`copilot_home_unverified_on_windows`, DESIGN-copilot-win-home-6770f-1128); so it is not
/// written, not added and not counted as writable, and Andy is not asked to approve a program
/// that cannot start (3e53b 11-28).
pub fn opens_on(name: &str, windows: bool) -> bool {
    !(windows && name == COPILOT)
}

/// Why [`opens_on`] says no, for the page's row.
pub const NOT_ON_WINDOWS: &str =
    "Windows 上還不能開 Copilot 席(copilot_home_unverified_on_windows)";

/// Every provider looked for: [`PROVIDERS`], then [`COPILOT`].
pub fn all_providers() -> impl Iterator<Item = &'static str> {
    PROVIDERS.into_iter().chain([COPILOT])
}

/// copilot's entry file in npm's global folder, from `node_modules` down.
pub const COPILOT_ENTRY: [&str; 4] = ["node_modules", "@github", "copilot", "npm-loader.js"];

/// Where npm's global folder (`npm`) and its links (`bin`) are when node is installed the
/// official way: macOS Homebrew (`/opt/homebrew`, `/usr/local` on Intel) and the nodejs.org
/// installer (`/usr/local`); Windows npm's folder in the profile (`%APPDATA%\npm`, both);
/// Linux `/usr/local` and `/usr`. Not a defence: the same user writes these folders; they keep
/// a package of somewhere else (a link into the home folder) from being taken, and copilot's
/// native file is then checked as any native one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NpmPlaces {
    pub npm: Vec<PathBuf>,
    pub bin: Vec<PathBuf>,
}

impl NpmPlaces {
    pub fn here() -> NpmPlaces {
        if cfg!(windows) {
            // asked of the OS, never read from the environment (3e53b REVIEW-copilotnode N2)
            let npm: Vec<PathBuf> = aib_sys::winshortcut::program_folder("APPDATA")
                .map(|a| a.join("npm"))
                .into_iter()
                .collect();
            NpmPlaces {
                bin: npm.clone(),
                npm,
            }
        } else {
            let roots: [&str; 2] = if cfg!(target_os = "macos") {
                ["/opt/homebrew", "/usr/local"]
            } else {
                ["/usr/local", "/usr"]
            };
            NpmPlaces {
                npm: roots.iter().map(|r| Path::new(r).join("lib")).collect(),
                bin: roots.iter().map(|r| Path::new(r).join("bin")).collect(),
            }
        }
    }
}

/// `real` (links resolved) is copilot's entry file, in npm's global folder under one of
/// `places.npm` (each resolved as `real` is).
pub fn copilot_entry_in(real: &Path, places: &NpmPlaces) -> bool {
    let tail: Vec<String> = real
        .components()
        .rev()
        .take(COPILOT_ENTRY.len())
        .map(|c| c.as_os_str().to_string_lossy().to_ascii_lowercase())
        .collect();
    let is_entry = tail.len() == COPILOT_ENTRY.len()
        && tail.iter().rev().zip(COPILOT_ENTRY).all(|(a, b)| a == b);
    is_entry
        && places.npm.iter().any(|r| {
            std::fs::canonicalize(r).is_ok_and(|r| real.starts_with(&r) && real != r.as_path())
        })
}

/// The name shown for a provider (the page's own table says the same).
pub fn brand(name: &str) -> Option<&'static str> {
    match name {
        "claude" => Some("Claude"),
        "codex" => Some("Codex"),
        "grok" => Some("Grok"),
        "agy" => Some("Antigravity"),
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
    // dev-test: only the folders given (its run folder's bin), never npm's or WinGet's places
    if name == COPILOT && crate::dev_walk::active().is_none() {
        // and where npm puts its links in the official places (aibd's PATH under launchd may
        // not name Homebrew's bin): `<root>/bin`, on Windows npm's global folder itself
        let places = NpmPlaces::here();
        let mut d = dirs.to_vec();
        // a test's own folders are all that is looked at (no machine's install)
        let tested = TEST_DIRS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some();
        if !tested {
            d.extend(places.bin.iter().cloned());
            // WinGet's install and its links (f163c NARROW-copilot-install-ways)
            if cfg!(windows) {
                if let Some(l) = aib_sys::winshortcut::program_folder("LOCALAPPDATA") {
                    d.push(l.join("GitHubCopilotCLI"));
                    d.push(l.join("Microsoft").join("WinGet").join("Links"));
                }
            }
        }
        return look_copilot(name, &d, cfg!(windows), &places);
    }
    look_in(name, dirs, cfg!(windows))
}

/// copilot by any of its maker's ways (f163c REVIEW-copilot-node L1: Homebrew cask, install
/// script, WinGet and the download are native; npm's runs its platform package's native file):
/// a native one as every native provider ([`look_in`], its maker's signature checked); else
/// npm's ([`look_npm_native`]), checked the same way; else what the native look said. node never
/// runs copilot (3e53b REVIEW-copilotnode r4 N1).
pub fn look_copilot(name: &str, dirs: &[PathBuf], windows: bool, places: &NpmPlaces) -> Look {
    let native = look_in(name, dirs, windows);
    if native.kind == LookKind::Native {
        return native;
    }
    let packaged = look_npm_native(name, dirs, windows, places, npm_platform());
    if packaged.kind != LookKind::NotFound {
        return packaged;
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
/// [`npm_platform`]): npm's entry (in a folder of `dirs` its link `copilot`, or when `windows`
/// `node_modules\@github\copilot\npm-loader.js` under it), in npm's global folder of
/// `places`; the file `copilot` (`copilot.exe` when `windows`) of
/// `@github/copilot-<os>-<arch>`, in the entry's own `node_modules` or beside it, its real file
/// still under the entry's `@github`; then taken as any native one is (on macOS
/// GitHub's Team ID). The path written is that file, never node or the entry. No entry, or no
/// package, is `NotFound`.
pub fn look_npm_native(
    name: &str,
    dirs: &[PathBuf],
    windows: bool,
    places: &NpmPlaces,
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
            COPILOT_ENTRY.iter().fold(d.clone(), |p, part| p.join(part))
        } else {
            d.join(name)
        };
        let Ok(entry) = std::fs::canonicalize(&listed) else {
            continue;
        };
        if !copilot_entry_in(&entry, places) {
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
                check_with(name, &exe, &|n, r| Some(signed(n, r))).unwrap_or_else(|| {
                    Err((LookKind::Unsigned, "signature not checked".to_string()))
                })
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

/// The first `name` (`name.exe` when `windows`) in `dirs` that aibd's own gate would start:
/// an absolute folder, a native executable by its first bytes, not a shell / interpreter by
/// name. A launcher is never taken; it is only reported (an npm `claude.cmd` runs node, which
/// aibd refuses with `provider_install_unsupported`). Otherwise the first reason met.
pub fn look_in(name: &str, dirs: &[PathBuf], windows: bool) -> Look {
    look_in_with(name, dirs, windows, &|n, r| Some(signed(n, r)))
        .unwrap_or_else(|| not_found_look(name))
}

fn not_found_look(name: &str) -> Look {
    Look {
        name: name.to_owned(),
        kind: LookKind::NotFound,
        path: None,
        why: "not found".into(),
        signer: None,
    }
}

/// [`look`] that never waits for a signature check (DECISION-guide-nonblocking-ebab8-1128 §二
/// 2): only a kept answer ([`signed_cached`]) is used; `None` when a native program was found
/// whose signature is not known yet (the caller checks it off its own thread and says
/// `checking`).
pub fn look_quick(name: &str, dirs: &[PathBuf]) -> Option<Look> {
    look_in_with(name, dirs, cfg!(windows), &signed_cached)
}

/// One background look again at a time, for [`state`]'s answers past their time ([`showing`]).
static RELOOKING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// One background look at a time (DECISION-guide-nonblocking §二 2).
static LOOKING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// [`look_quick`], or `None` ("checking") after starting the full [`look`] off this thread so
/// its answer is kept for the next read; while one runs, another is not started.
pub fn look_or_check(name: &'static str, dirs: &[PathBuf]) -> Option<Look> {
    if let Some(l) = look_quick(name, dirs) {
        return Some(l);
    }
    // the guide is `checking` before the check starts: one that ends at once still finds it
    // so and journals its end (f163c REVIEW-chain 1b78 N4)
    crate::guide::noticed(name, "checking"); // the CHECKING word: one guide path per line
    let dirs = dirs.to_vec();
    let _ = start_once(&LOOKING, move || {
        let l = look(name, &dirs);
        // the guide said `checking`: its check has ended (guide.changed, §七 4)
        crate::guide::checked(name, ended_word(l.kind, look_quick(name, &dirs).is_some()));
    });
    None
}

/// What a background check that ended says (N6, f163c REVIEW-chain 1b78): a check that kept
/// no answer (the signature check ran out of time) is `unknown`, never `unsigned`.
pub fn ended_word(kind: LookKind, kept: bool) -> &'static str {
    if kept {
        kind.word()
    } else {
        "unknown"
    }
}

/// Run `job` on its own thread unless one started by `flag` still runs (single-flight): the
/// thread, or `None` when one runs or no thread could start. `flag` is freed when `job` ends,
/// panics or never starts.
pub fn start_once(
    flag: &'static std::sync::atomic::AtomicBool,
    job: impl FnOnce() + Send + 'static,
) -> Option<std::thread::JoinHandle<()>> {
    use std::sync::atomic::Ordering;
    struct Free(&'static std::sync::atomic::AtomicBool);
    impl Drop for Free {
        fn drop(&mut self) {
            self.0.store(false, Ordering::Release);
        }
    }
    if flag.swap(true, Ordering::AcqRel) {
        return None;
    }
    let free = Free(flag);
    std::thread::Builder::new()
        .name("aibd-look".into())
        .spawn(move || {
            let _free = free;
            job();
        })
        .ok()
}

/// The signer of a native program, sign by `sign` (`None` from it: not known yet).
type SignFn<'a> = &'a dyn Fn(&str, &Path) -> Option<Result<Option<String>, String>>;

/// [`look_in`] with the signature from `sign`; `None` when `sign` does not know yet.
fn look_in_with(name: &str, dirs: &[PathBuf], windows: bool, sign: SignFn<'_>) -> Option<Look> {
    let file = if windows {
        format!("{name}.exe")
    } else {
        name.to_owned()
    };
    let mut first: Option<Look> = None;
    for d in dirs.iter().filter(|d| d.is_absolute()) {
        let exe = d.join(&file);
        if exe.is_file() {
            match check_with(name, &exe, sign)? {
                Ok(signer) => {
                    return Some(Look {
                        name: name.to_owned(),
                        kind: LookKind::Native,
                        path: Some(exe),
                        why: String::new(),
                        signer,
                    })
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
    Some(first.unwrap_or_else(|| not_found_look(name)))
}

type Checked = Result<Option<String>, (LookKind, String)>;

/// What [`look_in_with`] makes of `exe`; `None` when its signature is not known yet.
fn check_with(name: &str, exe: &Path, sign: SignFn<'_>) -> Option<Checked> {
    let real = match std::fs::canonicalize(exe) {
        Ok(r) => r,
        Err(e) => return Some(Err((LookKind::NotFound, format!("cannot resolve: {e}")))),
    };
    if is_interpreter(&real) || is_interpreter(exe) {
        return Some(Err((
            LookKind::Interpreter,
            "a shell or interpreter".to_string(),
        )));
    }
    let mut head = Vec::with_capacity(512);
    if let Err(e) = std::fs::File::open(&real).and_then(|f| f.take(512).read_to_end(&mut head)) {
        return Some(Err((LookKind::NotFound, format!("cannot read: {e}"))));
    }
    Some(match kind_of(&real, &head) {
        Kind::Native => sign(name, &real)?.map_err(|why| (LookKind::Unsigned, why)),
        Kind::Script => Err((
            LookKind::Script,
            "a script, not a native executable".to_string(),
        )),
        Kind::Node => Err((
            LookKind::Npm,
            "runs through node; install the native build".to_string(),
        )),
    })
}

/// The signature a native program must carry before the page may write it (3e53b
/// PLAN-mac-firstrun r1 f g, r2 h3): on macOS its real file (`real`, links resolved) signed
/// through Apple's root by `name`'s Team ID ([`crate::provider_maker::policy_team`]), checked in
/// one codesign call with the requirement; a self-signed file or another team is refused, never
/// written with a warning. `Ok(Some(team))` on macOS. Windows: a program of [`POLICY_ORGS`]
/// (copilot) Authenticode-signed through a trusted root, the whole chain checked for
/// revocation, its leaf subject O exactly its maker's, `Ok(Some(org))`; another program
/// `Ok(None)` (no signer named, as before). Elsewhere `Ok(None)`.
///
/// [`POLICY_ORGS`]: crate::provider_maker::POLICY_ORGS
pub fn signed(name: &str, real: &Path) -> Result<Option<String>, String> {
    if let Some(f) = *TEST_SIGNED.lock().unwrap_or_else(|e| e.into_inner()) {
        return f(name, real);
    }
    match route() {
        Route::Now => signed_now(name, real),
        Route::Kept => match signed_kept_here(name, real) {
            Some((got, fresh)) => {
                if !fresh {
                    SHOWN_OLD.with(|o| o.set(true));
                }
                got
            }
            None => signed_here(name, real),
        },
        Route::Look => signed_here(name, real),
    }
}

/// Which check [`signed`] makes on this thread (3e53b REVIEW-spshown N1: the stand-in answers
/// before it, so the order is its own function).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Route {
    /// made now ([`writing`]); first, so a writing inside a showing still checks now
    Now,
    /// a kept answer whatever its age ([`showing`])
    Kept,
    /// a kept answer within its time, else checked
    Look,
}

fn route() -> Route {
    if WRITING.with(std::cell::Cell::get) {
        Route::Now
    } else if SHOWING.with(std::cell::Cell::get) {
        Route::Kept
    } else {
        Route::Look
    }
}

thread_local! {
    /// Set by [`showing`] on the thread that looks for what a page shows.
    static SHOWING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// A kept answer past its time was shown on this thread ([`showing`]).
    static SHOWN_OLD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// `f` with every signature it checks on this thread taken from a kept answer of the very same
/// file whatever its age, checked now only when none is kept (08de5 11-28, n=55: the page's GET
/// session-policy waited seconds for codesign each time the 10 minutes were up, Andy saw no
/// 補登 box). What a page shows only: the policy's writing ([`writing`]) and its 補登 check
/// now, a seat open by content. `true` with it: an answer past its time was shown, so the
/// caller looks again off this thread ([`start_once`]) for the next read.
pub fn showing<T>(f: impl FnOnce() -> T) -> (T, bool) {
    struct Back(bool, bool);
    impl Drop for Back {
        fn drop(&mut self) {
            SHOWING.with(|w| w.set(self.0));
            SHOWN_OLD.with(|w| w.set(self.1));
        }
    }
    let _back = Back(
        SHOWING.with(|w| w.replace(true)),
        SHOWN_OLD.with(|w| w.replace(false)),
    );
    let got = f();
    (got, SHOWN_OLD.with(std::cell::Cell::get))
}

/// [`signed_here`]'s kept answer whatever its age, and whether it is fresh ([`showing`]).
fn signed_kept_here(name: &str, real: &Path) -> Option<(Result<Option<String>, String>, bool)> {
    #[cfg(windows)]
    {
        let org = crate::provider_maker::policy_org(name)?;
        crate::provider_maker::win_signed_by_org_kept(real, org).map(|(got, fresh)| {
            (
                got.map(|()| Some(org.to_owned()))
                    .map_err(|e| win_sign_words(org, e)),
                fresh,
            )
        })
    }
    #[cfg(target_os = "macos")]
    {
        let team = crate::provider_maker::policy_team(name)?;
        crate::provider_maker::mac_signed_by_team_kept(real, team).map(|(got, fresh)| {
            (
                got.map(|()| Some(team.to_owned()))
                    .map_err(|_| format!("not signed by its maker (Team ID {team})")),
                fresh,
            )
        })
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = (name, real);
        None
    }
}

thread_local! {
    /// Set by [`writing`] on the thread that looks for the policy's writing.
    static WRITING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// `f` with every signature it checks on this thread made now, never a kept answer (3e53b
/// REVIEW-copilotnode r7 L1: the policy's writing, the one check of revocation; a kept yes is
/// keyed by metadata the same account can put back). The answers are kept for the looks after.
/// This thread only (3e53b r8 N1): a look `f` hands to another thread checks from what is kept,
/// so the policy's looks stay on the thread that calls this (today one `spawn_blocking`), or go
/// through [`look_all`], whose threads each take this route again.
pub fn writing<T>(f: impl FnOnce() -> T) -> T {
    struct Back(bool);
    impl Drop for Back {
        fn drop(&mut self) {
            WRITING.with(|w| w.set(self.0));
        }
    }
    let _back = Back(WRITING.with(|w| w.replace(true)));
    f()
}

/// Whether a signature [`signed`] asks for on this thread is checked now ([`writing`]).
pub fn checks_now() -> bool {
    route() == Route::Now
}

/// `f` on this thread under `r` (a thread [`look_all`] starts takes its caller's), and whether
/// it showed a kept answer past its time.
fn in_route<T>(r: Route, f: impl FnOnce() -> T) -> (T, bool) {
    match r {
        Route::Now => (writing(f), false),
        Route::Kept => showing(f),
        Route::Look => (f(), false),
    }
}

/// Where one provider's look in [`look_all`] is: fixed words, said with the provider's name
/// only, never a path (3e53b PRE-READ-spadd-speed 第 3 點).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Checking,
    Checked,
}

impl Step {
    pub fn word(self) -> &'static str {
        match self {
            Step::Checking => "checking",
            Step::Checked => "checked",
        }
    }
}

/// A provider whose look did not end (its thread panicked): not usable, never another's answer.
fn unended_look(name: &str) -> Look {
    Look {
        name: name.to_owned(),
        kind: LookKind::Unsigned,
        path: None,
        why: "its check did not finish".to_string(),
        signer: None,
    }
}

/// Every provider's [`look`], each on its own thread, all joined before this returns, in
/// [`all_providers`]' order (08de5 11-28, ebab8 21:05: one 補登 waited for five codesigns in a
/// row, 4.0-4.4 s a round on Andy's Mac, 2.1-2.5 s side by side). Each thread looks under its
/// caller's route ([`writing`] checks now on every one, [`showing`] takes kept answers; 3e53b r8
/// N1: a thread does not inherit a thread-local), and each provider's answer is its own, ended
/// within its own codesign bound (3e53b PRE-READ-spadd-speed 第 1 點): a look that panics is
/// [`unended_look`], a thread that cannot start looks on this one. `step` hears each
/// provider's start and end.
pub fn look_all(dirs: &[PathBuf], step: &(dyn Fn(&'static str, Step) + Sync)) -> Vec<Look> {
    let r = route();
    let one = move |n: &'static str| {
        step(n, Step::Checking);
        let got = in_route(r, || look(n, dirs));
        step(n, Step::Checked);
        got
    };
    let got: Vec<(Look, bool)> = std::thread::scope(|s| {
        let started: Vec<_> = all_providers()
            .map(|n| {
                let t = std::thread::Builder::new()
                    .name(format!("look-{n}"))
                    .spawn_scoped(s, move || one(n));
                (n, t)
            })
            .collect();
        started
            .into_iter()
            .map(|(n, t)| match t {
                Ok(h) => h.join().unwrap_or_else(|_| (unended_look(n), false)),
                Err(_) => one(n),
            })
            .collect()
    });
    if got.iter().any(|(_, old)| *old) {
        SHOWN_OLD.with(|o| o.set(true));
    }
    got.into_iter().map(|(l, _)| l).collect()
}

/// [`signed_here`] made now ([`writing`]).
fn signed_now(name: &str, real: &Path) -> Result<Option<String>, String> {
    #[cfg(windows)]
    {
        let Some(org) = crate::provider_maker::policy_org(name).filter(|o| !o.is_empty()) else {
            return Ok(None);
        };
        crate::provider_maker::win_signed_by_org_now(real, org)
            .map(|()| Some(org.to_owned()))
            .map_err(|e| win_sign_words(org, e))
    }
    #[cfg(target_os = "macos")]
    {
        let team = crate::provider_maker::policy_team(name)
            .ok_or_else(|| "no maker known for this program".to_string())?;
        crate::provider_maker::mac_signed_by_team_now(real, team)
            .map(|()| Some(team.to_owned()))
            .map_err(|_| format!("not signed by its maker (Team ID {team})"))
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = (name, real);
        Ok(None)
    }
}

/// [`signed`] by this system's own check (no test stand-in).
fn signed_here(name: &str, real: &Path) -> Result<Option<String>, String> {
    #[cfg(windows)]
    {
        let Some(org) = crate::provider_maker::policy_org(name) else {
            return Ok(None);
        };
        crate::provider_maker::win_signed_by_org_look(real, org)
            .map(|()| Some(org.to_owned()))
            .map_err(|e| win_sign_words(org, e))
    }
    #[cfg(target_os = "macos")]
    {
        let team = crate::provider_maker::policy_team(name)
            .ok_or_else(|| "no maker known for this program".to_string())?;
        crate::provider_maker::mac_signed_by_team(real, team, crate::provider_maker::Strength::Look)
            .map(|()| Some(team.to_owned()))
            .map_err(|_| format!("not signed by its maker (Team ID {team})"))
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = (name, real);
        Ok(None)
    }
}

/// What a Windows signature check that did not pass says (f163c REVIEW-copilot-winsign r5 N2):
/// a revocation check that could not be made (offline) is said so, not as another signer.
#[cfg(windows)]
fn win_sign_words(org: &str, e: &str) -> String {
    if e == aib_sys::wintrust::REVOCATION_UNCHECKED {
        format!(
            "{org}'s signature could not be checked for revocation (no network?); try again online"
        )
    } else {
        format!("not signed by its maker ({org})")
    }
}

/// [`signed`] from a kept answer only (the look of the guide; DECISION-guide-nonblocking §二 2):
/// `None` ⇒ not known yet. The same answer [`signed`] keeps (`mac_team_look`), never a seat
/// open's (3e53b M10).
pub fn signed_cached(name: &str, real: &Path) -> Option<Result<Option<String>, String>> {
    if let Some(f) = *TEST_SIGNED.lock().unwrap_or_else(|e| e.into_inner()) {
        return Some(f(name, real));
    }
    if let Some(f) = *TEST_SIGNED_CACHED.lock().unwrap_or_else(|e| e.into_inner()) {
        return f(name, real);
    }
    signed_cached_here(name, real)
}

/// [`signed_cached`] by this system's own kept answer (no test stand-in).
fn signed_cached_here(name: &str, real: &Path) -> Option<Result<Option<String>, String>> {
    #[cfg(windows)]
    {
        let org = match crate::provider_maker::policy_org(name) {
            Some(org) => org,
            None => return Some(Ok(None)),
        };
        crate::provider_maker::win_signed_by_org_cached(real, org).map(|got| {
            got.map(|()| Some(org.to_owned()))
                .map_err(|e| win_sign_words(org, e))
        })
    }
    #[cfg(target_os = "macos")]
    {
        let Some(team) = crate::provider_maker::policy_team(name) else {
            return Some(Err("no maker known for this program".to_string()));
        };
        crate::provider_maker::mac_signed_by_team_cached(real, team).map(|got| {
            got.map(|()| Some(team.to_owned()))
                .map_err(|_| format!("not signed by its maker (Team ID {team})"))
        })
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = (name, real);
        Some(Ok(None))
    }
}

type SignedCachedFn = fn(&str, &Path) -> Option<Result<Option<String>, String>>;
static TEST_SIGNED_CACHED: Mutex<Option<SignedCachedFn>> = Mutex::new(None);

/// Tests only: answer [`signed_cached`] with `f`. Rust code sets it; no request, file or env
/// var can.
#[doc(hidden)]
pub fn test_signed_cached(f: Option<SignedCachedFn>) {
    *TEST_SIGNED_CACHED.lock().unwrap_or_else(|e| e.into_inner()) = f;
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

/// The folders a test set with [`test_search_dirs`], if it did.
pub(crate) fn test_dirs() -> Option<Vec<PathBuf>> {
    TEST_DIRS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Where the providers are looked for: aibd's own `PATH`, then the native installers'
/// `~/.local/bin` (`%USERPROFILE%\.local\bin` on Windows), often not on `PATH`, then the
/// copies aibd itself placed under `data` ([`with_placed`]).
pub fn search_dirs(data: &Path) -> Vec<PathBuf> {
    search_dirs_in(crate::dev_walk::active(), data)
}

/// [`search_dirs`]; a dev-test aibd (afb95 r1-code, receipt §六 #1) looks in its run folder's
/// `bin` only, never this machine's programs.
fn search_dirs_in(dev_run: Option<&Path>, data: &Path) -> Vec<PathBuf> {
    if let Some(run) = dev_run {
        return vec![run.join("bin")];
    }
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
    user_dirs_in(|k| std::env::var(k).ok())
}

/// `PATH`'s folders and the user's `~/.local/bin` (where the native installers put claude and
/// others). The user's home is [`crate::seats::home_dir`]'s: inside a preview the real one it
/// was handed, not the preview's stand-in folder (ebab8 11-28 20:13: the preview's HOME misread
/// three times that day; a program only in `~/.local/bin` was not found there).
fn user_dirs_in(lookup: impl Fn(&str) -> Option<String>) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = lookup("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    if let Some(h) = crate::seats::home_dir(&lookup) {
        dirs.push(h.join(".local").join("bin"));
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
    for l in looks
        .iter()
        .filter(|l| l.kind == LookKind::Native && opens_on(&l.name, cfg!(windows)))
    {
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

/// The window's object line: the paths to be written, in order.
fn object_words(text: &str) -> String {
    let v: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    v["programs"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|p| p["path"].as_str())
                .collect::<Vec<_>>()
                .join("、")
        })
        .unwrap_or_default()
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
        let (found, old): (Vec<Look>, bool) =
            showing(|| all_providers().map(|n| look(n, &dirs)).collect());
        if old {
            // the kept answers past their time are checked again for the next read
            let again = dirs.clone();
            let _ = start_once(&RELOOKING, move || {
                for n in all_providers() {
                    let _ = look(n, &again);
                }
            });
        }
        let found = placed_verified(found, &data, aib_seatopen::measured::this_platform(), false);
        let (can_add, would_add) = crate::session_policy_add::state_fields(&path, &found);
        (file_state(&path), found, path, can_add, would_add, old)
    })
    .await;
    let Ok((policy, found, path, can_add, would_add, rechecking)) = looked else {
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
            let why = if opens_on(&l.name, cfg!(windows)) {
                l.why.as_str()
            } else {
                NOT_ON_WINDOWS
            };
            json!({"name": l.name, "kind": l.kind.word(),
                   "path": l.path.as_ref().map(|p| p.to_string_lossy().into_owned()),
                   "signer": l.signer,
                   // why a provider found is not one aibd starts (fc7f9 / 3e53b REVIEW-cleanpage N6)
                   "why": why})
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
                    .any(|l| l.kind == LookKind::Native && opens_on(&l.name, cfg!(windows))),
            // 補登: a file there, and programs a look finds it does not name (aibd decides)
            "can_add": can_add,
            "would_add": would_add,
            "policy_path": path.to_string_lossy(),
            // a signer shown is one kept past its time, checked again now (3e53b N2)
            "signatures_rechecking": rechecking,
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
        let found: Vec<Look> = writing(|| look_all(&dirs, &|_, _| {}));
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
    #[test]
    fn a_dev_test_aibd_looks_in_its_run_bin_only() {
        let run_buf = std::env::temp_dir().join("walk-1");
        let run = run_buf.as_path();
        let data = run.join("data");
        assert_eq!(
            super::search_dirs_in(Some(run), &data),
            vec![run.join("bin")],
            "reason: dev_test_scan_run_bin_only"
        );
        assert_ne!(
            super::search_dirs_in(None, &data),
            vec![run.join("bin")],
            "reason: dev_test_scan_normal_unchanged"
        );
    }

    use super::*;

    /// ebab8 11-28 20:13: inside a preview the user's `~/.local/bin` is the real home's, never
    /// the preview's own stand-in HOME; outside, this aibd's HOME.
    #[test]
    fn the_user_s_local_bin_is_the_real_home_s_inside_a_preview() {
        let real = if cfg!(windows) {
            r"C:\Users\real"
        } else {
            "/Users/real"
        };
        let own = if cfg!(windows) {
            r"C:\pv\home"
        } else {
            "/pv/home"
        };
        let at = |preview: bool| {
            user_dirs_in(move |k| match k {
                "AIBD_PREVIEW" if preview => Some("1".to_owned()),
                "AIBD_SEAT_HOME" => Some(real.to_owned()),
                "HOME" | "USERPROFILE" => Some(own.to_owned()),
                _ => None,
            })
        };
        let bin = |h: &str| PathBuf::from(h).join(".local").join("bin");
        assert_eq!(at(true), vec![bin(real)], "reason: preview_home_searched");
        assert_eq!(at(false), vec![bin(own)]);
    }

    fn file(d: &Path, name: &str, body: &[u8]) {
        std::fs::write(d.join(name), body).unwrap();
    }

    /// N6 (f163c REVIEW-chain 1b78): a background check that kept no answer (out of time) ends
    /// as `unknown`, one that kept its answer says it
    #[test]
    fn a_check_out_of_time_ends_unknown_not_unsigned() {
        assert_eq!(
            ended_word(LookKind::Unsigned, false),
            "unknown",
            "reason: timeout_said_unsigned"
        );
        assert_eq!(ended_word(LookKind::Unsigned, true), "unsigned");
        assert_eq!(ended_word(LookKind::Native, true), "native");
    }

    /// Stands in for codesign: a file with `UNSIGNED` in it is refused; otherwise signed by a
    /// made-up Team ID on macOS, no signer elsewhere (as [`signed`] answers there).
    fn fake_signed(_: &str, real: &Path) -> Result<Option<String>, String> {
        // look_all's test: a file marked ROUTED is signed by whichever Team ID the route says
        if std::fs::read(real)
            .unwrap_or_default()
            .windows(6)
            .any(|w| w == b"ROUTED")
        {
            let team = if checks_now() {
                "NOWTEAM000"
            } else {
                "KEPTTEAM00"
            };
            return Ok(Some(team.to_owned()));
        }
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

    /// 08de5 11-28 (ebab8 21:05, 3e53b PRE-READ-spadd-speed 第 1 / 3 點): every provider is
    /// looked at on its own thread under its caller's route, each answer its own and in order,
    /// each provider's start and end said once.
    #[test]
    fn every_provider_is_looked_at_side_by_side_under_its_caller_s_route() {
        hook();
        let d = tempfile::tempdir().unwrap();
        let dirs = vec![d.path().to_path_buf()];
        for n in all_providers() {
            if cfg!(windows) {
                file(d.path(), &format!("{n}.exe"), b"MZ\x90\x00ROUTED");
            } else {
                file(d.path(), n, b"\x7fELF\x02\x01\x01\0ROUTED");
            }
        }
        let heard = Mutex::new(Vec::new());
        let step = |n: &'static str, s: Step| heard.lock().unwrap().push((n, s.word()));
        let names: Vec<&str> = all_providers().collect();
        for (now, team) in [(true, "NOWTEAM000"), (false, "KEPTTEAM00")] {
            let got = if now {
                writing(|| look_all(&dirs, &step))
            } else {
                showing(|| look_all(&dirs, &step)).0
            };
            let seen: Vec<(&str, LookKind, Option<&str>)> = got
                .iter()
                .map(|l| (l.name.as_str(), l.kind, l.signer.as_deref()))
                .collect();
            let want: Vec<(&str, LookKind, Option<&str>)> = names
                .iter()
                .map(|n| (*n, LookKind::Native, Some(team)))
                .collect();
            assert_eq!(
                seen, want,
                "reason: route_not_taken_or_answers_swapped now={now}"
            );
        }
        let heard = heard.into_inner().unwrap();
        for n in &names {
            for w in ["checking", "checked"] {
                let c = heard.iter().filter(|(a, b)| a == n && *b == w).count();
                assert_eq!(c, 2, "reason: step_not_said {n} {w} {heard:?}");
            }
        }
        assert_eq!(heard.len(), 4 * names.len(), "{heard:?}");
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

    /// GO2 (3e53b): while one background look runs, another is not started; once it ends
    /// (or panics) the next one may start
    #[test]
    fn two_reads_at_once_start_one_check() {
        static ONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        static STARTS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let first = start_once(&ONE, move || {
            STARTS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let _ = wait.recv();
        });
        assert!(first.is_some(), "reason: no_check_started");
        assert!(
            start_once(&ONE, || {
                STARTS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            })
            .is_none(),
            "reason: second_check_started"
        );
        go.send(()).unwrap();
        first.unwrap().join().unwrap();
        assert_eq!(STARTS.load(std::sync::atomic::Ordering::SeqCst), 1);
        let p = start_once(&ONE, || panic!("a check that fails")).unwrap();
        assert!(p.join().is_err());
        let again = start_once(&ONE, || {
            STARTS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        });
        again
            .expect("reason: flag_held_after_a_panic")
            .join()
            .unwrap();
        assert_eq!(STARTS.load(std::sync::atomic::Ordering::SeqCst), 2);
    }

    /// GO3 / GO5 (3e53b): a native program whose signature is not known yet is `None`
    /// ("checking"): not a failure (not unsigned, not missing) and never a pass; a launcher or
    /// a script is still answered at once
    #[test]
    fn a_signature_not_known_yet_is_checking_not_a_failure_and_not_a_pass() {
        type Signed = Option<Result<Option<String>, String>>;
        let d = tempfile::tempdir().unwrap();
        let dirs = vec![d.path().to_path_buf()];
        let unknown = |_: &str, _: &Path| -> Signed { None };
        file(d.path(), "claude.exe", b"MZ\x90\x00");
        assert_eq!(
            look_in_with("claude", &dirs, true, &unknown),
            None,
            "reason: unknown_signature_answered"
        );
        // known: the kept answer is what is said
        let yes = |_: &str, _: &Path| -> Signed { Some(Ok(Some("TESTTEAM00".to_owned()))) };
        let l = look_in_with("claude", &dirs, true, &yes).unwrap();
        assert_eq!(l.kind, LookKind::Native);
        let no = |_: &str, _: &Path| -> Signed { Some(Err("not signed".to_owned())) };
        assert_eq!(
            look_in_with("claude", &dirs, true, &no).unwrap().kind,
            LookKind::Unsigned
        );
        // nothing to sign: answered at once
        std::fs::remove_file(d.path().join("claude.exe")).unwrap();
        file(d.path(), "claude.cmd", b"@node cli.js");
        assert_eq!(
            look_in_with("claude", &dirs, true, &unknown).unwrap().kind,
            LookKind::Npm
        );
        std::fs::remove_file(d.path().join("claude.cmd")).unwrap();
        assert_eq!(
            look_in_with("claude", &dirs, true, &unknown).unwrap().kind,
            LookKind::NotFound
        );
    }

    /// the guide's look takes kept answers only, the guide's own key (never a seat open's,
    /// 3e53b M10), and its full look runs off the request
    #[test]
    fn the_quick_look_reads_the_kept_look_answer_only() {
        let src = include_str!("session_policy_setup.rs").replace("\r\n", "\n");
        let code = src.split("\nmod tests {").next().unwrap();
        for want in [
            "look_in_with(name, dirs, cfg!(windows), &signed_cached)",
            "crate::provider_maker::mac_signed_by_team_cached(real, team)",
            "let _ = start_once(&LOOKING, move || {\n        let l = look(name, &dirs);",
        ] {
            assert!(
                code.contains(want),
                "reason: quick_look_wired_otherwise {want}"
            );
        }
        let maker = include_str!("provider_fetch/maker.rs").replace("\r\n", "\n");
        assert!(
            maker.contains("cached_answer(\"mac_team_look\", team, path, &st,"),
            "reason: quick_look_reads_another_key"
        );
    }

    /// 3e53b 11-28: on Windows copilot's file must be Authenticode-signed with GitHub's leaf O
    /// before the page writes it (a copy of ping, no signature with it, is refused); a provider
    /// with no Windows signer known is written as before, with none.
    #[cfg(windows)]
    #[test]
    fn windows_writes_copilot_only_signed_by_github() {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let t = tempfile::tempdir().unwrap();
        let exe = t.path().join("copilot.exe");
        std::fs::copy(format!(r"{root}\System32\PING.EXE"), &exe).unwrap();
        assert!(
            signed_here("copilot", &exe).is_err(),
            "reason: windows_copilot_unsigned_written"
        );
        assert_eq!(signed_here("claude", &exe), Ok(None));
    }

    /// f163c REVIEW-copilot-winsign r5 N3: aibd's own yes on Windows, from GitHub's real
    /// copilot.exe (the leaf's O "GitHub, Inc.", the whole chain online). By hand on a Windows
    /// machine with copilot installed: `AIB_REAL_COPILOT=<its copilot.exe> cargo test -p aibd
    /// --lib -- --ignored the_real_copilot_exe_is_signed_by_github`.
    #[cfg(windows)]
    #[test]
    #[ignore = "needs GitHub's copilot.exe on this machine, named by AIB_REAL_COPILOT"]
    fn the_real_copilot_exe_is_signed_by_github() {
        let p = std::env::var_os("AIB_REAL_COPILOT").expect("reason: AIB_REAL_COPILOT not set");
        let real = std::fs::canonicalize(p).unwrap();
        assert_eq!(
            signed_here("copilot", &real),
            Ok(Some("GitHub, Inc.".to_owned())),
            "reason: real_copilot_not_github"
        );
        assert_eq!(
            signed_cached_here("copilot", &real),
            Some(Ok(Some("GitHub, Inc.".to_owned()))),
            "reason: real_copilot_yes_not_kept"
        );
    }

    /// 3e53b REVIEW-copilotnode r7 L1: the policy's looks are made with every check now; the
    /// thread is back as it was after, even when the look panics.
    #[test]
    fn the_policy_s_looks_are_checked_now_and_only_inside() {
        assert!(!WRITING.with(std::cell::Cell::get));
        assert!(
            writing(|| WRITING.with(std::cell::Cell::get)),
            "reason: write_not_now"
        );
        assert!(writing(
            || writing(|| true) && WRITING.with(std::cell::Cell::get)
        ));
        assert!(!WRITING.with(std::cell::Cell::get), "reason: now_left_on");
        let _ = std::panic::catch_unwind(|| writing(|| panic!("look")));
        assert!(
            !WRITING.with(std::cell::Cell::get),
            "reason: now_left_on_panic"
        );
    }

    /// 08de5 11-28 (n=55 GET session-policy slow): what a page shows takes kept answers, says
    /// when one past its time was shown, and leaves this thread as it was (a panic too); a
    /// writing inside it still checks now.
    #[test]
    fn a_shown_look_says_an_old_answer_was_used_and_is_left_after() {
        assert_eq!(
            showing(|| SHOWING.with(std::cell::Cell::get)),
            (true, false)
        );
        assert!(
            !SHOWING.with(std::cell::Cell::get),
            "reason: showing_left_on"
        );
        assert_eq!(
            showing(|| SHOWN_OLD.with(|o| o.set(true))),
            ((), true),
            "reason: old_answer_not_told"
        );
        assert!(!SHOWN_OLD.with(std::cell::Cell::get), "reason: old_left_on");
        assert!(
            showing(|| writing(|| WRITING.with(std::cell::Cell::get))).0,
            "reason: write_inside_show_not_now"
        );
        assert_eq!(route(), Route::Look);
        assert_eq!(showing(route).0, Route::Kept, "reason: show_not_kept");
        assert_eq!(writing(route), Route::Now);
        assert_eq!(
            showing(|| writing(route)).0,
            Route::Now,
            "reason: write_inside_show_took_kept"
        );
        assert_eq!(writing(|| showing(route).0), Route::Now);
        let _ = std::panic::catch_unwind(|| showing(|| panic!("look")));
        assert!(
            !SHOWING.with(std::cell::Cell::get),
            "reason: showing_left_on_panic"
        );
    }

    /// f163c r5 N2: offline is told apart from another signer.
    #[cfg(windows)]
    #[test]
    fn a_windows_check_made_offline_says_so() {
        let w = win_sign_words("GitHub, Inc.", aib_sys::wintrust::REVOCATION_UNCHECKED);
        assert!(
            w.contains("revocation") && !w.contains("not signed"),
            "reason: offline_words {w}"
        );
        assert_eq!(
            win_sign_words("GitHub, Inc.", "not_trusted"),
            "not signed by its maker (GitHub, Inc.)"
        );
    }

    /// 3e53b REVIEW-integ-n55 N1: a Windows look shows copilot's signer only from a check that
    /// ran (not known yet ⇒ `None`, checked off the page's thread); the check's answer is kept
    /// for the next look. A program with no Windows signer known is shown as before.
    #[cfg(windows)]
    #[test]
    fn a_windows_look_shows_copilot_only_once_its_signature_is_checked() {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let t = tempfile::tempdir().unwrap();
        let exe = t.path().join("copilot.exe");
        std::fs::copy(format!(r"{root}\System32\PING.EXE"), &exe).unwrap();
        assert_eq!(
            signed_cached_here("copilot", &exe),
            None,
            "reason: windows_shown_unchecked"
        );
        assert!(signed_here("copilot", &exe).is_err());
        assert!(
            matches!(signed_cached_here("copilot", &exe), Some(Err(_))),
            "reason: windows_check_not_kept"
        );
        assert_eq!(signed_cached_here("claude", &exe), Some(Ok(None)));
    }

    /// 3e53b 11-28: copilot on Windows is not one that opens (its seat home is refused there);
    /// every provider elsewhere, and every other provider on Windows, is.
    #[test]
    fn copilot_does_not_open_on_windows_yet() {
        assert!(!opens_on(COPILOT, true), "reason: windows_copilot_counted");
        assert!(opens_on(COPILOT, false));
        for p in PROVIDERS {
            assert!(opens_on(p, true) && opens_on(p, false), "{p}");
        }
    }

    /// f163c REVIEW-copilot-node L1: copilot installed natively (Homebrew cask, script, WinGet)
    /// is found as a native program, before and instead of the npm one (f163c r4 N3: with npm's
    /// one there too).
    #[cfg(unix)]
    #[test]
    fn a_native_copilot_is_found_before_the_npm_one() {
        hook();
        let t = tempfile::tempdir().unwrap();
        let d = std::fs::canonicalize(t.path()).unwrap();
        std::fs::write(d.join("copilot"), b"\x7fELF\x02\x01\x01\0").unwrap();
        let places = NpmPlaces {
            npm: vec![],
            bin: vec![],
        };
        let l = look_copilot("copilot", std::slice::from_ref(&d), false, &places);
        assert_eq!(
            l.kind,
            LookKind::Native,
            "reason: native_copilot_not_found {l:?}"
        );
        assert_eq!(l.path.as_deref(), Some(d.join("copilot").as_path()));
        // npm's copilot installed too, its package's native file found: the native one still
        let n = tempfile::tempdir().unwrap();
        let r = std::fs::canonicalize(n.path()).unwrap();
        let lib = r.join("npm").join("lib");
        let entry = COPILOT_ENTRY
            .iter()
            .fold(lib.clone(), |p, part| p.join(part));
        std::fs::create_dir_all(entry.parent().unwrap()).unwrap();
        std::fs::write(&entry, b"#!/usr/bin/env node\n").unwrap();
        let bin = r.join("npm").join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::os::unix::fs::symlink(&entry, bin.join("copilot")).unwrap();
        let at = npm_platform();
        let package = entry
            .parent()
            .unwrap()
            .join("node_modules")
            .join("@github")
            .join(format!("copilot-{}-{}", at.0, at.1));
        std::fs::create_dir_all(&package).unwrap();
        std::fs::write(package.join("copilot"), b"\xcf\xfa\xed\xfe\0\0\0\0").unwrap();
        let both = NpmPlaces {
            npm: vec![lib],
            bin: vec![],
        };
        let npm_only = look_copilot("copilot", std::slice::from_ref(&bin), false, &both);
        assert_eq!(
            npm_only.path.as_deref(),
            Some(package.join("copilot").as_path()),
            "reason: npm_copilot_not_found {npm_only:?}"
        );
        let l = look_copilot("copilot", &[d.clone(), bin], false, &both);
        assert_eq!(
            l.path.as_deref(),
            Some(d.join("copilot").as_path()),
            "reason: npm_before_native {l:?}"
        );
    }

    /// f163c r4 N3: npm's entry is its whole tail `node_modules/@github/copilot/npm-loader.js`
    /// (any case), inside npm's global folder; another file there, or the same tail elsewhere,
    /// is not.
    #[test]
    fn npm_s_entry_is_its_whole_tail_inside_npm_s_folder() {
        let t = tempfile::tempdir().unwrap();
        let r = std::fs::canonicalize(t.path()).unwrap();
        let places = NpmPlaces {
            npm: vec![r.join("lib")],
            bin: vec![],
        };
        std::fs::create_dir_all(r.join("lib")).unwrap();
        let under = |parts: &[&str]| parts.iter().fold(r.join("lib"), |p, s| p.join(s));
        assert!(copilot_entry_in(&under(&COPILOT_ENTRY), &places));
        assert!(copilot_entry_in(
            &under(&["node_modules", "@GitHub", "Copilot", "npm-loader.JS"]),
            &places
        ));
        for wrong in [
            ["node_modules", "@github", "copilot", "index.js"],
            ["node_modules", "@github", "copilot2", "npm-loader.js"],
            ["node_modules", "@evil", "copilot", "npm-loader.js"],
            ["other_modules", "@github", "copilot", "npm-loader.js"],
        ] {
            assert!(
                !copilot_entry_in(&under(&wrong), &places),
                "reason: not_entry_taken {wrong:?}"
            );
        }
        let out = COPILOT_ENTRY
            .iter()
            .fold(r.join("elsewhere"), |p, s| p.join(s));
        assert!(!copilot_entry_in(&out, &places), "reason: entry_out_of_npm");
    }

    /// f163c NARROW-copilot-install-ways (andywin) + this Mac: npm's copilot is GitHub's signed
    /// native file in `@github/copilot-<os>-<arch>`, npm-loader.js only spawning it. That file is
    /// found and written (its maker's signature checked), never node or the entry; in the
    /// entry's own node_modules or beside it; on Windows beside npm's launcher folder. Signed by
    /// another it is refused, and nothing else is taken instead; an entry out of npm's folder or
    /// a package linking out of it is refused.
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
        let lib = r.join("npm").join("lib");
        let entry = COPILOT_ENTRY
            .iter()
            .fold(lib.clone(), |p, part| p.join(part));
        put(&entry, b"#!/usr/bin/env node\n");
        let bin = r.join("npm").join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::os::unix::fs::symlink(&entry, bin.join("copilot")).unwrap();
        let places = NpmPlaces {
            npm: vec![lib.clone()],
            bin: vec![],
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
        let l = look_npm_native("copilot", std::slice::from_ref(&bin), false, &places, at);
        assert_eq!(
            l.kind,
            LookKind::Native,
            "reason: npm_native_not_found {l:?}"
        );
        assert_eq!(l.path.as_deref(), Some(nested.as_path()));
        let text = policy_text(std::slice::from_ref(&l), |_| false).expect("written");
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["programs"][0]["path"], nested.to_str().unwrap());
        assert_eq!(object_words(&text), nested.to_str().unwrap());
        // Windows: under npm's folder itself, `copilot.exe`
        let exe = nested.with_file_name("copilot.exe");
        put(&exe, b"MZ\x90\0\x03\0\0\0");
        let w = look_npm_native("copilot", std::slice::from_ref(&lib), true, &places, at);
        assert_eq!(w.kind, LookKind::Native, "{w:?}");
        assert_eq!(w.path.as_deref(), Some(exe.as_path()));
        std::fs::remove_file(&exe).unwrap();
        // the entry out of npm's folder: not looked into
        let away_places = NpmPlaces {
            npm: vec![r.join("elsewhere")],
            bin: vec![],
        };
        std::fs::create_dir_all(r.join("elsewhere")).unwrap();
        let e = look_npm_native(
            "copilot",
            std::slice::from_ref(&bin),
            false,
            &away_places,
            at,
        );
        assert_eq!(
            e.kind,
            LookKind::NotFound,
            "reason: entry_outside_npm_taken {e:?}"
        );
        // another system's package is not this one's
        let other = look_npm_native(
            "copilot",
            std::slice::from_ref(&bin),
            false,
            &places,
            ("plan9", "mips"),
        );
        assert_eq!(other.kind, LookKind::NotFound, "{other:?}");
        // beside the entry (npm hoisting it)
        std::fs::remove_file(&nested).unwrap();
        let beside = own.parent().unwrap().join(&package).join("copilot");
        put(&beside, b"\xcf\xfa\xed\xfe\0\0\0\0");
        let b = look_npm_native("copilot", std::slice::from_ref(&bin), false, &places, at);
        assert_eq!(b.kind, LookKind::Native, "{b:?}");
        assert_eq!(b.path.as_deref(), Some(beside.as_path()));
        // signed by another: refused, and nothing else taken instead
        put(&beside, b"\xcf\xfa\xed\xfe\0\0\0\0UNSIGNED");
        let u = look_npm_native("copilot", std::slice::from_ref(&bin), false, &places, at);
        assert_eq!(
            u.kind,
            LookKind::Unsigned,
            "reason: unsigned_npm_native_taken {u:?}"
        );
        let c = look_copilot("copilot", std::slice::from_ref(&bin), false, &places);
        assert_eq!(
            c.kind,
            LookKind::Unsigned,
            "reason: refused_native_replaced {c:?}"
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
