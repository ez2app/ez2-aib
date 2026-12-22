//! N-revive (a9136 11-18, ORDER-workspace-519d0-1118 第三波 1; Andy: every swap stopped his
//! seats and broke the talk): when aibd starts, a seat whose session was running when aibd
//! stopped on purpose (`ended_by = shutdown`, the version swap) is started again with its own
//! conversation picked up (`--resume <the id it was opened with>`), in its own folder, mode,
//! model and persona. What other seats sent it meanwhile is delivered by the usual start hook
//! (`seat_send::redeliver`).
//!
//! Not picked up again:
//! - a seat stopped by the person or that ended by itself (`api`, `timeout`, `root_exit`…):
//!   that was the seat's end;
//! - a session cut by a crash (`aibd_restart`): its processes may still run on macOS (the
//!   store says so), and two processes on one conversation would write over each other; the
//!   alive check reports it as before;
//! - a dgrs seat on a machine where a dgrs seat takes no input (5d33a wave-3 G1);
//! - an archived seat, a provider that cannot be resumed, a persona card no longer there.
//!
//! Which conversation: [`conversation`] (resume only one claude kept a file for; a seat that
//! never had a turn starts its id fresh; a seat opened before this slice takes its folder's
//! newest conversation and keeps that id from now on).
//!
//! Each one picked up writes `seat.rejoined {seat_id, session_id}`; each one passed over that
//! was running writes `seat.rejoin_skipped {seat_id, reason}`; one picked up that ends by
//! itself within [`crate::sessions::REJOIN_FAIL_WINDOW`], not with 0, writes
//! `seat.rejoin_failed {seat_id, session_id, exit_code}` (L7). Off with
//! `"rejoin_after_restart": false` in `revive-policy.json`.

use crate::api::AppState;
use aib_store::{NewEvent, Seat, SeatMeta, SessionRow};

/// Why a seat that was running is not picked up again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skip {
    NoConversationId,
    Provider,
    NoMode,
    PersonaGone,
    PersonaText,
    Start,
    /// The start was refused for a reason the page can say in words: one of
    /// [`START_REASONS`], read from the refusal aibd itself wrote (519d0 11-20 L1: the page
    /// only said 開不起來).
    Refused(&'static str),
    DgrsOff,
    StopUnconfirmed,
    Folder,
    /// A host seat is not picked up by itself when aibd starts: the owner starts it again.
    HostWaits,
    /// Nor is a seat whose record or mode is not read, or whose mode aibd does not know: what
    /// cannot be told from a host seat waits as one (3e53b 11-29 L1).
    ModeUnknownWaits,
    /// Another start holds the seat now ([`hold`]: a restart, a clear, a relay or a permission
    /// switch, which starts it itself): aibd's own start leaves it to that one.
    Held,
}

impl Skip {
    pub fn as_str(self) -> &'static str {
        match self {
            Skip::NoConversationId => "no_conversation_id",
            Skip::Provider => "provider_cannot_resume",
            Skip::NoMode => "no_mode",
            Skip::PersonaGone => "persona_missing",
            Skip::PersonaText => "persona_text_unreadable",
            Skip::Start => "start_failed",
            Skip::Refused(code) => code,
            Skip::DgrsOff => "dgrs_input_off",
            Skip::StopUnconfirmed => "stop_unconfirmed",
            Skip::Folder => "folder_refused",
            Skip::HostWaits => "host_seat_waits_for_owner",
            Skip::ModeUnknownWaits => "seat_mode_unknown_waits",
            Skip::Held => "seat_held_by_another_start",
        }
    }
}

/// What to do with a seat at start: `None` leaves it alone (archived, never ran, stopped on
/// purpose, cut by a crash); `Some(Ok)` picks it up again: its last session ended because aibd
/// stopped on purpose (`shutdown`) and that end is confirmed (`killed`: aibd stopped it and saw
/// the process tree gone (sessions::finish); `interrupted`: it was still waiting and never had
/// a process). `Some(Err)`:
/// it ended with the stop but not confirmed gone (`stop_unconfirmed`), so its process may still
/// run and a second one on the same conversation would clash (5d33a a77fee24 M1).
///
/// Only the last stop counts (f1fae 13:10 swap: two seats a stop before had ended and been
/// skipped; the next start took them up though nobody ran them since): the session must have
/// ended within [`STOP_WINDOW`] seconds of `last_stop`, the newest shutdown end of any seat.
pub fn at_stop(
    seat: &Seat,
    sessions: &[SessionRow],
    last_stop: Option<i64>,
) -> Option<Result<(), Skip>> {
    if seat.state == aib_store::ARCHIVED {
        return None;
    }
    let last = sessions.last()?;
    if last.ended_by.as_deref() != Some("shutdown") {
        return None;
    }
    let ended = last.ended_at.as_deref().and_then(unix_of)?;
    if ended < last_stop? - STOP_WINDOW {
        return None;
    }
    // a stop that kept its slot (not confirmed gone) is turned `interrupted` by the next
    // start, keeping who ended it (0eed7 51ac92d9 M1): its recorded stop still decides
    let state = match last.state.as_str() {
        "interrupted" if last.stop_status.is_some() => "stop_unconfirmed",
        s => s,
    };
    Some(match state {
        "killed" | "interrupted" => Ok(()),
        // macOS under launchd (measured 11-18 on the live aibd, every shutdown stop):
        // unverified only because other processes share the coalition; the seat's own tree was
        // seen clean (no survivor) and its root's end was recorded. The provider that writes the
        // conversation is that root, so a second one does not clash with it.
        "stop_unconfirmed"
            if last.stop_reason.as_deref() == Some("observed_clean")
                && (last.exit_code.is_some() || last.signal.is_some()) =>
        {
            Ok(())
        }
        // 5d33a 11-18 (N-ws-revive-held): what kept it unverified were only processes that
        // started before the seat's provider (pid and start time read together, against the
        // provider's start recorded at the start), and the provider's own end was recorded:
        // none of them can be the provider or its child. Said as seat.rejoin_ignored_older.
        "stop_unconfirmed" if older_and_ended(last) => Ok(()),
        _ => Err(Skip::StopUnconfirmed),
    })
}

/// claude's folder for a seat working in `cwd`, named from the folder's real path (0eed7
/// eb0bf164 M2: claude names it from the realpath — `/var/…` is `/private/var/…` on macOS, a
/// linked project folder is its target, `//` is one — so the written cwd missed the kept
/// conversation and the seat was started fresh on an id claude already had, and refused).
/// The cwd as written when it cannot be resolved. Blocking.
pub fn claude_dir_for(config: &std::path::Path, cwd: &str) -> std::path::PathBuf {
    let real = std::fs::canonicalize(cwd)
        .ok()
        .and_then(|p| p.to_str().map(str::to_owned))
        .unwrap_or_else(|| cwd.to_owned());
    #[cfg(windows)]
    let real = claude_windows_path(&real);
    aib_seatopen::claude_project_dir(config, &real)
}

#[cfg(windows)]
fn claude_windows_path(path: &str) -> std::borrow::Cow<'_, str> {
    use std::borrow::Cow;

    // Windows canonicalize adds an extended-length prefix. Claude names the
    // transcript directory from the ordinary drive or UNC spelling.
    if let Some(unc) = path.strip_prefix(r"\\?\UNC\") {
        return Cow::Owned(format!(r"\\{unc}"));
    }
    if let Some(drive) = path.strip_prefix(r"\\?\") {
        if matches!(drive.as_bytes(), [letter, b':', b'\\', ..] if letter.is_ascii_alphabetic()) {
            return Cow::Borrowed(drive);
        }
    }
    Cow::Borrowed(path)
}

/// The stop reason of a stop whose only unreadable candidates started before the session's
/// root (`platform::tree`, 5d33a 11-18).
pub const OLDER: &str = "candidates_unreadable_older";

/// Only processes older than the provider kept the stop unverified, and the provider's own
/// end was recorded (5d33a 11-18).
fn older_and_ended(s: &SessionRow) -> bool {
    s.stop_reason.as_deref() == Some(OLDER) && (s.exit_code.is_some() || s.signal.is_some())
}

/// The session a rejoin passes over older unreadable processes for (its last session, when
/// that stop's reason is [`OLDER`]): said as `seat.rejoin_ignored_older`.
pub fn ignored_older(sessions: &[SessionRow]) -> Option<&SessionRow> {
    sessions
        .last()
        .filter(|s| s.stop_reason.as_deref() == Some(OLDER))
}

/// How many of a session's events are read to find its stop (a seat's session has a few).
const OLDER_EVENTS_READ: u32 = 1000;

/// The processes a rejoin lets go (519d0 11-18 23:04): of the session's last
/// `session.stop_unconfirmed`, each unreadable candidate with the start the stop read, as
/// `{session_id, pid, comm, started}` (no arguments). Its stop said nothing ⇒ none.
pub fn older_processes(
    session_id: &str,
    events: &[aib_store::StoredEvent],
) -> Vec<serde_json::Value> {
    let Some(stop) = events
        .iter()
        .rev()
        .find(|e| e.event_type == "session.stop_unconfirmed")
    else {
        return Vec::new();
    };
    stop.payload["candidates"]["unreadable"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|c| c["started"].is_u64())
                .map(|c| {
                    serde_json::json!({"session_id": session_id, "pid": c["pid"],
                        "comm": c["comm"], "started": c["started"]})
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The stop reason of a stop held only by processes it could not read (`platform::tree`).
pub const UNREADABLE: &str = "candidates_unreadable";

/// a9136 11-20 (c15: 519d0's self test, three restarts, three outcomes): a stop that only
/// unreadable processes kept unverified, whose provider's own end was recorded and that left
/// no survivor, is taken up again when every unreadable process its stop listed is gone by
/// this start: none of them can still be the provider writing the conversation. `gone` says a
/// pid no longer exists (a reused pid reads as present: the seat stays skipped). `None` when
/// the stop's list is missing, empty, cut short (`unreadable_more`) or any listed one is
/// still there. What it returns is said as `seat.rejoin_unreadable_gone`.
pub fn unreadable_gone(
    session_id: &str,
    events: &[aib_store::StoredEvent],
    gone: impl Fn(u32) -> bool,
) -> Option<Vec<serde_json::Value>> {
    let stop = events
        .iter()
        .rfind(|e| e.event_type == "session.stop_unconfirmed")?;
    if stop.payload["survivors"]
        .as_array()
        .is_none_or(|a| !a.is_empty())
    {
        return None;
    }
    let c = &stop.payload["candidates"];
    if c["unreadable_more"].as_u64().unwrap_or(0) > 0 {
        return None;
    }
    let listed = c["unreadable"].as_array().filter(|a| !a.is_empty())?;
    let mut out = Vec::new();
    for x in listed {
        let pid = x["pid"].as_u64().and_then(|p| u32::try_from(p).ok())?;
        if !gone(pid) {
            return None;
        }
        out.push(serde_json::json!({"session_id": session_id, "pid": pid, "comm": x["comm"]}));
    }
    Some(out)
}

/// `pid` no longer exists (unix: `kill(pid, 0)` answers ESRCH). pid 0 or one beyond `i32`
/// never reads as gone. Windows lists no unreadable process, so nothing reads as gone.
pub fn pid_gone(pid: u32) -> bool {
    #[cfg(unix)]
    {
        let Ok(raw) = i32::try_from(pid) else {
            return false;
        };
        raw > 0
            && nix::sys::signal::kill(nix::unistd::Pid::from_raw(raw), None)
                == Err(nix::errno::Errno::ESRCH)
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        false
    }
}

/// How long one stop takes to end every seat (its sweep runs in seconds; this is wide).
pub const STOP_WINDOW: i64 = 300;

/// The newest end by a stop of aibd among `sessions` (Unix seconds).
pub fn last_stop<'a>(sessions: impl IntoIterator<Item = &'a SessionRow>) -> Option<i64> {
    sessions
        .into_iter()
        .filter(|s| s.ended_by.as_deref() == Some("shutdown"))
        .filter_map(|s| s.ended_at.as_deref().and_then(unix_of))
        .max()
}

/// Unix seconds of a UTC RFC 3339 time as aibd writes it (`2026-11-18T04:25:58.371Z`).
pub fn unix_of(t: &str) -> Option<i64> {
    let b = t.as_bytes();
    if b.len() < 19
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
    {
        return None;
    }
    let n = |a: usize, z: usize| t.get(a..z)?.parse::<i64>().ok();
    let (y, mo, d) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    let (h, mi, se) = (n(11, 13)?, n(14, 16)?, n(17, 19)?);
    // days from 1970-01-01 (civil calendar)
    let (y2, m2) = if mo <= 2 {
        (y - 1, mo + 9)
    } else {
        (y, mo - 3)
    };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * m2 + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + h * 3600 + mi * 60 + se)
}

/// 5d33a wave-3 G1: a dgrs seat comes back only on a machine that lets a dgrs seat take
/// input (`AIBD_SEAT_INPUT_DGRS=1`, `dgrs_on`); with it off the seat stays stopped rather
/// than run with no one able to reach it.
pub fn plan(meta: &SeatMeta, dgrs_on: bool) -> Result<String, Skip> {
    if !aib_seatopen::PIPE_PROVIDERS.contains(&meta.provider.as_str()) {
        return Err(Skip::Provider);
    }
    let Some(mode) = meta.mode.clone() else {
        return Err(Skip::NoMode);
    };
    if mode == "dgrs" && !dgrs_on {
        return Err(Skip::DgrsOff);
    }
    Ok(mode)
}

/// Which conversation the seat goes on with, and whether there is one to resume:
/// - its kept id with claude's file for it ⇒ resume it;
/// - its kept id with no file (the seat never had a turn: claude keeps nothing and refuses
///   `--resume`) ⇒ start that id fresh;
/// - no kept id (a seat opened before this slice) ⇒ when `own_folder` (the seat works in its
///   own `seat-work/<seat>`, nobody else's conversations are there) the newest conversation
///   claude has for it, resumed; otherwise, or none there, a new id, fresh. A folder given at
///   open may be shared by two seats or hold the person's own Claude talks: taking its newest
///   would give one conversation two writers or hand a seat the person's talk (5d33a
///   63e75bff M1).
///
/// `dirs` are claude's folders for the seat's cwd ([`aib_seatopen::claude_project_dir`]), one
/// for each folder its claude may read (aibd's own, each account's): a file in any of them is
/// a conversation claude has. Blocking (reads the folders).
pub fn conversation(
    kept: Option<&str>,
    dirs: &[&std::path::Path],
    own_folder: bool,
    new_id: impl FnOnce() -> Option<String>,
) -> Option<(String, bool)> {
    let has = |id: &str| dirs.iter().any(|d| d.join(format!("{id}.jsonl")).is_file());
    if let Some(id) = kept.filter(|s| !s.is_empty()) {
        return Some((id.to_owned(), has(id)));
    }
    let newest = dirs
        .iter()
        .filter(|_| own_folder)
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let id = name.strip_suffix(".jsonl")?.to_owned();
            let at = e.metadata().ok()?.modified().ok()?;
            uuid_shaped(&id).then_some((at, id))
        })
        .max();
    match newest {
        Some((_, id)) => Some((id, true)),
        None => new_id().map(|id| (id, false)),
    }
}

fn uuid_shaped(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

async fn note(st: &AppState, kind: &str, payload: serde_json::Value) {
    let store = st.store.clone();
    let kind = kind.to_owned();
    // its own aggregate (as assignment events do): no race with the seat's own sequence
    let _ = tokio::task::spawn_blocking(move || {
        let id = crate::sessions::new_id("ev_").ok()?;
        store
            .append(vec![NewEvent {
                event_id: id.clone(),
                aggregate_type: "rejoin".into(),
                aggregate_id: id,
                sequence: 1,
                event_type: kind,
                correlation_id: None,
                occurred_at: crate::sessions::now_rfc3339(),
                payload,
            }])
            .ok()
    })
    .await;
}

/// Pick up again every seat that was running when aibd stopped on purpose. Runs once at
/// start, after the router is built; each seat on its own (one failing does not stop the
/// rest). Returns how many were started.
pub async fn after_start(st: AppState) -> usize {
    let store = st.store.clone();
    let listed = tokio::task::spawn_blocking(move || -> aib_store::Result<_> {
        let seats = store.seats()?;
        let metas = store.seat_metas()?;
        let mut all = Vec::new();
        for s in seats {
            let ss = store.sessions_of_seat(&s.seat_id)?;
            all.push((s, ss));
        }
        let stop = last_stop(all.iter().flat_map(|(_, ss)| ss.iter()));
        let mut out = Vec::new();
        for (s, ss) in all {
            if let Some(mut what) = at_stop(&s, &ss, stop) {
                let m = metas.iter().find(|m| m.seat_id == s.seat_id).cloned();
                let mut gone = Vec::new();
                if let (Err(Skip::StopUnconfirmed), Some(last)) = (what, ss.last()) {
                    if last.stop_reason.as_deref() == Some(UNREADABLE)
                        && (last.exit_code.is_some() || last.signal.is_some())
                    {
                        let evs = store.events_of(&last.session_id, 0, OLDER_EVENTS_READ)?;
                        if let Some(g) = unreadable_gone(&last.session_id, &evs, pid_gone) {
                            gone = g;
                            what = Ok(());
                        }
                    }
                }
                let older = match ignored_older(&ss).filter(|_| what.is_ok()) {
                    Some(r) => {
                        let evs = store.events_of(&r.session_id, 0, OLDER_EVENTS_READ)?;
                        older_processes(&r.session_id, &evs)
                    }
                    None => Vec::new(),
                };
                out.push((s, m, what, older, gone));
            }
        }
        Ok(out)
    })
    .await;
    let Ok(Ok(todo)) = listed else {
        tracing::warn!("rejoin: seats not read; none picked up again");
        // AI Dev Flow (甲段其餘 §B): nobody came back; its tasks wait to be called back
        crate::dev_flow_resume::at_start(&st, &[]).await;
        return 0;
    };
    let mut started = 0;
    let mut back = Vec::new();
    for (seat, meta, what, older, gone) in todo {
        for mut p in gone {
            tracing::info!(seat = %seat.seat_id, process = %p,
                "rejoin: an unreadable process at the stop is gone now");
            p["seat_id"] = serde_json::json!(seat.seat_id);
            note(&st, "seat.rejoin_unreadable_gone", p).await;
        }
        for mut p in older {
            tracing::info!(seat = %seat.seat_id, process = %p,
                "rejoin: a process older than the seat's provider let go");
            p["seat_id"] = serde_json::json!(seat.seat_id);
            note(&st, "seat.rejoin_ignored_older", p).await;
        }
        let done = match what {
            // a host seat, or one whose mode is not read, stays stopped until the owner
            // starts it from the page
            Ok(()) => match waits_for_owner(meta.as_ref()) {
                Some(why) => Err(why),
                // asked once more when the record is read again (a waiting change rewrites it)
                // held while it starts (afb95 r41 M2): a permission switch's stop and
                // write never fall between its read and its start (M2b: read under the hold)
                None => match hold(&seat.seat_id) {
                    Some(_held) => own_start_held(&st, &seat).await,
                    None => Err(Skip::Held),
                },
            },
            Err(why) => Err(why),
        };
        match done {
            Ok(session_id) => {
                started += 1;
                back.push(seat.seat_id.clone());
                if !st.sessions.mark_rejoined(&session_id) {
                    // it ended before it could be watched (a 0.1 s exit)
                    let rec = st.sessions.get(&session_id);
                    // not ended yet (only not watched) ⇒ nothing said (5d33a f2f57e36 L1)
                    let failed = rec.as_ref().is_some_and(|r| {
                        r.ended_by.is_some_and(|by| {
                            crate::sessions::rejoin_failed(
                                by,
                                r.exit_code,
                                r.signal.as_deref(),
                                std::time::Duration::ZERO,
                            )
                        })
                    });
                    if failed {
                        note(
                            &st,
                            "seat.rejoin_failed",
                            serde_json::json!({"seat_id": seat.seat_id, "session_id": session_id,
                                "exit_code": rec.as_ref().and_then(|r| r.exit_code),
                                "signal": rec.as_ref().and_then(|r| r.signal.clone())}),
                        )
                        .await;
                    }
                }
                note(
                    &st,
                    "seat.rejoined",
                    serde_json::json!({"seat_id": seat.seat_id, "session_id": session_id}),
                )
                .await;
            }
            Err(why) => {
                tracing::warn!(seat = %seat.seat_id, reason = why.as_str(), "rejoin skipped");
                note(
                    &st,
                    "seat.rejoin_skipped",
                    serde_json::json!({"seat_id": seat.seat_id, "reason": why.as_str()}),
                )
                .await;
            }
        }
    }
    // AI Dev Flow (甲段其餘 §B): a seat brought back to a task gets the flow's note; a task whose
    // seat is not back (a crash among them) waits to be called back
    crate::dev_flow_resume::at_start(&st, &back).await;
    started
}

/// Why a page's restart did not start the seat.
#[derive(Debug, PartialEq, Eq)]
pub enum NotRestarted {
    /// no such seat
    Unknown,
    /// the seat is archived
    Archived,
    /// it runs now (or another restart of it is under way)
    Running,
    /// what a rejoin would skip it for
    Skip(Skip),
    /// the library could not be read
    Unread,
}

/// The seats being restarted now: a second press while the first starts is `Running`.
fn restarting() -> &'static std::sync::Mutex<std::collections::HashSet<String>> {
    static R: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> =
        std::sync::OnceLock::new();
    R.get_or_init(Default::default)
}

/// 043dd 4b09556d1 / 0eed7 L7: the page's 重開 on a seat whose rejoin failed (or any stopped
/// seat): the same start a rejoin makes — its own provider, mode and persona, the conversation
/// it kept — when it does not run now. The caller ([`crate::seat_input`]) refused a user folder
/// page and a carried pairing; a dgrs seat without this machine's switch is refused here
/// (`Skip::DgrsOff`, as a rejoin). Writes `seat.restarted {seat_id, session_id, by}`.
pub async fn restart(
    st: &AppState,
    seat_id: &str,
    by: serde_json::Value,
) -> Result<String, NotRestarted> {
    // held for this restart and let go however it ends, a dropped request too (5d33a
    // PREREAD 532b54da L1: a page whose connection broke left the seat 409 for good)
    let Some(_held) = hold(seat_id) else {
        return Err(NotRestarted::Running);
    };
    restart_held(st, seat_id, by).await
}

/// [`restart`] for a caller that holds the seat already ([`hold`]): perm_switch holds it from
/// the stop through the mode it writes to this start (afb95 r41 M2), so no other start comes
/// in between with the mode as it was.
pub async fn restart_held(
    st: &AppState,
    seat_id: &str,
    by: serde_json::Value,
) -> Result<String, NotRestarted> {
    let session_id = restart_once(st, seat_id).await?;
    // AI Dev Flow (甲段其餘 §B): the person called it back; a task waiting for that gets the note
    crate::dev_flow_resume::called_back(st, seat_id).await;
    note(
        st,
        "seat.restarted",
        serde_json::json!({"seat_id": seat_id, "session_id": session_id, "by": by}),
    )
    .await;
    Ok(session_id)
}

/// The seat held for a restart or a clear (`None`: one is under way); let go when dropped.
pub struct Held(String);

impl Drop for Held {
    fn drop(&mut self) {
        restarting()
            .lock()
            .unwrap_or_else(|x| x.into_inner())
            .remove(&self.0);
    }
}

/// Hold `seat_id` for a restart or a clear (1a93b seat_clear holds it from the stop to the
/// start, so a 重開 in between gets 409).
pub fn hold(seat_id: &str) -> Option<Held> {
    let mut r = restarting().lock().unwrap_or_else(|x| x.into_inner());
    r.insert(seat_id.to_owned())
        .then(|| Held(seat_id.to_owned()))
}

/// 1a93b seat_clear: start a stopped seat as [`restart`] does but on the new conversation
/// `conv` (`--session-id`, never `--resume`), leaving the kept resume id alone (the caller
/// swaps it once the start went well). The caller holds the seat ([`hold`]).
pub async fn start_fresh(
    st: &AppState,
    seat_id: &str,
    conv: String,
) -> Result<String, NotRestarted> {
    let busy =
        st.sessions.list().iter().any(|s| {
            s.seat_id.as_deref() == Some(seat_id) && matches!(s.state, "running" | "pending")
        });
    if busy {
        return Err(NotRestarted::Running);
    }
    let (store, id) = (st.store.clone(), seat_id.to_owned());
    let got = tokio::task::spawn_blocking(move || -> aib_store::Result<_> {
        Ok((store.seat(&id)?, store.seat_meta(&id)?))
    })
    .await;
    let Ok(Ok((seat, meta))) = got else {
        return Err(NotRestarted::Unread);
    };
    let seat = seat.ok_or(NotRestarted::Unknown)?;
    if aib_store::ARCHIVED == seat.state {
        return Err(NotRestarted::Archived);
    }
    rejoin_with(st, &seat, meta, Some(conv), false)
        .await
        .map_err(NotRestarted::Skip)
}

/// 用量上限 §2A (afb95 2A): a stopped seat started again in the conversation it keeps, as a
/// restart starts it, for account_relay moving it to the next account. The caller holds the
/// seat ([`hold`]); no `seat.restarted` (account_relay writes its own `account.relay`).
pub async fn rejoin_held(st: &AppState, seat_id: &str) -> Result<String, NotRestarted> {
    restart_once(st, seat_id).await
}

async fn restart_once(st: &AppState, seat_id: &str) -> Result<String, NotRestarted> {
    let runs =
        st.sessions.list().iter().any(|s| {
            s.seat_id.as_deref() == Some(seat_id) && matches!(s.state, "running" | "pending")
        });
    if runs {
        return Err(NotRestarted::Running);
    }
    let (store, id) = (st.store.clone(), seat_id.to_owned());
    let got = tokio::task::spawn_blocking(move || -> aib_store::Result<_> {
        Ok((store.seat(&id)?, store.seat_meta(&id)?))
    })
    .await;
    let Ok(Ok((seat, meta))) = got else {
        return Err(NotRestarted::Unread);
    };
    let seat = seat.ok_or(NotRestarted::Unknown)?;
    if aib_store::ARCHIVED == seat.state {
        return Err(NotRestarted::Archived);
    }
    rejoin(st, &seat, meta).await.map_err(NotRestarted::Skip)
}

/// Why a seat is left stopped when aibd would start it by itself (its own start, the next
/// account of a full one), `None` when it may be started (3e53b 11-29 16:10, from f163c: a
/// preview started again brought its host seat back with nobody there). The owner's
/// fingerprint opened a host seat with its hosts; aibd is not the owner, so the seat waits,
/// stopped, for the owner's own restart from the page. L1: a seat with no record, no mode, or
/// a mode aibd does not know waits too — only a mode known not to be a host seat's is started.
pub fn waits_for_owner(meta: Option<&SeatMeta>) -> Option<Skip> {
    match meta.map(|m| m.mode.as_deref()) {
        Some(Some("host")) => Some(Skip::HostWaits),
        Some(Some("safe" | "work" | "dgrs")) => None,
        _ => Some(Skip::ModeUnknownWaits),
    }
}

/// aibd's own start of one seat, under its hold (afb95 r41 M2b): the list [`after_start`] read
/// before the hold may be older than a start or a switch that ended since. A seat that runs now
/// is left to the start that ran it, and the record is read again here, so the seat starts at
/// its mode as it is now, never at the list's copy.
async fn own_start_held(st: &AppState, seat: &Seat) -> Result<String, Skip> {
    let runs_now = st.sessions.list().iter().any(|s| {
        s.seat_id.as_deref() == Some(seat.seat_id.as_str())
            && matches!(s.state, "running" | "pending")
    });
    if runs_now {
        return Err(Skip::Held);
    }
    let (store, id) = (st.store.clone(), seat.seat_id.clone());
    let Ok(Ok(meta)) = tokio::task::spawn_blocking(move || store.seat_meta(&id)).await else {
        return Err(Skip::ModeUnknownWaits);
    };
    rejoin_with(st, seat, meta, None, true).await
}

async fn rejoin(st: &AppState, seat: &Seat, meta: Option<SeatMeta>) -> Result<String, Skip> {
    rejoin_with(st, seat, meta, None, false).await
}

/// [`rejoin`], or with `fresh` a new conversation of that id (seat_clear): no resume, and the
/// kept id is not filled. `at_start`: aibd's own start, which asks [`waits_for_owner`] again
/// once the record is read again.
async fn rejoin_with(
    st: &AppState,
    seat: &Seat,
    meta: Option<SeatMeta>,
    fresh: Option<String>,
    at_start: bool,
) -> Result<String, Skip> {
    let meta = meta.ok_or(Skip::NoConversationId)?;
    // §8 8b-2 (6770f): a merge's switch for this seat is applied now, then the record read again
    let (db, store, id) = (st.messages.clone(), st.store.clone(), seat.seat_id.clone());
    let meta = tokio::task::spawn_blocking(move || {
        let ev = crate::sessions::new_id("ev_").map_err(|_| "store")?;
        let applied = crate::seat_next_apply::apply_next(
            &db,
            &store,
            &id,
            &ev,
            &crate::sessions::now_rfc3339(),
        )?;
        match applied {
            crate::seat_next_apply::Applied::Nothing => Ok(None),
            _ => store.seat_meta(&id).map_err(|_| "store"),
        }
    })
    .await
    .ok()
    .and_then(Result::ok)
    .flatten()
    .unwrap_or(meta);
    // aibd's own start looked at the record as it was before the waiting change; it asks again
    // with the record as it is now (3e53b 11-29 L1). A page's start is the fingerprint gate's.
    if let Some(why) = waits_for_owner(Some(&meta)).filter(|_| at_start) {
        return Err(why);
    }
    // afb95 R2 (ii): a raise that waited past its time is dropped; one that had raised the mode
    // puts it back (the lowest when that does not match), and the seat starts at the mode as it
    // is then, read again
    let meta = match crate::perm_apply::stale_raise_dropped(st, &seat.seat_id).await {
        Ok(false) => meta,
        Ok(true) => {
            let (store, id) = (st.store.clone(), seat.seat_id.clone());
            tokio::task::spawn_blocking(move || store.seat_meta(&id))
                .await
                .ok()
                .and_then(Result::ok)
                .flatten()
                .ok_or(Skip::Refused("perm_expired"))?
        }
        Err(why) => return Err(Skip::Refused(why)),
    };
    // 暫時提權: a raise that is over is written down before the mode is read; a seat whose
    // higher program may still run is not started
    let meta = match crate::perm_raise_do::at_start(st, &seat.seat_id).await {
        Ok(false) => meta,
        Ok(true) => {
            let (store, id) = (st.store.clone(), seat.seat_id.clone());
            tokio::task::spawn_blocking(move || store.seat_meta(&id))
                .await
                .ok()
                .and_then(Result::ok)
                .flatten()
                .ok_or(Skip::Refused("raise_unread"))?
        }
        Err(why) => return Err(Skip::Refused(why)),
    };
    let mode = plan(&meta, crate::seat_input::dgrs_input_on())?;
    // read before anything below is changed: a persona that cannot be given stops here
    let (card, text) = persona_for_start(st, &seat.seat_id, &meta, &mode).await?;
    // the same folder checks as an open (5d33a a77fee24 L1): still a folder, and no project
    // settings appeared there meanwhile (they would be loaded: --setting-sources project,local)
    let dir = std::path::PathBuf::from(&meta.cwd);
    let home = crate::seats::home_dir(|k| std::env::var(k).ok());
    let folder_ok = tokio::task::spawn_blocking(move || {
        dir.is_dir() && crate::seats::project_settings_in(&dir, home.as_deref()).is_none()
    })
    .await
    .unwrap_or(false);
    if !folder_ok {
        return Err(Skip::Folder);
    }
    // 重開時補核工作資料夾 (afb95 12-19): a work seat is started in a folder aibd made only,
    // whatever mode it was opened in
    crate::work_folder::of_seat(st, &seat.seat_id, &mode, None)
        .await
        .map_err(Skip::Refused)?;
    let (kept, cwd) = (meta.resume_id.clone(), meta.cwd.clone());
    let own = crate::seats::seat_home(st.sessions.private_dir(), &seat.seat_id);
    let picked = if let Some(id) = fresh.clone() {
        Some((id, false))
    } else if "grok" == meta.provider {
        // grok refuses to start a conversation under an id it has ("already in use"), and the
        // seat's first turn made it: a grok seat started again has a new conversation, as a
        // copilot and an agy seat have
        crate::seats::new_uuid().ok().map(|id| (id, false))
    } else {
        tokio::task::spawn_blocking(move || {
            let canon =
                |p: &std::path::Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
            let own_folder = canon(std::path::Path::new(&cwd)) == canon(&own);
            // Andy 12-16 (safe seats exited 1 "Session ID … is already in use"): every folder
            // the seat's claude may read, aibd's own and each account's, as start_session looks
            // in; a seat on an account keeps its turns in that account's folder only, and
            // aibd's own has none of them (start_session then carries or flips as it must)
            let dirs: Vec<std::path::PathBuf> = crate::seats::claude_folders()
                .iter()
                .map(|c| claude_dir_for(c, &cwd))
                .collect();
            let dirs: Vec<&std::path::Path> = dirs.iter().map(|d| d.as_path()).collect();
            conversation(kept.as_deref(), &dirs, own_folder, || {
                crate::seats::new_uuid().ok()
            })
        })
        .await
        .ok()
        .flatten()
    };
    let (conv, resume) = picked.ok_or(Skip::NoConversationId)?;
    let argv = if resume {
        aib_seatopen::resume_argv(&meta.provider, &mode, meta.model.as_deref(), &conv)
    } else {
        aib_seatopen::pipe_argv(&meta.provider, &mode, meta.model.as_deref(), &conv)
    };
    let mut argv = argv.map_err(|_| Skip::Provider)?;
    // a seat opened before this slice: keep the id now, so the next restart finds it
    if meta.resume_id.is_none() && fresh.is_none() {
        let (store, seat_id, id) = (st.store.clone(), seat.seat_id.clone(), conv.clone());
        let _ = tokio::task::spawn_blocking(move || {
            let ev = crate::sessions::new_id("ev_").ok()?;
            store
                .fill_resume_id(&seat_id, &id, &ev, &crate::sessions::now_rfc3339())
                .ok()
        })
        .await;
    }
    // the same two talk tools and the same persona as at open (seats::open)
    let exe = std::env::current_exe().map_err(|_| Skip::Start)?;
    let exe = exe.to_str().ok_or(Skip::Start)?.to_owned();
    let private = st.sessions.private_dir().to_path_buf();
    let data = private
        .parent()
        .and_then(|d| d.to_str())
        .map(str::to_owned)
        .ok_or(Skip::Start)?;
    // aibd §7 7b (c2f0b P9 / f163c REVIEW-papply M2): every start of a seat that was opened —
    // a rejoin at aibd's start, 重開, 清對話, 換模型 — comes here, and here, before the brand's
    // branch, a change waiting for it takes effect (not written: hold less). claude leaves out
    // the tools of what it does not hold; codex has no tool list to cut, the act checks
    // [`crate::perm_apply::holds`] on the row this wrote
    let drop = crate::perm_apply::at_restart(st, &seat.seat_id).await;
    if meta.provider == "codex" {
        // N-ws-ask-codex: codex takes the server as settings; claude's --mcp-config is no
        // codex flag
        argv.extend(crate::seats::codex_talk_args(&exe, &data, &mode));
    } else if "claude" == meta.provider {
        // claude's own flags: the other programs end at once on a flag they do not know
        if aib_seatopen::sandboxed(&mode, cfg!(unix))
            && !crate::seats::deny_trusted_in_work_settings(&mut argv, &data)
        {
            return Err(Skip::Start);
        }
        if aib_seatopen::sandboxed(&mode, cfg!(unix))
            && !crate::seats::deny_rest_in_work_settings(&mut argv, &data, &meta.cwd)
        {
            return Err(Skip::Start);
        }
        if aib_seatopen::in_folder(&mode)
            && !aib_seatopen::sandboxed(&mode, cfg!(unix))
            && !crate::seats::deny_site_win_settings(&mut argv, &data, &meta.cwd)
        {
            return Err(Skip::Start);
        }
        let work_gate = (crate::seats::now_gate_on() && aib_seatopen::in_folder(&mode))
            .then(|| crate::seats::gate_settings(&exe, &data));
        let plugin_data = std::path::PathBuf::from(&data);
        let (p2, c2) = (private.clone(), conv.clone());
        let cfg = tokio::task::spawn_blocking(move || {
            crate::seats::keep_talk_config(&p2, &c2, &exe, &data)
        })
        .await
        .ok()
        .and_then(Result::ok)
        .and_then(|p| p.to_str().map(str::to_owned))
        .ok_or(Skip::Start)?;
        argv.extend(crate::seats::talk_args(&cfg, &mode));
        // an item the seat does not hold is not a tool (a seat opened without a template keeps
        // its mode's own)
        crate::perm_apply::drop_tools(&mut argv, &drop);
        if let Some(g) = work_gate.as_deref() {
            crate::seats::fold_gate_into_work_settings(&mut argv, g);
        }
        // DESIGN-seat-plugin-skills r1: a restart brings the plugins up to date as an open does
        let dir = crate::seat_plugins::for_seat(plugin_data).await;
        crate::seat_plugins::add_flag(&mut argv, dir.as_deref());
    }
    let mut file = None;
    if let Some(t) = text.as_ref() {
        file = Some(
            t.file
                .to_str()
                .map(str::to_owned)
                .ok_or(Skip::PersonaText)?,
        );
    }
    // 519d0 11-21 M6 / A14: a restarted seat is told its mode (and a work seat its commands)
    // as an opened one is; every brand but claude by its session (seat_pack; security review
    // pending)
    if crate::seat_pack::by_session(&meta.provider) {
        let f = file.clone();
        let card = tokio::task::spawn_blocking(move || f.map(std::fs::read_to_string).transpose())
            .await
            .ok()
            .and_then(Result::ok)
            .ok_or(Skip::PersonaText)?;
        st.sessions.set_persona(
            &seat.seat_id,
            crate::seat_pack::rules(&meta.provider, &mode, card.as_deref()),
        );
    }
    if crate::seats::told_its_mode(&meta.provider) {
        let (persona, m) = (file.clone(), mode.clone());
        file = Some(
            tokio::task::spawn_blocking(move || {
                crate::seats::seat_prompt_file(&private, &m, persona.as_deref()).ok()
            })
            .await
            .ok()
            .flatten()
            .and_then(|p| p.to_str().map(str::to_owned))
            .ok_or(Skip::PersonaText)?,
        );
    }
    if let Some(f) = file {
        if !aib_seatopen::add_persona_file(&meta.provider, &mut argv, &f) {
            return Err(Skip::Provider);
        }
    }
    // its brain's newest notes, read again (seat_brief; security review pending)
    let of = crate::seat_brief::Seat {
        id: &seat.seat_id,
        provider: &meta.provider,
        mode: &mode,
        route: meta.brain_route.as_deref(),
        goes_on: resume,
    };
    crate::seat_brief::at_start(st, of).await;
    let session = crate::seats::start_session(st, &seat.seat_id, &card, Ok(argv), &meta.cwd, &mode)
        .await
        .map_err(|e| {
            // what it was to be told is made again at its next start
            st.sessions.forget_persona(&seat.seat_id);
            start_skip(&e)
        })?;
    let id = session["id"].as_str().unwrap_or_default().to_owned();
    persona_given(st, &seat.seat_id, card, text.and_then(|t| t.why), conv, &id).await;
    Ok(id)
}

/// The persona a later start of an open seat is given (seat_persona; security review pending):
/// its card and aibd's kept copy of the text. A card edited outside, moved, archived or gone from
/// the list does not leave the seat stopped: it goes on with the version last confirmed, and
/// `why` says so. Asked at the start, and before a seat is stopped ([`persona_ready`]).
async fn persona_for_start(
    st: &AppState,
    seat_id: &str,
    meta: &SeatMeta,
    mode: &str,
) -> Result<
    (
        crate::personas::PersonaCard,
        Option<crate::seat_persona::Text>,
    ),
    Skip,
> {
    let uid = meta.persona_uid.clone().ok_or(Skip::PersonaGone)?;
    // an old uid opens as the one it was merged into; an archived persona opens no new seat, but
    // one that is open goes on (archiving tidies the pickers, it is no guard: seats page_open)
    let (db, asked) = (st.messages.clone(), uid);
    let uid =
        tokio::task::spawn_blocking(
            move || match crate::seat_next_apply::open_uid(&db, &asked) {
                Err("persona_archived") => db.alias_resolve(&asked).map_err(|_| "store"),
                r => r,
            },
        )
        .await
        .ok()
        .and_then(Result::ok)
        .ok_or(Skip::PersonaGone)?;
    // the cards as an open reads them: the built-in persona starts again with a cards file that
    // cannot be read, as it opens (001c4 r25 run 2); any other goes on as it was last given
    let (personas, u) = (st.personas.clone(), uid.clone());
    let cards =
        tokio::task::spawn_blocking(move || crate::personas::open_cards(personas.as_ref(), &u))
            .await
            .map_err(|_| Skip::PersonaGone)?;
    let missing = match cards {
        Ok(_) => "persona_missing",
        Err(_) => "persona_source_unavailable",
    };
    let listed = cards
        .ok()
        .and_then(|all| all.into_iter().find(|c| c.uid == uid));
    let (dir, id, m) = (
        st.sessions.private_dir().to_path_buf(),
        seat_id.to_owned(),
        mode.to_owned(),
    );
    tokio::task::spawn_blocking(move || {
        let (mut card, gone) = match listed {
            Some(c) => (c, None),
            None => (
                crate::seat_persona::last_given(&dir, &id, &uid, &m).ok_or(Skip::PersonaGone)?,
                Some(missing),
            ),
        };
        let mut text =
            crate::seat_persona::text_for(&dir, &id, &card, &m).map_err(|_| Skip::PersonaText)?;
        if let Some(t) = text.as_mut() {
            t.why = gone.or(t.why);
            card.persona_sha.clone_from(&t.sha);
        }
        Ok((card, text))
    })
    .await
    .map_err(|_| Skip::PersonaText)?
}

/// Whether `seat_id` could be given its persona if it were stopped and started again now. To be
/// asked before a seat is stopped by itself (the next account, a model or brand switched): a
/// persona that cannot be given then leaves it running, never stopped with nobody there.
pub async fn persona_ready(st: &AppState, seat_id: &str) -> Result<(), Skip> {
    let (store, id) = (st.store.clone(), seat_id.to_owned());
    let meta = tokio::task::spawn_blocking(move || store.seat_meta(&id))
        .await
        .ok()
        .and_then(Result::ok)
        .flatten()
        .ok_or(Skip::PersonaGone)?;
    let mode = meta.mode.clone().ok_or(Skip::NoMode)?;
    persona_for_start(st, seat_id, &meta, &mode)
        .await
        .map(|_| ())
}

/// Keep which version the seat was given for the conversation it runs, and say so in the journal
/// when it was not the card as it is.
async fn persona_given(
    st: &AppState,
    seat_id: &str,
    card: crate::personas::PersonaCard,
    why: Option<&'static str>,
    conv: String,
    session_id: &str,
) {
    // as it was started: an account switch may have turned `--resume` into a new conversation
    let resumed = st
        .sessions
        .list()
        .iter()
        .find(|s| s.id == session_id)
        .is_some_and(|s| s.argv.iter().any(|w| w == aib_seatopen::RESUME_FLAG));
    if let Some(why) = why {
        let said = serde_json::json!({"seat_id": seat_id, "persona_uid": card.uid,
            "persona_sha": card.persona_sha, "why": why});
        note(st, "seat.persona_kept", said).await;
    }
    let (dir, id) = (st.sessions.private_dir().to_path_buf(), seat_id.to_owned());
    let _ = tokio::task::spawn_blocking(move || {
        let start = crate::seat_persona::Start {
            card: &card,
            why,
            conv: &conv,
            resumed,
            at: &crate::sessions::now_rfc3339(),
        };
        crate::seat_persona::started(&dir, &id, &start);
    })
    .await;
}

/// The refusals a restart names instead of `start_failed` (the `(code)` aibd writes at the end
/// of its own `session_error` message; nothing a program printed is read as a reason).
pub const START_REASONS: &[&str] = &[
    "codex_folder_settings",
    "codex_mcp_unlisted",
    "codex_mcp_unnamed",
    "codex_mcp_aibd_taken",
    "codex_version",
    // Andy's n=60 try 11-29 (an Antigravity seat refused for its version, the page saying only
    // 開不起來): every brand's gate, and a listed brand whose real file is not known as it
    "grok_version",
    "grok_safety_flags",
    "grok_user_setup",
    "grok_compat_env",
    "copilot_version",
    "copilot_safety_flags",
    "copilot_mcp",
    "copilot_hooks",
    "copilot_home",
    "copilot_pin",
    "agy_version",
    "agy_safety_flags",
    "agy_hooks",
    "agy_mcp",
    "agy_plugins",
    "agy_folder",
    "agy_windows",
    // 001c4 12-14 (pv21): a work seat of these is macOS-only on the measured versions
    "grok_work_os",
    "copilot_work_os",
    "agy_work_os",
    "brand_unrecognised",
    // `--version` gave no answer: not the brand's `*_version`, which says it is another one
    "version_unread",
];

/// The one of [`START_REASONS`] a start's refusal `message` ends with as `(code)`, if any:
/// only the code aibd puts last (5d33a PREREAD-restartwhy L1: a folder path earlier in the
/// message may hold any text). A restart names it ([`Skip::Refused`]); an open says it as
/// `session_error.why` ([`crate::seats::start_session`]), a fixed word the page words.
pub(crate) fn start_reason(message: &str) -> Option<&'static str> {
    let m = message.trim_end();
    START_REASONS
        .iter()
        .copied()
        .find(|c| m.ends_with(&format!("({c})")))
}

/// [`Skip::Refused`] when the start's `session_error` message ends with one of
/// [`START_REASONS`] as `(code)`, else [`Skip::Start`].
fn start_skip(e: &serde_json::Value) -> Skip {
    if let Some(c) = e["code"].as_str().and_then(crate::site_bind::start_code) {
        return Skip::Refused(c);
    }
    e["message"]
        .as_str()
        .and_then(start_reason)
        .map_or(Skip::Start, Skip::Refused)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// f163c REVIEW-papply M2 (c2f0b P9): every start of an opened seat goes through
    /// rejoin_with — aibd's rejoin, the page's 重開 (and 換模型, which restarts), 清對話 — and
    /// rejoin_with takes the waiting change before it splits by brand.
    /// afb95 r41 M2 (DNW30): aibd's own start holds each seat while it reads and starts it, and
    /// leaves one another start holds (a permission switch starts it itself); [`restart`] is
    /// its hold and [`restart_held`], which the switch calls under its own.
    #[test]
    fn aibd_own_start_leaves_a_held_seat_to_its_holder() {
        let me = include_str!("revive.rs");
        let body = |name: &str| {
            let at = me.find(name).unwrap();
            let end = me[at..].find("\n}\n").unwrap();
            &me[at..at + end]
        };
        let own = body("pub async fn after_start(");
        let held = own
            .find("None => match hold(&seat.seat_id) {")
            .expect("reason: own_start_not_held");
        let start = own
            .find("Some(_held) => own_start_held(&st, &seat).await,")
            .expect("reason: own_start_not_held");
        assert!(held < start, "reason: own_start_not_held");
        assert!(
            own.contains("None => Err(Skip::Held),"),
            "reason: a_held_seat_started_twice"
        );
        assert_eq!(Skip::Held.as_str(), "seat_held_by_another_start");
        // M2b: under the hold, a seat that runs now is left, and the record is read again
        let held = body("async fn own_start_held(");
        let runs = held
            .find("if runs_now {\n        return Err(Skip::Held);")
            .expect("reason: a_running_seat_started_again");
        let read = held
            .find("tokio::task::spawn_blocking(move || store.seat_meta(&id)).await else {")
            .expect("reason: started_from_the_list_copy");
        let start = held
            .find("rejoin_with(st, seat, meta, None, true).await")
            .expect("reason: started_from_the_list_copy");
        assert!(
            runs < read && read < start,
            "reason: started_from_the_list_copy"
        );
        let restart = body("pub async fn restart(");
        assert!(restart.contains("let Some(_held) = hold(seat_id) else {"));
        assert!(restart.contains("restart_held(st, seat_id, by).await"));
        assert!(body("pub async fn restart_held(").contains("restart_once(st, seat_id).await?"));
    }

    #[test]
    fn every_start_takes_the_waiting_change() {
        let me = include_str!("revive.rs");
        let body = |name: &str| {
            let at = me.find(name).unwrap();
            let end = me[at..].find("\n}\n").unwrap();
            &me[at..at + end]
        };
        assert!(body("async fn rejoin(st").contains("rejoin_with(st, seat, meta, None, false)"));
        assert!(body("pub async fn start_fresh(")
            .contains("rejoin_with(st, &seat, meta, Some(conv), false)"));
        assert!(
            body("async fn own_start_held(").contains("rejoin_with(st, seat, meta, None, true)")
        );
        assert!(body("async fn restart_once(").contains("rejoin(st, &seat, meta)"));
        let with = body("async fn rejoin_with(");
        let took = with
            .find("let drop = crate::perm_apply::at_restart(st, &seat.seat_id).await;")
            .expect("reason: rejoin_with_skips_the_waiting_change");
        let split = with.find("if meta.provider == \"codex\" {").unwrap();
        assert!(
            took < split,
            "reason: waiting_change_taken_for_one_brand_only"
        );
        assert!(include_str!("seat_model.rs").contains("crate::revive::restart(&st, &seat_id, by)"));
        assert!(include_str!("seat_clear.rs").contains("crate::revive::start_fresh(st, seat_id"));
    }

    /// 519d0 11-20 L1: a restart refused for a codex reason says which; anything else stays
    /// start_failed, and only the code at the end counts (a folder path may hold any text).
    #[test]
    fn a_refused_restart_names_its_reason() {
        let e = |m: &str| serde_json::json!({"code": "program_not_allowed", "message": m});
        let said = |m: &str| start_skip(&e(m)).as_str();
        assert_eq!(
            said("codex seat not started: its MCP servers could not all be turned off (codex_mcp_unlisted)"),
            "codex_mcp_unlisted"
        );
        assert_eq!(
            said("codex version not measured for aibd (0.167.x only): codex-cli 9 (codex_mcp_unlisted) (codex_version)"),
            "codex_version"
        );
        assert_eq!(
            said("codex seat not started: the folder has codex project settings (/x/(codex_version)/.codex): codex would merge them under the seat's own (codex_folder_settings)"),
            "codex_folder_settings",
            "reason: path_text_taken"
        );
        assert_eq!(said("(codex_version) in front only"), "start_failed");
        // Andy 11-29 (n=60): the other brands' gates are named too, as the gate writes them
        assert_eq!(
            said("agy seat not started: Antigravity is now \"1.2.17\", not measured by AIB yet (AIB runs 1.5.29 only) (agy_version)"),
            "agy_version",
            "reason: agy_version_not_named"
        );
        assert_eq!(
            said("grok seat not started: the file its listed path leads to (tool-9) is not one AIB knows as grok (brand_unrecognised)"),
            "brand_unrecognised"
        );
        assert_eq!(
            said("grok seat not started: mcpServers 1 (grok_user_setup)"),
            "grok_user_setup"
        );
        // every code a gate in sessions.rs ends a refusal with is one a restart names
        let gates = include_str!("sessions.rs");
        let gates = gates.split("\nmod tests {").next().unwrap();
        for brand in ["grok_", "copilot_", "agy_", "version_"] {
            let mut rest = gates;
            while let Some(at) = rest.find(&format!("({brand}")) {
                let code: String = rest[at + 1..]
                    .chars()
                    .take_while(|c| c.is_ascii_lowercase() || *c == '_')
                    .collect();
                if rest[at + 1 + code.len()..].starts_with(')') {
                    assert!(
                        START_REASONS.contains(&code.as_str()),
                        "reason: gate_code_not_named {code}"
                    );
                }
                rest = &rest[at + 1..];
            }
        }
        assert_eq!(said("program not on the allowlist"), "start_failed");
        assert_eq!(said("codex_mcp_unlisted without brackets"), "start_failed");
        assert_eq!(start_skip(&serde_json::json!({})).as_str(), "start_failed");
    }

    fn seat(state: &str) -> Seat {
        Seat {
            seat_id: "seat_a".into(),
            name: "a".into(),
            state: state.into(),
            revision: 1,
            created_at: String::new(),
            updated_at: String::new(),
        }
    }

    const AT: &str = "2026-11-18T05:10:00.000Z";

    /// at_stop with the last stop taken from these sessions (one seat's view)
    fn at(s: &Seat, ss: &[SessionRow]) -> Option<Result<(), Skip>> {
        at_stop(s, ss, last_stop(ss.iter()))
    }

    fn ended(by: Option<&str>) -> SessionRow {
        ended_as(by, "killed")
    }

    fn ended_as(by: Option<&str>, state: &str) -> SessionRow {
        SessionRow {
            session_id: "s".into(),
            seat_id: Some("seat_a".into()),
            pid: 1,
            argv0: None,
            argc: 1,
            state: state.into(),
            holds_slot: false,
            started_at: String::new(),
            ended_at: Some(AT.into()),
            ended_by: by.map(str::to_owned),
            exit_code: None,
            signal: None,
            stop_status: None,
            stop_reason: None,
            updated_at: String::new(),
        }
    }

    fn meta(mode: &str, id: Option<&str>) -> SeatMeta {
        SeatMeta {
            seat_id: "seat_a".into(),
            provider: "claude".into(),
            role: None,
            cwd: "/w".into(),
            model: None,
            model_pinned: false,
            resume_id: id.map(str::to_owned),
            project_uid: None,
            persona_uid: Some("p".into()),
            brain_route: None,
            updated_at: String::new(),
            mode: Some(mode.into()),
            axis_id: None,
            cabin: None,
        }
    }

    /// G1: same mode back; a dgrs seat only where dgrs takes input; no id ⇒ not picked up.
    #[test]
    fn a_stop_held_only_by_unreadable_processes_now_gone_is_taken_up() {
        let ev = |kind: &str, payload: serde_json::Value| aib_store::StoredEvent {
            global_seq: 1,
            event_id: "ev_1".into(),
            aggregate_type: "session".into(),
            aggregate_id: "s_1".into(),
            sequence: 1,
            event_type: kind.into(),
            schema_version: 1,
            correlation_id: None,
            occurred_at: String::new(),
            payload,
        };
        // the shape of 519d0's self test stop (18:48:40, aibd.sqlite)
        let stop = |survivors: serde_json::Value, more: u64| {
            ev(
                "session.stop_unconfirmed",
                serde_json::json!({"ended_by": "shutdown", "exit_code": 143,
                    "reason": "candidates_unreadable", "survivors": survivors,
                    "candidates": {"count": 44, "unreadable_more": more,
                        "unreadable": [{"comm": "MTLCompilerService", "pid": 17995},
                                       {"comm": "PlugInLibraryService", "pid": 8530}]}}),
            )
        };
        let all_gone = |_: u32| true;
        let got = unreadable_gone("s_1", &[stop(serde_json::json!([]), 0)], all_gone);
        assert_eq!(
            got.as_ref().map(Vec::len),
            Some(2),
            "reason: gone_not_taken_up {got:?}"
        );
        assert_eq!(got.unwrap()[0]["pid"], 17995, "reason: pid_not_said");
        let one_left = |p: u32| p != 8530;
        assert!(
            unreadable_gone("s_1", &[stop(serde_json::json!([]), 0)], one_left).is_none(),
            "reason: one_still_there_taken_up"
        );
        assert!(
            unreadable_gone("s_1", &[stop(serde_json::json!([]), 3)], all_gone).is_none(),
            "reason: cut_short_list_taken_up"
        );
        assert!(
            unreadable_gone("s_1", &[stop(serde_json::json!([4242]), 0)], all_gone).is_none(),
            "reason: survivor_taken_up"
        );
        let empty = ev(
            "session.stop_unconfirmed",
            serde_json::json!({"survivors": [], "candidates": {"unreadable": []}}),
        );
        assert!(
            unreadable_gone("s_1", &[empty], all_gone).is_none(),
            "reason: empty_list_taken_up"
        );
        assert!(
            unreadable_gone("s_1", &[], all_gone).is_none(),
            "reason: no_stop_taken_up"
        );
    }

    #[cfg(unix)]
    #[test]
    fn only_a_pid_that_no_longer_exists_reads_as_gone() {
        assert!(!pid_gone(std::process::id()), "reason: self_gone");
        assert!(!pid_gone(0), "reason: zero_gone");
        // pid 1 exists and (not root) answers EPERM: only ESRCH is gone
        assert!(!pid_gone(1), "reason: eperm_gone");
        assert!(!pid_gone(u32::MAX), "reason: huge_gone");
        let mut c = std::process::Command::new("true").spawn().unwrap();
        let pid = c.id();
        c.wait().unwrap();
        assert!(pid_gone(pid), "reason: ended_not_gone");
    }

    /// 3e53b 11-29 16:10: a host seat is not picked up by itself at aibd's start; the page's
    /// own restart is not this rule's.
    #[test]
    fn a_host_seat_waits_for_the_owner_when_aibd_starts() {
        let id = Some("0b9c8a2e-1f3d-4c5b-9a7e-6d5c4b3a2f10");
        assert_eq!(
            waits_for_owner(Some(&meta("host", id))),
            Some(Skip::HostWaits),
            "reason: host_seat_rejoined"
        );
        for mode in ["safe", "work", "dgrs"] {
            assert_eq!(
                waits_for_owner(Some(&meta(mode, id))),
                None,
                "reason: seat_left_stopped {mode}"
            );
        }
        assert_eq!(Skip::HostWaits.as_str(), "host_seat_waits_for_owner");
        let src = include_str!("revive.rs");
        let code = &src[..src.find("\nmod tests {").unwrap_or(0)];
        // the start-up loop asks: the guard sits in front of its rejoin
        assert!(
            code.contains(
                "Ok(()) => match waits_for_owner(meta.as_ref()) {\n                Some(why) => Err(why),"
            ),
            "reason: start_up_does_not_ask"
        );
        // its definition, the start-up loop, and the start-up's second look; no page's start
        assert_eq!(
            code.matches("waits_for_owner(").count(),
            3,
            "reason: asked_elsewhere"
        );
    }

    /// 3e53b 11-29 L1: a seat with no record, no mode, or a mode aibd does not know is not
    /// picked up by itself either (it was left to two later checks that happened to stop it).
    #[test]
    fn a_seat_whose_mode_is_not_read_waits_for_the_owner_when_aibd_starts() {
        assert_eq!(
            waits_for_owner(None),
            Some(Skip::ModeUnknownWaits),
            "reason: no_record_rejoined"
        );
        let mut m = meta("safe", Some("0b9c8a2e-1f3d-4c5b-9a7e-6d5c4b3a2f10"));
        m.mode = None;
        assert_eq!(
            waits_for_owner(Some(&m)),
            Some(Skip::ModeUnknownWaits),
            "reason: no_mode_rejoined"
        );
        for odd in ["", "Host", "host ", "root"] {
            m.mode = Some(odd.into());
            assert_eq!(
                waits_for_owner(Some(&m)),
                Some(Skip::ModeUnknownWaits),
                "reason: unknown_mode_rejoined {odd:?}"
            );
        }
        assert_eq!(Skip::ModeUnknownWaits.as_str(), "seat_mode_unknown_waits");
    }

    /// 001c4 r25 run 2: the built-in persona starts again with a cards file that cannot be
    /// read (as it opens): rejoin_with reads the cards as an open does, for the uid it opens
    /// as, never the whole file first ([`crate::personas::open_cards`] is tested in personas).
    #[test]
    fn the_built_in_persona_starts_again_with_a_broken_cards_file() {
        let src = include_str!("revive.rs");
        let code = &src[..src.find("\nmod tests {").unwrap_or(0)];
        let at = code.find("async fn persona_for_start(").unwrap();
        let with = &code[at..at + code[at..].find("\n}\n").unwrap()];
        assert!(
            !with.contains("personas.cards()"),
            "reason: whole_file_read_at_restart"
        );
        let merged = with
            .find("crate::seat_next_apply::open_uid(&db, &asked)")
            .expect("reason: no_open_uid");
        let read = with
            .find("crate::personas::open_cards(personas.as_ref(), &u)")
            .expect("reason: builtin_not_started_on_a_broken_file");
        assert!(merged < read, "reason: cards_read_before_the_uid_is_known");
    }

    /// 3e53b 11-29 L1: rejoin_with reads the record again after the waiting change; aibd's own
    /// start asks again there, before the mode is planned, and only aibd's own start does.
    #[test]
    fn aibds_start_asks_again_once_the_record_is_read_again() {
        let src = include_str!("revive.rs");
        let code = &src[..src.find("\nmod tests {").unwrap_or(0)];
        let at = code.find("async fn rejoin_with(").unwrap();
        let with = &code[at..];
        let read = with.find("    .unwrap_or(meta);").unwrap();
        let asked = with
            .find("if let Some(why) = waits_for_owner(Some(&meta)).filter(|_| at_start) {\n        return Err(why);")
            .expect("reason: start_up_does_not_ask_again");
        let planned = with.find("let mode = plan(&meta").unwrap();
        assert!(
            read < asked && asked < planned,
            "reason: asked_at_the_wrong_place"
        );
        assert_eq!(
            code.matches(", true).await").count(),
            1,
            "reason: a_start_other_than_aibds_own_is_at_start"
        );
    }

    #[test]
    fn a_dgrs_seat_comes_back_only_where_dgrs_takes_input() {
        let id = Some("0b9c8a2e-1f3d-4c5b-9a7e-6d5c4b3a2f10");
        assert_eq!(plan(&meta("safe", id), false).unwrap(), "safe");
        assert_eq!(plan(&meta("dgrs", id), false), Err(Skip::DgrsOff));
        assert_eq!(plan(&meta("dgrs", id), true).unwrap(), "dgrs");
    }

    /// Only a seat whose last session ended because aibd stopped on purpose, confirmed gone,
    /// is picked up: not one stopped by the person, not one cut by a crash, not an archived
    /// one; one whose stop was not confirmed is passed over with its reason (M1).
    #[test]
    fn only_a_seat_running_when_aibd_stopped_is_picked_up() {
        let s = seat("RUNNING");
        assert_eq!(
            at(&s, &[ended(Some("api")), ended(Some("shutdown"))]),
            Some(Ok(()))
        );
        assert_eq!(
            at(&s, &[ended_as(Some("shutdown"), "interrupted")]),
            Some(Ok(()))
        );
        assert_eq!(
            at(&s, &[ended_as(Some("shutdown"), "stop_unconfirmed")]),
            Some(Err(Skip::StopUnconfirmed)),
            "reason: unconfirmed_stop_picked_up"
        );
        // macOS: unverified for the coalition, the seat's own tree clean and its root ended
        let mut clean = ended_as(Some("shutdown"), "stop_unconfirmed");
        clean.stop_reason = Some("observed_clean".into());
        clean.exit_code = Some(143);
        assert_eq!(at(&s, &[clean.clone()]), Some(Ok(())));
        clean.exit_code = None;
        assert_eq!(
            at(&s, &[clean]),
            Some(Err(Skip::StopUnconfirmed)),
            "reason: root_end_unknown_picked_up"
        );
        // only processes older than the provider kept it unverified, its end recorded
        // (5d33a 11-18); without the end, or an interrupted one freed by the next start, the
        // same rule
        let mut older = ended_as(Some("shutdown"), "stop_unconfirmed");
        older.stop_status = Some("unverified".into());
        older.stop_reason = Some(OLDER.into());
        older.signal = Some("SIGTERM".into());
        assert_eq!(at(&s, &[older.clone()]), Some(Ok(())));
        assert_eq!(
            ignored_older(std::slice::from_ref(&older)).map(|r| r.session_id.as_str()),
            Some("s")
        );
        older.state = "interrupted".into();
        assert_eq!(at(&s, &[older.clone()]), Some(Ok(())));
        older.signal = None;
        assert_eq!(
            at(&s, &[older]),
            Some(Err(Skip::StopUnconfirmed)),
            "reason: older_without_root_end_picked_up"
        );
        // the same held stop after the next start freed its slot (`interrupted`, ended_by
        // kept): still decided by its stop, never taken up as a plain interrupted one
        // (0eed7 51ac92d9 M1)
        let mut freed = ended_as(Some("shutdown"), "interrupted");
        freed.stop_status = Some("unverified".into());
        freed.stop_reason = Some("candidates_unreadable".into());
        freed.exit_code = Some(143);
        assert_eq!(
            at(&s, &[freed]),
            Some(Err(Skip::StopUnconfirmed)),
            "reason: freed_held_stop_picked_up"
        );
        assert_eq!(at(&s, &[ended(Some("shutdown")), ended(Some("api"))]), None);
        assert_eq!(at(&s, &[ended(Some(aib_store::ENDED_BY_RESTART))]), None);
        assert_eq!(at(&s, &[]), None);
        assert_eq!(
            at(&seat(aib_store::ARCHIVED), &[ended(Some("shutdown"))]),
            None
        );
    }

    /// What a rejoin lets go is read from the session's last stop: each unreadable candidate
    /// with the start the stop read (519d0 11-18 23:04), `{session_id, pid, comm, started}`;
    /// one without a start, or a session whose stop said nothing, gives none.
    #[test]
    fn the_processes_let_go_come_from_the_last_stop_with_their_start() {
        let ev = |seq: i64, kind: &str, payload: serde_json::Value| aib_store::StoredEvent {
            global_seq: seq,
            event_id: format!("ev_{seq}"),
            aggregate_type: "session".into(),
            aggregate_id: "s_1".into(),
            sequence: seq,
            event_type: kind.into(),
            schema_version: 1,
            correlation_id: None,
            occurred_at: String::new(),
            payload,
        };
        let evs = [
            ev(1, "session.started", serde_json::json!({})),
            ev(
                2,
                "session.stop_unconfirmed",
                serde_json::json!({"candidates": {"unreadable": [
                    {"pid": 1, "comm": "old", "started": 100}]}}),
            ),
            ev(
                3,
                "session.stop_unconfirmed",
                serde_json::json!({"candidates": {"unreadable": [
                    {"pid": 12492, "comm": "PlugInLibraryService", "started": 1_794_990_000},
                    {"pid": 7, "comm": "unread"}]}}),
            ),
            ev(4, "session.interrupted", serde_json::json!({})),
        ];
        assert_eq!(
            older_processes("s_1", &evs),
            vec![serde_json::json!({"session_id": "s_1", "pid": 12492,
                "comm": "PlugInLibraryService", "started": 1_794_990_000})]
        );
        assert!(older_processes("s_1", &evs[..1]).is_empty());
    }

    /// Resume only a conversation claude kept a file for; a seat that never had a turn starts
    /// its id fresh; a seat with no kept id takes the newest conversation of its folder.
    #[test]
    fn a_seat_resumes_only_a_conversation_claude_kept() {
        let d = tempfile::tempdir().unwrap();
        let (a, b) = (
            "0b9c8a2e-1f3d-4c5b-9a7e-6d5c4b3a2f10",
            "1b9c8a2e-1f3d-4c5b-9a7e-6d5c4b3a2f11",
        );
        let fresh = || Some("2b9c8a2e-1f3d-4c5b-9a7e-6d5c4b3a2f12".to_owned());
        assert_eq!(
            conversation(Some(a), &[d.path()], true, fresh),
            Some((a.to_owned(), false)),
            "reason: resume_without_a_file"
        );
        std::fs::write(d.path().join(format!("{a}.jsonl")), "{}").unwrap();
        assert_eq!(
            conversation(Some(a), &[d.path()], true, fresh),
            Some((a.to_owned(), true))
        );
        assert_eq!(
            conversation(None, &[d.path()], true, fresh),
            Some((a.to_owned(), true))
        );
        std::fs::write(d.path().join("notes.jsonl"), "{}").unwrap();
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
        std::fs::write(d.path().join(format!("{b}.jsonl")), "{}").unwrap();
        std::fs::File::options()
            .append(true)
            .open(d.path().join(format!("{b}.jsonl")))
            .unwrap()
            .set_modified(later)
            .unwrap();
        assert_eq!(
            conversation(None, &[d.path()], true, fresh),
            Some((b.to_owned(), true))
        );
        // a folder given at open (maybe shared, maybe the person's): never someone's talk
        assert_eq!(
            conversation(None, &[d.path()], false, fresh),
            Some(("2b9c8a2e-1f3d-4c5b-9a7e-6d5c4b3a2f12".to_owned(), false)),
            "reason: took_a_shared_folders_talk"
        );
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(
            conversation(None, &[empty.path()], true, fresh),
            Some(("2b9c8a2e-1f3d-4c5b-9a7e-6d5c4b3a2f12".to_owned(), false))
        );
        // Andy 12-16: a seat on an account keeps its turns only in that account's folder,
        // not in aibd's own; looked up there too, it resumes (not "already in use")
        let acct = tempfile::tempdir().unwrap();
        std::fs::write(acct.path().join(format!("{b}.jsonl")), "{}").unwrap();
        assert_eq!(
            conversation(Some(b), &[empty.path(), acct.path()], false, fresh),
            Some((b.to_owned(), true)),
            "reason: account_folder_not_read"
        );
        assert_eq!(
            conversation(None, &[empty.path(), acct.path()], true, fresh),
            Some((b.to_owned(), true)),
            "reason: account_folder_newest_not_read"
        );
    }

    /// f1fae 13:10: only the last stop counts — a seat whose session ended with an earlier
    /// stop (and was skipped then) is not picked up at a later start.
    #[test]
    fn only_the_last_stop_brings_a_seat_back() {
        let s = seat("RUNNING");
        let mut old = ended(Some("shutdown"));
        old.ended_at = Some("2026-11-18T04:25:58.371Z".into());
        let newest = unix_of(AT);
        assert_eq!(
            at_stop(&s, &[old.clone()], newest),
            None,
            "reason: an_older_stop_brings_it_back"
        );
        old.ended_at = Some("2026-11-18T05:09:58.000Z".into());
        assert_eq!(at_stop(&s, &[old], newest), Some(Ok(())));
        assert_eq!(unix_of("1970-01-02T00:00:01Z"), Some(86_401));
        assert_eq!(unix_of("2026-11-18T04:25:58.371Z"), Some(1_794_975_958));
        assert_eq!(unix_of("x"), None);
    }

    /// 0eed7 eb0bf164 M2: a cwd through a link (or with `//`) finds claude's folder by its
    /// real path, as claude names it.
    #[cfg(unix)]
    #[test]
    fn claudes_folder_is_found_through_a_link() {
        let d = tempfile::tempdir().unwrap();
        let real = d.path().join("real");
        std::fs::create_dir(&real).unwrap();
        let link = d.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let c = std::path::Path::new("/h/.claude");
        let want = aib_seatopen::claude_project_dir(
            c,
            std::fs::canonicalize(&real).unwrap().to_str().unwrap(),
        );
        assert_eq!(
            claude_dir_for(c, link.to_str().unwrap()),
            want,
            "reason: link_not_resolved"
        );
        let doubled = format!("{}//real", d.path().display());
        assert_eq!(claude_dir_for(c, &doubled), want);
        // a folder that is not there is named as written
        assert_eq!(
            claude_dir_for(c, "/no/such/place"),
            aib_seatopen::claude_project_dir(c, "/no/such/place")
        );
    }

    #[cfg(windows)]
    #[test]
    fn windows_restart_finds_existing_claude_conversation() {
        let temp = tempfile::tempdir().unwrap();
        let cwd = temp.path().join("W6 Customer Path");
        std::fs::create_dir(&cwd).unwrap();
        let config = temp.path().join("claude");
        let canonical = std::fs::canonicalize(&cwd).unwrap();
        let canonical = canonical.to_str().unwrap();
        let ordinary = canonical.strip_prefix(r"\\?\").unwrap();
        let project = aib_seatopen::claude_project_dir(&config, ordinary);
        std::fs::create_dir_all(&project).unwrap();
        let id = "11111111-2222-4333-8444-555555555555";
        std::fs::write(project.join(format!("{id}.jsonl")), "{}\n").unwrap();

        let found = claude_dir_for(&config, cwd.to_str().unwrap());
        assert_eq!(found, project);
        assert_eq!(
            conversation(Some(id), &[found.as_path()], true, || None),
            Some((id.to_owned(), true))
        );
        assert_eq!(
            claude_windows_path(r"\\?\UNC\server\share"),
            r"\\server\share"
        );
        assert_eq!(claude_windows_path(r"C:\ordinary"), r"C:\ordinary");
        assert_eq!(
            claude_windows_path(r"\\?\Volume{fake}\folder"),
            r"\\?\Volume{fake}\folder"
        );
    }

    /// N-revive L7 (0eed7): a brought-back seat that ends by itself soon, not with 0, failed.
    #[test]
    fn a_seat_that_ends_soon_after_coming_back_failed_to() {
        use crate::sessions::rejoin_failed;
        use std::time::Duration;
        let soon = Duration::from_millis(100);
        assert!(
            rejoin_failed("root_exit", Some(1), None, soon),
            "reason: quick_exit_1_not_failed"
        );
        assert!(rejoin_failed("root_exit", None, Some("SIGABRT"), soon));
        assert!(!rejoin_failed("root_exit", Some(0), None, soon));
        assert!(
            !rejoin_failed("api", Some(1), None, soon),
            "reason: a_stop_counted_failed"
        );
        assert!(!rejoin_failed(
            "root_exit",
            Some(1),
            None,
            Duration::from_secs(60)
        ));
    }
}
