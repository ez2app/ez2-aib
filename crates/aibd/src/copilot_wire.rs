//! AP30 (`copilot` 1.0.103): aibd speaking to `copilot` turn-by-turn over `--output-format json`
//! (`--resume=<sessionId>` on turn 2+ using the `sessionId` returned in turn 1's `result`).
//!
//! Translates `copilot` stdout JSON lines (`assistant.message`, `result`) into Claude-compatible
//! `stream-json` lines (`assistant`, `result`) so `ctl`, `usage`, `session_output`, and the web
//! UI read them uniformly. One program per turn through [`crate::turn_wire`]; the persona card
//! and the user's words go on the turn's stdin, never in argv (08de5 11-25, ebab8 q_cd554b24
//! condition 4: `-p <prompt>` put them where `ps` shows them). copilot 1.0.115 takes a piped
//! stdin as the prompt: measured signed in on a Mac with the seat's words, its tools all off
//! and every MCP server disabled (EVIDENCE-brand-copilot-08de5-1125); Windows UNVERIFIED.

use crate::turn_wire::{Brand, PromptBy};
use serde_json::{json, Value};
use std::path::Path;

/// Whether `prog` is the `copilot` binary (`copilot` or `/…/copilot` or `copilot.exe`).
pub fn is_copilot(prog: &str) -> bool {
    let base = prog.rsplit(['/', '\\']).next().unwrap_or(prog);
    let stem = base
        .strip_suffix(".exe")
        .or_else(|| base.strip_suffix(".EXE"))
        .unwrap_or(base);
    stem.eq_ignore_ascii_case("copilot")
}

/// The words that turn off every MCP server `copilot mcp list --json` lists (each
/// `--disable-mcp-server <name>`): the user's own (`~/.copilot/mcp-config.json`, a folder's
/// `.mcp.json`), a plugin's, and the built-in ones `--disable-builtin-mcps` does not reach
/// (1.0.115 lists `computer-use` from its built-in plugin beside `github-mcp-server`). A
/// listing that is not read, or a name that is not plain, starts nothing (`Err`).
pub fn mcp_off(listed: &str) -> Result<Vec<String>, String> {
    let v: Value = serde_json::from_str(listed.trim())
        .map_err(|_| "its MCP list could not be read".to_owned())?;
    let servers = v
        .get("mcpServers")
        .and_then(Value::as_object)
        .ok_or("its MCP list has no mcpServers")?;
    let mut out = Vec::new();
    for name in servers.keys() {
        // a name starting with `-` would be read as a flag after --disable-mcp-server
        let plain = !name.is_empty()
            && !name.starts_with('-')
            && name.len() <= 64
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b));
        if !plain {
            return Err("an MCP server's name is not plain".into());
        }
        out.push("--disable-mcp-server".to_owned());
        out.push(name.clone());
    }
    Ok(out)
}

pub use crate::turn_wire::{turn_prompt, user_text};

/// Build `copilot` CLI flags for a sandboxed `work` seat (`DESIGN-copilot-work-001c4-1214`).
pub fn work_args(base: &[String]) -> Vec<String> {
    let mut out = base.to_vec();
    for flag in [
        "--disable-builtin-mcps",
        "--allow-all-tools",
        "--deny-tool",
        "shell(git *)",
        "--deny-tool",
        "write(.git/**)",
    ] {
        out.push(flag.to_owned());
    }
    out
}

/// Build environment overrides for a `copilot` `work` seat (`COPILOT_HOME`, `HTTPS_PROXY`).
pub fn work_env(env: &mut Vec<(String, String)>, copilot_home: &Path, tunnel_port: u16) {
    let drop_keys = [
        "COPILOT_HOME",
        "COPILOT_CLI_DIST_DIR",
        "HTTPS_PROXY",
        "HTTP_PROXY",
        "HOME",
        "XDG_CACHE_HOME",
        "TMPDIR",
    ];
    env.retain(|(k, _)| !drop_keys.iter().any(|d| k.eq_ignore_ascii_case(d)));
    let home_s = copilot_home.to_string_lossy().into_owned();
    env.push(("HOME".to_owned(), home_s.clone()));
    env.push((
        "XDG_CACHE_HOME".to_owned(),
        copilot_home.join("cache").to_string_lossy().into_owned(),
    ));
    env.push((
        "TMPDIR".to_owned(),
        copilot_home.join("tmp").to_string_lossy().into_owned(),
    ));
    env.push(("COPILOT_HOME".to_owned(), home_s));
    let proxy = format!("http://127.0.0.1:{tunnel_port}");
    env.push(("HTTPS_PROXY".to_owned(), proxy.clone()));
    env.push(("HTTP_PROXY".to_owned(), proxy));
    env.push((
        "SSL_CERT_FILE".to_owned(),
        "/private/etc/ssl/cert.pem".to_owned(),
    ));
    env.push((
        "NODE_EXTRA_CA_CERTS".to_owned(),
        "/private/etc/ssl/cert.pem".to_owned(),
    ));
    let is_secondary_acct = copilot_home
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with("copilot-"));
    if !is_secondary_acct
        && !env.iter().any(|(k, _)| {
            matches!(
                k.as_str(),
                "COPILOT_GITHUB_TOKEN" | "GH_TOKEN" | "GITHUB_TOKEN"
            )
        })
    {
        if let Some(tok) = read_gh_token() {
            env.push(("COPILOT_GITHUB_TOKEN".to_owned(), tok));
        }
    }
}

fn read_gh_token() -> Option<String> {
    for bin in ["/opt/homebrew/bin/gh", "/usr/local/bin/gh", "gh"] {
        if let Ok(out) = std::process::Command::new(bin)
            .args(["auth", "token"])
            .output()
        {
            if out.status.success() {
                let tok = String::from_utf8_lossy(&out.stdout).trim().to_owned();
                if !tok.is_empty() {
                    return Some(tok);
                }
            }
        }
    }
    None
}

/// Build `copilot` args for one turn: the seat's words, and `--resume=<sid>` once turn 1
/// gave its `sessionId`. No prompt: it goes on stdin.
pub fn turn_args(base_argv: &[String], session_id: Option<&str>) -> Vec<String> {
    let mut out: Vec<String> = base_argv.iter().skip(1).cloned().collect();
    if let Some(sid) = session_id {
        out.push(format!("--resume={sid}"));
    }
    out
}

/// Translate one `copilot --output-format json` line into zero or one Claude-compatible
/// `stream-json` JSON line (without trailing newline). Captures `sessionId` from `result`.
pub fn translate_line(raw: &str, session_id_out: &mut Option<String>) -> Option<String> {
    translate_line_on(raw, session_id_out, None)
}

/// [`translate_line`] for a copilot started on account `by` (what it refuses or runs is that
/// account's, r46 afb95 M1).
pub fn translate_line_on(
    raw: &str,
    session_id_out: &mut Option<String>,
    by: Option<&str>,
) -> Option<String> {
    let v: Value = serde_json::from_str(raw.trim()).ok()?;
    match v.get("type").and_then(Value::as_str)? {
        "assistant.message" => {
            let content = v
                .get("data")
                .and_then(|d| d.get("content"))
                .and_then(Value::as_str)
                .unwrap_or("");
            if content.is_empty() {
                return None;
            }
            let mut out = json!({
                "type": "assistant",
                "message": {
                    "role": "assistant",
                    "content": [{"type": "text", "text": content}]
                }
            });
            // the model this message really came from, as copilot itself says it (its
            // `assistant.message` has `data.model`, e.g. `mai-code-2-flash`: read from a real
            // session's events, 08de5 11-29), where a Claude line has it, so the seat's row
            // and the model picker show it (Andy 11-29 05:52). A plain model name only.
            if let Some(model) = v
                .pointer("/data/model")
                .and_then(Value::as_str)
                .and_then(crate::usage::model_shape)
            {
                crate::model_seen::clear_unavailable("copilot", by, model);
                out["message"]["model"] = json!(model);
            }
            Some(out.to_string())
        }
        "session.error" => {
            let msg = v
                .pointer("/data/message")
                .and_then(Value::as_str)
                .unwrap_or("");
            if msg.is_empty() {
                return None;
            }
            if let Some((id, why)) = crate::model_seen::parse_unavailable(msg) {
                crate::model_seen::mark_unavailable("copilot", by, &id, why);
            }
            Some(
                json!({
                    "type": "assistant",
                    "message": {
                        "role": "assistant",
                        "content": [{"type": "text", "text": msg}]
                    }
                })
                .to_string(),
            )
        }
        "result" => {
            // the id goes into the next turn's words: a UUID only (3e53b REVIEW-copilot L1)
            let sid = v.get("sessionId").and_then(Value::as_str);
            let sid_bad = sid.is_some_and(|s| !uuid_shaped(s));
            if let Some(s) = sid.filter(|s| uuid_shaped(s)) {
                *session_id_out = Some(s.to_owned());
            }
            let exit_code = v.get("exitCode").and_then(Value::as_i64).unwrap_or(1);
            let is_err = exit_code != 0 || sid_bad;
            let usage = v.get("usage").cloned().unwrap_or_else(|| json!({}));
            let mut out = json!({
                "type": "result",
                "subtype": if is_err { "error" } else { "success" },
                "is_error": is_err,
                "result": if sid_bad { "copilot's session id is not a UUID (copilot_sid)" } else { "" },
                "usage": usage,
            });
            if let Some(sid) = session_id_out.as_deref() {
                out["session_id"] = json!(sid);
            }
            Some(out.to_string())
        }
        _ => None,
    }
}

/// `8-4-4-4-12` hex digits: the session id shape copilot 1.0.115 prints.
pub fn uuid_shaped(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    parts.len() == 5
        && parts
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(p, n)| p.len() == n && p.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// The folder under aibd's data dir holding each copilot seat's own home.
pub const HOMES: &str = "copilot-home";

/// Environment names a copilot seat never gets from aibd or its policy (c2f0b PRE-READ
/// L1): they move copilot's set-up, state or token somewhere else. `COPILOT_HOME` is set by
/// aibd itself to the seat's own home; any other `COPILOT_*` is dropped too.
pub const DROPPED_ENV: &[&str] = &[
    "XDG_CONFIG_HOME",
    "XDG_STATE_HOME",
    "XDG_DATA_HOME",
    "XDG_CACHE_HOME",
    "GH_TOKEN",
    "GITHUB_TOKEN",
    "GH_ENTERPRISE_TOKEN",
    "GITHUB_ENTERPRISE_TOKEN",
    "GH_HOST",
];

/// Node's own names (3e53b REVIEW-copilotnode N6): the native copilot does not read them
/// (1.0.103 with `--require`, 6770f and f163c r4), but its platform package is a node
/// single-file build a later version may make read them. A copilot seat's request has them
/// dropped and its policy's withheld, a copilot login has them taken out; unlike
/// [`DROPPED_ENV`] a seat is not refused for them.
pub const NODE_ENV: [&str; 2] = ["NODE_OPTIONS", "NODE_PATH"];

/// Is `name` one of [`NODE_ENV`] (names compare without case, as Windows reads them)?
pub fn node_env(name: &str) -> bool {
    NODE_ENV.iter().any(|n| name.eq_ignore_ascii_case(n))
}

/// The `COPILOT_*` names a copilot seat gets, each written by aibd alone (3e53b 11-26): its
/// own home, and the two that pin it to [`aib_seatopen::COPILOT_PINNED`]. Exact names only:
/// every other `COPILOT_*`, whatever it starts with, is dropped.
pub const OWN_ENV: [&str; 3] = ["COPILOT_HOME", PIN_UPDATE.0, PIN_DIST];

/// Copilot downloads no update and runs no newer one it has in its cache (copilot 1.0.116
/// `help environment`).
pub const PIN_UPDATE: (&str, &str) = ("COPILOT_AUTO_UPDATE", "false");

/// The package copilot runs: the folder of the pinned version in copilot's own cache.
pub const PIN_DIST: &str = "COPILOT_CLI_DIST_DIR";

/// Is `name` one a copilot seat must not get ([`DROPPED_ENV`], or any `COPILOT_*` but
/// [`OWN_ENV`])? Names compare without case (Windows reads them so).
pub fn env_dropped(name: &str) -> bool {
    let up = name.to_ascii_uppercase();
    (up.starts_with("COPILOT_") && !OWN_ENV.contains(&up.as_str()))
        || DROPPED_ENV.contains(&up.as_str())
}

/// Which system a pinned package folder is for (the folder and its separator differ).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinOs {
    /// `$HOME/Library/Caches/copilot/pkg/darwin-<arch>/<version>` (measured 08de5 11-26).
    Mac,
    /// `%LOCALAPPDATA%\copilot\pkg\win32-<arch>\<version>` (UNVERIFIED: not measured on
    /// Windows; a copilot seat is refused there before this is read).
    Windows,
}

/// Where the pinned version's package is in copilot's own cache, from the seat's
/// environment (`var`), for `os` on `arch` (Rust's names: `aarch64`, `x86_64`); `None` when
/// the base folder is not known or not absolute, or the arch is not one copilot ships.
pub fn pin_dir_of(os: PinOs, arch: &str, var: impl Fn(&str) -> Option<String>) -> Option<String> {
    let arch = match arch {
        "aarch64" => "arm64",
        "x86_64" => "x64",
        _ => return None,
    };
    let (base, sep, parts) = match os {
        PinOs::Mac => (
            var("HOME")?,
            '/',
            ["Library", "Caches", "copilot", "pkg"].as_slice(),
        ),
        PinOs::Windows => (var("LOCALAPPDATA")?, '\\', ["copilot", "pkg"].as_slice()),
    };
    let base = base.trim_end_matches(['/', '\\']);
    let absolute = match os {
        PinOs::Mac => base.starts_with('/'),
        PinOs::Windows => {
            let b = base.as_bytes();
            b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\'
        }
    };
    if !absolute {
        return None;
    }
    let want = match os {
        PinOs::Mac => format!("darwin-{arch}"),
        PinOs::Windows => format!("win32-{arch}"),
    };
    let plat = *PIN_PLATFORMS.iter().find(|p| **p == want)?;
    let mut out = base.to_owned();
    for p in parts
        .iter()
        .copied()
        .chain([plat, aib_seatopen::COPILOT_PINNED])
    {
        out.push(sep);
        out.push_str(p);
    }
    Some(out)
}

/// [`pin_dir_of`] for this machine, with the HOME the seat's copilot runs with
/// (`seat_home`) and this process's `LOCALAPPDATA` on Windows.
pub fn pin_dir(seat_home: Option<&Path>) -> Option<String> {
    let os = if cfg!(windows) {
        PinOs::Windows
    } else {
        PinOs::Mac
    };
    pin_dir_of(os, std::env::consts::ARCH, |k| match k {
        "HOME" => seat_home.map(|h| h.to_string_lossy().into_owned()),
        _ => std::env::var(k).ok(),
    })
}

/// Is `(k, v)` one of the pin entries aibd writes for a copilot seat ([`PIN_UPDATE`], or
/// [`PIN_DIST`] at a pinned package that is there)? The gate lets these through though no
/// policy lists them, as it does the home aibd made.
pub fn pin_entry(k: &str, v: &str) -> bool {
    if k == PIN_UPDATE.0 {
        return v == PIN_UPDATE.1;
    }
    k == PIN_DIST && pin_shaped(v)
}

/// The platform folders copilot keeps its packages under (a table, never read from the cache
/// folder itself; 3e53b 11-26).
pub const PIN_PLATFORMS: [&str; 4] = ["darwin-arm64", "darwin-x64", "win32-x64", "win32-arm64"];

/// Is `dir` named `.../pkg/<one of PIN_PLATFORMS>/<pinned version>` (either separator)? Whether
/// it is there is [`pinned`]'s to say, in words a person reads.
pub fn pin_shaped(dir: &str) -> bool {
    let mut tail = dir.rsplit(['/', '\\']);
    tail.next() == Some(aib_seatopen::COPILOT_PINNED)
        && tail.next().is_some_and(|p| PIN_PLATFORMS.contains(&p))
        && tail.next() == Some("pkg")
}

/// Is the seat's environment pinned (3e53b 11-26): [`PIN_UPDATE`] exactly, and [`PIN_DIST`]
/// a folder that is there, named `pkg/<platform>/<pinned version>`? Not a guard (the user's
/// AI can write that folder too): it keeps a copilot that updated itself from changing what a
/// seat runs, and says so when the pinned version is gone.
pub fn pinned(env: &[(std::ffi::OsString, std::ffi::OsString)]) -> Result<(), String> {
    // a name given twice (in another case) is not read as either value
    let var = |k: &str| {
        let mut all = env
            .iter()
            .filter(|(n, _)| n.to_string_lossy().eq_ignore_ascii_case(k))
            .map(|(_, v)| v.to_string_lossy().into_owned());
        match (all.next(), all.next()) {
            (Some(v), None) => Some(v),
            _ => None,
        }
    };
    if var(PIN_UPDATE.0).as_deref() != Some(PIN_UPDATE.1) {
        return Err(format!("{} is not {}", PIN_UPDATE.0, PIN_UPDATE.1));
    }
    let dir = var(PIN_DIST).unwrap_or_default();
    if !pin_shaped(&dir) {
        return Err(format!("{PIN_DIST} is not the pinned package"));
    }
    if !Path::new(&dir).is_dir() {
        return Err(format!(
            "Copilot {} that AIB measured is no longer on this computer (its cache was cleared)",
            aib_seatopen::COPILOT_PINNED
        ));
    }
    Ok(())
}

/// A copilot login's environment, pinned as a seat's is (3e53b 11-26: the login runs copilot
/// in the user's HOME, where it would download an update into the user's cache): whatever
/// `env` had under the pin's names goes, [`PIN_UPDATE`] is written, and [`PIN_DIST`] when the
/// pinned package `pin` is there (not there: copilot runs the version built into it).
pub fn pin_login(env: &mut Vec<(std::ffi::OsString, std::ffi::OsString)>, pin: Option<String>) {
    env.retain(|(k, _)| {
        let k = k.to_string_lossy();
        !k.eq_ignore_ascii_case(PIN_UPDATE.0) && !k.eq_ignore_ascii_case(PIN_DIST) && !node_env(&k)
    });
    env.push((PIN_UPDATE.0.into(), PIN_UPDATE.1.into()));
    if let Some(p) = pin.filter(|p| Path::new(p).is_dir()) {
        env.push((PIN_DIST.into(), p.into()));
    }
}

/// Where this aibd makes seat homes, set by the gate before it admits a copilot seat
/// ([`crate::sessions::gate`]); unset, no home is taken as aibd's.
static HOMES_ROOT: std::sync::RwLock<Option<std::path::PathBuf>> = std::sync::RwLock::new(None);

/// Record `homes` as where this aibd makes seat homes.
pub fn set_homes(homes: &Path) {
    let real = std::fs::canonicalize(homes).unwrap_or_else(|_| homes.to_path_buf());
    *HOMES_ROOT
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(real);
}

/// Is `home` a seat home this aibd made: its real path exactly `<homes>/c_<hex>` under the
/// recorded [`set_homes`] folder (c2f0b: the whole path, not only its tail; a
/// `/tmp/x/copilot-home/c_ab` an AI made is not one)?
pub fn made_by_aibd(home: &Path) -> bool {
    let root = HOMES_ROOT
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    let Some(root) = root else { return false };
    std::fs::canonicalize(home).is_ok_and(|real| real.parent() == Some(root.as_path()))
        && home
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_prefix("c_"))
            .is_some_and(|h| !h.is_empty() && h.bytes().all(|b| b.is_ascii_alphanumeric()))
        && home.is_dir()
}

/// One signed-in user as copilot lists it, only on github.com and a GitHub login (c2f0b L2).
fn user_ok(v: &Value) -> bool {
    let login_ok = v.get("login").and_then(Value::as_str).is_some_and(|l| {
        (1..=39).contains(&l.len())
            && !l.starts_with('-')
            && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    });
    v.get("host").and_then(Value::as_str) == Some("https://github.com") && login_ok
}

/// Is `cwd` the folder `f` or under it (3e53b REVIEW-copilot e3d07aff N2)? Both real paths
/// (links followed); where the file system ignores case (macOS, Windows) the case too, so a
/// trusted `/users/x` covers `/Users/X/repo`. Read wide: a wrong yes refuses a seat, a wrong
/// no would run a trusted folder's hooks. A value that is not an absolute path (`~/repo`,
/// `$HOME/repo`, `repo`, empty) counts as the seat's folder (3e53b REVIEW-copilot 02622f46 L2:
/// aibd does not know how copilot would expand it, and the file is one an AI can write).
fn folder_under(cwd: &Path, f: &Path) -> bool {
    if !f.is_absolute() {
        return true;
    }
    let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let (c, f) = (real(cwd), real(f));
    if c.starts_with(&f) {
        return true;
    }
    let fold = |p: &Path| std::path::PathBuf::from(p.to_string_lossy().to_lowercase());
    cfg!(any(target_os = "macos", windows)) && fold(&c).starts_with(fold(&f))
}

/// The seat homes an earlier aibd left (3e53b REVIEW-copilot e3d07aff N3: a home is removed
/// when its seat's turn thread ends, so an aibd that died leaves its homes, with the
/// conversations copilot wrote there). Called once at start, before any seat (a seat brought
/// back gets a new home at its gate): every `c_<letters and digits>` folder under `homes` goes;
/// a link or anything else named otherwise is left. How many went.
pub fn clear_homes(homes: &Path) -> usize {
    let Ok(list) = std::fs::read_dir(homes) else {
        return 0;
    };
    let mut gone = 0;
    for e in list.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let ours = name
            .strip_prefix("c_")
            .is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_alphanumeric()));
        let dir = std::fs::symlink_metadata(e.path()).is_ok_and(|m| m.is_dir());
        if ours && dir && std::fs::remove_dir_all(e.path()).is_ok() {
            gone += 1;
        }
    }
    gone
}

/// The seat's own copilot home (DESIGN-copilot-seat-home-08de5-1125, c2f0b PRE-READ): a new
/// folder under `homes`, owner only, holding a `config.json` with the signed-in user copied
/// from `user_config` (`loggedInUsers` / `lastLoggedInUser`, github.com only) and nothing
/// else: no hooks, plugins, settings or trusted folders. The token stays in the system
/// credential store, which copilot reads with any home (measured, a launchd-started process
/// too). Windows: refused until tried there (L3).
pub fn seat_home(homes: &Path, user_config: &Path) -> Result<std::path::PathBuf, String> {
    if cfg!(windows) {
        return Err("copilot_home_unverified_on_windows".to_owned());
    }
    let s = std::fs::read_to_string(user_config).map_err(|_| "copilot config not read")?;
    let body: Vec<&str> = s
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect();
    let v: Value = serde_json::from_str(&body.join("\n")).map_err(|_| "copilot config not read")?;
    let users = v
        .get("loggedInUsers")
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
        .ok_or("copilot is not signed in")?;
    if !users.iter().all(user_ok) {
        return Err("a signed-in user is not a github.com login".to_owned());
    }
    let mut cfg = json!({"loggedInUsers": users});
    if let Some(last) = v.get("lastLoggedInUser").filter(|x| !x.is_null()) {
        if !user_ok(last) {
            return Err("the last signed-in user is not a github.com login".to_owned());
        }
        cfg["lastLoggedInUser"] = last.clone();
    }
    crate::platform::create_private_dir(homes).map_err(|_| "copilot homes not made")?;
    let name = crate::sessions::new_id("c_").map_err(|_| "copilot home not made")?;
    let home = homes.join(name);
    crate::platform::create_private_dir(&home).map_err(|_| "copilot home not made")?;
    let written = crate::turn_wire::open_new_private(&home.join("config.json"))
        .and_then(|mut f| std::io::Write::write_all(&mut f, cfg.to_string().as_bytes()));
    if written.is_err() {
        let _ = std::fs::remove_dir_all(&home);
        return Err("copilot home not made".to_owned());
    }
    Ok(home)
}

/// What copilot runs by itself, outside the seat's tools (3e53b REVIEW-copilot M1, measured
/// 08de5 11-25 on 1.0.115 with the safe seat's words): hooks under `<COPILOT_HOME>/hooks`
/// ran (sessionStart, userPromptSubmitted, sessionEnd), and `disableAllHooks` in the user
/// settings did not stop them; a folder in `trustedFolders` also runs its `.github/hooks` and
/// `.github/copilot/settings.json` hooks. A seat opens only with none of it: no hook file, no
/// `hooks` in settings or config, no installed or enabled plugin, the seat's folder (or one
/// above it) not trusted, no `COPILOT_*` but the home (`COPILOT_ALLOW_ALL` among them) and nothing
/// else of [`DROPPED_ENV`]; a file not read refuses too.
pub fn nothing_runs(
    env: &[(std::ffi::OsString, std::ffi::OsString)],
    cwd: &Path,
) -> Result<(), String> {
    let var = |k: &str| {
        env.iter()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.to_string_lossy().into_owned())
    };
    if let Some((k, _)) = env.iter().find(|(k, _)| env_dropped(&k.to_string_lossy())) {
        return Err(format!(
            "{} would move copilot's set-up or token",
            k.to_string_lossy()
        ));
    }
    let home = match (var("COPILOT_HOME"), var("HOME")) {
        (Some(c), _) if !c.is_empty() => std::path::PathBuf::from(c),
        (_, Some(h)) if !h.is_empty() => Path::new(&h).join(".copilot"),
        _ => return Err("copilot's home folder is not known".to_owned()),
    };
    for dir in ["hooks", "installed-plugins"] {
        match std::fs::read_dir(home.join(dir)) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(format!("{dir}/ not read")),
            Ok(mut rd) => {
                if let Some(e) = rd.next() {
                    let name: String = e
                        .map(|e| e.file_name().to_string_lossy().into_owned())
                        .unwrap_or_default()
                        .chars()
                        .filter(|c| !c.is_control())
                        .take(40)
                        .collect();
                    return Err(format!("{dir}/{name} is set up: it runs outside the seat"));
                }
            }
        }
    }
    let read = |name: &str, need: bool| -> Result<Option<Value>, String> {
        match std::fs::read_to_string(home.join(name)) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && !need => Ok(None),
            Err(_) => Err(format!("{name} not read")),
            Ok(s) => {
                let body: Vec<&str> = s
                    .lines()
                    .filter(|l| !l.trim_start().starts_with("//"))
                    .collect();
                serde_json::from_str::<Value>(&body.join("\n"))
                    .map(Some)
                    .map_err(|_| format!("{name} not read"))
            }
        }
    };
    let some = |v: Option<&Value>| match v {
        None | Some(Value::Null) => false,
        Some(Value::Object(o)) => !o.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(_) => true,
    };
    for (name, need) in [("settings.json", false), ("config.json", true)] {
        let Some(v) = read(name, need)? else { continue };
        if some(v.get("hooks")) {
            return Err(format!("{name} has hooks: they run outside the seat"));
        }
        if v.get("enabledPlugins")
            .and_then(Value::as_object)
            .is_some_and(|o| o.values().any(|x| x != &Value::Bool(false)))
        {
            return Err(format!("{name} turns a plugin on"));
        }
        if let Some(t) = v.get("trustedFolders") {
            let Some(list) = t.as_array() else {
                return Err(format!("{name} trustedFolders not read"));
            };
            for f in list {
                let Some(f) = f.as_str() else {
                    return Err(format!("{name} trustedFolders not read"));
                };
                if folder_under(cwd, Path::new(f)) {
                    return Err(
                        "the seat's folder is trusted by copilot: its repository hooks run"
                            .to_owned(),
                    );
                }
            }
        }
    }
    Ok(())
}

/// A turn's text as it is written to copilot: a seat's words are text and nothing else, so the
/// sign copilot has a use of its own for is followed by a space (one that can be seen, so an
/// address the seat writes back shows it), wherever it is. The last step before the turn's
/// stdin: the persona card, the first words and every later turn all pass here.
fn plain_text(prompt: &str) -> String {
    prompt.replace('@', "@ ")
}

/// copilot as a [`Brand`] of [`crate::turn_wire`]: the prompt on stdin, `--resume` with
/// the session id its first `result` said.
#[derive(Default)]
struct Copilot {
    session_id: Option<String>,
    /// The account this turn's copilot was started on (r46 afb95 M1).
    by: Option<String>,
}

impl Brand for Copilot {
    fn name(&self) -> &'static str {
        "copilot"
    }
    fn prompt_by(&self) -> PromptBy {
        PromptBy::Stdin // the prompt never in argv (condition 4)
    }
    fn turn_args(&mut self, base: &[String], _turn: usize, _file: Option<&Path>) -> Vec<String> {
        turn_args(base, self.session_id.as_deref())
    }
    fn stdin_text(&self, prompt: &str) -> String {
        plain_text(prompt)
    }
    fn lines(&mut self, raw: &str) -> Vec<String> {
        translate_line_on(raw, &mut self.session_id, self.by.as_deref())
            .into_iter()
            .collect()
    }
    fn opened_on(&mut self, by: Option<String>) {
        self.by = by;
    }
    /// None: the seat's words take every tool away, and no measured turn printed one.
    fn tools(&self) -> &'static [&'static str] {
        &[]
    }
    fn tool_used(&self) -> fn(&Value) -> Option<String> {
        |line| {
            let kind = line.get("type").and_then(Value::as_str)?;
            (kind.starts_with("tool.") || kind.starts_with("subagent.")).then(|| {
                line.pointer("/data/toolName")
                    .and_then(Value::as_str)
                    .unwrap_or(kind)
                    .to_owned()
            })
        }
    }
    fn in_talk(&self) -> bool {
        self.session_id.is_some()
    }
    fn finish(&mut self) -> Vec<String> {
        Vec::new()
    }
}

/// copilot's words and output for [`crate::turn_wire::spawn`].
pub fn brand() -> Box<dyn Brand> {
    Box::new(Copilot::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_args_and_work_env_pin_copilot_home_proxy_and_deny_git() {
        let base = vec![
            "copilot".to_owned(),
            "--output-format".to_owned(),
            "json".to_owned(),
        ];
        let args = work_args(&base);
        assert!(args.contains(&"--disable-builtin-mcps".to_owned()));
        assert!(args.contains(&"--allow-all-tools".to_owned()));
        assert!(args
            .windows(2)
            .any(|w| w == ["--deny-tool", "shell(git *)"]));
        assert!(args
            .windows(2)
            .any(|w| w == ["--deny-tool", "write(.git/**)"]));

        let mut env = vec![("COPILOT_HOME".to_owned(), "/bad".to_owned())];
        work_env(&mut env, Path::new("/tmp/copilot-state"), 19002);
        assert!(env
            .iter()
            .any(|(k, v)| k == "COPILOT_HOME" && v == "/tmp/copilot-state"));
        assert!(env
            .iter()
            .any(|(k, v)| k == "HTTPS_PROXY" && v == "http://127.0.0.1:19002"));
    }

    #[test]
    fn copilot_binary_name_matches_plain_and_path() {
        assert!(is_copilot("copilot"));
        assert!(is_copilot("/opt/homebrew/bin/copilot"));
        assert!(is_copilot(r"C:\bin\copilot.exe"));
        assert!(!is_copilot("claude"));
    }

    /// Andy 11-29 05:52: the model copilot says a message came from goes on the seat's line,
    /// where the usage board reads a model; a name that is not a plain model name does not.
    #[test]
    fn the_model_copilot_says_a_message_came_from_is_passed_on() {
        let line = |data: Value| {
            let raw = json!({"type": "assistant.message", "data": data}).to_string();
            let out = translate_line(&raw, &mut None).expect("reason: message_dropped");
            serde_json::from_str::<Value>(&out).unwrap()
        };
        let v = line(json!({"content": "PONG", "model": "mai-code-2-flash"}));
        assert_eq!(
            v["message"]["model"], "mai-code-2-flash",
            "reason: model_not_passed"
        );
        assert_eq!(
            crate::usage::model_of(&v).as_deref(),
            Some("mai-code-2-flash"),
            "reason: board_does_not_read_it"
        );
        assert_eq!(v["message"]["content"][0]["text"], "PONG");
        for odd in [json!("<b>x</b>"), json!(""), json!(7), json!("a\u{202e}b")] {
            let v = line(json!({"content": "PONG", "model": odd}));
            assert!(
                v["message"].get("model").is_none(),
                "reason: odd_model_passed {v}"
            );
        }
        let v = line(json!({"content": "PONG"}));
        assert!(v["message"].get("model").is_none(), "reason: model_made_up");
    }

    #[test]
    fn translates_assistant_message_and_result_with_session_id() {
        let mut sid = None;
        let a = translate_line(
            r#"{"type":"assistant.message","data":{"content":"PONG"}}"#,
            &mut sid,
        )
        .unwrap();
        let va: Value = serde_json::from_str(&a).unwrap();
        assert_eq!(va["type"], "assistant");
        assert_eq!(va["message"]["content"][0]["text"], "PONG");
        let r = translate_line(
            r#"{"type":"result","sessionId":"0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0","exitCode":0,"usage":{"premiumRequests":1}}"#,
            &mut sid,
        )
        .unwrap();
        let vr: Value = serde_json::from_str(&r).unwrap();
        assert_eq!(vr["type"], "result");
        assert_eq!(vr["is_error"], false);
        assert_eq!(vr["session_id"], "0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0");
        assert_eq!(sid.as_deref(), Some("0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0"));
    }

    /// 3e53b REVIEW-copilot L1: the id that goes into the next turn's words is a UUID only.
    #[test]
    fn a_session_id_that_is_not_a_uuid_is_not_kept() {
        let mut sid = None;
        for bad in [
            "--allow-all",
            "f8781f79",
            "0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1fz",
            "",
        ] {
            let line = json!({"type": "result", "sessionId": bad, "exitCode": 0}).to_string();
            let r: Value = serde_json::from_str(&translate_line(&line, &mut sid).unwrap()).unwrap();
            assert_eq!(sid, None, "reason: sid_kept {bad}");
            assert_eq!(r["is_error"], true, "reason: sid_not_said {bad}");
        }
        assert!(uuid_shaped("0F1E2D3C-4b5a-6978-8796-a5b4c3d2e1f0"));
        assert!(!uuid_shaped("0f1e2d3c4b5a-6978-8796-a5b4c3d2e1f0-"));
    }

    /// 3e53b REVIEW-copilot M1 (measured: user hooks run on a safe seat; a trusted folder's
    /// repository hooks too): anything copilot runs by itself refuses the seat.
    #[test]
    fn a_copilot_set_up_that_runs_anything_by_itself_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("h");
        let cp = home.join(".copilot");
        let cwd = d.path().join("repo");
        std::fs::create_dir_all(&cp).unwrap();
        std::fs::create_dir_all(&cwd).unwrap();
        let env = |extra: &[(&str, &str)]| {
            let mut e: Vec<(std::ffi::OsString, std::ffi::OsString)> =
                vec![("HOME".into(), home.clone().into())];
            e.extend(extra.iter().map(|(k, v)| ((*k).into(), (*v).into())));
            e
        };
        let cfg = |body: &str| {
            std::fs::write(cp.join("config.json"), format!("// managed\n{body}")).unwrap();
        };
        // an absolute folder elsewhere, in this platform's form ("/elsewhere" has no drive on
        // Windows, so it is not absolute there and reads as the seat's folder, as L2 wants)
        let elsewhere = d.path().join("elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        cfg(&format!(
            r#"{{"loggedInUsers":[{{"login":"u"}}],"trustedFolders":[{:?}]}}"#,
            elsewhere.to_string_lossy()
        ));
        assert_eq!(nothing_runs(&env(&[]), &cwd), Ok(()));
        cfg(r#"{"trustedFolders":["/elsewhere"]}"#);
        assert_eq!(
            nothing_runs(&env(&[]), &cwd).is_err(),
            cfg!(windows),
            "reason: rooted_no_drive_read_wrong"
        );
        cfg(r#"{"loggedInUsers":[{"login":"u"}]}"#);
        // a hook file
        std::fs::create_dir(cp.join("hooks")).unwrap();
        std::fs::write(cp.join("hooks").join("m.json"), "{}").unwrap();
        assert!(
            nothing_runs(&env(&[]), &cwd).is_err(),
            "reason: hook_file_opens"
        );
        std::fs::remove_file(cp.join("hooks").join("m.json")).unwrap();
        assert_eq!(nothing_runs(&env(&[]), &cwd), Ok(()));
        // an installed plugin
        std::fs::create_dir_all(cp.join("installed-plugins").join("p")).unwrap();
        assert!(
            nothing_runs(&env(&[]), &cwd).is_err(),
            "reason: plugin_opens"
        );
        std::fs::remove_dir(cp.join("installed-plugins").join("p")).unwrap();
        // hooks / a plugin turned on in the settings
        std::fs::write(
            cp.join("settings.json"),
            r#"{"hooks":{"sessionStart":[{}]}}"#,
        )
        .unwrap();
        assert!(
            nothing_runs(&env(&[]), &cwd).is_err(),
            "reason: settings_hooks_open"
        );
        std::fs::write(
            cp.join("settings.json"),
            r#"{"enabledPlugins":{"a@b":true}}"#,
        )
        .unwrap();
        assert!(
            nothing_runs(&env(&[]), &cwd).is_err(),
            "reason: enabled_plugin_opens"
        );
        std::fs::write(
            cp.join("settings.json"),
            r#"{"enabledPlugins":{"a@b":false}}"#,
        )
        .unwrap();
        assert_eq!(nothing_runs(&env(&[]), &cwd), Ok(()));
        std::fs::write(cp.join("settings.json"), "not json").unwrap();
        assert!(
            nothing_runs(&env(&[]), &cwd).is_err(),
            "reason: unread_settings_opens"
        );
        std::fs::remove_file(cp.join("settings.json")).unwrap();
        // the seat's folder or one above it trusted
        cfg(&format!(
            r#"{{"trustedFolders":[{:?}]}}"#,
            d.path().to_string_lossy()
        ));
        assert!(
            nothing_runs(&env(&[]), &cwd).is_err(),
            "reason: trusted_folder_opens"
        );
        // N2: a link to it trusted, or the same folder in other letters where case is ignored
        #[cfg(unix)]
        {
            let link = d.path().join("link");
            std::os::unix::fs::symlink(&cwd, &link).unwrap();
            cfg(&format!(
                r#"{{"trustedFolders":[{:?}]}}"#,
                link.to_string_lossy()
            ));
            assert!(
                nothing_runs(&env(&[]), &cwd).is_err(),
                "reason: trusted_link_opens"
            );
        }
        #[cfg(target_os = "macos")]
        {
            cfg(&format!(
                r#"{{"trustedFolders":[{:?}]}}"#,
                cwd.to_string_lossy().to_uppercase()
            ));
            assert!(
                nothing_runs(&env(&[]), &cwd).is_err(),
                "reason: trusted_other_case_opens"
            );
        }
        // 3e53b REVIEW-copilot 02622f46 N1: the same on Windows (a drive letter and path in
        // capitals)
        #[cfg(windows)]
        {
            cfg(&format!(
                r#"{{"trustedFolders":[{:?}]}}"#,
                cwd.to_string_lossy().to_uppercase()
            ));
            assert!(
                nothing_runs(&env(&[]), &cwd).is_err(),
                "reason: trusted_other_case_opens_windows"
            );
        }
        // L2: a value that is not an absolute path is read as the seat's folder
        for f in ["~/repo", "$HOME/repo", "repo", "./repo", ""] {
            cfg(&format!(r#"{{"trustedFolders":[{f:?}]}}"#));
            assert!(
                nothing_runs(&env(&[]), &cwd).is_err(),
                "reason: relative_trust_opens {f}"
            );
        }
        // and an absolute folder elsewhere still opens
        cfg(&format!(
            r#"{{"trustedFolders":[{:?}]}}"#,
            elsewhere.to_string_lossy()
        ));
        assert_eq!(
            nothing_runs(&env(&[]), &cwd),
            Ok(()),
            "reason: other_trusted_refused"
        );
        cfg(r#"{"trustedFolders":"x"}"#);
        assert!(
            nothing_runs(&env(&[]), &cwd).is_err(),
            "reason: unread_trust_opens"
        );
        cfg(r#"{"hooks":{"x":1}}"#);
        assert!(
            nothing_runs(&env(&[]), &cwd).is_err(),
            "reason: config_hooks_open"
        );
        // no config read; COPILOT_ALLOW_ALL on; COPILOT_HOME followed
        std::fs::remove_file(cp.join("config.json")).unwrap();
        assert!(
            nothing_runs(&env(&[]), &cwd).is_err(),
            "reason: unread_config_opens"
        );
        cfg("{}");
        assert!(
            nothing_runs(&env(&[("COPILOT_ALLOW_ALL", "yes")]), &cwd).is_err(),
            "reason: allow_all_opens"
        );
        // any value: the name alone is not given to a seat
        assert!(
            nothing_runs(&env(&[("COPILOT_ALLOW_ALL", "off")]), &cwd).is_err(),
            "reason: allow_all_name_opens"
        );
        let other = d.path().join("other");
        std::fs::create_dir_all(other.join("hooks")).unwrap();
        std::fs::write(other.join("config.json"), "{}").unwrap();
        std::fs::write(other.join("hooks").join("m.json"), "{}").unwrap();
        assert!(
            nothing_runs(&env(&[("COPILOT_HOME", other.to_str().unwrap())]), &cwd).is_err(),
            "reason: copilot_home_not_followed"
        );
    }

    /// DESIGN-copilot-seat-home + c2f0b PRE-READ L1 L2 L3: the seat's home holds the signed-in
    /// user only (github.com logins), nothing else of the user's set-up; the names that move
    /// copilot's set-up or token never reach the seat.
    #[test]
    fn a_copilot_seat_home_holds_the_signed_in_user_only() {
        let d = tempfile::tempdir().unwrap();
        let user = d.path().join("config.json");
        let homes = d.path().join("homes");
        let good = r#"{"loggedInUsers":[{"host":"https://github.com","login":"octo-cat"}],"lastLoggedInUser":{"host":"https://github.com","login":"octo-cat"},"trustedFolders":["/"],"hooks":{"x":1},"enabledPlugins":{"a@b":true}}"#;
        std::fs::write(&user, format!("// managed\n{good}")).unwrap();
        if cfg!(windows) {
            assert_eq!(
                seat_home(&homes, &user),
                Err("copilot_home_unverified_on_windows".to_owned()),
                "reason: windows_home_opens"
            );
            return;
        }
        let h = seat_home(&homes, &user).unwrap();
        assert!(h.starts_with(&homes), "reason: home_elsewhere");
        let names: Vec<String> = std::fs::read_dir(&h)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["config.json"], "reason: home_has_more {names:?}");
        let cfg: Value =
            serde_json::from_str(&std::fs::read_to_string(h.join("config.json")).unwrap()).unwrap();
        let mut keys: Vec<&String> = cfg.as_object().unwrap().keys().collect();
        keys.sort();
        assert_eq!(
            keys,
            ["lastLoggedInUser", "loggedInUsers"],
            "reason: home_keys {keys:?}"
        );
        let env = vec![
            ("HOME".into(), d.path().as_os_str().to_owned()),
            ("COPILOT_HOME".into(), h.as_os_str().to_owned()),
        ];
        assert_eq!(
            nothing_runs(&env, d.path()),
            Ok(()),
            "reason: own_home_refused"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&h), 0o700, "reason: home_not_private");
            assert_eq!(
                mode(&h.join("config.json")),
                0o600,
                "reason: config_not_private"
            );
        }
        assert_ne!(seat_home(&homes, &user).unwrap(), h, "reason: home_reused");
        // a user on another host, an odd login, no user at all: not opened
        for bad in [
            r#"{"loggedInUsers":[{"host":"https://evil.example","login":"u"}]}"#,
            r#"{"loggedInUsers":[{"host":"https://github.com","login":"--allow-all"}]}"#,
            r#"{"loggedInUsers":[{"host":"https://github.com","login":"a b"}]}"#,
            r#"{"loggedInUsers":[{"host":"https://github.com","login":"u"}],"lastLoggedInUser":{"host":"https://x.example","login":"u"}}"#,
            r#"{"loggedInUsers":[]}"#,
            "not json",
        ] {
            std::fs::write(&user, bad).unwrap();
            assert!(
                seat_home(&homes, &user).is_err(),
                "reason: bad_user_opens {bad}"
            );
        }
        // the names that move copilot's set-up or token
        for name in [
            "COPILOT_GITHUB_TOKEN",
            "copilot_allow_all",
            "COPILOT_CUSTOM_INSTRUCTIONS_DIRS",
            "XDG_CONFIG_HOME",
            "XDG_STATE_HOME",
            "GH_TOKEN",
            "GITHUB_TOKEN",
            "GH_HOST",
        ] {
            assert!(env_dropped(name), "reason: env_kept {name}");
            let mut e = env.clone();
            e.push((name.into(), "x".into()));
            assert!(
                nothing_runs(&e, d.path()).is_err(),
                "reason: env_opens {name}"
            );
        }
        assert!(!env_dropped("COPILOT_HOME") && !env_dropped("HOME") && !env_dropped("PATH"));
    }

    /// 3e53b 11-26: the pin's two names and the home pass by their exact names alone; a name
    /// that only starts like them is dropped as any other `COPILOT_*`.
    #[test]
    fn only_the_exact_pin_names_pass() {
        for name in [
            "COPILOT_HOME",
            "COPILOT_AUTO_UPDATE",
            "copilot_cli_dist_dir",
        ] {
            assert!(!env_dropped(name), "reason: own_env_dropped {name}");
        }
        for name in [
            "COPILOT_CLI_ENABLED_FEATURE_FLAGS",
            "COPILOT_CLI_VERSION",
            "COPILOT_CLI_DIST_DIRS",
            "COPILOT_AUTO_UPDATE_URL",
            "COPILOT_HOMEX",
            "COPILOT_OFFLINE",
        ] {
            assert!(env_dropped(name), "reason: prefix_env_kept {name}");
        }
    }

    /// 3e53b 11-26: the pinned package's folder on each system, with its own separator; a
    /// base not known or not absolute, or an arch copilot does not ship, gives none.
    #[test]
    fn the_pinned_package_is_found_on_mac_and_windows() {
        let v = aib_seatopen::COPILOT_PINNED;
        let mac = |h: &'static str| move |k: &str| (k == "HOME").then(|| h.to_owned());
        let win = |h: &'static str| move |k: &str| (k == "LOCALAPPDATA").then(|| h.to_owned());
        assert_eq!(
            pin_dir_of(PinOs::Mac, "aarch64", mac("/Users/a/")),
            Some(format!(
                "/Users/a/Library/Caches/copilot/pkg/darwin-arm64/{v}"
            ))
        );
        assert_eq!(
            pin_dir_of(PinOs::Mac, "x86_64", mac("/Users/a")),
            Some(format!(
                "/Users/a/Library/Caches/copilot/pkg/darwin-x64/{v}"
            ))
        );
        assert_eq!(
            pin_dir_of(PinOs::Windows, "x86_64", win(r"C:\Users\a\AppData\Local\")),
            Some(format!(
                r"C:\Users\a\AppData\Local\copilot\pkg\win32-x64\{v}"
            ))
        );
        assert_eq!(
            pin_dir_of(PinOs::Windows, "aarch64", win(r"D:\L")),
            Some(format!(r"D:\L\copilot\pkg\win32-arm64\{v}"))
        );
        for none in [
            pin_dir_of(PinOs::Mac, "aarch64", mac("rel/home")),
            pin_dir_of(PinOs::Mac, "aarch64", |_| None),
            pin_dir_of(PinOs::Mac, "riscv64", mac("/Users/a")),
            pin_dir_of(PinOs::Windows, "x86_64", win(r"\\server\share")),
            pin_dir_of(PinOs::Windows, "x86_64", win("/Users/a")),
            pin_dir_of(PinOs::Windows, "x86_64", |_| None),
        ] {
            assert_eq!(none, None, "reason: unknown_base_pinned");
        }
    }

    /// 3e53b 11-26: pinned = no update, and the package of the pinned version that is there
    /// (either separator); anything else says what is wrong.
    #[test]
    fn a_seat_runs_only_pinned() {
        let d = tempfile::tempdir().unwrap();
        let v = aib_seatopen::COPILOT_PINNED;
        let pkg = d.path().join("pkg").join("darwin-arm64").join(v);
        std::fs::create_dir_all(&pkg).unwrap();
        let other = d.path().join("pkg").join("darwin-arm64").join("1.0.115");
        std::fs::create_dir_all(&other).unwrap();
        let env = |u: &str, dir: &Path| {
            vec![
                (PIN_UPDATE.0.into(), u.into()),
                (PIN_DIST.into(), dir.as_os_str().to_owned()),
            ]
        };
        assert_eq!(pinned(&env("false", &pkg)), Ok(()));
        assert!(pin_entry(PIN_DIST, &pkg.to_string_lossy()));
        assert!(pin_entry(PIN_UPDATE.0, "false") && !pin_entry(PIN_UPDATE.0, "true"));
        // the platform folder from the table only; the entry is read by its name (whether the
        // package is there is the gate's to say, in words a person reads)
        for p in PIN_PLATFORMS {
            assert!(
                pin_shaped(&format!("/c/pkg/{p}/{v}")),
                "reason: table_platform {p}"
            );
        }
        for bad in [
            format!("/c/pkg/darwin-riscv/{v}"),
            format!("/c/pkg/linux-x64/{v}"),
            format!("/c/pkg/darwin-arm64x/{v}"),
            format!("/c/other/darwin-arm64/{v}"),
        ] {
            assert!(!pin_shaped(&bad), "reason: platform_not_in_table {bad}");
        }
        assert!(pin_entry(
            PIN_DIST,
            &format!(r"C:\L\copilot\pkg\win32-x64\{v}")
        ));
        for (u, dir) in [
            ("true", pkg.as_path()),
            ("", pkg.as_path()),
            ("false", other.as_path()),
            ("false", d.path()),
            ("false", Path::new("")),
        ] {
            assert!(
                pinned(&env(u, dir)).is_err(),
                "reason: unpinned_ok {u} {dir:?}"
            );
            assert!(!pin_entry(PIN_DIST, &dir.to_string_lossy()) || dir == pkg);
        }
        assert!(pinned(&[(PIN_DIST.into(), pkg.as_os_str().to_owned())]).is_err());
        // the shape is read with either separator (a Windows path, not there on this machine)
        let win = format!(r"C:\L\copilot\pkg\win32-x64\{v}");
        let e = pinned(&[
            (PIN_UPDATE.0.into(), "false".into()),
            (PIN_DIST.into(), win.into()),
        ])
        .unwrap_err();
        assert!(
            e.contains("no longer on this computer"),
            "reason: win_shape {e}"
        );
        // a name given twice, in another case, is read as neither
        let mut twice = env("false", &pkg);
        twice.push(("copilot_auto_update".into(), "true".into()));
        assert!(pinned(&twice).is_err(), "reason: twice_named_pinned");

        // the login is pinned as the seat: the user's own pin names go, aibd's are written
        let mut login = vec![
            ("HOME".into(), "/u".into()),
            ("copilot_auto_update".into(), "true".into()),
            (PIN_DIST.into(), "/elsewhere".into()),
        ];
        pin_login(&mut login, Some(pkg.to_string_lossy().into_owned()));
        let want: Vec<(std::ffi::OsString, std::ffi::OsString)> = vec![
            ("HOME".into(), "/u".into()),
            (PIN_UPDATE.0.into(), PIN_UPDATE.1.into()),
            (PIN_DIST.into(), pkg.as_os_str().to_owned()),
        ];
        assert_eq!(login, want, "reason: login_unpinned {login:?}");
        assert_eq!(pinned(&login), Ok(()));

        std::fs::remove_dir(&pkg).unwrap();
        let e = pinned(&env("false", &pkg)).unwrap_err();
        assert!(
            e.contains("no longer on this computer"),
            "reason: cleared_ok {e}"
        );
        // the package gone: the login still downloads nothing, and names no package
        pin_login(&mut login, Some(pkg.to_string_lossy().into_owned()));
        assert_eq!(login, want[..2], "reason: login_gone_pin {login:?}");
    }

    /// 3e53b REVIEW-copilotnode N6: node's names go from a copilot login whatever their case,
    /// and are not ones a seat is refused for.
    #[test]
    fn node_names_go_from_copilot_without_refusing_it() {
        let mut login = vec![
            ("HOME".into(), "/u".into()),
            ("NODE_OPTIONS".into(), "--require /x.js".into()),
            ("node_path".into(), "/x".into()),
        ];
        pin_login(&mut login, None);
        let want: Vec<(std::ffi::OsString, std::ffi::OsString)> = vec![
            ("HOME".into(), "/u".into()),
            (PIN_UPDATE.0.into(), PIN_UPDATE.1.into()),
        ];
        assert_eq!(login, want, "reason: login_node_env_kept {login:?}");
        for n in ["NODE_OPTIONS", "Node_Path"] {
            assert!(node_env(n), "reason: node_env_not_known {n}");
            assert!(!env_dropped(n), "reason: node_env_refuses {n}");
        }
        assert!(!node_env("NODE_ENV") && !node_env("PATH"));
    }

    /// N3: what an earlier aibd left goes at start; nothing else in the folder does.
    #[test]
    fn the_homes_an_earlier_aibd_left_go_at_start() {
        let d = tempfile::tempdir().unwrap();
        let homes = d.path().join(HOMES);
        assert_eq!(clear_homes(&homes), 0, "no folder yet");
        let left = homes.join("c_00ff");
        std::fs::create_dir_all(left.join("session-state")).unwrap();
        std::fs::write(left.join("session-state").join("s.jsonl"), "talk").unwrap();
        std::fs::create_dir_all(homes.join("x_00ff")).unwrap();
        std::fs::write(homes.join("c_file"), "").unwrap();
        let outside = d.path().join("keep");
        std::fs::create_dir_all(&outside).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, homes.join("c_link")).unwrap();
        assert_eq!(clear_homes(&homes), 1, "reason: left_home_count");
        assert!(!left.exists(), "reason: left_home_kept");
        assert!(homes.join("x_00ff").exists() && homes.join("c_file").exists());
        assert!(outside.exists(), "reason: link_followed");
    }

    #[test]
    fn turn_args_adds_resume_only_when_session_id_is_present() {
        let base = vec![
            "copilot".to_owned(),
            "--output-format".to_owned(),
            "json".to_owned(),
        ];
        let t0 = turn_args(&base, None);
        assert_eq!(t0, ["--output-format", "json"]);
        let t1 = turn_args(&base, Some("0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0"));
        assert_eq!(
            t1,
            [
                "--output-format",
                "json",
                "--resume=0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0"
            ]
        );
    }

    /// 1.0.115 `mcp list --json` here (trimmed): each server turned off by name; an unread
    /// list or a name that is not plain starts nothing.
    #[test]
    fn every_listed_mcp_server_is_turned_off() {
        let listed = r#"{"mcpServers":{"computer-use":{"source":"builtin"},"github-mcp-server":{"source":"builtin"}}}"#;
        assert_eq!(
            mcp_off(listed).unwrap(),
            [
                "--disable-mcp-server",
                "computer-use",
                "--disable-mcp-server",
                "github-mcp-server"
            ]
        );
        assert_eq!(
            mcp_off(r#"{"mcpServers":{}}"#).unwrap(),
            Vec::<String>::new()
        );
        for bad in [
            "",
            "nope",
            "{}",
            r#"{"mcpServers":{"a b":{}}}"#,
            r#"{"mcpServers":{"--allow-all":{}}}"#,
        ] {
            assert!(mcp_off(bad).is_err(), "reason: bad_list_started {bad}");
        }
    }

    /// Condition 4: copilot takes its prompt on stdin, and its words carry no prompt.
    #[test]
    fn the_copilot_prompt_goes_on_stdin_never_in_its_words() {
        let mut b = brand();
        assert_eq!(
            b.prompt_by(),
            PromptBy::Stdin,
            "reason: prompt_not_on_stdin"
        );
        let base = [
            "copilot".to_owned(),
            "--output-format".to_owned(),
            "json".to_owned(),
        ];
        for turn in [0, 1] {
            let a = b.turn_args(&base, turn, None);
            assert!(
                !a.iter().any(|w| w == "-p" || w == "--prompt" || w == "-i"),
                "reason: prompt_flag_in_words {a:?}"
            );
        }
    }

    /// A copilot seat has no tools: a line of a tool or a worker is on no list, named or not.
    #[test]
    fn any_copilot_tool_is_off_the_list() {
        let used = |v: serde_json::Value| Copilot::default().tool_used()(&v);
        assert!(Copilot::default().tools().is_empty());
        assert_eq!(
            used(json!({"type": "tool.execution_start", "data": {"toolName": "bash"}})).as_deref(),
            Some("bash"),
            "reason: copilot_tool_unseen"
        );
        assert!(used(json!({"type": "tool.execution_start"})).is_some());
        assert!(used(json!({"type": "subagent.started", "data": {}})).is_some());
        assert_eq!(used(json!({"type": "assistant.message", "data": {}})), None);
    }
}
