//! N-workspace-c4 A (DESIGN-tree-plan-via-aibd-7b81e-1118.md, 5d33a CHECK 0 H/M): while aibd
//! holds the tree it leaves `<data.json>.aibd` next to the file, and `aib-plan set / note / add`
//! send the op to aibd (`POST /api/v1/nodes/plan`) instead of writing the file. aibd applies it
//! with this crate's own writer, so every rule is the same.
//!
//! - The seat's own token ([`seat_pass`]) when there is one: aibd knows the seat (5d33a L1).
//!   Otherwise aibd's start-up token, with the seat as `--by` says it (as today).
//! - aibd not answering: nothing is written (rc 3), and the line says whether the aibd that left
//!   the marker is still alive (5d33a N1). Never a quiet write to the file.
//! - Loopback only; one HTTP/1.1 exchange with std's TcpStream; no new crate.

use crate::card::Op;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The name a seat's program gets in its environment: the path of the file its token is in. Never
/// the token: any command of a codex work seat could read another program's environment
/// (MEASURE-seat-pass-001c4-1214), and no work seat can read aibd's `run` folder.
pub const SEAT_PASS_ENV: &str = "AIB_SEAT_TOKEN_FILE";

/// What this program got for its seat's pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeatPass {
    /// No [`SEAT_PASS_ENV`] at all: this program is not in a seat.
    NotSeat,
    /// The seat's own token.
    Pass(String),
    /// A file was named but no token came out of it (gone, unreadable, not this account's,
    /// open to others, a link, not a plain file, no token in it): the words say which. The
    /// caller says so and stops; it never goes on as someone else (aibd's start-up token).
    Broken(String),
}

/// The pass of the seat this program runs in, out of the file [`SEAT_PASS_ENV`] names.
pub fn seat_pass_state() -> SeatPass {
    seat_pass_from(std::env::var_os(SEAT_PASS_ENV).as_deref())
}

/// [`seat_pass_state`] for the value `var` of [`SEAT_PASS_ENV`] (`None`: not set).
pub fn seat_pass_from(var: Option<&std::ffi::OsStr>) -> SeatPass {
    match var {
        None => SeatPass::NotSeat,
        Some(p) => match read_pass(Path::new(p)) {
            Ok(t) => SeatPass::Pass(t),
            Err(why) => SeatPass::Broken(why),
        },
    }
}

/// What a send to aibd goes with: `Ok(Some)` the seat's own token, `Ok(None)` aibd's
/// start-up token (not a seat), `Err` nothing at all: the seat's file gave no token, and a
/// seat never goes on as aibd (afb95 12-15 第 1 點).
pub fn pass_for_send(state: SeatPass) -> Result<Option<String>, String> {
    match state {
        SeatPass::NotSeat => Ok(None),
        SeatPass::Pass(t) => Ok(Some(t)),
        SeatPass::Broken(why) => Err(why),
    }
}

/// The token of [`seat_pass_state`] when there is one; `None` both when this is not a seat and
/// when its file gave none (callers that must tell these apart use [`seat_pass_state`]).
pub fn seat_pass() -> Option<String> {
    match seat_pass_state() {
        SeatPass::Pass(t) => Some(t),
        SeatPass::NotSeat | SeatPass::Broken(_) => None,
    }
}

/// [`seat_pass`] out of `file`.
pub fn seat_pass_in(file: &Path) -> Option<String> {
    read_pass(file).ok()
}

/// The token in `file`: a plain file of this account that only it reads, opened without
/// following a link. The words never hold the file's contents.
pub fn read_pass(file: &Path) -> Result<String, String> {
    if file.as_os_str().is_empty() {
        return Err("no path".into());
    }
    // the open does not follow a link (unix); Windows has no such flag: refused before
    #[cfg(windows)]
    if std::fs::symlink_metadata(file).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err("a link".into());
    }
    let mut o = std::fs::OpenOptions::new();
    o.read(true);
    #[cfg(unix)]
    {
        use nix::fcntl::OFlag;
        use std::os::unix::fs::OpenOptionsExt;
        // no link; a FIFO answers at once instead of holding the open (afb95 12-15 N1)
        o.custom_flags((OFlag::O_NOFOLLOW | OFlag::O_NONBLOCK | OFlag::O_CLOEXEC).bits());
    }
    let f = o
        .open(file)
        .map_err(|e| format!("cannot open ({:?})", e.kind()))?;
    let m = f
        .metadata()
        .map_err(|e| format!("cannot read ({:?})", e.kind()))?;
    if !m.is_file() {
        return Err("not a plain file".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if m.uid() != nix::unistd::getuid().as_raw() {
            return Err("not this account's".into());
        }
        if m.mode() & 0o077 != 0 {
            return Err(format!("open to others ({:o})", m.mode() & 0o777));
        }
    }
    let mut t = String::new();
    f.take(4096)
        .read_to_string(&mut t)
        .map_err(|e| format!("cannot read ({:?})", e.kind()))?;
    let t = t.trim();
    if t.is_empty() || !t.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("no token in it".into());
    }
    Ok(t.to_owned())
}

/// The marker aibd leaves while it holds the tree.
pub fn mark_path(data: &Path) -> PathBuf {
    let mut s = data.as_os_str().to_os_string();
    s.push(".aibd");
    PathBuf::from(s)
}

/// What the marker says: aibd's pid and its run folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    pub pid: i64,
    pub run: PathBuf,
}

/// The marker next to `data`, if aibd left one (an unreadable one counts: aibd holds the tree).
pub fn mark_of(data: &Path) -> Option<Mark> {
    let b = std::fs::read(mark_path(data)).ok()?;
    let v: Value = serde_json::from_slice(&b).unwrap_or(Value::Null);
    Some(Mark {
        pid: v["pid"].as_i64().unwrap_or(0),
        run: v["run"].as_str().map(PathBuf::from).unwrap_or_default(),
    })
}

/// Why a send did not write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fail {
    /// aibd is not answering: nothing written (rc 3).
    Down(String),
    /// aibd answered no: its code and words (aib-plan's own, as it would print them).
    Refused(String, String),
}

/// The body for `op` (the seat goes in only with the start-up token).
pub fn body_of(op: &Op, seat: Option<&str>) -> Value {
    let mut v = match op {
        Op::Set {
            id,
            status,
            fact,
            head,
            wait,
            reviewer,
            need,
            fields,
            needs,
            fail,
        } => {
            let mut v = json!({
                "op": "set", "id": id, "status": status, "fact": fact, "head": head,
                "wait": wait, "reviewer": reviewer, "need": need, "needs": needs, "fail": fail,
            });
            // SPEC-plan-fields (main's S107-assist 片 1): only the ones given, as `set` reads them
            if let Some(t) = &fields.touches {
                v["touches"] = json!(t);
            }
            if let Some(b) = &fields.branch {
                v["branch"] = json!(b);
            }
            if let Some(w) = &fields.verifier {
                v["verifier"] = json!(w);
            }
            v
        }
        Op::Note { id, fact } => json!({"op": "note", "id": id, "fact": fact}),
        Op::Add {
            parent,
            id,
            title,
            owner,
            why,
            reviewer,
            need,
        } => json!({
            "op": "add", "parent": parent, "id": id, "title": title, "owner": owner,
            "why": why, "reviewer": reviewer, "need": need,
        }),
        // main's fail / migrate (gaps R1 R2 R5) have no aibd route yet: sent by name only, aibd
        // refuses an op it does not know (400), so nothing is written behind the tree aibd holds
        Op::Fail { .. } => json!({"op": "fail"}),
        Op::Migrate { .. } => json!({"op": "migrate"}),
    };
    if let Some(o) = v.as_object_mut() {
        o.retain(|_, x| !x.is_null());
        if let Some(s) = seat {
            o.insert("seat".into(), json!(s));
        }
    }
    v
}

fn run_info(run: &Path) -> Result<SocketAddr, String> {
    let info: Value = serde_json::from_slice(
        &std::fs::read(run.join("aibd.json")).map_err(|e| format!("run info: {e}"))?,
    )
    .map_err(|e| format!("run info: {e}"))?;
    let ip: IpAddr = info["ip"]
        .as_str()
        .unwrap_or("")
        .parse()
        .map_err(|_| "run info ip")?;
    if !ip.is_loopback() {
        return Err("run info is not loopback".into());
    }
    let port = info["port"]
        .as_u64()
        .and_then(|p| u16::try_from(p).ok())
        .filter(|p| *p != 0)
        .ok_or("run info port")?;
    Ok(SocketAddr::new(ip, port))
}

fn token_file(run: &Path) -> Result<String, String> {
    let t = std::fs::read_to_string(run.join("aibd.token")).map_err(|e| format!("token: {e}"))?;
    let t = t.trim().to_owned();
    if t.is_empty() || !t.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("token file".into());
    }
    Ok(t)
}

/// Split a raw HTTP/1.1 answer into (status, body).
pub fn parse_answer(raw: &[u8]) -> Option<(u16, Value)> {
    let s = String::from_utf8_lossy(raw);
    let (head, body) = s.split_once("\r\n\r\n")?;
    let status: u16 = head.split_whitespace().nth(1)?.parse().ok()?;
    Some((
        status,
        serde_json::from_str(body.trim()).unwrap_or(Value::Null),
    ))
}

/// Send `op` to the aibd the marker names. `seat_token`: the seat's own token, if any.
pub fn send(m: &Mark, op: &Op, seat: &str, seat_token: Option<&str>) -> Result<Value, Fail> {
    let addr = run_info(&m.run).map_err(Fail::Down)?;
    let (token, body) = match seat_token.filter(|t| !t.is_empty()) {
        Some(t) => (t.to_owned(), body_of(op, None)),
        None => (
            token_file(&m.run).map_err(Fail::Down)?,
            body_of(op, Some(seat)),
        ),
    };
    let body = body.to_string();
    let req = format!(
        "POST /api/v1/nodes/plan HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\
         Authorization: Bearer {token}\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\n\r\n{body}",
        body.len()
    );
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(3))
        .map_err(|e| Fail::Down(format!("connect: {e}")))?;
    let _ = s.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = s.set_write_timeout(Some(Duration::from_secs(10)));
    s.write_all(req.as_bytes())
        .map_err(|e| Fail::Down(format!("send: {e}")))?;
    let mut raw = Vec::new();
    s.take(1 << 20)
        .read_to_end(&mut raw)
        .map_err(|e| Fail::Down(format!("read: {e}")))?;
    let (status, v) = parse_answer(&raw).ok_or_else(|| Fail::Down("no answer".into()))?;
    if (200..300).contains(&status) {
        return Ok(v);
    }
    let code = v["code"].as_str().unwrap_or("refused").to_owned();
    let msg = v["message"].as_str().unwrap_or("").to_owned();
    Err(Fail::Refused(code, msg))
}

/// N1: whether the aibd that left the marker is alive (`ps`, through aib-lease's probe).
pub fn pid_words(pid: i64) -> &'static str {
    if pid <= 0 {
        return "標記裡沒有 pid";
    }
    use aib_lease::Probe;
    match aib_lease::SysProbe.proc_start(pid) {
        aib_lease::ProcState::Gone => "留標記的 aibd 已經不在(殘留標記:開 aibd 就會重寫)",
        aib_lease::ProcState::Started(_) => "留標記的 aibd 還在跑,但連不上",
        aib_lease::ProcState::Unknown => "看不出留標記的 aibd 還在不在",
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;

    /// afb95 12-15 第 1、2 點: a named file gives its token only when it is a plain file of this
    /// account that it alone reads, reached without a link; anything else is Broken, and a
    /// Broken pass sends nothing (never aibd's start-up token). Not set: not a seat.
    #[test]
    fn a_seat_pass_file_that_gives_no_token_stops_the_seat() {
        let d = tempfile::tempdir().unwrap();
        let ok = d.path().join("ok");
        std::fs::write(&ok, "tok-1\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&ok, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        let state = |p: &Path| seat_pass_from(Some(p.as_os_str()));
        assert_eq!(state(&ok), SeatPass::Pass("tok-1".into()));
        assert_eq!(seat_pass_from(None), SeatPass::NotSeat);
        assert_eq!(pass_for_send(SeatPass::NotSeat), Ok(None));
        assert_eq!(pass_for_send(state(&ok)), Ok(Some("tok-1".into())));
        let mut broken = vec![
            ("gone", d.path().join("gone")),
            ("empty_path", PathBuf::new()),
            ("folder", d.path().to_path_buf()),
        ];
        let empty = d.path().join("empty");
        std::fs::write(&empty, " \n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&empty, std::fs::Permissions::from_mode(0o600)).unwrap();
            let open = d.path().join("open");
            std::fs::write(&open, "tok-2").unwrap();
            std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o640)).unwrap();
            broken.push(("open_to_others", open));
            let link = d.path().join("link");
            std::os::unix::fs::symlink(&ok, &link).unwrap();
            broken.push(("link", link));
        }
        broken.push(("no_token", empty));
        for (why, p) in broken {
            let s = state(&p);
            assert!(
                matches!(s, SeatPass::Broken(_)),
                "reason: broken_pass_read {why} {s:?}"
            );
            assert!(
                pass_for_send(s).is_err(),
                "reason: start_up_token_used {why}"
            );
            assert!(seat_pass_in(&p).is_none(), "reason: broken_pass_read {why}");
        }
    }

    #[test]
    fn the_body_carries_the_op_and_the_seat_only_with_the_start_up_token() {
        let op = Op::Note {
            id: "N".into(),
            fact: "看過".into(),
        };
        assert_eq!(
            body_of(&op, Some("7b81e")),
            json!({"op": "note", "id": "N", "fact": "看過", "seat": "7b81e"})
        );
        assert!(
            body_of(&op, None).get("seat").is_none(),
            "reason: seat_with_token"
        );
        let set = Op::Set {
            id: "N".into(),
            status: Some("開發中".into()),
            fact: "f".into(),
            head: None,
            wait: None,
            reviewer: None,
            need: None,
            fields: crate::card::Fields::default(),
            needs: Some("S1,S2".into()),
            fail: Some("M".into()),
        };
        let b = body_of(&set, None);
        assert!(b.get("touches").is_none(), "reason: fields_not_given_sent");
        let with = Op::Set {
            id: "N".into(),
            status: None,
            fact: "f".into(),
            head: None,
            wait: None,
            reviewer: None,
            need: None,
            fields: crate::card::Fields {
                touches: Some(vec![]),
                branch: Some("feat/x".into()),
                verifier: Some("human".into()),
            },
            needs: None,
            fail: None,
        };
        let w = body_of(&with, None);
        assert_eq!(w["touches"], json!([]), "reason: empty_touches_dropped");
        assert_eq!(w["branch"], "feat/x");
        assert_eq!(w["verifier"], "human");
        assert_eq!(b["status"], "開發中");
        // §23-1: the 「要靠誰」 list goes to aibd as given (aib-plan's writer checks it there)
        assert_eq!(b["needs"], "S1,S2");
        assert_eq!(b["fail"], "M");
        assert!(b.get("head").is_none());
    }

    /// A marker with an aibd that does not answer: nothing written, the reason is Down.
    #[test]
    fn a_marker_with_no_aibd_writes_nothing() {
        let d = tempfile::tempdir().unwrap();
        let data = d.path().join("data.json");
        std::fs::write(&data, "{}").unwrap();
        assert!(mark_of(&data).is_none());
        let run = d.path().join("run");
        std::fs::create_dir(&run).unwrap();
        // a loopback port nothing listens on: bind, read the port, close
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        std::fs::write(
            run.join("aibd.json"),
            json!({"ip": "127.0.0.1", "port": port}).to_string(),
        )
        .unwrap();
        std::fs::write(run.join("aibd.token"), "tok").unwrap();
        std::fs::write(mark_path(&data), json!({"pid": 0, "run": run}).to_string()).unwrap();
        let m = mark_of(&data).unwrap();
        let op = Op::Note {
            id: "N".into(),
            fact: "x".into(),
        };
        assert!(matches!(send(&m, &op, "7b81e", None), Err(Fail::Down(_))));
        assert_eq!(std::fs::read_to_string(&data).unwrap(), "{}");
        // a run info that is not loopback is never called
        std::fs::write(
            run.join("aibd.json"),
            json!({"ip": "192.0.2.1", "port": port}).to_string(),
        )
        .unwrap();
        assert!(
            matches!(send(&m, &op, "7b81e", None), Err(Fail::Down(e)) if e.contains("loopback"))
        );
    }

    #[test]
    fn an_answer_is_read_by_status() {
        let raw = b"HTTP/1.1 400 Bad Request\r\ncontent-type: application/json\r\n\r\n{\"code\":\"entry\",\"message\":\"entry: x\"}";
        assert_eq!(parse_answer(raw).unwrap().0, 400);
        assert!(parse_answer(b"garbage").is_none());
    }
}
