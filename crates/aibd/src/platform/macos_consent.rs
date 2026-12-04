//! macOS half of [`crate::consent_agent`]: the look every minute and the 1.x runner exec
//! (6770f PLAN-consent-agent-after-reboot-6770f-1204 r0).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::consent_agent::{self as ca, Now};

static LOOKING: AtomicBool = AtomicBool::new(false);

/// Only the aibd launchd started as `app.ez2.aibd` looks after the agent: a demo or test
/// instance (another port, another data folder) never rewrites the owner's plist.
fn is_the_installed_aibd() -> bool {
    std::env::var("XPC_SERVICE_NAME").is_ok_and(|v| v == crate::install::DEFAULT_LABEL)
}

fn home() -> Option<PathBuf> {
    directories::BaseDirs::new().map(|b| b.home_dir().to_path_buf())
}

/// Start the look (once a process; a no-op for any other aibd, or while dry).
pub fn start() {
    if !is_the_installed_aibd() || crate::dryrun::on() || LOOKING.swap(true, Ordering::SeqCst) {
        return;
    }
    let Some(home) = home() else {
        return;
    };
    let Some(aibd) = std::env::current_exe()
        .ok()
        .and_then(|p| p.to_str().map(str::to_owned))
        .filter(|p| p.starts_with('/') && p.ends_with("/aibd") && !p.contains("/target/"))
    else {
        tracing::warn!("consent agent: this aibd's own path is not usable; not looking");
        return;
    };
    let plist = home
        .join("Library/LaunchAgents")
        .join(format!("{}.plist", ca::LABEL));
    let spawned = std::thread::Builder::new()
        .name("aibd-consent-agent".into())
        .spawn(move || {
            let op = crate::timers::CONSENT_AGENT_LOOK.begin(None);
            // the switch is read once: changing it means starting aibd again (f163c N2)
            let reload = std::env::var(ca::RELOAD_SWITCH).is_ok_and(|v| v == "1");
            let mut failed = None;
            loop {
                let now = ca::look_once(
                    &super::macos_launchd::Real,
                    &plist,
                    &home,
                    &aibd,
                    reload,
                    &mut failed,
                );
                // date(1) only for the reload note (f163c r5 N1)
                let local = if now == Now::Reloaded {
                    local_now()
                } else {
                    String::new()
                };
                if ca::keep(now.clone(), crate::sessions::now_rfc3339(), &local) {
                    match &now {
                        Now::Loaded => tracing::info!("consent agent: loaded"),
                        Now::Swapped => tracing::info!(
                            "consent agent: now runs under aibd (loaded again, read back)"
                        ),
                        Now::Reloaded => tracing::warn!(
                            "consent agent: was not loaded; loaded again (read back)"
                        ),
                        Now::Missing(w) => tracing::warn!(why = %w, "consent agent: not loaded"),
                        Now::Unknown(w) => {
                            tracing::warn!(why = %w, "consent agent: could not look")
                        }
                    }
                }
                if !op.tick() {
                    break;
                }
            }
        });
    if spawned.is_err() {
        LOOKING.store(false, Ordering::SeqCst);
    }
}

/// This Mac's local `YYYY-MM-DD HH:MM:SS` from `date(1)` (the workspace forbids `unsafe`, so no
/// localtime_r; as [`crate::touch::until_text`]); UTC with 「UTC」 when `date` cannot say.
fn local_now() -> String {
    let out = std::process::Command::new("/bin/date")
        .arg("+%Y-%m-%d %H:%M:%S")
        .output();
    match out {
        Ok(o) if o.status.success() => {
            let t = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if t.len() == 19 && t.is_ascii() && crate::touch::clock_ok(&t[11..]) {
                return t;
            }
        }
        _ => {}
    }
    let u = crate::sessions::now_rfc3339();
    format!("{} UTC", u.get(..19).unwrap_or(&u).replace('T', " "))
}

/// `aibd <tree>/src/cockpit/aib consent run-once`: become the 1.x runner (same environment,
/// same arguments, `/bin/bash` as 1.x ran it). Returns only when exec failed.
pub fn exec_runner(aib: &str) -> u8 {
    use std::os::unix::process::CommandExt;
    let e = std::process::Command::new("/bin/bash")
        .args([aib, "consent", "run-once"])
        .exec();
    eprintln!("aibd: could not run the consent agent: {e}");
    1
}
