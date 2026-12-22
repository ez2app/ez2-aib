//! Startup sequence: dirs -> single-instance lock -> store + integrity check ->
//! bind loopback -> token + run info -> serve until shutdown -> remove token.

use crate::api::{self, AppState, API_VERSION};
use crate::config::Config;
use crate::guard::GuardConfig;
use crate::platform;
use crate::token::Token;
use aib_store::Store;
use std::future::Future;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("another aibd is already running for this data directory")]
    AlreadyRunning,
    #[error("store: {0}")]
    Store(#[from] aib_store::StoreError),
    #[error("database integrity check failed; refusing to start (restore from backup)")]
    Integrity,
    /// A11: `revive-policy.json` is there but cannot be used (a9136 11-13:
    /// stop with the reason, never fall back to defaults quietly).
    #[error("revive policy: {0}")]
    RevivePolicy(String),
}

/// How long a start waits for `aibd.lock` before it says `AlreadyRunning`.
///
/// macOS: a program aibd holds between `fork` and `exec` (`aib_sys::held`, #614) keeps copies of
/// every fd of the process, `aibd.lock` included, until it execs or gives up at
/// `aib_sys::held::HOLD_LIMIT` (5 s). A restart right after a crash, or a second server in the
/// same process (the integration tests), would otherwise see the lock taken by a child that is
/// about to let it go (main 74ec2d39 red: session_queue restart test 3/3 on macOS). So wait out
/// one hold, plus a margin. A second aibd that really runs is still refused, 6 s later.
/// Elsewhere nothing is held before exec: no wait.
#[cfg(target_os = "macos")]
pub const LOCK_WAIT: std::time::Duration =
    std::time::Duration::from_millis(aib_sys::held::HOLD_LIMIT as u64 + 1_000);
#[cfg(not(target_os = "macos"))]
pub const LOCK_WAIT: std::time::Duration = std::time::Duration::ZERO;

/// Take the single-instance lock, retrying for up to [`LOCK_WAIT`] on the registered
/// `startup.lock_wait` timer (ADR 0005: no ad-hoc sleeps), off the async runtime.
/// An event journal writing to `store`, each event its own aggregate of `aggregate` (one
/// sequence, an `ev_` id).
fn journal_to(store: Arc<Store>, aggregate: &'static str) -> crate::pairing::Journal {
    Arc::new(move |kind, payload| {
        let Ok(id) = crate::sessions::new_id("ev_") else {
            return;
        };
        let _ = store.append(vec![aib_store::NewEvent {
            event_id: id.clone(),
            aggregate_type: aggregate.into(),
            aggregate_id: id,
            sequence: 1,
            event_type: kind.into(),
            correlation_id: None,
            occurred_at: crate::sessions::now_rfc3339(),
            payload,
        }]);
    })
}

async fn instance_lock_waiting(p: &std::path::Path) -> Result<std::fs::File, StartError> {
    if let Some(l) = platform::instance_lock(p)? {
        return Ok(l);
    }
    if LOCK_WAIT.is_zero() {
        return Err(StartError::AlreadyRunning);
    }
    let p = p.to_path_buf();
    tokio::task::spawn_blocking(move || {
        let op =
            crate::timers::STARTUP_LOCK_WAIT.begin(Some(std::time::Instant::now() + LOCK_WAIT));
        while op.tick() {
            if let Some(l) = platform::instance_lock(&p)? {
                return Ok(l);
            }
        }
        Err(StartError::AlreadyRunning)
    })
    .await
    .map_err(|e| StartError::Io(std::io::Error::other(e)))?
}

/// Information handed back to the caller (and tests) once listening.
#[derive(Debug, Clone)]
pub struct Started {
    pub addr: SocketAddr,
    pub token_path: PathBuf,
    pub run_info_path: PathBuf,
}

/// A seat's turn is over (or it was started): what waited for that, in this order.
async fn turn_end(st: AppState, seat: String) {
    // a lower the person asked for during the turn is taken now, before anything starts another
    crate::perm_apply::lower_after_turn(&st, &seat).await;
    // 暫時提權: a raise that waits for this turn's end comes before what waits for it
    crate::perm_raise_do::turn_over(&st, &seat).await;
    crate::seat_send::redeliver(st.clone(), seat.clone()).await;
    // N-webonly-c32: then its open messages that are due are named once more
    crate::mail_nudge::nudge(st, seat.clone()).await;
    // FLOW 3.3.3: then, still idle, it is told of the person's notes that wait for it
    crate::dev_flow_notes::turn_over(seat).await;
}

pub async fn run(
    cfg: Config,
    shutdown: impl Future<Output = ()> + Send + 'static,
    on_started: impl FnOnce(Started) + Send,
) -> Result<(), StartError> {
    let dirs = platform::OsDirs(cfg.data_dir.clone());
    // DESIGN-keychain-once L2: aibd holds the API keys in use; no core file is ever written of
    // it, whatever the shell's limit says (unix; Windows writes no minidump of its own)
    #[cfg(unix)]
    {
        use nix::sys::resource::{setrlimit, Resource};
        let _ = setrlimit(Resource::RLIMIT_CORE, 0, 0);
    }
    // a launchd job starts with 256 open files at most; many seats and pages need more
    crate::open_files::at_start();
    // N-web-dmbridge: <data>/bridge.json is where legacy_send reads its switch
    crate::bridge_cfg::set_dir(&cfg.data_dir);
    // Andy 12-08 16:5x: the whole machine's next_auto_limit (0 = off), as last set on the page
    crate::seat_next_send::load_limit(&cfg.data_dir);
    // S11-3 密語備援: the passphrase files and their one lock (passphrase_keep.rs)
    crate::passphrase_keep::set_dir(&cfg.data_dir);
    // DESIGN-pr-api-7b81e-1121: what a pull request is opened with, where the platform has it
    if let Some(api) = crate::pr_api::platform_api() {
        crate::pr_open::set_api(api);
    }
    // DESIGN-gh-token-card-7b81e-1121: where a pasted token is checked and kept
    if let Some(k) = crate::pr_api::platform_keeper() {
        crate::gh_token::set_keeper(k);
    }
    crate::gh_view::log_override();
    let run_dir = dirs.run_dir();
    platform::create_private_dir(&dirs.data_dir())?;
    platform::create_private_dir(&run_dir)?;

    let _lock = instance_lock_waiting(&run_dir.join("aibd.lock")).await?;
    // the tokens of the last run's seats are dead; so go their files. Only now, as below.
    if let Err(e) = crate::seat_token::clear_stale(&dirs.data_dir()) {
        tracing::warn!(error = %e, "the last run's seat token files are still there (the tokens are dead)");
    }
    // L1c (IFACE-provider-lifecycle §3.8, N2): a provider download the last run left behind
    // goes; a link there goes as the link. Only now: no other aibd is running.
    match crate::provider_fetch::clean_downloads(&dirs.data_dir()) {
        0 => {}
        n => tracing::info!(left = n, "provider downloads of the last run removed"),
    }
    // B3 slice 4 (3e53b REVIEW-hostexec L3): a host_exec run's files the last run left behind
    match crate::host_jump::clear_stale(&crate::host_jump::run_files_dir(&dirs.data_dir())) {
        0 => {}
        n => tracing::info!(left = n, "host_exec run files of the last run removed"),
    }
    let revive_policy =
        crate::alive::RevivePolicy::load(&dirs.data_dir()).map_err(StartError::RevivePolicy)?;
    tracing::info!(
        alive_alert = revive_policy.alive_alert,
        auto_revive = revive_policy.auto_revive,
        alive_after_s = revive_policy.alive_after_s,
        "revive policy"
    );
    if let Some(was) = platform::keep_child_zombies() {
        // inherited from whoever started us (SIG_IGN survives exec): without
        // this every group stop would be unverified (ADR 0008 rule 3)
        tracing::warn!(sigchld = was, "SIGCHLD reset to default");
    }

    let db = dirs.data_dir().join("aibd.sqlite");
    platform::private_db_file(&db)?;
    let db2 = db.clone();
    let store = tokio::task::spawn_blocking(move || Store::open(&db2))
        .await
        .map_err(|e| std::io::Error::other(e.to_string()))??;
    platform::restrict_db_sidecars(&db)?;
    if !store.integrity_ok()? {
        return Err(StartError::Integrity);
    }
    // 043dd T81 N1: a stop cut off by the last exit can be asked again (stopping a
    // stopped session does nothing), so its key is given back; a start's stays (it
    // may have started something)
    match store.idem_release_unfinished("DELETE ") {
        Ok(0) => {}
        Ok(n) => tracing::info!(keys = n, "unfinished stop keys of the last run given back"),
        Err(e) => tracing::warn!(error = %e, "unfinished stop keys not given back"),
    }
    let store = Arc::new(store);
    // N-ws-dismiss-persist: 「暫不處理」 stays off after a restart
    let st0 = store.clone();
    match tokio::task::spawn_blocking(move || crate::slots::reload_taken(&st0)).await {
        Ok(Ok(n)) => tracing::info!(dismissed = n, "slot dismissals replayed"),
        Ok(Err(e)) => tracing::warn!(error = %e, "slot dismissals not replayed"),
        Err(e) => tracing::warn!(error = %e, "slot dismissals not replayed"),
    }
    // DESIGN-ai-rooms 2.2: the rooms' moves journaled as `seat.now`, back (state only)
    let st1 = store.clone();
    match tokio::task::spawn_blocking(move || crate::rooms::reload(&st1)).await {
        Ok(Ok(n)) => tracing::info!(moves = n, "room moves replayed"),
        Ok(Err(e)) => tracing::warn!(error = %e, "room moves not replayed"),
        Err(e) => tracing::warn!(error = %e, "room moves not replayed"),
    }
    // S89-talk-2a: the message library is its own file (never a migration of aibd.sqlite,
    // so an older aibd still starts); rows a stop left without their event get one now
    let msg_path = dirs.data_dir().join(aib_store::MESSAGES_FILE);
    platform::private_db_file(&msg_path)?;
    let (mp, st2) = (msg_path.clone(), store.clone());
    // 519d0 11-18: the person's stable key; old per-credential keys are merged into it
    let keys = crate::person::load_or_make(&dirs.data_dir())?;
    let (k2, data2) = (keys.clone(), dirs.data_dir());
    let messages = tokio::task::spawn_blocking(move || {
        let db = aib_store::MessageDb::open(&mp)?;
        let book = crate::contacts::Book::new(&data2);
        match crate::person::merge_old_keys(&k2, &db, &book) {
            (Ok(0), Ok(0)) => {}
            (rows, entries) => tracing::info!(
                rows = ?rows.ok(), contacts = ?entries.ok(),
                "old page keys merged into the person's key"
            ),
        }
        match crate::messages::reconcile(&db, &st2) {
            Ok(0) => {}
            Ok(n) => tracing::info!(rows = n, "messages without their event recovered"),
            Err(e) => tracing::warn!(error = %e, "messages not reconciled"),
        }
        // host seat swap r1 (3e53b L2): no run of this aibd has begun, so a row still saying
        // running was cut by a swap or a stop of an earlier one
        match db
            .host_exec_log_mark_left(crate::host_exec::RUNNING_WORD, crate::host_exec::LEFT_WORD)
        {
            Ok(0) => {}
            Ok(n) => tracing::info!(rows = n, "host runs an earlier aibd left marked"),
            Err(e) => tracing::warn!(error = %e, "host runs left not marked"),
        }
        // 3e53b L1: an undo the last aibd held when it was ended is handed back
        match crate::merge_acts::hand_back_at_start(&db) {
            Ok(0) => {}
            Ok(n) => tracing::info!(batches = n, "merge undos the last run held are handed back"),
            Err(e) => tracing::warn!(error = %e, "held merge undos not handed back"),
        }
        Ok::<_, aib_store::StoreError>(db)
    })
    .await
    .map_err(|e| std::io::Error::other(e.to_string()))??;
    platform::restrict_db_sidecars(&msg_path)?;
    let messages = Arc::new(messages);
    // r41 #13: where the owner's library row is read (brain_root checks it at each read)
    crate::brain_lib::init(messages.clone(), dirs.data_dir());
    crate::person::set(keys);
    // N-workspace second wave: the assignments are their own file too; one that will not
    // open leaves aibd running and those routes answering 503 (logged here)
    let ws_path = dirs.data_dir().join(aib_store::WORKSPACE_FILE);
    let opened = match platform::private_db_file(&ws_path) {
        Ok(()) => {
            let p = ws_path.clone();
            tokio::task::spawn_blocking(move || aib_store::WorkspaceDb::open(&p).ok())
                .await
                .ok()
                .flatten()
        }
        Err(_) => None,
    };
    match opened {
        Some(db) => {
            if let Err(e) = platform::restrict_db_sidecars(&ws_path) {
                tracing::warn!(error = %e, "workspace file sidecars not restricted");
            }
            let db = Arc::new(db);
            let (d2, s2, dd) = (db.clone(), store.clone(), dirs.data_dir());
            let _ = tokio::task::spawn_blocking(move || {
                crate::workspace::import_at_start(&d2, &s2, &dd);
            })
            .await;
            crate::assign::set_db(db);
        }
        None => tracing::warn!("workspace file not opened; assignments are unavailable"),
    }
    // FLOW 1.1 (AI Dev Flow 做法 r2 第 5 節): its own file, opened as the workspace file is (one
    // that will not open leaves aibd running), but the reason is kept for its routes' 503;
    // rows a stop left without their event get it now, looked for first
    let fp = dirs.data_dir().join(aib_store::flow::FLOW_FILE);
    let st3 = store.clone();
    let flow = tokio::task::spawn_blocking(move || crate::dev_flow::start(&fp, &st3))
        .await
        .unwrap_or_else(|e| Err(e.to_string()));
    if let Err(why) = &flow {
        tracing::warn!(reason = %why, "AI Dev Flow file not opened; its routes answer 503");
    }
    crate::dev_flow::set_opened(flow);
    // 甲段其餘 §C (3.4.0 等資源): the tasks waiting for disk space, read again from the file (one
    // past its 24 h turns to 等你按, the rest begin dev_flow.resource_wait)
    if let Ok(db) = crate::dev_flow::opened() {
        let st4 = store.clone();
        let _ =
            tokio::task::spawn_blocking(move || crate::dev_flow_resource::install(db, st4)).await;
    }
    // FLOW 6.2.2: a rollback a stop left with no end is ended `interrupted`, its lock with it
    if let Ok(db) = crate::dev_flow::opened() {
        let st5 = store.clone();
        let hooks = crate::seats::seat_git_hooks(&dirs.data_dir().join("sessions"));
        // its git reads the author's folder, which may be on a disk asleep or gone: aibd does not
        // wait for it (afb95 int6 N4); the project stays locked until it is done
        let left = crate::dev_flow_rollback::left(&db);
        let run = move || {
            let after = crate::dev_flow_rollback::walk_backfills;
            crate::dev_flow_rollback::start(&db, &st5, &hooks, left, &after);
        };
        let t = std::thread::Builder::new().name("dev-flow-rollback".to_owned());
        if let Err(e) = t.spawn(run) {
            tracing::warn!(error = %e, "dev-flow: the rollbacks a stop cut short not looked at");
        }
    }

    let listener = tokio::net::TcpListener::bind(cfg.bind).await?;
    let addr = listener.local_addr()?;

    let token = Token::generate()?;
    let token_path = run_dir.join("aibd.token");
    platform::write_private_file(&token_path, token.expose().as_bytes())?;
    let run_info_path = run_dir.join("aibd.json");
    let info = serde_json::json!({
        "port": addr.port(),
        "ip": addr.ip().to_string(),
        "pid": std::process::id(),
        "api_version": API_VERSION,
    });
    platform::write_private_file(&run_info_path, info.to_string().as_bytes())?;

    // pairing (ADR 0006 §7): Windows / macOS pair through the owner's Hello / fingerprint unless
    // AIBD_PAIRING says otherwise; the weak terminal y stays opt-in, since it is not an independent
    // channel against a same-account AI (see crate::pairing)
    let channel = crate::pairing::ConfirmChannel::from_env_here(
        std::env::var("AIBD_PAIRING").ok().as_deref(),
        crate::pairing::presence_os(std::env::consts::OS),
    );
    if channel == crate::pairing::ConfirmChannel::TouchId {
        tracing::info!("pairing is on; the owner's fingerprint confirms it (crate::touch)");
    } else if channel != crate::pairing::ConfirmChannel::Off {
        tracing::warn!(
            channel = channel.as_str(),
            method = channel.method().unwrap_or(""),
            "WEAK pairing is on; its confirmation is UNVERIFIED against an AI on the same account"
        );
    }
    // S89-dgrs (Andy 11-18 02:5x 「全開」, QUEUE-focus r4 §1): this machine's own switch lets a
    // dgrs seat take a confirmed page's text too; off unless set, and still journaled as
    // verified_person false
    let dgrs_input = crate::seat_input::dgrs_from_env_value(
        std::env::var("AIBD_SEAT_INPUT_DGRS").ok().as_deref(),
    );
    crate::seat_input::set_dgrs_input(dgrs_input);
    if dgrs_input {
        tracing::warn!(
            "a dgrs seat takes typed input (AIBD_SEAT_INPUT_DGRS=1): a page confirmed by a terminal y, \
             which a same-account AI can also type, can drive a seat that asks no tool permission"
        );
    }
    // a seat is told its brain's newest notes only where this computer turned it on
    let brief_on = std::env::var(crate::seat_brief::ENV_ON).ok();
    crate::seat_brief::set_on(crate::seat_brief::on_from_env_value(brief_on.as_deref()));
    let pairing = Arc::new(crate::pairing::Pairing::default().with_channel(channel));
    // a preview takes the passes its parent hands down stdin (Andy 11-19 08:5x)
    if crate::preview::is_preview() {
        crate::preview::read_passes(pairing.clone());
        // 用量上限 §3: the parent's accounts, when it handed a snapshot that reads
        let took = tokio::task::spawn_blocking(|| {
            crate::plugins_page::home_now()
                .and_then(|h| crate::account_relay::take_parent_accounts(&h))
        })
        .await
        .ok()
        .flatten();
        tracing::info!(took = took.is_some(), "preview: the parent's accounts");
    }
    // Andy 12-15 18:2x 「可歸零」: the key spend the old way counted, cleared once (not in a
    // preview: its book is its own and holds no key)
    if !crate::preview::is_preview() {
        let reset = tokio::task::spawn_blocking(|| {
            crate::plugins_page::home_now()
                .map(|h| crate::account_relay::reset_spend_once(&h, None))
        })
        .await
        .ok()
        .flatten();
        if let Some(r) = reset {
            tracing::info!(reset = ?r, "account book: the key spend reset of 12-15");
        }
    }
    if channel == crate::pairing::ConfirmChannel::TouchId {
        // every start checks the key (stored public key, asks for the owner, own files); a key
        // that fails leaves pairing refused, never falls back to the y or the box
        let d = dirs.data_dir();
        match tokio::task::spawn_blocking(move || crate::touch::presence_here(&d)).await {
            Ok(Ok(p)) => {
                // a63 (Andy 11-20): the page's owner asks use the same key, only when switched on
                if crate::owner_ok::switch_on_here(
                    std::env::var(crate::owner_ok::SWITCH).ok(),
                    crate::pairing::presence_os(std::env::consts::OS),
                ) {
                    crate::owner_ok::set_presence(p.clone(), pairing.clone());
                    tracing::warn!(
                        "the page may ask the owner's fingerprint (AIBD_OWNER_TOUCH unset or 1)"
                    );
                }
                // the fingerprint-or-password choice signs with this key (PLAN-owner-method r3)
                crate::owner_method::set_owner(p.clone(), pairing.clone());
                pairing.set_presence(p);
            }
            Ok(Err(why)) => tracing::warn!(why, "fingerprint pairing is refused at this start"),
            Err(_) => tracing::warn!("fingerprint pairing is refused: the key check did not end"),
        }
    }
    // 「全不設限」 the owner signed, once the owner check above is settled whichever way it went
    // (DESIGN-talk-open-18992-1219-r2 §一 4); the three other levels are read on first use
    let turn = crate::talk_limit::turn().await;
    let _ = tokio::task::spawn_blocking(move || crate::talk_limit::open_at_start(&turn)).await;
    // SPEC §19d: each pairing step's outcome in the event journal (the tab may close); the
    // owner check's answers and the acts done with its tickets too (3e53b
    // READ-spinit-owner-audit-3e53b-1126: who approved what, when, what Windows answered)
    pairing.set_journal(journal_to(store.clone(), "pairing"));
    crate::owner_ok::set_journal(journal_to(store.clone(), "owner"));
    // S89-pair-carry: this build's own digest, for telling an update from a restart at stop
    let exe = tokio::task::spawn_blocking(crate::pair_carry::exe)
        .await
        .ok()
        .flatten();
    let carried = match (&exe, channel != crate::pairing::ConfirmChannel::Off) {
        (Some((_, digest)), true) => {
            let (dir, p, d) = (dirs.data_dir(), pairing.clone(), digest.clone());
            let st = store.clone();
            tokio::task::spawn_blocking(move || {
                // 0eed7 M1: one event per credential, sequence 1 of its own aggregate; the store
                // refuses a second sequence 1, so a carry file put back is not taken again
                let claim = |digest: &[u8; 32]| {
                    let key = crate::pair_carry::claim_key(digest);
                    let Ok(id) = crate::sessions::new_id("ev_") else {
                        return false;
                    };
                    st.append(vec![aib_store::NewEvent {
                        event_id: id,
                        aggregate_type: "pairing".into(),
                        aggregate_id: key,
                        sequence: 1,
                        event_type: "pair.carry_taken".into(),
                        correlation_id: None,
                        occurred_at: crate::sessions::now_rfc3339(),
                        payload: serde_json::json!({}),
                    }])
                    .is_ok()
                };
                crate::pair_carry::take_at_start(&dir, &p, &d, crate::pair_carry::now_unix(), claim)
            })
            .await
            .unwrap_or(Err(crate::pair_carry::Skip::Unreadable))
        }
        // pairing off, or no executable to read: a file left behind is still removed
        _ => {
            let _ = std::fs::remove_file(crate::pair_carry::path(&dirs.data_dir()));
            Err(crate::pair_carry::Skip::NoExe)
        }
    };
    let guard_cfg = Arc::new(
        GuardConfig::new(
            addr.port(),
            addr.is_ipv6(),
            cfg.allowed_origins.clone(),
            token,
        )
        .with_pairing(pairing.clone()),
    );
    // M1 self-check once, off the async threads (it starts one child).
    let lineage = Arc::new(
        tokio::task::spawn_blocking(crate::lineage::Lineage::detect)
            .await
            .unwrap_or_else(|_| crate::lineage::Lineage::disabled("failed:selfcheck_panicked")),
    );
    tracing::info!(lineage = %lineage.status(), "lineage self-check");
    // S107-userhtml: pages in <data dir>/web are served before the built-in ones
    crate::static_files::set_user_dir(dirs.data_dir().join("web"));
    // web-live (3e53b PRE-READ-web-live r1): a dev build says so at start
    #[cfg(feature = "web-live")]
    tracing::warn!(
        dir = ?crate::static_files::live_root(),
        "web-live DEV build: page files may be read from a folder; never ship this build"
    );
    crate::workspace::set_data_dir(dirs.data_dir());
    // 預覽試跑 (3e53b N1): a switch left from an earlier build is not this build's
    crate::dryrun::at_start();
    let sessions_dir = dirs.data_dir().join("sessions");
    platform::create_private_dir(&sessions_dir)?;
    // 3e53b REVIEW-copilot e3d07aff N3: copilot seat homes an earlier aibd left, before any seat
    let left = crate::copilot_wire::clear_homes(&dirs.data_dir().join(crate::copilot_wire::HOMES));
    if left > 0 {
        tracing::info!(left, "copilot seat homes left by an earlier aibd removed");
    }
    // the same for the empty folders of agy seats
    let left = crate::agy_folder::clear_left(&dirs.data_dir());
    if left > 0 {
        tracing::info!(left, "agy seat folders left by an earlier aibd removed");
    }
    let sessions = crate::sessions::Sessions::new(
        store.clone(),
        Some(lineage.clone()),
        platform::default_spawn(),
        cfg.max_sessions,
        sessions_dir,
    );
    let session_policy = Arc::new(cfg.session_policy.clone());
    // a preview this aibd starts runs under the same policy (519d0 11-19 21:26)
    crate::preview::set_parent_policy(session_policy.clone());
    crate::preview::set_parent_cards(cfg.persona_cards.clone());
    // 043dd M2-1: the queue runs the same gate again when a session leaves it
    sessions.set_policy(session_policy.clone());
    // no instance id, no start (#646): checked before the thermal guard reads anything
    api::process_ready()?;
    // A11 T46: who is alive (no resident timer; see crate::alive)
    let weak = Arc::downgrade(&sessions);
    let rejoin = revive_policy.rejoin_after_restart;
    let alive = crate::alive::Alive::new(store.clone(), revive_policy, move || {
        weak.upgrade().map(|s| s.live_seats()).unwrap_or_default()
    });
    sessions.set_alive(alive.clone());
    let _ = tokio::task::spawn_blocking(move || alive.start()).await;
    // R1 thermal guard, dry run (ADR 0005 §1): before the router takes requests,
    // so it hears the first 0 → 1. Its start-up T1 check reads sensors once.
    let thermal = {
        let (st, ss) = (store.clone(), sessions.clone());
        tokio::task::spawn_blocking(move || {
            crate::thermal::Guard::install(platform::thermal_info(), st, &ss)
        })
        .await
        .unwrap_or_else(|e| {
            // 33e28 #640 N2: a panic in install must not read as "no sensor" (both null)
            tracing::error!(error = %e, "thermal guard: install failed; running without it");
            None
        })
    };
    // S89-events-push: the store wakes open event streams after each write
    crate::events_push::install(&store);
    if let Some(d) = crate::bridge_cfg::dir() {
        crate::hotkeys::apply(&crate::hotkey_cfg::read(&d));
    }
    if let Ok(n) = carried {
        if n > 0 {
            tracing::warn!(
                pairs = n,
                "沿用換版前的配對(來源 terminal),aibd ctl pair --revoke 可撤 \
                 (page pairing carried over the update; safe seats only until paired again)"
            );
            if let Ok(id) = crate::sessions::new_id("ev_") {
                let _ = store.append(vec![aib_store::NewEvent {
                    event_id: id.clone(),
                    aggregate_type: "pairing".into(),
                    aggregate_id: id,
                    sequence: 1,
                    event_type: "pair.carried".into(),
                    correlation_id: None,
                    occurred_at: crate::sessions::now_rfc3339(),
                    payload: serde_json::json!({"pairs": n, "source": "terminal"}),
                }]);
            }
        }
    }
    // ebab8 11-23 04:01 (DESIGN-persona-propose-osverify-c2f0b r5 §10 L1): the one card write
    // keeps its copies and pending records here; a write that stopped is finished or dropped
    let pw_dir = dirs.data_dir().join("persona-writes");
    crate::persona_write::set_dir(pw_dir.clone());
    if let Some(cards) = cfg.persona_cards.clone() {
        for f in crate::persona_write::finish_pending(&cards, &pw_dir) {
            tracing::warn!(?f, "persona write left pending at start");
        }
    }
    let state = AppState {
        store,
        lineage,
        sessions: sessions.clone(),
        session_policy,
        thermal,
        personas: Arc::new(crate::personas::CardsFile {
            path: cfg.persona_cards.clone(),
        }),
        contacts: Arc::new(crate::contacts::Book::new(&dirs.data_dir())),
        messages,
    };
    // B1dm-S5: a seat that starts gets what other seats sent it while it was not running
    let (started_tx, mut started_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
    // DESIGN-web-inbox-aibd-7ebca-1121 r1 A: a web seat a bridged letter was put in is told
    // the same way (redeliver, then mail_nudge)
    crate::dm_import::set_wake(started_tx.clone());
    sessions.set_started(started_tx);
    // G1: a seat's session that waited for a slot is told the old code the library holds when
    // it starts, not the one of its open
    {
        let db = state.messages.clone();
        sessions.set_seat_code(Arc::new(move |seat| crate::seat_dm::moved_code(&db, seat)));
    }
    // N-workspace: a seat's next turn starts with what it has not seen of its conversations
    sessions.set_catch_up(Arc::new(crate::catch_up::Library(
        state.messages.clone(),
        state.store.clone(),
    )));
    // 問答 (DESIGN-qa-pair-aibd r4): the person's questions and the answers of their turns
    let qa = Arc::new(crate::qa_pairs::QaPairs::new(
        state.contacts.folder(),
        crate::docs::doc_root("pending"),
        Some(state.store.clone()),
    ));
    // 問答 `by` (the owner 12-18): who a seat is when its turn answers; its code as the seat's
    // own AIB_SEAT_CODE says it (a moved seat's old code, else its own)
    {
        let (store, db) = (state.store.clone(), state.messages.clone());
        qa.set_who(Arc::new(move |seat| {
            let name = store.seat(seat).ok().flatten()?.name;
            let provider = store.seat_meta(seat).ok().flatten()?.provider;
            let code = crate::seat_dm::moved_code(&db, seat)
                .unwrap_or_else(|| crate::seats::seat_code(seat));
            Some(crate::qa_pairs::Who {
                code,
                name,
                provider,
            })
        }));
    }
    sessions.set_qa(qa);
    // G13: a seat's turn answer back into the conversation that called it
    crate::reply_back::start(state.clone());
    // claudebot §6.13/§6.14: the Duet seat's GitHub mailbox, only with <data>/duet-mailbox.json
    crate::duet_mailbox::start(state.clone());
    // FLOW 5.2.1: the reading seats' answers, and the rounds still running waited on again
    crate::dev_flow_summary::start(state.clone());
    // S79-rust 3b: the drive wake's work orders for web seats are sent from here
    crate::drive_send::start(state.clone());
    crate::work_audit::key::load(&dirs.data_dir());
    crate::work_audit::start(state.clone());
    // FLOW 3.1: the step machine that moves a task on its tickets (dev_flow_steps)
    crate::dev_flow_steps::start(state.clone());
    // FLOW 乙段 3.4 其餘: the build and merge queues, on dev_flow.resource_wait's wakes
    crate::dev_flow_queue::start(&state);
    // FLOW 乙段 6.3: the after-merge cleanup, on dev_flow.clean_due's wakes (nothing due: no
    // thread)
    crate::dev_flow_afterclean::start(&state);
    // FLOW 乙段 2.5: the councils' deadlines on dev_flow.council_wait's wakes (none open: no
    // thread), and the outside folders a stop left removed
    crate::dev_flow_council::start(&state);
    // batch 7 (plan §13, §8): the stuck reminder and the bots' scheduled wake, when set
    crate::seat_remind::ensure_started(state.clone());
    // ORDER-webonly-today 7: the timed sentences the page set, if any
    crate::seat_tick::ensure_started(state.clone());
    // account-relay: seats that wait at their limit are relayed (none waiting: no thread)
    crate::account_relay::ensure_started(Some(state.clone()));
    // DESIGN-auto-relay r5 F1: idle seats move when the accounts change
    crate::account_relay::start_recompute(state.clone());
    // DESIGN-model-live r1: a late error answer to a set_model puts the old model back
    crate::model_live::install(state.store.clone());
    // disk-clean: the six-hour patrol lists what a clean would take (plugin off: no thread)
    crate::disk_clean::patrol_start(&state);
    // r46 A2: closed letters and read notices put away (nothing waiting: no thread)
    crate::msg_sweep::ensure_started(&state);
    // 6770f 12-04: the owner-approval agent is there after a restart (macOS)
    crate::platform::consent_agent_start(&dirs.data_dir());
    // N-webonly 第 4 件: receipts that were under way when aibd stopped are fetched again
    // ... and the runner behind them, only with AIBD_RECEIPT_RUN=1 (b4297's half; without a
    // link it still refuses every request)
    if crate::receipt_runner::set_at_start(
        &state,
        std::env::var(crate::receipt_runner::SWITCH).ok(),
    ) {
        tracing::warn!("a page may ask for receipts on a pinned test machine (AIBD_RECEIPT_RUN=1)");
    }
    crate::receipt_run::ensure_polling(state.clone());
    let redeliver_state = state.clone();
    tokio::spawn(async move {
        while let Some(seat) = started_rx.recv().await {
            // a raise or a lower of this seat may stop and start it here: no other seat waits for that
            if crate::perm_raise_do::waits_for_turn(&seat) || crate::perm_apply::lower_waits(&seat)
            {
                tokio::spawn(turn_end(redeliver_state.clone(), seat));
            } else {
                turn_end(redeliver_state.clone(), seat).await;
            }
        }
    });
    // 5d33a REVIEW-d3wake L1: every seat looked at once, a look-again lost with the stop
    let start_store = state.store.clone();
    tokio::spawn(async move {
        if let Ok(Ok(metas)) = tokio::task::spawn_blocking(move || start_store.seat_metas()).await {
            let ids: Vec<String> = metas.into_iter().map(|m| m.seat_id).collect();
            crate::mail_nudge::at_start(&ids);
        }
    });
    // 暫時提權: what a raise left is settled before any seat starts
    crate::perm_raise_do::boot(&state).await;
    // N-revive: seats running when aibd last stopped on purpose start again, conversation kept
    if rejoin {
        let st = state.clone();
        tokio::spawn(async move {
            let n = crate::revive::after_start(st).await;
            tracing::info!(seats = n, "rejoin after start");
        });
    } else {
        // AI Dev Flow (甲段其餘 §B): nobody comes back by itself; tasks a stop left wait to be
        // called back
        let st = state.clone();
        tokio::spawn(async move { crate::dev_flow_resume::at_start(&st, &[]).await });
    }
    // 6770f IFACE-guide r3: someone who used AIB before the guide is not walked through it
    crate::guide::at_start(state.clone());
    // guide.changed (§七 4): a change of a fact the guide reads is journalled
    crate::guide::install(state.store.clone());
    // the models seats say they run are kept in aibd's data folder (the page's model picker)
    let private = state.sessions.private_dir();
    crate::model_seen::install(state.store.clone(), private.parent().unwrap_or(private));
    let closing = state.clone();
    let app = api::router(state, guard_cfg);
    tracing::info!(%addr, "aibd listening");
    on_started(Started {
        addr,
        token_path: token_path.clone(),
        run_info_path: run_info_path.clone(),
    });

    // D11: on shutdown, first stop every session (new POSTs get 503 while
    // this runs, GET still answers), then close the server.
    let sweep = sessions.clone();
    let carry_dir = dirs.data_dir();
    let shutdown = async move {
        // 無終端機第 2 段: the page's 「結束 AIB」 stops aibd the same way a signal does
        tokio::select! {
            () = shutdown => {}
            () = crate::quit::asked() => tracing::info!("aibd stopping: the page asked"),
        }
        // S89-pair-carry: a clean stop with a new build in place writes the carry file
        if let Some((path, digest)) = exe {
            let written = tokio::task::spawn_blocking(move || {
                crate::pair_carry::write_at_stop(
                    &carry_dir,
                    &pairing,
                    &path,
                    &digest,
                    crate::pair_carry::now_unix(),
                )
            })
            .await;
            match written {
                Ok(Ok(n)) => tracing::info!(pairs = n, "pairing carried to the next build"),
                Ok(Err(why)) => tracing::info!(why = why.as_str(), "pairing not carried"),
                Err(_) => tracing::warn!("pairing carry: writer panicked"),
            }
        }
        tracing::info!("aibd stopping: stopping sessions");
        // open event streams end first, or the graceful stop would wait on them
        crate::events_push::close();
        let _ = tokio::task::spawn_blocking(crate::hotkeys::stop).await;
        let _ = tokio::task::spawn_blocking(move || sweep.shutdown_all()).await;
        // 暫時提權: every raised seat's permission is written back before aibd is gone
        crate::perm_raise_do::close(&closing).await;
        // §20: the preview build goes with this aibd
        let _ = tokio::task::spawn_blocking(crate::preview::shutdown).await;
    };
    let served = axum::serve(listener, app)
        .with_graceful_shutdown(shutdown)
        .await;
    let _ = std::fs::remove_file(&token_path);
    let _ = std::fs::remove_file(&run_info_path);
    tracing::info!("aibd stopped");
    served.map_err(StartError::Io)
}
