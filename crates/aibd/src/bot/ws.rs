//! A small WebSocket client (RFC 6455) for this computer's own services only (shared bot core
//! plan §9, batch 8): the Codex desktop app's local App Server ([`super::transport_codex`]). No
//! crate is added for it: the handshake's SHA-1 is written out here ([`sha1`]) and base64 is the
//! crate aibd already has.
//!
//! What holds:
//! - Only this computer: `ws://127.0.0.1:PORT`, `ws://localhost:PORT` or `ws://[::1]:PORT`
//!   (a path may follow), or on macOS and Linux `unix:///absolute/path` to a socket file
//!   ([`Endpoint::parse`]). No `wss://`, no other host, no user, query or fragment: nothing here
//!   leaves the computer, so there is no TLS and no proxy.
//! - Text frames only, masked as a client must; pings are answered, a close ends the read.
//!   One message is at most [`MESSAGE_MAX`] bytes; a longer one stops the connection.
//! - Every read and write has a time limit ([`Conn::connect`]'s `timeout`).

use std::io::{Read, Write};
use std::path::PathBuf;
use std::time::Duration;

use base64::Engine as _;

/// The longest message read (a long desktop conversation's turn list is about 1.5 MB).
pub const MESSAGE_MAX: usize = 16 * 1024 * 1024;
/// The longest handshake answer read.
const HEAD_MAX: usize = 64 * 1024;
/// RFC 6455 §1.3.
const GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

/// Where the local service listens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Endpoint {
    /// `ws://` on the loopback: the host as written (for the Host header), its port, its path.
    Tcp {
        host: String,
        port: u16,
        path: String,
    },
    /// `unix://` and an absolute socket path (macOS and Linux).
    Unix(PathBuf),
}

impl Endpoint {
    /// Read and checked: only this computer's addresses; none for anything else.
    pub fn parse(s: &str) -> Option<Endpoint> {
        let s = s.trim();
        if s.len() > 300
            || s.bytes().any(|b| {
                !b.is_ascii_graphic() || matches!(b, b'@' | b'?' | b'#' | b'"' | b'\\' | b'%')
            })
        {
            return None;
        }
        if let Some(path) = s.strip_prefix("unix://") {
            let p = PathBuf::from(path);
            let ok =
                path.starts_with('/') && !path.split('/').any(|part| part == "..") && cfg!(unix);
            return ok.then_some(Endpoint::Unix(p));
        }
        let rest = s.strip_prefix("ws://")?;
        let (authority, path) = match rest.find('/') {
            Some(i) => (&rest[..i], &rest[i..]),
            None => (rest, "/"),
        };
        let (host, port) = if let Some(r) = authority.strip_prefix('[') {
            let (h, p) = r.split_once("]:")?;
            (format!("[{h}]"), p)
        } else {
            let (h, p) = authority.split_once(':')?;
            (h.to_owned(), p)
        };
        if !matches!(host.as_str(), "127.0.0.1" | "localhost" | "[::1]") {
            return None;
        }
        let port: u16 = port.parse().ok().filter(|p| *p > 0)?;
        Some(Endpoint::Tcp {
            host,
            port,
            path: path.to_owned(),
        })
    }

    /// The address as the owner's settings and the page name it.
    pub fn word(&self) -> String {
        match self {
            Endpoint::Tcp { host, port, path } => {
                let path = if path == "/" { "" } else { path.as_str() };
                format!("ws://{host}:{port}{path}")
            }
            Endpoint::Unix(p) => format!("unix://{}", p.display()),
        }
    }
}

/// Why a connection did not work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WsError {
    /// Nothing listens there (or it refused the connection).
    Connect,
    /// It answered, but not as a WebSocket server (or the accept key was wrong).
    Handshake,
    /// The connection broke, timed out or was closed.
    Closed,
    /// A message too long, binary data, or a frame that does not read.
    Protocol,
}

trait Stream: Read + Write + Send {}
impl<T: Read + Write + Send> Stream for T {}

/// One open connection.
pub struct Conn {
    s: Box<dyn Stream>,
}

impl std::fmt::Debug for Conn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Conn")
    }
}

impl Conn {
    /// Connect and do the opening handshake; every later read and write waits `timeout` at most.
    pub fn connect(ep: &Endpoint, timeout: Duration) -> Result<Conn, WsError> {
        let (stream, host, path): (Box<dyn Stream>, String, String) = match ep {
            Endpoint::Tcp { host, port, path } => {
                let ip: std::net::IpAddr = if host == "[::1]" {
                    std::net::Ipv6Addr::LOCALHOST.into()
                } else {
                    std::net::Ipv4Addr::LOCALHOST.into()
                };
                let addr = std::net::SocketAddr::new(ip, *port);
                let t = std::net::TcpStream::connect_timeout(&addr, timeout)
                    .map_err(|_| WsError::Connect)?;
                t.set_read_timeout(Some(timeout))
                    .and_then(|()| t.set_write_timeout(Some(timeout)))
                    .map_err(|_| WsError::Connect)?;
                let _ = t.set_nodelay(true);
                (Box::new(t), format!("{host}:{port}"), path.clone())
            }
            #[cfg(unix)]
            Endpoint::Unix(p) => {
                let u = std::os::unix::net::UnixStream::connect(p).map_err(|_| WsError::Connect)?;
                u.set_read_timeout(Some(timeout))
                    .and_then(|()| u.set_write_timeout(Some(timeout)))
                    .map_err(|_| WsError::Connect)?;
                (Box::new(u), "localhost".to_owned(), "/".to_owned())
            }
            #[cfg(not(unix))]
            Endpoint::Unix(_) => return Err(WsError::Connect),
        };
        let mut c = Conn { s: stream };
        c.handshake(&host, &path)?;
        Ok(c)
    }

    fn handshake(&mut self, host: &str, path: &str) -> Result<(), WsError> {
        let mut nonce = [0u8; 16];
        getrandom::fill(&mut nonce).map_err(|_| WsError::Handshake)?;
        let key = base64::engine::general_purpose::STANDARD.encode(nonce);
        let req = format!(
            "GET {path} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
             Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {key}\r\nUser-Agent: aibd\r\n\r\n"
        );
        self.s
            .write_all(req.as_bytes())
            .map_err(|_| WsError::Closed)?;
        let head = self.until_blank_line()?;
        if !answer_ok(&head, &key) {
            return Err(WsError::Handshake);
        }
        Ok(())
    }

    fn until_blank_line(&mut self) -> Result<String, WsError> {
        let mut head = Vec::new();
        let mut b = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            if head.len() > HEAD_MAX {
                return Err(WsError::Handshake);
            }
            match self.s.read(&mut b) {
                Ok(1) => head.push(b[0]),
                _ => return Err(WsError::Handshake),
            }
        }
        String::from_utf8(head).map_err(|_| WsError::Handshake)
    }

    /// Send one text message.
    pub fn send_text(&mut self, text: &str) -> Result<(), WsError> {
        let mut mask = [0u8; 4];
        getrandom::fill(&mut mask).map_err(|_| WsError::Closed)?;
        let frame = frame(0x1, text.as_bytes(), mask);
        self.s.write_all(&frame).map_err(|_| WsError::Closed)
    }

    fn exact(&mut self, n: usize) -> Result<Vec<u8>, WsError> {
        let mut v = vec![0u8; n];
        self.s.read_exact(&mut v).map_err(|_| WsError::Closed)?;
        Ok(v)
    }

    /// One frame: whether it is final, its opcode and its payload (unmasked).
    fn read_frame(&mut self) -> Result<(bool, u8, Vec<u8>), WsError> {
        let h = self.exact(2)?;
        let len = match h[1] & 0x7f {
            126 => {
                let b = self.exact(2)?;
                u64::from(u16::from_be_bytes([b[0], b[1]]))
            }
            127 => {
                let b = self.exact(8)?;
                u64::from_be_bytes(b.try_into().map_err(|_| WsError::Protocol)?)
            }
            n => u64::from(n),
        };
        if len > MESSAGE_MAX as u64 {
            return Err(WsError::Protocol);
        }
        let key = if h[1] & 0x80 != 0 {
            self.exact(4)?
        } else {
            Vec::new()
        };
        let mut payload = self.exact(len as usize)?;
        if !key.is_empty() {
            for (i, b) in payload.iter_mut().enumerate() {
                *b ^= key[i % 4];
            }
        }
        Ok((h[0] & 0x80 != 0, h[0] & 0x0f, payload))
    }

    /// The next text message; `Ok(None)` when the other side closed.
    pub fn recv_text(&mut self) -> Result<Option<String>, WsError> {
        let mut message: Vec<u8> = Vec::new();
        let mut started = false;
        loop {
            let (fin, op, payload) = self.read_frame()?;
            if message.len() + payload.len() > MESSAGE_MAX {
                return Err(WsError::Protocol);
            }
            if let Some(done) = self.one_frame(fin, op, payload, &mut message, &mut started)? {
                return Ok(done);
            }
        }
    }

    /// One frame read: `Some` when a message is whole (or the other side closed).
    fn one_frame(
        &mut self,
        fin: bool,
        op: u8,
        payload: Vec<u8>,
        message: &mut Vec<u8>,
        started: &mut bool,
    ) -> Result<Option<Option<String>>, WsError> {
        match op {
            0x8 => return Ok(Some(None)),
            0x9 => {
                let mut mask = [0u8; 4];
                getrandom::fill(&mut mask).map_err(|_| WsError::Closed)?;
                let pong = frame(0xA, &payload, mask);
                self.s.write_all(&pong).map_err(|_| WsError::Closed)?;
                return Ok(None);
            }
            0xA => return Ok(None),
            0x1 if !*started => {
                *started = true;
                *message = payload;
            }
            0x0 if *started => message.extend_from_slice(&payload),
            // binary data, or a continuation with nothing begun
            _ => return Err(WsError::Protocol),
        }
        if !fin {
            return Ok(None);
        }
        let text = String::from_utf8(std::mem::take(message)).map_err(|_| WsError::Protocol)?;
        Ok(Some(Some(text)))
    }

    /// Say goodbye (best effort).
    pub fn close(mut self) {
        let mut mask = [0u8; 4];
        if getrandom::fill(&mut mask).is_ok() {
            let _ = self.s.write_all(&frame(0x8, &[], mask));
        }
    }
}

/// A client frame: final, `op`, masked with `mask`.
pub fn frame(op: u8, payload: &[u8], mask: [u8; 4]) -> Vec<u8> {
    let mut f = vec![0x80 | op];
    let n = payload.len();
    if n < 126 {
        f.push(0x80 | n as u8);
    } else if n < 65536 {
        f.push(0x80 | 126);
        f.extend_from_slice(&(n as u16).to_be_bytes());
    } else {
        f.push(0x80 | 127);
        f.extend_from_slice(&(n as u64).to_be_bytes());
    }
    f.extend_from_slice(&mask);
    f.extend(payload.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
    f
}

/// The `Sec-WebSocket-Accept` value for a client key (RFC 6455 §4.2.2).
pub fn accept_of(key: &str) -> String {
    base64::engine::general_purpose::STANDARD.encode(sha1(format!("{key}{GUID}").as_bytes()))
}

/// Whether the handshake answer is a `101` with the right accept value.
pub fn answer_ok(head: &str, key: &str) -> bool {
    let mut lines = head.split("\r\n");
    let status_ok = lines.next().is_some_and(|l| {
        let mut p = l.split(' ');
        p.next().is_some_and(|v| v.starts_with("HTTP/1.")) && p.next() == Some("101")
    });
    let want = accept_of(key);
    let accept_ok = lines.any(|l| {
        l.split_once(':').is_some_and(|(k, v)| {
            k.trim().eq_ignore_ascii_case("sec-websocket-accept") && v.trim() == want
        })
    });
    status_ok && accept_ok
}

/// SHA-1 (FIPS 180-4), for the handshake only: the protocol asks for it, nothing here relies on
/// it for safety.
pub fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [
        0x6745_2301,
        0xEFCD_AB89,
        0x98BA_DCFE,
        0x1032_5476,
        0xC3D2_E1F0,
    ];
    let mut msg = data.to_vec();
    let bits = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_be_bytes());
    for block in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 80];
        for (i, c) in block.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*c);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5A82_7999),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let t = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = t;
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e]) {
            *x = x.wrapping_add(y);
        }
    }
    let mut out = [0u8; 20];
    for (i, x) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&x.to_be_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    #[test]
    fn sha1_matches_the_standard_vectors() {
        assert_eq!(hex(&sha1(b"")), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(
            hex(&sha1(b"abc")),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
        assert_eq!(
            hex(&sha1(
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
            )),
            "84983e441c3bd26ebaae4aa1f95129e5e54670f1"
        );
        assert_eq!(
            hex(&sha1(&vec![b'a'; 1_000_000])),
            "34aa973cd4c4daa4f61eeb2bdbad27316534016f"
        );
    }

    #[test]
    fn the_accept_value_is_the_rfcs_example() {
        // RFC 6455 §1.3
        assert_eq!(
            accept_of("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
        let head = "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n\
                    sec-websocket-accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n\r\n";
        assert!(answer_ok(head, "dGhlIHNhbXBsZSBub25jZQ=="));
        assert!(!answer_ok(head, "AAAAAAAAAAAAAAAAAAAAAA=="));
        assert!(!answer_ok(
            &head.replace("101", "200"),
            "dGhlIHNhbXBsZSBub25jZQ=="
        ));
    }

    #[test]
    fn only_this_computers_addresses_are_taken() {
        assert_eq!(
            Endpoint::parse("ws://127.0.0.1:4500"),
            Some(Endpoint::Tcp {
                host: "127.0.0.1".into(),
                port: 4500,
                path: "/".into()
            })
        );
        assert!(Endpoint::parse("ws://localhost:4500/rpc").is_some());
        assert!(Endpoint::parse("ws://[::1]:4500").is_some());
        for bad in [
            "wss://127.0.0.1:4500",
            "ws://10.0.0.2:4500",
            "ws://example.invalid:4500",
            "ws://127.0.0.1",
            "ws://127.0.0.1:0",
            "ws://user@127.0.0.1:4500",
            "ws://127.0.0.1:4500/?x=1",
            "ws://127.0.0.1:4500/#x",
            "ws://127.0.0.1.evil.invalid:4500",
            "http://127.0.0.1:4500",
            "unix://relative/sock",
            "unix:///tmp/../etc/sock",
            "",
        ] {
            assert_eq!(Endpoint::parse(bad), None, "{bad}");
        }
        assert_eq!(
            Endpoint::parse("unix:///tmp/app-server.sock").is_some(),
            cfg!(unix)
        );
        assert_eq!(
            Endpoint::parse(" ws://127.0.0.1:4500 ").map(|e| e.word()),
            Some("ws://127.0.0.1:4500".into())
        );
    }

    #[test]
    fn a_server_with_the_wrong_accept_key_is_refused() {
        use std::io::{Read as _, Write as _};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut b = [0u8; 1];
            let mut head = Vec::new();
            while !head.ends_with(b"\r\n\r\n") && s.read_exact(&mut b).is_ok() {
                head.push(b[0]);
            }
            let _ = s.write_all(
                b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n\
                  Sec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n\r\n",
            );
        });
        let ep = Endpoint::parse(&format!("ws://127.0.0.1:{port}")).unwrap();
        assert_eq!(
            Conn::connect(&ep, Duration::from_secs(5)).unwrap_err(),
            WsError::Handshake
        );
    }

    #[test]
    fn a_frame_is_masked_and_sized() {
        let f = frame(0x1, b"hi", [1, 2, 3, 4]);
        assert_eq!(f, vec![0x81, 0x82, 1, 2, 3, 4, b'h' ^ 1, b'i' ^ 2]);
        let f = frame(0x1, &[0u8; 300], [0; 4]);
        assert_eq!(&f[..4], &[0x81, 0x80 | 126, 1, 44]);
        let f = frame(0x1, &vec![0u8; 70_000], [0; 4]);
        assert_eq!(f[1], 0x80 | 127);
    }
}
