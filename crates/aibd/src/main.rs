// ctl.rs's MCP tool table is one json! of 43 tools since thread_react (001c4 12-15: release build
// rc=101, "recursion limit reached while expanding json_internal!" at 128)
#![recursion_limit = "256"]
mod ctl;
use aibd::{config::Config, platform, server};
use std::process::ExitCode;

fn init_tracing() {
    use tracing_subscriber::fmt::writer::MakeWriterExt;
    let filter = tracing_subscriber::EnvFilter::try_from_env("AIBD_LOG")
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    // ebab8 12-02 03:30: the same lines also into <data>/aibd.log, so a desktop aibd's answers
    // can be read without its window; no file there (or it cannot be opened) ⇒ stderr only
    let data = std::env::var_os("AIBD_DATA_DIR")
        .filter(|d| !d.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(platform::default_data_dir);
    // 3e53b REVIEW-win-no-console-plan-r0 M2: started with no window, aibd's stderr goes nowhere,
    // so a panic is written to <data>/aibd.log too
    if let Some(d) = data.clone() {
        aibd::logfile::log_panics(d);
    }
    match data.and_then(|d| aibd::logfile::open(&d)) {
        Some(f) => tracing_subscriber::fmt()
            .json()
            .with_env_filter(filter)
            .with_writer(std::io::stderr.and(std::sync::Mutex::new(f)))
            .init(),
        None => tracing_subscriber::fmt()
            .json()
            .with_env_filter(filter)
            .with_writer(std::io::stderr)
            .init(),
    }
}

const USAGE: &str = "usage: aibd [--version | selfcheck [--json] | support [--help] | ctl ... | setup [--uninstall | --rollback] | status ... | install ... | uninstall ... | import <summary|handoff> [--dry-run | --undo] | start | stop | --help]\n  (no argument: start the local server; aibd ctl --help for client commands)";

fn main() -> ExitCode {
    // Linux: started as a seat's reaper (platform::reaper), before anything else runs
    if let Some(code) = platform::reaper::run_if_asked() {
        return code;
    }
    // the system-wide keys' own process (aib_sys::hotkey): before any setting, file, key store or
    // runtime; a wrong argument ends it, it never becomes the server
    let raw: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if aib_sys::hotkey::asked(&raw) {
        return ExitCode::from(aib_sys::hotkey::run(&raw, &aibd::selfcheck::version_line()));
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    // 5b560 12-09 (the owner's r7 test: ticked in System Settings, 📸 still 403): aibd re-runs
    // itself to read the Screen Recording permission in a fresh process; it only reads
    if args.as_slice() == [aib_sys::capture::PREFLIGHT_ARG] {
        return ExitCode::from(aib_sys::capture::preflight_exit_code());
    }
    // Windows setup (PLAN-win-customer-today-c2f0b-1126): the same program renamed
    // AIB-Setup.exe and double-clicked installs itself instead of starting the server
    if args.is_empty() && std::env::current_exe().is_ok_and(|e| aibd::winsetup::is_setup_exe(&e)) {
        return match ctl::setup(true, ctl::SetupMode::Install) {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::from(1),
        };
    }
    // macOS (ebab8 11-27): AIB in Applications is `aibd ctl web`; the click has no window, so a
    // failure goes to the app's log next to aibd's
    if cfg!(target_os = "macos")
        && std::env::args_os()
            .next()
            .is_some_and(|a0| aibd::macapp::is_app_launch(&a0, &args))
    {
        return match ctl::run(&["web"]) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                aibd::macapp::log_failure(&e);
                ExitCode::from(1)
            }
        };
    }
    // Andy 11-27 10:1x: started as `aib` (the link install puts beside aibd), `aib web` is
    // `aibd ctl web`; nothing else is taken
    if std::env::args_os()
        .next()
        .is_some_and(|a0| aibd::aib_cmd::is_aib(&a0))
    {
        return match aibd::aib_cmd::ctl_args(&args).and_then(|a| ctl::run(&a)) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("aib: {e}");
                ExitCode::from(1)
            }
        };
    }
    match args.as_slice() {
        // the clean-install check (DESIGN-clean-check-aibd-cmds-c2f0b-1128 §A): read only
        ["setup", "--status"] | ["setup", "--status", "--json"] => {
            return ExitCode::from(ctl::setup_status(args.len() == 3));
        }
        ["setup"] | ["setup", "--uninstall" | "--rollback"] => {
            let mode = match args.get(1).copied() {
                Some("--uninstall") => ctl::SetupMode::Uninstall,
                Some("--rollback") => ctl::SetupMode::Rollback,
                _ => ctl::SetupMode::Install,
            };
            return match ctl::setup(false, mode) {
                Ok(()) => ExitCode::SUCCESS,
                Err(_) => ExitCode::from(1),
            };
        }
        // the selfcheck's own tree (Windows: no /bin/sh); hidden, not in USAGE
        [a, marker] if *a == platform::check_tree::ROOT_ARG => {
            return ExitCode::from(platform::check_tree::run_root(std::path::Path::new(marker)));
        }
        [a] if *a == platform::check_tree::LEAF_ARG => {
            return ExitCode::from(platform::check_tree::run_leaf());
        }
        [] => {}
        // 6770f 12-04: the 1.x owner-approval agent's program is aibd (macOS login skipped
        // /bin/bash); run as `aibd <tree>/src/cockpit/aib consent run-once`, hidden
        [aib, "consent", "run-once"] if aibd::consent_agent::runner_path(&args).is_some() => {
            return ExitCode::from(platform::consent_runner(aib));
        }
        // PLAN-consent-frontdoor r9 (first part): the approval agent run by aibd itself,
        // `<aibd> <aibd> consent run-once` (the second argument is a file for 1.x agent_loaded)
        // and the supervisor's question `… consent ask-stop`; hidden
        #[cfg(target_os = "macos")]
        [me, "consent", "run-once"] if aibd::consent_run::is_self(me) => {
            let exe = std::path::Path::new(me);
            return ExitCode::from(aibd::consent_run::run_once_here(exe));
        }
        // PLAN-ticket-cap-line 乙′ c7: a sheet's only way to a gate host (hidden; refused off the line)
        #[cfg(target_os = "macos")]
        ["consent", "ssh", host, "--", cmd] => {
            return ExitCode::from(aibd::consent_cap::client_main(host, cmd));
        }
        #[cfg(target_os = "macos")]
        [me, "consent", "ask-stop", rest @ ..] if aibd::consent_run::is_self(me) => {
            return ExitCode::from(aibd::consent_run::ask_stop_here(rest));
        }
        // DESIGN-gh-token-card L1: the one-shot credential helper a push's git runs (hidden)
        ["git-cred", rest @ ..] => return aibd::git_cred::main(rest),
        // account-relay M2: a Claude API key account seat's apiKeyHelper (hidden)
        ["acct-key", id] => return aibd::account_relay::key_main(id, None),
        ["acct-key", id, home] => {
            return aibd::account_relay::key_main(id, Some(std::path::Path::new(home)))
        }
        // S89-talk-1: the MCP server a seat's provider starts (hidden, not in USAGE)
        ["mcp"] | ["mcp", "--data-dir", _] => {
            return match ctl::mcp_run(args.get(2).copied()) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("aibd mcp: {e}");
                    ExitCode::from(1)
                }
            };
        }
        // N-now slice 2: a seat's Stop hook (exit 2 = block, the reason on stderr)
        ["ctl", "now-gate"] | ["ctl", "now-gate", "--data-dir", _] => {
            return ExitCode::from(ctl::now_gate_run(args.get(3).copied()));
        }
        // 待決收齊: a claude seat's other Stop hook
        ["ctl", "ask-card", "--data-dir", d] => {
            return ExitCode::from(ctl::ask_card_run(d));
        }
        ["ctl", rest @ ..] => {
            return match ctl::run(rest) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("aibd ctl: {e}");
                    ExitCode::from(1)
                }
            };
        }
        // §17-3: real conversations kept as files into the message library
        ["import", rest @ ..] => {
            let Some(dir) = std::env::var_os("AIBD_DATA_DIR")
                .map(std::path::PathBuf::from)
                .or_else(platform::default_data_dir)
            else {
                eprintln!("aibd import: no data folder");
                return ExitCode::from(2);
            };
            // the plan tree is read from this folder (519d0 04:2x: item.card was empty because
            // the import command never set it, so every card id looked unknown)
            aibd::workspace::set_data_dir(dir.clone());
            return match aibd::import::run(rest, &dir) {
                Ok(aibd::import::Done::Imported(c)) => {
                    println!("new {} already {} skipped {}", c.new, c.already, c.skipped);
                    ExitCode::SUCCESS
                }
                Ok(aibd::import::Done::Undone { posts, thread }) => {
                    println!(
                        "removed {posts} thread {}",
                        if thread { "removed" } else { "kept" }
                    );
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("aibd import: {e}");
                    ExitCode::from(2)
                }
            };
        }
        ["--version"] | ["-V"] => {
            println!("{}", aibd::selfcheck::version_line());
            return ExitCode::SUCCESS;
        }
        ["--help"] | ["-h"] => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        // T97-1m / T97-2m: install / status / uninstall / start / stop (aibd::install)
        [cmd @ ("status" | "install" | "uninstall" | "start" | "stop"), rest @ ..] => {
            // §20 (5d33a M1): a preview build never installs, starts or stops the real one
            if aibd::preview::is_preview() && aibd::preview::refuses_service_cmd(cmd) {
                eprintln!("aibd {cmd}: refused in the preview (AIBD_PREVIEW=1)");
                return ExitCode::from(aibd::install::RC_REFUSED);
            }
            let host = match aibd::install::Host::from_process() {
                Ok(h) => h,
                Err(e) => {
                    eprintln!("aibd {cmd}: {e}");
                    return ExitCode::from(aibd::install::RC_REFUSED);
                }
            };
            let ld = platform::launchd();
            let svc = aibd::install::Svc {
                ld: ld.as_ref(),
                health: &aibd::install::HttpHealth,
                pace: &aibd::install::pace,
                key: &aibd::install::HerePairKey,
            };
            let out = aibd::install::run(cmd, rest, &host, &svc);
            print!("{}", out.stdout);
            eprint!("{}", out.stderr);
            return ExitCode::from(out.code);
        }
        // T97-3m: update (the installed aibd decides; aibd::install::update)
        ["update", rest @ ..] => {
            // §20 (5d33a PREREAD-integws2 M2): a preview build never updates the real one
            if aibd::preview::is_preview() && aibd::preview::refuses_service_cmd("update") {
                eprintln!("aibd update: refused in the preview (AIBD_PREVIEW=1)");
                return ExitCode::from(aibd::install::RC_REFUSED);
            }
            // keep this build's version mark in the binary (read from the file by the next update)
            std::hint::black_box(aibd::install::update::VERSION_MARK.len());
            let host = match aibd::install::Host::from_process() {
                Ok(h) => h,
                Err(e) => {
                    eprintln!("aibd update: {e}");
                    return ExitCode::from(aibd::install::RC_REFUSED);
                }
            };
            let ld = platform::launchd();
            let svc = aibd::install::Svc {
                ld: ld.as_ref(),
                health: &aibd::install::HttpHealth,
                pace: &aibd::install::pace,
                key: &aibd::install::HerePairKey,
            };
            let cs = platform::codesign();
            let u = aibd::install::update::Upd {
                cs: cs.as_ref(),
                ap: &aibd::install::update::NoApprove,
                check: &aibd::install::update::ExeSelfCheck,
            };
            let out = aibd::install::update::run_update(rest, &host, &svc, &u);
            print!("{}", out.stdout);
            eprint!("{}", out.stderr);
            return ExitCode::from(out.code);
        }
        ["support", rest @ ..] => return ExitCode::from(aibd::support_act::cli(rest)),
        ["selfcheck"] => return selfcheck(false),
        ["selfcheck", "--json"] => return selfcheck(true),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    }
    init_tracing();
    // DECISION-21 J0 (Windows): aibd puts itself in a KILL_ON_JOB_CLOSE Job
    // before the runtime and before any child exists, and holds it until it
    // exits. Every session Job is nested in J0, so if aibd dies for any reason
    // the OS kills every tree it started. No "run unprotected" mode where the
    // platform has it; where it does not yet, that is logged, never silent.
    use aibd::platform::lifecycle::{Current, Lifecycle, Step};
    let kill_on_exit = match <Current as Lifecycle>::kill_on_exit() {
        Step::Done(Ok(g)) => Some(g),
        Step::Done(Err(tag)) => {
            tracing::error!(
                error = tag,
                "j0: cannot put aibd in its Job; refusing to start"
            );
            return ExitCode::from(1);
        }
        Step::Unsupported { step, why } => {
            tracing::warn!(
                step = step.name(),
                why,
                "kill on exit: not on this platform yet"
            );
            None
        }
        Step::NotApplicable { .. } => None,
    };
    let code = match aibd::runtime::build() {
        Ok(rt) => rt.block_on(run()),
        Err(e) => {
            tracing::error!(error = %e, "runtime");
            ExitCode::from(1)
        }
    };
    // J0 is never closed by aibd itself (1ced7 #806 L1): closing the last handle of a
    // KILL_ON_JOB_CLOSE Job kills every process in it, aibd included, before `code` is
    // returned, so a clean stop would end with the Job's kill code. The OS closes the
    // handle when the process exits (after its exit code is set), which still kills
    // whatever sessions are left. selfcheck does the same.
    std::mem::forget(kill_on_exit);
    code
}

async fn run() -> ExitCode {
    // Linux (3e53b REVIEW-subreaper r1 乙): seats start through this program as their reaper
    if let Some(exe) = platform::reaper::own_exe() {
        platform::reaper::use_exe(exe);
    }
    // pv16 (3e53b RULING-pv16-orphans 題 3 甲): said once at start; nothing else changes
    #[cfg(target_os = "linux")]
    if std::process::id() == 1 {
        tracing::warn!(
            "aibd is PID 1 with no init: what stopped seats leave behind is never reaped; start the container with --init"
        );
    }
    let cfg = match Config::from_lookup(|k| std::env::var(k).ok(), platform::default_data_dir()) {
        Ok(c) => c,
        Err(e) => {
            tracing::error!(error = %e, "config");
            return ExitCode::from(2);
        }
    };
    // macOS: before any timer, reading or fork of this aibd, so no child (a seat, or a
    // short git / gh / ps) dies in `fork` on libnotify's one-time start
    #[cfg(target_os = "macos")]
    aib_sys::held::fork_ready();
    // S79 A2: the 10-minute aib-drive wake, only with AIBD_DRIVE_WAKE=1
    aibd::drive_wake::start(|k| std::env::var(k).ok());
    // N-web-dmbridge: the switches live in <data>/bridge.json (a preview's environment is
    // cleared); the mirror only with "dm_mirror": true there
    aibd::bridge_cfg::set_dir(&cfg.data_dir);
    // AI 資源規矩 (DESIGN-resource-budget-001c4-1215 r4 §13): <data>/rules.json, read fresh
    aibd::rules::set_dir(&cfg.data_dir);
    aibd::folders::prepare(&cfg.data_dir);
    // afb95 H (5b560 VERIFY 12-09): aibd itself must not hold Screen Recording; said once here
    let _ = aibd::screen_capture::warn_if_ticked(aib_sys::capture::allowed);
    aibd::dm_import::start(|k| std::env::var(k).ok(), cfg.data_dir.clone());
    if let Ok(exe) = std::env::current_exe() {
        aibd::hotkeys::set_exe(exe);
    }
    let shutdown = platform::shutdown_signal();
    match server::run(cfg, shutdown, |s| {
        // Port and file locations only; the token value is never printed.
        println!(
            "{}",
            serde_json::json!({"listening": s.addr.to_string(), "token_file": s.token_path})
        );
    })
    .await
    {
        Ok(()) => ExitCode::SUCCESS,
        Err(server::StartError::AlreadyRunning) => {
            tracing::error!("already running");
            ExitCode::from(3)
        }
        Err(e) => {
            tracing::error!(error = %e, "aibd failed");
            ExitCode::FAILURE
        }
    }
}

/// Print what this build can do here; rc 1 only when a check failed.
fn selfcheck(json: bool) -> ExitCode {
    let cfg = Config::from_lookup(|k| std::env::var(k).ok(), platform::default_data_dir())
        .map_err(|e| e.to_string());
    let lineage = std::sync::Arc::new(aibd::lineage::Lineage::detect());
    // Windows: aibd's start-up J0 step, run here and read back (1ced7 11-15); the check
    // tree below then runs nested in it, as a session does. The Job is never dropped:
    // closing J0 (KILL_ON_JOB_CLOSE) would end this process before its exit code is
    // set; the OS closes the handle when the process exits.
    #[cfg(windows)]
    let j0 = {
        let (seen, held) = aibd::selfcheck::check_j0();
        std::mem::forget(held);
        Some(seen)
    };
    #[cfg(not(windows))]
    let j0: Option<aibd::selfcheck::J0Seen> = None;
    // contract §6: one real start + stop, with the same lineage a session uses
    let process = aibd::selfcheck::process_row(&aibd::selfcheck::check_process_management(
        platform::default_spawn(),
        Some(lineage.clone()).filter(|l| l.enabled()),
    ));
    let mut rows = aibd::selfcheck::rows(
        cfg,
        &lineage,
        &platform::child_reaping(),
        std::env::consts::OS,
        process,
        j0.as_ref(),
    );
    // the channel this aibd really uses: on Windows an unset AIBD_PAIRING is Hello (8ced9f3eb6;
    // f163c / 3e53b N1 on c2904f8cfa: the row said off)
    rows.push(aibd::selfcheck::pairing_row(
        std::env::var("AIBD_PAIRING").ok().as_deref(),
        std::env::consts::OS,
    ));
    rows.push(aibd::selfcheck::web_live_row(aibd::static_files::WEB_LIVE));
    // pv16 (3e53b RULING-pv16-orphans 題 2 / 3 甲): after the check tree above, since the
    // probe makes this process the child subreaper
    #[cfg(target_os = "linux")]
    let reaper_probe = Some(platform::reaper::probe());
    #[cfg(not(target_os = "linux"))]
    let reaper_probe = None;
    rows.push(aibd::selfcheck::seat_reaper_row(
        std::env::consts::OS,
        reaper_probe,
    ));
    rows.push(aibd::selfcheck::pid1_row(
        std::env::consts::OS,
        std::fs::read_to_string("/proc/1/comm").ok().as_deref(),
    ));
    rows.push(aibd::selfcheck::starter_row(
        &aibd::winstart::embedded(),
        cfg!(windows),
    ));
    // the starter beside the installed aibd.exe, read only (第 4 段 third commit): off Windows
    // nothing is read
    let on_disk = if cfg!(windows) {
        match ctl::local_app_data().and_then(|d| aibd::winsetup::places(Some(&d)).ok()) {
            Some(p) => aibd::selfcheck::read_installed(&p.start),
            None => aibd::selfcheck::OnDisk::Unknown,
        }
    } else {
        aibd::selfcheck::OnDisk::Unknown
    };
    rows.push(aibd::selfcheck::starter_installed_row(
        &aibd::winstart::embedded(),
        &on_disk,
        cfg!(windows),
    ));
    if json {
        println!("{}", aibd::selfcheck::render_json(&rows));
    } else {
        print!("{}", aibd::selfcheck::render_text(&rows));
    }
    ExitCode::from(aibd::selfcheck::exit_code(&rows))
}
