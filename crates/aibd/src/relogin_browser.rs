//! Which browser a 重綁 (sign in again) opens in (Andy 11-27 20:2x「跳出頁面重綁、但跳出時可以預設是
//! 那一種瀏覽器」): the page keeps the person's choice; when it is not the page's own browser, the
//! page asks aibd to open the sign-in address there.
//!
//! - `{"type":"relogin_browsers"}`: the browsers found on this machine, `[{id, name}]`, from a
//!   fixed list ([`BROWSERS`]). macOS: the app bundle is in `/Applications` or `~/Applications`.
//!   Windows: the program is at one of its usual install paths under the folders the OS reports
//!   for `ProgramFiles`, `ProgramFiles(x86)` and `LOCALAPPDATA` (Known Folders, absolute only);
//!   no registry, no shell.
//! - `{"type":"provider_relogin_open","login_id","url","browser"?}`: the round's account's own
//!   browser when the account book keeps one (`acct_browser`), else `browser`. Only for a login round this
//!   pairing started and that is still running, only an address [`crate::provider_login::url_ok`]
//!   passes for that round's provider (https, the provider's own host, rebuilt), and only a
//!   browser of the list. macOS runs `/usr/bin/open -a <the .app found> <address>`; Windows runs the
//!   browser's program with the address as its one argument. Nothing is written; the address is
//!   not logged (event: `provider.login_browser` `{provider, login_id, browser}`).
//!
//! The page asks this only after the fingerprint step of `provider_relogin`; it adds no new
//! power: the page could already open the same address in its own browser.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

pub const LIST: &str = "relogin_browsers";
pub const OPEN: &str = "provider_relogin_open";

/// One browser: id, name, macOS app folder name, Windows paths
/// (base variable, path under it).
pub struct Browser {
    pub id: &'static str,
    pub name: &'static str,
    pub mac_app: &'static str,
    pub win: &'static [(&'static str, &'static str)],
}

pub const BROWSERS: [Browser; 5] = [
    Browser {
        id: "firefox",
        name: "Firefox",
        mac_app: "Firefox.app",
        win: &[
            ("ProgramFiles", r"Mozilla Firefox\firefox.exe"),
            ("ProgramFiles(x86)", r"Mozilla Firefox\firefox.exe"),
            ("LOCALAPPDATA", r"Mozilla Firefox\firefox.exe"),
        ],
    },
    Browser {
        id: "chrome",
        name: "Chrome",
        mac_app: "Google Chrome.app",
        win: &[
            ("ProgramFiles", r"Google\Chrome\Application\chrome.exe"),
            ("ProgramFiles(x86)", r"Google\Chrome\Application\chrome.exe"),
            ("LOCALAPPDATA", r"Google\Chrome\Application\chrome.exe"),
        ],
    },
    Browser {
        id: "edge",
        name: "Edge",
        mac_app: "Microsoft Edge.app",
        win: &[
            (
                "ProgramFiles(x86)",
                r"Microsoft\Edge\Application\msedge.exe",
            ),
            ("ProgramFiles", r"Microsoft\Edge\Application\msedge.exe"),
        ],
    },
    Browser {
        id: "safari",
        name: "Safari",
        mac_app: "Safari.app",
        win: &[],
    },
    Browser {
        id: "opera",
        name: "Opera",
        mac_app: "Opera.app",
        win: &[("LOCALAPPDATA", r"Programs\Opera\opera.exe")],
    },
];

/// Where a browser's program is on this machine, or `None`; `env` looks up variables, `exists`
/// says whether a path is there (tests pass their own).
pub fn find(
    b: &Browser,
    windows: bool,
    env: &impl Fn(&str) -> Option<String>,
    exists: &impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    if windows {
        return b.win.iter().find_map(|(var, rel)| {
            let base = env(var).filter(|v| is_abs_win(v))?;
            let p = PathBuf::from(format!("{}\\{rel}", base.trim_end_matches(['\\', '/'])));
            exists(&p).then_some(p)
        });
    }
    let mut roots = vec![PathBuf::from("/Applications")];
    if let Some(h) = env("HOME").filter(|h| h.starts_with('/')) {
        roots.push(PathBuf::from(h).join("Applications"));
    }
    if b.id == "safari" {
        roots.push(PathBuf::from("/System/Applications"));
        roots.push(PathBuf::from("/System/Cryptexes/App/System/Applications"));
    }
    roots
        .into_iter()
        .map(|r| r.join(b.mac_app))
        .find(|p| exists(p))
}

/// `C:\…` or `\\server\…` only: a relative or empty variable is not a place to look.
fn is_abs_win(v: &str) -> bool {
    let b = v.as_bytes();
    (b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/'))
        || v.starts_with(r"\\")
}

/// The browsers found here, in list order.
pub fn found(
    windows: bool,
    env: &impl Fn(&str) -> Option<String>,
    exists: &impl Fn(&Path) -> bool,
) -> Vec<Value> {
    BROWSERS
        .iter()
        .filter(|b| find(b, windows, env, exists).is_some())
        .map(|b| json!({"id": b.id, "name": b.name}))
        .collect()
}

/// The real lookup: on Windows the three program folders come from the OS
/// ([`aib_sys::winshortcut::program_folder`], 3e53b REVIEW-acu N2), not the environment; on macOS
/// only `HOME` is read.
fn real_env(k: &str) -> Option<String> {
    if cfg!(windows) {
        return aib_sys::winshortcut::program_folder(k).map(|p| p.to_string_lossy().into_owned());
    }
    std::env::var(k).ok().filter(|v| !v.is_empty())
}

fn real_exists(p: &Path) -> bool {
    p.exists()
}

/// `relogin_browsers`: read only.
pub async fn list_act() -> Response {
    let got = tokio::task::spawn_blocking(|| found(cfg!(windows), &real_env, &real_exists))
        .await
        .unwrap_or_default();
    Json(json!({ "browsers": got })).into_response()
}

#[derive(Deserialize)]
struct Open {
    login_id: String,
    url: String,
    /// The page's choice for the family; an account's own browser goes first (Andy 11-28).
    #[serde(default)]
    browser: Option<String>,
}

fn refuse(s: StatusCode, why: &'static str) -> Response {
    (s, Json(json!({"error": why}))).into_response()
}

/// The command that opens `url` in `b` (program, arguments), or `None` when it is not here.
pub fn command_of(
    b: &Browser,
    url: &str,
    windows: bool,
    env: &impl Fn(&str) -> Option<String>,
    exists: &impl Fn(&Path) -> bool,
) -> Option<(PathBuf, Vec<String>)> {
    let at = find(b, windows, env, exists)?;
    if windows {
        Some((at, vec![url.to_owned()]))
    } else {
        // the .app found and checked here, not whichever copy the bundle id resolves to (3e53b
        // REVIEW-acu N1)
        Some((
            PathBuf::from("/usr/bin/open"),
            vec!["-a".into(), at.to_string_lossy().into_owned(), url.into()],
        ))
    }
}

/// `provider_relogin_open`, for the built-in page `by`.
pub async fn open_act(st: crate::api::AppState, body: Value, by: String) -> Response {
    let Ok(req) = serde_json::from_value::<Open>(body) else {
        return refuse(StatusCode::BAD_REQUEST, "bad_request");
    };
    let Some((state, provider)) = crate::provider_login::state_of(&req.login_id, &by) else {
        return refuse(StatusCode::NOT_FOUND, "login_id");
    };
    // the round's account's own browser when it has one (the first account's too), else the
    // page's choice for the family (Andy 11-28 09:1x)
    let account = crate::provider_login::account_of(&req.login_id, &by)
        .flatten()
        .unwrap_or_else(|| crate::account_relay::first_id(provider));
    let kept = crate::account_relay::browser_of(&account);
    let chosen = crate::account_relay::pick_browser(kept.as_deref(), req.browser.as_deref());
    let Some(b) = BROWSERS.iter().find(|b| Some(b.id) == chosen) else {
        return refuse(StatusCode::BAD_REQUEST, "browser");
    };
    if state != crate::provider_login::State::Running {
        return refuse(StatusCode::CONFLICT, "login_not_running");
    }
    // the provider's own sign-in address only, the same check the round's address passed
    let Some(url) = crate::provider_login::url_ok(&req.url, provider).filter(|u| *u == req.url)
    else {
        return refuse(StatusCode::BAD_REQUEST, "url");
    };
    let Some((prog, args)) = command_of(b, &url, cfg!(windows), &real_env, &real_exists) else {
        return refuse(StatusCode::NOT_FOUND, "browser_not_here");
    };
    let spawned = Command::new(&prog)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    match spawned {
        Ok(mut child) => {
            // `open` ends at once; a Windows browser keeps running: reap it off this task
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            crate::seats::side_event(
                &st,
                "provider_login",
                "provider.login_browser",
                json!({"provider": provider, "login_id": req.login_id, "browser": b.id}),
            )
            .await;
            Json(json!({"opened": true, "browser": b.id})).into_response()
        }
        Err(_) => refuse(StatusCode::INTERNAL_SERVER_ERROR, "open_failed"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env_of(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |k| {
            pairs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| (*v).to_owned())
        }
    }

    /// RB1: macOS finds an app bundle in /Applications or ~/Applications and opens it by bundle id.
    #[test]
    fn mac_opens_by_bundle_id() {
        let env = env_of(&[("HOME", "/Users/u")]);
        // built the way `find` builds it, so the test holds on Windows too (`\\` after a join)
        let want = PathBuf::from("/Users/u")
            .join("Applications")
            .join("Firefox.app");
        let here = move |p: &Path| p == want.as_path();
        let ff = &BROWSERS[0];
        let (prog, args) = command_of(ff, "https://claude.com/x", false, &env, &here).unwrap();
        assert_eq!(prog, PathBuf::from("/usr/bin/open"));
        assert_eq!(
            args,
            [
                "-a".to_owned(),
                PathBuf::from("/Users/u")
                    .join("Applications")
                    .join("Firefox.app")
                    .to_string_lossy()
                    .into_owned(),
                "https://claude.com/x".to_owned()
            ]
        );
        assert!(command_of(&BROWSERS[1], "https://claude.com/x", false, &env, &here).is_none());
    }

    /// RB2: Windows looks only under absolute install folders and runs the program with the address.
    #[test]
    fn windows_runs_the_program_from_an_absolute_folder() {
        let env = env_of(&[
            ("ProgramFiles", r"C:\Program Files"),
            ("LOCALAPPDATA", r"relative\x"),
        ]);
        let want = PathBuf::from(r"C:\Program Files\Mozilla Firefox\firefox.exe");
        let w2 = want.clone();
        let here = move |p: &Path| p == w2.as_path();
        let (prog, args) = command_of(&BROWSERS[0], "https://x.ai/a", true, &env, &here).unwrap();
        assert_eq!(prog, want);
        assert_eq!(args, ["https://x.ai/a"]);
        // a relative LOCALAPPDATA is not looked in, even if something answers there
        let any = |_: &Path| true;
        let only_rel = env_of(&[("LOCALAPPDATA", r"relative\x")]);
        assert!(find(&BROWSERS[4], true, &only_rel, &any).is_none());
        // Safari has no Windows path
        assert!(find(&BROWSERS[3], true, &env, &any).is_none());
    }

    /// RB3: the list says only what is here, in list order.
    #[test]
    fn the_list_is_what_is_here() {
        let env = env_of(&[]);
        let (c, f) = (
            PathBuf::from("/Applications").join("Google Chrome.app"),
            PathBuf::from("/Applications").join("Firefox.app"),
        );
        let here = move |p: &Path| p == c.as_path() || p == f.as_path();
        let ids: Vec<String> = found(false, &env, &here)
            .iter()
            .map(|v| v["id"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(ids, ["firefox", "chrome"]);
    }
}
