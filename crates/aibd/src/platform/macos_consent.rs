//! macOS half of [`crate::consent_agent`] and [`crate::launch_agents`]: the look every minute
//! and the 1.x runner exec (6770f PLAN-consent-agent-after-reboot r0, PLAN-agents-reload r5).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::consent_agent::{self as ca, Now};
use crate::launch_agents as la;

static LOOKING: AtomicBool = AtomicBool::new(false);

/// Only the aibd launchd started as `app.ez2.aibd` looks after the agent: a demo or test
/// instance (another port, another data folder) never rewrites the owner's plist.
fn is_the_installed_aibd() -> bool {
    std::env::var("XPC_SERVICE_NAME").is_ok_and(|v| v == crate::install::DEFAULT_LABEL)
}

fn home() -> Option<PathBuf> {
    directories::BaseDirs::new().map(|b| b.home_dir().to_path_buf())
}

/// `/usr/sbin/sysctl -n <name>`, trimmed; `None` when it cannot say.
fn sysctl(name: &str) -> Option<String> {
    let o = std::process::Command::new("/usr/sbin/sysctl")
        .args(["-n", name])
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    let t = String::from_utf8_lossy(&o.stdout).trim().to_string();
    (!t.is_empty()).then_some(t)
}

/// The labels `launchctl print-disabled` lists as disabled (once a look, f163c N3); `None` when
/// it cannot say: that look then neither looks at the approval agent nor loads any other
/// (3e53b L2, f163c N1).
fn disabled(domain: &str) -> Option<std::collections::BTreeSet<String>> {
    std::process::Command::new("/bin/launchctl")
        .args(["print-disabled", domain])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| la::parse_disabled(&String::from_utf8_lossy(&o.stdout)))
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Start the look (once a process; a no-op for any other aibd, or while dry). `data` is aibd's
/// data folder (the boot mark and the reload note are kept under its `state/`).
pub fn start(data: &Path) {
    // dev-walk (afb95 r1-code L1): a dev-test aibd never looks at or reloads this account's agents
    if !is_the_installed_aibd()
        || crate::dev_walk::active().is_some()
        || crate::dryrun::on()
        || LOOKING.swap(true, Ordering::SeqCst)
    {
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
    let dir = home.join("Library/LaunchAgents");
    let plist = dir.join(format!("{}.plist", ca::LABEL));
    let boot_file = la::state_file(data, la::BOOT_FILE);
    let note_file = la::state_file(data, la::NOTE_FILE);
    let data_dir = data.to_path_buf();
    let spawned = std::thread::Builder::new()
        .name("aibd-launch-agents".into())
        .spawn(move || {
            let op = crate::timers::AGENTS_LOOK.begin(None);
            let real = super::macos_launchd::Real;
            // the switch is read once: changing it means starting aibd again (f163c N2)
            let reload = std::env::var(ca::RELOAD_SWITCH).is_ok_and(|v| v == "1");
            // the window of this boot, fixed at start (f163c r2 M, r3 N)
            let session = sysctl("kern.bootsessionuuid");
            let secs = sysctl("kern.boottime").and_then(|t| la::parse_boottime(&t));
            let mark = la::boot_window(&boot_file, session.as_deref(), secs, unix_now());
            // aibd itself becomes the approval agent only where there is an owner key, the one
            // `consent run-once` signs with (PLAN-consent-frontdoor r9; 3e53b r8 3). Looked at
            // only: presence_here would mend the key folders beside the server's own start
            // (f163c REVIEW-frontdoor1 M1); run-once checks the key itself before each pass
            let to_self = crate::touch::owner_key_there(&data_dir);
            let mut note = la::read_note(&note_file);
            let mut failed = None;
            let mut failed_others = BTreeMap::new();
            let mut last = String::new();
            loop {
                let at = crate::sessions::now_rfc3339();
                let in_win = mark.as_ref().is_some_and(|m| la::in_window(m, unix_now()));
                let Some(dis) = disabled(&crate::install::Launchd::domain(&real)) else {
                    // 3e53b r2 N1: a look that cannot tell what is disabled changes nothing,
                    // the cards of the last look included (a disabled agent is not "not running")
                    if last != UNREAD {
                        tracing::warn!("agents: launchctl print-disabled unreadable; this look changes nothing");
                        last = UNREAD.into();
                    }
                    if !op.tick() {
                        break;
                    }
                    continue;
                };
                let dis_read = Some(&dis);
                let mut reloaded: Vec<String> = Vec::new();
                let mut left: Vec<(String, la::Why)> = Vec::new();
                let mut said: Vec<String> = Vec::new();
                if la::consent_may_look(dis_read) {
                    // the approval agent: at any time (D1), not only in the window
                    let now = ca::look_once_to(&real, &plist, &home, &aibd, reload, to_self, &mut failed);
                    said.push(format!("consent {now:?}"));
                    match now {
                        Now::Reloaded => reloaded.push(ca::LABEL.into()),
                        Now::Missing(_) => left.push((ca::LABEL.into(), la::Why::Off)),
                        Now::Loaded | Now::Swapped | Now::Unknown(_) => {}
                    }
                } else {
                    said.push("consent disabled".into());
                }
                let may = la::others_may_load(reload, dis_read.is_some(), mark.as_ref(), unix_now());
                for e in la::LIST {
                    let s = la::look_entry(&real, &dir, &home, e, &dis, may, &mut failed_others);
                    said.push(format!("{} {s:?}", e.label));
                    match s {
                        la::Seen::Reloaded => reloaded.push(e.label.into()),
                        la::Seen::Left(w) => left.push((e.label.into(), w)),
                        la::Seen::Running | la::Seen::Disabled | la::Seen::Gone => {}
                    }
                }
                let unreg = la::unregistered(&dir, &dis);
                if !reloaded.is_empty() {
                    // date(1) only when there is a note to write (f163c r5 N1)
                    if let Some(n) = la::note_after(
                        note.as_ref(),
                        &reloaded,
                        &left,
                        &unreg,
                        mark.as_ref(),
                        in_win,
                        &at,
                        &local_now(),
                    ) {
                        if let Err(e) = la::write_note(&note_file, &n) {
                            tracing::warn!(error = %e, "agents: the reload note could not be kept on disk");
                        }
                        note = Some(n);
                    }
                }
                la::set_cards(
                    la::off_card(&left, &at),
                    note.as_ref().map(la::note_card),
                    (reload && !to_self).then(|| la::owner_key_card(&at)),
                );
                let now_said = said.join("; ");
                if now_said != last {
                    if reloaded.is_empty() {
                        tracing::info!(look = %now_said, "agents: looked");
                    } else {
                        tracing::warn!(look = %now_said, reloaded = ?reloaded, "agents: loaded again (read back)");
                    }
                    last = now_said;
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

const UNREAD: &str = "print-disabled unreadable";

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
