//! Ghost seats: the programs a seat left behind (r46; DESIGN-r46-ghost-end-18992-1218 §1,
//! afb95 REVIEW-r46-ghost-end 4c7fad58eb703710 §4.1, M1, L2, L3).
//!
//! A program is listed as left when all of these hold:
//! - it runs as this account (the snapshot's user, then again on [`aib_sys::endone::look`]'s
//!   read: uid / SID, afb95 M1);
//! - it is not aibd and not under aibd's tree (a live seat's work is `work_running`);
//! - its parent is gone (pid 0 / 1, or a parent the snapshot does not hold);
//! - its working folder is inside a seat's own folder (compared by whole path components);
//! - it has no controlling terminal whose session leader still runs (a person's own shell
//!   that went into a seat folder is never offered, afb95 §4.1).
//!
//! What is not read is not listed: a folder or program path sysinfo could not read (Windows
//! reads it from the process's PEB; a 32-/64-bit mix may not be read, afb95 L3), a look that
//! failed. The list says nothing rather than guess.
//!
//! Linux (afb95 NOTE-r46-ghost-end 1, the first choice): each seat runs under its own reaper
//! (`platform::reaper`, this same program), so what a seat leaves is adopted by that reaper and
//! never has its parent gone. A reaper's children count as left once aibd runs no session on
//! that reaper ([`Reapers`]): the root exit's stop could not end them, or an earlier aibd left
//! the reaper behind. A reaper is never offered itself (it blocks TERM and holds nothing of its
//! own); a reaper younger than [`REAPER_SETTLE`] is not judged (its session may not be recorded
//! yet). Elsewhere seats are not wrapped and this rule is off.
//!
//! The page gets the program's file name only. Its full path takes part in the row's `id` and
//! nothing else (afb95 decision 2, L2).
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use aib_sys::endone::{Seen, Want};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::api::AppState;
use crate::ghost_read::Proc;

/// One program a seat left behind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Left {
    /// sha256 of pid, start and the full program path; 16 hex characters
    pub id: String,
    pub pid: u32,
    /// start, seconds since 1970 (the snapshot's)
    pub started: u64,
    /// the program's file name: what the page and the window show
    pub name: String,
    pub rss: u64,
    pub seat_id: String,
    /// what [`aib_sys::endone::end_checked`] compares on what it ends
    pub want: Want,
}

/// The row's id: pid, start and the full path, hashed; the path goes nowhere else.
pub fn left_id(pid: u32, started: u64, exe: &Path) -> String {
    let mut h = Sha256::new();
    h.update(format!("{pid}\n{started}\n").as_bytes());
    h.update(exe.to_string_lossy().as_bytes());
    h.finalize()
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A reaper started less than this many seconds ago is not judged: aibd may not have recorded
/// its session yet.
pub const REAPER_SETTLE: u64 = 60;

/// Linux: what tells a seat's reaper whose session aibd no longer runs (module doc).
#[derive(Debug, Clone, Default)]
pub struct Reapers {
    /// the root pid of every session aibd runs now ([`crate::sessions::Sessions::live_roots`])
    pub live: Vec<u32>,
    /// now, seconds since 1970
    pub now: u64,
}

/// The reaper rule where seats run under one: Linux only.
pub fn reapers_of(live: impl FnOnce() -> Vec<u32>) -> Option<Reapers> {
    cfg!(target_os = "linux").then(|| Reapers {
        live: live(),
        now: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs()),
    })
}

/// The snapshot's candidates: this account, not aibd or under it, parent gone; with
/// `reapers` (Linux) also a child of a reaper aibd runs no session on.
pub fn orphans(procs: &[Proc], aibd: u32, reapers: Option<&Reapers>) -> Vec<u32> {
    let Some(own) = procs.iter().find(|p| p.pid == aibd) else {
        return Vec::new();
    };
    let Some(me) = own.user.clone() else {
        return Vec::new();
    };
    // under aibd ⇒ every parent up to aibd is in the snapshot: never "parent gone"
    let gone = |pid: u32| pid <= 1 || !procs.iter().any(|q| q.pid == pid);
    let is_reaper = |q: &Proc| {
        reapers.is_some()
            && q.pid != aibd
            && q.name == own.name
            && q.user.as_ref() == Some(&me)
            && (q.parent == aibd || gone(q.parent))
    };
    let idle_reaper = |pid: u32| {
        reapers.is_some_and(|r| {
            !r.live.contains(&pid)
                && procs.iter().any(|q| {
                    q.pid == pid && is_reaper(q) && q.start.saturating_add(REAPER_SETTLE) <= r.now
                })
        })
    };
    procs
        .iter()
        .filter(|p| p.pid > 1 && p.pid != aibd && p.user.as_ref() == Some(&me))
        .filter(|p| !is_reaper(p))
        .filter(|p| gone(p.parent) || idle_reaper(p.parent))
        .map(|p| p.pid)
        .collect()
}

/// The seat whose own folder holds `cwd`, compared by whole path components (`/a/seat1` does
/// not hold `/a/seat10`); the deepest folder wins. A folder that is the home folder or above
/// it is never a seat's for this (it would hold everything).
pub fn seat_of_cwd<'a>(
    cwd: &Path,
    seats: &'a [(String, PathBuf)],
    home: Option<&Path>,
) -> Option<&'a str> {
    seats
        .iter()
        .filter(|(_, d)| d.has_root() && d.components().count() > 2)
        .filter(|(_, d)| home.is_none_or(|h| !h.starts_with(d)))
        .filter(|(_, d)| cwd.starts_with(d))
        .max_by_key(|(_, d)| d.components().count())
        .map(|(s, _)| s.as_str())
}

/// The left programs from a snapshot, the candidates' (folder, program path), and a fresh
/// [`aib_sys::endone::look`] of each (`look`; `None` = not read ⇒ not listed). `me` is this
/// account as `look` gives it; `reapers` as in [`orphans`].
#[allow(clippy::too_many_arguments)] // each is one fact read apart, so tests give their own
pub fn left_from(
    procs: &[Proc],
    aibd: u32,
    seats: &[(String, PathBuf)],
    home: Option<&Path>,
    paths: &BTreeMap<u32, (PathBuf, PathBuf)>,
    look: impl Fn(u32) -> Option<Seen>,
    me: &[u8],
    reapers: Option<&Reapers>,
) -> Vec<Left> {
    let mut out = Vec::new();
    for pid in orphans(procs, aibd, reapers) {
        let Some(p) = procs.iter().find(|p| p.pid == pid) else {
            continue;
        };
        let Some((cwd, exe)) = paths.get(&pid) else {
            continue;
        };
        let Some(seat) = seat_of_cwd(cwd, seats, home) else {
            continue;
        };
        let Some(seen) = look(pid) else {
            continue;
        };
        if me.is_empty() || seen.owner != me || seen.tty_open == Some(true) || seen.pid != pid {
            continue;
        }
        // the snapshot and the look name the same program (no pid reused between them)
        if seen.exe.file_name() != exe.file_name() {
            continue;
        }
        let name = exe
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        out.push(Left {
            id: left_id(pid, p.start, exe),
            pid,
            started: p.start,
            name,
            rss: p.rss,
            seat_id: seat.to_owned(),
            want: Want {
                pid,
                start: seen.start,
                exe: seen.exe,
            },
        });
    }
    out
}

/// Each candidate's working folder and program path, read for them alone; one that is not
/// read is left out. Blocking.
pub fn paths_of(pids: &[u32]) -> BTreeMap<u32, (PathBuf, PathBuf)> {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let mut out = BTreeMap::new();
    if pids.is_empty() {
        return out;
    }
    let Ok(mut sys) = System::new() else {
        return out;
    };
    let want: Vec<Pid> = pids.iter().map(|p| Pid::from_u32(*p)).collect();
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&want),
        true,
        ProcessRefreshKind::nothing()
            .with_cwd(UpdateKind::OnlyIfNotSet)
            .with_exe(UpdateKind::OnlyIfNotSet),
    );
    for (pid, p) in sys.processes() {
        if let (Some(cwd), Some(exe)) = (p.cwd(), p.exe()) {
            if !cwd.as_os_str().is_empty() && !exe.as_os_str().is_empty() {
                out.insert(pid.as_u32(), (cwd.to_path_buf(), exe.to_path_buf()));
            }
        }
    }
    out
}

/// The seats' own folders, resolved, and only the ones aibd made: inside `work_root`
/// (`<data>/seat-work`), not the root itself (afb95 REVIEW-r46-ghost-43b843c81 M2). A seat
/// whose folder is the person's own (a 1.x seat, a seat on the person's repo) has none here:
/// what the person runs there is theirs, not a seat's leftover. Host and site seats are the
/// person's own doors: never.
pub fn seat_dirs(metas: &[aib_store::SeatMeta], work_root: &Path) -> Vec<(String, PathBuf)> {
    let Ok(base) = std::fs::canonicalize(work_root).map(drive_path) else {
        return Vec::new();
    };
    metas
        .iter()
        .filter(|m| !matches!(m.mode.as_deref(), Some("host" | "site")))
        .filter_map(|m| {
            let d = drive_path(std::fs::canonicalize(&m.cwd).ok()?);
            (d != base && d.starts_with(&base)).then(|| (m.seat_id.clone(), d))
        })
        .collect()
}

/// Windows `canonicalize` answers `\\?\C:\…` and the snapshot's folders are `C:\…`: a drive
/// path loses the verbatim prefix so the two compare. UNC paths stay as they are.
fn drive_path(p: PathBuf) -> PathBuf {
    if cfg!(windows) {
        if let Some(rest) = p.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
            if rest.as_bytes().get(1) == Some(&b':') {
                return PathBuf::from(rest);
            }
        }
    }
    p
}

/// The left programs now from a snapshot already taken. Blocking.
pub fn left_with(
    procs: &[Proc],
    metas: &[aib_store::SeatMeta],
    work_root: &Path,
    reapers: Option<&Reapers>,
) -> Vec<Left> {
    let aibd = std::process::id();
    let cands = orphans(procs, aibd, reapers);
    if cands.is_empty() {
        return Vec::new();
    }
    let Ok(me) = aib_sys::endone::me() else {
        return Vec::new();
    };
    let seats = seat_dirs(metas, work_root);
    let home = crate::seats::home_dir(|k| std::env::var(k).ok());
    let paths = paths_of(&cands);
    left_from(
        procs,
        aibd,
        &seats,
        home.as_deref(),
        &paths,
        |pid| aib_sys::endone::look(pid).ok(),
        &me,
        reapers,
    )
}

/// The left programs now, read afresh (the end act reads them before the window and again
/// after it).
pub async fn left_now(st: &AppState) -> Vec<Left> {
    let store = st.store.clone();
    let reapers = reapers_of(|| st.sessions.live_roots());
    let work = crate::seats::seat_work_root(st.sessions.private_dir());
    tokio::task::spawn_blocking(move || {
        let metas = store.seat_metas().unwrap_or_default();
        crate::ghost_read::procs_now()
            .map_or_else(Vec::new, |p| left_with(&p, &metas, &work, reapers.as_ref()))
    })
    .await
    .unwrap_or_default()
}

/// One row as the person's page gets it: the file name only, never a folder or a path.
pub fn left_view(l: &Left, seat_running: bool) -> Value {
    json!({
        "id": l.id,
        "kind": "tool",
        "exe": l.name,
        "pid": l.pid,
        "started_at": (l.started > 0).then(|| crate::install::rfc3339(l.started)),
        "rss": l.rss,
        "seat_code": crate::seats::seat_code(&l.seat_id),
        "seat_gone": !seat_running,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(seat: &str, cwd: &Path, mode: Option<&str>) -> aib_store::SeatMeta {
        aib_store::SeatMeta {
            seat_id: seat.into(),
            provider: "claude".into(),
            role: None,
            cwd: cwd.to_string_lossy().into_owned(),
            model: None,
            model_pinned: false,
            resume_id: None,
            project_uid: None,
            persona_uid: None,
            brain_route: None,
            updated_at: String::new(),
            mode: mode.map(str::to_owned),
            axis_id: None,
            cabin: None,
        }
    }

    /// afb95 M2: a seat's folder is only one aibd made under seat-work; a seat bound to the
    /// person's own folder (their repo), the seat-work root itself and a host seat have none,
    /// so what the person left running there is never called a seat's.
    #[test]
    fn only_folders_aibd_made_are_a_seats() {
        let d = tempfile::tempdir().unwrap();
        let work = d.path().join("seat-work");
        let made = work.join("wt1");
        let own = d.path().join("repo");
        for f in [&made, &own] {
            std::fs::create_dir_all(f).unwrap();
        }
        let metas = [
            meta("seat_a", &made, Some("safe")),
            meta("seat_b", &own, Some("safe")),
            meta("seat_c", &work, None),
            meta("seat_d", &made, Some("host")),
        ];
        let got: Vec<String> = seat_dirs(&metas, &work)
            .into_iter()
            .map(|(s, _)| s)
            .collect();
        assert_eq!(got, ["seat_a"], "reason: not_only_aibds_folders");
        assert!(
            seat_dirs(&metas, &d.path().join("none")).is_empty(),
            "reason: no_root_took_all"
        );
    }

    /// This test's own account as the snapshot reads it (no Uid is built from text: its form
    /// differs per OS); another account is one not read.
    fn mine() -> Option<sysinfo::Uid> {
        crate::ghost_read::procs_now()
            .and_then(|ps| ps.into_iter().find(|x| x.pid == std::process::id()))
            .and_then(|x| x.user)
    }

    fn p(pid: u32, parent: u32, user: &Option<sysinfo::Uid>) -> Proc {
        Proc {
            pid,
            parent,
            name: "node".into(),
            rss: 10,
            start: 1_700_000_000,
            user: user.clone(),
        }
    }

    const AIBD: u32 = 100;
    const ME: &[u8] = b"501";

    fn snap(me: &Option<sysinfo::Uid>) -> Vec<Proc> {
        let other = None;
        vec![
            p(1, 0, &other),
            p(AIBD, 1, me),
            // a seat's CLI and its work: under aibd
            p(200, AIBD, me),
            p(201, 200, me),
            // left: parent gone (1)
            p(300, 1, me),
            // left: parent not in the snapshot
            p(301, 999, me),
            // another account's orphan
            p(302, 1, &other),
            // a parent that still runs, outside aibd
            p(400, 1, me),
            p(401, 400, me),
        ]
    }

    fn seen(pid: u32, owner: &[u8], exe: &str, tty: Option<bool>) -> Seen {
        Seen {
            pid,
            start: 7,
            owner: owner.to_vec(),
            exe: PathBuf::from(exe),
            tty_open: tty,
        }
    }

    fn seats() -> Vec<(String, PathBuf)> {
        vec![
            ("seat_aaaaaaaaaaaaaaaa".into(), PathBuf::from("/w/seat1")),
            (
                "seat_bbbbbbbbbbbbbbbb".into(),
                PathBuf::from("/w/seat1/sub"),
            ),
        ]
    }

    /// The snapshot's candidates: this account, parent gone, not under aibd.
    #[test]
    fn only_this_accounts_orphans_outside_aibd_are_candidates() {
        let me = mine();
        assert!(me.is_some(), "this test's own account is read");
        let s = snap(&me);
        let mut got = orphans(&s, AIBD, None);
        got.sort_unstable();
        assert_eq!(got, vec![300, 301, 400]);
        // aibd's own user not read ⇒ nobody
        let mut t = snap(&me);
        t[1].user = None;
        assert!(orphans(&t, AIBD, None).is_empty());
    }

    /// Linux (afb95 NOTE 1): a child of a seat's reaper counts as left once aibd runs no
    /// session on that reaper and the reaper has settled; a reaper an earlier aibd left counts
    /// too; a reaper is never offered itself; a child of another program aibd started (git) is
    /// not; with the rule off (not Linux) nothing under aibd is.
    #[test]
    fn a_reapers_children_are_left_once_aibd_runs_no_session_on_it() {
        let me = mine();
        assert!(me.is_some(), "this test's own account is read");
        let now = 1_700_001_000;
        let named = |pid: u32, parent: u32, name: &str, start: u64| Proc {
            name: name.into(),
            start,
            ..p(pid, parent, &me)
        };
        let old = now - REAPER_SETTLE;
        let s = vec![
            named(AIBD, 1, "aibd", 1),
            // a reaper aibd started, its seat ended, one program left under it
            named(500, AIBD, "aibd", old),
            named(501, 500, "node", old),
            named(502, 501, "node", old),
            // a reaper an earlier aibd left
            named(600, 1, "aibd", 1),
            named(601, 600, "node", 1),
            // a reaper just started: its session may not be recorded yet
            named(650, AIBD, "aibd", old + 1),
            named(651, 650, "claude", old + 1),
            // a short helper aibd started, with its own child
            named(700, AIBD, "git", old),
            named(701, 700, "git", old),
        ];
        let at = |live: Vec<u32>| {
            let mut got = orphans(&s, AIBD, Some(&Reapers { live, now }));
            got.sort_unstable();
            got
        };
        assert_eq!(at(vec![]), vec![501, 601], "reason: idle_reaper_rule");
        assert_eq!(
            at(vec![500, 600]),
            Vec::<u32>::new(),
            "reason: live_session_listed"
        );
        assert_eq!(
            at(vec![600]),
            vec![501],
            "reason: live_roots_not_per_reaper"
        );
        // rule off: nothing under aibd; only what lost its parent (elsewhere there are no
        // reapers, so this one is a plain orphan there)
        assert_eq!(orphans(&s, AIBD, None), vec![600], "reason: off_rule_lists");
    }

    /// A folder is a seat's by whole components; the deepest seat wins; the home folder or
    /// above never holds anything.
    #[test]
    fn a_seat_holds_a_folder_by_whole_components() {
        let s = seats();
        let at = |c: &str, h: Option<&str>| {
            seat_of_cwd(Path::new(c), &s, h.map(Path::new)).map(str::to_owned)
        };
        assert_eq!(
            at("/w/seat1/src", None).as_deref(),
            Some("seat_aaaaaaaaaaaaaaaa")
        );
        assert_eq!(
            at("/w/seat1/sub/x", None).as_deref(),
            Some("seat_bbbbbbbbbbbbbbbb")
        );
        assert_eq!(at("/w/seat10", None), None);
        assert_eq!(at("/w", None), None);
        let home = vec![(
            "seat_cccccccccccccccc".to_owned(),
            PathBuf::from("/Users/u"),
        )];
        assert_eq!(
            seat_of_cwd(Path::new("/Users/u/x"), &home, Some(Path::new("/Users/u"))),
            None
        );
        let root = vec![("seat_cccccccccccccccc".to_owned(), PathBuf::from("/w"))];
        assert_eq!(seat_of_cwd(Path::new("/w/x"), &root, None), None);
    }

    fn paths() -> BTreeMap<u32, (PathBuf, PathBuf)> {
        let mut m = BTreeMap::new();
        m.insert(300, ("/w/seat1/src".into(), "/opt/n/bin/node".into()));
        m.insert(301, ("/elsewhere".into(), "/opt/n/bin/node".into()));
        m.insert(302, ("/w/seat1".into(), "/opt/n/bin/node".into()));
        m.insert(400, ("/w/seat1".into(), "/opt/n/bin/node".into()));
        m
    }

    /// Listed: an orphan in a seat's folder, looked at as this account with no open terminal;
    /// the want is the look's. Not listed: another folder, another account on the look, an
    /// open terminal, another program on the look, a look not read.
    #[test]
    fn a_left_program_is_this_accounts_orphan_in_a_seat_folder_with_no_open_terminal() {
        let me = mine();
        assert!(me.is_some(), "this test's own account is read");
        let s = snap(&me);
        let look = |pid: u32| match pid {
            300 => Some(seen(300, ME, "/opt/n/bin/node", Some(false))),
            400 => Some(seen(400, ME, "/opt/n/bin/node", Some(true))),
            _ => Some(seen(pid, ME, "/opt/n/bin/node", None)),
        };
        let got = left_from(&s, AIBD, &seats(), None, &paths(), look, ME, None);
        assert_eq!(got.len(), 1, "{got:?}");
        let l = &got[0];
        assert_eq!((l.pid, l.name.as_str()), (300, "node"));
        assert_eq!(l.seat_id, "seat_aaaaaaaaaaaaaaaa");
        assert_eq!(l.want.start, 7);
        assert_eq!(
            l.id,
            left_id(300, 1_700_000_000, Path::new("/opt/n/bin/node"))
        );
        // the look says another account / another program / nothing ⇒ not listed
        for other in [
            Some(seen(300, b"0", "/opt/n/bin/node", None)),
            Some(seen(300, ME, "/opt/n/bin/python3", None)),
            Some(seen(300, ME, "/opt/n/bin/node", Some(true))),
            None,
        ] {
            let got = left_from(
                &s,
                AIBD,
                &seats(),
                None,
                &paths(),
                |_| other.clone(),
                ME,
                None,
            );
            assert!(got.is_empty(), "{other:?}");
        }
    }

    /// The id changes with the path, so the same pid and start with another program is another
    /// row; the page row has the file name only.
    #[test]
    fn the_id_holds_the_path_and_the_page_gets_the_name_only() {
        let a = left_id(300, 9, Path::new("/opt/a/node"));
        assert_ne!(a, left_id(300, 9, Path::new("/opt/b/node")));
        assert_ne!(a, left_id(301, 9, Path::new("/opt/a/node")));
        assert_ne!(a, left_id(300, 10, Path::new("/opt/a/node")));
        assert_eq!(a.len(), 16);
        let l = Left {
            id: a,
            pid: 300,
            started: 0,
            name: "node".into(),
            rss: 1,
            seat_id: "seat_aaaaaaaaaaaaaaaa".into(),
            want: Want {
                pid: 300,
                start: 7,
                exe: "/opt/a/node".into(),
            },
        };
        let v = left_view(&l, false);
        assert_eq!(v["exe"], "node");
        assert_eq!(v["seat_gone"], true);
        assert!(!v.to_string().contains("/opt"), "{v}");
    }
}
