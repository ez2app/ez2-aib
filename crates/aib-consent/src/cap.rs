//! The capability line (PLAN-ticket-cap-line-08de5-1206 乙′, c2f0b RULING-ticket-env 17:1x):
//! a job never holds the secret its run needs. It holds one end of an anonymous socketpair (no
//! path, no port: only its own process tree inherits it, its number in [`CAP_ENV`]) and asks the
//! supervisor over it to do the one thing the secret is for, handing over its stdin / stdout /
//! stderr with SCM_RIGHTS. The supervisor answers with an exit code or a refusal.
//!
//! - One request at a time; the asker's pid is read right after each request arrives
//!   (`LOCAL_PEERPID` on macOS is the last process that sent on the other end, c2f0b's 17:2x
//!   measurement; `SO_PEERCRED` on Linux).
//! - A refusal closes the line: every later request of this run fails.
//! - [`crate::supervise::supervise`] shuts the line when the job's main process ends, so what it
//!   left running in the background cannot ask any more (f163c 22:5x (1)).
//! - No `unsafe`: received fds are taken as `/dev/fd/<n>` copies and the originals closed with
//!   nix; the client uses the fd number as nix's `sendmsg` / `recvmsg` take it.
//!
//! Wire: the client sends one `sendmsg` of `u32 BE length ‖ body` with exactly three fds
//! (0, 1, 2) attached; the supervisor answers one line, `exit <n>\n` or `refused <why>\n`.

use std::fs::{File, OpenOptions};
use std::io::{IoSlice, IoSliceMut, Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::sync::Arc;

use nix::sys::socket::{recvmsg, sendmsg, ControlMessage, ControlMessageOwned, MsgFlags};

/// The environment variable that tells the job which fd its end of the line is.
pub const CAP_ENV: &str = "EZ2_CONSENT_CAP_FD";
/// The longest request body taken.
pub const BODY_MAX: usize = 64 * 1024;

/// One request as the supervisor's server sees it.
pub struct Request {
    pub body: Vec<u8>,
    /// The asker's stdin, stdout and stderr (copies; the received fds are closed).
    pub stdio: [File; 3],
    /// The process that sent it, read as soon as it arrived; `None`: the system did not say.
    pub peer_pid: Option<i32>,
    /// The job's main process.
    pub job_pid: u32,
}

/// What the server answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Exit(i32),
    /// Refused, and the line closes.
    Refused(String),
}

/// The supervisor's side: what one request may do (the secret lives here, never on the line).
pub trait CapServer: Send + Sync {
    fn serve(&self, req: Request) -> Answer;
}

/// A [`CapServer`] a [`crate::supervise::Job`] can carry.
#[derive(Clone)]
pub struct Cap(pub Arc<dyn CapServer>);

impl std::fmt::Debug for Cap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Cap(..)")
    }
}

/// The two ends: the supervisor's (close-on-exec) and the job's (inherited).
pub fn pair() -> std::io::Result<(UnixStream, UnixStream)> {
    use nix::fcntl::{fcntl, FcntlArg, FdFlag};
    let (a, b) = UnixStream::pair()?;
    fcntl(&b, FcntlArg::F_SETFD(FdFlag::empty())).map_err(std::io::Error::from)?;
    Ok((a, b))
}

fn peer_pid(s: &UnixStream) -> Option<i32> {
    #[cfg(target_os = "macos")]
    {
        nix::sys::socket::getsockopt(s, nix::sys::socket::sockopt::LocalPeerPid).ok()
    }
    #[cfg(target_os = "linux")]
    {
        nix::sys::socket::getsockopt(s, nix::sys::socket::sockopt::PeerCredentials)
            .ok()
            .map(|c| c.pid())
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = s;
        None
    }
}

/// A copy of a received fd through `/dev/fd/<n>`, then the original closed.
fn take(raw: RawFd, write: bool) -> std::io::Result<File> {
    let path = format!("/dev/fd/{raw}");
    let f = if write {
        OpenOptions::new().write(true).open(&path)
    } else {
        File::open(&path)
    };
    let _ = nix::unistd::close(raw);
    f
}

fn answer_line(a: &Answer) -> String {
    match a {
        Answer::Exit(n) => format!("exit {n}\n"),
        Answer::Refused(w) => format!(
            "refused {}\n",
            w.chars()
                .map(|c| if c.is_control() { ' ' } else { c })
                .take(200)
                .collect::<String>()
        ),
    }
}

/// One request off the line: the body, the three fds (closed again when there are not exactly
/// three) and the sender. `Ok(None)`: the other end is gone.
/// A request off the wire: body, received fds, sender.
type Received = (Vec<u8>, Vec<RawFd>, Option<i32>);

fn receive(s: &UnixStream) -> std::io::Result<Option<Received>> {
    let mut head = [0u8; 4 + BODY_MAX];
    let mut space = nix::cmsg_space!([RawFd; 4]);
    let (n, fds) = {
        let mut iov = [IoSliceMut::new(&mut head)];
        let msg = recvmsg::<()>(s.as_raw_fd(), &mut iov, Some(&mut space), MsgFlags::empty())
            .map_err(std::io::Error::from)?;
        let mut fds = Vec::new();
        for c in msg.cmsgs().map_err(std::io::Error::from)? {
            if let ControlMessageOwned::ScmRights(f) = c {
                fds.extend(f);
            }
        }
        (msg.bytes, fds)
    };
    let pid = peer_pid(s);
    if n == 0 {
        for f in fds {
            let _ = nix::unistd::close(f);
        }
        return Ok(None);
    }
    let mut got = head[..n].to_vec();
    if got.len() < 4 {
        return Ok(Some((Vec::new(), fds, pid)));
    }
    let len = u32::from_be_bytes([got[0], got[1], got[2], got[3]]) as usize;
    if len > BODY_MAX {
        return Ok(Some((Vec::new(), fds, pid)));
    }
    // a stream may hand the body over in more than one read
    let mut s2 = s;
    while got.len() < 4 + len {
        let mut more = vec![0u8; 4 + len - got.len()];
        let k = s2.read(&mut more)?;
        if k == 0 {
            break;
        }
        got.extend_from_slice(&more[..k]);
    }
    Ok(Some((got[4..].to_vec(), fds, pid)))
}

/// The supervisor's loop on its end: one request at a time until the other end is gone, the
/// line is shut, or a request is refused.
pub fn serve(s: UnixStream, server: &dyn CapServer, job_pid: u32) {
    loop {
        let Ok(Some((body, fds, peer_pid))) = receive(&s) else {
            return;
        };
        let answer = if fds.len() != 3 {
            for f in fds {
                let _ = nix::unistd::close(f);
            }
            Answer::Refused("cap_needs_three_fds".into())
        } else if body.is_empty() {
            for f in fds {
                let _ = nix::unistd::close(f);
            }
            Answer::Refused("cap_bad_request".into())
        } else {
            match (take(fds[0], false), take(fds[1], true), take(fds[2], true)) {
                (Ok(i), Ok(o), Ok(e)) => server.serve(Request {
                    body,
                    stdio: [i, o, e],
                    peer_pid,
                    job_pid,
                }),
                _ => Answer::Refused("cap_fd_unusable".into()),
            }
        };
        let mut w = &s;
        let _ = w.write_all(answer_line(&answer).as_bytes());
        if matches!(answer, Answer::Refused(_)) {
            let _ = s.shutdown(std::net::Shutdown::Both);
            return;
        }
    }
}

/// The client side: send `body` with this process's 0 / 1 / 2 over the line `fd`, wait for the
/// answer.
pub fn ask(fd: RawFd, body: &[u8]) -> std::io::Result<Answer> {
    if body.len() > BODY_MAX {
        return Err(std::io::Error::other("cap_body_too_long"));
    }
    let len = u32::try_from(body.len()).map_err(std::io::Error::other)?;
    let head = len.to_be_bytes();
    let iov = [IoSlice::new(&head), IoSlice::new(body)];
    let fds = [0, 1, 2];
    let sent = sendmsg::<()>(
        fd,
        &iov,
        &[ControlMessage::ScmRights(&fds)],
        MsgFlags::empty(),
        None,
    )
    .map_err(std::io::Error::from)?;
    // the rest of the body when the first send did not take it all
    let mut off = sent;
    while off < 4 + body.len() {
        let rest: Vec<u8> = head.iter().chain(body.iter()).skip(off).copied().collect();
        let k = sendmsg::<()>(fd, &[IoSlice::new(&rest)], &[], MsgFlags::empty(), None)
            .map_err(std::io::Error::from)?;
        if k == 0 {
            return Err(std::io::Error::other("cap_line_closed"));
        }
        off += k;
    }
    let mut line = Vec::new();
    let mut b = [0u8; 256];
    while !line.ends_with(b"\n") && line.len() < 512 {
        let mut iov = [IoSliceMut::new(&mut b)];
        let n = recvmsg::<()>(fd, &mut iov, None, MsgFlags::empty())
            .map_err(std::io::Error::from)?
            .bytes;
        if n == 0 {
            return Err(std::io::Error::other("cap_line_closed"));
        }
        line.extend_from_slice(&b[..n]);
    }
    let line = String::from_utf8_lossy(&line);
    let line = line.trim_end();
    if let Some(n) = line.strip_prefix("exit ") {
        return n.parse().map(Answer::Exit).map_err(std::io::Error::other);
    }
    if let Some(w) = line.strip_prefix("refused ") {
        return Ok(Answer::Refused(w.to_owned()));
    }
    Err(std::io::Error::other("cap_bad_answer"))
}
